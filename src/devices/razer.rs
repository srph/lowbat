//! Razer mice and keyboards. They all speak one protocol: a 90-byte feature report carrying a
//! command, answered in a report of the same shape.

use super::{Reading, Status, slug};
use crate::state::Kind;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::CString,
    thread,
    time::Duration,
};

pub const VENDOR: u16 = 0x1532;

/// Newer devices want 0x1F in the transaction byte, older ones 0xFF or 0x3F.
const TRANSACTIONS: [u8; 3] = [0x1F, 0xFF, 0x3F];
const POWER: u8 = 0x07;
const GET_LEVEL: u8 = 0x80;
const GET_CHARGING: u8 = 0x84;
/// The report, plus the report id Windows wants in front of it.
const SIZE: usize = 91;

/// How a device, or its receiver, took a command.
enum Reply {
    /// It answered, with these arguments.
    Done([u8; 4]),
    /// The receiver is here but the device behind it is asleep or switched off.
    Asleep,
    /// It doesn't know the command.
    Unsupported,
    /// This HID interface doesn't take commands at all.
    Refused,
    /// Nothing that was meant for us came back.
    Silent,
}

struct Route {
    path: CString,
    transaction: u8,
}

#[derive(Default)]
pub struct Razer {
    /// The interface and transaction byte that worked for each product id.
    routes: HashMap<u16, Route>,
    /// Product ids with no battery to ask about. Skipped until the devices change.
    deaf: HashSet<u16>,
}

impl Razer {
    /// Drop what was learned about the connected devices; they have changed.
    pub fn forget(&mut self) {
        self.routes.clear();
        self.deaf.clear();
    }

    pub fn read(&mut self, api: &HidApi) -> Vec<Reading> {
        let mut products: BTreeMap<u16, Vec<&DeviceInfo>> = BTreeMap::new();
        for info in api.device_list().filter(|d| d.vendor_id() == VENDOR) {
            products.entry(info.product_id()).or_default().push(info);
        }

        let mut readings: Vec<Reading> = Vec::new();
        for (product, interfaces) in products {
            if self.deaf.contains(&product) {
                continue;
            }
            let status = match self.routes.get(&product) {
                Some(route) => api
                    .open_path(&route.path)
                    .ok()
                    .and_then(|device| status(&device, route.transaction)),
                None => self.discover(api, product, &interfaces),
            };
            let Some(status) = status else { continue };

            let name = interfaces
                .iter()
                .filter_map(|d| d.product_string())
                .map(|s| s.trim().trim_start_matches("Razer ").to_string())
                .find(|s| !s.is_empty())
                .unwrap_or_else(|| "Razer device".into());
            let reading = Reading {
                id: format!("razer:{}", slug(&name)),
                kind: kind_of(&name, &interfaces),
                name,
                level: status.level,
                charging: status.charging,
                online: status.level.is_some(),
            };
            // A mouse on its cable and its wireless receiver are two products but one device.
            // Whichever one can reach it speaks for both.
            match readings.iter_mut().find(|r| r.id == reading.id) {
                Some(other) if reading.online && (!other.online || reading.charging) => *other = reading,
                Some(_) => {}
                None => readings.push(reading),
            }
        }
        readings
    }

    /// Find the interface that takes commands, trying the likeliest first.
    fn discover(&mut self, api: &HidApi, product: u16, interfaces: &[&DeviceInfo]) -> Option<Status> {
        let mut order: Vec<&DeviceInfo> = interfaces.to_vec();
        order.sort_by_key(|d| (d.interface_number() != 0, d.usage_page() != 1, d.usage() != 2));

        for info in order {
            let Ok(device) = api.open_path(info.path()) else {
                continue;
            };
            for transaction in TRANSACTIONS {
                match command(&device, transaction, GET_LEVEL) {
                    Reply::Refused => break,
                    Reply::Unsupported | Reply::Silent => continue,
                    Reply::Done(_) | Reply::Asleep => {
                        self.routes.insert(
                            product,
                            Route {
                                path: info.path().to_owned(),
                                transaction,
                            },
                        );
                        return status(&device, transaction);
                    }
                }
            }
        }
        self.deaf.insert(product);
        None
    }
}

fn kind_of(name: &str, interfaces: &[&DeviceInfo]) -> Kind {
    let name = name.to_lowercase();
    let headsets = ["kraken", "blackshark", "barracuda", "nari", "hammerhead", "headset"];
    if headsets.iter().any(|word| name.contains(word)) {
        return Kind::Headset;
    }
    // The first interface says what the device mainly is: usage 2 is a mouse, 6 a keyboard.
    let main = |usage| {
        interfaces
            .iter()
            .any(|d| d.interface_number() == 0 && d.usage_page() == 1 && d.usage() == usage)
    };
    if main(2) {
        Kind::Mouse
    } else if main(6) {
        Kind::Keyboard
    } else {
        Kind::Other
    }
}

/// Battery level and charging state. None if the device didn't answer at all.
fn status(device: &HidDevice, transaction: u8) -> Option<Status> {
    let raw = match command(device, transaction, GET_LEVEL) {
        Reply::Done(args) => args[1],
        Reply::Asleep => 0,
        _ => return None,
    };
    let charging = matches!(command(device, transaction, GET_CHARGING), Reply::Done(args) if args[1] != 0);
    // Some receivers report an empty battery, rather than a timeout, for a device that is away.
    let level = (raw > 0 || charging).then(|| ((raw as u32 * 100 + 127) / 255) as u8);
    Some(Status { level, charging })
}

/// Send a power command that takes no input and wait for its reply.
fn command(device: &HidDevice, transaction: u8, id: u8) -> Reply {
    // After the report id: status, transaction, remaining packets (2), protocol, data size,
    // class, command, 80 bytes of arguments, checksum, reserved.
    let mut request = [0u8; SIZE];
    request[2] = transaction;
    request[6] = 2;
    request[7] = POWER;
    request[8] = id;
    request[89] = request[3..89].iter().fold(0, |sum, byte| sum ^ byte);

    for attempt in 0..4 {
        if device.send_feature_report(&request).is_err() {
            return Reply::Refused;
        }
        for _ in 0..3 {
            thread::sleep(Duration::from_millis(20 + attempt * 20));
            let mut reply = [0u8; SIZE];
            if device.get_feature_report(&mut reply).is_err() {
                return Reply::Refused;
            }
            // Razer's own software talks to the device too, so this may be the reply to its
            // question rather than ours. Ask again if so.
            if reply[2] != transaction || reply[7] != POWER || reply[8] != id {
                break;
            }
            match reply[1] {
                0x02 => return Reply::Done([reply[9], reply[10], reply[11], reply[12]]),
                0x04 => return Reply::Asleep,
                0x03 | 0x05 => return Reply::Unsupported,
                // Still busy with it.
                _ => {}
            }
        }
    }
    Reply::Silent
}
