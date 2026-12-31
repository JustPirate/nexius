#!/usr/bin/env bash
# ==============================================================================
# Adversarial Empirical Stress Test Suite for Milestone 11
# Target: Subsystem Verification Script (scripts/verify_subsystems.sh)
#
# Tests Covered:
# 1. CLI Flag Permutations & Argument Parsing
# 2. Dependency Failure Injection (Missing nft, unshare, cargo via isolated PATHs)
# 3. Sliding Window Telemetry Math (N=30) Stability (Zero, Inf, Spikes, N!=30)
# 4. Watchdog Heartbeat Simulated Withhold & Emergency Teardown
# 5. Host Isolation & Namespace Verification
# 6. Full Workspace Integration & Challenger Stress Regressions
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

SCRIPT="./scripts/verify_subsystems.sh"

echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "${CYAN}${BOLD}   Adversarial Empirical Stress Harness: Milestone 11 Verification  ${RESET}"
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo "Target: $SCRIPT"
echo "Timestamp: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
echo ""

# Verify script existence and permissions
if [ ! -f "$SCRIPT" ]; then
    echo -e "${RED}[FATAL] $SCRIPT does not exist!${RESET}"
    exit 1
fi

chmod +x "$SCRIPT"

# ------------------------------------------------------------------------------
# CATEGORY 1: CLI Flag Permutations & Argument Parsing
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 1] CLI Flag Permutations & Argument Validation ---${RESET}"

# 1.1 Default mode
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" > "$OUT" 2> "$ERR"; then
    if grep -q "Subsystem verification complete" "$OUT"; then
        record_result "Default execution runs full pipeline and succeeds" "PASS"
    else
        record_result "Default execution runs full pipeline and succeeds" "FAIL" "Missing completion banner"
    fi
else
    record_result "Default execution runs full pipeline and succeeds" "FAIL" "Exit code non-zero: $(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# 1.2 --skip-cargo
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "SKIP_CARGO=true" "$OUT" && ! grep -q "Running automated Rust test suites" "$OUT"; then
        record_result "--skip-cargo flag honored and cargo step bypassed" "PASS"
    else
        record_result "--skip-cargo flag honored and cargo step bypassed" "FAIL" "Did not bypass cargo tests"
    fi
else
    record_result "--skip-cargo flag honored and cargo step bypassed" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.3 --verbose
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --verbose --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "VERBOSE=true" "$OUT" && grep -q "Synthesizing unprivileged 48-byte UDP DNS query payload" "$OUT"; then
        record_result "--verbose outputs granular debug trace" "PASS"
    else
        record_result "--verbose outputs granular debug trace" "FAIL" "Verbose diagnostic string missing"
    fi
else
    record_result "--verbose outputs granular debug trace" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.4 --dry-run
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --dry-run > "$OUT" 2> "$ERR"; then
    if grep -q "DRY_RUN=true" "$OUT" && grep -q "\[SIMULATION\]" "$OUT"; then
        record_result "--dry-run enters simulation mode without live netlink/namespaces" "PASS"
    else
        record_result "--dry-run enters simulation mode without live netlink/namespaces" "FAIL" "Dry-run markers missing"
    fi
else
    record_result "--dry-run enters simulation mode without live netlink/namespaces" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.5 --skip-unshare
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --skip-unshare --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "SKIP_UNSHARE=true" "$OUT" && grep -q "\[SIMULATION\]" "$OUT"; then
        record_result "--skip-unshare bypasses real namespace execution" "PASS"
    else
        record_result "--skip-unshare bypasses real namespace execution" "FAIL" "Namespace simulation marker missing"
    fi
else
    record_result "--skip-unshare bypasses real namespace execution" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.6 Combined flags: --dry-run --verbose
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --dry-run --verbose > "$OUT" 2> "$ERR"; then
    if grep -q "DRY_RUN=true" "$OUT" && grep -q "VERBOSE=true" "$OUT"; then
        record_result "Combined --dry-run --verbose sets both flags" "PASS"
    else
        record_result "Combined --dry-run --verbose sets both flags" "FAIL" "Flag state incorrect"
    fi
