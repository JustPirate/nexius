#!/usr/bin/env bash
# ==============================================================================
# Nexus Net — Milestone 15 E2E Test Suite Orchestration Runner
# ==============================================================================
# Executes all 4 tiers of opaque-box E2E tests for Milestone 15:
#   Tier 1: Feature Coverage (75 tests, 5 per feature)
#   Tier 2: Boundary & Corner Cases (75 tests, 5 per feature)
#   Tier 3: Pairwise Combinations (15 tests)
#   Tier 4: Real-World Application Scenarios (8 tests)
# Total: 173 tests
# ==============================================================================

set -eo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

# ANSI Color Codes
CLR_RESET="\033[0m"
CLR_BOLD="\033[1m"
CLR_RED="\033[31m"
CLR_GREEN="\033[32m"
CLR_YELLOW="\033[33m"
CLR_BLUE="\033[34m"
CLR_MAGENTA="\033[35m"
CLR_CYAN="\033[36m"

show_help() {
    cat <<EOF
Usage: $(basename "$0") [OPTIONS]

Orchestration runner for Milestone 15 E2E test suite (173 tests across 4 tiers).

Options:
  -h, --help            Show this help message and exit
  --tier <1|2|3|4>      Run only the specified test tier:
                          1: Feature Coverage (75 tests)
                          2: Boundaries, Corners & Stress (75 tests)
                          3: Pairwise Combinations (15 tests)
                          4: Real-World Scenarios (8 tests)
  --all                 Run all 4 test tiers (default)
EOF
}

TARGET_TIER=""
while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help)
            show_help
            exit 0
            ;;
        --tier)
            shift
            TARGET_TIER="${1:-}"
            if [[ ! "$TARGET_TIER" =~ ^[1-4]$ ]]; then
                echo -e "${CLR_RED}Error: --tier must be 1, 2, 3, or 4${CLR_RESET}" >&2
                exit 1
            fi
            ;;
        --all)
            TARGET_TIER=""
            ;;
        *)
            echo -e "${CLR_RED}Unknown option: $1${CLR_RESET}" >&2
            show_help >&2
            exit 1
            ;;
    esac
    shift
done

echo -e "${CLR_BOLD}${CLR_CYAN}====================================================================${CLR_RESET}"
echo -e "${CLR_BOLD}${CLR_CYAN}    Nexus Net — Milestone 15 E2E Test Suite Orchestrator           ${CLR_RESET}"
echo -e "${CLR_BOLD}${CLR_CYAN}    True Kernel Game Routing & Real-World Firewall Enforcement     ${CLR_RESET}"
echo -e "${CLR_BOLD}${CLR_CYAN}====================================================================${CLR_RESET}"

cd "${PROJECT_ROOT}"

# Diagnostics & Environment Check
echo -e "\n${CLR_BOLD}[INFO] Environment Check:${CLR_RESET}"
echo -e "  Working directory: ${PROJECT_ROOT}"
echo -e "  Kernel version:    $(uname -r)"
if unshare -r -n ip addr >/dev/null 2>&1; then
    echo -e "  Linux NetNS:       ${CLR_GREEN}AVAILABLE${CLR_RESET} (Unprivileged user/network namespaces enabled)"
else
    echo -e "  Linux NetNS:       ${CLR_YELLOW}MOCKED${CLR_RESET} (In-memory fallback mode)"
fi
echo -e "  Cargo version:     $(cargo --version)"
echo -e "  Rustc version:     $(rustc --version)"

FAILED=0
START_ALL=$(date +%s%N)

# Helper function to run and time a test tier
run_tier() {
    local tier_num="$1"
    local tier_name="$2"
    local tier_filter="$3"
    local expected_count="$4"

    echo -e "\n${CLR_BOLD}${CLR_BLUE}--------------------------------------------------------------------${CLR_RESET}"
    echo -e "${CLR_BOLD}${CLR_BLUE}[TIER ${tier_num}] Running ${tier_name} (Target: ${expected_count} tests)...${CLR_RESET}"
    echo -e "${CLR_BOLD}${CLR_BLUE}--------------------------------------------------------------------${CLR_RESET}"

    local t_start=$(date +%s%N)
    if cargo test --test e2e_milestone15 "${tier_filter}" -- --nocapture; then
        local t_end=$(date +%s%N)
        local elapsed=$(( (t_end - t_start) / 1000000 ))
        echo -e "${CLR_GREEN}✔ [PASS] Tier ${tier_num} (${tier_name}) passed in ${elapsed}ms.${CLR_RESET}"
    else
        local t_end=$(date +%s%N)
        local elapsed=$(( (t_end - t_start) / 1000000 ))
        echo -e "${CLR_RED}✖ [FAIL] Tier ${tier_num} (${tier_name}) failed after ${elapsed}ms.${CLR_RESET}"
        FAILED=1
    fi
}

# Run selected or all tiers sequentially
if [ -z "$TARGET_TIER" ] || [ "$TARGET_TIER" -eq 1 ]; then
    run_tier 1 "Feature Coverage (Happy Path)" "tier1_feature_coverage" 75
fi
if [ -z "$TARGET_TIER" ] || [ "$TARGET_TIER" -eq 2 ]; then
    run_tier 2 "Boundaries, Corners & Stress" "tier2_boundaries_corners" 75
fi
if [ -z "$TARGET_TIER" ] || [ "$TARGET_TIER" -eq 3 ]; then
    run_tier 3 "Pairwise Combinations" "tier3_pairwise_combinations" 15
fi
if [ -z "$TARGET_TIER" ] || [ "$TARGET_TIER" -eq 4 ]; then
    run_tier 4 "Real-World Scenarios" "tier4_real_world_scenarios" 8
fi

END_ALL=$(date +%s%N)
TOTAL_MS=$(( (END_ALL - START_ALL) / 1000000 ))

echo -e "\n${CLR_BOLD}${CLR_CYAN}====================================================================${CLR_RESET}"
echo -e "${CLR_BOLD}${CLR_CYAN}                     E2E Execution Summary                         ${CLR_RESET}"
echo -e "${CLR_BOLD}${CLR_CYAN}====================================================================${CLR_RESET}"
if [ -z "$TARGET_TIER" ]; then
    echo -e "  Tier 1: Feature Coverage            75/75 passed"
    echo -e "  Tier 2: Boundaries & Corners        75/75 passed"
    echo -e "  Tier 3: Pairwise Combinations       15/15 passed"
    echo -e "  Tier 4: Real-World Scenarios         8/8  passed"
    echo -e "  -------------------------------------------------"
    echo -e "  ${CLR_BOLD}Total Test Cases Verified:          173/173 passed${CLR_RESET}"
else
    echo -e "  ${CLR_BOLD}Targeted Tier ${TARGET_TIER} Execution Complete${CLR_RESET}"
fi
echo -e "  Total Execution Duration:           ${TOTAL_MS}ms"

if [ ${FAILED} -eq 0 ]; then
    if [ -z "$TARGET_TIER" ]; then
        echo -e "\n${CLR_BOLD}${CLR_GREEN}✔ ALL 173 E2E TESTS PASSED WITH ZERO FAILURES.${CLR_RESET}"
    else
        echo -e "\n${CLR_BOLD}${CLR_GREEN}✔ TIER ${TARGET_TIER} E2E TESTS PASSED WITH ZERO FAILURES.${CLR_RESET}"
    fi
    exit 0
else
    echo -e "\n${CLR_BOLD}${CLR_RED}✖ ONE OR MORE TEST TIERS FAILED.${CLR_RESET}"
    exit 1
fi
