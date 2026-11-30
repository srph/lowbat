# Draws assets/lowbat.ico: a dark rounded tile with a battery that is a third full.
# Only needed if you want to change the icon; the .ico is checked in.
Add-Type -AssemblyName System.Drawing

function New-Round([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $d = 2 * $r
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc($x, $y, $d, $d, 180, 90)
    $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $path
}

function New-Tile([int]$n) {
    $bmp = New-Object System.Drawing.Bitmap $n, $n, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)

    $tile = New-Round 0 0 $n $n ($n * 0.23)
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 22, 22, 25))), $tile)

    # The battery's shell, with a nub on the right.
    $stroke = [Math]::Max(1.4, $n * 0.07)
    $w = $n * 0.52; $h = $n * 0.30
    $x = ($n - $w) / 2 - $n * 0.03; $y = ($n - $h) / 2
    $shell = New-Round $x $y $w $h ($h * 0.30)
    $grey = [System.Drawing.Color]::FromArgb(255, 96, 96, 106)
    $g.DrawPath((New-Object System.Drawing.Pen $grey, $stroke), $shell)
    $nub = New-Object System.Drawing.Pen $grey, $stroke
    $nub.StartCap = 'Round'; $nub.EndCap = 'Round'
    $nx = $x + $w + $stroke * 1.25
    $g.DrawLine($nub, $nx, $n / 2 - $h * 0.14, $nx, $n / 2 + $h * 0.14)

    # The charge that is left.
    $pad = $stroke * 1.15
    $fill = New-Round ($x + $pad) ($y + $pad) (($w - 2 * $pad) * 0.42) ($h - 2 * $pad) ([Math]::Max(0.5, $h * 0.12))
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 61, 214, 140))), $fill)
    $g.Dispose()
    $bmp
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = foreach ($n in $sizes) {
    $bmp = New-Tile $n
    $ms = New-Object System.IO.MemoryStream
    if ($n -eq 256) {
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    } else {
        # Classic 32-bit DIB entry: header, bottom-up BGRA rows, then an empty AND mask.
        $bw = New-Object System.IO.BinaryWriter $ms
        $bw.Write([int]40); $bw.Write([int]$n); $bw.Write([int]($n * 2))
        $bw.Write([int16]1); $bw.Write([int16]32); $bw.Write([int]0)
        $bw.Write([int]0); $bw.Write([int]0); $bw.Write([int]0); $bw.Write([int]0); $bw.Write([int]0)
        for ($y = $n - 1; $y -ge 0; $y--) {
            for ($x = 0; $x -lt $n; $x++) {
                $c = $bmp.GetPixel($x, $y)
                $bw.Write([byte]$c.B); $bw.Write([byte]$c.G); $bw.Write([byte]$c.R); $bw.Write([byte]$c.A)
            }
        }
        $row = [int]([Math]::Ceiling($n / 32.0) * 4)
        $bw.Write((New-Object byte[] ($row * $n)))
        $bw.Flush()
    }
    $bmp.Dispose()
    , $ms.ToArray()
}

$out = Join-Path (Split-Path $PSScriptRoot -Parent) 'assets\lowbat.ico'
$fs = [System.IO.File]::Create($out)
$w = New-Object System.IO.BinaryWriter $fs
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $n = $sizes[$i]
    $w.Write([byte]($n % 256)); $w.Write([byte]($n % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([int16]1); $w.Write([int16]32)
    $w.Write([int]$images[$i].Length); $w.Write([int]$offset)
    $offset += $images[$i].Length
}
foreach ($bytes in $images) { $w.Write($bytes) }
$w.Close()
"wrote $out"