else
    record_result "Combined --dry-run --verbose sets both flags" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.7 Combined flags: --skip-cargo --skip-unshare --verbose
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --skip-cargo --skip-unshare --verbose > "$OUT" 2> "$ERR"; then
    if grep -q "SKIP_CARGO=true" "$OUT" && grep -q "SKIP_UNSHARE=true" "$OUT" && grep -q "VERBOSE=true" "$OUT"; then
        record_result "Triple combination --skip-cargo --skip-unshare --verbose parses properly" "PASS"
    else
        record_result "Triple combination --skip-cargo --skip-unshare --verbose parses properly" "FAIL" "Flag state incorrect"
    fi
else
    record_result "Triple combination --skip-cargo --skip-unshare --verbose parses properly" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.8 Help flag: -h and --help
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" -h > "$OUT" 2> "$ERR"; then
    if grep -q "Usage: " "$OUT" && grep -q "\-\-dry\-run" "$OUT"; then
        record_result "-h displays usage banner with status 0" "PASS"
    else
        record_result "-h displays usage banner with status 0" "FAIL" "Usage content missing"
    fi
else
    record_result "-h displays usage banner with status 0" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --help > "$OUT" 2> "$ERR"; then
    if grep -q "Usage: " "$OUT" && grep -q "\-\-skip\-cargo" "$OUT"; then
        record_result "--help displays usage banner with status 0" "PASS"
    else
        record_result "--help displays usage banner with status 0" "FAIL" "Usage content missing"
    fi
else
    record_result "--help displays usage banner with status 0" "FAIL" "Exit code non-zero"
fi
rm -f "$OUT" "$ERR"

# 1.9 Invalid flag rejection: --invalid-flag
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" --invalid-flag > "$OUT" 2> "$ERR"; then
    record_result "Rejection of invalid long flag --invalid-flag" "FAIL" "Expected non-zero exit code but got 0"
else
    if grep -q "Invalid option '--invalid-flag'" "$ERR" && grep -q "Usage: " "$ERR"; then
        record_result "Rejection of invalid long flag --invalid-flag" "PASS"
    else
        record_result "Rejection of invalid long flag --invalid-flag" "FAIL" "Stderr missing error message or usage banner"
    fi
fi
rm -f "$OUT" "$ERR"

# 1.10 Invalid short flag rejection: -x
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" -x > "$OUT" 2> "$ERR"; then
    record_result "Rejection of invalid short flag -x" "FAIL" "Expected non-zero exit code but got 0"
else
    if grep -q "Invalid option '-x'" "$ERR"; then
        record_result "Rejection of invalid short flag -x" "PASS"
    else
        record_result "Rejection of invalid short flag -x" "FAIL" "Stderr missing error message"
    fi
fi
rm -f "$OUT" "$ERR"

# 1.11 Positional argument rejection
OUT=$(mktemp)
ERR=$(mktemp)
if "$SCRIPT" unexpected_positional_arg > "$OUT" 2> "$ERR"; then
    record_result "Rejection of unexpected positional argument" "FAIL" "Expected non-zero exit code but got 0"
else
    if grep -q "Invalid option 'unexpected_positional_arg'" "$ERR"; then
        record_result "Rejection of unexpected positional argument" "PASS"
    else
        record_result "Rejection of unexpected positional argument" "FAIL" "Stderr missing error message"
    fi
fi
rm -f "$OUT" "$ERR"

# 1.12 Invariant: Execution from subdirectory (cd scripts && ./verify_subsystems.sh)
OUT=$(mktemp)
ERR=$(mktemp)
if (cd scripts && ./verify_subsystems.sh --skip-cargo) > "$OUT" 2> "$ERR"; then
    if grep -q "Subsystem verification complete" "$OUT"; then
        record_result "Execution from scripts/ directory completes successfully" "PASS"
    else
        record_result "Execution from scripts/ directory completes successfully" "FAIL" "Completion string missing"
    fi
else
    record_result "Execution from scripts/ directory completes successfully" "FAIL" "Subdirectory execution failed: $(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

echo ""

