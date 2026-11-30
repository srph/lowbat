//! Windows glue: single-instance signalling and keeping the Rainmeter widget docked by the tray.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, RECT, WAIT_OBJECT_0, WPARAM,
        },
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
        System::{
            DataExchange::COPYDATASTRUCT,
            Threading::{
                CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, GetCurrentThreadId, INFINITE, OpenEventW, SetEvent,
                WaitForMultipleObjects,
            },
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, FindWindowExW,
                FindWindowW, GW_HWNDPREV, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowRect,
                GetWindowTextW, GetWindowThreadProcessId, HWND_TOPMOST, IsWindowVisible, MSG,
                MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT,
                SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
                SetWindowPos, WINEVENT_OUTOFCONTEXT, WM_APP, WM_COPYDATA,
            },
        },
    },
    core::{PCWSTR, w},
};

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Show,
    Quit,
}

const EVENTS: [(Command, PCWSTR); 2] = [
    (Command::Show, w!("Local\\lowbat.show")),
    (Command::Quit, w!("Local\\lowbat.quit")),
];

struct SendHandles([HANDLE; 2]);
unsafe impl Send for SendHandles {}

/// Returns false if another instance is already running, after passing `command` to it.
pub fn claim_instance(command: Command) -> bool {
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\lowbat.instance"));
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        if mutex.is_ok() && !already {
            // Held for the life of the process.
            return true;
        }
        let name = EVENTS
            .iter()
            .find(|(c, _)| *c as u8 == command as u8)
            .map(|(_, n)| *n)
            .unwrap_or(EVENTS[0].1);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, name) {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
        false
    }
}

/// Listen for commands from later launches (`lowbat`, `lowbat --quit`).
pub fn listen(tx: async_channel::Sender<Command>) {
    let handles = unsafe { SendHandles(EVENTS.map(|(_, name)| CreateEventW(None, false, false, name).unwrap_or_default())) };
    thread::spawn(move || {
        let handles = handles;
        loop {
            let hit = unsafe { WaitForMultipleObjects(&handles.0, false, INFINITE) };
            let index = hit.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            match EVENTS.get(index) {
                Some((command, _)) => {
                    if tx.send_blocking(*command).is_err() {
                        break;
                    }
                }
                None => thread::sleep(Duration::from_millis(500)),
            }
        }
    });
}

// ── Rainmeter widget docking ─────────────────────────────────────────────────

const SKIN_SUFFIX: &str = "\\Lowbat\\Widget\\Widget.ini";
const SKIN_CONFIG: &str = "Lowbat\\Widget";
/// Mantel's widget docks in the same spot. When it is there, this one sits to its left.
const NEIGHBOUR_SUFFIX: &str = "\\Mantel\\Widget\\Widget.ini";
/// Gap between the widget and whatever is to its right, in pixels at 100% scale.
const GAP: f32 = 4.0;
/// How often the dock is checked when nothing prompts it sooner.
const BEAT: Duration = Duration::from_millis(300);
/// Posted to the dock thread when the widget file has changed.
const POKE: u32 = WM_APP + 1;

/// The dock thread's id, once it is running.
static DOCK_THREAD: AtomicU32 = AtomicU32::new(0);
/// The neighbour's window, so the event hook can tell its moves from any other.
static NEIGHBOUR: AtomicIsize = AtomicIsize::new(0);
/// Set by the event hook when the neighbour moved, grew, shrank, hid or came back.
static NEIGHBOUR_MOVED: AtomicBool = AtomicBool::new(false);

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

fn title_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

fn rect_of(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
    Some(rect)
}

/// The window of the skin whose file path ends in `suffix`, with that path.
fn find_skin(suffix: &str) -> Option<(HWND, PathBuf)> {
    let mut prev: Option<HWND> = None;
    loop {
        let hwnd = unsafe { FindWindowExW(None, prev, w!("RainmeterMeterWindow"), None).ok()? };
        let title = title_of(hwnd);
        if title.ends_with(suffix) {
            return Some((hwnd, PathBuf::from(title)));
        }
        prev = Some(hwnd);
    }
}

