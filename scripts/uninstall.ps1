# Removes the app, its autostart entry, its shortcut and the widget. Your pins in %APPDATA%\Lowbat are kept.
$dest = Join-Path $env:LOCALAPPDATA 'Lowbat'
$exe = Join-Path $dest 'lowbat.exe'

if (Get-Process lowbat -ErrorAction SilentlyContinue) {
    if (Test-Path $exe) { & $exe --quit }
    Start-Sleep -Milliseconds 800
    Get-Process lowbat -ErrorAction SilentlyContinue | Stop-Process -Force
}

$rainmeter = @(
    "$env:ProgramW6432\Rainmeter\Rainmeter.exe",
    "$env:ProgramFiles\Rainmeter\Rainmeter.exe",
    "${env:ProgramFiles(x86)}\Rainmeter\Rainmeter.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($rainmeter -and (Get-Process Rainmeter -ErrorAction SilentlyContinue)) {
    & $rainmeter !DeactivateConfig 'Lowbat\Widget'
    Start-Sleep -Milliseconds 800
}

$skins = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Rainmeter\Skins'
$ini = Join-Path $env:APPDATA 'Rainmeter\Rainmeter.ini'
if (Test-Path $ini) {
    $line = Select-String -Path $ini -Pattern '^SkinPath=(.+)$' | Select-Object -First 1
    if ($line) { $skins = $line.Matches[0].Groups[1].Value.TrimEnd('\') }
}
$skin = Join-Path $skins 'Lowbat'
if (Test-Path $skin) { Remove-Item $skin -Recurse -Force }

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Lowbat' -ErrorAction SilentlyContinue
$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Lowbat.lnk'
if (Test-Path $shortcut) { Remove-Item $shortcut -Force }
if (Test-Path $dest) { Remove-Item $dest -Recurse -Force }
"Lowbat removed. Your pins are still in $env:APPDATA\Lowbat."
