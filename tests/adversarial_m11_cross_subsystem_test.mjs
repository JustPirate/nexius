/**
 * EMPIRICAL ADVERSARIAL CROSS-SUBSYSTEM CONCURRENCY & INVARIANT TEST SUITE
 * Milestone 11: Final Full Subsystem Validation & Audit Sign-Off
 * Empirical Challenger: challenger_m11_2
 *
 * Verifies:
 * 1. High-concurrency stress across verify_subsystems.sh, cargo test, and UI suites.
 * 2. Zero race conditions between unprivileged unshare netfilter namespace teardown and live host sockets.
 * 3. Strict non-invocation invariant of all 10 Priority 1 mock items.
 * 4. Memory RSS and File Descriptor leak bounds across repeated subsystem executions.
 * 5. Watchdog fail-safe dead-man's switch emergency flush state invariants.
 */

import fs from 'fs';
import path from 'path';
import dgram from 'dgram';
import net from 'net';
import { spawn } from 'child_process';
import { state } from '../src-ui/js/state.js';
import { invoke, listen, isTauri } from '../src-ui/js/ipc.js';
import { calculateRouteRankings } from '../src-ui/js/screens/routeOptimizer.js';

let passed = 0;
let failed = 0;
const findings = [];

function assert(condition, message) {
  if (!condition) {
    failed++;
    console.error(`  FAIL: ${message}`);
    findings.push({ severity: 'HIGH', message });
    throw new Error(message);
  } else {
    passed++;
    console.log(`  PASS: ${message}`);
  }
}

const ENV_WITH_SBIN = {
  ...process.env,
  PATH: `${process.env.PATH || ''}:/usr/sbin:/sbin`
};

/**
 * Execute command asynchronously returning exit code, stdout, stderr, and duration.
 */
function runCommand(command, args, options = {}) {
  const startTime = Date.now();
  return new Promise((resolve) => {
    const child = spawn(command, args, {
      env: ENV_WITH_SBIN,
      ...options
    });

    let stdout = '';
    let stderr = '';

    if (child.stdout) {
      child.stdout.on('data', (data) => {
        stdout += data.toString();
      });
    }

    if (child.stderr) {
      child.stderr.on('data', (data) => {
        stderr += data.toString();
      });
    }

    child.on('error', (err) => {
      resolve({
        code: -1,
        stdout,
        stderr: stderr + '\n' + err.message,
        durationMs: Date.now() - startTime
      });
    });

    child.on('close', (code) => {
      resolve({
        code,
        stdout,
        stderr,
        durationMs: Date.now() - startTime
      });
    });
  });
}

