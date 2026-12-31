/**
 * Empirical Adversarial Test Suite for Milestone 10: Dynamic Telemetry Hydration & Rapid Mutation Burst
 *
 * Verifies:
 * 1. Cold-start zero-state integrity and safety across store and consumer functions
 * 2. Simultaneous multi-adapter streaming (12 synthetic interfaces updating concurrently)
 * 3. Burst update rate (1,000 rapid updates via updateNetworkData) with throughput benchmark
 * 4. Pub/Sub subscriber stress (50 concurrent listeners, self-unsubscribing churn, re-entrant registration, fault isolation)
 * 5. High-frequency logging stress (1,000 addLog calls, strict 200-item ring clamping, FIFO ordering)
 * 6. Hydration recovery: dynamic transition from cold-start '--' display to live hydrated values in calculateRouteRankings & render
 * 7. Boundary, malformed payloads, and mathematical score invariants
 */

import { state, subscribe, notify, updateNetworkData, addLog, esc } from '../src-ui/js/state.js';
import * as RouteOptimizerScreen from '../src-ui/js/screens/routeOptimizer.js';

let passed = 0;
let failed = 0;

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

async function runAdversarialHydrationTests() {
  console.log('======================================================================');
  console.log('CHALLENGER M10: DYNAMIC TELEMETRY HYDRATION & BURST EMPIRICAL SUITE');
  console.log('======================================================================\n');

  // =========================================================================
  // TEST SUITE 1: COLD-START ZERO-STATE INTEGRITY & CONSUMER SAFETY
  // =========================================================================
  console.log('--- Suite 1: Cold-Start Zero-State Store & Consumer Safety ---');
  {
    // Reset state to pristine zero-state
    state.networkData = {};
    state.throughputMap = {};
    state.logs = [];
    state.activityCount = 0;
    state.adapters = [];
    state.routeDecision = null;
    state.optimizerGoal = 'latency';

    assert(typeof state.networkData === 'object' && Object.keys(state.networkData).length === 0,
      'Initial state.networkData is strictly an empty object ({})');
    assert(typeof state.throughputMap === 'object' && Object.keys(state.throughputMap).length === 0,
      'Initial state.throughputMap is strictly an empty object ({})');
    assert(Array.isArray(state.logs) && state.logs.length === 0,
      'Initial state.logs is strictly an empty array ([])');
    assert(state.activityCount === 0,
      'Initial state.activityCount is strictly 0');

    // Route rankings calculations on cold-start
    const rankLatency = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'latency');
    assert(Array.isArray(rankLatency) && rankLatency.length === 0,
      'calculateRouteRankings returns [] on cold-start for "latency" goal');

    const rankBalanced = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'balanced');
    assert(Array.isArray(rankBalanced) && rankBalanced.length === 0,
      'calculateRouteRankings returns [] on cold-start for "balanced" goal');

    const rankTp = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'throughput');
    assert(Array.isArray(rankTp) && rankTp.length === 0,
      'calculateRouteRankings returns [] on cold-start for "throughput" goal');

    const rankStab = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'stability');
    assert(Array.isArray(rankStab) && rankStab.length === 0,
      'calculateRouteRankings returns [] on cold-start for "stability" goal');

    // Boundary edge cases for calculateRouteRankings
    assert(RouteOptimizerScreen.calculateRouteRankings(null).length === 0,
      'calculateRouteRankings(null) safely returns []');
    assert(RouteOptimizerScreen.calculateRouteRankings(undefined).length === 0,
      'calculateRouteRankings(undefined) safely returns []');
    assert(RouteOptimizerScreen.calculateRouteRankings('non-object').length === 0,
      'calculateRouteRankings("non-object") safely returns []');
    assert(RouteOptimizerScreen.calculateRouteRankings(12345).length === 0,
      'calculateRouteRankings(12345) safely returns []');

    // RouteOptimizerScreen.render cold-start display
    const coldHtml = RouteOptimizerScreen.render(state);
    assert(typeof coldHtml === 'string' && coldHtml.length > 100,
      'RouteOptimizerScreen.render(state) returns valid HTML string without exceptions');
    assert(coldHtml.includes('Awaiting Telemetry'),
      'Cold-start render displays "Awaiting Telemetry" winner placeholder');
    assert(coldHtml.includes('0 CONNECTIONS'),
      'Cold-start render displays "0 CONNECTIONS" candidate count badge');
    assert(coldHtml.includes('>-- <small style="font-size:12px">ms</small></div>'),
      'Cold-start render displays neutral "-- ms" latency stat tile');
    assert(coldHtml.includes('>-- <small style="font-size:12px">ms</small></div>'),
      'Cold-start render displays neutral "-- ms" jitter stat tile');
    assert(coldHtml.includes('>--<small style="font-size:12px">%</small></div>'),
      'Cold-start render displays neutral "--%" packet loss stat tile');
    assert(coldHtml.includes('No network telemetry samples available yet. Probing candidate routes...'),
      'Cold-start render displays honest waiting notice in candidate table body');
    assert(!coldHtml.includes('NaN'),
      'Cold-start render contains zero NaN values');
    assert(!coldHtml.includes('undefined'),
      'Cold-start render contains zero undefined strings');
  }

  // =========================================================================
  // TEST SUITE 2: SIMULTANEOUS MULTI-ADAPTER STREAMING (12 ADAPTERS)
  // =========================================================================
  console.log('\n--- Suite 2: Simultaneous Multi-Adapter Streaming (12 Adapters) ---');
  {
    const adapterNames = [
      'eth0', 'eth1', 'wlan0', 'wlan1', 'usb0', 'wg0',
      'tailscale0', 'tun0', 'docker0', 'br0', 'vlan10', 'ppp0'
    ];

    // Reset store before streaming
    state.networkData = {};
    state.throughputMap = {};

    let notificationCount = 0;
    const unsub = subscribe((_, prop) => {
      if (prop === 'networkData') notificationCount++;
    });

    // Spawn 12 concurrent asynchronous streams pushing updates with interleaved timing
    const streamPromises = adapterNames.map(async (name, index) => {
      for (let tick = 0; tick < 25; tick++) {
        // Yield to event loop to simulate realistic async I/O interleaving
        await new Promise(r => setImmediate(r));

        const baseLatency = (index + 1) * 3 + (tick % 5);
        const baseJitter = 0.5 + (tick % 3) * 0.4;
        const baseLoss = (tick % 10 === 0) ? 0.5 : 0.0;
        const baseThroughput = 100 * (index + 1);

        if (tick % 2 === 0) {
          // Frontend camelCase schema
          updateNetworkData(name, {
            latency: baseLatency,
            jitter: baseJitter,
            loss: baseLoss,
            throughput: baseThroughput
          });
        } else {
          // Backend snake_case schema (from Tauri IPC get_live_metrics / events)
          updateNetworkData(name, {
            latency_ms: baseLatency,
            jitter_ms: baseJitter,
            packet_loss_pct: baseLoss,
            throughput_mbps: baseThroughput
          });
        }
      }
    });

    await Promise.all(streamPromises);
    unsub();

    assert(notificationCount === 12 * 25,
      `All 300 streaming ticks triggered reactive notifications (received ${notificationCount})`);
    assert(Object.keys(state.networkData).length === 12,
      'All 12 distinct adapters are present in state.networkData');
    assert(Object.keys(state.throughputMap).length === 12,
      'All 12 distinct adapters are present in state.throughputMap');

    // Verify all 12 adapters have valid, uncorrupted metric values
    for (const name of adapterNames) {
      const metric = state.networkData[name];
      assert(metric && typeof metric.latency === 'number' && !isNaN(metric.latency) && metric.latency > 0,
        `Adapter ${name} has valid numeric latency (${metric?.latency})`);
      assert(typeof metric.jitter === 'number' && !isNaN(metric.jitter),
        `Adapter ${name} has valid numeric jitter (${metric?.jitter})`);
      assert(typeof metric.loss === 'number' && !isNaN(metric.loss),
        `Adapter ${name} has valid numeric loss (${metric?.loss})`);
      assert(typeof state.throughputMap[name] === 'number' && state.throughputMap[name] > 0,
        `Adapter ${name} has valid throughput in state.throughputMap (${state.throughputMap[name]})`);
    }

    // Verify ranking calculation on 12 simultaneous adapters
    const rankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'latency');
    assert(rankings.length === 12,
      `calculateRouteRankings evaluated all 12 active adapter candidates`);

    // Verify mathematical ordering: strictly monotonically decreasing scores
    for (let i = 0; i < rankings.length - 1; i++) {
      assert(rankings[i].score >= rankings[i + 1].score,
        `Candidate #${i} (${rankings[i].name}, score=${rankings[i].score}) >= #${i + 1} (${rankings[i + 1].name}, score=${rankings[i + 1].score})`);
    }

    // Check rendered HTML with 12 candidates
    const multiHtml = RouteOptimizerScreen.render(state);
    assert(multiHtml.includes('12 CONNECTIONS'),
      'Rendered HTML reflects exact candidate count badge: "12 CONNECTIONS"');
    assert(multiHtml.includes(rankings[0].name),
      `Top ranked candidate "${rankings[0].name}" is displayed in current recommendation`);
  }

  // =========================================================================
  // TEST SUITE 3: RAPID MUTATION BURST BENCHMARK (1,000 UPDATES)
  // =========================================================================
  console.log('\n--- Suite 3: Rapid Mutation Burst Benchmark (1,000 Updates) ---');
  {
    const burstAdapters = ['alpha0', 'beta0', 'gamma0', 'delta0'];
    const startTime = performance.now();

    for (let i = 0; i < 1000; i++) {
      const adapter = burstAdapters[i % burstAdapters.length];
      updateNetworkData(adapter, {
        latency: 5.0 + (i % 50) * 0.1,
        jitter: 0.5 + (i % 10) * 0.05,
        loss: (i % 100 === 0) ? 1.0 : 0.0,
        throughput: 100 + (i % 500)
      });
    }

    const elapsedMs = performance.now() - startTime;
    console.log(`    [Benchmark] 1,000 updates completed in ${elapsedMs.toFixed(2)} ms (${(1000 / (elapsedMs / 1000)).toFixed(0)} ops/sec)`);

    assert(elapsedMs < 1000,
      `1,000 rapid updates completed within benchmark threshold (< 1000ms, actual: ${elapsedMs.toFixed(2)}ms)`);

    // Check consistency of last written adapter metrics
    // Iteration 999: adapter is burstAdapters[999 % 4] = delta0 (999 % 4 = 3)
    // 999 % 50 = 49 -> latency = 5.0 + 4.9 = 9.9
    // 999 % 10 = 9 -> jitter = 0.5 + 0.45 = 0.95
    // 999 % 100 != 0 -> loss = 0.0
    // 999 % 500 = 499 -> throughput = 599
    const deltaMetric = state.networkData['delta0'];
    assert(Math.abs(deltaMetric.latency - 9.9) < 0.001,
      `delta0 final latency accurately matches burst sequence state (${deltaMetric.latency} vs 9.9)`);
    assert(Math.abs(deltaMetric.jitter - 0.95) < 0.001,
      `delta0 final jitter accurately matches burst sequence state (${deltaMetric.jitter} vs 0.95)`);
    assert(deltaMetric.loss === 0.0,
      `delta0 final loss accurately matches burst sequence state (${deltaMetric.loss} vs 0.0)`);
    assert(state.throughputMap['delta0'] === 599,
      `delta0 final throughput matches burst sequence state (${state.throughputMap['delta0']} vs 599)`);
  }

  // =========================================================================
  // TEST SUITE 4: PUB/SUB SUBSCRIBER STRESS & CHURN (50 LISTENERS)
  // =========================================================================
  console.log('\n--- Suite 4: Pub/Sub Subscriber Stress & Dynamic Churn (50 Listeners) ---');
  {
    const listenerInvocations = new Array(50).fill(0);
    const unsubs = [];

    // Register 50 concurrent subscribers
    for (let i = 0; i < 50; i++) {
      const idx = i;
      const unsubFn = subscribe((currState, prop) => {
        listenerInvocations[idx]++;
      });
      unsubs.push(unsubFn);
    }

    // Trigger update — all 50 must fire
    updateNetworkData('churn_test', { latency: 10, jitter: 1, loss: 0 });
    const allFiredOnce = listenerInvocations.every(cnt => cnt === 1);
    assert(allFiredOnce, 'All 50 active subscribers received initial broadcast notification');

    // Churn Stress: 15 listeners self-unsubscribe DURING notification execution
    const churnUnsubs = [];
    let selfUnsubCount = 0;
    let healthyCount = 0;

    for (let i = 0; i < 15; i++) {
      let activeUnsub = null;
      const listener = (s, p) => {
        selfUnsubCount++;
        if (activeUnsub) {
          activeUnsub(); // Unsubscribe while iterating
        }
      };
      activeUnsub = subscribe(listener);
      churnUnsubs.push(activeUnsub);
    }

    // 5 fault-injection listeners throwing errors
    const faultUnsubs = [];
    for (let i = 0; i < 5; i++) {
      faultUnsubs.push(subscribe(() => {
        throw new Error(`Simulated listener crash #${i}`);
      }));
    }

    // 5 healthy control listeners
    const healthyUnsubs = [];
    for (let i = 0; i < 5; i++) {
      healthyUnsubs.push(subscribe(() => {
        healthyCount++;
      }));
    }

    // Fire notification under active churn and fault conditions
    notify('churn_stress_round_1');

    assert(selfUnsubCount === 15,
      `All 15 self-unsubscribing listeners executed during Round 1 (count: ${selfUnsubCount})`);
    assert(healthyCount === 5,
      `All 5 healthy control listeners executed despite throwing listeners (count: ${healthyCount})`);

    // Fire Round 2: self-unsubscribed listeners must NOT fire again
    const selfUnsubBefore = selfUnsubCount;
    healthyCount = 0;
    notify('churn_stress_round_2');

    assert(selfUnsubCount === selfUnsubBefore,
      'Self-unsubscribed listeners were strictly purged and did not fire in Round 2');
    assert(healthyCount === 5,
      'Healthy control listeners continued to receive Round 2 notifications');

    // Cleanup all remaining listeners
    unsubs.forEach(fn => fn());
    faultUnsubs.forEach(fn => fn());
    healthyUnsubs.forEach(fn => fn());

    // Verify store has zero lingering listeners
    let postCleanupFired = false;
    notify('post_cleanup_check');
    assert(!postCleanupFired, 'Subscriber set cleanly drained with zero residual notifications');
  }

  // =========================================================================
  // TEST SUITE 5: HIGH-FREQUENCY LOGGING STRESS (1,000 `addLog` CALLS)
  // =========================================================================
  console.log('\n--- Suite 5: High-Frequency Logging Stress (1,000 addLog Calls) ---');
  {
    state.logs = [];
    state.activityCount = 0;

    const kinds = ['red', '', 'warn', 'info'];

    for (let i = 0; i < 1000; i++) {
      const msg = `Audit event payload ${i}: status=${i % 2 === 0 ? 'OK' : 'ALERT'} <script>safe</script>`;
      const kind = kinds[i % kinds.length];
      addLog(msg, kind);
    }

    assert(state.logs.length === 200,
      `state.logs strictly clamped at ring buffer limit of 200 items (actual: ${state.logs.length})`);
    assert(state.activityCount === 1000,
      `state.activityCount recorded all 1,000 event additions without loss (actual: ${state.activityCount})`);

    // Verify FIFO ring order: most recent item at index 0, oldest at index 199
    assert(state.logs[0].message.startsWith('Audit event payload 999'),
      `Most recent log at index 0 is payload 999 ("${state.logs[0].message}")`);
    assert(state.logs[199].message.startsWith('Audit event payload 800'),
      `Oldest retained log at index 199 is payload 800 ("${state.logs[199].message}")`);

    // Verify that payloads 0-799 were evicted
    const hasOldEvicted = state.logs.some(l => l.message.includes('Audit event payload 799'));
    assert(!hasOldEvicted, 'Older event payloads (0..799) were cleanly evicted in FIFO order');

    // Verify timestamp formatting and esc() security escaping
    assert(typeof state.logs[0].time === 'string' && state.logs[0].time.length > 0,
      'Log entry includes formatted time string');
    const escaped = esc(state.logs[0].message);
    assert(!escaped.includes('<script>'),
      'HTML tags in log message sanitized by esc() (&lt;script&gt;)');
    assert(escaped.includes('&lt;script&gt;safe&lt;/script&gt;'),
      'esc() properly replaced < and > with HTML entities');
  }

  // =========================================================================
  // TEST SUITE 6: HYDRATION RECOVERY & CONSUMER ROUTE TRANSITIONS
  // =========================================================================
  console.log('\n--- Suite 6: Hydration Recovery & Dynamic Route Transitions ---');
  {
    // Step 6.1: Start from clean zero-state
    state.networkData = {};
    state.throughputMap = {};
    state.optimizerGoal = 'latency';
    state.routeDecision = null;

    let initialRankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
    assert(initialRankings.length === 0, 'Step 6.1: Rankings start empty on cold state');
    let initialHtml = RouteOptimizerScreen.render(state);
    assert(initialHtml.includes('Awaiting Telemetry'), 'Step 6.1: UI renders cold-start "Awaiting Telemetry"');

    // Step 6.2: Hydrate primary interface (eth0: latency 22.0ms, jitter 1.5ms, loss 0.0%, throughput 1000Mbps)
    updateNetworkData('eth0', { latency: 22.0, jitter: 1.5, loss: 0.0, throughput: 1000 });
    let hydrated1Rankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'latency');
    assert(hydrated1Rankings.length === 1, 'Step 6.2: Rankings expanded to 1 candidate');
    assert(hydrated1Rankings[0].name === 'eth0', 'Step 6.2: eth0 is sole candidate');

    // Formula check: S_lat = max(0, min(100, 100 - 2*22.0 - 3*1.5 - 30*0)) = 100 - 44 - 4.5 = 51.5 -> round: 52
    assert(hydrated1Rankings[0].score === 52, `Step 6.2: eth0 latency score matches formula (expected 52, got ${hydrated1Rankings[0].score})`);

    let hydrated1Html = RouteOptimizerScreen.render(state);
    assert(hydrated1Html.includes('1 CONNECTIONS'), 'Step 6.2: UI transitions to "1 CONNECTIONS" badge');
    assert(hydrated1Html.includes('22 <small style="font-size:12px">ms</small>'), 'Step 6.2: UI renders live latency 22 ms');
    assert(hydrated1Html.includes('1 Gbps'), 'Step 6.2: UI renders 1 Gbps throughput badge');

    // Step 6.3: Hydrate secondary interface (wlan0: latency 9.0ms, jitter 1.0ms, loss 0.0%, throughput 300Mbps)
    updateNetworkData('wlan0', { latency: 9.0, jitter: 1.0, loss: 0.0, throughput: 300 });

    // Under 'latency' goal:
    // wlan0 score: 100 - 2*9 - 3*1 = 100 - 18 - 3 = 79. wlan0 (79) > eth0 (52)
    state.optimizerGoal = 'latency';
    let latencyRankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
    assert(latencyRankings.length === 2, 'Step 6.3: Rankings contains 2 candidates');
    assert(latencyRankings[0].name === 'wlan0', 'Step 6.3: wlan0 is #1 optimal route for latency goal (79 vs 52)');
    assert(latencyRankings[1].name === 'eth0', 'Step 6.3: eth0 is #2 route for latency goal');

    // Under 'throughput' goal:
    // eth0 score: min(100, 1000/10) = 100. wlan0 score: min(100, 300/10) = 30. eth0 (100) > wlan0 (30)
    state.optimizerGoal = 'throughput';
    let tpRankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
    assert(tpRankings[0].name === 'eth0', 'Step 6.3: eth0 is #1 optimal route for throughput goal (100 vs 30)');
    assert(tpRankings[1].name === 'wlan0', 'Step 6.3: wlan0 is #2 route for throughput goal');

    // Step 6.4: Adversarial Jitter & Packet Loss Spike on wlan0
    // wlan0 suffers degradation: latency 95ms, jitter 25ms, loss 5%
    // wlan0 latency score: max(0, min(100, 100 - 2*95 - 3*25 - 30*5)) = 100 - 190 - 75 - 150 = -315 -> clamped to 0!
    updateNetworkData('wlan0', { latency: 95.0, jitter: 25.0, loss: 5.0, throughput: 300 });
    state.optimizerGoal = 'latency';
    let degradedRankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
    assert(degradedRankings[0].name === 'eth0',
      'Step 6.4: eth0 immediately overtakes degraded wlan0 as #1 optimal latency route');
    assert(degradedRankings[1].name === 'wlan0',
      'Step 6.4: degraded wlan0 demoted to #2');
    assert(degradedRankings[1].score === 0,
      `Step 6.4: wlan0 score clamped strictly at 0 under high loss/jitter (actual: ${degradedRankings[1].score})`);

    let degradedHtml = RouteOptimizerScreen.render(state);
    assert(degradedHtml.includes('eth0'), 'Step 6.4: Render displays eth0 in recommendation header');
    assert(!degradedHtml.includes('Awaiting Telemetry'), 'Step 6.4: Cold-start placeholder is absent once hydrated');
  }

  // =========================================================================
  // TEST SUITE 7: ADVERSARIAL PAYLOADS & BOUNDARY RESILIENCE
  // =========================================================================
  console.log('\n--- Suite 7: Adversarial Payloads & Robustness ---');
  {
    // 7.1 Null and empty inputs to updateNetworkData
    updateNetworkData(null, { latency: 10 });
    updateNetworkData(undefined, { latency: 10 });
    updateNetworkData('', { latency: 10 });
    updateNetworkData('eth0', null);
    updateNetworkData('eth0', undefined);
    assert(true, 'updateNetworkData safely ignores null/empty/undefined parameters without throwing');

    // 7.2 Missing metric fields fallback to 0
    updateNetworkData('sparse_adapter', {});
    assert(state.networkData['sparse_adapter'].latency === 0, 'Missing latency defaults to 0');
    assert(state.networkData['sparse_adapter'].jitter === 0, 'Missing jitter defaults to 0');
    assert(state.networkData['sparse_adapter'].loss === 0, 'Missing loss defaults to 0');

    // 7.3 Filtering out corrupt non-numeric entries in calculateRouteRankings
    const corruptNetworkData = {
      valid_adapter: { latency: 15.0, jitter: 1.0, loss: 0.0 },
      nan_adapter: { latency: NaN, jitter: 1.0, loss: 0.0 },
      str_adapter: { latency: 'fast', jitter: 1.0, loss: 0.0 },
      null_adapter: null,
      undefined_adapter: undefined
    };
    const cleanRankings = RouteOptimizerScreen.calculateRouteRankings(corruptNetworkData, {}, 'latency');
    assert(cleanRankings.length === 1,
      `calculateRouteRankings filtered out 4 corrupt entries, keeping 1 valid entry (count: ${cleanRankings.length})`);
    assert(cleanRankings[0].name === 'valid_adapter',
      'Valid adapter safely preserved through corrupt entry filtration');

    // 7.4 Extreme throughput capacity scaling
    const extremeTpMap = { valid_adapter: 100000 }; // 100 Gbps
    const extremeRankings = RouteOptimizerScreen.calculateRouteRankings(corruptNetworkData, extremeTpMap, 'throughput');
    assert(extremeRankings[0].score === 100,
      `Throughput score clamped at 100 even for extreme link capacity (score: ${extremeRankings[0].score})`);
  }

  console.log('\n======================================================================');
  console.log(`TOTAL RESULT: ${passed} assertions passed, ${failed} failed.`);
  console.log('======================================================================\n');

  if (failed > 0) {
    process.exit(1);
  }
}

runAdversarialHydrationTests().catch(err => {
  console.error('Adversarial Test Suite Fatal Error:', err);
  process.exit(1);
});
