//! Persisted data: pins, last known levels and window placement, stored as JSON in %APPDATA%\Lowbat.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{fs, path::PathBuf, thread, time::Duration};

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Lowbat");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Write to a temp file, then rename over the target so a crash can't leave a half-written file.
pub fn write_atomic(name: &str, contents: &str) {
    let dir = data_dir();
    let target = dir.join(name);
    let tmp = dir.join(format!("{name}.tmp"));
    if fs::write(&tmp, contents).is_err() {
        return;
    }
    // The widget may have the file open for a moment; retry before falling back.
    for _ in 0..4 {
        if fs::rename(&tmp, &target).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(12));
    }
    let _ = fs::write(&target, contents);
    let _ = fs::remove_file(&tmp);
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    fs::read_to_string(data_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize>(name: &str, value: &T) {
    if let Ok(json) = serde_json::to_string_pretty(value) {
        write_atomic(name, &json);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mouse,
    Keyboard,
    Headset,
    #[default]
    Other,
}

impl Kind {
    /// The name of this kind's icon in `assets`.
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Mouse => "mouse",
            Kind::Keyboard => "keyboard",
            Kind::Headset => "headset",
            Kind::Other => "battery",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Device {
    /// Stable across reconnects and restarts, such as `razer:viper-v3-pro`.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Last level read, 0 to 100. Kept while the device is away.
    pub level: Option<u8>,
    #[serde(skip)]
    pub charging: bool,
    #[serde(skip)]
    pub online: bool,
}

impl Device {
    /// The maker, taken from the id.
    pub fn brand(&self) -> &'static str {
        match self.id.split(':').next() {
            Some("razer") => "Razer",
            Some("steelseries") => "SteelSeries",
            _ => "",
        }
    }

    /// The icon of the maker's logo, if it has one.
    pub fn logo(&self) -> Option<&'static str> {
        match self.id.split(':').next() {
            Some("razer") => Some("razer"),
            Some("steelseries") => Some("steelseries"),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct State {
    /// Ids of the devices in the widget, in the order they were pinned.
    pub pinned: Vec<String>,
    /// The pinned devices as last seen, so they can be shown before they reconnect.
    pub known: Vec<Device>,
    /// Leave devices that are away out of the widget, rather than dimming them.
    pub hide_offline: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct WindowState {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub w: Option<f32>,
    pub h: Option<f32>,
    /// Exact outer frame in physical pixels, used to restore the window to the pixel.
    pub frame: Option<[i32; 4]>,
}

pub const STATE_FILE: &str = "state.json";
pub const WINDOW_FILE: &str = "window.json";
pub const WIDGET_FILE: &str = "widget.json";
