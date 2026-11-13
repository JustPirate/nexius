/**
 * Adversarial Stress and Fuzzing Test Suite for Nexus Net Frontend (Chart & IPC Mock)
 * Empirical Challenger: challenger_m1_1
 */

import { RollingBuffer, generateSparklinePath, updateLivePerformanceChart } from '../src-ui/js/chart.js';
import { invoke, listen } from '../src-ui/js/ipc.js';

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

  // Test 9: NaN input handling (Vulnerability probing)
  {
    const pathNaN = generateSparklinePath([10, NaN, 20]);
    if (pathNaN.includes('NaN')) {
      findings.push({
        severity: 'MEDIUM',
        target: 'generateSparklinePath',
        issue: 'NaN sample input propagates directly into SVG path coordinates ("M 0 NaN L ..."), producing invalid SVG syntax.'
      });
      console.warn(`    [EMPIRICAL VULNERABILITY DETECTED]: generateSparklinePath([10, NaN, 20]) produces: "${pathNaN}"`);
    } else {
      assert(!pathNaN.includes('NaN'), 'NaN safely sanitized');
    }
  }

  // Test 10: Infinity input handling (Vulnerability probing)
  {
    const pathInf = generateSparklinePath([10, Infinity, 20]);
    if (pathInf.includes('NaN') || pathInf.includes('Infinity')) {
      findings.push({
        severity: 'MEDIUM',
        target: 'generateSparklinePath',
        issue: 'Infinity sample input causes (Infinity - min)/range to evaluate to NaN or Infinity, producing invalid SVG path.'
      });
      console.warn(`    [EMPIRICAL VULNERABILITY DETECTED]: generateSparklinePath([10, Infinity, 20]) produces: "${pathInf}"`);
    } else {
      assert(!pathInf.includes('NaN') && !pathInf.includes('Infinity'), 'Infinity safely sanitized');
    }
  }

  console.log('\n====================================================');
  console.log('3. ADVERSARIAL STRESS TESTING: updateLivePerformanceChart');
  console.log('====================================================');

  // Test 11: Missing DOM elements and null checks
  {
    let setAttrCalled = 0;
    const mockSvg = {
      querySelector: (sel) => {
        if (sel === '.chart-line') return { setAttribute: (k, v) => setAttrCalled++ };
        if (sel === '.chart-area') return { setAttribute: (k, v) => setAttrCalled++ };
        return null;
      }
    };
    updateLivePerformanceChart(mockSvg, [10, 20, 15]);
    assert(setAttrCalled === 2, 'updateLivePerformanceChart sets both .chart-line and .chart-area');

    // With null svg
    updateLivePerformanceChart(null, [10, 20]);
    assert(true, 'updateLivePerformanceChart handles null svg gracefully');

    // With missing children
    const emptySvg = { querySelector: () => null };
    updateLivePerformanceChart(emptySvg, [10, 20]);
    assert(true, 'updateLivePerformanceChart handles missing child elements gracefully');
  }

  // Test 12: updateLivePerformanceChart with NaN / Infinity
  {
    let lineD = '';
    const mockSvg = {
      querySelector: (sel) => {
        if (sel === '.chart-line') return { setAttribute: (k, v) => { lineD = v; } };
        return { setAttribute: () => {} };
      }
    };
    updateLivePerformanceChart(mockSvg, [10, NaN, 25]);
    if (lineD.includes('NaN')) {
      findings.push({
        severity: 'MEDIUM',
        target: 'updateLivePerformanceChart',
        issue: 'NaN values produce "d" attributes containing NaN coordinates in live performance chart.'
      });
      console.warn(`    [EMPIRICAL VULNERABILITY DETECTED]: live performance chart d attribute contains NaN: "${lineD}"`);
    }
  }

  console.log('\n====================================================');
  console.log('4. ADVERSARIAL STRESS TESTING: Dual-Mode IPC Mock Bridge');
  console.log('====================================================');

  // Milestone 14 (Item 23): Simulated Node.js test double for Tauri IPC environment
  // Injects simulated window.__TAURI__ for headless adversarial testing of frontend IPC callers
  global.window = global.window || {};
  global.window.__TAURI__ = {
    core: {
      invoke: async (command, args = {}) => {
        const safeArgs = args || {};
        switch (command) {
          case 'get_network_adapters':
            return [
              { id: 'eth0', name: 'Ethernet', current_metric: 25, link_speed_mbps: 1000 },
              { id: 'wlan0', name: 'Wi-Fi', current_metric: 10, link_speed_mbps: 512 },
              { id: 'usb0', name: 'USB tethering', current_metric: 35, link_speed_mbps: 312 }
            ];
          case 'get_live_metrics':
            return {
              'Wi-Fi': { latency_ms: 9.2, jitter_ms: 1.1, packet_loss_pct: 0.0, throughput_mbps: 512.0 },
              'Ethernet': { latency_ms: 21.0, jitter_ms: 2.4, packet_loss_pct: 0.0, throughput_mbps: 1000.0 }
            };
          case 'evaluate_optimal_route': {
            const goal = safeArgs.goal || safeArgs.optimization_goal || 'latency';
            return {
              recommended_adapter: goal === 'throughput' ? 'Ethernet' : 'Wi-Fi',
              confidence_score: 85,
              explanation: 'Optimal route evaluated.'
            };
          }
          case 'apply_preferred_route': {
            const adapter = safeArgs.adapter_name || safeArgs.adapterName || 'Wi-Fi';
            return {
              success: true,
              active_preferred: adapter,
              assigned_metric: 5
            };
          }
          case 'set_gaming_lockdown':
            return {
              status: 'active',
              active: true,
              watchdog_lease_seconds: 900,
              rules_applied: 7
            };
          case 'emergency_unlock':
            return {
              cleared: true,
              success: true,
              rules_flushed: 7
            };
          default:
            throw new Error(`Unknown command: ${command}`);
        }
      }
    },
    event: {
      listen: async (event, callback) => {
        if (event === 'telemetry://tick') {
          const interval = setInterval(() => {
            callback({
              payload: {
                adapter: 'Wi-Fi',
                latency: 18.2,
                jitter: 1.5,
                loss: 0.0,
                bytes_rx_sec: 10240,
                bytes_tx_sec: 2048,
                timestamp: Date.now()
              }
            });
          }, 1000);
          return () => clearInterval(interval);
        }
        return () => {};
      }
    }
  };

  // Test 13: Standard commands invocation
  {
    const adapters = await invoke('get_network_adapters');
    assert(Array.isArray(adapters) && adapters.length === 3, 'get_network_adapters returns 3 adapters');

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

  // Test 14: invoke with null args (Vulnerability probing)
  {
    for (const cmd of ['evaluate_optimal_route', 'apply_preferred_route', 'set_gaming_lockdown']) {
      try {
        await invoke(cmd, null);
        assert(true, `${cmd} survived null args`);
      } catch (err) {
        findings.push({
          severity: 'LOW',
          target: `invoke('${cmd}', null)`,
          issue: `Invoking ${cmd} with null args throws uncaught TypeError: ${err.message}`
        });
        console.warn(`    [EMPIRICAL DEFECT DETECTED]: invoke('${cmd}', null) throws TypeError: ${err.message}`);
      }
    }
  }

  // Test 15: Unknown command error propagation
  {
    try {
      await invoke('invalid_nonexistent_command', {});
      assert(false, 'Unknown command should reject');
    } catch (err) {
      assert(err.message.includes('Unknown command'), 'Unknown command rejects with appropriate error message');
    }
  }

  // Test 16: High-frequency concurrent burst testing (1,000 calls)
  {
    console.log('    Spawning 1,000 concurrent mock IPC invocations...');
    const start = performance.now();
    const promises = [];
    for (let i = 0; i < 1000; i++) {
      const cmd = i % 2 === 0 ? 'get_live_metrics' : 'get_network_adapters';
      promises.push(invoke(cmd));
    }
    const results = await Promise.all(promises);
    const elapsed = performance.now() - start;
    assert(results.length === 1000, 'All 1,000 concurrent invocations resolved successfully');
    console.log(`    Burst result: 1,000 invokes completed in ${elapsed.toFixed(1)} ms (${(1000 / (elapsed / 1000)).toFixed(0)} req/sec)`);
  }

  // Test 17: mockListen streaming and clean unlisten
  {
    let ticksReceived = 0;
    const unlisten = await listen('telemetry://tick', (evt) => {
      ticksReceived++;
    });

    // Wait 3.2 seconds (should receive ~2 ticks)
    await new Promise(r => setTimeout(r, 3200));
    assert(ticksReceived >= 1, `Streaming delivered ${ticksReceived} telemetry tick events`);

    // Unlisten
    unlisten();
    const countAtUnlisten = ticksReceived;
    await new Promise(r => setTimeout(r, 2000));
    assert(ticksReceived === countAtUnlisten, 'No further ticks delivered after unlisten() called');
  }

  // Test 18: SVG coordinate scaling with erratic feeds (Empirical Challenge M1 It2)
  console.log('\n====================================================');
  console.log('5. ADVERSARIAL STRESS TESTING: SVG Coordinate Scaling with Erratic Feeds');
  console.log('====================================================');
  {
    // A: All-zero feed
    const pZero = generateSparklinePath([0, 0, 0]);
    assert(!pZero.includes('NaN') && !pZero.includes('Infinity'), 'All-zero feed produces valid SVG path');
    assert(pZero.startsWith('M 0') && pZero.includes('L 240'), 'All-zero feed covers full width');

    // B: All-negative feed with zero range
    const pNeg = generateSparklinePath([-10, -10, -10]);
    assert(!pNeg.includes('NaN') && !pNeg.includes('Infinity'), 'Negative zero-range feed produces valid path');

    // C: Extreme safe integers
    const pExtreme = generateSparklinePath([Number.MAX_SAFE_INTEGER, 0, Number.MIN_SAFE_INTEGER]);
    assert(!pExtreme.includes('NaN') && !pExtreme.includes('Infinity'), 'MAX_SAFE_INTEGER produces valid path');

    // D: Mixed types and non-finites
    const pMixed = generateSparklinePath([NaN, 10, Infinity, -Infinity, null, undefined, "20", 30]);
    assert(!pMixed.includes('NaN') && !pMixed.includes('Infinity') && !pMixed.includes('undefined'), 'Mixed erratic types produce valid path');

    // E: Zero dimensions
    const pZeroDim = generateSparklinePath([10, 20, 30], 0, 0);
    assert(!pZeroDim.includes('NaN') && !pZeroDim.includes('Infinity'), 'Zero width/height produces valid path');

    // F: Large oscillating feed (500 points)
    const oscillating = Array.from({ length: 500 }, (_, i) => (i % 2 === 0 ? 0 : 1_000_000));
    const pOsc = generateSparklinePath(oscillating);
    assert(!pOsc.includes('NaN') && !pOsc.includes('Infinity'), '500-sample oscillating feed generates valid path');

    // G: updateLivePerformanceChart with all-zero, all-negative, and all-NaN feeds
    let lineD = '';
    let areaD = '';
    const mockSvg = {
      querySelector: (sel) => ({
        setAttribute: (k, v) => {
          if (sel === '.chart-line') lineD = v;
          if (sel === '.chart-area') areaD = v;
        }
      })
    };

    updateLivePerformanceChart(mockSvg, [0, 0, 0, 0]);
    assert(!lineD.includes('NaN') && !areaD.includes('NaN'), 'Chart handles all-zero feed without NaN');

    updateLivePerformanceChart(mockSvg, [-50, -50, -50]);
    assert(!lineD.includes('NaN') && !areaD.includes('NaN'), 'Chart handles all-negative feed without NaN');

    updateLivePerformanceChart(mockSvg, [NaN, Infinity, -Infinity, NaN]);
    assert(!lineD.includes('NaN') && !areaD.includes('NaN'), 'Chart handles all-nonfinite feed without NaN');
  }

  // Test 19: Comprehensive Null and Undefined Argument Matrix
  console.log('\n====================================================');
  console.log('6. ADVERSARIAL STRESS TESTING: Comprehensive Null Argument Matrix');
  console.log('====================================================');
  {
    const nullMatrix = [
      ['get_network_adapters', null],
      ['get_network_adapters', undefined],
      ['get_live_metrics', null],
      ['get_live_metrics', undefined],
      ['evaluate_optimal_route', null],
      ['evaluate_optimal_route', undefined],
      ['evaluate_optimal_route', {}],
      ['evaluate_optimal_route', { goal: null, optimization_goal: null }],
      ['evaluate_optimal_route', { goal: undefined }],
      ['apply_preferred_route', null],
      ['apply_preferred_route', undefined],
      ['apply_preferred_route', {}],
      ['apply_preferred_route', { adapter_name: null, adapterName: null }],
      ['set_gaming_lockdown', null],
      ['set_gaming_lockdown', undefined],
      ['set_gaming_lockdown', {}],
      ['set_gaming_lockdown', { enabled: null, enable: null, allowed_executables: null, timeout_minutes: null, lease_minutes: null }],
      ['set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] }],
      ['emergency_unlock', null],
      ['emergency_unlock', undefined]
    ];

    for (const [cmd, arg] of nullMatrix) {
      try {
        const res = await invoke(cmd, arg);
        assert(res !== undefined && res !== null, `invoke('${cmd}', ${JSON.stringify(arg)}) resolved valid response`);
      } catch (err) {
        findings.push({
          severity: 'HIGH',
          target: `invoke('${cmd}', ${JSON.stringify(arg)})`,
          issue: `Failed with unexpected rejection: ${err.message}`
        });
        assert(false, `invoke('${cmd}', ${JSON.stringify(arg)}) rejected: ${err.message}`);
      }
    }

    // Verify non-streaming listen unlisten safety
    const unlistenOther = await listen('custom://event', () => {});
    assert(typeof unlistenOther === 'function', 'Non-streaming listen returns valid function');
    unlistenOther();
    assert(true, 'Calling unlisten on non-streaming subscription does not throw');
  }

  console.log('\n====================================================');
  console.log(`SUMMARY: ${passed} assertions passed, ${failed} failed.`);
  console.log(`EMPIRICAL FINDINGS IDENTIFIED: ${findings.length}`);
  findings.forEach((f, i) => {
    console.log(`  [Finding ${i + 1}] [${f.severity}] ${f.target}: ${f.issue}`);
  });
  console.log('====================================================');
}

runTests().catch(err => {
  console.error('Test harness crashed:', err);
  process.exit(1);
});
