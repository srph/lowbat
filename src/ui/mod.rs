//! The window: a slim title bar over the list of devices, with one setting underneath.

mod row;

use crate::{
    engine::Engine,
    state::{self, WindowState},
    theme::{self, Tween},
};
use gpui::{
    Context, Div, Entity, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, Stateful, Subscription, Svg,
    Task, Transformation, Window, WindowControlArea, div, prelude::*, px, radians, svg,
};
use row::Row;
use std::{
    collections::HashMap,
    f32::consts::TAU,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(name).size(px(size)).flex_none().text_color(color)
}

/// A small round button, to put an icon in.
fn round_button(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(32.0))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(theme::raised()))
        .active(|s| s.opacity(0.7))
}

/// A switch, drawn at `t` between off (0) and on (1).
fn switch(t: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .w(px(40.0))
        .h(px(24.0))
        .rounded_full()
        .bg(theme::mix(theme::raised(), theme::accent(), t))
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(3.0 + 16.0 * t))
                .size(px(18.0))
                .rounded_full()
                .bg(gpui::white()),
        )
}

pub struct Root {
    engine: Entity<Engine>,
    /// How each device's row is drawn right now, by device id.
    rows: HashMap<String, Row>,
    hide: Tween,
    /// Turns of the refresh icon.
    spin: Tween,
    focus: FocusHandle,
    placement: WindowState,
    save: Option<Task<()>>,
    /// Tells the scanner someone is looking.
    watched: Arc<AtomicBool>,
    _sub: Subscription,
}

impl Root {
    pub fn new(engine: Entity<Engine>, saved: WindowState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window);
        cx.observe_window_bounds(window, |this, window, cx| this.remember(window, cx))
            .detach();
        let sub = cx.observe(&engine, |_, _, cx| cx.notify());

        let (watched, hide) = {
            let engine = engine.read(cx);
            engine.refresh();
            (engine.watched(), engine.state.hide_offline)
        };
        watched.store(true, Ordering::Relaxed);
        Self {
            engine,
            rows: HashMap::new(),
            hide: Tween::at(if hide { 1.0 } else { 0.0 }),
            spin: Tween::at(0.0),
            focus,
            placement: saved,
            save: None,
            watched,
            _sub: sub,
        }
    }

    /// Record where the window is, shortly after it stops moving.
    fn remember(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let bounds = window.bounds();
        self.placement = WindowState {
            x: Some(bounds.origin.x.into()),
            y: Some(bounds.origin.y.into()),
            w: Some(bounds.size.width.into()),
            h: Some(bounds.size.height.into()),
            frame: crate::shell::handle_of(window).and_then(crate::shell::frame),
        };
        let placement = self.placement;
        self.save = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            state::save(state::WINDOW_FILE, &placement);
        }));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, _: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            window.remove_window();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.spin.set(0.0);
        self.spin.to(1.0, 700.0);
        self.engine.read(cx).refresh();
        cx.notify();
    }

    fn toggle_hide(&mut self, cx: &mut Context<Self>) {
        let hide = !self.engine.read(cx).state.hide_offline;
        self.hide.spring_to(if hide { 1.0 } else { 0.0 }, 360.0);
        self.engine.update(cx, |engine, cx| engine.set_hide_offline(hide, cx));
    }

    fn title_bar(&self, cx: &mut Context<Self>) -> Div {
        div()
            .h(px(56.0))
            .flex_none()
            .flex()
            .items_center()
            .pl(px(20.0))
            .pr(px(12.0))
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Devices"),
            )
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(
                round_button("refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                    .child(
                        icon("refresh", 16.0, theme::dim())
                            .with_transformation(Transformation::rotate(radians(self.spin.get() * TAU))),
                    ),
            )
            .child(
                round_button("close")
                    .on_click(|_, window, _| window.remove_window())
                    .child(icon("close", 16.0, theme::dim())),
            )
    }

    fn list(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (devices, ready) = {
            let engine = self.engine.read(cx);
            (engine.ordered(), engine.ready)
        };
        if devices.is_empty() {
            self.rows.clear();
            // Stay blank until the first scan is in, rather than flashing "No devices".
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .pb(px(24.0))
                .when(ready, |d| {
                    d.child(icon("battery", 26.0, theme::faint()))
                        .child(div().text_size(px(13.0)).text_color(theme::dim()).child("No devices"))
                })
                .into_any_element();
        }

        self.rows.retain(|id, _| devices.iter().any(|d| d.id == *id));
        let mut rows = Vec::with_capacity(devices.len());
        for (index, device) in devices.iter().enumerate() {
            let pinned = self.engine.read(cx).is_pinned(&device.id);
            let row = self
                .rows
                .entry(device.id.clone())
                .or_insert_with(|| Row::new(device, index, pinned));
            row.aim(device, index, pinned);
            rows.push(row.render(device, cx));
        }
        div()
            .id("list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(devices.len() as f32 * row::HEIGHT))
                    .children(rows),
            )
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        div()
            .h(px(54.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(20.0))
            .pr(px(14.0))
            .border_t_1()
            .border_color(theme::line())
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(theme::dim())
                    .child("Hide offline"),
            )
            .child(
                div()
                    .id("hide-offline")
                    .p(px(6.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_hide(cx)))
                    .child(switch(self.hide.get())),
            )
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        self.watched.store(false, Ordering::Relaxed);
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.list(cx);
        if self.hide.active() || self.spin.active() || self.rows.values().any(Row::active) {
            window.request_animation_frame();
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::bg())
            .text_color(theme::text())
            .font_family(theme::FONT)
            .child(self.title_bar(cx))
            // Focus is tracked below the title bar only: tracking it marks every
            // mouse-down as handled, and GPUI then refuses to start a window drag.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, _| this.focus.focus(window)),
                    )
                    .child(list)
                    .child(self.footer(cx)),
            )
    }
}
