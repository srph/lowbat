//! SteelSeries headsets. Each family has its own request and reply, so they are listed by hand.
//! The requests and layouts follow the HeadsetControl project.

use super::{Reading, Status, slug};
use crate::state::Kind;
use hidapi::{DeviceInfo, HidApi};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::CString,
};

pub const VENDOR: u16 = 0x1038;

struct Model {
    /// Used when the device doesn't give its own name.
    name: &'static str,
    products: &'static [u16],
    /// The USB interface that takes the request.
    interface: i32,
    request: &'static [u8],
    /// Reads a reply. None if the report is something else, such as a volume change.
    parse: fn(&[u8]) -> Option<Status>,
}

const MODELS: &[Model] = &[
    // Checked against a real headset.
    Model {
        name: "Arctis Nova Pro Wireless",
        products: &[0x12E0, 0x12E5],
        interface: 4,
        request: &[0x06, 0xB0],
        parse: nova_pro,
    },
    // The rest are untested.
    Model {
        name: "Arctis Nova 7",
        products: &[0x2202, 0x2206, 0x220A],
        interface: 3,
        request: &[0x00, 0xB0],
        parse: nova_7,
    },
    Model {
        name: "Arctis 7",
        products: &[0x1260, 0x12AD],
        interface: 5,
        request: &[0x06, 0x18],
        parse: arctis_7,
    },
    Model {
        name: "Arctis Pro",
        products: &[0x1252, 0x1280],
        interface: 5,
        request: &[0x06, 0x18],
        parse: arctis_7,
    },
    Model {
        name: "Arctis 1 Wireless",
        products: &[0x12B3, 0x12B6, 0x12D5, 0x12D7],
        interface: 3,
        request: &[0x06, 0x12],
        parse: arctis_1,
    },
];

/// Level is 0 to 8 in byte 6. Byte 15 is 1 when the headset is off and 2 when it charges by cable.
fn nova_pro(reply: &[u8]) -> Option<Status> {
    if reply.len() < 16 || reply[..2] != [0x06, 0xB0] {
        return None;
    }
    let level = (reply[15] != 0x01).then(|| (reply[6].min(8) as u16 * 100 / 8) as u8);
    Some(Status {
        level,
        charging: reply[15] == 0x02,
    })
}

/// Level is 0 to 4 in byte 2. Byte 3 is 0 when the headset is off and 1 when it charges.
fn nova_7(reply: &[u8]) -> Option<Status> {
    if reply.len() < 4 {
        return None;
    }
    let level = (reply[3] != 0x00).then(|| reply[2].min(4) * 25);
    Some(Status {
        level,
        charging: reply[3] == 0x01,
    })
}

/// Level is a percentage in byte 2.
fn arctis_7(reply: &[u8]) -> Option<Status> {
    if reply.len() < 3 || reply[0] != 0x06 {
        return None;
    }
    let level = (reply[2] > 0).then(|| reply[2].min(100));
    Some(Status { level, charging: false })
}

/// Level is a percentage in byte 3. Byte 2 is 1 when the headset is off.
fn arctis_1(reply: &[u8]) -> Option<Status> {
    if reply.len() < 4 || reply[0] != 0x06 {
        return None;
    }
    let level = (reply[2] != 0x01).then(|| reply[3].min(100));
    Some(Status { level, charging: false })
}

#[derive(Default)]
pub struct SteelSeries {
    /// The HID collection that took the request, for each product id.
    routes: HashMap<u16, CString>,
}

impl SteelSeries {
    /// Drop what was learned about the connected devices; they have changed.
    pub fn forget(&mut self) {
        self.routes.clear();
    }

    pub fn read(&mut self, api: &HidApi) -> Vec<Reading> {
        let mut products: BTreeMap<u16, Vec<&DeviceInfo>> = BTreeMap::new();
        for info in api.device_list().filter(|d| d.vendor_id() == VENDOR) {
            products.entry(info.product_id()).or_default().push(info);
        }

        let mut readings = Vec::new();
        for (product, interfaces) in products {
            let Some(model) = MODELS.iter().find(|m| m.products.contains(&product)) else {
                continue;
            };
            let status = match self.routes.get(&product) {
                Some(path) => ask(api, path, model),
                None => interfaces
                    .iter()
                    .filter(|d| d.interface_number() == model.interface)
                    .find_map(|d| {
                        let status = ask(api, d.path(), model)?;
                        self.routes.insert(product, d.path().to_owned());
                        Some(status)
                    }),
            };
            // The receiver is plugged in either way, so no answer means the headset is away.
            let status = status.unwrap_or(Status {
                level: None,
                charging: false,
            });

            let name = interfaces
                .iter()
                .filter_map(|d| d.product_string())
                .map(|s| s.trim().trim_start_matches("SteelSeries ").to_string())
                .find(|s| !s.is_empty())
                .unwrap_or_else(|| model.name.into());
            readings.push(Reading {
                id: format!("steelseries:{}", slug(&name)),
                name,
                kind: Kind::Headset,
                level: status.level,
                charging: status.charging,
                online: status.level.is_some(),
            });
        }
        readings
    }
}

/// Write the request and wait for a report that parses. None if the collection won't take it.
fn ask(api: &HidApi, path: &std::ffi::CStr, model: &Model) -> Option<Status> {
    let device = api.open_path(path).ok()?;
    device.write(model.request).ok()?;
    let mut reply = [0u8; 128];
    // The headset also reports things nobody asked for, so skip past a few.
    for _ in 0..6 {
        match device.read_timeout(&mut reply, 150) {
            Ok(0) | Err(_) => break,
            Ok(len) => {
                if let Some(status) = (model.parse)(&reply[..len]) {
                    return Some(status);
                }
            }
        }
    }
    None
}