/// Run a bang in Rainmeter by handing it to Rainmeter's own window, which costs far less than
/// starting `Rainmeter.exe` for each one.
fn bang(text: &str) {
    let Ok(rainmeter) = (unsafe { FindWindowW(w!("DummyRainWClass"), None) }) else {
        return;
    };
    let mut wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let data = COPYDATASTRUCT {
        dwData: 1,
        cbData: (wide.len() * 2) as u32,
        lpData: wide.as_mut_ptr().cast(),
    };
    unsafe {
        SendMessageTimeoutW(
            rainmeter,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            500,
            None,
        );
    }
}

/// True when `skin` sits behind the taskbar in the window stack.
fn is_behind(skin: HWND, taskbar: HWND) -> bool {
    let mut above = skin;
    for _ in 0..400 {
        match unsafe { GetWindow(above, GW_HWNDPREV) } {
            Ok(next) if next == taskbar => return true,
            Ok(next) => above = next,
            Err(_) => return false,
        }
    }
    false
}

/// True when the foreground window covers the taskbar's whole monitor (video, game, slideshow).
fn fullscreen_app(taskbar: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == taskbar {
            return false;
        }
        let class = class_of(fg);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "RainmeterMeterWindow" | "XamlExplorerHostIslandWindow"
        ) {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromWindow(taskbar, MONITOR_DEFAULTTOPRIMARY), &mut info).as_bool() {
            return false;
        }
        let Some(r) = rect_of(fg) else { return false };
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// Runs on the dock thread, from its message loop, for every window event in Rainmeter.
unsafe extern "system" fn window_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    // Object 0 is the window itself, rather than something inside it.
    if object == 0 && hwnd.0 as isize == NEIGHBOUR.load(Ordering::Relaxed) {
        NEIGHBOUR_MOVED.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Dock {
    position: Option<(i32, i32)>,
    scale: Option<u32>,
    hidden: Option<bool>,
    /// The Rainmeter process being listened to, and the hook doing it.
    hook: Option<(u32, HWINEVENTHOOK)>,
}

impl Dock {
    /// Hear about the neighbour's moves as they happen, so the two never overlap for long.
    fn listen(&mut self, skin: HWND) {
        let mut process = 0u32;
        unsafe { GetWindowThreadProcessId(skin, Some(&mut process)) };
        if self.hook.is_some_and(|(hooked, _)| hooked == process) {
            return;
        }
        // Rainmeter was restarted.
        if let Some((_, old)) = self.hook.take() {
            unsafe {
                let _ = UnhookWinEvent(old);
            }
        }
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(window_event),
                process,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if !hook.is_invalid() {
            self.hook = Some((process, hook));
        }
    }

    /// The left edge of Mantel's widget, if it is docked by the tray right now.
    fn neighbour(&self, tray: RECT, gap: i32) -> Option<i32> {
        let found = find_skin(NEIGHBOUR_SUFFIX).map(|(hwnd, _)| hwnd);
        NEIGHBOUR.store(found.map_or(0, |hwnd| hwnd.0 as isize), Ordering::Relaxed);
        let hwnd = found?;
        let rect = rect_of(hwnd)?;
        // It only counts if it is where its own app would put it, not parked somewhere else.
        let docked = (rect.right - (tray.left - gap)).abs() <= gap * 3
            && rect.top < tray.bottom
            && rect.bottom > tray.top
            && rect.right > rect.left;
        (docked && unsafe { IsWindowVisible(hwnd).as_bool() }).then_some(rect.left)
    }

    fn tick(&mut self) -> Option<()> {
        let (skin, skin_path) = find_skin(SKIN_SUFFIX)?;
        let taskbar = unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok()? };
        let tray = unsafe { FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None).ok()? };
        let (bar, tray_rect) = (rect_of(taskbar)?, rect_of(tray)?);
        self.listen(skin);

        // Match the skin's size to the taskbar's display scaling.
        let dpi = unsafe { GetDpiForWindow(taskbar) }.max(96);
        if self.scale != Some(dpi) {
            self.scale = Some(dpi);
            let scale_file = skin_path.parent()?.parent()?.join("@Resources").join("scale.inc");
            let wanted = format!("[Variables]\r\nScale={:.4}\r\n", dpi as f32 / 96.0);
            if fs::read_to_string(&scale_file).ok().as_deref() != Some(wanted.as_str()) {
                let _ = fs::write(&scale_file, wanted);
                bang(&format!("!Refresh \"{SKIN_CONFIG}\""));
                self.position = None;
                return Some(());
            }
        }

        // Right edge just left of Mantel's widget, or of the tray. Centred on the taskbar.
        let gap = (GAP * dpi as f32 / 96.0).round() as i32;
        let edge = self.neighbour(tray_rect, gap).unwrap_or(tray_rect.left);
        let target = (edge - gap, (bar.top + bar.bottom) / 2);
        if self.position != Some(target) {
            self.position = Some(target);
            bang(&format!(
                "!SetWindowPosition {} {} 100% 50% \"{SKIN_CONFIG}\"",
                target.0, target.1
            ));
        }

        // Hide through Rainmeter: it shows its window again on the next update after a plain
        // `ShowWindow`. Unknown at first, so a skin left hidden by an earlier run comes back.
        let hide = fullscreen_app(taskbar);
        if self.hidden != Some(hide) {
            self.hidden = Some(hide);
            bang(&format!("{} \"{SKIN_CONFIG}\"", if hide { "!Hide" } else { "!Show" }));
        }

        if !hide && unsafe { IsWindowVisible(skin).as_bool() } && is_behind(skin, taskbar) {
            unsafe {
                let _ = SetWindowPos(
                    skin,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        Some(())
    }
}

/// Keep the widget beside the tray, above the taskbar, and out of the way of fullscreen apps.
pub fn dock_widget() {
    thread::spawn(|| {
        DOCK_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
        let mut dock = Dock::default();
        let mut checked: Option<Instant> = None;
        loop {
            // Window events are delivered while messages are being read.
            let mut message = MSG::default();
            let mut poked = false;
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                poked |= message.message == POKE;
            }
            if poked {
                bang(&format!("!Update \"{SKIN_CONFIG}\""));
            }
            let due = checked.is_none_or(|at| at.elapsed() >= BEAT);
            if NEIGHBOUR_MOVED.swap(false, Ordering::Relaxed) || due {
                dock.tick();
                checked = Some(Instant::now());
            }
            let wait = BEAT.saturating_sub(checked.map_or(BEAT, |at| at.elapsed()));
            unsafe { MsgWaitForMultipleObjects(None, false, wait.as_millis().max(1) as u32, QS_ALLINPUT) };
        }
    });
}

/// Have the widget read its file now, rather than at its next slow update.
pub fn poke_widget() {
    let thread = DOCK_THREAD.load(Ordering::Relaxed);
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, POKE, WPARAM(0), LPARAM(0));
        }
    }
}

// ── Window dressing ──────────────────────────────────────────────────────────

/// A window's native handle as a plain number, so it can be carried into a deferred task.
pub fn handle_of(window: &impl raw_window_handle::HasWindowHandle) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn hwnd(handle: isize) -> HWND {
    HWND(handle as *mut _)
}

/// The window's outer rectangle in physical pixels: left, top, width, height.
pub fn frame(handle: isize) -> Option<[i32; 4]> {
    let rect = rect_of(hwnd(handle))?;
    Some([rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top])
}

/// Put a window back exactly where `frame` found it.
///
/// Call the functions below from a spawned task, not from inside a GPUI update: they send
/// window messages synchronously, and GPUI's handlers need the app to be free.
pub fn place(handle: isize, [x, y, w, h]: [i32; 4]) {
    unsafe {
        let _ = SetWindowPos(hwnd(handle), None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Replace the system accent outline with a quiet one that suits the dark surface.
pub fn soften_border(handle: isize) {
    use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
    // COLORREF is 0x00BBGGRR.
    let colour: u32 = 0x0030_2C2C;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd(handle), DWMWA_BORDER_COLOR, &colour as *const u32 as *const _, 4);
    }
}