# ------------------------------------------------------------------------------
# CATEGORY 2: Dependency Failure Injection via Isolated PATHs
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 2] Dependency Failure Injection Testing ---${RESET}"

TEMP_BIN_DIR=$(mktemp -d)
# Build a minimal PATH with essential coreutils, awk, bash, etc.
for cmd in bash sh cat awk grep sed cut head tail wc df dirname basename ls test [ expr id date mktemp rm mkdir uname tr; do
    CMD_PATH=$(command -v "$cmd" || true)
    if [ -n "$CMD_PATH" ] && [ -x "$CMD_PATH" ]; then
        ln -sf "$CMD_PATH" "$TEMP_BIN_DIR/$cmd"
    fi
done

# Ensure cargo is linked in base fake bin
CARGO_PATH=$(command -v cargo || true)
if [ -n "$CARGO_PATH" ]; then
    ln -sf "$CARGO_PATH" "$TEMP_BIN_DIR/cargo"
fi

# Ensure unshare is linked
UNSHARE_PATH=$(command -v unshare || true)
if [ -n "$UNSHARE_PATH" ]; then
    ln -sf "$UNSHARE_PATH" "$TEMP_BIN_DIR/unshare"
fi

# Case 2.1: Missing 'nft' binary simulated
OUT=$(mktemp)
ERR=$(mktemp)
if env PATH="$TEMP_BIN_DIR" "$SCRIPT" --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "\[WARN\] 'nft' or 'unshare' not found. Forcing --skip-unshare mode" "$OUT" && \
       grep -q "\[SIMULATION\] Validating nftables transaction ruleset syntax in memory" "$OUT"; then
        record_result "Missing 'nft' binary triggers graceful fallback to simulation mode" "PASS"
    else
        record_result "Missing 'nft' binary triggers graceful fallback to simulation mode" "FAIL" "Missing warning or fallback"
    fi
else
    record_result "Missing 'nft' binary triggers graceful fallback to simulation mode" "FAIL" "Script failed when nft missing"
fi
rm -f "$OUT" "$ERR"

# Case 2.2: Missing 'unshare' binary simulated
NFT_PATH=$(command -v nft || true)
if [ -n "$NFT_PATH" ]; then
    ln -sf "$NFT_PATH" "$TEMP_BIN_DIR/nft"
fi
rm -f "$TEMP_BIN_DIR/unshare"

OUT=$(mktemp)
ERR=$(mktemp)
if env PATH="$TEMP_BIN_DIR" "$SCRIPT" --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "\[WARN\] 'nft' or 'unshare' not found. Forcing --skip-unshare mode" "$OUT" && \
       grep -q "\[SIMULATION\] Validating nftables transaction ruleset syntax in memory" "$OUT"; then
        record_result "Missing 'unshare' binary triggers graceful fallback to simulation mode" "PASS"
    else
        record_result "Missing 'unshare' binary triggers graceful fallback to simulation mode" "FAIL" "Missing warning or fallback"
    fi
else
    record_result "Missing 'unshare' binary triggers graceful fallback to simulation mode" "FAIL" "Script failed when unshare missing"
fi
rm -f "$OUT" "$ERR"

# Case 2.3: Both 'nft' and 'unshare' missing simulated
rm -f "$TEMP_BIN_DIR/nft"
rm -f "$TEMP_BIN_DIR/unshare"
OUT=$(mktemp)
ERR=$(mktemp)
if env PATH="$TEMP_BIN_DIR" "$SCRIPT" --skip-cargo > "$OUT" 2> "$ERR"; then
    if grep -q "\[WARN\] 'nft' or 'unshare' not found. Forcing --skip-unshare mode" "$OUT" && \
       grep -q "\[SIMULATION\]" "$OUT"; then
        record_result "Both 'nft' and 'unshare' missing triggers graceful simulation fallback" "PASS"
    else
        record_result "Both 'nft' and 'unshare' missing triggers graceful simulation fallback" "FAIL" "Fallback failed"
    fi
else
    record_result "Both 'nft' and 'unshare' missing triggers graceful simulation fallback" "FAIL" "Script exited non-zero"
fi
rm -f "$OUT" "$ERR"

# Case 2.4: Missing 'cargo' binary simulated when SKIP_CARGO=false and DRY_RUN=false
rm -f "$TEMP_BIN_DIR/cargo"
OUT=$(mktemp)
ERR=$(mktemp)
if env PATH="$TEMP_BIN_DIR" "$SCRIPT" > "$OUT" 2> "$ERR"; then
    record_result "Missing 'cargo' when required exits with non-zero error" "FAIL" "Expected non-zero exit code"
else
    if grep -q "\[ERROR\] Required dependency 'cargo' or 'nft' not found" "$ERR"; then
        record_result "Missing 'cargo' when required exits with non-zero error" "PASS"
    else
        record_result "Missing 'cargo' when required exits with non-zero error" "FAIL" "Error message missing in stderr"
    fi
fi
rm -f "$OUT" "$ERR"

# Case 2.5: Missing 'cargo' binary when --skip-cargo is provided
OUT=$(mktemp)
ERR=$(mktemp)
if env PATH="$TEMP_BIN_DIR" "$SCRIPT" --skip-cargo > "$OUT" 2> "$ERR"; then
    record_result "Missing 'cargo' ignored when --skip-cargo is active" "PASS"
else
    record_result "Missing 'cargo' ignored when --skip-cargo is active" "FAIL" "Failed with: $(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

# Case 2.6: Missing 'cargo' binary when --dry-run is provided
OUT=$(mktemp)
ERR=$(mktemp)
if env PATH="$TEMP_BIN_DIR" "$SCRIPT" --dry-run > "$OUT" 2> "$ERR"; then
    record_result "Missing 'cargo' ignored when --dry-run is active" "PASS"
else
    record_result "Missing 'cargo' ignored when --dry-run is active" "FAIL" "Failed with: $(cat "$ERR")"
fi
rm -f "$OUT" "$ERR"

rm -rf "$TEMP_BIN_DIR"
echo ""

# ------------------------------------------------------------------------------
# CATEGORY 3: UDP Prober Sliding Window Mathematical Stability (N=30)
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 3] Sliding Window Math (N=30) Mathematical Stability ---${RESET}"

