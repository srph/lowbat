//! One device in the list: a ring that fills with its battery, its name, and a pin.

use super::{Root, icon};
use crate::{
    engine,
    state::Device,
    theme::{self, Tween},
};
use gpui::{
    Bounds, Context, FontWeight, Hsla, PathBuilder, Pixels, Point, Transformation, Window, canvas, div, fill, point,
    prelude::*, px, radians, relative, size,
};
use std::{
    f32::consts::TAU,
    hash::{DefaultHasher, Hash, Hasher},
};

pub const HEIGHT: f32 = 68.0;
const GAUGE: f32 = 42.0;
const STROKE: f32 = 3.0;

/// How a row is drawn, with each value gliding to where it should be.
pub struct Row {
    /// Stands in for the device id where GPUI wants a number.
    key: u64,
    y: Tween,
    /// Share of the battery that is left, 0 to 1.
    level: Tween,
    pin: Tween,
    /// 1 while the device is connected.
    live: Tween,
    appear: Tween,
}

impl Row {
    /// A row that fades in and fills up from empty, a little later for each one down the list.
    pub fn new(device: &Device, index: usize, pinned: bool) -> Self {
        let mut hasher = DefaultHasher::new();
        device.id.hash(&mut hasher);
        let mut appear = Tween::at(0.0);
        appear.to(1.0, 340.0 + index as f32 * 110.0);
        Self {
            key: hasher.finish(),
            y: Tween::at(index as f32 * HEIGHT),
            level: Tween::at(0.0),
            pin: Tween::at(if pinned { 1.0 } else { 0.0 }),
            live: Tween::at(if device.online { 1.0 } else { 0.0 }),
            appear,
        }
    }

    /// Head for where the device is now.
    pub fn aim(&mut self, device: &Device, index: usize, pinned: bool) {
        let y = index as f32 * HEIGHT;
        if self.y.target() != y {
            self.y.to(y, 420.0);
        }
        let level = device.level.unwrap_or(0) as f32 / 100.0;
        if self.level.target() != level {
            self.level.to(level, 800.0);
        }
        let pin = if pinned { 1.0 } else { 0.0 };
        if self.pin.target() != pin {
            self.pin.spring_to(pin, 380.0);
        }
        let live = if device.online { 1.0 } else { 0.0 };
        if self.live.target() != live {
            self.live.to(live, 400.0);
        }
    }

    pub fn active(&self) -> bool {
        [self.y, self.level, self.pin, self.live, self.appear]
            .iter()
            .any(Tween::active)
    }

    pub fn render(&self, device: &Device, cx: &mut Context<Root>) -> impl IntoElement + use<> {
        let (appear, live, pin) = (self.appear.get(), self.live.get(), self.pin.get());
        let level = self.level.get();
        let low = engine::is_low(device);
        let tint = theme::mix(theme::faint(), if low { theme::low() } else { theme::accent() }, live);

        let state = match (device.online, device.charging, low) {
            (false, _, _) => "Offline",
            (_, true, _) => "Charging",
            (_, _, true) => "Low",
            _ => "Connected",
        };
        let brand = device.brand();

        let id = device.id.clone();
        div()
            .id(("row", self.key))
            .absolute()
            .top(px(self.y.get() + 8.0 * (1.0 - appear)))
            .left_0()
            .w_full()
            .h(px(HEIGHT))
            .pl(px(18.0))
            .pr(px(14.0))
            .flex()
            .items_center()
            .gap(px(13.0))
            .opacity(appear)
            .cursor_pointer()
            .hover(|s| s.bg(gpui::white().opacity(0.025)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine.update(cx, |engine, cx| engine.toggle_pin(&id, cx));
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(13.0))
                    // A device that is away fades back, but its pin stays easy to see.
                    .opacity(0.45 + 0.55 * live)
                    .child(
                        div()
                            .relative()
                            .size(px(GAUGE))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().absolute().top_0().left_0().size_full().child(ring(level, tint)))
                            .child(icon(device.kind.icon(), 18.0, theme::text())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(device.name.clone()),
                            )
                            .child(
                                div()
                                    .mt(px(1.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(px(12.0))
                                    .text_color(theme::dim())
                                    .when_some(device.logo(), |d, logo| d.child(icon(logo, 12.0, theme::dim())))
                                    .when(!brand.is_empty(), |d| {
                                        d.child(div().flex_none().child(format!("{brand} \u{00B7}")))
                                    })
                                    .when(device.charging, |d| d.child(icon("bolt", 11.0, theme::accent())))
                                    .child(div().truncate().child(state)),
                            ),
                    )
                    .child(percent(device.level.map(|_| (level * 100.0).round() as u32))),
            )
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme::accent().opacity(0.14 * pin.clamp(0.0, 1.0)))
                    .child(
                        // Leans over while loose, stands up once pinned.
                        icon("pin", 15.0, theme::mix(theme::dim(), theme::accent(), pin))
                            .with_transformation(Transformation::rotate(radians(0.7 * (1.0 - pin)))),
                    ),
            )
    }
}

/// The level in figures, or a dash for a device that has never reported one.
fn percent(level: Option<u32>) -> impl IntoElement {
    let figure = div()
        .text_size(px(21.0))
        .line_height(relative(1.0))
        .font_weight(FontWeight::LIGHT);
    div()
        .flex_none()
        .flex()
        .items_end()
        .justify_end()
        .min_w(px(52.0))
        .map(|d| match level {
            Some(level) => d.child(figure.child(level.to_string())).child(
                div()
                    .ml(px(2.0))
                    .mb(px(2.0))
                    .text_size(px(12.0))
                    .line_height(relative(1.0))
                    .text_color(theme::dim())
                    .child("%"),
            ),
            None => d.child(figure.text_color(theme::faint()).child("\u{2013}")),
        })
}

fn on_circle(center: Point<Pixels>, radius: f32, turn: f32) -> Point<Pixels> {
    let angle = turn * TAU;
    point(
        center.x + px(radius * angle.sin()),
        center.y - px(radius * angle.cos()),
    )
}

fn arc(window: &mut Window, center: Point<Pixels>, radius: f32, from: f32, to: f32, color: Hsla, caps: bool) {
    let steps = (((to - from) * 120.0).ceil() as usize).max(2);
    let mut path = PathBuilder::stroke(px(STROKE));
    for i in 0..=steps {
        let p = on_circle(center, radius, from + (to - from) * i as f32 / steps as f32);
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
    if caps {
        for turn in [from, to] {
            let cap = Bounds::centered_at(on_circle(center, radius, turn), size(px(STROKE), px(STROKE)));
            window.paint_quad(fill(cap, color).corner_radii(px(STROKE / 2.0)));
        }
    }
}

/// A track with the share that is left drawn over it, clockwise from the top.
fn ring(fraction: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = f32::from(bounds.size.width) / 2.0 - STROKE / 2.0 - 0.5;
            arc(window, center, radius, 0.0, 1.0, theme::raised(), false);
            if fraction > 0.004 {
                arc(window, center, radius, 0.0, fraction.min(1.0), color, true);
            }
        },
    )
    .size_full()
}
