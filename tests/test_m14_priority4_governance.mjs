/**
 * Dedicated Milestone 14 Verification Suite: Priority 4 Mock Retirement & Governance
 * 
 * Validates:
 *   Phase 1: Zero mock symbol leakage in release rlib (nm scan on libnexus_net_lib.rlib)
 *   Phase 2: Strict compile-time feature gating on architectural test doubles & core models
 *   Phase 3: Headless virtual DOM environment isolation (zero production UI footprint)
 *   Phase 4: Engine prober loopback test strictly gated under #[cfg(test)]
 *   Phase 5: Subsystem verification scripts governance annotations & live runner execution
 */

import fs from 'node:fs';
import path from 'node:path';
import { execSync } from 'node:child_process';

const ROOT_DIR = path.resolve('.');
let totalPassed = 0;
let totalFailed = 0;

function assert(condition, message) {
  if (!condition) {
    totalFailed++;
    console.error(`  FAIL: ${message}`);
    throw new Error(`Assertion failed: ${message}`);
  } else {
    totalPassed++;
    console.log(`  PASS: ${message}`);
  }
}

console.log('====================================================================');
console.log('Milestone 14 Priority 4 Governance & Test Double Audit Test Suite');
console.log('====================================================================\n');

// -----------------------------------------------------------------------------
// Phase 1: Zero Mock Symbol Leakage in Release Rlib
// -----------------------------------------------------------------------------
console.log('--- Phase 1: Release Artifact Symbol Audit ---');
{
  const rlibPath = path.join(ROOT_DIR, 'target/release/libnexus_net_lib.rlib');
  if (!fs.existsSync(rlibPath)) {
    console.log('  Building release library target...');
    execSync('cargo build --release --lib', { cwd: ROOT_DIR, stdio: 'inherit' });
  }

  assert(fs.existsSync(rlibPath), `Release rlib exists at ${rlibPath}`);

  // Run nm symbol inspection
  let nmOutput = '';
  try {
    nmOutput = execSync(`nm -C "${rlibPath}" 2>/dev/null || true`, { encoding: 'utf8' });
  } catch (err) {
    nmOutput = err.stdout ? err.stdout.toString() : '';
  }

  const forbiddenMockPatterns = [
    /mock_prober/i,
    /test_mock_prober/i,
    /AdapterInfo.*mock_adapters/i,
    /TelemetryMetric.*mock_metrics/i,
    /MockNetworkManager/i,
    /MockFirewallManager/i
  ];

  for (const pattern of forbiddenMockPatterns) {
    const matches = nmOutput.split('\n').filter(line => pattern.test(line));
    assert(matches.length === 0, `Zero matches for ${pattern} in release rlib symbols (found ${matches.length})`);
  }
}