// ==============================================================================
// PART 1: CONCURRENCY STRESS — PARALLEL MULTI-SUBSYSTEM EXECUTION
// ==============================================================================
async function testConcurrencyStress() {
  console.log('\n====================================================');
  console.log('1. CONCURRENCY STRESS: PARALLEL MULTI-SUBSYSTEM EXECUTION');
  console.log('====================================================');

  console.log('  Spawning 8 parallel subprocesses:');
  console.log('    - 4x ./scripts/verify_subsystems.sh --skip-cargo');
  console.log('    - 2x cargo test --lib');
  console.log('    - 2x node tests/test_ui_adversarial.mjs');

  const jobs = [
    // 4 instances of verify_subsystems.sh
    runCommand('./scripts/verify_subsystems.sh', ['--skip-cargo']),
    runCommand('./scripts/verify_subsystems.sh', ['--skip-cargo']),
    runCommand('./scripts/verify_subsystems.sh', ['--skip-cargo']),
    runCommand('./scripts/verify_subsystems.sh', ['--skip-cargo']),
    // 2 instances of cargo test --lib
    runCommand('cargo', ['test', '--lib']),
    runCommand('cargo', ['test', '--lib']),
    // 2 instances of test_ui_adversarial.mjs
    runCommand('node', ['tests/test_ui_adversarial.mjs']),
    runCommand('node', ['tests/test_ui_adversarial.mjs']),
  ];

  const t0 = Date.now();
  const results = await Promise.all(jobs);
  const totalDuration = Date.now() - t0;

  console.log(`  All 8 parallel subprocesses finished in ${totalDuration}ms.`);

  // Verify all 4 verify_subsystems instances
  for (let i = 0; i < 4; i++) {
    const res = results[i];
    if (res.code !== 0) {
      console.error(`verify_subsystems #${i+1} failed with code ${res.code}: stderr=${res.stderr}, stdout=${res.stdout}`);
    }
    assert(res.code === 0, `verify_subsystems.sh instance #${i + 1} exited with code 0 (actual: ${res.code})`);
    assert(res.stdout.includes('Subsystem verification complete. All 37 features verified.'),
      `verify_subsystems.sh instance #${i + 1} output confirmed all 37 features verified`);
  }

  // Verify both cargo test instances
  for (let i = 4; i < 6; i++) {
    const res = results[i];
    assert(res.code === 0, `cargo test --lib instance #${i - 3} exited with code 0 (actual: ${res.code})`);
    assert(/test result: ok\. \d+ passed/.test(res.stdout),
      `cargo test --lib instance #${i - 3} passed all tests under concurrent execution`);
  }

  // Verify both test_ui_adversarial instances
  for (let i = 6; i < 8; i++) {
    const res = results[i];
    assert(res.code === 0, `test_ui_adversarial.mjs instance #${i - 5} exited with code 0 (actual: ${res.code})`);
    assert(res.stdout.includes('EMPIRICAL FINDINGS IDENTIFIED: 0'),
      `test_ui_adversarial.mjs instance #${i - 5} reported 0 empirical findings`);
    assert(res.stdout.includes('868 assertions passed'),
      `test_ui_adversarial.mjs instance #${i - 5} passed 868 assertions`);
  }

  console.log(`  Concurrency stress verified: zero race conditions or crashes across 8 simultaneous runners.`);
}

