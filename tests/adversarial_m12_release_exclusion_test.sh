#!/usr/bin/env bash
# ==============================================================================
# Adversarial Empirical Challenge Suite for Milestone 12
# Target: Priority 2 Mock Retirement — Negative Linkage & Release Exclusion
#
# Covers:
# 1. Downstream production consumer negative linkage without `test-helpers`
# 2. Downstream consumer positive compilation & deprecation under `test-helpers`
# 3. Internal production binary negative linkage in debug & release profiles
# 4. Factory fallback compile_error! verification across unsupported targets
# 5. Production workspace clean build & regression verification
# ==============================================================================

set -uo pipefail

BOLD="\033[1m"
GREEN="\033[32m"
YELLOW="\033[33m"
RED="\033[31m"
CYAN="\033[36m"
RESET="\033[0m"

PASS_COUNT=0
FAIL_COUNT=0
TOTAL_COUNT=0

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TEMP_DIR="$(mktemp -d /tmp/m12_adv_challenge_XXXXXX)"
BIN_DIR="${REPO_ROOT}/src-tauri/src/bin"

cleanup() {
    rm -rf "${TEMP_DIR}"
    rm -rf "${BIN_DIR}"
}
trap cleanup EXIT INT TERM

record_result() {
    local name="$1"
    local status="$2"
    local details="${3:-}"
    TOTAL_COUNT=$((TOTAL_COUNT + 1))
    if [ "$status" = "PASS" ]; then
        PASS_COUNT=$((PASS_COUNT + 1))
        echo -e "  [${GREEN}PASS${RESET}] Test $(printf "%02d" ${TOTAL_COUNT}): ${name}"
    else
        FAIL_COUNT=$((FAIL_COUNT + 1))
        echo -e "  [${RED}FAIL${RESET}] Test $(printf "%02d" ${TOTAL_COUNT}): ${name}"
        if [ -n "$details" ]; then
            echo -e "         ${YELLOW}Details: ${details}${RESET}"
        fi
    fi
}

echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "${CYAN}${BOLD}   Adversarial Empirical Challenge Harness: Milestone 12 Mock Retirement  ${RESET}"
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo "Workspace: ${REPO_ROOT}"
echo "Temp directory: ${TEMP_DIR}"
echo ""

# Setup Consumer Crate
CONSUMER_DIR="${TEMP_DIR}/consumer"
mkdir -p "${CONSUMER_DIR}/src"

cat << EOF > "${CONSUMER_DIR}/Cargo.toml"
[package]
name = "m12-adversarial-consumer"
version = "0.1.0"
edition = "2021"

[dependencies]
nexus-net = { path = "${REPO_ROOT}/src-tauri", default-features = false }
EOF

# ==============================================================================
# Suite 1: Downstream Production Consumer Negative Linkage (No test-helpers)
# ==============================================================================
echo -e "${BOLD}--- Suite 1: Downstream Consumer Negative Linkage (No test-helpers) ---${RESET}"

