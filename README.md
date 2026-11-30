# Lowbat

Battery level widget on Windows 11. Built with [GPUI](https://gpui.rs) and [Rainmeter](https://www.rainmeter.net).

A small widget sits next to the system tray and shows an icon and a percentage for each wireless mouse, keyboard or headset you pin.

<img src="docs/window.png" width="360" alt="The Lowbat window listing two devices">

<img src="docs/widget.png" alt="The widget next to the system tray">

- **Devices:** the window lists every supported device it finds, with its level and whether it is charging.
- **Pins:** click a device to pin it. Pinned devices appear in the widget, in the order you pinned them.
- **Widget:** green means charging, red means 20% or less. A device that is switched off stays, dimmed, with its last level. Click to open, right-click to quit.
- **Mantel:** if [Mantel](https://github.com/srph/mantel)'s widget is docked too, Lowbat sits to its left and moves as it grows and shrinks.

## Supported devices

| Maker | Devices |
| --- | --- |
| Razer | Wireless mice and keyboards. Tested with the Viper V3 Pro. |
| SteelSeries | Arctis Nova Pro Wireless (tested). Arctis Nova 7, Arctis 7, Arctis Pro and Arctis 1 Wireless are untested. |

## Installation

You need Windows 11, [Rust](https://rustup.rs), [Rainmeter](https://www.rainmeter.net) and `make`.

```sh
git clone git@github.com:srph/lowbat.git
cd lowbat
make install
```

This builds the app, copies it to `%LOCALAPPDATA%\Lowbat`, starts it at login and docks the widget. Open the window with `make start`, or by clicking the widget.

To remove it, run `make uninstall`. Your pins stay in `%APPDATA%\Lowbat`.