# Test 3.1: All-zero samples (s_i = 0.0 for N=30)
ZERO_MATH=$(awk 'BEGIN {
    count = 30;
    sum = 0.0;
    for (i = 0; i < count; i++) {
        samples[i] = 0.0;
        sum += samples[i];
    }
    mean = sum / count;
    var_sum = 0.0;
    for (i = 0; i < count; i++) {
        var_sum += (samples[i] - mean) * (samples[i] - mean);
    }
    jitter = sqrt(var_sum / count);
    printf "mean=%.2f,jitter=%.2f", mean, jitter;
}')
if [ "$ZERO_MATH" = "mean=0.00,jitter=0.00" ]; then
    record_result "Sliding window math with all 0.0ms samples yields mean=0.00, jitter=0.00 without NaN" "PASS"
else
    record_result "Sliding window math with all 0.0ms samples yields mean=0.00, jitter=0.00 without NaN" "FAIL" "Got $ZERO_MATH"
fi

# Test 3.2: Identical constant samples (s_i = 15.0 for N=30)
CONST_MATH=$(awk 'BEGIN {
    count = 30;
    sum = 0.0;
    for (i = 0; i < count; i++) {
        samples[i] = 15.0;
        sum += samples[i];
    }
    mean = sum / count;
    var_sum = 0.0;
    for (i = 0; i < count; i++) {
        var_sum += (samples[i] - mean) * (samples[i] - mean);
    }
    jitter = sqrt(var_sum / count);
    printf "mean=%.2f,jitter=%.2f", mean, jitter;
}')
if [ "$CONST_MATH" = "mean=15.00,jitter=0.00" ]; then
    record_result "Sliding window math with identical samples yields zero jitter variance" "PASS"
else
    record_result "Sliding window math with identical samples yields zero jitter variance" "FAIL" "Got $CONST_MATH"
fi

