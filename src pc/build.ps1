param(
    [switch]$Force,
    [string]$OutName = ""
)

$ErrorActionPreference = "Stop"
$src = $PSScriptRoot
$parent = Split-Path -Parent $src
if (Test-Path (Join-Path $parent "src")) {
    $root = $parent
    $src = Join-Path $parent "src"
} else {
    $root = $src
}
$build = Join-Path $root "build"
$out = Join-Path $root $(if ($OutName) { $OutName } else { "FlaminGif.exe" })
$ffmpeg = Join-Path $root "bin\ffmpeg.exe"
$gz = Join-Path $build "ffmpeg.gz"
$ico = Join-Path $src "app.ico"
$discord = Join-Path $src "discord.png"

$csc = Join-Path $env:WINDIR "Microsoft.NET\Framework64\v4.0.30319\csc.exe"

if (-not (Test-Path $csc)) {
    $csc = Join-Path $env:WINDIR "Microsoft.NET\Framework\v4.0.30319\csc.exe"
}
if (-not (Test-Path $csc)) { throw "csc.exe (.NET Framework 4.x) не найден." }
if (-not (Test-Path $build)) { New-Item -ItemType Directory -Path $build | Out-Null }

# --- FFmpeg -> gzip resource -------------------------------------------------
if ($Force -or -not (Test-Path $gz) -or ((Get-Item $ffmpeg).LastWriteTime -gt (Get-Item $gz).LastWriteTime)) {
    if (-not (Test-Path $ffmpeg)) { throw "Не найден $ffmpeg" }
    Write-Host "Сжимаю FFmpeg..."
    $inStream = [IO.File]::OpenRead($ffmpeg)
    $outStream = [IO.File]::Create($gz)
    try {
        $gzip = New-Object IO.Compression.GZipStream($outStream, [IO.Compression.CompressionMode]::Compress)
        try { $inStream.CopyTo($gzip) } finally { $gzip.Close() }
    } finally {
        $outStream.Close()
        $inStream.Close()
    }
    Write-Host ("  ffmpeg.gz: {0:N1} МБ" -f ((Get-Item $gz).Length / 1MB))
}

# --- yt-dlp -> gzip resource -------------------------------------------------
$ytdlp = Join-Path $root "bin\yt-dlp.exe"
$ytgz = Join-Path $build "yt-dlp.gz"
if (-not (Test-Path $ytdlp)) { throw "Не найден $ytdlp. Положите yt-dlp.exe в папку bin." }
if ($Force -or -not (Test-Path $ytgz) -or ((Get-Item $ytdlp).LastWriteTime -gt (Get-Item $ytgz).LastWriteTime)) {
    Write-Host "Сжимаю yt-dlp..."
    $inStream = [IO.File]::OpenRead($ytdlp)
    $outStream = [IO.File]::Create($ytgz)
    try {
        $gzip = New-Object IO.Compression.GZipStream($outStream, [IO.Compression.CompressionMode]::Compress)
        try { $inStream.CopyTo($gzip) } finally { $gzip.Close() }
    } finally {
        $outStream.Close()
        $inStream.Close()
    }
    Write-Host ("  yt-dlp.gz: {0:N1} МБ" -f ((Get-Item $ytgz).Length / 1MB))
}

# --- Icon --------------------------------------------------------------------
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

Add-Type -AssemblyName System.Drawing
$size = 256
$bmp = New-Object System.Drawing.Bitmap($size, $size)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$g.Clear([System.Drawing.Color]::Transparent)

$tile = New-RoundedPath (New-Object System.Drawing.RectangleF(8, 8, 240, 240)) 58
$bg = New-Object System.Drawing.Drawing2D.LinearGradientBrush((New-Object System.Drawing.Rectangle(8, 8, 240, 240)), ([System.Drawing.Color]::FromArgb(25, 36, 82)), ([System.Drawing.Color]::FromArgb(105, 43, 107)), 45)
$blend = New-Object System.Drawing.Drawing2D.ColorBlend(3)
$blend.Colors = [System.Drawing.Color[]]@([System.Drawing.Color]::FromArgb(25, 36, 82), [System.Drawing.Color]::FromArgb(59, 49, 117), [System.Drawing.Color]::FromArgb(105, 43, 107))
$blend.Positions = [single[]]@(0, 0.56, 1)
$bg.InterpolationColors = $blend
$g.FillPath($bg, $tile)
$orbit = New-Object System.Drawing.Rectangle(51, 51, 154, 154)
$arcA = New-Object System.Drawing.Drawing2D.GraphicsPath
$arcA.AddArc($orbit, 205, 128)
$arcB = New-Object System.Drawing.Drawing2D.GraphicsPath
$arcB.AddArc($orbit, 25, 128)
$penA = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(92, 229, 232), 13)
$penB = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 116, 190), 13)
$penA.StartCap = [System.Drawing.Drawing2D.LineCap]::Round; $penA.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
$penB.StartCap = [System.Drawing.Drawing2D.LineCap]::Round; $penB.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
$g.DrawPath($penA, $arcA); $g.DrawPath($penB, $arcB)
$frameRect = New-Object System.Drawing.Rectangle(72, 108, 112, 56)
$frame = New-RoundedPath $frameRect 10
$g.FillPath((New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(245, 242, 250))), $frame)
$cellColors = @([System.Drawing.Color]::FromArgb(53, 201, 202), [System.Drawing.Color]::FromArgb(157, 111, 226), [System.Drawing.Color]::FromArgb(245, 117, 153))
for ($i = 0; $i -lt 3; $i++) {
    $cellRect = New-Object System.Drawing.Rectangle((94 + ($i * 24)), 119, 18, 34)
    $cellPath = New-RoundedPath $cellRect 4
    $g.FillPath((New-Object System.Drawing.SolidBrush($cellColors[$i])), $cellPath)
    $cellPath.Dispose()
}
$bg.Dispose(); $tile.Dispose(); $frame.Dispose(); $arcA.Dispose(); $arcB.Dispose(); $penA.Dispose(); $penB.Dispose()
$ms = New-Object IO.MemoryStream
$bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
$png = $ms.ToArray()
$ms.Dispose()

