$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$Bin = Join-Path $Root 'src-tauri\binaries'
New-Item -ItemType Directory -Force -Path $Bin | Out-Null

function Get-HostTriple {
    if (Get-Command rustc -ErrorAction SilentlyContinue) {
        return (rustc --print host-tuple).Trim()
    }
    return 'x86_64-pc-windows-msvc'
}

function Fetch-Ytdlp {
    param([string]$Triple, [string]$Out)
    switch ($Triple) {
        'x86_64-pc-windows-msvc' {
            Invoke-WebRequest -Uri 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe' -OutFile $Out -UseBasicParsing
        }
        default { Write-Host "skip yt-dlp for $Triple" }
    }
}

function Fetch-Ffmpeg {
    param([string]$Triple, [string]$Out)
    $tmp = New-TemporaryFile | ForEach-Object { Remove-Item $_; New-Item -ItemType Directory -Path $_.FullName }
    try {
        switch ($Triple) {
            'x86_64-pc-windows-msvc' {
                $zip = Join-Path $tmp 'ffmpeg.zip'
                $url = 'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip'
                Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
                Expand-Archive -Path $zip -DestinationPath $tmp -Force
                Copy-Item (Join-Path $tmp 'ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe') $Out -Force
            }
            default { Write-Host "skip ffmpeg for $Triple" }
        }
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}

$triple = if ($env:ONLY_TRIPLE) { $env:ONLY_TRIPLE } else { Get-HostTriple }
$ytdlp = Join-Path $Bin "yt-dlp-$triple.exe"
$ffmpeg = Join-Path $Bin "ffmpeg-$triple.exe"

Fetch-Ytdlp $triple $ytdlp
Fetch-Ffmpeg $triple $ffmpeg

if ((Get-Item $ytdlp).Length -lt 1024) { throw "yt-dlp download looks invalid: $ytdlp" }
if ((Get-Item $ffmpeg).Length -lt 1024) { throw "ffmpeg download looks invalid: $ffmpeg" }

Write-Host "binaries in $Bin"
