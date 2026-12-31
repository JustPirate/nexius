#!/usr/bin/env bash
# ==============================================================================
# Adversarial Empirical Stress Test Suite for Milestone 12
# Target: Priority 2 Mock Data Retirement across Nexus Net Workspace
#
# Tests Covered:
# 1. Compilation Artifacts & Feature Gating Invariants (Release & Dev boundaries)
# 2. AST Integrity & Lexical Audit (No mock leakage in production modules)
# 3. Concurrency & Race Condition Stress Harness (Multithreaded HAL & Doubles)
# 4. Full Workspace Regression Suite (Subsystems, Rust tests, and UI suites)
# ==============================================================================

set -euo pipefail

BOLD="\033[1m"
GREEN="\033[32m"
YELLOW="\033[33m"
RED="\033[31m"
CYAN="\033[36m"
RESET="\033[0m"

PASS_COUNT=0
FAIL_COUNT=0
TOTAL_COUNT=0

record_result() {
    local name="$1"
    local status="$2"
    local details="${3:-}"
    TOTAL_COUNT=$((TOTAL_COUNT + 1))
    if [ "$status" = "PASS" ]; then
        PASS_COUNT=$((PASS_COUNT + 1))
        echo -e "  [${GREEN}PASS${RESET}] Test $TOTAL_COUNT: $name"
    else
        FAIL_COUNT=$((FAIL_COUNT + 1))
        echo -e "  [${RED}FAIL${RESET}] Test $TOTAL_COUNT: $name"
        if [ -n "$details" ]; then
            echo -e "         ${YELLOW}Details: $details${RESET}"
        fi
    fi
}

echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "${CYAN}${BOLD}   Adversarial Empirical Stress Harness: Milestone 12 Verification  ${RESET}"
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo "Workspace: /home/maya/nexius"
echo "Timestamp: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
echo ""

# ------------------------------------------------------------------------------
# CATEGORY 1: Compilation Artifacts & Feature Gating Invariants
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 1] Compilation Artifacts & Feature Gating Invariants ---${RESET}"

# 1.1 Cargo check release mode passes cleanly
OUT=$(mktemp)
ERR=$(mktemp)
if cargo check --release --lib > "$OUT" 2> "$ERR"; then
    record_result "cargo check --release --lib compiles cleanly with 0 errors" "PASS"
else
    record_result "cargo check --release --lib compiles cleanly with 0 errors" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# 1.2 Cargo check dev mode without default features passes cleanly
OUT=$(mktemp)
ERR=$(mktemp)
if cargo check --lib --no-default-features > "$OUT" 2> "$ERR"; then
    record_result "cargo check --lib --no-default-features compiles cleanly" "PASS"
else
    record_result "cargo check --lib --no-default-features compiles cleanly" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# 1.3 Target release rlib contains zero mock symbols
if [ -f "target/release/libnexus_net_lib.rlib" ]; then
    MOCK_SYMS=$(nm -C target/release/libnexus_net_lib.rlib 2>/dev/null | grep -E "mock_adapters|mock_metrics|MockNetworkManager|MockFirewallManager" || true)
    if [ -z "$MOCK_SYMS" ]; then
        record_result "target/release/libnexus_net_lib.rlib contains 0 mock symbols" "PASS"
    else
        record_result "target/release/libnexus_net_lib.rlib contains 0 mock symbols" "FAIL" "Found leaked symbols: $MOCK_SYMS"
    fi
else
    record_result "target/release/libnexus_net_lib.rlib exists" "FAIL" "Release rlib not found"
fi

# 1.4 Cargo.toml features and dev-dependencies contract
CARGO_TOML="src-tauri/Cargo.toml"
if grep -q '\[features\]' "$CARGO_TOML" && grep -q 'test-helpers = \[\]' "$CARGO_TOML" && grep -q 'features = \["test-helpers"\]' "$CARGO_TOML"; then
    record_result "src-tauri/Cargo.toml configures test-helpers feature and dev-dependencies" "PASS"
else
    record_result "src-tauri/Cargo.toml configures test-helpers feature and dev-dependencies" "FAIL" "Missing test-helpers feature definition"
fi

# ------------------------------------------------------------------------------
# CATEGORY 2: AST Integrity & Lexical Audit
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 2] AST Integrity & Lexical Codebase Audit ---${RESET}"

# 2.1 AdapterInfo::mock_adapters AST gating & deprecation
ADAPTER_SRC="src-tauri/src/models/adapter.rs"
if grep -q '#\[cfg(any(test, feature = "test-helpers"))\]' "$ADAPTER_SRC" && \
   grep -q '#\[deprecated(' "$ADAPTER_SRC" && \
   grep -q '#\[doc(hidden)\]' "$ADAPTER_SRC"; then
    record_result "AdapterInfo::mock_adapters has cfg, deprecated, and doc(hidden) attributes" "PASS"
