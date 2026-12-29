param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot)
)

Add-Type -AssemblyName System.Drawing

$densities = @(
    @{ Name = 'mdpi'; Size = 48 },
    @{ Name = 'hdpi'; Size = 72 },
    @{ Name = 'xhdpi'; Size = 96 },
    @{ Name = 'xxhdpi'; Size = 144 },
    @{ Name = 'xxxhdpi'; Size = 192 }
)

function New-RoundedPath([System.Drawing.RectangleF]$rect, [float]$radius) {
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $radius * 2
    $path.AddArc($rect.X, $rect.Y, $d, $d, 180, 90)
    $path.AddArc($rect.Right - $d, $rect.Y, $d, $d, 270, 90)
    $path.AddArc($rect.Right - $d, $rect.Bottom - $d, $d, $d, 0, 90)
    $path.AddArc($rect.X, $rect.Bottom - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

function Draw-IconArt([System.Drawing.Graphics]$g, [float]$k) {
    $orbit = New-Object System.Drawing.RectangleF((51 * $k), (51 * $k), (154 * $k), (154 * $k))
    $arcA = New-Object System.Drawing.Drawing2D.GraphicsPath
    $arcA.AddArc($orbit, 205, 128)
    $arcB = New-Object System.Drawing.Drawing2D.GraphicsPath
    $arcB.AddArc($orbit, 25, 128)
    $penA = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(92, 229, 232), (13 * $k))
    $penB = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 116, 190), (13 * $k))
    $penA.StartCap = [System.Drawing.Drawing2D.LineCap]::Round; $penA.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $penB.StartCap = [System.Drawing.Drawing2D.LineCap]::Round; $penB.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $g.DrawPath($penA, $arcA)
    $g.DrawPath($penB, $arcB)

    $frameRect = New-Object System.Drawing.RectangleF((72 * $k), (108 * $k), (112 * $k), (56 * $k))
    $frame = New-RoundedPath $frameRect (10 * $k)
    $face = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(245, 242, 250))
    $g.FillPath($face, $frame)

    $cellColors = @(
        [System.Drawing.Color]::FromArgb(53, 201, 202),
        [System.Drawing.Color]::FromArgb(157, 111, 226),
        [System.Drawing.Color]::FromArgb(245, 117, 153)
    )
    for ($i = 0; $i -lt 3; $i++) {
        $cellRect = New-Object System.Drawing.RectangleF(((94 + ($i * 24)) * $k), (119 * $k), (18 * $k), (34 * $k))
        $cellPath = New-RoundedPath $cellRect (4 * $k)
        $brush = New-Object System.Drawing.SolidBrush($cellColors[$i])
        $g.FillPath($brush, $cellPath)
        $brush.Dispose()
        $cellPath.Dispose()
    }

    $face.Dispose()
    $frame.Dispose()
    $penA.Dispose()
    $penB.Dispose()
    $arcA.Dispose()
    $arcB.Dispose()
}

function New-Icon([int]$size, [switch]$Round, [switch]$FullBleed) {
    $scale = 4
    $big = [single]($size * $scale)
    $bmp = New-Object System.Drawing.Bitmap(($size * $scale), ($size * $scale), [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $k = $big / 256.0

    $shape = $null
    if ($FullBleed -or $Round) {
        $bgRect = New-Object System.Drawing.RectangleF(0, 0, $big, $big)
        if ($Round) {
            $shape = New-Object System.Drawing.Drawing2D.GraphicsPath
            $shape.AddEllipse(0, 0, $big, $big)
            $g.SetClip($shape)
        }
    } else {
        $bgRect = New-Object System.Drawing.RectangleF((8 * $k), (8 * $k), (240 * $k), (240 * $k))
    }

    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        $bgRect,
        [System.Drawing.Color]::FromArgb(255, 25, 36, 82),
        [System.Drawing.Color]::FromArgb(255, 105, 43, 107),
        45.0)
    $blend = New-Object System.Drawing.Drawing2D.ColorBlend(3)
    $blend.Colors = [System.Drawing.Color[]]@(
        [System.Drawing.Color]::FromArgb(255, 25, 36, 82),
        [System.Drawing.Color]::FromArgb(255, 59, 49, 117),
        [System.Drawing.Color]::FromArgb(255, 105, 43, 107)
    )
    $blend.Positions = [single[]]@(0, 0.56, 1)
    $brush.InterpolationColors = $blend

    if ($FullBleed -or $Round) {
        $g.FillRectangle($brush, $bgRect)
    } else {
        $tile = New-RoundedPath $bgRect (58 * $k)
        $g.FillPath($brush, $tile)
        $tile.Dispose()
    }
    $brush.Dispose()
    if ($Round) {
        $g.ResetClip()
        $shape.Dispose()
    }

    Draw-IconArt $g $k

    $small = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g2 = [System.Drawing.Graphics]::FromImage($small)
    $g2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g2.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g2.Clear([System.Drawing.Color]::Transparent)
    $g2.DrawImage($bmp, 0, 0, $size, $size)
    $g2.Dispose()
    $g.Dispose()
    $bmp.Dispose()
    return $small
}

foreach ($d in $densities) {
    $dir = Join-Path $Root "res\mipmap-$($d.Name)"
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $square = New-Icon $d.Size
    $square.Save((Join-Path $dir 'ic_launcher.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $square.Dispose()
    $round = New-Icon $d.Size -Round
    $round.Save((Join-Path $dir 'ic_launcher_round.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $round.Dispose()
    Write-Host "$($d.Name): $($d.Size)px"
}

$store = Join-Path $Root 'store'
New-Item -ItemType Directory -Force -Path $store | Out-Null
$big = New-Icon 512
$big.Save((Join-Path $store 'icon-512.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$big.Dispose()
Write-Host 'store/icon-512.png'
