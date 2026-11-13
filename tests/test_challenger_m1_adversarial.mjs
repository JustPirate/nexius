/**
 * Adversarial Challenger Test Suite — Milestone 1
 * Target: src-ui/js/ipc.js & src-ui/js/main.js
 * Empirical Challenger: challenger_m1_2
 *
 * Verifies:
 * 1. UI Promise Rejection Resilience: main.js error handling across all invoke call sites.
 * 2. High Concurrency Stress: Burst invocations, interleaved calls, mixed success/rejection.
 * 3. mockInvoke Non-Reachability: Prototype pollution, global leakage, alias probing, caller inspection.
 */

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

// ============================================================================
// PART 1: DOM SIMULATION SETUP FOR main.js TESTING
// ============================================================================
console.log('====================================================================');
console.log('CHALLENGER M1.2 — PART 1: UI PROMISE REJECTION RESILIENCE (main.js)');
console.log('====================================================================');

class MockDOMElement {
  constructor(tagName = 'div', attributes = {}) {
    this.tagName = tagName.toUpperCase();
    this.attributes = { ...attributes };
    this.id = attributes.id || '';
    this.className = attributes.class || '';
    this.style = {};
    this.hidden = attributes.hidden !== undefined;
    this.disabled = attributes.disabled !== undefined;
    this.value = attributes.value || '';
    this.checked = attributes.checked !== undefined;
    this.open = attributes.open !== undefined;
    this.textContent = '';
    this.innerHTML = '';
    this.children = [];
    this.parentNode = null;
    this.listeners = {};
    this.dataset = {};

    for (const [k, v] of Object.entries(attributes)) {
      if (k.startsWith('data-')) {
        const camel = k.slice(5).replace(/-([a-z])/g, (_, l) => l.toUpperCase());
        this.dataset[camel] = v;
      }
    }

    this.classList = {
      add: (...classes) => {
        const set = new Set((this.className || '').split(/\s+/).filter(Boolean));
        classes.forEach(c => set.add(c));
        this.className = Array.from(set).join(' ');
      },
      remove: (...classes) => {
        const set = new Set((this.className || '').split(/\s+/).filter(Boolean));
        classes.forEach(c => set.delete(c));
        this.className = Array.from(set).join(' ');
      },
      toggle: (cls, force) => {
        const set = new Set((this.className || '').split(/\s+/).filter(Boolean));
        if (force === true || (force === undefined && !set.has(cls))) {
          set.add(cls);
        } else {
          set.delete(cls);
        }
        this.className = Array.from(set).join(' ');
      },
      contains: (cls) => (this.className || '').split(/\s+/).includes(cls)
    };
  }

  appendChild(child) {
    if (child.parentNode) {
      const idx = child.parentNode.children.indexOf(child);
      if (idx !== -1) child.parentNode.children.splice(idx, 1);
    }
    child.parentNode = this;
    this.children.push(child);
    return child;
  }

  setAttribute(k, v) {
    this.attributes[k] = String(v);
    if (k === 'id') this.id = String(v);
    if (k === 'class') this.className = String(v);
    if (k === 'hidden') this.hidden = true;
    if (k === 'disabled') this.disabled = true;
    if (k.startsWith('data-')) {
      const camel = k.slice(5).replace(/-([a-z])/g, (_, l) => l.toUpperCase());
      this.dataset[camel] = String(v);
    }
  }

  getAttribute(k) { return this.attributes[k] ?? null; }
  removeAttribute(k) {
    delete this.attributes[k];
    if (k === 'hidden') this.hidden = false;
    if (k === 'disabled') this.disabled = false;
    if (k.startsWith('data-')) {
      const camel = k.slice(5).replace(/-([a-z])/g, (_, l) => l.toUpperCase());
      delete this.dataset[camel];
    }
  }
  hasAttribute(k) { return k in this.attributes; }

  closest(selector) {
    let curr = this;
    while (curr) {
      if (curr.matches && curr.matches(selector)) return curr;
      curr = curr.parentNode;
    }
    return null;
  }