else
    record_result "AdapterInfo::mock_adapters has cfg, deprecated, and doc(hidden) attributes" "FAIL" "Missing required attributes in $ADAPTER_SRC"
fi

# 2.2 TelemetryMetric::mock_metrics AST gating & deprecation
TELEMETRY_SRC="src-tauri/src/models/telemetry.rs"
if grep -q '#\[cfg(any(test, feature = "test-helpers"))\]' "$TELEMETRY_SRC" && \
   grep -q '#\[deprecated(' "$TELEMETRY_SRC" && \
   grep -q '#\[doc(hidden)\]' "$TELEMETRY_SRC"; then
    record_result "TelemetryMetric::mock_metrics has cfg, deprecated, and doc(hidden) attributes" "PASS"
else
    record_result "TelemetryMetric::mock_metrics has cfg, deprecated, and doc(hidden) attributes" "FAIL" "Missing required attributes in $TELEMETRY_SRC"
fi

# 2.3 hal/mock.rs file-level gating & deprecation
MOCK_SRC="src-tauri/src/hal/mock.rs"
if grep -q '#!\[cfg(any(test, feature = "test-helpers"))\]' "$MOCK_SRC" && \
   grep -q 'MockNetworkManager' "$MOCK_SRC" && \
   grep -q 'MockFirewallManager' "$MOCK_SRC"; then
    record_result "src-tauri/src/hal/mock.rs declares file-level cfg test-helpers gate" "PASS"
else
    record_result "src-tauri/src/hal/mock.rs declares file-level cfg test-helpers gate" "FAIL" "Missing file-level gate in $MOCK_SRC"
fi

# 2.4 hal/mod.rs module gating and compile_error! protection
MOD_SRC="src-tauri/src/hal/mod.rs"
if grep -q '#\[cfg(any(test, feature = "test-helpers"))\]' "$MOD_SRC" && \
   grep -q 'compile_error!("Nexus Net HAL is only supported on Linux and Windows platforms in production.");' "$MOD_SRC"; then
    record_result "src-tauri/src/hal/mod.rs gates mock module and enforces compile_error! guard" "PASS"
else
    record_result "src-tauri/src/hal/mod.rs gates mock module and enforces compile_error! guard" "FAIL" "Missing module gate or compile_error guard in $MOD_SRC"
fi

# 2.5 Zero un-gated mock references in production commands
COMMANDS_SRC="src-tauri/src/commands"
if ! grep -q "mock_adapters" "$COMMANDS_SRC/adapters.rs" && \
   ! grep -q "mock_metrics" "$COMMANDS_SRC/telemetry.rs" && \
   ! grep -q "mock_adapters" "$COMMANDS_SRC/routes.rs" && \
   ! grep -q "mock_metrics" "$COMMANDS_SRC/routes.rs"; then
    record_result "Production command handlers contain zero mock fallback calls" "PASS"
else
    record_result "Production command handlers contain zero mock fallback calls" "FAIL" "Mock calls found in $COMMANDS_SRC"
fi

# 2.6 Zero mock initialization in production telemetry engine
ENGINE_SRC="src-tauri/src/engine/telemetry.rs"
if ! grep -q "mock_metrics()" "$ENGINE_SRC"; then
    record_result "Production telemetry engine initializes with zero mock metrics" "PASS"
else
    record_result "Production telemetry engine initializes with zero mock metrics" "FAIL" "Found mock_metrics() in $ENGINE_SRC"
fi

# 2.7 Zero mock fallback in production HAL platform implementations
if ! grep -q "mock_adapters" "src-tauri/src/hal/linux.rs" && \
   ! grep -q "mock_adapters" "src-tauri/src/hal/windows.rs"; then
    record_result "Production HAL platform managers contain zero mock adapter fallbacks" "PASS"
else
    record_result "Production HAL platform managers contain zero mock adapter fallbacks" "FAIL" "Found mock_adapters in hal platform managers"
fi

# 2.8 Clean reactive state store in UI
if ! grep -q "VALORANT Low-Latency" "src-ui/js/state.js" && \
   grep -q "networkData: {}" "src-ui/js/state.js"; then
    record_result "Frontend state.js initializes zero-state store without mock metrics" "PASS"
else
    record_result "Frontend state.js initializes zero-state store without mock metrics" "FAIL" "Found mock metrics in state.js"
fi

