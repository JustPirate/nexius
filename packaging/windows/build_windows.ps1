# ==============================================================================
# Nexus Net — Windows Build & Packaging Script
# ==============================================================================
param(
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Definition
$RootDir = Split-Path -Parent (Split-Path -Parent $ScriptDir)
$DistDir = Join-Path $RootDir "dist\windows"

Write-Host "=== Building Nexus Net Windows Release v$Version ===" -ForegroundColor Cyan
Set-Location $RootDir

if (!(Test-Path $DistDir)) {
    New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
}

# 1. Build release binary with Cargo
Write-Host "--> Running cargo build --release..." -ForegroundColor Yellow
cargo build --release --manifest-path src-tauri\Cargo.toml

$TargetExe = Join-Path $RootDir "target\release\nexus-net.exe"
if (!(Test-Path $TargetExe)) {
    Write-Error "Build artifact missing: $TargetExe"
    exit 1
}

# 2. Compile NSIS installer if makensis is available
if (Get-Command "makensis" -ErrorAction SilentlyContinue) {
    Write-Host "--> Compiling NSIS setup package..." -ForegroundColor Green
    makensis "$ScriptDir\installer_nsis.nsi"
    Write-Host "Installer generated successfully in $DistDir" -ForegroundColor Green
} else {
    Write-Host "makensis not found in PATH; copying standalone portable exe..." -ForegroundColor Yellow
    Copy-Item $TargetExe -Destination "$DistDir\nexus-net-v$Version-portable.exe"
    Write-Host "Standalone binary copied to: $DistDir\nexus-net-v$Version-portable.exe" -ForegroundColor Green
}

Write-Host "=== Windows Build Completed Successfully ===" -ForegroundColor Cyan
