/**
 * Empirical Adversarial Challenger Test Suite for Milestone 1 (src-ui/js/ipc.js invoke())
 * Challenger: challenger_m1_1
 * Roles: critic, specialist
 */

import { invoke, isTauri } from '../src-ui/js/ipc.js';
import fs from 'fs';
import path from 'path';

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

async function runTestSuite() {
  console.log('================================================================');
  console.log('CHALLENGER SUITE 1: SOURCE AUDIT & ABSENCE OF MOCK INVOKE');
  console.log('================================================================');
  {
    const ipcPath = path.resolve('src-ui/js/ipc.js');
    assert(fs.existsSync(ipcPath), 'src-ui/js/ipc.js exists on disk');
    const source = fs.readFileSync(ipcPath, 'utf8');

    // 1.1 Verify complete absence of mockInvoke
    assert(!source.includes('mockInvoke'), 'mockInvoke identifier is completely absent from ipc.js');
    assert(!source.includes('Intel(R) Ethernet Controller I225-V'), 'Intel I225-V mock adapter string absent from ipc.js');
    assert(!source.includes('192.168.1.150'), 'Mock IP 192.168.1.150 absent from ipc.js');
    assert(!source.includes('192.168.42.129'), 'Mock USB IP 192.168.42.129 absent from ipc.js');
    assert(!source.includes('confidence_score'), 'Mock route confidence_score absent from ipc.js');
    assert(!source.includes('blocked_app_count_estimate: 12'), 'Mock lockdown count absent from ipc.js');

    // 1.2 Verify export signatures
    assert(source.includes('export async function invoke('), 'export async function invoke is present');
    assert(source.includes('export const isTauri'), 'export const isTauri is present');
    assert(source.includes('export async function listen('), 'export async function listen is present');
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 2: MISSING GLOBALS & ERROR CONTRACTS');
  console.log('================================================================');
  {
    // Save original global state
    const originalWindow = global.window;

    // 2.1 Scenario: typeof window === 'undefined'
    {
      delete global.window;
      assert(typeof window === 'undefined', 'Environment prepared: window is strictly undefined');

      let threw = false;
      try {
        await invoke('get_network_adapters');
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'invoke() threw standard Error');
        assert(
          err.message.includes("Tauri IPC runtime unavailable: cannot invoke 'get_network_adapters'"),
          `Error message mentions command: "${err.message}"`
        );
        assert(
          err.message.includes('window.__TAURI__.core.invoke is not defined'),
          `Error message explains missing global: "${err.message}"`
        );
      }
      assert(threw, 'invoke() rejected when window is undefined');
    }

    // 2.2 Scenario: window is defined, but window.__TAURI__ is undefined
    {
      global.window = {};
      assert(global.window.__TAURI__ === undefined, 'Environment prepared: window is defined, __TAURI__ is undefined');

      let threw = false;
      try {
        await invoke('get_live_metrics');
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'invoke() threw standard Error');
        assert(err.message.includes("cannot invoke 'get_live_metrics'"), 'Error message mentions get_live_metrics');
        assert(err.message.includes('window.__TAURI__.core.invoke is not defined'), 'Error message specifies undefined invoke');
      }
      assert(threw, 'invoke() rejected when window.__TAURI__ is undefined');
    }

    // 2.3 Scenario: window.__TAURI__ is {}, but window.__TAURI__.core is undefined
    {
      global.window = { __TAURI__: {} };
      assert(global.window.__TAURI__.core === undefined, 'Environment prepared: __TAURI__.core is undefined');

      let threw = false;
      try {
        await invoke('evaluate_optimal_route', { goal: 'latency' });
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'invoke() threw standard Error');
        assert(err.message.includes("cannot invoke 'evaluate_optimal_route'"), 'Error message mentions evaluate_optimal_route');
      }
      assert(threw, 'invoke() rejected when window.__TAURI__.core is undefined');
    }

    // 2.4 Scenario: window.__TAURI__.core is {}, but window.__TAURI__.core.invoke is undefined
    {
      global.window = { __TAURI__: { core: {} } };
      assert(global.window.__TAURI__.core.invoke === undefined, 'Environment prepared: __TAURI__.core.invoke is undefined');

      let threw = false;
      try {
        await invoke('apply_preferred_route', { adapter_name: 'eth0' });
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'invoke() threw standard Error');
        assert(err.message.includes("cannot invoke 'apply_preferred_route'"), 'Error message mentions apply_preferred_route');
      }
      assert(threw, 'invoke() rejected when window.__TAURI__.core.invoke is undefined');
    }

    // 2.5 Scenario: window.__TAURI__.core.invoke is null
    {
      global.window = { __TAURI__: { core: { invoke: null } } };
      let threw = false;
      try {
        await invoke('set_gaming_lockdown');
      } catch (err) {
        threw = true;
        assert(err instanceof Error, 'invoke() threw Error when invoke is null');
        assert(err.message.includes("cannot invoke 'set_gaming_lockdown'"), 'Error message matches');
      }
      assert(threw, 'invoke() rejected when window.__TAURI__.core.invoke is null');
    }

    // 2.6 Scenario: window.__TAURI__.core.invoke is false or 0 or empty string
    for (const falsyVal of [false, 0, '']) {
      global.window = { __TAURI__: { core: { invoke: falsyVal } } };
      let threw = false;
      try {
        await invoke('emergency_unlock');
      } catch (err) {
        threw = true;
        assert(err instanceof Error, `invoke() threw Error when invoke is ${JSON.stringify(falsyVal)}`);
      }
      assert(threw, `invoke() rejected when invoke is ${JSON.stringify(falsyVal)}`);
    }

    // 2.7 Scenario: window.__TAURI__.core.invoke is truthy non-function (e.g. true or object)
    {
      const capturedErrors = [];
      const origConsoleError = console.error;
      console.error = (...args) => capturedErrors.push(args);

      global.window = { __TAURI__: { core: { invoke: true } } };
      let threw = false;
      try {
        await invoke('test_non_func');
      } catch (err) {
        threw = true;
        assert(err instanceof TypeError, `invoke() threw TypeError when invoke is truthy non-function: ${err.message}`);
      }
      assert(threw, 'invoke() rejected with TypeError when invoke is truthy non-function');
      assert(capturedErrors.length > 0, 'console.error logged IPC Error for non-function invocation');

      console.error = origConsoleError;
    }

    // Restore original window
    if (originalWindow !== undefined) {
      global.window = originalWindow;
    } else {
      delete global.window;
    }
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 3: LIVE RUNTIME ARGUMENT FORWARDING & RESOLUTION');
  console.log('================================================================');
  {
    const callLog = [];
    let shouldReject = false;
    let rejectionPayload = null;
    let mockResponse = { ok: true };

    // Setup mock Tauri runtime
    global.window = {
      __TAURI__: {
        core: {
          invoke: async (cmd, args) => {
            callLog.push({ cmd, args });
            if (shouldReject) {
              throw rejectionPayload;
            }
            return mockResponse;
          }
        }
      }
    };

    // 3.1 Normal command forwarding
    callLog.length = 0;
    mockResponse = [{ id: 'eth0', name: 'Ethernet' }];
    const res1 = await invoke('get_network_adapters', { include_virtual: false });
    assert(callLog.length === 1, 'window.__TAURI__.core.invoke was called exactly once');
    assert(callLog[0].cmd === 'get_network_adapters', 'Command was forwarded verbatim');
    assert(callLog[0].args.include_virtual === false, 'Args payload was forwarded verbatim');
    assert(Array.isArray(res1) && res1[0].id === 'eth0', 'Returned payload resolved directly');

    // 3.2 Default args handling (omitted args parameter)
    callLog.length = 0;
    mockResponse = { status: 'idle' };
    const res2 = await invoke('check_status');
    assert(callLog.length === 1, 'check_status called invoke');
    assert(typeof callLog[0].args === 'object' && callLog[0].args !== null, 'safeArgs defaulted to an object');
    assert(Object.keys(callLog[0].args).length === 0, 'safeArgs is an empty object {}');
    assert(res2.status === 'idle', 'Resolved response intact');

    // 3.3 Null args handling
    callLog.length = 0;
    mockResponse = 'success';
    const res3 = await invoke('emergency_unlock', null);
    assert(callLog.length === 1, 'emergency_unlock called with null args');
    assert(typeof callLog[0].args === 'object' && callLog[0].args !== null, 'safeArgs converted null to empty object');
    assert(Object.keys(callLog[0].args).length === 0, 'safeArgs is {}');
    assert(res3 === 'success', 'Resolved response intact');

    // 3.4 Undefined args handling
    callLog.length = 0;
    const res4 = await invoke('emergency_unlock', undefined);
    assert(callLog.length === 1, 'emergency_unlock called with undefined args');
    assert(typeof callLog[0].args === 'object' && callLog[0].args !== null, 'safeArgs converted undefined to empty object');
    assert(res4 === 'success', 'Resolved response intact');

    // 3.5 Falsy primitives (false, 0, "") handling
    for (const falsy of [false, 0, '']) {
      callLog.length = 0;
      await invoke('test_falsy', falsy);
      assert(callLog.length === 1, `test_falsy called with ${JSON.stringify(falsy)}`);
      assert(typeof callLog[0].args === 'object' && callLog[0].args !== null, 'safeArgs normalized falsy to {}');
    }

    // 3.6 Deep nested argument payload preservation
    callLog.length = 0;
    const complexPayload = {
      rule: {
        name: 'gaming-mode',
        ports: [80, 443, 27015],
        nested: { a: { b: { c: [null, true, 'hello'] } } }
      }
    };
    mockResponse = { applied: true };
    const resComplex = await invoke('apply_rule', complexPayload);
    assert(callLog[0].args === complexPayload, 'Complex object reference passed directly without mutation');
    assert(resComplex.applied === true, 'Complex call resolved correctly');

    // 3.7 Error rejection propagation (Error instance)
    const capturedErrors = [];
    const origConsoleError = console.error;
    console.error = (...args) => capturedErrors.push(args);

    shouldReject = true;
    rejectionPayload = new Error('Kernel netlink socket failed (EPERM)');
    let threw = false;
    try {
      await invoke('apply_preferred_route', { adapter: 'eth0' });
    } catch (err) {
      threw = true;
      assert(err === rejectionPayload, 'invoke() re-threw exact Error instance');
      assert(err.message === 'Kernel netlink socket failed (EPERM)', 'Error message preserved intact');
    }
    assert(threw, 'invoke() rejected when backend rejected');
    assert(capturedErrors.length > 0, 'console.error logged the error');
    assert(capturedErrors[0][0].includes('[IPC Error: apply_preferred_route]'), 'console.error included command tag');

    // 3.8 String rejection propagation (Tauri Result<T, String> Err representation)
    capturedErrors.length = 0;
    rejectionPayload = 'CommandExecutionError: Device wlan0 busy';
    threw = false;
    try {
      await invoke('set_wifi_channel', { channel: 6 });
    } catch (err) {
      threw = true;
      assert(err === 'CommandExecutionError: Device wlan0 busy', 'invoke() re-threw exact string rejection');
    }
    assert(threw, 'invoke() rejected on string error');
    assert(capturedErrors.length > 0 && capturedErrors[0][0].includes('[IPC Error: set_wifi_channel]'), 'console.error logged string rejection');

    console.error = origConsoleError;
    shouldReject = false;

    // 3.9 Return value types verification (boolean, number, null, empty array)
    for (const testVal of [true, false, 0, 42.5, null, [], { a: 1 }]) {
      mockResponse = testVal;
      const res = await invoke('test_types');
      assert(res === testVal || (Array.isArray(testVal) && Array.isArray(res) && res.length === 0), `Correctly returned ${JSON.stringify(testVal)}`);
    }

    // 3.10 Asynchronous latency resolution
    let asyncResolved = false;
    global.window.__TAURI__.core.invoke = async (cmd, args) => {
      await new Promise(r => setTimeout(r, 30));
      asyncResolved = true;
      return 'delayed_done';
    };
    const asyncRes = await invoke('delayed_cmd');
    assert(asyncResolved === true, 'Asynchronous delay awaited properly');
    assert(asyncRes === 'delayed_done', 'Asynchronous result resolved properly');
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 4: CONCURRENCY, BURST & PROTOTYPE POLLUTION');
  console.log('================================================================');
  {
    // 4.1 High concurrency burst: 5,000 parallel calls
    console.log('  Spawning 5,000 concurrent invoke calls with varied latency...');
    let activeInFlight = 0;
    let peakConcurrency = 0;
    global.window.__TAURI__.core.invoke = async (cmd, args) => {
      activeInFlight++;
      if (activeInFlight > peakConcurrency) peakConcurrency = activeInFlight;
      const delay = Math.floor(Math.random() * 10);
      await new Promise(r => setTimeout(r, delay));
      activeInFlight--;
      return { id: args.callId, double: args.callId * 2 };
    };

    const burstPromises = [];
    for (let i = 0; i < 5000; i++) {
      burstPromises.push(invoke(`cmd_${i % 10}`, { callId: i }));
    }
    const burstResults = await Promise.all(burstPromises);
    assert(burstResults.length === 5000, 'All 5,000 promises resolved');
    assert(activeInFlight === 0, 'All in-flight invocations completed cleanly');
    assert(burstResults[4999].double === 9998, 'Last result matches expected calculation without data clobbering');
    console.log(`  PASS: Peak concurrency reached: ${peakConcurrency} simultaneous in-flight invocations`);

    // 4.2 Prototype pollution defense
    let receivedPayload = null;
    global.window.__TAURI__.core.invoke = async (cmd, args) => {
      receivedPayload = args;
      return true;
    };

    const maliciousPayload = JSON.parse('{"__proto__":{"polluted":true},"constructor":{"prototype":{"polluted":true}}}');
    await invoke('test_payload', maliciousPayload);
    assert(Object.prototype.polluted === undefined, 'Object.prototype was NOT polluted');
    assert(receivedPayload.__proto__ !== undefined, 'Payload passed through safely without poisoning JS runtime');

    // 4.3 Command string variations (symbols, unicode, oversized command names)
    const edgeCommands = [
      'adapter:probe:netlink',
      'cmd-with-dashes',
      'cmd_with_underscores',
      'unicode_命令_🔥',
      'a'.repeat(5000) // Oversized command name
    ];

    for (const cmd of edgeCommands) {
      let forwardedCmd = '';
      global.window.__TAURI__.core.invoke = async (c, a) => {
        forwardedCmd = c;
        return { ok: true };
      };
      await invoke(cmd, { x: 1 });
      assert(forwardedCmd === cmd, `Command "${cmd.slice(0, 20)}..." forwarded verbatim`);
    }
  }

  console.log('\n================================================================');
  console.log('CHALLENGER SUITE 5: IS_TAURI DYNAMIC VS IMPORT-TIME ANALYSIS');
  console.log('================================================================');
  {
    // Review isTauri export
    assert(typeof isTauri === 'boolean', `isTauri is a boolean: ${isTauri}`);
    // Note: isTauri is evaluated at module import time, whereas invoke() evaluates window.__TAURI__ dynamically.
    // In our tests, window was undefined when ipc.js was imported, so isTauri === false.
    // However, invoke() successfully invoked window.__TAURI__.core.invoke in Suite 3 and 4!
    // This proves invoke() is resilient to deferred global Tauri injection!
    assert(isTauri === false, 'isTauri evaluated false at import time in headless node');
    // But invoke() operates dynamically at call-time!
    let dynamicCalled = false;
    global.window.__TAURI__.core.invoke = async () => { dynamicCalled = true; return 'ok'; };
    await invoke('test_dynamic');
    assert(dynamicCalled === true, 'invoke() operates dynamically regardless of import-time isTauri value');
  }

  console.log('\n================================================================');
  console.log(`ALL CHALLENGER TEST SUITES COMPLETED:`);
  console.log(`Total assertions passed: ${passed}`);
  console.log(`Total assertions failed: ${failed}`);
  console.log(`Total empirical findings: ${findings.length}`);
  console.log('================================================================');
}

runTestSuite().catch(err => {
  console.error('Fatal crash in challenger suite:', err);
  process.exit(1);
});
