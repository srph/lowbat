PS = powershell -NoProfile -ExecutionPolicy Bypass -File

.PHONY: build install start dev uninstall

# Optimised build at target/release/lowbat.exe
build:
	cargo build --release

# Build, copy to %LOCALAPPDATA%\Lowbat, start at login, and dock the Rainmeter widget
install: build
	$(PS) scripts/install.ps1

# Open the window (starts the app if it isn't running)
start:
	$(PS) scripts/start.ps1

# Run from source without installing
dev:
	cargo run

uninstall:
	$(PS) scripts/uninstall.ps1
