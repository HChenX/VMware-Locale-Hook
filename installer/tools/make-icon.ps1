param(
    [string]$OutFile = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'installer\resources\vmlh.ico')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$sizes = @(16, 32, 48, 256)
$images = @()
foreach ($size in $sizes) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.Clear([System.Drawing.Color]::Transparent)

    $radius = [Math]::Max(2, [int]($size / 5))
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $radius * 2
    $w = $size - 1
    $h = $size - 1
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($w - $d, 0, $d, $d, 270, 90)
    $path.AddArc($w - $d, $h - $d, $d, $d, 0, 90)
    $path.AddArc(0, $h - $d, $d, $d, 90, 90)
    $path.CloseFigure()

    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.Rectangle(0, 0, $size, $size)),
        [System.Drawing.Color]::FromArgb(255, 28, 78, 121),
        [System.Drawing.Color]::FromArgb(255, 46, 134, 193),
        [System.Drawing.Drawing2D.LinearGradientMode]::ForwardDiagonal)
    $g.FillPath($brush, $path)

    $fontSize = [Math]::Max(6.0, $size * 0.62)
    $font = New-Object System.Drawing.Font('Segoe UI', $fontSize, ([System.Drawing.FontStyle]::Bold), [System.Drawing.GraphicsUnit]::Pixel)
    $fmt = New-Object System.Drawing.StringFormat
    $fmt.Alignment = [System.Drawing.StringAlignment]::Center
    $fmt.LineAlignment = [System.Drawing.StringAlignment]::Center
    $textBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $rect = New-Object System.Drawing.RectangleF(0, -($size * 0.03), $size, $size)
    $g.DrawString('V', $font, $textBrush, $rect, $fmt)

    $g.Dispose()
    $font.Dispose()
    $fmt.Dispose()
    $textBrush.Dispose()
    $brush.Dispose()
    $path.Dispose()

    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $images += ,($ms.ToArray())
    $bmp.Dispose()
    $ms.Dispose()
}

$outDir = Split-Path -Parent $OutFile
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }

$fs = [System.IO.File]::Open($OutFile, [System.IO.FileMode]::Create)
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([UInt16]0)
$bw.Write([UInt16]1)
$bw.Write([UInt16]$images.Count)
$offset = 6 + 16 * $images.Count
for ($i = 0; $i -lt $images.Count; $i++) {
    $size = $sizes[$i]
    $bw.Write([Byte]$(if ($size -ge 256) { 0 } else { $size }))
    $bw.Write([Byte]$(if ($size -ge 256) { 0 } else { $size }))
    $bw.Write([Byte]0)
    $bw.Write([Byte]0)
    $bw.Write([UInt16]1)
    $bw.Write([UInt16]32)
    $bw.Write([UInt32]$images[$i].Length)
    $bw.Write([UInt32]$offset)
    $offset += $images[$i].Length
}
foreach ($data in $images) { $bw.Write($data) }
$bw.Flush()
$bw.Close()
$fs.Close()
Write-Host ("wrote {0} ({1:N0} bytes)" -f $OutFile, (Get-Item $OutFile).Length)

$preview = Join-Path (Split-Path -Parent $OutFile) '..\obj\icon-preview.png'
$big = [System.Drawing.Image]::FromFile($OutFile)
$bmp2 = New-Object System.Drawing.Bitmap(256, 256)
$g2 = [System.Drawing.Graphics]::FromImage($bmp2)
$g2.Clear([System.Drawing.Color]::FromArgb(255, 245, 245, 245))
$g2.DrawImage($big, 0, 0, 256, 256)
$bmp2.Save($preview, [System.Drawing.Imaging.ImageFormat]::Png)
$g2.Dispose(); $bmp2.Dispose(); $big.Dispose()
Write-Host ("preview {0}" -f $preview)