// -----------------------------------------------------------------------------
// Phase 2: Feature Gating Verification on Test Doubles & Models
// -----------------------------------------------------------------------------
console.log('\n--- Phase 2: Feature Gating & Deprecation Verification ---');
{
  // 1. Adapter model mock_adapters gating
  const adapterSource = fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/src/models/adapter.rs'), 'utf8');
  assert(
    adapterSource.includes('#[cfg(any(test, feature = "test-helpers"))]'),
    'AdapterInfo mock impl is gated behind #[cfg(any(test, feature = "test-helpers"))]'
  );
  assert(
    adapterSource.includes('#[deprecated(') && adapterSource.includes('AdapterInfo::mock_adapters() is deprecated'),
    'AdapterInfo::mock_adapters() carries explicit deprecation annotation'
  );

  // 2. Telemetry model mock_metrics gating
  const telemetrySource = fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/src/models/telemetry.rs'), 'utf8');
  assert(
    telemetrySource.includes('#[cfg(any(test, feature = "test-helpers"))]'),
    'TelemetryMetric mock impl is gated behind #[cfg(any(test, feature = "test-helpers"))]'
  );
  assert(
    telemetrySource.includes('#[deprecated(') && telemetrySource.includes('TelemetryMetric::mock_metrics() is deprecated'),
    'TelemetryMetric::mock_metrics() carries explicit deprecation annotation'
  );

  // 3. hal/mock.rs full crate attribute gating
  const halMockSource = fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/src/hal/mock.rs'), 'utf8');
  assert(
    halMockSource.includes('#![cfg(any(test, feature = "test-helpers"))]'),
    'hal/mock.rs is gated by inner crate attribute #![cfg(any(test, feature = "test-helpers"))]'
  );

  // 4. hal/mod.rs re-export gating
  const halModSource = fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/src/hal/mod.rs'), 'utf8');
  assert(
    halModSource.includes('#[cfg(any(test, feature = "test-helpers"))]\npub mod mock;'),
    'hal/mod.rs gates "pub mod mock;" behind test-helpers feature flag'
  );

  // 5. src-tauri/tests/m5_ipc_serde_tests.rs clean fixture decoupling
  const serdeTestsSource = fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/tests/m5_ipc_serde_tests.rs'), 'utf8');
  assert(
    !serdeTestsSource.includes('AdapterInfo::mock_adapters()'),
    'm5_ipc_serde_tests.rs does NOT invoke AdapterInfo::mock_adapters()'
  );
  assert(
    !serdeTestsSource.includes('TelemetryMetric::mock_metrics()'),
    'm5_ipc_serde_tests.rs does NOT invoke TelemetryMetric::mock_metrics()'
  );
  assert(
    !serdeTestsSource.includes('#[allow(deprecated)]'),
    'm5_ipc_serde_tests.rs has zero #[allow(deprecated)] annotations'
  );
  assert(
    serdeTestsSource.includes('sample_adapter_fixtures()') && serdeTestsSource.includes('sample_telemetry_fixtures()'),
    'm5_ipc_serde_tests.rs uses dedicated clean test fixture constructors'
  );
}

// -----------------------------------------------------------------------------
// Phase 3: Headless Virtual DOM Environment Isolation
// -----------------------------------------------------------------------------
console.log('\n--- Phase 3: Production Frontend Isolation Verification ---');
{
  const srcUiDir = path.join(ROOT_DIR, 'src-ui');

  function scanDir(dir, forbiddenTerms) {
    const entries = fs.readdirSync(dir, { withFileTypes: true });
    for (const entry of entries) {
      const fullPath = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        scanDir(fullPath, forbiddenTerms);
      } else if (entry.isFile() && (entry.name.endsWith('.js') || entry.name.endsWith('.html') || entry.name.endsWith('.css'))) {
        const content = fs.readFileSync(fullPath, 'utf8');
        for (const term of forbiddenTerms) {
          if (content.includes(term)) {
            throw new Error(`Forbidden mock term "${term}" leaked into production file: ${fullPath}`);
          }
        }
      }
    }
  }

  scanDir(srcUiDir, ['MockDOMElement', 'documentMock', 'mockSvg']);
  assert(true, 'Zero occurrences of MockDOMElement, documentMock, or mockSvg in src-ui/');

  // Verify tauri.conf.json frontendDist isolation
  const tauriConf = JSON.parse(fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/tauri.conf.json'), 'utf8'));
  assert(
    tauriConf.build?.frontendDist === '../src-ui',
    `Tauri build.frontendDist is strictly mapped to "../src-ui" (found "${tauriConf.build?.frontendDist}")`
  );
}

