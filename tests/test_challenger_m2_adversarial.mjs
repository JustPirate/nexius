/**
 * Empirical Adversarial Challenger Test Suite — Milestone 2
 * Target: src-ui/js/ipc.js listen() implementation & mockListen retirement
 * Archetype: critic / specialist (Empirical Challenger)
 *
 * Verifies:
 * 1. Absence of mockListen and synthetic timer fallbacks
 * 2. Missing/corrupt globals & error rejection contract
 * 3. Synchronous & asynchronous backend rejection handling
 * 4. Argument forwarding and payload delivery integrity
 * 5. Extreme unlisten idempotency (single, multiple, concurrent, re-entrant)
 * 6. High-concurrency subscription storm (2,000 concurrent listeners, fan-out, churn)
 * 7. Prototype pollution shielding & dynamic injection resilience
 */

import fs from 'fs';
import path from 'path';
import { listen, invoke, isTauri, initWindowControls } from '../src-ui/js/ipc.js';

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

async function runChallengerSuite() {
  console.log('====================================================================');
  console.log('CHALLENGER M2: EMPIRICAL ADVERSARIAL STRESS TEST SUITE');
  console.log('====================================================================');

  // ==========================================================================
  // PART 1: SOURCE AUDIT & ABSENCE OF MOCK LISTEN / SYNTHETIC TIMERS
  // ==========================================================================
  console.log('\n--- PART 1: Source Audit & Absence of Synthetic Fallback ---');
  {
    const ipcPath = path.resolve('src-ui/js/ipc.js');
    assert(fs.existsSync(ipcPath), 'ipc.js exists at expected path');
    const source = fs.readFileSync(ipcPath, 'utf8');

    // Confirm mockListen and mock timer artifacts are 100% gone
    assert(!source.includes('mockListen'), 'No reference to mockListen');
    assert(!source.includes('setInterval'), 'No setInterval timer found in ipc.js');
    assert(!source.includes('clearInterval'), 'No clearInterval found in ipc.js');
    assert(!source.includes('baseLat'), 'No baseLat mock variable');
    assert(!source.includes('baseJitter'), 'No baseJitter mock variable');
    assert(!source.includes('USB tethering'), 'No USB tethering mock adapter reference');
    assert(!source.includes('Math.random() < 0.03'), 'No synthetic packet loss generation');

    // Verify required exports
    assert(typeof listen === 'function', 'listen is exported as a function');
    assert(typeof invoke === 'function', 'invoke is exported as a function');
    assert(typeof isTauri === 'boolean', 'isTauri is exported as a boolean');
    assert(typeof initWindowControls === 'function', 'initWindowControls is exported as a function');
  }

  // ==========================================================================
  // PART 2: MISSING & CORRUPT GLOBALS MATRIX
  // ==========================================================================
  console.log('\n--- PART 2: Missing & Corrupt Globals Error Contracts ---');
  {
    const originalWindow = global.window;
    const testCases = [
      { name: 'window undefined', setup: () => { delete global.window; } },
      { name: 'window is empty object', setup: () => { global.window = {}; } },
      { name: 'window.__TAURI__ is undefined', setup: () => { global.window = { __TAURI__: undefined }; } },
      { name: 'window.__TAURI__ is null', setup: () => { global.window = { __TAURI__: null }; } },
      { name: 'window.__TAURI__.event is undefined', setup: () => { global.window = { __TAURI__: {} }; } },
      { name: 'window.__TAURI__.event is null', setup: () => { global.window = { __TAURI__: { event: null } }; } },
      { name: 'window.__TAURI__.event.listen is undefined', setup: () => { global.window = { __TAURI__: { event: {} } }; } },
      { name: 'window.__TAURI__.event.listen is null', setup: () => { global.window = { __TAURI__: { event: { listen: null } } }; } },
      { name: 'window.__TAURI__.event.listen is false', setup: () => { global.window = { __TAURI__: { event: { listen: false } } }; } },
      { name: 'window.__TAURI__.event.listen is 0', setup: () => { global.window = { __TAURI__: { event: { listen: 0 } } }; } },
      { name: 'window.__TAURI__.event.listen is empty string', setup: () => { global.window = { __TAURI__: { event: { listen: '' } } }; } },
      { name: 'window.__TAURI__.event.listen is NaN', setup: () => { global.window = { __TAURI__: { event: { listen: NaN } } }; } }
    ];

    for (const tc of testCases) {
      tc.setup();
      let callbackInvoked = false;
      let rejected = false;

      try {
        await listen('adversarial://test-channel', () => {
          callbackInvoked = true;
        });
      } catch (err) {
        rejected = true;
        assert(err instanceof Error, `Case [${tc.name}]: listen() rejected with Error instance`);
        assert(
          err.message.includes("Tauri IPC runtime unavailable: cannot listen to 'adversarial://test-channel'"),
          `Case [${tc.name}]: Error message explicitly names event: "${err.message}"`
        );
        assert(
          err.message.includes('window.__TAURI__.event.listen is not defined'),
          `Case [${tc.name}]: Error message indicates missing listen binding`
        );
      }

      assert(rejected, `Case [${tc.name}]: listen() must reject`);
      assert(!callbackInvoked, `Case [${tc.name}]: callback was NEVER invoked`);
    }

    // Sub-case: listen is truthy non-function (e.g. object, number, boolean true)
    {
      const nonFunctionCases = [
        { type: 'object', value: { foo: 'bar' } },
        { type: 'number', value: 42 },
        { type: 'boolean true', value: true }
      ];

      const origError = console.error;
      for (const nfc of nonFunctionCases) {
        let loggedError = null;
        console.error = (...args) => { loggedError = args.join(' '); };

        global.window = { __TAURI__: { event: { listen: nfc.value } } };
        let rejected = false;

        try {
          await listen('adversarial://non-func', () => {});
        } catch (err) {
          rejected = true;
          assert(err instanceof TypeError, `Truthy non-function [${nfc.type}]: throws TypeError (${err.message})`);
          assert(loggedError !== null && loggedError.includes('[IPC Listen Error: adversarial://non-func]'), 'Error logged to console.error');
        }
        assert(rejected, `Truthy non-function [${nfc.type}]: listen() must reject`);
      }
      console.error = origError;
    }

    // Restore window
    if (originalWindow !== undefined) global.window = originalWindow;
    else delete global.window;
  }

  // ==========================================================================
  // PART 3: BACKEND REJECTIONS & THROWING SCENARIOS
  // ==========================================================================
  console.log('\n--- PART 3: Backend Rejections & Exception Handling ---');
  {
    const originalWindow = global.window;
    const origError = console.error;

    // 3.1 Backend throws synchronous error
    {
      let logged = null;
      console.error = (...args) => { logged = args.join(' '); };

      const syncErr = new Error('Immediate synchronous IPC binding fault');
      global.window = {
        __TAURI__: {
          event: {
            listen: () => { throw syncErr; }
          }
        }
      };

      let threw = false;
      try {
        await listen('sync://error', () => {});
      } catch (err) {
        threw = true;
        assert(err === syncErr, 'Exact synchronous Error instance re-thrown');
      }
      assert(threw, 'listen() rejected on synchronous backend throw');
      assert(logged && logged.includes('[IPC Listen Error: sync://error]'), 'Logged to console.error with channel name');
    }

    // 3.2 Backend returns asynchronously rejected promise
    {
      let logged = null;
      console.error = (...args) => { logged = args.join(' '); };

      const asyncErr = new Error('Async transport network failure');
      global.window = {
        __TAURI__: {
          event: {
            listen: async () => {
              await new Promise(r => setTimeout(r, 10));
              throw asyncErr;
            }
          }
        }
      };

      let threw = false;
      try {
        await listen('async://error', () => {});
      } catch (err) {
        threw = true;
        assert(err === asyncErr, 'Exact asynchronous Error instance re-thrown');
      }
      assert(threw, 'listen() rejected on asynchronous backend rejection');
      assert(logged && logged.includes('[IPC Listen Error: async://error]'), 'Logged to console.error');
    }

    // 3.3 Backend rejects with non-Error objects (e.g. string, code object)
    {
      let logged = null;
      console.error = (...args) => { logged = args.join(' '); };

      const customReject = { code: 403, reason: 'IPC permission denied by policy' };
      global.window = {
        __TAURI__: {
          event: {
            listen: async () => { throw customReject; }
          }
        }
      };

      let threw = false;
      try {
        await listen('custom://object-reject', () => {});
      } catch (err) {
        threw = true;
        assert(err === customReject, 'Exact custom error payload preserved');
        assert(err.code === 403, 'Error payload code matches');
      }
      assert(threw, 'listen() rejected with custom object');
      assert(logged && logged.includes('[IPC Listen Error: custom://object-reject]'), 'Logged to console.error');
    }

    console.error = origError;
    if (originalWindow !== undefined) global.window = originalWindow;
    else delete global.window;
  }

  // ==========================================================================
  // PART 4: ARGUMENT FORWARDING, UNICODE & EVENT PAYLOAD FIDELITY
  // ==========================================================================
  console.log('\n--- PART 4: Argument Forwarding & Event Payload Delivery ---');
  {
    const originalWindow = global.window;
    let forwardedEvent = null;
    let forwardedCallback = null;

    global.window = {
      __TAURI__: {
        event: {
          listen: async (evt, cb) => {
            forwardedEvent = evt;
            forwardedCallback = cb;
            return () => {};
          }
        }
      }
    };

    // Test unicode and edge event names
    const edgeNames = [
      'telemetry://tick',
      'route://auto-switched',
      'game://detected',
      'watchdog://tripped',
      'special-event-with-dash-and_underscore',
      'unicode/⚡/кириллица/日本語/🎮',
      '',
      'A'.repeat(500)
    ];

    for (const evtName of edgeNames) {
      const myCallback = () => {};
      await listen(evtName, myCallback);
      assert(forwardedEvent === evtName, `Event name forwarded verbatim (${evtName.slice(0, 30)}...)`);
      assert(forwardedCallback === myCallback, `Callback reference forwarded strictly`);
    }

    // Test diverse payload delivery
    let deliveredPayload = null;
    await listen('payload://test', (event) => {
      deliveredPayload = event.payload;
    });

    const testPayloads = [
      { num: 42, str: 'hello', bool: true },
      null,
      undefined,
      [1, 2, 3, { nested: true }],
      'simple string payload',
      12345.6789,
      { deep: { nested: { array: [1, 2, 3] } } }
    ];

    for (const payload of testPayloads) {
      deliveredPayload = 'UNSET';
      forwardedCallback({ event: 'payload://test', payload });
      assert(deliveredPayload === payload, `Delivered payload type [${typeof payload}] with high fidelity`);
    }

    if (originalWindow !== undefined) global.window = originalWindow;
    else delete global.window;
  }

  // ==========================================================================
  // PART 5: EXTREME UNLISTEN IDEMPOTENCY & LIFECYCLE STRESS
  // ==========================================================================
  console.log('\n--- PART 5: Unlisten Idempotency & Lifecycle Stress ---');
  {
    const originalWindow = global.window;
    let unlistenCalls = 0;
    let isDisposed = false;

    global.window = {
      __TAURI__: {
        event: {
          listen: async (evt, cb) => {
            return () => {
              unlistenCalls++;
              isDisposed = true;
            };
          }
        }
      }
    };

    const unlisten = await listen('idempotency://test', () => {});
    assert(typeof unlisten === 'function', 'listen() resolves to unlisten function');
    assert(unlistenCalls === 0, 'Unlisten not called before invocation');

    // 5.1 Call unlisten 10,000 times synchronously
    console.log('  Testing 10,000 synchronous unlisten invocations...');
    for (let i = 0; i < 10000; i++) {
      unlisten();
    }
    assert(unlistenCalls === 10000, 'All 10,000 unlisten executions succeeded without throwing');
    assert(isDisposed === true, 'Underlying resource is marked disposed');

    // 5.2 Concurrent unlisten calls via Promise.all
    console.log('  Testing 1,000 concurrent unlisten executions...');
    unlistenCalls = 0;
    const concurrentUnlistens = Array.from({ length: 1000 }, () => Promise.resolve().then(() => unlisten()));
    await Promise.all(concurrentUnlistens);
    assert(unlistenCalls === 1000, 'All 1,000 concurrent unlisten calls resolved cleanly');

    // 5.3 Independent subscriptions isolation: two listeners on the same event
    const activeSubs = new Set();
    global.window.__TAURI__.event.listen = async (evt, cb) => {
      const subId = Math.random();
      activeSubs.add(subId);
      return () => {
        activeSubs.delete(subId);
      };
    };

    const unlistenA = await listen('shared://event', () => {});
    const unlistenB = await listen('shared://event', () => {});
    assert(activeSubs.size === 2, 'Two independent subscriptions active');

    unlistenA();
    assert(activeSubs.size === 1, 'Calling unlistenA removes only subscription A; subscription B remains');

    unlistenB();
    assert(activeSubs.size === 0, 'Calling unlistenB removes subscription B; zero subscriptions remain');

    // 5.4 Unlisten called inside the callback itself (self-deregistration on first event)
    let callbackExecutedTimes = 0;
    let selfUnlisten = null;
    let capturedCallback = null;

    global.window.__TAURI__.event.listen = async (evt, cb) => {
      capturedCallback = cb;
      return () => {
        capturedCallback = null;
      };
    };

    selfUnlisten = await listen('self://deregister', (evt) => {
      callbackExecutedTimes++;
      if (selfUnlisten) selfUnlisten();
    });

    assert(capturedCallback !== null, 'Callback registered');
    // First trigger
    if (capturedCallback) capturedCallback({ payload: 'event 1' });
    assert(callbackExecutedTimes === 1, 'Callback executed on first trigger and self-unregistered');
    assert(capturedCallback === null, 'Callback safely deregistered itself during execution');

    if (originalWindow !== undefined) global.window = originalWindow;
    else delete global.window;
  }

  // ==========================================================================
  // PART 6: HIGH CONCURRENCY SUBSCRIPTION STORM & EVENT FAN-OUT (2,000 LISTENERS)
  // ==========================================================================
  console.log('\n--- PART 6: High Concurrency Subscription Storm (2,000 Listeners) ---');
  {
    const originalWindow = global.window;
    const backendRegistry = new Map();
    let subCounter = 0;

    global.window = {
      __TAURI__: {
        event: {
          listen: async (evt, cb) => {
            const id = ++subCounter;
            backendRegistry.set(id, { evt, cb });
            return () => {
              backendRegistry.delete(id);
            };
          }
        }
      }
    };

    const TOTAL_LISTENERS = 2000;
    const receivedCounts = new Array(TOTAL_LISTENERS).fill(0);
    const unlistenFns = new Array(TOTAL_LISTENERS);

    console.log(`  Spawning ${TOTAL_LISTENERS} concurrent listen() calls...`);
    const t0 = performance.now();

    const spawnPromises = [];
    for (let i = 0; i < TOTAL_LISTENERS; i++) {
      const idx = i;
      const channel = `storm://channel-${idx % 20}`;
      spawnPromises.push(
        listen(channel, (event) => {
          receivedCounts[idx] += event.payload.increment;
        }).then(unlisten => {
          unlistenFns[idx] = unlisten;
        })
      );
    }

    await Promise.all(spawnPromises);
    const t1 = performance.now();
    console.log(`  ${TOTAL_LISTENERS} listeners registered in ${(t1 - t0).toFixed(2)} ms (${((TOTAL_LISTENERS / (t1 - t0)) * 1000).toFixed(0)} ops/sec)`);

    assert(backendRegistry.size === TOTAL_LISTENERS, `Backend registry holds exactly ${TOTAL_LISTENERS} active subscriptions`);

    // 6.1 Fan-out event delivery across all channels
    console.log('  Emitting events across all 20 channels (fan-out test)...');
    for (let ch = 0; ch < 20; ch++) {
      const targetChannel = `storm://channel-${ch}`;
      for (const [id, sub] of backendRegistry.entries()) {
        if (sub.evt === targetChannel) {
          sub.cb({ payload: { increment: 1 } });
        }
      }
    }

    const allReceivedOnce = receivedCounts.every(c => c === 1);
    assert(allReceivedOnce, `All ${TOTAL_LISTENERS} listeners received exactly 1 event (zero lost)`);

    // 6.2 Selective unlisten: deregister all even-indexed listeners (1,000 unlistens)
    console.log('  Selectively unlistening 1,000 even-indexed listeners...');
    for (let i = 0; i < TOTAL_LISTENERS; i += 2) {
      unlistenFns[i]();
    }

    assert(backendRegistry.size === TOTAL_LISTENERS / 2, `Backend registry reduced to exactly ${TOTAL_LISTENERS / 2} active listeners`);

    // 6.3 Second fan-out: only odd-indexed listeners should receive event
    for (let ch = 0; ch < 20; ch++) {
      const targetChannel = `storm://channel-${ch}`;
      for (const [id, sub] of backendRegistry.entries()) {
        if (sub.evt === targetChannel) {
          sub.cb({ payload: { increment: 1 } });
        }
      }
    }

    let evenRemainedAtOne = true;
    let oddAdvancedToTwo = true;
    for (let i = 0; i < TOTAL_LISTENERS; i++) {
      if (i % 2 === 0 && receivedCounts[i] !== 1) evenRemainedAtOne = false;
      if (i % 2 !== 0 && receivedCounts[i] !== 2) oddAdvancedToTwo = false;
    }

    assert(evenRemainedAtOne, 'Even-indexed listeners were effectively detached (count remained 1)');
    assert(oddAdvancedToTwo, 'Odd-indexed listeners received second event (count advanced to 2)');

    // 6.4 Clean Teardown: Unlisten all remaining odd listeners
    for (let i = 1; i < TOTAL_LISTENERS; i += 2) {
      unlistenFns[i]();
    }
    assert(backendRegistry.size === 0, 'All listeners cleanly deregistered (registry size 0, no memory leaks)');

    // 6.5 Rapid listen/unlisten churn (1,000 cycles)
    console.log('  Running 1,000 rapid sequential listen-then-unlisten churn cycles...');
    for (let c = 0; c < 1000; c++) {
      const u = await listen('churn://event', () => {});
      u();
    }
    assert(backendRegistry.size === 0, 'After 1,000 rapid churn cycles, registry remains strictly empty');

    if (originalWindow !== undefined) global.window = originalWindow;
    else delete global.window;
  }

  // ==========================================================================
  // PART 7: PROTOTYPE POLLUTION RESILIENCE & DYNAMIC INJECTION
  // ==========================================================================
  console.log('\n--- PART 7: Prototype Pollution Shielding & Dynamic Injection ---');
  {
    const originalWindow = global.window;

    // 7.1 Verify isTauri boolean invariant
    assert(typeof isTauri === 'boolean', `isTauri is strictly boolean: ${isTauri}`);

    // 7.2 Attempt prototype pollution on Object and globalThis
    let pollutedObjectCalled = false;
    let pollutedGlobalCalled = false;

    Object.prototype.mockListen = () => { pollutedObjectCalled = true; };
    globalThis.mockListen = () => { pollutedGlobalCalled = true; };

    // With window absent, listen must throw without invoking prototype methods
    delete global.window;
    try {
      await listen('pollute://test', () => {});
    } catch (e) {
      // expected
    }

    assert(!pollutedObjectCalled, 'Object.prototype.mockListen was NOT called');
    assert(!pollutedGlobalCalled, 'globalThis.mockListen was NOT called');

    delete Object.prototype.mockListen;
    delete globalThis.mockListen;

    // 7.3 Dynamic runtime injection: window.__TAURI__ attached after module loaded
    let dynamicListenCalled = false;
    global.window = {
      __TAURI__: {
        event: {
          listen: async (evt, cb) => {
            dynamicListenCalled = true;
            return () => {};
          }
        }
      }
    };

    const unlisten = await listen('dynamic://channel', () => {});
    assert(dynamicListenCalled === true, 'listen() works dynamically after late runtime injection');
    assert(typeof unlisten === 'function', 'Dynamic injection returns valid unlisten function');

    if (originalWindow !== undefined) global.window = originalWindow;
    else delete global.window;
  }

  // ==========================================================================
  // FINAL SUMMARY & VERDICT CALCULATION
  // ==========================================================================
  console.log('\n====================================================================');
  console.log('FINAL CHALLENGER VERIFICATION SUMMARY:');
  console.log(`Passed assertions: ${passed}`);
  console.log(`Failed assertions: ${failed}`);
  console.log(`Empirical findings/defects identified: ${findings.length}`);
  console.log('====================================================================');

  if (failed > 0 || findings.length > 0) {
    console.error('VERDICT: REQUEST_CHANGES');
    process.exit(1);
  } else {
    console.log('VERDICT: APPROVE');
  }
}

runChallengerSuite().catch(err => {
  console.error('Fatal crash in challenger suite:', err);
  process.exit(1);
});