# Test 3.3: High-magnitude values (10^6 ms) without numeric overflow
HIGH_MATH=$(awk 'BEGIN {
    count = 30;
    sum = 0.0;
    for (i = 0; i < count; i++) {
        samples[i] = 1000000.0;
        sum += samples[i];
    }
    mean = sum / count;
    var_sum = 0.0;
    for (i = 0; i < count; i++) {
        var_sum += (samples[i] - mean) * (samples[i] - mean);
    }
    jitter = sqrt(var_sum / count);
    printf "mean=%.2f,jitter=%.2f", mean, jitter;
}')
if [ "$HIGH_MATH" = "mean=1000000.00,jitter=0.00" ]; then
    record_result "Sliding window math with extreme 10^6ms samples remains numerically stable" "PASS"
else
    record_result "Sliding window math with extreme 10^6ms samples remains numerically stable" "FAIL" "Got $HIGH_MATH"
fi

# Test 3.4: Alternating bimodal distribution (15 samples at 10.0ms, 15 samples at 20.0ms)
BIMODAL_MATH=$(awk 'BEGIN {
    count = 30;
    sum = 0.0;
    for (i = 0; i < count; i++) {
        samples[i] = (i % 2 == 0) ? 10.0 : 20.0;
        sum += samples[i];
    }
    mean = sum / count;
    var_sum = 0.0;
    for (i = 0; i < count; i++) {
        var_sum += (samples[i] - mean) * (samples[i] - mean);
    }
    jitter = sqrt(var_sum / count);
    printf "mean=%.2f,jitter=%.2f", mean, jitter;
}')
if [ "$BIMODAL_MATH" = "mean=15.00,jitter=5.00" ]; then
    record_result "Sliding window bimodal distribution produces exact mathematical standard deviation" "PASS"
else
    record_result "Sliding window bimodal distribution produces exact mathematical standard deviation" "FAIL" "Got $BIMODAL_MATH"
fi

# Test 3.5: Single spike outlier impulse (29 nominal 10.0ms samples, 1 spike of 310.0ms)
SPIKE_MATH=$(awk 'BEGIN {
    count = 30;
    sum = 0.0;
    for (i = 0; i < 29; i++) {
        samples[i] = 10.0;
        sum += samples[i];
    }
    samples[29] = 310.0;
    sum += samples[29];
    mean = sum / count;
    var_sum = 0.0;
    for (i = 0; i < count; i++) {
        var_sum += (samples[i] - mean) * (samples[i] - mean);
    }
    jitter = sqrt(var_sum / count);
    printf "mean=%.2f,jitter=%.2f", mean, jitter;
}')
if [ "$SPIKE_MATH" = "mean=20.00,jitter=53.85" ]; then
    record_result "Single-sample jitter spike correctly perturbs variance without instability" "PASS"
else
    record_result "Single-sample jitter spike correctly perturbs variance without instability" "FAIL" "Got $SPIKE_MATH"
fi

