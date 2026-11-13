/**
 * Empirical Adversarial Challenger Test Suite for Milestone 2 (src-ui/js/ipc.js listen())
 * Target: Retirement of mockListen and live binding to window.__TAURI__.event.listen
 */

import { listen, invoke, isTauri } from '../src-ui/js/ipc.js';
import fs from 'fs';
import path from 'path';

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

async function runTestSuite() {
  console.log('================================================================');
  console.log('CHALLENGER SUITE 1: SOURCE AUDIT & ABSENCE OF MOCK LISTEN');
  console.log('================================================================');
  {
    const ipcPath = path.resolve('src-ui/js/ipc.js');
    assert(fs.existsSync(ipcPath), 'src-ui/js/ipc.js exists on disk');
    const source = fs.readFileSync(ipcPath, 'utf8');

    // 1.1 Verify complete absence of mockListen and mock timer/constants
    assert(!source.includes('mockListen'), 'mockListen identifier is completely absent from ipc.js');
    assert(!source.includes('setInterval'), 'setInterval timer is completely absent from ipc.js');
    assert(!source.includes('USB tethering'), 'USB tethering mock adapter absent from ipc.js');
    assert(!source.includes('baseLat'), 'baseLat mock variable absent from ipc.js');
    assert(!source.includes('baseJitter'), 'baseJitter mock variable absent from ipc.js');
    assert(!source.includes('9.2'), 'Mock latency 9.2 absent from ipc.js');
    assert(!source.includes('21.0'), 'Mock latency 21.0 absent from ipc.js');
    assert(!source.includes('28.0'), 'Mock latency 28.0 absent from ipc.js');

    // 1.2 Verify export signatures and invariants preserved
    assert(source.includes('export async function listen('), 'export async function listen is present');
    assert(source.includes('export async function invoke('), 'export async function invoke is present');
    assert(source.includes('export const isTauri'), 'export const isTauri is present');
    assert(source.includes('export function initWindowControls('), 'export function initWindowControls is present');
    assert(source.includes('window.__TAURI__?.event?.listen'), 'Checks window.__TAURI__?.event?.listen');
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 2: MISSING GLOBALS & ERROR CONTRACTS');
  console.log('================================================================');
  {
    const originalWindow = global.window;
    const originalConsoleError = console.error;

    // 2.1 Scenario: typeof window === 'undefined'
    {
      delete global.window;
      assert(typeof window === 'undefined', 'Environment prepared: window is strictly undefined');

      let threw = false;
      try {
        await listen('telemetry://tick', () => {});
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'listen() threw standard Error');
        assert(err.message.includes('telemetry://tick'), 'Error message mentions event name');
        assert(err.message.includes('window.__TAURI__.event.listen is not defined'), 'Error message specifies missing global');
      }
      assert(threw, 'listen() rejected when window is undefined');
    }

    // 2.2 Scenario: window defined, __TAURI__ undefined
    {
      global.window = {};
      assert(typeof global.window !== 'undefined' && typeof global.window.__TAURI__ === 'undefined', 'Environment prepared: window is defined, __TAURI__ is undefined');

      let threw = false;
      try {
        await listen('route://auto-switched', () => {});
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'listen() threw standard Error');
        assert(err.message.includes('route://auto-switched'), 'Error message mentions event name');
        assert(err.message.includes('window.__TAURI__.event.listen is not defined'), 'Error message specifies missing global');
      }
      assert(threw, 'listen() rejected when window.__TAURI__ is undefined');
    }

    // 2.3 Scenario: __TAURI__ defined, event undefined
    {
      global.window = { __TAURI__: {} };
      let threw = false;
      try {
        await listen('game://detected', () => {});
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'listen() threw standard Error');
        assert(err.message.includes('game://detected'), 'Error message mentions event name');
        assert(err.message.includes('window.__TAURI__.event.listen is not defined'), 'Error message specifies missing global');
      }
      assert(threw, 'listen() rejected when window.__TAURI__.event is undefined');
    }

    // 2.4 Scenario: __TAURI__.event defined, listen undefined
    {
      global.window = { __TAURI__: { event: {} } };
      let threw = false;
      try {
        await listen('watchdog://tripped', () => {});
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'listen() threw standard Error');
        assert(err.message.includes('watchdog://tripped'), 'Error message mentions event name');
        assert(err.message.includes('window.__TAURI__.event.listen is not defined'), 'Error message specifies missing global');
      }
      assert(threw, 'listen() rejected when window.__TAURI__.event.listen is undefined');
    }

    // 2.5 Scenario: falsy listen values
    const falsyValues = [null, false, 0, ''];
    for (const val of falsyValues) {
      global.window = { __TAURI__: { event: { listen: val } } };
      let threw = false;
      try {
        await listen('test_event', () => {});
      } catch (err) {
        threw = true;
        assert(err instanceof Error, `listen() threw Error when listen is ${JSON.stringify(val)}`);
        assert(err.message.includes('window.__TAURI__.event.listen is not defined'), 'Error message matches contract');
      }
      assert(threw, `listen() rejected when listen is ${JSON.stringify(val)}`);
    }

    // 2.6 Scenario: truthy non-function listen (e.g. object or true)
    {
      let capturedLog = null;
      console.error = (...args) => {
        capturedLog = args.join(' ');
      };

      global.window = { __TAURI__: { event: { listen: { notAFunction: true } } } };
      let threw = false;
      try {
        await listen('bad_listen_type', () => {});
      } catch (err) {
        threw = true;
        assert(err instanceof TypeError, `listen() threw TypeError when listen is non-function: ${err.message}`);
      }
      assert(threw, 'listen() rejected with TypeError when listen is truthy non-function');
      assert(capturedLog && capturedLog.includes('[IPC Listen Error: bad_listen_type]'), 'console.error logged IPC Listen Error');

      console.error = originalConsoleError;
    }

    // Restore original window
    if (originalWindow !== undefined) {
      global.window = originalWindow;
    } else {
      delete global.window;
    }
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 3: LIVE RUNTIME DELEGATION, ARGUMENTS & UNLISTEN');
  console.log('================================================================');
  {
    const originalWindow = global.window;
    const originalConsoleError = console.error;

    let listenCalls = [];
    let unlistenCalls = 0;
    const mockUnlisten = () => {
      unlistenCalls++;
    };

    global.window = {
      __TAURI__: {
        event: {
          listen: async (event, callback) => {
            listenCalls.push({ event, callback });
            return mockUnlisten;
          }
        }
      }
    };

    // 3.1 Verify argument forwarding
    const dummyCallback = (e) => { return e; };
    const unlistenFn = await listen('telemetry://tick', dummyCallback);

    assert(listenCalls.length === 1, 'window.__TAURI__.event.listen called exactly once');
    assert(listenCalls[0].event === 'telemetry://tick', 'Event name forwarded verbatim');
    assert(listenCalls[0].callback === dummyCallback, 'Callback reference forwarded verbatim');
    assert(typeof unlistenFn === 'function', 'listen() resolved to an unlisten function');

    // 3.2 Verify unlisten execution & idempotency
    assert(unlistenCalls === 0, 'Unlisten closure not called yet');
    unlistenFn();
    assert(unlistenCalls === 1, 'Unlisten closure executed once');
    unlistenFn();
    assert(unlistenCalls === 2, 'Unlisten closure safely executed a second time without error');

    // 3.3 Verify event payload delivery via callback
    let receivedPayload = null;
    const subscriber = (evt) => {
      receivedPayload = evt.payload;
    };
    await listen('telemetry://tick', subscriber);
    assert(listenCalls.length === 2, 'Second listen call registered');
    const registeredCallback = listenCalls[1].callback;

    // Simulate backend push event
    const sampleTick = {
      adapter: 'eth0',
      latency: 8.4,
      jitter: 0.9,
      loss: 0.0,
      bytes_rx_sec: 1048576,
      bytes_tx_sec: 524288,
      throughput: 1000.0,
      timestamp: Date.now()
    };
    registeredCallback({ event: 'telemetry://tick', id: 101, payload: sampleTick });

    assert(receivedPayload !== null, 'Callback received event');
    assert(receivedPayload.adapter === 'eth0', 'Payload adapter matches');
    assert(receivedPayload.latency === 8.4, 'Payload latency matches');
    assert(receivedPayload.throughput === 1000.0, 'Payload throughput matches');

    // 3.4 Verify backend listen registration rejection handling
    {
      let capturedLog = null;
      console.error = (...args) => {
        capturedLog = args.join(' ');
      };

      const backendError = new Error('Tauri capability forbidden: event not allowed');
      global.window.__TAURI__.event.listen = async () => {
        throw backendError;
      };

      let threw = false;
      try {
        await listen('forbidden://event', () => {});
      } catch (err) {
        threw = true;
        assert(err === backendError, 'listen() re-threw exact Error instance from Tauri');
        assert(err.message === 'Tauri capability forbidden: event not allowed', 'Error message preserved');
      }
      assert(threw, 'listen() rejected when backend listen throws');
      assert(capturedLog && capturedLog.includes('[IPC Listen Error: forbidden://event]'), 'console.error logged IPC Listen Error');

      // Test string rejection
      global.window.__TAURI__.event.listen = async () => {
        throw 'Fatal IPC transport socket drop';
      };

      threw = false;
      try {
        await listen('raw_string_error', () => {});
      } catch (err) {
        threw = true;
        assert(err === 'Fatal IPC transport socket drop', 'listen() re-threw exact string rejection');
      }
      assert(threw, 'listen() rejected when backend rejects with string');
      assert(capturedLog && capturedLog.includes('[IPC Listen Error: raw_string_error]'), 'console.error logged string rejection');

      console.error = originalConsoleError;
    }

    // Restore original window
    if (originalWindow !== undefined) {
      global.window = originalWindow;
    } else {
      delete global.window;
    }
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 4: CONCURRENCY, MULTI-SUBSCRIPTION & ISOLATION');
  console.log('================================================================');
  {
    const originalWindow = global.window;
    const activeListeners = new Map();
    let nextSubId = 1;

    global.window = {
      __TAURI__: {
        event: {
          listen: async (event, callback) => {
            const subId = nextSubId++;
            activeListeners.set(subId, { event, callback });
            return () => {
              activeListeners.delete(subId);
            };
          }
        }
      }
    };

    console.log('  Spawning 1,000 concurrent listen calls across multiple event types...');
    const eventTypes = [
      'telemetry://tick',
      'route://auto-switched',
      'game://detected',
      'watchdog://tripped',
      'adapter://state-change',
      'profile://applied',
      'system://metrics',
      'firewall://blocked',
      'network://loss-detected',
      'dns://benchmark-complete'
    ];

    const promises = [];
    const subscriptions = [];

    for (let i = 0; i < 1000; i++) {
      const evt = eventTypes[i % eventTypes.length];
      const cb = () => {};
      promises.push(
        listen(evt, cb).then(unlisten => {
          subscriptions.push(unlisten);
        })
      );
    }

    await Promise.all(promises);

    assert(subscriptions.length === 1000, 'All 1,000 listen promises resolved');
    assert(activeListeners.size === 1000, 'All 1,000 subscriptions actively registered in backend');

    // Unlisten 500 of them
    console.log('  Unlistening 500 subscriptions...');
    for (let i = 0; i < 500; i++) {
      subscriptions[i]();
    }

    assert(activeListeners.size === 500, 'Exactly 500 active listeners remain registered');

    // Unlisten the remaining 500
    for (let i = 500; i < 1000; i++) {
      subscriptions[i]();
    }

    assert(activeListeners.size === 0, 'All 1,000 subscriptions cleanly removed from backend');

    // Restore original window
    if (originalWindow !== undefined) {
      global.window = originalWindow;
    } else {
      delete global.window;
    }
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 5: DYNAMIC INJECTION & PROTOTYPE POLLUTION SHIELDING');
  console.log('================================================================');
  {
    const originalWindow = global.window;

    // 5.1 Verify isTauri evaluated at import time in node
    assert(typeof isTauri === 'boolean', `isTauri is a boolean: ${isTauri}`);
    assert(isTauri === false, 'isTauri evaluated false at import time in headless node');

    // Dynamically inject window.__TAURI__.event.listen
    let calledDynamically = false;
    global.window = {
      __TAURI__: {
        event: {
          listen: async (evt) => {
            calledDynamically = true;
            return () => {};
          }
        }
      }
    };

    // listen() should work dynamically despite isTauri being false at import time
    await listen('dynamic://check', () => {});
    assert(calledDynamically === true, 'listen() operates dynamically regardless of import-time isTauri value');

    // 5.2 Prototype pollution defense
    let pollutedCalled = false;
    Object.prototype.mockListen = function() {
      pollutedCalled = true;
    };
    globalThis.mockListen = function() {
      pollutedCalled = true;
    };

    // Reset window so listen checks absence
    delete global.window;
    try {
      await listen('prototype://check', () => {});
    } catch (e) {
      // Expected to fail because window is undefined
    }

    assert(pollutedCalled === false, 'Object.prototype.mockListen and globalThis.mockListen were NOT invoked');
    delete Object.prototype.mockListen;
    delete globalThis.mockListen;

    // 5.3 Special and unicode event names
    global.window = {
      __TAURI__: {
        event: {
          listen: async (evt) => {
            return () => {};
          }
        }
      }
    };

    const specialEvents = [
      'event://custom-dash',
      'event://custom_underscore',
      'event://测试_unicode_🚀',
      'custom.dot.namespace',
      ''
    ];

    for (const evt of specialEvents) {
      const unlisten = await listen(evt, () => {});
      assert(typeof unlisten === 'function', `Special event name '${evt}' accepted and returned unlisten function`);
    }

    // Restore original window
    if (originalWindow !== undefined) {
      global.window = originalWindow;
    } else {
      delete global.window;
    }
  }

  console.log('\n================================================================');
  console.log(`ALL CHALLENGER TEST SUITES COMPLETED:`);
  console.log(`Total assertions passed: ${passed}`);
  console.log(`Total assertions failed: ${failed}`);
  console.log('================================================================');
  if (failed > 0) {
    process.exit(1);
  }
}

runTestSuite().catch(err => {
  console.error('Unhandled failure in Challenger Test Suite:', err);
  process.exit(1);
});
