/**
 * Adversarial Stress and Fuzzing Test Suite for Nexus Net Frontend (Chart & Tauri IPC Bridge)
 */

import { RollingBuffer, generateSparklinePath, updateLivePerformanceChart } from '../src-ui/js/chart.js';
import { invoke, listen, isTauri } from '../src-ui/js/ipc.js';

let passed = 0;
let failed = 0;
const findings = [];

function assert(condition, message) {
  if (!condition) {
    failed++;
    console.error(`  FAIL: ${message}`);
    throw new Error(message);
  } else {
    passed++;
    console.log(`  PASS: ${message}`);
  }
}

async function runTests() {
  console.log('====================================================');
  console.log('1. ADVERSARIAL STRESS TESTING: RollingBuffer');
  console.log('====================================================');

  // Test 1: RollingBuffer standard FIFO and capacity clamp
  {
    const buf = new RollingBuffer(5);
    for (let i = 1; i <= 10; i++) buf.push(i);
    const vals = buf.getValues();
    assert(vals.length === 5, 'Buffer length strictly capped at capacity 5');
    assert(vals[0] === 6 && vals[4] === 10, 'Buffer maintains correct FIFO order [6, 7, 8, 9, 10]');
  }

  // Test 2: Immutability / encapsulation of getValues()
  {
    const buf = new RollingBuffer(3);
    buf.push(10);
    buf.push(20);
    const vals = buf.getValues();
    vals.push(999);
    vals[0] = -1;
    const vals2 = buf.getValues();
    assert(vals2.length === 2 && vals2[0] === 10, 'getValues() returns shallow copy protecting internal state');
  }

  // Test 3: RollingBuffer with 0 capacity
  {
    const buf = new RollingBuffer(0);
    buf.push(42);
    const vals = buf.getValues();
    assert(vals.length === 0, 'Buffer with capacity 0 immediately discards pushed items');
  }

  // Test 4: RollingBuffer high-throughput 100k push stress test
  {
    const buf = new RollingBuffer(30);
    const start = performance.now();
    for (let i = 0; i < 100_000; i++) {
      buf.push(i);
    }
    const elapsed = performance.now() - start;
    assert(buf.getValues().length === 30, '100,000 pushes completed maintaining capacity 30');
    assert(buf.getValues()[29] === 99_999, 'Last pushed element is 99,999');
    console.log(`    Throughput: 100k pushes in ${elapsed.toFixed(2)} ms (${(100_000 / (elapsed / 1000)).toFixed(0)} ops/sec)`);
  }

  console.log('\n====================================================');
  console.log('2. ADVERSARIAL STRESS TESTING: generateSparklinePath');
  console.log('====================================================');

  // Test 5: Empty / single element / null boundary handling
  {
    assert(generateSparklinePath([]) === 'M 0 17 L 240 17', 'Empty array returns default centerline');
    assert(generateSparklinePath([42]) === 'M 0 17 L 240 17', 'Single element returns default centerline');
    assert(generateSparklinePath(null) === 'M 0 17 L 240 17', 'null returns default centerline');
    assert(generateSparklinePath(undefined) === 'M 0 17 L 240 17', 'undefined returns default centerline');
  }

  // Test 6: Identical elements (zero range division)
  {
    const path = generateSparklinePath([25, 25, 25, 25]);
    assert(!path.includes('NaN'), 'Identical values avoid division-by-zero NaN');
    assert(path.startsWith('M 0') && path.includes('240'), 'Identical values produce valid path string');
  }

  // Test 7: All negative values
  {
    const path = generateSparklinePath([-50, -20, -80]);
    assert(!path.includes('NaN'), 'Negative values produce valid path without NaN');
    assert(!path.includes('Infinity'), 'Negative values produce valid path without Infinity');
  }

  // Test 8: Extreme floating point magnitudes
  {
    const pathBig = generateSparklinePath([1e30, 2e30, 1.5e30]);
    assert(!pathBig.includes('NaN'), 'Massive numbers (1e30) produce valid path');
    const pathSmall = generateSparklinePath([1e-30, 2e-30, 1.5e-30]);
    assert(!pathSmall.includes('NaN'), 'Subnormal numbers (1e-30) produce valid path');
  }

  // Test 9 & 10: NaN and Infinity input sanitization
  {
    const pathNaN = generateSparklinePath([10, NaN, 20]);
    assert(!pathNaN.includes('NaN'), 'NaN safely sanitized');
    const pathInf = generateSparklinePath([10, Infinity, 20]);
    assert(!pathInf.includes('NaN') && !pathInf.includes('Infinity'), 'Infinity safely sanitized');
  }

  console.log('\n====================================================');
  console.log('3. ADVERSARIAL STRESS TESTING: updateLivePerformanceChart');
  console.log('====================================================');

  // Test 11: Missing DOM elements and null checks
  {
    let setAttrCalled = 0;
    const svgEl = {
      querySelector: (sel) => {
        if (sel === '.chart-line') return { setAttribute: () => setAttrCalled++ };
        if (sel === '.chart-area') return { setAttribute: () => setAttrCalled++ };
        return null;
      }
    };
    updateLivePerformanceChart(svgEl, [10, 20, 15]);
    assert(setAttrCalled === 2, 'updateLivePerformanceChart sets both .chart-line and .chart-area');

    updateLivePerformanceChart(null, [10, 20]);
    assert(true, 'updateLivePerformanceChart handles null svg gracefully');

    const emptySvg = { querySelector: () => null };
    updateLivePerformanceChart(emptySvg, [10, 20]);
    assert(true, 'updateLivePerformanceChart handles missing child elements gracefully');
  }

  // Test 12: updateLivePerformanceChart with NaN / Infinity
  {
    let lineD = '';
    const svgEl = {
      querySelector: (sel) => {
        if (sel === '.chart-line') return { setAttribute: (k, v) => { lineD = v; } };
        return { setAttribute: () => {} };
      }
    };
    updateLivePerformanceChart(svgEl, [10, NaN, 25]);
    assert(!lineD.includes('NaN'), 'live performance chart sanitizes NaN values');
  }

  console.log('\n====================================================');
  console.log('4. FAIL-CLOSED IPC CONTRACT (NO window.__TAURI__)');
  console.log('====================================================');

  // Test 13: Without window.__TAURI__, ipc.js must fail explicitly with zero fallback
  {
    assert(isTauri === false, 'isTauri is false when window.__TAURI__ is absent');

    let invokeErr = null;
    try {
      await invoke('get_network_adapters');
    } catch (err) {
      invokeErr = err;
    }
    assert(
      invokeErr instanceof Error && invokeErr.message === 'Tauri IPC runtime unavailable',
      'invoke() rejects with "Tauri IPC runtime unavailable" when window.__TAURI__ is absent'
    );

    let listenErr = null;
    try {
      await listen('telemetry://tick', () => {});
    } catch (err) {
      listenErr = err;
    }
    assert(
      listenErr instanceof Error && listenErr.message === 'Tauri event runtime unavailable',
      'listen() rejects with "Tauri event runtime unavailable" when window.__TAURI__ is absent'
    );
  }

  console.log('\n====================================================');
  console.log('5. TEST-INJECTED window.__TAURI__ IPC BRIDGE STRESS');
  console.log('====================================================');

  // Inject test window.__TAURI__ bridge simulating Tauri v2 global IPC runtime
  const listeners = new Map();
  let autoRoutingState = true;
  let lockdownActive = false;
  let savedConfig = {
    profile: 'Competitive',
    optimizer_goal: 'latency',
    auto_route: true,
    preferred_network: 'Wi-Fi',
    timeout_minutes: 15,
    custom_games: [],
    allowed_apps: ['Selected game', 'Game launcher', 'Voice chat'],
    settings: { autoDetect: true, adaptiveProbes: true, notifications: true }
  };
  const savedProfiles = [];

  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: async (cmd, args) => {
          switch (cmd) {
            case 'get_network_adapters':
            case 'refresh_network_adapters':
              return [
                { id: 'wlan0', name: 'Wi-Fi', display_name: 'Wireless', is_up: true, is_wireless: true, link_speed_mbps: 512, current_metric: 10 },
                { id: 'eth0', name: 'Ethernet', display_name: 'Ethernet', is_up: true, is_wireless: false, link_speed_mbps: 1000, current_metric: 25 }
              ];
            case 'get_live_metrics':
              return {
                'Wi-Fi': { latency_ms: 9.2, jitter_ms: 1.1, packet_loss_pct: 0.0, bytes_rx_sec: 1024, bytes_tx_sec: 512 },
                'Ethernet': { latency_ms: 21.0, jitter_ms: 2.4, packet_loss_pct: 0.0, bytes_rx_sec: 2048, bytes_tx_sec: 1024 }
              };
            case 'evaluate_optimal_route': {
              const goal = args?.goal || args?.optimization_goal || 'latency';
              const rec = goal === 'throughput' ? 'Ethernet' : 'Wi-Fi';
              return { recommended_adapter: rec, explanation: `${rec} optimal`, rankings: [], should_switch: false };
            }
            case 'apply_preferred_route': {
              const adapter = args?.adapter_name;
              if (!adapter) throw new Error('Unknown adapter');
              return { success: true, active_preferred: adapter, metric_assigned: 5 };
            }
            case 'set_auto_routing':
              autoRoutingState = Boolean(args?.enabled);
              return autoRoutingState;
            case 'set_gaming_lockdown':
              lockdownActive = args?.enabled ?? true;
              return {
                status: lockdownActive ? 'active' : 'inactive',
                active: lockdownActive,
                blocked_app_count_estimate: lockdownActive ? 14 : 0,
                watchdog_lease_seconds: lockdownActive ? (Number(args?.timeout_minutes ?? 15) * 60) : 0,
                expires_at_unix: lockdownActive ? Math.floor(Date.now() / 1000) + 900 : 0
              };
            case 'get_lockdown_status':
              return { status: lockdownActive ? 'active' : 'inactive', active: lockdownActive, blocked_app_count_estimate: 0 };
            case 'emergency_unlock':
              lockdownActive = false;
              return { cleared: true, success: true, rules_flushed: 6, metrics_restored: true, message: 'Cleared' };
            case 'pulse_heartbeat':
              return true;
            case 'load_app_config':
              return savedConfig;
            case 'save_app_config':
              savedConfig = args?.config || savedConfig;
              return null;
            case 'list_saved_profiles':
              return savedProfiles;
            default:
              throw new Error(`Unknown command: ${cmd}`);
          }
        }
      },
      event: {
        listen: async (eventName, cb) => {
          if (!listeners.has(eventName)) listeners.set(eventName, new Set());
          listeners.get(eventName).add(cb);
          return () => listeners.get(eventName)?.delete(cb);
        }
      }
    }
  };

  function emitTauriEvent(eventName, payload) {
    const cbs = listeners.get(eventName);
    if (cbs) {
      for (const cb of cbs) cb({ payload });
    }
  }

  // Test 14: Standard commands via injected __TAURI__ bridge
  {
    const adapters = await invoke('get_network_adapters');
    assert(Array.isArray(adapters) && adapters.length === 2, 'get_network_adapters returns 2 adapters');

    const metrics = await invoke('get_live_metrics');
    assert(metrics['Wi-Fi'] && metrics['Ethernet'], 'get_live_metrics returns Wi-Fi and Ethernet');

    const opt = await invoke('evaluate_optimal_route', { goal: 'latency' });
    assert(opt.recommended_adapter === 'Wi-Fi', 'evaluate_optimal_route recommends Wi-Fi for latency');

    const optTp = await invoke('evaluate_optimal_route', { goal: 'throughput' });
    assert(optTp.recommended_adapter === 'Ethernet', 'evaluate_optimal_route recommends Ethernet for throughput');

    const apply = await invoke('apply_preferred_route', { adapter_name: 'Wi-Fi' });
    assert(apply.success && apply.active_preferred === 'Wi-Fi', 'apply_preferred_route succeeds');

    const lock = await invoke('set_gaming_lockdown', { enabled: true, timeout_minutes: 15 });
    assert(lock.status === 'active' && lock.watchdog_lease_seconds === 900, 'set_gaming_lockdown activates with 900s lease');

    const unlock = await invoke('emergency_unlock');
    assert(unlock.cleared && unlock.success, 'emergency_unlock succeeds');
  }

  // Test 15: Null args forwarding & error propagation
  {
    const resNull = await invoke('evaluate_optimal_route', null);
    assert(resNull.recommended_adapter === 'Wi-Fi', 'invoke forwards safeArgs {} when args is null');

    let missingErr = null;
    try {
      await invoke('apply_preferred_route', null);
    } catch (err) {
      missingErr = err;
    }
    assert(missingErr !== null, 'apply_preferred_route with missing adapter_name rejects');

    let unknownErr = null;
    try {
      await invoke('invalid_nonexistent_command', {});
    } catch (err) {
      unknownErr = err;
    }
    assert(unknownErr && unknownErr.message.includes('Unknown command'), 'Unknown command rejects with appropriate error message');
  }

  // Test 16: High-frequency concurrent burst testing (1,000 calls)
  {
    const start = performance.now();
    const promises = [];
    for (let i = 0; i < 1000; i++) {
      const cmd = i % 2 === 0 ? 'get_live_metrics' : 'get_network_adapters';
      promises.push(invoke(cmd));
    }
    const results = await Promise.all(promises);
    const elapsed = performance.now() - start;
    assert(results.length === 1000, 'All 1,000 concurrent Tauri bridge invocations resolved successfully');
    console.log(`    Burst result: 1,000 invokes completed in ${elapsed.toFixed(1)} ms (${(1000 / (elapsed / 1000)).toFixed(0)} req/sec)`);
  }

  // Test 17: Tauri event listen streaming and clean unlisten
  {
    let ticksReceived = 0;
    const unlisten = await listen('telemetry://tick', () => {
      ticksReceived++;
    });

    emitTauriEvent('telemetry://tick', { adapter: 'Wi-Fi', latency: 9.2, jitter: 1.1, loss: 0.0 });
    emitTauriEvent('telemetry://tick', { adapter: 'Ethernet', latency: 21.0, jitter: 2.0, loss: 0.0 });
    assert(ticksReceived === 2, `Streaming delivered ${ticksReceived} telemetry tick events`);

    unlisten();
    emitTauriEvent('telemetry://tick', { adapter: 'Wi-Fi', latency: 10.0, jitter: 1.0, loss: 0.0 });
    assert(ticksReceived === 2, 'No further ticks delivered after unlisten() called');
  }

  // Test 18: SVG coordinate scaling with erratic feeds
  console.log('\n====================================================');
  console.log('6. ADVERSARIAL STRESS TESTING: SVG Coordinate Scaling with Erratic Feeds');
  console.log('====================================================');
  {
    const pZero = generateSparklinePath([0, 0, 0]);
    assert(!pZero.includes('NaN') && !pZero.includes('Infinity'), 'All-zero feed produces valid SVG path');
    assert(pZero.startsWith('M 0') && pZero.includes('L 240'), 'All-zero feed covers full width');

    const pNeg = generateSparklinePath([-10, -10, -10]);
    assert(!pNeg.includes('NaN') && !pNeg.includes('Infinity'), 'Negative zero-range feed produces valid path');

    const pExtreme = generateSparklinePath([Number.MAX_SAFE_INTEGER, 0, Number.MIN_SAFE_INTEGER]);
    assert(!pExtreme.includes('NaN') && !pExtreme.includes('Infinity'), 'MAX_SAFE_INTEGER produces valid path');

    const pMixed = generateSparklinePath([NaN, 10, Infinity, -Infinity, null, undefined, '20', 30]);
    assert(!pMixed.includes('NaN') && !pMixed.includes('Infinity') && !pMixed.includes('undefined'), 'Mixed erratic types produce valid path');

    const pZeroDim = generateSparklinePath([10, 20, 30], 0, 0);
    assert(!pZeroDim.includes('NaN') && !pZeroDim.includes('Infinity'), 'Zero width/height produces valid path');

    const oscillating = Array.from({ length: 500 }, (_, i) => (i % 2 === 0 ? 0 : 1_000_000));
    const pOsc = generateSparklinePath(oscillating);
    assert(!pOsc.includes('NaN') && !pOsc.includes('Infinity'), '500-sample oscillating feed generates valid path');

    let lineD = '';
    let areaD = '';
    const svgEl = {
      querySelector: (sel) => ({
        setAttribute: (k, v) => {
          if (sel === '.chart-line') lineD = v;
          if (sel === '.chart-area') areaD = v;
        }
      })
    };

    updateLivePerformanceChart(svgEl, [0, 0, 0, 0]);
    assert(!lineD.includes('NaN') && !areaD.includes('NaN'), 'Chart handles all-zero feed without NaN');

    updateLivePerformanceChart(svgEl, [-50, -50, -50]);
    assert(!lineD.includes('NaN') && !areaD.includes('NaN'), 'Chart handles all-negative feed without NaN');

    updateLivePerformanceChart(svgEl, [NaN, Infinity, -Infinity, NaN]);
    assert(!lineD.includes('NaN') && !areaD.includes('NaN'), 'Chart handles all-nonfinite feed without NaN');
  }

  console.log('\n====================================================');
  console.log(`SUMMARY: ${passed} assertions passed, ${failed} failed.`);
  console.log(`EMPIRICAL FINDINGS IDENTIFIED: ${findings.length}`);
  console.log('====================================================');
}

runTests().catch(err => {
  console.error('Test harness crashed:', err);
  process.exit(1);
});