// ==============================================================================
// PART 2: NETFILTER NAMESPACE TEARDOWN VS LIVE HOST SOCKETS
// ==============================================================================
async function testNamespaceTeardownVsHostSockets() {
  console.log('\n====================================================');
  console.log('2. NETFILTER NAMESPACE TEARDOWN VS LIVE HOST SOCKETS');
  console.log('====================================================');

  // Verify host namespace table state before test
  const hostNftBefore = await runCommand('nft', ['list', 'tables']);
  assert(!hostNftBefore.stdout.includes('nexus_lockdown'),
    'Host network namespace does NOT contain nexus_lockdown table prior to test');

  // 1. Setup host UDP ping-pong server
  const server = dgram.createSocket('udp4');
  let packetsReceived = 0;
  const receivedSequences = new Set();
  let serverErrors = 0;

  server.on('error', (err) => {
    console.error('  Host UDP server error:', err);
    serverErrors++;
  });

  server.on('message', (msg) => {
    try {
      const parsed = JSON.parse(msg.toString());
      receivedSequences.add(parsed.seq);
      packetsReceived++;
    } catch (e) {
      serverErrors++;
    }
  });

  await new Promise((resolve) => server.bind(0, '127.0.0.1', resolve));
  try {
    server.setRecvBufferSize(4 * 1024 * 1024);
  } catch (e) {
    // Ignore if OS limits prevent buffer increase
  }
  const serverPort = server.address().port;
  console.log(`  Live host UDP socket bound to 127.0.0.1:${serverPort} (SO_RCVBUF enlarged)`);

  // 2. Prepare high-throughput packet sender
  const client = dgram.createSocket('udp4');
  let clientErrors = 0;
  client.on('error', (err) => {
    console.error('  Host UDP client error:', err);
    clientErrors++;
  });

  const TOTAL_PACKETS = 500;
  let sentPackets = 0;

  // 3. Prepare 25 unshare netfilter stress runs
  const UNSHARE_ITERATIONS = 25;
  const unshareNftScript = `
set -euo pipefail
# Create table with output drop policy (gaming lockdown)
nft -f - << 'NFT_INNER'
table inet nexus_lockdown
delete table inet nexus_lockdown
table inet nexus_lockdown {
    chain egress_filter {
        type filter hook output priority -150; policy drop;
        oif "lo" accept
        udp dport 53 accept
        tcp dport 53 accept
    }
}
NFT_INNER
# Validate AST in JSON
OUT=$(nft -j list table inet nexus_lockdown)
if ! echo "$OUT" | grep -q '"name": "nexus_lockdown"'; then
    exit 10
fi
# Delete and teardown
nft delete table inet nexus_lockdown
`;

  console.log(`  Starting concurrent execution:`);
  console.log(`    - Transmitting ${TOTAL_PACKETS} host UDP datagrams`);
  console.log(`    - Concurrently spawning ${UNSHARE_ITERATIONS} unshare netfilter namespace creation/flush/teardown cycles`);
  console.log(`    - Concurrently creating 50 host TCP/UDP ephemeral sockets`);

  // Launch unshare cycles
  const unsharePromises = [];
  for (let i = 0; i < UNSHARE_ITERATIONS; i++) {
    unsharePromises.push(
      runCommand('unshare', ['-r', '-n', 'bash', '-c', unshareNftScript])
    );
  }

  // Concurrently transmit UDP packets with 2ms pacing
  const sendPromise = new Promise((resolve) => {
    let seq = 0;
    const timer = setInterval(() => {
      const payload = Buffer.from(JSON.stringify({
        seq,
        ts: Date.now(),
        filler: 'empirical-netfilter-isolation-probe-' + seq
      }));
      client.send(payload, serverPort, '127.0.0.1', (err) => {
        if (err) clientErrors++;
      });
      sentPackets++;
      seq++;
      if (seq >= TOTAL_PACKETS) {
        clearInterval(timer);
        resolve();
      }
    }, 2);
  });

  // Concurrently cycle host TCP/UDP ephemeral sockets
  const socketChurnPromise = (async () => {
    for (let k = 0; k < 50; k++) {
      const sock = dgram.createSocket('udp4');
      await new Promise((r) => sock.bind(0, '127.0.0.1', r));
      sock.close();
      await new Promise((r) => setTimeout(r, 5));
    }
  })();

  // Await all parallel tasks
  const [unshareResults] = await Promise.all([
    Promise.all(unsharePromises),
    sendPromise,
    socketChurnPromise
  ]);

  // Give UDP sockets 100ms to settle
  await new Promise((r) => setTimeout(r, 100));

  server.close();
  client.close();

  // Assertions on unshare cycles
  let unshareFailures = 0;
  for (let i = 0; i < UNSHARE_ITERATIONS; i++) {
    if (unshareResults[i].code !== 0) {
      unshareFailures++;
      console.error(`  Unshare iteration #${i + 1} failed:`, unshareResults[i].stderr);
    }
  }
  assert(unshareFailures === 0, `All ${UNSHARE_ITERATIONS} unshare netfilter cycles exited with code 0`);

  // Assertions on packet reception and socket errors
  assert(clientErrors === 0, `Zero errors sending host UDP datagrams (actual: ${clientErrors})`);
  assert(serverErrors === 0, `Zero errors receiving host UDP datagrams (actual: ${serverErrors})`);
  assert(packetsReceived === TOTAL_PACKETS,
    `Received 100% of host UDP datagrams (${packetsReceived}/${TOTAL_PACKETS}) during namespace netfilter churn (0% loss)`);
  assert(receivedSequences.size === TOTAL_PACKETS,
    `All ${TOTAL_PACKETS} datagram sequence IDs were uniquely preserved without duplicate or corrupted packets`);

  // Verify host namespace table state AFTER test
  const hostNftAfter = await runCommand('nft', ['list', 'tables']);
  assert(!hostNftAfter.stdout.includes('nexus_lockdown'),
    'Host network namespace remains strictly unpolluted: nexus_lockdown NEVER leaked into host table list');

  console.log('  Netfilter isolation verified: zero namespace bleed and zero socket packet drop.');
}