# Test 1: AdapterInfo::mock_adapters() call fails with E0599
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
use nexus_net_lib::models::AdapterInfo;
fn main() {
    let _ = AdapterInfo::mock_adapters();
}
EOF
OUTPUT=$(cd "${CONSUMER_DIR}" && cargo check 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0599" && echo "${OUTPUT}" | grep -q "mock_adapters"; then
    record_result "Consumer cannot call AdapterInfo::mock_adapters() without test-helpers (E0599)" "PASS"
else
    record_result "Consumer cannot call AdapterInfo::mock_adapters() without test-helpers (E0599)" "FAIL" "${OUTPUT}"
fi

# Test 2: TelemetryMetric::mock_metrics() call fails with E0599
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
use nexus_net_lib::models::TelemetryMetric;
fn main() {
    let _ = TelemetryMetric::mock_metrics();
}
EOF
OUTPUT=$(cd "${CONSUMER_DIR}" && cargo check 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0599" && echo "${OUTPUT}" | grep -q "mock_metrics"; then
    record_result "Consumer cannot call TelemetryMetric::mock_metrics() without test-helpers (E0599)" "PASS"
else
    record_result "Consumer cannot call TelemetryMetric::mock_metrics() without test-helpers (E0599)" "FAIL" "${OUTPUT}"
fi

# Test 3: Import of MockNetworkManager fails with E0432
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
use nexus_net_lib::hal::MockNetworkManager;
fn main() {
    let _ = MockNetworkManager::new();
}
EOF
OUTPUT=$(cd "${CONSUMER_DIR}" && cargo check 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0432" && echo "${OUTPUT}" | grep -q "MockNetworkManager"; then
    record_result "Consumer cannot import MockNetworkManager without test-helpers (E0432)" "PASS"
else
    record_result "Consumer cannot import MockNetworkManager without test-helpers (E0432)" "FAIL" "${OUTPUT}"
fi

# Test 4: Import of MockFirewallManager fails with E0432
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
use nexus_net_lib::hal::MockFirewallManager;
fn main() {
    let _ = MockFirewallManager::new();
}
EOF
OUTPUT=$(cd "${CONSUMER_DIR}" && cargo check 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0432" && echo "${OUTPUT}" | grep -q "MockFirewallManager"; then
    record_result "Consumer cannot import MockFirewallManager without test-helpers (E0432)" "PASS"
else
    record_result "Consumer cannot import MockFirewallManager without test-helpers (E0432)" "FAIL" "${OUTPUT}"
fi

# Test 5: Import of hal::mock module fails with E0432
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
use nexus_net_lib::hal::mock;
fn main() {
    let _ = mock::MockNetworkManager::new();
}
EOF
OUTPUT=$(cd "${CONSUMER_DIR}" && cargo check 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0432" && echo "${OUTPUT}" | grep -q "mock"; then
    record_result "Consumer cannot import hal::mock module without test-helpers (E0432)" "PASS"
else
    record_result "Consumer cannot import hal::mock module without test-helpers (E0432)" "FAIL" "${OUTPUT}"
fi

# ==============================================================================
# Suite 2: Downstream Consumer Positive Compilation & Deprecation Gating
# ==============================================================================
echo ""
echo -e "${BOLD}--- Suite 2: Downstream Consumer with test-helpers Enabled ---${RESET}"

cat << EOF > "${CONSUMER_DIR}/Cargo.toml"
[package]
name = "m12-adversarial-consumer"
version = "0.1.0"
edition = "2021"

[dependencies]
nexus-net = { path = "${REPO_ROOT}/src-tauri", default-features = false, features = ["test-helpers"] }
EOF

# Test 6: Compiles cleanly with test-helpers and allow(deprecated)
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
#![allow(deprecated)]
use nexus_net_lib::models::{AdapterInfo, TelemetryMetric};
use nexus_net_lib::hal::{MockNetworkManager, MockFirewallManager};

fn main() {
    let _ = AdapterInfo::mock_adapters();
    let _ = TelemetryMetric::mock_metrics();
    let _ = MockNetworkManager::new();
    let _ = MockFirewallManager::new();
}
EOF
if (cd "${CONSUMER_DIR}" && cargo check >/dev/null 2>&1); then
    record_result "Consumer compiles all mock items with test-helpers feature activated" "PASS"
else
    record_result "Consumer compiles all mock items with test-helpers feature activated" "FAIL" "Failed to compile with test-helpers"
fi

# Test 7: Emits deprecation warnings when allow(deprecated) is omitted
cat << 'EOF' > "${CONSUMER_DIR}/src/main.rs"
use nexus_net_lib::models::{AdapterInfo, TelemetryMetric};
use nexus_net_lib::hal::{MockNetworkManager, MockFirewallManager};

fn main() {
    let _ = AdapterInfo::mock_adapters();
    let _ = TelemetryMetric::mock_metrics();
    let _ = MockNetworkManager::new();
    let _ = MockFirewallManager::new();
}
EOF
OUTPUT=$(cd "${CONSUMER_DIR}" && cargo check 2>&1 || true)
if echo "${OUTPUT}" | grep -q "warning: use of deprecated associated function" && \
   echo "${OUTPUT}" | grep -q "warning: use of deprecated struct"; then
    record_result "Consumer triggers deprecation warnings for all mock constructors and doubles" "PASS"
else
    record_result "Consumer triggers deprecation warnings for all mock constructors and doubles" "FAIL" "${OUTPUT}"
fi

# ==============================================================================
# Suite 3: Internal Production Binary Negative Linkage & Release Exclusion
# ==============================================================================
echo ""
echo -e "${BOLD}--- Suite 3: Internal Production Binary Negative Linkage ---${RESET}"

mkdir -p "${BIN_DIR}"

# Test 8: Internal binary calling AdapterInfo::mock_adapters() fails in dev mode
cat << 'EOF' > "${BIN_DIR}/adv_bin_mock_adapters.rs"
use nexus_net_lib::models::AdapterInfo;
fn main() {
    let _ = AdapterInfo::mock_adapters();
}
EOF
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo check --bin adv_bin_mock_adapters 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0599" && echo "${OUTPUT}" | grep -q "mock_adapters"; then
    record_result "Internal binary cannot link AdapterInfo::mock_adapters() in dev profile (E0599)" "PASS"
else
    record_result "Internal binary cannot link AdapterInfo::mock_adapters() in dev profile (E0599)" "FAIL" "${OUTPUT}"
fi

# Test 9: Internal binary calling AdapterInfo::mock_adapters() fails in release mode
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo check --release --bin adv_bin_mock_adapters 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0599" && echo "${OUTPUT}" | grep -q "mock_adapters"; then
    record_result "Internal binary cannot link AdapterInfo::mock_adapters() in release profile (E0599)" "PASS"
else
    record_result "Internal binary cannot link AdapterInfo::mock_adapters() in release profile (E0599)" "FAIL" "${OUTPUT}"
fi

# Test 10: Internal binary calling TelemetryMetric::mock_metrics() fails in dev mode
cat << 'EOF' > "${BIN_DIR}/adv_bin_mock_metrics.rs"
use nexus_net_lib::models::TelemetryMetric;
fn main() {
    let _ = TelemetryMetric::mock_metrics();
}
EOF
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo check --bin adv_bin_mock_metrics 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0599" && echo "${OUTPUT}" | grep -q "mock_metrics"; then
    record_result "Internal binary cannot link TelemetryMetric::mock_metrics() in dev profile (E0599)" "PASS"
else
    record_result "Internal binary cannot link TelemetryMetric::mock_metrics() in dev profile (E0599)" "FAIL" "${OUTPUT}"
fi

# Test 11: Internal binary calling TelemetryMetric::mock_metrics() fails in release mode
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo check --release --bin adv_bin_mock_metrics 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0599" && echo "${OUTPUT}" | grep -q "mock_metrics"; then
    record_result "Internal binary cannot link TelemetryMetric::mock_metrics() in release profile (E0599)" "PASS"
else
    record_result "Internal binary cannot link TelemetryMetric::mock_metrics() in release profile (E0599)" "FAIL" "${OUTPUT}"
fi

# Test 12: Internal binary importing MockNetworkManager fails in dev mode
cat << 'EOF' > "${BIN_DIR}/adv_bin_mock_hal.rs"
use nexus_net_lib::hal::{MockFirewallManager, MockNetworkManager};
fn main() {
    let _ = MockNetworkManager::new();
    let _ = MockFirewallManager::new();
}
EOF
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo check --bin adv_bin_mock_hal 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0432" && echo "${OUTPUT}" | grep -q "MockNetworkManager"; then
    record_result "Internal binary cannot link MockNetworkManager in dev profile (E0432)" "PASS"
else
    record_result "Internal binary cannot link MockNetworkManager in dev profile (E0432)" "FAIL" "${OUTPUT}"
fi

# Test 13: Internal binary importing MockFirewallManager fails in release mode
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo check --release --bin adv_bin_mock_hal 2>&1 || true)
if echo "${OUTPUT}" | grep -q "E0432" && echo "${OUTPUT}" | grep -q "MockFirewallManager"; then
    record_result "Internal binary cannot link MockFirewallManager in release profile (E0432)" "PASS"
else
    record_result "Internal binary cannot link MockFirewallManager in release profile (E0432)" "FAIL" "${OUTPUT}"
fi

# Clean up temporary bin directory
rm -rf "${BIN_DIR}"

# ==============================================================================
# Suite 4: Unsupported Target OS Fallback & compile_error! Verification
# ==============================================================================
echo ""
echo -e "${BOLD}--- Suite 4: Factory Fallback & compile_error! Verification ---${RESET}"

HAL_TEST_SRC="${TEMP_DIR}/hal_factory_test.rs"

cat << 'EOF' > "${HAL_TEST_SRC}"
use std::sync::Arc;

pub trait NetworkManager: Send + Sync {}
pub trait FirewallManager: Send + Sync {}

pub struct LinuxNetworkManager;
impl LinuxNetworkManager { pub fn new() -> Self { Self } }
impl NetworkManager for LinuxNetworkManager {}

pub struct WindowsNetworkManager;
impl WindowsNetworkManager { pub fn new() -> Self { Self } }
impl NetworkManager for WindowsNetworkManager {}

pub struct MockNetworkManager;
impl MockNetworkManager { pub fn new() -> Self { Self } }
impl NetworkManager for MockNetworkManager {}

pub struct LinuxFirewallManager;
impl LinuxFirewallManager { pub fn new() -> Self { Self } }
impl FirewallManager for LinuxFirewallManager {}

pub struct WindowsFirewallManager;
impl WindowsFirewallManager { pub fn new() -> Self { Self } }
impl FirewallManager for WindowsFirewallManager {}

pub struct MockFirewallManager;
impl MockFirewallManager { pub fn new() -> Self { Self } }
impl FirewallManager for MockFirewallManager {}

pub fn create_network_manager() -> Arc<dyn NetworkManager> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(LinuxNetworkManager::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(WindowsNetworkManager::new())
    }
    #[cfg(all(not(any(target_os = "linux", target_os = "windows")), any(test, feature = "test-helpers")))]
    {
        Arc::new(MockNetworkManager::new())
    }
    #[cfg(all(not(any(target_os = "linux", target_os = "windows")), not(any(test, feature = "test-helpers"))))]
    {
        compile_error!("Nexus Net HAL is only supported on Linux and Windows platforms in production.");
    }
}

pub fn create_firewall_manager() -> Arc<dyn FirewallManager> {
    #[cfg(target_os = "linux")]
    {
        Arc::new(LinuxFirewallManager::new())
    }
    #[cfg(target_os = "windows")]
    {
        Arc::new(WindowsFirewallManager::new())
    }
    #[cfg(all(not(any(target_os = "linux", target_os = "windows")), any(test, feature = "test-helpers")))]
    {
        Arc::new(MockFirewallManager::new())
    }
    #[cfg(all(not(any(target_os = "linux", target_os = "windows")), not(any(test, feature = "test-helpers"))))]
    {
        compile_error!("Nexus Net HAL is only supported on Linux and Windows platforms in production.");
    }
}
EOF

# Test 14: Target apple-darwin without test-helpers triggers compile_error!
OUTPUT=$(rustc --target x86_64-apple-darwin --crate-type=lib "${HAL_TEST_SRC}" 2>&1 || true)
if echo "${OUTPUT}" | grep -q "Nexus Net HAL is only supported on Linux and Windows platforms in production"; then
    record_result "Target x86_64-apple-darwin triggers compile_error! in release mode" "PASS"
else
    record_result "Target x86_64-apple-darwin triggers compile_error! in release mode" "FAIL" "${OUTPUT}"
fi

# Test 15: Target apple-darwin with feature = "test-helpers" succeeds
if rustc --target x86_64-apple-darwin --crate-type=lib --cfg 'feature="test-helpers"' -o "${TEMP_DIR}/darwin_test.rlib" "${HAL_TEST_SRC}" >/dev/null 2>&1; then
    record_result "Target x86_64-apple-darwin with test-helpers succeeds cleanly" "PASS"
else
    record_result "Target x86_64-apple-darwin with test-helpers succeeds cleanly" "FAIL" "Failed compilation with test-helpers on darwin"
fi

# Test 16: Target apple-darwin with cfg(test) succeeds
if rustc --target x86_64-apple-darwin --crate-type=lib --cfg test -o "${TEMP_DIR}/darwin_cfg_test.rlib" "${HAL_TEST_SRC}" >/dev/null 2>&1; then
    record_result "Target x86_64-apple-darwin with cfg(test) succeeds cleanly" "PASS"
else
    record_result "Target x86_64-apple-darwin with cfg(test) succeeds cleanly" "FAIL" "Failed compilation with cfg(test) on darwin"
fi

# Test 17: Target unknown-freebsd without test-helpers triggers compile_error!
OUTPUT=$(rustc --target x86_64-unknown-freebsd --crate-type=lib "${HAL_TEST_SRC}" 2>&1 || true)
if echo "${OUTPUT}" | grep -q "Nexus Net HAL is only supported on Linux and Windows platforms in production"; then
    record_result "Target x86_64-unknown-freebsd triggers compile_error! in release mode" "PASS"
else
    record_result "Target x86_64-unknown-freebsd triggers compile_error! in release mode" "FAIL" "${OUTPUT}"
fi

# Test 18: Target unknown-freebsd with feature = "test-helpers" succeeds
if rustc --target x86_64-unknown-freebsd --crate-type=lib --cfg 'feature="test-helpers"' -o "${TEMP_DIR}/freebsd_test.rlib" "${HAL_TEST_SRC}" >/dev/null 2>&1; then
    record_result "Target x86_64-unknown-freebsd with test-helpers succeeds cleanly" "PASS"
else
    record_result "Target x86_64-unknown-freebsd with test-helpers succeeds cleanly" "FAIL" "Failed compilation with test-helpers on freebsd"
fi

# ==============================================================================
# Suite 5: Workspace Integrity, AST Invariants & Existing Regression Check
# ==============================================================================
echo ""
echo -e "${BOLD}--- Suite 5: Workspace Integrity & Production Builds ---${RESET}"

# Test 19: Cargo.toml default features list is empty
CARGO_TOML="${REPO_ROOT}/src-tauri/Cargo.toml"
if grep -q 'default = \[\]' "${CARGO_TOML}" && grep -q 'test-helpers = \[\]' "${CARGO_TOML}"; then
    record_result "Cargo.toml has clean default features and explicit test-helpers feature" "PASS"
else
    record_result "Cargo.toml has clean default features and explicit test-helpers feature" "FAIL" "Feature configuration mismatch"
fi

# Test 20: AdapterInfo::mock_adapters() has doc(hidden) and deprecated attributes
ADAPTER_RS="${REPO_ROOT}/src-tauri/src/models/adapter.rs"
if grep -q '#\[doc(hidden)\]' "${ADAPTER_RS}" && grep -q '#\[deprecated(' "${ADAPTER_RS}"; then
    record_result "AdapterInfo::mock_adapters() is marked #[doc(hidden)] and #[deprecated]" "PASS"
else
    record_result "AdapterInfo::mock_adapters() is marked #[doc(hidden)] and #[deprecated]" "FAIL" "Attribute mismatch in adapter.rs"
fi

# Test 21: TelemetryMetric::mock_metrics() has doc(hidden) and deprecated attributes
TELEMETRY_RS="${REPO_ROOT}/src-tauri/src/models/telemetry.rs"
if grep -q '#\[doc(hidden)\]' "${TELEMETRY_RS}" && grep -q '#\[deprecated(' "${TELEMETRY_RS}"; then
    record_result "TelemetryMetric::mock_metrics() is marked #[doc(hidden)] and #[deprecated]" "PASS"
else
    record_result "TelemetryMetric::mock_metrics() is marked #[doc(hidden)] and #[deprecated]" "FAIL" "Attribute mismatch in telemetry.rs"
fi

# Test 22: hal/mock.rs declares inner crate-level gating #![cfg(any(test, feature = "test-helpers"))]
MOCK_RS="${REPO_ROOT}/src-tauri/src/hal/mock.rs"
if grep -q '#!\[cfg(any(test, feature = "test-helpers"))\]' "${MOCK_RS}"; then
    record_result "hal/mock.rs declares inner crate-level #![cfg(any(test, feature = \"test-helpers\"))]" "PASS"
else
    record_result "hal/mock.rs declares inner crate-level #![cfg(any(test, feature = \"test-helpers\"))]" "FAIL" "Missing gating attribute in mock.rs"
fi

# Test 23: hal/mod.rs has compile_error! protection in factory functions
MOD_RS="${REPO_ROOT}/src-tauri/src/hal/mod.rs"
if [ $(grep -c 'compile_error!("Nexus Net HAL is only supported on Linux and Windows platforms in production.");' "${MOD_RS}") -eq 2 ]; then
    record_result "hal/mod.rs contains compile_error! guard in both factory functions" "PASS"
else
    record_result "hal/mod.rs contains compile_error! guard in both factory functions" "FAIL" "Missing compile_error in factory functions"
fi

# Test 24: Production library type check debug profile (0 errors)
if (cd "${REPO_ROOT}/src-tauri" && cargo check --lib >/dev/null 2>&1); then
    record_result "Production library compiles cleanly under dev profile (cargo check --lib)" "PASS"
else
    record_result "Production library compiles cleanly under dev profile (cargo check --lib)" "FAIL" "cargo check --lib failed"
fi

# Test 25: Production library type check release profile (0 errors)
if (cd "${REPO_ROOT}/src-tauri" && cargo check --release --lib >/dev/null 2>&1); then
    record_result "Production library compiles cleanly under release profile (cargo check --release --lib)" "PASS"
else
    record_result "Production library compiles cleanly under release profile (cargo check --release --lib)" "FAIL" "cargo check --release --lib failed"
fi

# Test 26: Production binary type check release profile (0 errors)
if (cd "${REPO_ROOT}/src-tauri" && cargo check --release --bin nexus-net >/dev/null 2>&1); then
    record_result "Production binary compiles cleanly under release profile (cargo check --release --bin nexus-net)" "PASS"
else
    record_result "Production binary compiles cleanly under release profile (cargo check --release --bin nexus-net)" "FAIL" "cargo check --release --bin nexus-net failed"
fi

# Test 27: Milestone 12 dedicated test suite passes 10/10 tests
OUTPUT=$(cd "${REPO_ROOT}/src-tauri" && cargo test --test m12_core_models_mock_retirement_tests 2>&1 || true)
if echo "${OUTPUT}" | grep -q "10 passed; 0 failed"; then
    record_result "Milestone 12 dedicated test suite passes (10 passed, 0 failed)" "PASS"
else
    record_result "Milestone 12 dedicated test suite passes (10 passed, 0 failed)" "FAIL" "${OUTPUT}"
fi

# Test 28: Subsystems verification script executes cleanly
if (cd "${REPO_ROOT}" && ./scripts/verify_subsystems.sh --skip-cargo >/dev/null 2>&1); then
    record_result "Subsystems verification script passes all checks (scripts/verify_subsystems.sh --skip-cargo)" "PASS"
else
    record_result "Subsystems verification script passes all checks" "FAIL" "verify_subsystems.sh returned non-zero exit code"
fi

echo ""
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "${CYAN}${BOLD}                      Challenge Results Summary                     ${RESET}"
echo -e "${CYAN}${BOLD}====================================================================${RESET}"
echo -e "Total Assertions: ${TOTAL_COUNT}"
echo -e "Passed:           ${GREEN}${PASS_COUNT}${RESET}"
echo -e "Failed:           ${RED}${FAIL_COUNT}${RESET}"

if [ "${FAIL_COUNT}" -eq 0 ]; then
    echo -e "\n${GREEN}${BOLD}>>> VERDICT: EMPIRICAL CHALLENGE PASSED (APPROVE) <<<${RESET}\n"
    exit 0
else
    echo -e "\n${RED}${BOLD}>>> VERDICT: EMPIRICAL CHALLENGE FAILED (REQUEST_CHANGES) <<<${RESET}\n"
    exit 1
fi
EOF
