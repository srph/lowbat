# Installs Lowbat: copies the app, sets it to start at login, and docks the Rainmeter widget.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$built = Join-Path $root 'target\release\lowbat.exe'
$dest = Join-Path $env:LOCALAPPDATA 'Lowbat'
$exe = Join-Path $dest 'lowbat.exe'

if (-not (Test-Path $built)) { throw "Build first: cargo build --release" }

# Stop a running copy so the file can be replaced.
if (Get-Process lowbat -ErrorAction SilentlyContinue) {
    if (Test-Path $exe) { & $exe --quit }
    Start-Sleep -Milliseconds 800
    Get-Process lowbat -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 300
}

New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item $built $exe -Force
"app        $exe"

# Start quietly at login so the widget is filled in without opening the window.
Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Lowbat' -Value "`"$exe`" --background"
"autostart  on"

$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Lowbat.lnk'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$link.TargetPath = $exe
$link.WorkingDirectory = $dest
$link.Save()
"shortcut   Start menu"

# The widget.
$rainmeter = @(
    # make may run this in 32-bit PowerShell, where ProgramFiles points at the x86 folder.
    "$env:ProgramW6432\Rainmeter\Rainmeter.exe",
    "$env:ProgramFiles\Rainmeter\Rainmeter.exe",
    "${env:ProgramFiles(x86)}\Rainmeter\Rainmeter.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $rainmeter) {
    Write-Warning "Rainmeter isn't installed, so the tray widget was skipped. Install it from rainmeter.net and run 'make install' again."
} else {
    $skins = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Rainmeter\Skins'
    $ini = Join-Path $env:APPDATA 'Rainmeter\Rainmeter.ini'
    if (Test-Path $ini) {
        $line = Select-String -Path $ini -Pattern '^SkinPath=(.+)$' | Select-Object -First 1
        if ($line) { $skins = $line.Matches[0].Groups[1].Value.TrimEnd('\') }
    }
    $target = Join-Path $skins 'Lowbat'
    if (Test-Path $target) { Remove-Item $target -Recurse -Force }
    Copy-Item (Join-Path $root 'rainmeter\Lowbat') $target -Recurse -Force
    "widget     $target"

    if (-not (Get-Process Rainmeter -ErrorAction SilentlyContinue)) {
        Start-Process $rainmeter
        Start-Sleep -Seconds 3
    }
    & $rainmeter !RefreshApp
    Start-Sleep -Seconds 2
    & $rainmeter !ActivateConfig 'Lowbat\Widget' 'Widget.ini'
    Start-Sleep -Milliseconds 800
    & $rainmeter !ZPos 2 'Lowbat\Widget'
    & $rainmeter !Draggable 0 'Lowbat\Widget'
    & $rainmeter !SnapEdges 0 'Lowbat\Widget'
    & $rainmeter !KeepOnScreen 0 'Lowbat\Widget'
}

# Run in the background; the app moves the widget next to the tray.
Start-Process $exe -ArgumentList '--background'
"running    in the background. 'make start' opens the window."