// ==============================================================================
// PART 3: STRICT NON-INVOCATION INVARIANT OF ALL 10 PRIORITY 1 MOCK ITEMS
// ==============================================================================
async function testMockIsolationInvariants() {
  console.log('\n====================================================');
  console.log('3. STRICT NON-INVOCATION INVARIANT OF ALL 10 PRIORITY 1 MOCKS');
  console.log('====================================================');

  // Item 1: src-ui/js/ipc.js - mockInvoke
  {
    const ipcSrc = fs.readFileSync('src-ui/js/ipc.js', 'utf8');
    assert(!ipcSrc.includes('function mockInvoke'), 'Item 1: function mockInvoke does NOT exist in src-ui/js/ipc.js');
    assert(!ipcSrc.includes('mockInvoke('), 'Item 1: mockInvoke is never invoked in src-ui/js/ipc.js');
    let threw = false;
    try {
      await invoke('get_network_adapters');
    } catch (e) {
      threw = true;
      assert(e.message.includes('Tauri IPC runtime unavailable'),
        'Item 1: invoke() throws clean unavailable runtime error, zero fallback to mock adapters');
    }
    assert(threw, 'Item 1: invoke() correctly threw when window.__TAURI__ is absent');
  }

  // Item 2: src-ui/js/ipc.js - mockListen
  {
    const ipcSrc = fs.readFileSync('src-ui/js/ipc.js', 'utf8');
    assert(!ipcSrc.includes('function mockListen'), 'Item 2: function mockListen does NOT exist in src-ui/js/ipc.js');
    assert(!ipcSrc.includes('mockListen('), 'Item 2: mockListen is never invoked in src-ui/js/ipc.js');
    let threw = false;
    try {
      await listen('telemetry://tick', () => {});
    } catch (e) {
      threw = true;
      assert(e.message.includes('Tauri IPC runtime unavailable'),
        'Item 2: listen() throws clean unavailable runtime error, zero fallback to mock tick timer');
    }
    assert(threw, 'Item 2: listen() correctly threw when window.__TAURI__ is absent');
  }

  // Item 3: src-tauri/src/commands/adapters.rs - AdapterInfo::mock_adapters()
  {
    const adaptSrc = fs.readFileSync('src-tauri/src/commands/adapters.rs', 'utf8');
    assert(!adaptSrc.includes('mock_adapters'),
      'Item 3: AdapterInfo::mock_adapters() is NOT referenced in src-tauri/src/commands/adapters.rs');
    assert(adaptSrc.includes('manager.enumerate_adapters()'),
      'Item 3: get_network_adapters queries live HAL manager directly');
  }

  // Item 4: src-tauri/src/commands/telemetry.rs - TelemetryMetric::mock_metrics()
  {
    const telemSrc = fs.readFileSync('src-tauri/src/commands/telemetry.rs', 'utf8');
    assert(!telemSrc.includes('mock_metrics'),
      'Item 4: TelemetryMetric::mock_metrics() is NOT referenced in src-tauri/src/commands/telemetry.rs');
    assert(telemSrc.includes('Ok(HashMap::new())'),
      'Item 4: get_live_metrics returns empty HashMap when uninitialized, never mock metrics');
  }

  // Item 5: src-tauri/src/commands/routes.rs - synthetic candidate array & score tables
  {
    const routeSrc = fs.readFileSync('src-tauri/src/commands/routes.rs', 'utf8');
    assert(!routeSrc.includes('Intel I225-V'), 'Item 5: Zero synthetic Intel I225-V strings in commands/routes.rs');
    assert(!routeSrc.includes('Remote NDIS Device'), 'Item 5: Zero synthetic Remote NDIS Device strings in commands/routes.rs');
    assert(routeSrc.includes('evaluate_candidate_routes'),
      'Item 5: evaluate_optimal_route delegates to mathematical optimizer with live adapters & metrics');
  }

  // Item 6: src-tauri/src/engine/telemetry.rs - TelemetryEngine mock seeding
  {
    const engineSrc = fs.readFileSync('src-tauri/src/engine/telemetry.rs', 'utf8');
    assert(!engineSrc.includes('latest_metrics: RwLock::new(TelemetryMetric::mock_metrics())'),
      'Item 6: TelemetryEngine does NOT seed latest_metrics with mock_metrics()');
    assert(engineSrc.includes('latest_metrics: RwLock::new(HashMap::new())'),
      'Item 6: TelemetryEngine strictly initializes latest_metrics with empty HashMap::new()');
  }

  // Item 7: src-tauri/src/hal/linux.rs - populate_mock_baseline()
  {
    const linuxSrc = fs.readFileSync('src-tauri/src/hal/linux.rs', 'utf8');
    assert(!linuxSrc.includes('populate_mock_baseline'),
      'Item 7: populate_mock_baseline() does NOT exist in src-tauri/src/hal/linux.rs');
  }

  // Item 8: src-tauri/src/hal/windows.rs - mock_adapters()
  {
    const winSrc = fs.readFileSync('src-tauri/src/hal/windows.rs', 'utf8');
    assert(!winSrc.includes('mock_adapters'),
      'Item 8: mock_adapters() is NOT referenced in src-tauri/src/hal/windows.rs');
  }

  // Item 9: src-tauri/src/hal/mod.rs - MockFirewallManager platform re-export
  {
    const halModSrc = fs.readFileSync('src-tauri/src/hal/mod.rs', 'utf8');
    assert(halModSrc.includes('pub use linux::{LinuxFirewallManager, LinuxNetworkManager};'),
      'Item 9: hal/mod.rs exports real LinuxFirewallManager on Linux');
    assert(halModSrc.includes('pub use windows::{WindowsFirewallManager, WindowsNetworkManager};'),
      'Item 9: hal/mod.rs exports real WindowsFirewallManager on Windows');
    assert(halModSrc.includes('Arc::new(LinuxFirewallManager::new())'),
      'Item 9: Factory instantiates live LinuxFirewallManager on Linux');
  }

  // Item 10: src-ui/js/state.js - Initial state mock network data & logs
  {
    assert(Array.isArray(state.adapters) && state.adapters.length === 0,
      'Item 10: state.adapters is initialized as empty array []');
    assert(typeof state.networkData === 'object' && Object.keys(state.networkData).length === 0,
      'Item 10: state.networkData is initialized as empty object {}');
    assert(typeof state.throughputMap === 'object' && Object.keys(state.throughputMap).length === 0,
      'Item 10: state.throughputMap is initialized as empty object {}');
    assert(Array.isArray(state.allowedApps) && state.allowedApps.length === 0,
      'Item 10: state.allowedApps is initialized as empty array []');
    assert(Array.isArray(state.logs) && state.logs.length === 0,
      'Item 10: state.logs is initialized as empty array []');
    assert(Array.isArray(state.communityInstalled) && state.communityInstalled.length === 0,
      'Item 10: state.communityInstalled is initialized as empty array []');
  }

  // Dynamic Rust Unit Tests for Mock Isolation Verification
  console.log('  Executing targeted Rust mock-isolation verification tests...');
  const rustMockTests = await runCommand('cargo', [
    'test',
    '--lib',
    '--',
    'test_get_network_adapters_empty_hal_returns_empty_vec_never_mock',
    'test_get_live_metrics_returns_live_or_empty_never_mock'
  ]);
  assert(rustMockTests.code === 0, 'Targeted Rust mock isolation tests exited with code 0');
  assert(rustMockTests.stdout.includes('test_get_network_adapters_empty_hal_returns_empty_vec_never_mock ... ok'),
    'test_get_network_adapters_empty_hal_returns_empty_vec_never_mock passed');
  assert(rustMockTests.stdout.includes('test_get_live_metrics_returns_live_or_empty_never_mock ... ok'),
    'test_get_live_metrics_returns_live_or_empty_never_mock passed');

  console.log('  Priority 1 mock isolation verified across all 10 items.');
}

