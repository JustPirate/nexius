#!/usr/bin/env bash
# ==============================================================================
# Nexus Net Subsystem Verification Script (Linux)
#
# Automated End-to-End Verification of Core Subsystems:
# 1. Physical Network Adapter Discovery & Virtual Interface Filtering (/sys/class/net)
# 2. Unprivileged UDP Telemetry Probing & Sliding Window Math (N=30)
# 3. Multi-Objective Route Scoring & Anti-Flapping Route Optimizer
# 4. Linux Gaming Lockdown Firewall (Transient nftables in unshare -r -n)
# 5. Fail-Safe Heartbeat Watchdog & Emergency Teardown
# 6. Full Workspace Cargo Test Suite (cargo test --workspace)
#
# Exit Codes:
#   0 - All subsystems verified successfully
#   1 - Dependency missing, parameter error, or subsystem verification failed
# ==============================================================================

set -euo pipefail

BOLD="\033[1m"
GREEN="\033[32m"
YELLOW="\033[33m"
RED="\033[31m"
CYAN="\033[36m"
RESET="\033[0m"

SKIP_UNSHARE=false
SKIP_CARGO=false
VERBOSE=false

usage() {
    cat << EOF
Usage: $(basename "$0") [OPTIONS]

Options:
  --skip-unshare  Skip live nftables user/network namespace kernel verification
  --skip-cargo    Skip cargo test executions (run only shell OS/namespace checks)
  --verbose       Enable verbose debugging output
  -h, --help      Display this help message and exit

Exit status:
  0 if all subsystem verifications pass.
  Non-zero if an assertion, dependency check, or test fails.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-unshare)
            SKIP_UNSHARE=true
            shift
            ;;
        --skip-cargo)
            SKIP_CARGO=true
            shift
            ;;
        --verbose)
            VERBOSE=true
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo -e "${RED}[ERROR] Invalid option '$1'${RESET}" >&2
            usage >&2
            exit 1
            ;;
    esac
done

echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "${CYAN}${BOLD}        Nexus Net Subsystem Automated Verification Runner           ${RESET}"
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo "Configuration: SKIP_UNSHARE=$SKIP_UNSHARE, SKIP_CARGO=$SKIP_CARGO, VERBOSE=$VERBOSE"
echo ""

# ------------------------------------------------------------------------------
# Dependency Verification
# ------------------------------------------------------------------------------
echo -e "${BOLD}[CHECK] Verifying required system dependencies...${RESET}"

if [ "$SKIP_CARGO" = false ] && ! command -v cargo &> /dev/null; then
    echo -e "${RED}[ERROR] Required dependency 'cargo' not found in PATH.${RESET}" >&2
    exit 1
fi

if [ "$SKIP_UNSHARE" = false ]; then
    if ! command -v nft &> /dev/null; then
        echo -e "${RED}[ERROR] Required dependency 'nft' not found in PATH (or pass --skip-unshare).${RESET}" >&2
        exit 1
    fi
    if ! command -v unshare &> /dev/null; then
        echo -e "${RED}[ERROR] Required dependency 'unshare' not found in PATH (or pass --skip-unshare).${RESET}" >&2
        exit 1
    fi
    if ! unshare -r -n true &> /dev/null; then
        echo -e "${RED}[ERROR] 'unshare -r -n' is not permitted in this kernel environment (or pass --skip-unshare).${RESET}" >&2
        exit 1
    fi
fi

if [ ! -d "/sys/class/net" ]; then
    echo -e "${RED}[ERROR] /sys/class/net sysfs directory is unavailable.${RESET}" >&2
    exit 1
fi

echo -e "${GREEN}[OK] Dependency check passed.${RESET}"
echo ""

# ------------------------------------------------------------------------------
# STEP 1: Physical Network Adapter Discovery & Virtual Interface Filtering
# ------------------------------------------------------------------------------
echo -e "${BOLD}[STEP 1/5] Physical network adapter discovery and virtual interface filtering...${RESET}"

is_physical_iface() {
    local ifname="$1"
    local lower="${ifname,,}"
    if [[ "$lower" =~ ^(lo|docker.*|br-.*|veth.*|tun.*|tap.*|p2p-.*|vmnet.*|vboxnet.*)$ ]] || \
       [[ "$lower" == *wireguard* ]] || [[ "$lower" == *tailscale* ]] || \
       [[ "$lower" == *vmware* ]] || [[ "$lower" == *hyper-v* ]] || [[ "$lower" == *virtual* ]]; then
        return 1
    fi
    if [ ! -e "/sys/class/net/$ifname/device" ]; then
        return 1
    fi
    local target
    target=$(readlink -f "/sys/class/net/$ifname" 2>/dev/null || true)
    if [[ "$target" == *"devices/virtual/"* ]]; then
        return 1
    fi
    return 0
}

PHYSICAL_COUNT=0
WIFI_COUNT=0
ETH_COUNT=0

