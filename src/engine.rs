//! Owns the list of devices and the pins, and feeds the widget file.

use crate::{
    devices::{self, Monitor, Reading},
    shell,
    state::{self, Device, State},
};
use gpui::{Context, Task};
use serde_json::json;
use std::sync::{Arc, atomic::AtomicBool};

/// At or below this level a device that isn't charging is shown as low.
pub const LOW: u8 = 20;
/// How many devices the widget has room for.
const SLOTS: usize = 6;

pub struct Engine {
    pub state: State,
    /// Everything detected, plus pinned devices that are away.
    pub devices: Vec<Device>,
    /// False until the first scan has come back.
    pub ready: bool,
    monitor: Monitor,
    /// Both files as last written, to skip writes that change nothing.
    saved: String,
    widget: String,
    _feed: Task<()>,
}

impl Engine {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut state: State = state::load(state::STATE_FILE);
        state.known.retain(|d| state.pinned.contains(&d.id));
        let devices = state.known.clone();

        let (tx, rx) = async_channel::unbounded();
        let monitor = devices::spawn(tx);
        let feed = cx.spawn(async move |this, cx| {
            while let Ok(readings) = rx.recv().await {
                if this.update(cx, |engine, cx| engine.apply(readings, cx)).is_err() {
                    break;
                }
            }
        });

        let mut engine = Self {
            state,
            devices,
            ready: false,
            monitor,
            saved: String::new(),
            widget: String::new(),
            _feed: feed,
        };
        engine.persist();
        engine
    }

    /// Take in a fresh scan. Pinned devices that are missing from it stay, marked as away.
    fn apply(&mut self, readings: Vec<Reading>, cx: &mut Context<Self>) {
        let mut next: Vec<Device> = readings
            .into_iter()
            .map(|r| {
                // A device that is away keeps the last level it reported.
                let remembered = self.devices.iter().find(|d| d.id == r.id).and_then(|d| d.level);
                Device {
                    level: r.level.or(remembered),
                    id: r.id,
                    name: r.name,
                    kind: r.kind,
                    charging: r.charging,
                    online: r.online,
                }
            })
            .collect();
        for id in &self.state.pinned {
            if next.iter().any(|d| d.id == *id) {
                continue;
            }
            if let Some(known) = self.devices.iter().find(|d| d.id == *id) {
                next.push(Device {
                    charging: false,
                    online: false,
                    ..known.clone()
                });
            }
        }

        let first = !self.ready;
        self.ready = true;
        if first || next != self.devices {
            self.devices = next;
            self.persist();
            cx.notify();
        }
    }

    /// Save the pins and refresh the widget, skipping whichever hasn't changed.
    fn persist(&mut self) {
        self.state.known = self.pinned().cloned().collect();
        if let Ok(saved) = serde_json::to_string_pretty(&self.state) {
            if saved != self.saved {
                state::write_atomic(state::STATE_FILE, &saved);
                self.saved = saved;
            }
        }

        let widget = self.widget_json();
        if widget != self.widget {
            state::write_atomic(state::WIDGET_FILE, &widget);
            self.widget = widget;
            shell::poke_widget();
        }
    }

    /// The small file the Rainmeter skin reads: the pinned devices, in order.
    fn widget_json(&self) -> String {
        let devices: Vec<_> = self
            .pinned()
            .filter(|d| d.online || !self.state.hide_offline)
            .take(SLOTS)
            .map(|d| {
                json!({
                    "id": d.id,
                    // The skin splits the list on braces and reads plain ASCII.
                    "name": d.name.chars().filter(|c| c.is_ascii_alphanumeric() || " -_.+".contains(*c)).collect::<String>(),
                    "kind": d.kind,
                    "level": d.level.map_or(-1, i32::from),
                    "charging": d.charging,
                    "online": d.online,
                    "low": is_low(d),
                })
            })
            .collect();
        json!({ "devices": devices }).to_string()
    }

    fn pinned(&self) -> impl Iterator<Item = &Device> {
        self.state
            .pinned
            .iter()
            .filter_map(|id| self.devices.iter().find(|d| d.id == *id))
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.state.pinned.iter().any(|p| p == id)
    }

    /// Pinned devices first, in pin order, then the rest by name.
    pub fn ordered(&self) -> Vec<Device> {
        let mut list: Vec<Device> = self.pinned().cloned().collect();
        list.extend(self.devices.iter().filter(|d| !self.is_pinned(&d.id)).cloned());
        list
    }

    pub fn toggle_pin(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.is_pinned(id) {
            self.state.pinned.retain(|p| p != id);
            // Nothing keeps an unpinned device in the list once it is away.
            self.devices.retain(|d| d.id != id || d.online);
        } else if self.devices.iter().any(|d| d.id == id) {
            self.state.pinned.push(id.to_string());
        }
        self.persist();
        cx.notify();
    }

    pub fn set_hide_offline(&mut self, hide: bool, cx: &mut Context<Self>) {
        self.state.hide_offline = hide;
        self.persist();
        cx.notify();
    }

    /// Read every battery again now.
    pub fn refresh(&self) {
        self.monitor.refresh();
    }

    /// Set while the window is open, so the numbers in it stay fresh.
    pub fn watched(&self) -> Arc<AtomicBool> {
        self.monitor.watched()
    }
}

pub fn is_low(device: &Device) -> bool {
    device.online && !device.charging && device.level.is_some_and(|level| level <= LOW)
}