// ==============================================================================
// PART 4: RESOURCE LEAK BOUNDS & HYGIENE (MEMORY & FILE DESCRIPTORS)
// ==============================================================================
async function testResourceLeakBounds() {
  console.log('\n====================================================');
  console.log('4. RESOURCE LEAK BOUNDS & SYSTEM HYGIENE');
  console.log('====================================================');

  function getSystemFileDescriptors() {
    try {
      const content = fs.readFileSync('/proc/sys/fs/file-nr', 'utf8').trim();
      const parts = content.split(/\s+/);
      return parseInt(parts[0], 10);
    } catch (e) {
      return 0;
    }
  }

  function getProcessFileDescriptors() {
    try {
      return fs.readdirSync('/proc/self/fd').length;
    } catch (e) {
      return 0;
    }
  }

  const initialSysFd = getSystemFileDescriptors();
  const initialProcFd = getProcessFileDescriptors();
  console.log(`  Initial allocated system FDs: ${initialSysFd}, Process FDs: ${initialProcFd}`);

  // Run 10 sequential iterations of ./scripts/verify_subsystems.sh --skip-cargo
  const ITERATIONS = 10;
  console.log(`  Executing ${ITERATIONS} sequential runs of verify_subsystems.sh --skip-cargo...`);

  for (let i = 0; i < ITERATIONS; i++) {
    const res = await runCommand('./scripts/verify_subsystems.sh', ['--skip-cargo']);
    assert(res.code === 0, `Sequential verify_subsystems run #${i + 1} succeeded`);
  }

  // Check for orphan/zombie processes
  const orphanCheck = await runCommand('pgrep', ['-f', 'verify_subsystems.sh']);
  assert(orphanCheck.stdout.trim() === '', 'Zero orphan verify_subsystems.sh processes remaining');

  const unshareCheck = await runCommand('pgrep', ['-f', 'unshare -r -n']);
  assert(unshareCheck.stdout.trim() === '', 'Zero orphan unshare processes remaining');

  const finalSysFd = getSystemFileDescriptors();
  const finalProcFd = getProcessFileDescriptors();
  console.log(`  Final allocated system FDs: ${finalSysFd}, Process FDs: ${finalProcFd}`);

  const sysFdGrowth = finalSysFd - initialSysFd;
  const procFdDelta = Math.abs(finalProcFd - initialProcFd);

  console.log(`  System FD Net Growth: ${sysFdGrowth}, Process FD Delta: ${procFdDelta}`);
  assert(sysFdGrowth <= 500, `System file descriptor net growth is strictly bounded (growth=${sysFdGrowth} <= 500)`);
  assert(procFdDelta <= 5, `Process file descriptor delta is strictly bounded (delta=${procFdDelta} <= 5)`);

  // Memory Leak Stress: 1,000 rapid route evaluations
  console.log('  Executing memory stress: 1,000 rapid route evaluations with routeOptimizer engine...');
  if (global.gc) {
    global.gc();
  }
  const memBefore = process.memoryUsage().heapUsed;

  const mockAdapters = [
    { name: 'Ethernet', link_speed_mbps: 1000, is_active: true },
    { name: 'Wi-Fi', link_speed_mbps: 512, is_active: true }
  ];
  const mockMetrics = {
    'Ethernet': { rtt_ms: 12.8, jitter_ms: 1.2, packet_loss_pct: 0.0 },
    'Wi-Fi': { rtt_ms: 28.5, jitter_ms: 6.4, packet_loss_pct: 0.0 }
  };

  for (let i = 0; i < 1000; i++) {
    calculateRouteRankings('latency', mockAdapters, mockMetrics);
    calculateRouteRankings('balanced', mockAdapters, mockMetrics);
    calculateRouteRankings('throughput', mockAdapters, mockMetrics);
    calculateRouteRankings('stability', mockAdapters, mockMetrics);
  }

  const memAfter = process.memoryUsage().heapUsed;
  const memDeltaMb = (memAfter - memBefore) / (1024 * 1024);
  console.log(`  Heap delta after 4,000 route rankings: ${memDeltaMb.toFixed(2)} MB`);
  assert(memDeltaMb < 15, `Heap memory growth is bounded (${memDeltaMb.toFixed(2)} MB < 15 MB)`);

  console.log('  Resource bounds verified: no process leaks, no FD leaks, and memory is strictly bounded.');
}

