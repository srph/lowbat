# Opens the Lowbat window. If the app is already running, this brings its window forward.
$exe = Join-Path $env:LOCALAPPDATA 'Lowbat\lowbat.exe'
if (-not (Test-Path $exe)) { throw "Lowbat isn't installed yet. Run 'make install' first." }
Start-Process $exe