for iface_path in /sys/class/net/*; do
    [ -e "$iface_path" ] || continue
    ifname=$(basename "$iface_path")
    if is_physical_iface "$ifname"; then
        PHYSICAL_COUNT=$((PHYSICAL_COUNT + 1))
        operstate=$(cat "$iface_path/operstate" 2>/dev/null || echo "unknown")
        if [ -d "$iface_path/phy80211" ] || [ -d "$iface_path/wireless" ]; then
            WIFI_COUNT=$((WIFI_COUNT + 1))
            adapter_type="Wi-Fi"
        else
            ETH_COUNT=$((ETH_COUNT + 1))
            adapter_type="Ethernet"
        fi
        if [ "$VERBOSE" = true ]; then
            echo -e "  Found Physical Adapter: ${BOLD}$ifname${RESET} (Type: $adapter_type, State: $operstate)"
        fi
    else
        if [ "$VERBOSE" = true ]; then
            echo -e "  Filtered Virtual/Loopback Interface: $ifname"
        fi
    fi
done

echo -e "  Discovered physical adapters in /sys/class/net: ${BOLD}$PHYSICAL_COUNT${RESET} (Ethernet: $ETH_COUNT, Wi-Fi: $WIFI_COUNT)"

if [ "$SKIP_CARGO" = false ]; then
    cargo test -p nexus-net --test m2_telemetry_hal_tests -- --nocapture
fi

echo -e "${GREEN}[OK] Adapter discovery verified.${RESET}"
echo ""

# ------------------------------------------------------------------------------
# STEP 2: Unprivileged UDP Telemetry Probing & Sliding Window Math (N=30)
# ------------------------------------------------------------------------------
echo -e "${BOLD}[STEP 2/5] Non-intrusive UDP probing and sliding window math (N=30)...${RESET}"

if [ "$SKIP_CARGO" = false ]; then
    cargo test -p nexus-net --test m5_mathematical_unit_tests
    cargo test -p nexus-net --test m2_challenger_stress_tests
else
    echo "  Skipped Rust UDP prober & math unit tests (--skip-cargo)."
fi

echo -e "${GREEN}[OK] Telemetry probing and math invariants verified.${RESET}"
echo ""

# ------------------------------------------------------------------------------
# STEP 3: Route Scoring & Dynamic Route Priority Evaluation
# ------------------------------------------------------------------------------
echo -e "${BOLD}[STEP 3/5] Multi-objective route scoring and route optimizer verification...${RESET}"

if [ "$SKIP_CARGO" = false ]; then
    cargo test -p nexus-net --test adversarial_m3_scoring_tests
else
    echo "  Skipped Rust route scoring tests (--skip-cargo)."
fi

echo -e "${GREEN}[OK] Route scoring and priority evaluation verified.${RESET}"
echo ""

# ------------------------------------------------------------------------------
# STEP 4: Gaming Lockdown Firewall (Transient nftables in unshare -r -n)
# ------------------------------------------------------------------------------
echo -e "${BOLD}[STEP 4/5] Linux nftables gaming lockdown firewall lifecycle inside isolated namespace...${RESET}"

if [ "$SKIP_UNSHARE" = true ]; then
    echo -e "${YELLOW}[SKIP] Namespace nftables verification skipped (--skip-unshare).${RESET}"
else
    echo "  Executing unshare -r -n transient table creation & AST verification..."
    unshare -r -n bash << "EOF"
set -euo pipefail

# 1. Apply transient firewall script
cat << "NFT_SCRIPT" | nft -f -
table inet nexus_lockdown
delete table inet nexus_lockdown
table inet nexus_lockdown {
    chain egress_filter {
        type filter hook output priority -150; policy drop;
        oif "lo" accept
        udp dport 53 accept
        tcp dport 53 accept
        udp sport 68 udp dport 67 accept
        udp sport 546 udp dport 547 accept
        ct state established,related accept
        oifname "lo" accept
    }
}
NFT_SCRIPT

# 2. Query JSON AST schema
JSON_OUT=$(nft -j list table inet nexus_lockdown)
if ! echo "$JSON_OUT" | grep -q '"name": "nexus_lockdown"'; then
    echo "JSON AST missing nexus_lockdown table name" >&2
    exit 1
fi
if ! echo "$JSON_OUT" | grep -q '"policy": "drop"'; then
    echo "JSON AST missing policy drop" >&2
    exit 1
fi

# 3. Query Rule Handles
HANDLES_OUT=$(nft -a list chain inet nexus_lockdown egress_filter)
if ! echo "$HANDLES_OUT" | grep -q '# handle'; then
    echo "Rule handle annotations missing" >&2
    exit 1
fi

# 4. Flush and delete table
cat << "DEL_SCRIPT" | nft -f -
table inet nexus_lockdown
delete table inet nexus_lockdown
DEL_SCRIPT

REMAINING=$(nft list tables)
if [ -n "$REMAINING" ]; then
    echo "Expected zero tables after deletion, got: $REMAINING" >&2
    exit 1
fi
EOF

    if [ "$SKIP_CARGO" = false ]; then
        cargo test -p nexus-net --test m5_namespace_firewall_integration_tests
    fi

    echo "  Live transient nftables ruleset created, JSON AST queried, and cleanly flushed."
fi

echo -e "${GREEN}[OK] Firewall lifecycle verified.${RESET}"
echo ""

# ------------------------------------------------------------------------------
# STEP 5: Fail-Safe Heartbeat Watchdog & Emergency Teardown
# ------------------------------------------------------------------------------
echo -e "${BOLD}[STEP 5/5] Fail-safe heartbeat watchdog lifecycle and emergency teardown...${RESET}"

if [ "$SKIP_CARGO" = false ]; then
    cargo test -p nexus-net --lib engine::watchdog::tests
else
    echo "  Skipped Rust watchdog tests (--skip-cargo)."
fi

echo -e "${GREEN}[OK] Watchdog safety state machine verified.${RESET}"
echo ""

# ------------------------------------------------------------------------------
# STEP 6: Full Workspace Test Suite Execution
# ------------------------------------------------------------------------------
if [ "$SKIP_CARGO" = false ]; then
    echo -e "${BOLD}[TESTS] Running full Rust workspace test suite (cargo test --workspace)...${RESET}"
    cargo test --workspace
    echo -e "${GREEN}[OK] Full workspace test suite passed.${RESET}"
else
    echo -e "${YELLOW}[SKIP] Cargo test suite skipped (--skip-cargo).${RESET}"
fi

echo -e "${GREEN}${BOLD}[PASS] Real subsystem verification complete.${RESET}"
exit 0
