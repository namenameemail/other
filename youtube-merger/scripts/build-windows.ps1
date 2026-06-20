$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $Root

$LogDir = Join-Path $Root 'build-logs'
New-Item -ItemType Directory -Force -Path $LogDir | Out-Null
$Stamp = Get-Date -Format 'yyyy-MM-dd_HH-mm-ss'
$LogFile = Join-Path $LogDir "build-$Stamp-windows.log"
$Latest = Join-Path $LogDir 'latest.log'
$ExitCode = 0

try {
    Start-Transcript -Path $LogFile -Force | Out-Null

    Write-Host '=== youtube-merger build (windows) ==='
    Write-Host "started: $(Get-Date -Format o)"
    Write-Host "project: $Root"
    Write-Host "log: $LogFile"
    Write-Host ''

    if (Get-Command node -ErrorAction SilentlyContinue) {
        Write-Host "node: $(node --version)"
    } else {
        Write-Host 'node: not found'
    }
    if (Get-Command rustc -ErrorAction SilentlyContinue) {
        Write-Host "rust: $(rustc --version)"
        Write-Host "host: $((rustc --print host-tuple).Trim())"
    } else {
        Write-Host 'rust: not found'
    }
    Write-Host "os: $([Environment]::OSVersion.VersionString)"
    Write-Host ''
    Write-Host 'First build can take 10-30 minutes.'
    Write-Host ''

    & (Join-Path $Root 'scripts/setup-deps.ps1')

    Write-Host ''
    Write-Host '=== tauri build ==='
    npm run tauri build

    $Bundle = Join-Path $Root 'src-tauri/target/release/bundle'
    Write-Host ''
    Write-Host '=== artifacts ==='
    if (Test-Path $Bundle) {
        Get-ChildItem -Path $Bundle -Recurse -Include *.msi, *.exe -ErrorAction SilentlyContinue |
            ForEach-Object { Write-Host $_.FullName }
    }

    Write-Host ''
    Write-Host 'Unsigned build. SmartScreen may warn on first run: More info -> Run anyway.'
} catch {
    $ExitCode = 1
    Write-Host ''
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
} finally {
    try { Stop-Transcript | Out-Null } catch {}
    Copy-Item -Path $LogFile -Destination $Latest -Force
    Write-Host ''
    if ($ExitCode -eq 0) {
        Write-Host "Build OK. Log: $Latest"
    } else {
        Write-Host "Build failed. Log: $Latest" -ForegroundColor Red
    }
}

exit $ExitCode
