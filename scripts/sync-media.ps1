param(
    [string]$SourceDir = "docs/public"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$PublicDir = Join-Path $RepoRoot "docs/public"
$SiteMediaDir = Join-Path $RepoRoot "site/assets/media"
$SrcRoot = if ([System.IO.Path]::IsPathRooted($SourceDir)) { $SourceDir } else { Join-Path $RepoRoot $SourceDir }

if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    throw "ffmpeg not found in PATH"
}

$Clips = @(
    @{ Name = "demo_presets"; GifFps = 10; Colors = 64 },
    @{ Name = "demo_lifecycle"; GifFps = 8; Colors = 48 }
)

foreach ($clip in $Clips) {
    $name = $clip.Name
    $srcMp4 = Join-Path $SrcRoot "$name.mp4"
    $srcWebm = Join-Path $SrcRoot "$name.webm"
    $dstWebm = Join-Path $PublicDir "$name.webm"
    $dstGif = Join-Path $PublicDir "$name.gif"

    $inputFile = $null
    if (Test-Path $srcMp4) {
        $inputFile = $srcMp4
        Write-Host "Converting $name.mp4 -> $name.webm (silent VP9)..."
        & ffmpeg -y -v error -i $srcMp4 -an -vf "scale='min(1280,iw)':-2:flags=lanczos" -c:v libvpx-vp9 -b:v 0 -crf 32 -deadline good -cpu-used 2 -row-mt 1 -pix_fmt yuv420p $dstWebm
        if ($LASTEXITCODE -ne 0) { throw "ffmpeg webm failed for $name" }
    } elseif (Test-Path $srcWebm) {
        $inputFile = $srcWebm
        if ((Resolve-Path $srcWebm).Path -ne (Resolve-Path $dstWebm -ErrorAction SilentlyContinue).Path) {
            Copy-Item $srcWebm $dstWebm -Force
        }
    }

    if ($inputFile) {
        Write-Host "Converting $name -> $name.gif (palette-optimized)..."
        $filter = "fps=$($clip.GifFps),scale='min(680,iw)':-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=$($clip.Colors):stats_mode=diff[p];[s1][p]paletteuse=dither=none"
        & ffmpeg -y -v error -i $inputFile -vf $filter -loop 0 $dstGif
        if ($LASTEXITCODE -ne 0) { throw "ffmpeg gif failed for $name" }
    }
}

New-Item -ItemType Directory -Force -Path $SiteMediaDir | Out-Null
Copy-Item (Join-Path $PublicDir "pipeline.png") (Join-Path $SiteMediaDir "pipeline.png") -Force
if (Test-Path (Join-Path $PublicDir "demo_presets.webm")) {
    Copy-Item (Join-Path $PublicDir "demo_presets.webm") (Join-Path $SiteMediaDir "demo_presets.webm") -Force
}

Write-Host "Media synced to docs/public and site/assets/media."