$fs = [IO.File]::Create($ico)
$bw = New-Object IO.BinaryWriter($fs)
try {
    $bw.Write([UInt16]0)
    $bw.Write([UInt16]1)
    $bw.Write([UInt16]1)
    $bw.Write([Byte]0)
    $bw.Write([Byte]0)
    $bw.Write([Byte]0)
    $bw.Write([Byte]0)
    $bw.Write([UInt16]1)
    $bw.Write([UInt16]32)
    $bw.Write([UInt32]$png.Length)
    $bw.Write([UInt32]22)
    $bw.Write($png)
} finally {
    $bw.Close()
}
Write-Host "Иконка: src\app.ico"

# --- Compile -----------------------------------------------------------------
Write-Host "Компилирую..."
$sources = Get-ChildItem (Join-Path $src "*.cs") | ForEach-Object { $_.FullName }
$cscArgs = @(
    "/nologo",
    "/target:winexe",
    "/platform:anycpu",
    "/optimize+",
    "/out:$out",
    "/win32icon:$ico",
    "/win32manifest:$(Join-Path $src 'app.manifest')",
    "/resource:$gz,ffmpeg.gz",
    "/resource:$ytgz,yt-dlp.gz",
    "/resource:$discord,FlaminGif.discord.png",
    "/reference:System.dll",
    "/reference:System.Core.dll",
    "/reference:System.Drawing.dll",
    "/reference:System.Windows.Forms.dll",
    "/reference:System.Web.Extensions.dll",
    "/reference:System.IO.Compression.dll",
    "/reference:System.IO.Compression.FileSystem.dll"
)
$cscArgs += $sources

& $csc $cscArgs
if ($LASTEXITCODE -ne 0) { throw "Компиляция не удалась (код $LASTEXITCODE)." }

$info = Get-Item $out
Write-Host ("Готово: {0} ({1:N1} МБ)" -f $info.FullName, ($info.Length / 1MB))

# Keep each release as a portable single-file archive and refresh the Desktop copy.
$programFile = Join-Path $src "Program.cs"
$versionMatch = [regex]::Match((Get-Content $programFile -Raw), 'public const string Version = "([^"]+)"')
if (-not $versionMatch.Success) { throw "Не удалось прочитать версию из $programFile" }
$version = $versionMatch.Groups[1].Value
$archive = Join-Path $root ("FlaminGif-{0}.zip" -f $version)
Compress-Archive -LiteralPath $out -DestinationPath $archive -Force
Write-Host ("ZIP: {0}" -f $archive)

$workspace = Split-Path -Parent $root
$workspaceArchive = Join-Path $workspace ("FlaminGif-{0}.zip" -f $version)
Compress-Archive -LiteralPath $out -DestinationPath $workspaceArchive -Force
Write-Host ("ZIP: {0}" -f $workspaceArchive)

$desktop = [Environment]::GetFolderPath("Desktop")
if ([string]::IsNullOrWhiteSpace($desktop)) { throw "Не удалось определить Рабочий стол." }
$desktopExe = Join-Path $desktop "FlaminGif.exe"
try {
    Copy-Item -LiteralPath $out -Destination $desktopExe -Force -ErrorAction Stop
    Write-Host ("EXE обновлён: {0}" -f $desktopExe)
} catch {
    throw "Не удалось обновить EXE на Рабочем столе: $desktopExe"
}
$desktopVersionedExe = Join-Path $desktop ("FlaminGif-{0}.exe" -f $version)
if (Test-Path -LiteralPath $desktopVersionedExe -PathType Leaf) {
    Remove-Item -LiteralPath $desktopVersionedExe -Force
}
$desktopVersionedExe = Join-Path $desktop ("FlaminGif-{0}.exe" -f $version)
Copy-Item -LiteralPath $out -Destination $desktopVersionedExe -Force
$desktopShortcut = Join-Path $desktop ("FlaminGif-{0}.lnk" -f $version)
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($desktopShortcut)
$shortcut.TargetPath = $desktopExe
$shortcut.WorkingDirectory = $desktop
$shortcut.IconLocation = "$ico,0"
$shortcut.Save()
Write-Host ("Ярлык с новой иконкой: {0}" -f $desktopShortcut)
$desktopArchive = Join-Path $desktop ("FlaminGif-{0}.zip" -f $version)
Copy-Item -LiteralPath $archive -Destination $desktopArchive -Force
Write-Host ("ZIP на Рабочем столе: {0}" -f $desktopArchive)

# Keep only the current numbered release artifacts in the delivery folders.
$currentVersion = [version]$version
$releaseRoots = @($desktop, $workspace, $root) | Select-Object -Unique
foreach ($releaseRoot in $releaseRoots) {
    if (-not (Test-Path -LiteralPath $releaseRoot -PathType Container)) { continue }
    $staleFiles = Get-ChildItem -LiteralPath $releaseRoot -File -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Name -match '^FlaminGif-(\d+\.\d+)\.(exe|zip)$' -and
            ([version]$Matches[1] -lt $currentVersion)
        }
    foreach ($staleFile in $staleFiles) {
        Remove-Item -LiteralPath $staleFile.FullName -Force
        Write-Host ("Удалена старая версия: {0}" -f $staleFile.FullName)
    }
}
