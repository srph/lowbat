#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod devices;
mod engine;
mod shell;
mod state;
mod theme;
mod ui;

use engine::Engine;
use gpui::{
    App, AppContext as _, Application, Bounds, DisplayId, Entity, Global, Pixels, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point, prelude::*, px, size,
};
use shell::Command;
use state::WindowState;
use ui::Root;

const DEFAULT_SIZE: (f32, f32) = (360.0, 440.0);
const MIN_SIZE: (f32, f32) = (320.0, 300.0);

struct Shared {
    engine: Entity<Engine>,
    main: Option<WindowHandle<Root>>,
}

impl Global for Shared {}

/// An invisible window that keeps the app alive while the main window is closed.
struct Keepalive;

impl Render for Keepalive {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Where the main window was last time, if that spot is still on a connected display.
fn restored_bounds(saved: &WindowState, cx: &App) -> (Bounds<Pixels>, Option<DisplayId>) {
    if let (Some(x), Some(y), Some(w), Some(h)) = (saved.x, saved.y, saved.w, saved.h) {
        let bounds = Bounds::new(
            point(px(x), px(y)),
            size(px(w.max(MIN_SIZE.0)), px(h.max(MIN_SIZE.1))),
        );
        for display in cx.displays() {
            let visible = display.bounds().intersect(&bounds);
            if visible.size.width > px(160.0) && visible.size.height > px(120.0) {
                return (bounds, Some(display.id()));
            }
        }
    }
    let default = size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1));
    (Bounds::centered(None, default, cx), None)
}

/// Apply native window tweaks once GPUI has finished opening the window. They send window
/// messages synchronously, so they must run outside the current update.
fn after_open(window: &Window, cx: &mut App, tweak: impl FnOnce(isize) + 'static) {
    if let Some(handle) = shell::handle_of(window) {
        cx.spawn(async move |_| tweak(handle)).detach();
    }
}

fn open_main(cx: &mut App) {
    if let Some(handle) = cx.global::<Shared>().main {
        if handle.update(cx, |_, window, _| window.activate_window()).is_ok() {
            cx.activate(true);
            return;
        }
    }
    let engine = cx.global::<Shared>().engine.clone();
    let saved: WindowState = state::load(state::WINDOW_FILE);
    let (bounds, display) = restored_bounds(&saved, cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Lowbat".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        display_id: display,
        window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
        app_id: Some("lowbat".into()),
        ..Default::default()
    };
    let handle = cx
        .open_window(options, |window, cx| {
            let frame = saved.frame;
            after_open(window, cx, move |handle| {
                shell::soften_border(handle);
                if let Some(frame) = frame {
                    shell::place(handle, frame);
                }
            });
            cx.new(|cx| Root::new(engine, saved, window, cx))
        })
        .ok();
    cx.global_mut::<Shared>().main = handle;
    cx.activate(true);
}

fn run(command: Command, cx: &mut App) {
    match command {
        Command::Show => open_main(cx),
        Command::Quit => cx.quit(),
    }
}

fn main() {
    let has = |flag: &str| std::env::args().skip(1).any(|arg| arg == flag);
    let command = if has("--quit") { Command::Quit } else { Command::Show };
    // A second launch hands its command to the running copy and exits.
    if !shell::claim_instance(command) || has("--quit") {
        return;
    }
    let background = has("--background");

    let (tx, rx) = async_channel::unbounded();
    shell::listen(tx);

    Application::new().with_assets(assets::Assets).run(move |cx: &mut App| {
        shell::dock_widget();
        let engine = cx.new(Engine::new);
        cx.set_global(Shared { engine, main: None });

        let hidden = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.0), px(0.0)),
                size(px(1.0), px(1.0)),
            ))),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let _ = cx.open_window(hidden, |_, cx| cx.new(|_| Keepalive));

        cx.spawn(async move |cx| {
            while let Ok(command) = rx.recv().await {
                if cx.update(|cx| run(command, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        if !background {
            open_main(cx);
        }
    });
}
