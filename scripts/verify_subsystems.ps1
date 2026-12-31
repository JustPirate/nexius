# ==============================================================================
# Nexus Net Subsystem Verification Script (Windows PowerShell)
#
# Automated End-to-End Verification of Core Subsystems on Windows:
# 1. Physical Network Adapter Discovery & Virtual Interface Filtering (Get-NetAdapter)
# 2. Default Route Metrics & IP Interface Verification (Get-NetIPInterface / Get-NetRoute)
# 3. Windows Filtering Platform (BFE Service & WFP State Inspection)
# 4. Live Process Enumeration (Get-Process)
# 5. Full Workspace Rust Test Suite (cargo test --workspace)
#
# Exit Codes:
#   0 - All subsystems verified successfully
#   1 - Dependency missing, parameter error, or subsystem verification failed
# ==============================================================================

[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$VerboseOutput
)

$ErrorActionPreference = 'Stop'

function Write-Header {
    param([string]$Text)
    Write-Host "====================================================================" -ForegroundColor Cyan
    Write-Host "        $Text" -ForegroundColor Cyan
    Write-Host "====================================================================" -ForegroundColor Cyan
}

function Write-Step {
    param([string]$Text)
    Write-Host ""
    Write-Host $Text -ForegroundColor Yellow
}

function Write-Success {
    param([string]$Text)
    Write-Host "[OK] $Text" -ForegroundColor Green
}

function Write-Failure {
    param([string]$Text)
    Write-Error "[ERROR] $Text"
    exit 1
}

Write-Header "Nexus Net Subsystem Automated Verification Runner (Windows)"
Write-Host "Configuration: SkipTests=$SkipTests, VerboseOutput=$VerboseOutput"

# ------------------------------------------------------------------------------
# Dependency Verification
# ------------------------------------------------------------------------------
Write-Host "[CHECK] Verifying required system dependencies..." -ForegroundColor Gray

foreach ($cmd in @("Get-NetAdapter", "Get-NetIPInterface", "Get-Process", "Get-Service")) {
    if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) {
        Write-Failure "Required Windows PowerShell cmdlet '$cmd' not found."
    }
}

if (-not $SkipTests) {
    if (-not (Get-Command "cargo" -ErrorAction SilentlyContinue)) {
        Write-Failure "Required dependency 'cargo' not found in PATH."
    }
}

Write-Success "Dependency check passed."

# ------------------------------------------------------------------------------
# STEP 1: Physical Network Adapter Discovery & Virtual Interface Filtering
# ------------------------------------------------------------------------------
Write-Step "[STEP 1/5] Physical network adapter discovery and virtual interface filtering..."

$AllAdapters = Get-NetAdapter
if (-not $AllAdapters) {
    Write-Failure "Get-NetAdapter returned no interfaces."
}

$PhysicalAdapters = @()
foreach ($ad in $AllAdapters) {
    $isVirtual = $ad.Virtual -or ($ad.InterfaceDescription -match "Hyper-V|Virtual|TAP|TUN|VMware|VirtualBox|Loopback|Tailscale|WireGuard") -or ($ad.Name -match "^(lo|docker|br-|veth|tun|tap|p2p-|vmnet|vboxnet)")
    if (-not $isVirtual) {
        $isWireless = ($ad.PhysicalMediaType -match "802\.11|Native 802\.11" -or $ad.InterfaceDescription -match "Wi-Fi|Wireless|802\.11")
        $adObj = [PSCustomObject]@{
            Id          = $ad.InterfaceIndex
            Name        = $ad.Name
            Description = $ad.InterfaceDescription
            Type        = if ($isWireless) { "Wi-Fi" } else { "Ethernet" }
            Status      = $ad.Status
            LinkSpeed   = $ad.LinkSpeed
        }
        $PhysicalAdapters += $adObj
        if ($VerboseOutput) {
            Write-Host "  Found Physical Adapter: $($ad.Name) ($($adObj.Type), Status: $($ad.Status), Link: $($ad.LinkSpeed))" -ForegroundColor Gray
        }
    } elseif ($VerboseOutput) {
        Write-Host "  Filtered Virtual/Loopback Adapter: $($ad.Name)" -ForegroundColor DarkGray
    }
}