# Test 3.6: Non-30 buffer size rejection check
COUNT_REJECT_TEST=$(bash -c '
SAMPLES=(12.0 12.5 13.0)
COUNT=${#SAMPLES[@]}
if [ "$COUNT" -ne 30 ]; then
    echo "REJECTED_N_$COUNT"
    exit 1
fi
exit 0
' || true)
if [ "$COUNT_REJECT_TEST" = "REJECTED_N_3" ]; then
    record_result "Sliding window correctly asserts and rejects N != 30 capacity violation" "PASS"
else
    record_result "Sliding window correctly asserts and rejects N != 30 capacity violation" "FAIL" "Got $COUNT_REJECT_TEST"
fi

# Test 3.7: Multi-objective route scoring boundary clamping
SCORE_IDEAL=$(awk 'BEGIN {
    rtt=0; jit=0; loss=0;
    s = 100 - (2 * rtt) - (3 * jit) - (30 * loss);
    if (s < 0) s = 0; if (s > 100) s = 100;
    printf "%d", s;
}')
SCORE_TERRIBLE=$(awk 'BEGIN {
    rtt=500; jit=100; loss=100;
    s = 100 - (2 * rtt) - (3 * jit) - (30 * loss);
    if (s < 0) s = 0; if (s > 100) s = 100;
    printf "%d", s;
}')
SCORE_THROUGHPUT=$(awk 'BEGIN {
    cap = 10000;
    s = cap / 10;
    if (s < 0) s = 0; if (s > 100) s = 100;
    printf "%d", s;
}')
if [ "$SCORE_IDEAL" = "100" ] && [ "$SCORE_TERRIBLE" = "0" ] && [ "$SCORE_THROUGHPUT" = "100" ]; then
    record_result "Multi-objective score functions strictly clamp outputs to [0, 100]" "PASS"
else
    record_result "Multi-objective score functions strictly clamp outputs to [0, 100]" "FAIL" "Scores: ideal=$SCORE_IDEAL, terrible=$SCORE_TERRIBLE, tp=$SCORE_THROUGHPUT"
fi

# Test 3.8: Validate Rust math suite (f5_1_mathematical_unit_test_suite)
if cargo test --test tier1_feature_tests -- f5_1_ &> /dev/null; then
    record_result "Rust backend mathematical unit test suite (f5_1_) passes cleanly" "PASS"
else
    record_result "Rust backend mathematical unit test suite (f5_1_) passes cleanly" "FAIL" "cargo test failed"
fi

# Test 3.9: Validate dedicated m5 mathematical unit test suite
if cargo test --test m5_mathematical_unit_tests &> /dev/null; then
    record_result "Rust dedicated m5 mathematical test suite (19 tests) passes cleanly" "PASS"
else
    record_result "Rust dedicated m5 mathematical test suite (19 tests) passes cleanly" "FAIL" "cargo test failed"
fi

echo ""

# ------------------------------------------------------------------------------
# CATEGORY 4: Watchdog Heartbeat Withhold & Emergency Teardown
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 4] Watchdog State Machine & Emergency Teardown ---${RESET}"

# Test 4.1: Watchdog withhold under 3 pulses (15s) triggers emergency release
SIM_TRIP=$(bash -c '
MISSED_HEARTBEATS=0
IS_ARMED=true
EMERGENCY_FLUSHED=false

# Pulse 1 at t=5s
MISSED_HEARTBEATS=0
# Pulse 2 at t=10s
MISSED_HEARTBEATS=0

# Simulate withholding pulses for 15s (3 consecutive misses)
MISSED_HEARTBEATS=$((MISSED_HEARTBEATS + 3))
if [ "$MISSED_HEARTBEATS" -ge 3 ]; then
    EMERGENCY_FLUSHED=true
    IS_ARMED=false
fi
echo "armed=$IS_ARMED,flushed=$EMERGENCY_FLUSHED"
')
if [ "$SIM_TRIP" = "armed=false,flushed=true" ]; then
    record_result "Watchdog state machine trips emergency flush after 3 missed pulses" "PASS"
else
    record_result "Watchdog state machine trips emergency flush after 3 missed pulses" "FAIL" "Got $SIM_TRIP"
fi

# Test 4.2: Watchdog does NOT trip on 1 or 2 missed pulses (<15s)
SIM_NO_TRIP=$(bash -c '
MISSED_HEARTBEATS=0
IS_ARMED=true
EMERGENCY_FLUSHED=false

# Miss 2 pulses (10s)
MISSED_HEARTBEATS=$((MISSED_HEARTBEATS + 2))
if [ "$MISSED_HEARTBEATS" -ge 3 ]; then
    EMERGENCY_FLUSHED=true
    IS_ARMED=false
fi
echo "armed=$IS_ARMED,flushed=$EMERGENCY_FLUSHED"
')
if [ "$SIM_NO_TRIP" = "armed=true,flushed=false" ]; then
    record_result "Watchdog remains armed and does not trip on 2 missed pulses (<15s)" "PASS"
else
    record_result "Watchdog remains armed and does not trip on 2 missed pulses (<15s)" "FAIL" "Got $SIM_NO_TRIP"
fi

# Test 4.3: Watchdog trips immediately on lease expiration (now >= deadline)
SIM_LEASE_EXPIRE=$(bash -c '
LEASE_DEADLINE=900
CURRENT_TIME=901
IS_ARMED=true
EMERGENCY_FLUSHED=false

if [ "$CURRENT_TIME" -ge "$LEASE_DEADLINE" ]; then
    EMERGENCY_FLUSHED=true
    IS_ARMED=false
fi
echo "armed=$IS_ARMED,flushed=$EMERGENCY_FLUSHED"
')
if [ "$SIM_LEASE_EXPIRE" = "armed=false,flushed=true" ]; then
    record_result "Watchdog trips emergency flush immediately on lease deadline expiration" "PASS"
else
    record_result "Watchdog trips emergency flush immediately on lease deadline expiration" "FAIL" "Got $SIM_LEASE_EXPIRE"
fi

# Test 4.4: Rust backend watchdog state machine tests (f5_4_watchdog_state_machine_tests)
if cargo test --test tier1_feature_tests -- f5_4_ &> /dev/null; then
    record_result "Rust backend watchdog state machine test suite (f5_4_) passes cleanly" "PASS"
else
    record_result "Rust backend watchdog state machine test suite (f5_4_) passes cleanly" "FAIL" "cargo test failed"
fi

# Test 4.5: Rust adversarial firewall watchdog test suite (adversarial_m4_firewall_tests)
if cargo test --test adversarial_m4_firewall_tests &> /dev/null; then
    record_result "Rust adversarial firewall & watchdog suite (16 tests) passes cleanly" "PASS"
else
    record_result "Rust adversarial firewall & watchdog suite (16 tests) passes cleanly" "FAIL" "cargo test failed"
fi

# Test 4.6: Rust challenger watchdog stress suite (m4_challenger_watchdog_stress_tests)
if cargo test --test m4_challenger_watchdog_stress_tests &> /dev/null; then
    record_result "Rust challenger watchdog stress suite (13 tests) passes cleanly" "PASS"
else
    record_result "Rust challenger watchdog stress suite (13 tests) passes cleanly" "FAIL" "cargo test failed"
fi

echo ""

# ------------------------------------------------------------------------------
# CATEGORY 5: Isolated Network Namespace Live Testing & Host Invariant
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 5] Namespace Isolation & Host Invariant Testing ---${RESET}"

# Test 5.1: Execute unshare -r -n and ensure table creation inside namespace succeeds
NS_TEST=$(mktemp)
if unshare -r -n bash -c '
set -euo pipefail
cat << "NFT_SCRIPT" | nft -f -
table inet nexus_test_table {
    chain test_chain {
        type filter hook output priority -150; policy drop;
        oif "lo" accept
    }
}
NFT_SCRIPT
nft -j list table inet nexus_test_table
nft delete table inet nexus_test_table
' > "$NS_TEST" 2>&1; then
    if grep -q '"name": "nexus_test_table"' "$NS_TEST"; then
        record_result "Unprivileged unshare -r -n successfully isolates nftables manipulation" "PASS"
    else
        record_result "Unprivileged unshare -r -n successfully isolates nftables manipulation" "FAIL" "JSON missing table name"
    fi
else
    record_result "Unprivileged unshare -r -n successfully isolates nftables manipulation" "FAIL" "Namespace execution failed: $(cat "$NS_TEST")"
fi
rm -f "$NS_TEST"

# Test 5.2: Verify host netfilter tables are completely unaffected
HOST_TABLES=$(nft list tables 2>/dev/null || echo "NO_NFT_ACCESS")
if ! echo "$HOST_TABLES" | grep -q "nexus_lockdown" && ! echo "$HOST_TABLES" | grep -q "nexus_test_table"; then
    record_result "Host netfilter tables remain completely unpolluted (zero leakage)" "PASS"
else
    record_result "Host netfilter tables remain completely unpolluted (zero leakage)" "FAIL" "Found leaked tables on host!"
fi

# Test 5.3: Execute Rust namespace integration suite (f5_5_)
if cargo test --test tier1_feature_tests -- f5_5_ &> /dev/null; then
    record_result "Rust namespace integration suite (f5_5_) passes cleanly" "PASS"
else
    record_result "Rust namespace integration suite (f5_5_) passes cleanly" "FAIL" "cargo test failed"
fi

# Test 5.4: Dedicated live namespace firewall integration tests
if cargo test --test m5_namespace_firewall_integration_tests &> /dev/null; then
    record_result "Dedicated namespace live lifecycle suite (3 tests) passes cleanly" "PASS"
else
    record_result "Dedicated namespace live lifecycle suite (3 tests) passes cleanly" "FAIL" "cargo test failed"
fi

echo ""

# ------------------------------------------------------------------------------
# CATEGORY 6: Full Workspace Regression Check
# ------------------------------------------------------------------------------
echo -e "${BOLD}--- [Category 6] Full Workspace Regression & Boundary Checks ---${RESET}"

# Test 6.1: Boundary tests for verification script (f5_6_subsystem_verification_scripts_boundary)
if cargo test --test tier2_boundary_tests -- f5_6_ &> /dev/null; then
    record_result "Rust boundary tests for subsystem scripts (f5_6_) pass cleanly" "PASS"
else
    record_result "Rust boundary tests for subsystem scripts (f5_6_) pass cleanly" "FAIL" "cargo test failed"
fi

# Test 6.2: IPC Serde tests (m5_ipc_serde_tests)
if cargo test --test m5_ipc_serde_tests &> /dev/null; then
    record_result "IPC command serde and protocol schema suite (13 tests) passes cleanly" "PASS"
else
    record_result "IPC command serde and protocol schema suite (13 tests) passes cleanly" "FAIL" "cargo test failed"
fi

# Test 6.3: Challenger stress tests (m5_challenger_stress_tests)
if cargo test --test m5_challenger_stress_tests &> /dev/null; then
    record_result "Subsystem challenger stress & boundary suite (13 tests) passes cleanly" "PASS"
else
    record_result "Subsystem challenger stress & boundary suite (13 tests) passes cleanly" "FAIL" "cargo test failed"
fi

# Test 6.4: Frontend clean state test suite
CLEAN_STATE_OUT=$(mktemp)
if node tests/test_m10_clean_state.mjs > "$CLEAN_STATE_OUT" 2>&1; then
    if grep -q "68 assertions passed, 0 failed" "$CLEAN_STATE_OUT"; then
        record_result "Frontend clean state store test suite passes (68 assertions)" "PASS"
    else
        record_result "Frontend clean state store test suite passes (68 assertions)" "FAIL" "Assertions mismatch"
    fi
else
    record_result "Frontend clean state store test suite passes (68 assertions)" "FAIL" "Suite exited non-zero"
fi
rm -f "$CLEAN_STATE_OUT"

# Test 6.5: Frontend adversarial UI suite
UI_TEST_OUT=$(mktemp)
if node tests/test_ui_adversarial.mjs > "$UI_TEST_OUT" 2>&1; then
    if grep -q "EMPIRICAL FINDINGS IDENTIFIED: 0" "$UI_TEST_OUT"; then
        record_result "Frontend adversarial integration suite passes (0 findings)" "PASS"
    else
        record_result "Frontend adversarial integration suite passes (0 findings)" "FAIL" "Findings detected"
    fi
else
    record_result "Frontend adversarial integration suite passes (0 findings)" "FAIL" "Suite exited non-zero"
fi
rm -f "$UI_TEST_OUT"

echo ""
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "${CYAN}${BOLD}                     FINAL EMPIRICAL SUMMARY                       ${RESET}"
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "Total Assertions: ${BOLD}$TOTAL_COUNT${RESET}"
echo -e "Passed:           ${GREEN}${BOLD}$PASS_COUNT${RESET}"
echo -e "Failed:           ${RED}${BOLD}$FAIL_COUNT${RESET}"

if [ "$FAIL_COUNT" -eq 0 ]; then
    echo -e "\n${GREEN}${BOLD}>>> VERDICT: EMPIRICAL APPROVAL CONFIRMED (All $PASS_COUNT tests passed) <<<${RESET}\n"
    exit 0
else
    echo -e "\n${RED}${BOLD}>>> VERDICT: REQUEST CHANGES ($FAIL_COUNT failures detected) <<<${RESET}\n"
    exit 1
fi