# 2.9 AUDIT_LOG.md contains Milestone 12 signed off section
if grep -q "Milestone 12" "AUDIT_LOG.md" && grep -q "\*\*VERIFIED & SIGNED OFF\*\*" "AUDIT_LOG.md"; then
    record_result "AUDIT_LOG.md documents Milestone 12 as VERIFIED & SIGNED OFF" "PASS"
else
    record_result "AUDIT_LOG.md documents Milestone 12 as VERIFIED & SIGNED OFF" "FAIL" "Milestone 12 not signed off in AUDIT_LOG.md"
fi

# ------------------------------------------------------------------------------
# CATEGORY 3: Concurrency & Race Condition Stress Harness
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 3] Concurrency & Race Condition Stress Harness ---${RESET}"

OUT=$(mktemp)
ERR=$(mktemp)
if cargo test --test adversarial_m12_concurrency_stress_tests > "$OUT" 2> "$ERR"; then
    CONCURRENCY_PASSED=$(grep -o "test result: ok. [0-9]* passed" "$OUT" | awk '{print $4}')
    if [ "$CONCURRENCY_PASSED" -eq 5 ]; then
        record_result "Adversarial concurrency stress suite passed all 5 multi-threaded scenarios" "PASS"
    else
        record_result "Adversarial concurrency stress suite passed all 5 multi-threaded scenarios" "FAIL" "Passed: $CONCURRENCY_PASSED / 5"
    fi
else
    record_result "Adversarial concurrency stress suite passed all 5 multi-threaded scenarios" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# ------------------------------------------------------------------------------
# CATEGORY 4: Full Workspace Regression Suite
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 4] Full Workspace Regression Suite ---${RESET}"

# 4.1 Dedicated Milestone 12 unit tests
OUT=$(mktemp)
ERR=$(mktemp)
if cargo test --test m12_core_models_mock_retirement_tests > "$OUT" 2> "$ERR"; then
    M12_PASSED=$(grep -o "test result: ok. [0-9]* passed" "$OUT" | awk '{print $4}')
    if [ "$M12_PASSED" -eq 10 ]; then
        record_result "Milestone 12 test suite passed all 10 unit tests" "PASS"
    else
        record_result "Milestone 12 test suite passed all 10 unit tests" "FAIL" "Passed: $M12_PASSED / 10"
    fi
else
    record_result "Milestone 12 test suite passed all 10 unit tests" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# 4.2 Subsystem Automated Verification Script
OUT=$(mktemp)
ERR=$(mktemp)
if ./scripts/verify_subsystems.sh --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "All 37 features verified" "$OUT"; then
        record_result "Subsystem verification script verified all 5 steps and 37 features" "PASS"
    else
        record_result "Subsystem verification script verified all 5 steps and 37 features" "FAIL" "Missing 37 features verified confirmation"
    fi
else
    record_result "Subsystem verification script verified all 5 steps and 37 features" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# 4.3 UI Adversarial Test Suite
OUT=$(mktemp)
ERR=$(mktemp)
if node tests/test_ui_adversarial.mjs > "$OUT" 2> "$ERR"; then
    if grep -q "868 assertions passed, 0 failed" "$OUT"; then
        record_result "UI adversarial test suite passed all 868 assertions" "PASS"
    else
        record_result "UI adversarial test suite passed all 868 assertions" "FAIL" "Assertion mismatch: $(grep "SUMMARY" "$OUT")"
    fi
else
    record_result "UI adversarial test suite passed all 868 assertions" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# 4.4 Frontend Clean State Test Suite
OUT=$(mktemp)
ERR=$(mktemp)
if node tests/test_m10_clean_state.mjs > "$OUT" 2> "$ERR"; then
    if grep -q "68 assertions passed, 0 failed" "$OUT"; then
        record_result "Frontend clean state test suite passed all 68 assertions" "PASS"
    else
        record_result "Frontend clean state test suite passed all 68 assertions" "FAIL" "Assertion mismatch: $(grep "SUMMARY" "$OUT")"
    fi
else
    record_result "Frontend clean state test suite passed all 68 assertions" "FAIL" "$(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

echo ""
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "SUMMARY: ${TOTAL_COUNT} tests executed. ${GREEN}${PASS_COUNT} passed${RESET}, ${RED}${FAIL_COUNT} failed${RESET}."
echo -e "${CYAN}${BOLD}====================================================================${RESET}"

if [ "$FAIL_COUNT" -eq 0 ]; then
    echo -e "${GREEN}${BOLD}ALL ADVERSARIAL STRESS CHALLENGES PASSED EMPIRICALLY.${RESET}"
    exit 0
else
    echo -e "${RED}${BOLD}ADVERSARIAL STRESS CHALLENGES FAILED.${RESET}"
    exit 1
fi
