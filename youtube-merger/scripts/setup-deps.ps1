$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root

function Log-Ok($msg) { Write-Host "ok  $msg" -ForegroundColor Green }
function Log-Skip($msg) { Write-Host "skip  $msg" -ForegroundColor Green }
function Log-Need($msg) { Write-Host "need  $msg" -ForegroundColor Yellow }
function Log-Err($msg) { Write-Host "err  $msg" -ForegroundColor Red; exit 1 }

function Get-HostTriple {
    if (Get-Command rustc -ErrorAction SilentlyContinue) {
        return (rustc --print host-tuple).Trim()
    }
    return 'x86_64-pc-windows-msvc'
}

function Refresh-Path {
    $machine = [System.Environment]::GetEnvironmentVariable('Path', 'Machine')
    $user = [System.Environment]::GetEnvironmentVariable('Path', 'User')
    $env:Path = "$machine;$user"
}

function Ensure-Node {
    if ((Get-Command node -ErrorAction SilentlyContinue) -and (Get-Command npm -ErrorAction SilentlyContinue)) {
        Log-Skip "node $(node --version)"
        return
    }
    Log-Need 'node'
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Write-Host '      trying: winget install OpenJS.NodeJS.LTS'
        winget install --id OpenJS.NodeJS.LTS -e --accept-package-agreements --accept-source-agreements 2>&1 | Out-Host
        Refresh-Path
    }
    foreach ($dir in @(
        "${env:ProgramFiles}\nodejs",
        "${env:ProgramFiles(x86)}\nodejs",
        "$env:LOCALAPPDATA\Programs\node"
    )) {
        if (Test-Path $dir) {
            $env:Path = "$dir;$env:Path"
        }
    }
    if (-not ((Get-Command node -ErrorAction SilentlyContinue) -and (Get-Command npm -ErrorAction SilentlyContinue))) {
        Log-Err @"
node/npm not found.
Install Node.js 18+ from https://nodejs.org and re-run build-windows.cmd
(or: winget install OpenJS.NodeJS.LTS)
"@
    }
    Log-Ok "node $(node --version)"
}

function Ensure-Rust {
    if ((Get-Command rustc -ErrorAction SilentlyContinue) -and (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Log-Skip "rust $((rustc --version).Split(' ')[1])"
        return
    }
    Log-Need "rust"
    $installer = Join-Path $env:TEMP 'rustup-init.exe'
    Invoke-WebRequest -Uri 'https://win.rustup.rs/x86_64' -OutFile $installer -UseBasicParsing
    & $installer -y --default-toolchain stable | Out-Host
    $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
        Log-Err "rust install failed. Restart terminal and run again."
    }
    Log-Ok "rust $((rustc --version).Split(' ')[1])"
}

function Ensure-Msvc {
    $link = Get-Command link.exe -ErrorAction SilentlyContinue
    if ($link) {
        Log-Skip "msvc ($($link.Source))"
        return
    }
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if ($installPath) {
            $linkPath = Get-ChildItem -Path (Join-Path $installPath 'VC\Tools\MSVC\*\bin\Hostx64\x64\link.exe') -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($linkPath) {
                Log-Skip "msvc ($($linkPath.FullName))"
                return
            }
        }
    }
    Log-Err @"
MSVC (link.exe) not found.
Install Visual Studio Build Tools with "Desktop development with C++":
https://visualstudio.microsoft.com/visual-cpp-build-tools/
"@
}

function Test-WebView2 {
    $paths = @(
        "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application",
        "${env:ProgramFiles}\Microsoft\EdgeWebView\Application"
    )
    foreach ($p in $paths) {
        if (Test-Path $p) {
            Log-Skip "webview2"
            return
        }
    }
    Log-Need "webview2 may be missing (usually preinstalled on Windows 10+)"
    Write-Host "      https://developer.microsoft.com/microsoft-edge/webview2/"
}

function Ensure-NpmDeps {
    if (Test-Path 'node_modules/@tauri-apps/cli') {
        Log-Skip 'npm dependencies'
        return
    }
    Log-Need 'npm install'
    npm install | Out-Host
    Log-Ok 'npm dependencies'
}

function Ensure-Sidecars {
    $triple = Get-HostTriple
    $ytdlp = Join-Path $Root "src-tauri/binaries/yt-dlp-$triple.exe"
    $ffmpeg = Join-Path $Root "src-tauri/binaries/ffmpeg-$triple.exe"
    if ((Test-Path $ytdlp) -and (Test-Path $ffmpeg)) {
        Log-Skip "sidecars ($triple)"
        return
    }
    Log-Need "sidecars ($triple)"
    $env:ONLY_TRIPLE = $triple
    & (Join-Path $Root 'scripts/fetch-binaries.ps1') | Out-Host
    Log-Ok "sidecars ($triple)"
}

Write-Host 'youtube-merger setup (windows)'
Write-Host "project: $Root"
Write-Host ''

Ensure-Node
Ensure-Rust
Ensure-Msvc
Test-WebView2
Ensure-NpmDeps
Ensure-Sidecars

Write-Host ''
Log-Ok 'ready'
