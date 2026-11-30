# Lowbat

Battery levels of wireless devices for Windows 11. It has two parts:

- **The app** (`src/`): reads batteries over HID, remembers the pins, and shows a small window. It keeps running when the window is closed.
- **The widget** (`rainmeter/Lowbat/`): a Rainmeter skin docked left of the tray. It only draws what the app writes to `widget.json`.

Same structure and conventions as Mantel (`../tick`).

## Tech stack

- Rust, edition 2024, with [GPUI](https://gpui.rs) 0.2 for the window.
- `hidapi` for devices, and the `windows` crate for Win32.
- Rainmeter with a Lua script for the widget.
- PowerShell install scripts, run through `make`.
- Data is JSON in `%APPDATA%\Lowbat`: `state.json`, `window.json` and `widget.json`.

## Commands

| Command | What it does |
| --- | --- |
| `make dev` | Run from source. |
| `make build` | Release build at `target/release/lowbat.exe`. |
| `make install` | Build, install, start at login, dock the widget. |
| `make start` | Open the window of the installed app. |
| `make uninstall` | Remove everything but the pins. |
| `lowbat.exe --quit` | Stop the running app. |

There are no tests. Check changes with `cargo build` and by running the app.

## Layout

- `src/devices/`: the scanning thread, and one file per maker.
- `src/engine.rs`: the device list, the pins, and everything written to disk.
- `src/shell.rs`: Win32 code, including the thread that docks the widget.
- `src/ui/`: the window.
- `rainmeter/Lowbat/@Resources/lowbat.lua`: lays out and animates the widget.

## How devices are read

- A scan runs every 30 seconds, every 10 while a device is away, and every 4 while the window is open. Plugging a device in or out triggers one at once.
- A device counts as away after missing two scans in a row.
- A pinned device that is away stays listed with its last level.
- Ids are the maker and a slug of the name, such as `razer:viper-v3-pro`. A Razer mouse on its cable and on its receiver merge into one device.

## Guidelines

- **Lowbat where people see it, `lowbat` where developers type it.**
- **Minimal UI.** Short labels, quiet animations, colours from `theme.rs`.
- **Change `widget.json` in both places.** `Engine` writes it and `lowbat.lua` reads it. Values must not contain braces.
- **Check replies belong to you.** Other programs query the same devices. See `command` in `razer.rs`.
- **Mark new devices untested** until checked on real hardware.
- **Keep hidden meters inside the widget.** Rainmeter sizes the window to its rightmost meter, hidden ones included. See `park` in `lowbat.lua`.
- **Send bangs only from the dock thread.** Other threads call `shell::poke_widget`.
- **Never move Mantel's widget.** Lowbat only reads where it is.
- **Call Win32 outside GPUI updates.** See `after_open` in `main.rs`.
- **Keep the keepalive window.** GPUI quits when the last window closes.
- **Quit the app before building.** The running exe locks the file.
- **Use `$env:ProgramW6432` in scripts.** `make` may start 32-bit PowerShell.
- **Avoid new dependencies.**