// ==============================================================================
// PART 5: WATCHDOG SAFETY STATE MACHINE & EMERGENCY RELEASE INVARIANTS
// ==============================================================================
async function testWatchdogStateInvariants() {
  console.log('\n====================================================');
  console.log('5. WATCHDOG FAIL-SAFE & EMERGENCY RELEASE INVARIANTS');
  console.log('====================================================');

  // Run watchdog suite in tier1 tests
  const watchdogTests = await runCommand('cargo', [
    'test',
    '--lib',
    '--',
    'engine::watchdog::tests'
  ]);

  assert(watchdogTests.code === 0, 'Watchdog unit tests exited with code 0');
  assert(watchdogTests.stdout.includes('test_watchdog_state_machine_full_lifecycle ... ok'),
    'test_watchdog_state_machine_full_lifecycle passed');
  assert(watchdogTests.stdout.includes('test_watchdog_lease_expiration_priority ... ok'),
    'test_watchdog_lease_expiration_priority passed');
  assert(watchdogTests.stdout.includes('test_watchdog_emergency_unlock_direct ... ok'),
    'test_watchdog_emergency_unlock_direct passed');
  assert(watchdogTests.stdout.includes('test_watchdog_engine_concurrent_emergency_flush ... ok'),
    'test_watchdog_engine_concurrent_emergency_flush passed');
  assert(watchdogTests.stdout.includes('test_watchdog_engine_multithreaded_race_prevention ... ok'),
    'test_watchdog_engine_multithreaded_race_prevention passed');

  console.log('  Watchdog invariants verified: clean pulse ingestion and dead-man emergency flush confirmed.');
}

// ==============================================================================
// MAIN RUNNER
// ==============================================================================
async function runAll() {
  console.log('====================================================================');
  console.log('      EMPIRICAL ADVERSARIAL CROSS-SUBSYSTEM TEST HARNESS (M11)      ');
  console.log('====================================================================');

  const start = Date.now();

  try {
    await testConcurrencyStress();
    await testNamespaceTeardownVsHostSockets();
    await testMockIsolationInvariants();
    await testResourceLeakBounds();
    await testWatchdogStateInvariants();
  } catch (err) {
    console.error('\nCRITICAL TEST RUNNER EXCEPTION:', err);
  }

  const durationSec = ((Date.now() - start) / 1000).toFixed(2);

  console.log('\n====================================================================');
  console.log(`SUMMARY: ${passed} assertions passed, ${failed} failed in ${durationSec}s.`);
  console.log(`EMPIRICAL FINDINGS IDENTIFIED: ${findings.length}`);
  console.log('====================================================================');

  if (failed > 0) {
    process.exit(1);
  } else {
    process.exit(0);
  }
}

runAll();