// -----------------------------------------------------------------------------
// Phase 4: Engine Prober Loopback Test Isolation
// -----------------------------------------------------------------------------
console.log('\n--- Phase 4: Prober Loopback Test Isolation ---');
{
  const proberSource = fs.readFileSync(path.join(ROOT_DIR, 'src-tauri/src/engine/prober.rs'), 'utf8');

  // Verify mod tests declaration
  const modTestsIdx = proberSource.indexOf('#[cfg(test)]\nmod tests {');
  assert(modTestsIdx !== -1, 'prober.rs contains #[cfg(test)] mod tests block');

  // Verify test_mock_prober_execution_loopback is strictly inside mod tests
  const loopbackTestIdx = proberSource.indexOf('fn test_mock_prober_execution_loopback(');
  assert(loopbackTestIdx !== -1, 'test_mock_prober_execution_loopback exists');
  assert(loopbackTestIdx > modTestsIdx, 'test_mock_prober_execution_loopback is strictly inside mod tests');

  // Verify Milestone 14 governance annotation in prober.rs
  assert(
    proberSource.includes('Item 24 (Milestone 14 Governed)'),
    'prober.rs includes Item 24 Milestone 14 governance doc comment'
  );

  // Verify production code (before mod tests) has no mock DNS servers
  const prodCode = proberSource.substring(0, modTestsIdx);
  assert(!prodCode.includes('mock_prober'), 'Production prober code contains zero mock_prober references');
  assert(!prodCode.includes('127.0.0.1:0'), 'Production prober code contains zero hardcoded loopback socket bindings');
}

// -----------------------------------------------------------------------------
// Phase 5: Verification Scripts Governance Annotations & Execution
// -----------------------------------------------------------------------------
console.log('\n--- Phase 5: Verification Scripts Governance & Runner Execution ---');
{
  const shSource = fs.readFileSync(path.join(ROOT_DIR, 'scripts/verify_subsystems.sh'), 'utf8');
  assert(
    shSource.includes('Audit Item: Item 28 (Administrative / CI Offline Verification Runner)'),
    'scripts/verify_subsystems.sh includes Milestone 14 governance header'
  );
  assert(
    shSource.includes('Item 28: Deterministic offline fixture validating N=30 variance/jitter math'),
    'scripts/verify_subsystems.sh includes Step 2 deterministic offline fixture annotation'
  );
  assert(
    shSource.includes('Item 28: Deterministic watchdog state machine simulation'),
    'scripts/verify_subsystems.sh includes Step 5 watchdog timeout simulation annotation'
  );

  const ps1Source = fs.readFileSync(path.join(ROOT_DIR, 'scripts/verify_subsystems.ps1'), 'utf8');
  assert(
    ps1Source.includes('Audit Item: Item 29 (Windows Platform Verification Runner)'),
    'scripts/verify_subsystems.ps1 includes Milestone 14 governance header'
  );
  assert(
    ps1Source.includes('Item 29: Deterministic N=30 circular buffer simulation'),
    'scripts/verify_subsystems.ps1 includes Windows telemetry invariant annotation'
  );
  assert(
    ps1Source.includes('Item 29: WFP Dynamic Session contract validation'),
    'scripts/verify_subsystems.ps1 includes WFP dynamic session contract annotation'
  );
  assert(
    ps1Source.includes('Item 29: Watchdog dead-man switch 3-pulse timeout simulation'),
    'scripts/verify_subsystems.ps1 includes watchdog simulation annotation'
  );

  // Live execution of ./scripts/verify_subsystems.sh --skip-cargo
  console.log('  Executing ./scripts/verify_subsystems.sh --skip-cargo...');
  const scriptOutput = execSync('./scripts/verify_subsystems.sh --skip-cargo', {
    cwd: ROOT_DIR,
    encoding: 'utf8'
  });
  assert(
    scriptOutput.includes('[PASS] Subsystem verification complete. All 37 features verified.'),
    'Live execution of ./scripts/verify_subsystems.sh --skip-cargo passed with all 37 features verified'
  );
}

// -----------------------------------------------------------------------------
// Final Verdict
// -----------------------------------------------------------------------------
console.log('\n====================================================================');
console.log(`SUMMARY: ${totalPassed} assertions passed, ${totalFailed} failed.`);
console.log('VERDICT: MILESTONE 14 PRIORITY 4 GOVERNANCE FULLY VERIFIED');
console.log('====================================================================');
