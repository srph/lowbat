# Lowbat

Battery levels of wireless devices for Windows 11. It has two parts:

- **The app** (`src/`): a Rust process that reads batteries over HID, remembers which devices are pinned, and shows a small window for pinning them. It keeps running when the window is closed.
- **The widget** (`rainmeter/Lowbat/`): a Rainmeter skin docked left of the system tray. It only displays what the app writes to `widget.json`.

It is a sibling of Mantel (`../tick`) and follows the same structure and conventions.

## Tech stack

- Rust, edition 2024.
- [GPUI](https://gpui.rs) 0.2 for the window and all drawing.
- `hidapi` (its pure-Rust Windows backend) for talking to devices.
- The `windows` crate for Win32: single instance, window placement, docking the widget, plug events.
- Rainmeter with a Lua script for the widget.
- PowerShell for the install scripts, run through `make`.
- Data is plain JSON in `%APPDATA%\Lowbat`: `state.json`, `window.json` and `widget.json`.

## Commands

| Command | What it does |
| --- | --- |
| `make dev` | Run from source. |
| `make build` | Release build at `target/release/lowbat.exe`. |
| `make install` | Build, copy to `%LOCALAPPDATA%\Lowbat`, start at login, install the widget. |
| `make start` | Open the window of the installed app. |
| `make uninstall` | Remove the app, autostart entry, shortcut and widget. Pins are kept. |
| `lowbat.exe --quit` | Stop the running app. |

There are no tests. Check changes with `cargo build` and by running the app.

## Layout

- `src/main.rs`: startup, windows, commands from later launches.
- `src/devices/mod.rs`: the scanning thread. Decides how often to scan and when a device counts as away.
- `src/devices/razer.rs`, `src/devices/steelseries.rs`: one file per maker, each turning HID replies into readings.
- `src/engine.rs`: the device list, the pins, and everything written to disk.
- `src/state.rs`: the persisted types and atomic file writes.
- `src/shell.rs`: Win32 code, including the thread that docks the widget.
- `src/ui/`: the window. `row.rs` is one device in the list.
- `src/theme.rs`: colours, font and the `Tween` used for animation.
- `build.rs`: embeds the icon and the version info Windows shows as the app's name.
- `rainmeter/Lowbat/@Resources/lowbat.lua`: reads `widget.json`, lays out the widget and animates it.

## How devices are read

- A scan runs every 30 seconds, every 10 while a device is away, and every 4 while the window is open. Windows also wakes it the moment a HID device is plugged in or removed.
- A device must miss two scans in a row before it counts as away. A single miss is usually a wireless hiccup, or the maker's own software talking to the device at the same time.
- A pinned device that is away stays in the list with its last level. An unpinned one stays only while its receiver is plugged in.
- Device ids are the maker and a slug of the name, such as `razer:viper-v3-pro`. A Razer mouse on its cable and on its receiver are two USB products with one name, so they merge into one device.

## Guidelines

- **Name it Lowbat where people see it.** Window title, folders in `%APPDATA%` and `%LOCALAPPDATA%`, the Start menu, the startup entry, the Rainmeter skin and all prose use `Lowbat`. Things developers type stay lowercase: the repo, the crate, `lowbat.exe`, file names in the repo and internal identifiers.
- **Keep it minimal.** The design goal is minimal, subtle and pretty. Animations are short and quiet.
- **Keep UI text short.** Labels are a word or two. Don't add helper text, hints or explanations.
- **Use the theme.** Take colours and the font from `theme.rs`. Don't hardcode new ones in views. The widget's colours are variables in `Widget.ini`.
- **Change `widget.json` in both places.** `Engine` writes it and `lowbat.lua` reads it. A new field needs both. The Lua side splits the list on braces, so values must not contain any.
- **Check replies belong to you.** Other programs query the same devices. A reader must confirm a reply answers its own request, and ask again if not. See `command` in `razer.rs`.
- **Add a device where its maker lives.** Razer devices share one protocol and need no entry. A SteelSeries headset needs a `Model` in `steelseries.rs`; mark it untested until someone has checked it on real hardware.
- **Keep hidden meters inside the widget.** Rainmeter sizes the window to its rightmost meter, hidden ones included. A meter left out past the rest pushes the widget away from the tray. See `park` in `lowbat.lua`.
- **Send bangs from the dock thread.** They go to Rainmeter's window with `WM_COPYDATA`, and only that thread may send them. Other threads call `shell::poke_widget`.
- **Leave Mantel's widget alone.** Lowbat reads where it is and sits beside it. It never moves it.
- **Call Win32 outside GPUI updates.** Calls that send window messages, such as `SetWindowPos`, must run from `cx.spawn`. See `after_open` in `main.rs`.
- **Keep the keepalive window.** GPUI quits when the last window closes, so a hidden window keeps the app alive.
- **Quit the app before building.** A running `lowbat.exe` locks the file. Run `lowbat.exe --quit` first. `make install` does this itself.
- **Scripts may run in 32-bit PowerShell.** GnuWin32 `make` starts the 32-bit one, where `$env:ProgramFiles` is the x86 folder. Use `$env:ProgramW6432`.
- **Avoid new dependencies.** Icons are embedded SVGs in the app and Segoe Fluent Icons glyphs in the widget.