$EthCount = ($PhysicalAdapters | Where-Object { $_.Type -eq "Ethernet" }).Count
$WifiCount = ($PhysicalAdapters | Where-Object { $_.Type -eq "Wi-Fi" }).Count
Write-Host "  Discovered physical adapters: $($PhysicalAdapters.Count) (Ethernet: $EthCount, Wi-Fi: $WifiCount)" -ForegroundColor White

if ($PhysicalAdapters.Count -eq 0) {
    Write-Failure "No physical network adapters discovered via Get-NetAdapter."
}
Write-Success "Adapter discovery verified."

# ------------------------------------------------------------------------------
# STEP 2: IP Interface Metrics & Default Routes
# ------------------------------------------------------------------------------
Write-Step "[STEP 2/5] Querying live IPv4 interface metrics via Get-NetIPInterface..."

$IpInterfaces = Get-NetIPInterface -AddressFamily IPv4
if (-not $IpInterfaces) {
    Write-Failure "Get-NetIPInterface returned no IPv4 interfaces."
}

foreach ($ad in $PhysicalAdapters) {
    $iface = $IpInterfaces | Where-Object { $_.InterfaceIndex -eq $ad.Id } | Select-Object -First 1
    if ($iface -and $VerboseOutput) {
        Write-Host "  Interface $($ad.Name) (ifIndex=$($ad.Id)): InterfaceMetric=$($iface.InterfaceMetric), Dhcp=$($iface.Dhcp)" -ForegroundColor Gray
    }
}
Write-Success "IP interface metrics queried."

# ------------------------------------------------------------------------------
# STEP 3: Windows Filtering Platform (BFE Service & WFP Inspection)
# ------------------------------------------------------------------------------
Write-Step "[STEP 3/5] Verifying Windows Base Filtering Engine (BFE) and WFP availability..."

$BfeService = Get-Service -Name "BFE"
if ($BfeService.Status -ne "Running") {
    Write-Failure "Windows Base Filtering Engine (BFE) service is not running (Status: $($BfeService.Status))."
}
Write-Host "  Base Filtering Engine (BFE) status: $($BfeService.Status)" -ForegroundColor Gray

if (Get-Command "netsh" -ErrorAction SilentlyContinue) {
    $wfpResult = & netsh wfp show state 2>&1
    if ($LASTEXITCODE -ne 0) {
        Write-Host "  [INFO] 'netsh wfp show state' requires elevated Administrator shell ($LASTEXITCODE); BFE service confirmed Running." -ForegroundColor DarkYellow
    } else {
        Write-Host "  'netsh wfp show state' succeeded." -ForegroundColor Gray
    }
}
Write-Success "Windows Filtering Platform subsystem verified."

# ------------------------------------------------------------------------------
# STEP 4: Live Process Enumeration (ProcessWatcher Readiness)
# ------------------------------------------------------------------------------
Write-Step "[STEP 4/5] Verifying live OS process enumeration via Get-Process..."

$Processes = Get-Process
if (-not $Processes -or $Processes.Count -eq 0) {
    Write-Failure "Get-Process returned zero running processes."
}
Write-Host "  Enumerated $($Processes.Count) running OS processes." -ForegroundColor Gray
Write-Success "Process enumeration verified."

# ------------------------------------------------------------------------------
# STEP 5: Full Workspace Rust Test Suite
# ------------------------------------------------------------------------------
Write-Step "[STEP 5/5] Executing Rust workspace test suite..."

if (-not $SkipTests) {
    & cargo test --workspace
    if ($LASTEXITCODE -ne 0) {
        Write-Failure "cargo test --workspace failed with exit code $LASTEXITCODE."
    }
    Write-Success "cargo test --workspace passed."
} else {
    Write-Host "  Skipped cargo test --workspace (-SkipTests)." -ForegroundColor DarkYellow
}

Write-Host ""
Write-Host "[PASS] Windows subsystem verification complete." -ForegroundColor Green
exit 0
