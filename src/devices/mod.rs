//! Finds supported devices and reads their batteries over HID, on a thread of its own.

mod razer;
mod steelseries;

use crate::state::Kind;
use hidapi::HidApi;
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};
use windows::{
    Win32::Devices::DeviceAndDriverInstallation::{
        CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_0, CM_NOTIFY_FILTER_0_0,
        CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CM_Register_Notification, CR_SUCCESS, HCMNOTIFICATION,
    },
    core::GUID,
};

/// One device as a scan found it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// 0 to 100. None when the device is away and has nothing to say.
    pub level: Option<u8>,
    pub charging: bool,
    pub online: bool,
}

/// What a device said about its battery. A level of None means it is asleep or switched off.
pub(crate) struct Status {
    pub level: Option<u8>,
    pub charging: bool,
}

enum Wake {
    /// A HID device arrived or left.
    Plugged,
    /// Someone is looking and wants fresh numbers.
    Refresh,
}

/// A device has to be missing from this many scans in a row before it counts as away.
/// One miss is usually a wireless hiccup, or another program talking over us.
const MISSES: u8 = 2;

const RECHECK: Duration = Duration::from_secs(2);
const WATCHED: Duration = Duration::from_secs(4);
const WAITING: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(30);
/// Windows needs a moment to finish setting up a device that was just plugged in.
const SETTLE: Duration = Duration::from_millis(900);

/// A handle on the scanning thread.
pub struct Monitor {
    wake: mpsc::Sender<Wake>,
    watched: Arc<AtomicBool>,
}

impl Monitor {
    pub fn refresh(&self) {
        let _ = self.wake.send(Wake::Refresh);
    }

    /// Scan often while the window is open; the flag is cleared again when it closes.
    pub fn watched(&self) -> Arc<AtomicBool> {
        self.watched.clone()
    }
}

/// Start scanning. Each change in what is connected, or in a level, is sent to `out`.
pub fn spawn(out: async_channel::Sender<Vec<Reading>>) -> Monitor {
    let (wake, woken) = mpsc::channel();
    let watched = Arc::new(AtomicBool::new(false));
    let monitor = Monitor {
        wake: wake.clone(),
        watched: watched.clone(),
    };
    thread::spawn(move || run(out, wake, woken, watched));
    monitor
}

fn run(
    out: async_channel::Sender<Vec<Reading>>,
    wake: mpsc::Sender<Wake>,
    woken: mpsc::Receiver<Wake>,
    watched: Arc<AtomicBool>,
) {
    // Only the supported makers are listed, further down, rather than every HID device.
    HidApi::disable_device_discovery();
    let Ok(mut api) = HidApi::new() else {
        return;
    };
    // Without plug events, look for new devices on every scan instead.
    let notified = watch_plugs(wake);
    let mut razer = razer::Razer::default();
    let mut steelseries = steelseries::SteelSeries::default();
    let mut stale = true;
    let mut last: Option<Vec<Reading>> = None;
    let mut misses = HashMap::new();

    loop {
        if stale || !notified {
            let _ = api.reset_devices();
            for vendor in [razer::VENDOR, steelseries::VENDOR] {
                let _ = api.add_devices(vendor, 0);
            }
            razer.forget();
            steelseries.forget();
            stale = false;
        }

        let mut found = razer.read(&api);
        found.extend(steelseries.read(&api));
        let recheck = settle(&mut found, last.as_deref().unwrap_or(&[]), &mut misses);
        found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));

        if last.as_ref() != Some(&found) {
            if out.send_blocking(found.clone()).is_err() {
                return;
            }
            last = Some(found.clone());
        }

        let wait = if recheck {
            RECHECK
        } else if watched.load(Ordering::Relaxed) {
            WATCHED
        } else if found.iter().any(|r| !r.online) {
            WAITING
        } else {
            IDLE
        };
        match woken.recv_timeout(wait) {
            Ok(Wake::Plugged) => {
                thread::sleep(SETTLE);
                // One device shows up as a burst of interfaces.
                while woken.try_recv().is_ok() {}
                stale = true;
            }
            Ok(Wake::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Keep showing a device that was online a moment ago until it has missed `MISSES` scans.
/// Returns true if anything is being held this way, so the next scan should come soon.
fn settle(found: &mut Vec<Reading>, last: &[Reading], misses: &mut HashMap<String, u8>) -> bool {
    let mut held = false;
    for before in last.iter().filter(|r| r.online) {
        let now = found.iter().position(|r| r.id == before.id);
        if now.is_some_and(|i| found[i].online) {
            misses.remove(&before.id);
            continue;
        }
        let count = misses.entry(before.id.clone()).or_insert(0);
        *count += 1;
        if *count < MISSES {
            held = true;
            match now {
                Some(i) => found[i] = before.clone(),
                None => found.push(before.clone()),
            }
        } else {
            misses.remove(&before.id);
        }
    }
    held
}

/// Ask Windows to wake the scan when a HID device arrives or leaves. False if it wouldn't.
fn watch_plugs(wake: mpsc::Sender<Wake>) -> bool {
    unsafe extern "system" fn plugged(
        _: HCMNOTIFICATION,
        context: *const c_void,
        _: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        let wake = unsafe { &*(context as *const mpsc::Sender<Wake>) };
        let _ = wake.send(Wake::Plugged);
        0
    }

    // The interface class every HID device registers under.
    const HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
    let filter = CM_NOTIFY_FILTER {
        cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        u: CM_NOTIFY_FILTER_0 {
            DeviceInterface: CM_NOTIFY_FILTER_0_0 { ClassGuid: HID },
        },
        ..Default::default()
    };
    // The callback runs for as long as the app does, so the sender is never freed.
    let context = Box::into_raw(Box::new(wake));
    let mut handle = HCMNOTIFICATION::default();
    unsafe {
        CM_Register_Notification(&filter, Some(context as *const c_void), Some(plugged), &mut handle) == CR_SUCCESS
    }
}

/// `Razer Viper V3 Pro` becomes `viper-v3-pro` once the maker is taken off.
pub(crate) fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}