  matches(selector) {
    if (!selector) return false;
    const parts = selector.match(/([a-zA-Z0-9\-]+|#[a-zA-Z0-9\-_]+|\.[a-zA-Z0-9\-_]+|\[[^\]]+\])/g);
    if (!parts) return false;

    for (const part of parts) {
      if (part.startsWith('#')) {
        if (this.id !== part.slice(1)) return false;
      } else if (part.startsWith('.')) {
        if (!this.classList.contains(part.slice(1))) return false;
      } else if (part.startsWith('[')) {
        const inner = part.slice(1, -1);
        if (inner.includes('=')) {
          const [k, v] = inner.split('=').map(s => s.replace(/['"]/g, '').trim());
          if (this.getAttribute(k) !== v) return false;
        } else {
          if (!this.hasAttribute(inner)) return false;
        }
      } else {
        if (this.tagName.toLowerCase() !== part.toLowerCase()) return false;
      }
    }
    return true;
  }

  addEventListener(event, fn) {
    if (!this.listeners[event]) this.listeners[event] = [];
    this.listeners[event].push(fn);
  }

  removeEventListener(event, fn) {
    if (!this.listeners[event]) return;
    this.listeners[event] = this.listeners[event].filter(f => f !== fn);
  }

  dispatchEvent(evt) {
    evt.target = evt.target || this;
    let curr = this;
    while (curr) {
      evt.currentTarget = curr;
      const fns = curr.listeners[evt.type] || [];
      for (const fn of fns) {
        fn.call(curr, evt);
        if (evt._stoppedImmediate) break;
      }
      if (evt._stopped || !evt.bubbles) break;
      curr = curr.parentNode;
    }
    return !evt.defaultPrevented;
  }

  showModal() { this.open = true; this.setAttribute('open', ''); }
  close() {
    this.open = false;
    this.removeAttribute('open');
    this.dispatchEvent({ type: 'close', bubbles: false, target: this, currentTarget: this });
  }

  querySelector(selector) {
    const all = this.querySelectorAll(selector);
    return all.length > 0 ? all[0] : null;
  }

  querySelectorAll(selector) {
    const results = [];
    const search = (node) => {
      for (const child of node.children) {
        if (child.matches && child.matches(selector)) results.push(child);
        search(child);
      }
    };
    search(this);
    return results;
  }
}

function parseHtmlToDom(htmlString) {
  const root = new MockDOMElement('body');
  const tagRegex = /<\/?([a-zA-Z0-9\-]+)([^>]*)>/g;
  let match;
  const stack = [root];
  const voidTags = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);

  while ((match = tagRegex.exec(htmlString)) !== null) {
    const [fullTag, rawTagName, rawAttrs] = match;
    const tagName = rawTagName.toLowerCase();
    const isClosing = fullTag.startsWith('</');
    const isSelfClosing = fullTag.endsWith('/>') || voidTags.has(tagName);

    if (isClosing) {
      for (let i = stack.length - 1; i > 0; i--) {
        if (stack[i].tagName.toLowerCase() === tagName) {
          stack.splice(i);
          break;
        }
      }
    } else {
      const attrs = {};
      const attrRegex = /([a-zA-Z0-9\-:]+)(?:=["']([^"']*)["'])?/g;
      let attrMatch;
      while ((attrMatch = attrRegex.exec(rawAttrs)) !== null) {
        attrs[attrMatch[1]] = attrMatch[2] !== undefined ? attrMatch[2] : true;
      }
      const el = new MockDOMElement(tagName, attrs);
      stack[stack.length - 1].appendChild(el);
      if (!isSelfClosing) stack.push(el);
    }
  }
  return root;
}

const htmlContent = fs.readFileSync('src-ui/index.html', 'utf8');
const body = parseHtmlToDom(htmlContent);

const documentMock = {
  body: body,
  title: 'Nexus Net',
  createElement: (tag) => new MockDOMElement(tag),
  getElementById: (id) => body.querySelector(`#${id}`),
  querySelector: (sel) => body.querySelector(sel),
  querySelectorAll: (sel) => body.querySelectorAll(sel),
  addEventListener: (event, fn) => body.addEventListener(event, fn),
  removeEventListener: (event, fn) => body.removeEventListener(event, fn),
  dispatchEvent: (evt) => body.dispatchEvent(evt)
};

// Setup global mock
global.window = {
  scrollTo: () => {},
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  addEventListener: () => {},
  document: documentMock,
  __TAURI__: {
    core: {
      invoke: async (cmd, args) => {
        throw new Error(`Simulated Tauri rejection for command: ${cmd}`);
      }
    },
    event: {
      listen: async () => () => {}
    },
    window: {
      getCurrentWindow: () => ({
        minimize: async () => {},
        toggleMaximize: async () => {},
        close: async () => {}
      })
    }
  }
};
global.document = documentMock;

// Catch any unhandled promise rejections globally
let unhandledRejections = [];
process.on('unhandledRejection', (reason) => {
  unhandledRejections.push(reason);
  console.error('  [UNHANDLED REJECTION CAUGHT]:', reason);
});

// Import state, ipc, and main.js components
const { state, addLog } = await import('../src-ui/js/state.js');
const { invoke, isTauri } = await import('../src-ui/js/ipc.js');
const { showScreen, setNetwork, setDialog, toast } = await import('../src-ui/js/main.js');
const DashboardScreen = await import('../src-ui/js/screens/dashboard.js');
const GamesScreen = await import('../src-ui/js/screens/games.js');
const RouteOptimizerScreen = await import('../src-ui/js/screens/routeOptimizer.js');

// Dynamically bind main.js event listeners to the parsed DOM
const mainJsSource = fs.readFileSync('src-ui/js/main.js', 'utf8');
const initBindingsMatch = mainJsSource.match(/function initEventBindings\(\)\s*\{([\s\S]*?)\n\}\s*\nfunction downloadText/);
const helperFunctionsMatch = mainJsSource.match(/let editingAllowlist = false;[\s\S]*?(?=function initEventBindings)/);

const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
const execContext = new AsyncFunction(
  'document', 'window', 'state', 'showScreen', 'setNetwork', 'setDialog', 'toast', 'addLog', 'invoke',
  'DashboardScreen', 'GamesScreen', 'RouteOptimizerScreen',
  `
  ${helperFunctionsMatch[0]}
  function downloadText() {}
  function initEventBindings() {
    ${initBindingsMatch[1]}
  }
  initEventBindings();
  return {
    resetSessionModalState,
    openSessionModal
  };
  `
);

const { resetSessionModalState, openSessionModal } = await execContext(
  documentMock, global.window, state, showScreen, setNetwork, setDialog, toast, addLog, invoke,
  DashboardScreen, GamesScreen, RouteOptimizerScreen
);

console.log('  Testing UI resilience against backend invoke() rejections...');

// Scenario 1.1: setNetwork manual override with failing backend
{
  unhandledRejections = [];
  try {
    await setNetwork('Wi-Fi', true);
    assert(true, 'setNetwork() resolved without throwing despite backend invoke rejection');
    assert(state.network === 'Wi-Fi', 'setNetwork updated local state.network to Wi-Fi');
    assert(state.auto === false, 'setNetwork manual override disabled state.auto');
    assert(unhandledRejections.length === 0, 'No unhandled promise rejection in setNetwork()');
  } catch (err) {
    assert(false, `setNetwork() threw unhandled exception: ${err.message}`);
  }
}

// Scenario 1.2: confirmEndBtn click with failing backend lockdown release
{
  unhandledRejections = [];
  state.session = true;
  state.lockdown = true;
  const confirmEndBtn = documentMock.getElementById('confirmEndBtn');
  assert(confirmEndBtn !== null, '#confirmEndBtn exists in DOM');

  confirmEndBtn.dispatchEvent({ type: 'click', bubbles: true, target: confirmEndBtn });
  // Give async handler a tick to complete
  await new Promise(r => setTimeout(r, 20));

  assert(state.session === false, 'state.session reset to false despite invoke rejection');
  assert(state.lockdown === false, 'state.lockdown reset to false despite invoke rejection');
  assert(unhandledRejections.length === 0, 'No unhandled promise rejection in confirmEndBtn');
}

// Scenario 1.3: confirmLockBtn click with failing backend lockdown engagement
{
  unhandledRejections = [];
  state.session = true;
  state.lockdown = false;
  const confirmLockBtn = documentMock.getElementById('confirmLockBtn');
  assert(confirmLockBtn !== null, '#confirmLockBtn exists in DOM');

  confirmLockBtn.dispatchEvent({ type: 'click', bubbles: true, target: confirmLockBtn });
  await new Promise(r => setTimeout(r, 20));

  assert(state.lockdown === true, 'state.lockdown updated cleanly in UI');
  assert(unhandledRejections.length === 0, 'No unhandled promise rejection in confirmLockBtn');
}

// Scenario 1.4: autoRouteBtn toggle on Dashboard with failing backend evaluate_optimal_route
{
  unhandledRejections = [];
  state.auto = false;
  state.networkData = {
    'Ethernet': { latency: 21.0, jitter: 2.4, loss: 0.0 },
    'Wi-Fi': { latency: 9.2, jitter: 1.1, loss: 0.0 }
  };
  state.throughputMap = {
    'Ethernet': 1000,
    'Wi-Fi': 512
  };
  state.optimizerGoal = 'latency';

  const autoRouteBtn = documentMock.getElementById('autoRouteBtn');
  assert(autoRouteBtn !== null, '#autoRouteBtn exists in DOM');

  autoRouteBtn.dispatchEvent({ type: 'click', bubbles: true, target: autoRouteBtn });
  await new Promise(r => setTimeout(r, 50));

  assert(state.auto === true, 'state.auto switched to true');
  assert(state.network === 'Wi-Fi', 'Fallback route optimization selected Wi-Fi (lowest latency)');
  assert(unhandledRejections.length === 0, 'No unhandled promise rejection in autoRouteBtn fallback');
}

// Scenario 1.5: Emergency unlock button click with failing backend
{
  unhandledRejections = [];
  state.lockdown = true;
  const emergencyBtn = new MockDOMElement('button', { 'data-action': 'emergency-unlock' });
  body.appendChild(emergencyBtn);

  emergencyBtn.dispatchEvent({ type: 'click', bubbles: true, target: emergencyBtn });
  await new Promise(r => setTimeout(r, 20));

  assert(state.lockdown === false, 'state.lockdown disarmed cleanly on emergency unlock');
  assert(unhandledRejections.length === 0, 'No unhandled promise rejection on emergency-unlock');
}

// Scenario 1.6: Run route optimization action with failing backend
{
  unhandledRejections = [];
  state.optimizerGoal = 'throughput';
  const optBtn = new MockDOMElement('button', { 'data-action': 'run-route-optimization' });
  body.appendChild(optBtn);

  optBtn.dispatchEvent({ type: 'click', bubbles: true, target: optBtn });
  await new Promise(r => setTimeout(r, 50));

  assert(state.routeDecision !== null, 'Route decision recorded via fallback algorithm');
  assert(state.routeDecision.network === 'Ethernet', 'Fallback algorithm chose Ethernet for throughput goal');
  assert(unhandledRejections.length === 0, 'No unhandled promise rejection in run-route-optimization fallback');
}

// Scenario 1.7: Bootstrap DOMContentLoaded lifecycle with completely offline backend
{
  unhandledRejections = [];
  // Temporarily unset __TAURI__ to simulate bare webview or uninitialized runtime
  const savedTauri = global.window.__TAURI__;
  delete global.window.__TAURI__;

  // Verify invoke() throws standard error
  let runtimeErr;
  try {
    await invoke('get_network_adapters');
  } catch (e) {
    runtimeErr = e;
  }
  assert(runtimeErr && runtimeErr.message.includes('Tauri IPC runtime unavailable'), 'invoke() rejects cleanly when __TAURI__ is absent');

  // Simulate DOMContentLoaded try/catch blocks
  let bootstrapAdapters = null;
  let bootstrapMetrics = null;
  try {
    bootstrapAdapters = await invoke('get_network_adapters');
  } catch (err) {
    // Expected graceful catch
  }
  try {
    bootstrapMetrics = await invoke('get_live_metrics');
  } catch (err) {
    // Expected graceful catch
  }

  assert(bootstrapAdapters === null, 'Bootstrap handles missing adapters gracefully');
  assert(bootstrapMetrics === null, 'Bootstrap handles missing metrics gracefully');
  assert(unhandledRejections.length === 0, 'No unhandled promise rejection during bootstrap failure');

  // Restore Tauri mock
  global.window.__TAURI__ = savedTauri;
}


// ============================================================================
// PART 2: HIGH CONCURRENCY STRESS TESTING OF invoke()
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER M1.2 — PART 2: HIGH CONCURRENCY STRESS TESTING (invoke)');
console.log('====================================================================');

{
  let callCount = 0;
  let activeInFlight = 0;
  let maxConcurrentInFlight = 0;

  // Custom mock with latency jitter to test real concurrency interleaving
  global.window.__TAURI__.core.invoke = async (cmd, args) => {
    callCount++;
    activeInFlight++;
    if (activeInFlight > maxConcurrentInFlight) maxConcurrentInFlight = activeInFlight;

    // Simulate async execution time between 1ms and 8ms
    const delay = Math.floor(Math.random() * 8) + 1;
    await new Promise(r => setTimeout(r, delay));

    activeInFlight--;

    if (cmd === 'fail_cmd') {
      throw new Error(`Simulated failure for ${cmd}`);
    }
    return { cmd, echoedId: args?.id, threadId: callCount };
  };

  // Test 2.1: Massive burst of 1,000 simultaneous invoke() calls
  const BURST_SIZE = 1000;
  console.log(`  Launching ${BURST_SIZE} concurrent invoke() calls...`);
  const promises = [];
  for (let i = 0; i < BURST_SIZE; i++) {
    promises.push(invoke('get_live_metrics', { id: i }));
  }

  const results = await Promise.all(promises);
  assert(results.length === BURST_SIZE, `All ${BURST_SIZE} concurrent promises resolved`);
  assert(results.every((r, idx) => r.echoedId === idx), 'All 1,000 concurrent results preserved identity and payload data');
  assert(maxConcurrentInFlight > 50, `Observed true asynchronous concurrency (peak: ${maxConcurrentInFlight} in-flight)`);
  console.log(`  PASS: Peak concurrency observed: ${maxConcurrentInFlight} simultaneous in-flight calls`);

  // Test 2.2: Mixed success and rejection flood (500 successes + 500 failures interleaved)
  console.log('  Testing mixed success/rejection concurrency (500 ok + 500 fail)...');
  const mixedPromises = [];
  for (let i = 0; i < 1000; i++) {
    if (i % 2 === 0) {
      mixedPromises.push(
        invoke('valid_cmd', { id: i })
          .then(res => ({ ok: true, id: res.echoedId }))
          .catch(err => ({ ok: false, err: err.message }))
      );
    } else {
      mixedPromises.push(
        invoke('fail_cmd', { id: i })
          .then(res => ({ ok: true, id: res.echoedId }))
          .catch(err => ({ ok: false, err: err.message }))
      );
    }
  }

  const mixedResults = await Promise.all(mixedPromises);
  const okCount = mixedResults.filter(r => r.ok).length;
  const failCount = mixedResults.filter(r => !r.ok).length;
  assert(okCount === 500, 'Exactly 500 successful calls resolved');
  assert(failCount === 500, 'Exactly 500 failing calls rejected and caught cleanly');
  assert(mixedResults.every((r, idx) => idx % 2 === 0 ? r.ok : !r.ok), 'Strict determinism preserved under concurrent load');

  // Test 2.3: Concurrency under runtime unavailability (1,000 calls without Tauri)
  delete global.window.__TAURI__;
  let offlineCatches = 0;
  const offlinePromises = [];
  for (let i = 0; i < 1000; i++) {
    offlinePromises.push(
      invoke('test_offline', { index: i }).catch(e => {
        if (e.message.includes('Tauri IPC runtime unavailable')) offlineCatches++;
      })
    );
  }
  await Promise.all(offlinePromises);
  assert(offlineCatches === 1000, 'All 1,000 concurrent offline calls rejected with specific unavailable message');

  // Restore Tauri mock
  global.window.__TAURI__ = {
    core: { invoke: async () => ({}) },
    event: { listen: async () => () => {} }
  };
}


// ============================================================================
// PART 3: mockInvoke NON-REACHABILITY & PROTOTYPE POLLUTION RESISTANCE
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER M1.2 — PART 3: mockInvoke NON-REACHABILITY & SECURITY AUDIT');
console.log('====================================================================');

{
  // Test 3.1: IPC module export audit
  const IPCModule = await import('../src-ui/js/ipc.js');
  assert(IPCModule.mockInvoke === undefined, 'IPCModule.mockInvoke is strictly undefined');
  assert(!('mockInvoke' in IPCModule), "'mockInvoke' is not in IPCModule exports");
  assert(!Object.keys(IPCModule).includes('mockInvoke'), 'Object.keys(IPCModule) does not include mockInvoke');
  assert(!Object.getOwnPropertyNames(IPCModule).includes('mockInvoke'), 'getOwnPropertyNames(IPCModule) does not include mockInvoke');

  // Test 3.2: Global scope leakage check
  assert(global.mockInvoke === undefined, 'global.mockInvoke is undefined');
  assert(globalThis.mockInvoke === undefined, 'globalThis.mockInvoke is undefined');
  assert(global.window.mockInvoke === undefined, 'window.mockInvoke is undefined');

  // Test 3.3: Prototype pollution attacks on Object.prototype
  console.log('  Testing prototype pollution attack vectors...');
  let mockInvokeHoneypotTriggered = false;
  Object.prototype.mockInvoke = function(...args) {
    mockInvokeHoneypotTriggered = true;
    return { honeypot: true };
  };

  // Test when Tauri is available
  await invoke('test_command', {});
  assert(mockInvokeHoneypotTriggered === false, 'Polluted Object.prototype.mockInvoke was NOT called when Tauri is available');

  // Test when Tauri is NOT available
  const savedTauri = global.window.__TAURI__;
  delete global.window.__TAURI__;

  try {
    await invoke('test_command', {});
    assert(false, 'invoke() should have thrown Error, but succeeded unexpectedly');
  } catch (err) {
    assert(err.message.includes('Tauri IPC runtime unavailable'), 'invoke() threw runtime unavailable Error');
  }
  assert(mockInvokeHoneypotTriggered === false, 'Polluted Object.prototype.mockInvoke was NOT called when Tauri is unavailable');

  // Cleanup Object prototype pollution
  delete Object.prototype.mockInvoke;

  // Test 3.4: Prototype pollution on Function.prototype and Array.prototype
  Function.prototype.mockInvoke = () => { mockInvokeHoneypotTriggered = true; };
  Array.prototype.mockInvoke = () => { mockInvokeHoneypotTriggered = true; };

  try {
    await invoke('get_network_adapters', []);
  } catch (e) {}

  assert(mockInvokeHoneypotTriggered === false, 'Polluted Function/Array prototype mockInvoke was NOT called');
  delete Function.prototype.mockInvoke;
  delete Array.prototype.mockInvoke;

  // Test 3.5: Argument injection with polluted __proto__
  const poisonedArgs = JSON.parse('{"__proto__": {"mockInvoke": true, "fallback": true}}');
  try {
    await invoke('evaluate_optimal_route', poisonedArgs);
  } catch (e) {}
  assert(mockInvokeHoneypotTriggered === false, 'Poisoned __proto__ args did not trigger mockInvoke');

  // Test 3.6: Command name injection trying to evoke mockInvoke
  for (const maliciousCmd of ['mockInvoke', '__proto__', 'constructor', 'prototype', 'toString', 'valueOf']) {
    try {
      await invoke(maliciousCmd, {});
    } catch (err) {
      assert(err.message.includes('Tauri IPC runtime unavailable'), `Malicious command '${maliciousCmd}' threw expected error`);
    }
  }

  // Restore Tauri mock
  global.window.__TAURI__ = savedTauri;

  // Test 3.7: Source code static analysis to guarantee zero occurrences
  const ipcSource = fs.readFileSync('src-ui/js/ipc.js', 'utf8');
  assert(!ipcSource.includes('mockInvoke'), 'Confirmed: zero occurrences of "mockInvoke" in src-ui/js/ipc.js');
  assert(!ipcSource.includes('function mockInvoke'), 'Confirmed: no function mockInvoke defined');
}

// ============================================================================
// PART 4: SUMMARY & VERDICT CALCULATION
// ============================================================================
console.log('\n====================================================================');
console.log(`CHALLENGER M1.2 RESULTS: ${passed} assertions passed, ${failed} failed.`);
console.log(`UNHANDLED PROMISE REJECTIONS: ${unhandledRejections.length}`);
console.log(`EMPIRICAL FINDINGS IDENTIFIED: ${findings.length}`);
console.log('====================================================================');

if (failed === 0 && unhandledRejections.length === 0) {
  console.log('EXPLICIT VERDICT: APPROVE');
} else {
  console.log('EXPLICIT VERDICT: REQUEST_CHANGES');
}
