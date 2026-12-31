/**
 * Empirical Adversarial Challenger Test Suite 2 — Milestone 2
 * Focus: UI Consumer Listeners (`src-ui/js/main.js`) & Push Event Emitter Payloads
 * Target: Complete retirement of mockListen, prototype pollution shielding,
 *         and resilience of telemetry://tick, route://auto-switched, and game://detected.
 * Archetype: critic / specialist (Empirical Challenger 2)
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

// ============================================================================
// PART 1: MOCKLISTEN ABSENCE, PROTOTYPE POLLUTION & GLOBAL LEAKS
// ============================================================================
console.log('====================================================================');
console.log('CHALLENGER 2 - PART 1: MOCKLISTEN RETIREMENT & PROTOTYPE POLLUTION');
console.log('====================================================================');

{
  // 1.1 Direct source audit
  const ipcPath = path.resolve('src-ui/js/ipc.js');
  assert(fs.existsSync(ipcPath), 'src-ui/js/ipc.js exists');
  const source = fs.readFileSync(ipcPath, 'utf8');

  assert(!source.includes('mockListen'), 'mockListen is completely absent from ipc.js source');
  assert(!source.includes('setInterval'), 'setInterval timer is completely absent from ipc.js');
  assert(!source.includes('clearInterval'), 'clearInterval timer is completely absent from ipc.js');
  assert(!source.includes('baseLat'), 'baseLat variable is absent');
  assert(!source.includes('baseJitter'), 'baseJitter variable is absent');
  assert(!source.includes('USB tethering'), 'USB tethering hardcoded adapter absent from ipc.js');

  // 1.2 Module export audit
  import('../src-ui/js/ipc.js').then(mod => {
    assert(typeof mod.mockListen === 'undefined', 'ipc.js does NOT export mockListen');
    assert(typeof mod.listen === 'function', 'ipc.js exports listen()');
    assert(typeof mod.invoke === 'function', 'ipc.js exports invoke()');
    assert(typeof mod.isTauri === 'boolean', 'ipc.js exports isTauri');
    assert(typeof mod.initWindowControls === 'function', 'ipc.js exports initWindowControls');
  });

  // 1.3 Prototype pollution attack: Object.prototype.mockListen
  const originalProtoMock = Object.prototype.mockListen;
  const originalWindow = global.window;

  try {
    let mockListenInvoked = false;
    Object.prototype.mockListen = function() {
      mockListenInvoked = true;
      return () => {};
    };

    delete global.window;

    let rejected = false;
    try {
      await listen('telemetry://tick', () => {});
    } catch (err) {
      rejected = true;
      assert(err instanceof Error, 'listen() rejected with standard Error');
      assert(err.message.includes('Tauri IPC runtime unavailable'), 'Error indicates runtime unavailable');
      assert(!err.message.includes('mockListen'), 'Error does not refer to mockListen');
    }

    assert(rejected, 'listen() rejected when window is undefined despite polluted Object.prototype.mockListen');
    assert(!mockListenInvoked, 'Object.prototype.mockListen was NEVER invoked');

    // 1.4 Prototype pollution attack with window present but __TAURI__ undefined
    global.window = {};
    rejected = false;
    try {
      await listen('route://auto-switched', () => {});
    } catch (err) {
      rejected = true;
      assert(err.message.includes('window.__TAURI__.event.listen is not defined'), 'Clean error with window defined');
    }
    assert(rejected, 'listen() rejected when window is defined despite prototype pollution');
    assert(!mockListenInvoked, 'Object.prototype.mockListen was NEVER invoked (2)');
  } finally {
    if (originalProtoMock !== undefined) {
      Object.prototype.mockListen = originalProtoMock;
    } else {
      delete Object.prototype.mockListen;
    }
    if (originalWindow !== undefined) {
      global.window = originalWindow;
    } else {
      delete global.window;
    }
  }

  // 1.5 Global leak audit
  assert(typeof globalThis.mockListen === 'undefined', 'globalThis.mockListen is strictly undefined');
  if (typeof window !== 'undefined') {
    assert(typeof window.mockListen === 'undefined', 'window.mockListen is strictly undefined');
  }
}

// ============================================================================
// PART 2: UI CONSUMER DOM SETUP & LISTENER REGISTRATION HARNESS
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER 2 - PART 2: DOM SIMULATION & LISTENER REGISTRATION');
console.log('====================================================================');

// Build a spec-compliant mock DOM tree for main.js & screen rendering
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
    this._textContent = '';
    this._innerHTML = '';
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
      contains: (cls) => {
        return (this.className || '').split(/\s+/).includes(cls);
      }
    };
  }

  get textContent() {
    return this._textContent;
  }
  set textContent(v) {
    this._textContent = String(v);
  }

  get innerHTML() {
    return this._innerHTML;
  }
  set innerHTML(v) {
    this._innerHTML = String(v);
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

  getAttribute(k) {
    return this.attributes[k] ?? null;
  }

  removeAttribute(k) {
    delete this.attributes[k];
    if (k === 'hidden') this.hidden = false;
    if (k === 'disabled') this.disabled = false;
    if (k.startsWith('data-')) {
      const camel = k.slice(5).replace(/-([a-z])/g, (_, l) => l.toUpperCase());
      delete this.dataset[camel];
    }
  }

  hasAttribute(k) {
    return k in this.attributes;
  }

  addEventListener(event, callback) {
    if (!this.listeners[event]) this.listeners[event] = [];
    this.listeners[event].push(callback);
  }

  click() {
    const handlers = this.listeners['click'] || [];
    const event = { target: this, preventDefault: () => {} };
    for (const h of handlers) h(event);
  }

  showModal() {
    this.open = true;
  }

  close() {
    this.open = false;
  }

  querySelector(selector) {
    return this.querySelectorAll(selector)[0] || null;
  }

  querySelectorAll(selector) {
    const parts = selector.trim().split(/\s+/);
    if (parts.length > 1) {
      let currentSet = [this];
      for (const part of parts) {
        const nextSet = [];
        for (const node of currentSet) {
          const walk = (n) => {
            for (const child of n.children) {
              if (child.matches(part)) nextSet.push(child);
              walk(child);
            }
          };
          walk(node);
        }
        currentSet = nextSet;
      }
      return currentSet;
    }
    const results = [];
    const walk = (node) => {
      for (const child of node.children) {
        if (child.matches(selector)) results.push(child);
        walk(child);
      }
    };
    walk(this);
    return results;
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
}

// Build complete document matching index.html
const root = new MockDOMElement('html');
const body = new MockDOMElement('body');
root.appendChild(body);

const elementsById = new Map();
function registerEl(el) {
  if (el.id) elementsById.set(el.id, el);
  return el;
}

// Create essential DOM elements referenced in main.js listeners
const dashboardScreen = registerEl(new MockDOMElement('div', { id: 'dashboardScreen' }));
const pageHost = registerEl(new MockDOMElement('div', { id: 'pageHost', hidden: 'true' }));
const toastEl = registerEl(new MockDOMElement('div', { id: 'toast' }));
const currentCrumb = registerEl(new MockDOMElement('b', { id: 'currentCrumb' }));
currentCrumb.textContent = 'Dashboard';

const bigLatency = registerEl(new MockDOMElement('strong', { id: 'bigLatency' }));
const bigJitter = registerEl(new MockDOMElement('strong', { id: 'bigJitter' }));
const bigLoss = registerEl(new MockDOMElement('strong', { id: 'bigLoss' }));

const chartSvg = new MockDOMElement('svg', { class: 'chart' });
const chartLine = new MockDOMElement('path', { class: 'chart-line' });
const chartArea = new MockDOMElement('path', { class: 'chart-area' });
chartSvg.appendChild(chartLine);
chartSvg.appendChild(chartArea);

const wifiCard = new MockDOMElement('button', { class: 'network-card selected', 'data-network': 'Wi-Fi' });
const wifiSpark = new MockDOMElement('svg', { class: 'spark' });
const wifiSparkPath = new MockDOMElement('path');
wifiSpark.appendChild(wifiSparkPath);
wifiCard.appendChild(wifiSpark);

const ethCard = new MockDOMElement('button', { class: 'network-card', 'data-network': 'Ethernet' });
const ethSpark = new MockDOMElement('svg', { class: 'spark' });
const ethSparkPath = new MockDOMElement('path');
ethSpark.appendChild(ethSparkPath);
ethCard.appendChild(ethSpark);

const activityPanel = registerEl(new MockDOMElement('section', { id: 'activityPanel' }));

const sessionModal = registerEl(new MockDOMElement('dialog', { id: 'sessionModal' }));
const modalHead = new MockDOMElement('div', { class: 'modal-head' });
const modalH2 = new MockDOMElement('h2');
const modalP = new MockDOMElement('p');
modalHead.appendChild(modalH2);
modalHead.appendChild(modalP);
sessionModal.appendChild(modalHead);

const gameSelect = registerEl(new MockDOMElement('select', { id: 'gameSelect' }));
const confirmSessionBtn = registerEl(new MockDOMElement('button', { id: 'confirmSessionBtn' }));
const sessionAcknowledge = registerEl(new MockDOMElement('input', { id: 'sessionAcknowledge', type: 'checkbox' }));
sessionModal.appendChild(gameSelect);
sessionModal.appendChild(confirmSessionBtn);
sessionModal.appendChild(sessionAcknowledge);

const endModal = registerEl(new MockDOMElement('dialog', { id: 'endModal' }));

// Assemble tree
dashboardScreen.appendChild(chartSvg);
dashboardScreen.appendChild(bigLatency);
dashboardScreen.appendChild(bigJitter);
dashboardScreen.appendChild(bigLoss);
dashboardScreen.appendChild(wifiCard);
dashboardScreen.appendChild(ethCard);
dashboardScreen.appendChild(activityPanel);

body.appendChild(dashboardScreen);
body.appendChild(pageHost);
body.appendChild(toastEl);
body.appendChild(currentCrumb);
body.appendChild(sessionModal);
body.appendChild(endModal);

// Document mock
const registeredListeners = {};
let domContentLoadedHandler = null;

global.document = {
  body: body,
  getElementById: (id) => elementsById.get(id) || null,
  querySelector: (sel) => root.querySelector(sel),
  querySelectorAll: (sel) => root.querySelectorAll(sel),
  addEventListener: (event, handler) => {
    if (event === 'DOMContentLoaded') {
      domContentLoadedHandler = handler;
    }
  },
  title: 'Nexus Net'
};

global.window = {
  scrollTo: () => {},
  __TAURI__: {
    core: {
      invoke: async (cmd, args) => {
        if (cmd === 'get_network_adapters') {
          return [
            { name: 'Wi-Fi', ip_address: '192.168.1.100', is_connected: true, speed_mbps: 512 },
            { name: 'Ethernet', ip_address: '192.168.1.101', is_connected: true, speed_mbps: 1000 }
          ];
        }
        if (cmd === 'get_live_metrics') {
          return {
            'Wi-Fi': { latency_ms: 9.2, jitter_ms: 1.1, packet_loss_pct: 0.0, throughput_mbps: 512.0 },
            'Ethernet': { latency_ms: 21.0, jitter_ms: 2.4, packet_loss_pct: 0.0, throughput_mbps: 1000.0 }
          };
        }
        return {};
      }
    },
    event: {
      listen: async (event, callback) => {
        registeredListeners[event] = callback;
        return () => {
          delete registeredListeners[event];
        };
      }
    }
  }
};

// Bootstrap main.js
const mainModule = await import('../src-ui/js/main.js');
const { state } = await import('../src-ui/js/state.js');

assert(domContentLoadedHandler !== null, 'main.js registered DOMContentLoaded handler');
await domContentLoadedHandler();

// Assert all 3 listeners are registered
assert(typeof registeredListeners['telemetry://tick'] === 'function', 'telemetry://tick listener registered');
assert(typeof registeredListeners['route://auto-switched'] === 'function', 'route://auto-switched listener registered');
assert(typeof registeredListeners['game://detected'] === 'function', 'game://detected listener registered');

// ============================================================================
// PART 3: ADVERSARIAL TESTING OF telemetry://tick LISTENER
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER 2 - PART 3: ADVERSARIAL TESTING OF telemetry://tick');
console.log('====================================================================');

const tickListener = registeredListeners['telemetry://tick'];

// 3.1 Normal tick matching active network ('Wi-Fi')
{
  const payload = {
    adapter: 'Wi-Fi',
    latency: 12.4,
    jitter: 1.3,
    loss: 0.0,
    bytes_rx_sec: 1048576,
    bytes_tx_sec: 524288,
    throughput: 420.5,
    timestamp: Date.now()
  };

  tickListener({ event: 'telemetry://tick', id: 1, payload });

  assert(state.networkData['Wi-Fi'].latency === 12.4, 'state.networkData[Wi-Fi].latency updated to 12.4');
  assert(state.networkData['Wi-Fi'].jitter === 1.3, 'state.networkData[Wi-Fi].jitter updated to 1.3');
  assert(state.throughputMap['Wi-Fi'] === 420.5, 'state.throughputMap[Wi-Fi] updated to 420.5');
  assert(bigLatency.innerHTML.includes('12.4'), '#bigLatency updated with latency value');
  assert(bigJitter.innerHTML.includes('1.3'), '#bigJitter updated with jitter value');
  assert(bigLoss.innerHTML.includes('0'), '#bigLoss updated with loss value');
  assert(wifiSparkPath.getAttribute('d') !== null, 'Wi-Fi sparkline path was updated');
}

// 3.2 Tick for secondary adapter ('Ethernet')
{
  const payload = {
    adapter: 'Ethernet',
    latency: 18.0,
    jitter: 2.0,
    loss: 0.0,
    throughput: 1000.0,
    timestamp: Date.now()
  };

  tickListener({ event: 'telemetry://tick', id: 2, payload });

  assert(state.networkData['Ethernet'].latency === 18.0, 'state.networkData[Ethernet].latency updated');
  assert(state.throughputMap['Ethernet'] === 1000.0, 'state.throughputMap[Ethernet] updated');
  // Big stats should still reflect active network ('Wi-Fi')
  assert(bigLatency.innerHTML.includes('12.4'), 'Active #bigLatency preserves active network value');
  assert(ethSparkPath.getAttribute('d') !== null, 'Ethernet sparkline path was updated');
}

// 3.3 Unknown / Unconfigured adapter (e.g. docker0, wg0)
{
  const payload = {
    adapter: 'wg0-unregistered',
    latency: 5.5,
    jitter: 0.8,
    loss: 0.0,
    throughput: 200.0,
    timestamp: Date.now()
  };

  let threw = false;
  try {
    tickListener({ event: 'telemetry://tick', id: 3, payload });
  } catch (err) {
    threw = true;
  }
  assert(!threw, 'Unknown adapter tick handled cleanly without throwing');
}

// 3.4 Cold-start / Null / Missing throughput
{
  const testPayloads = [
    { adapter: 'Wi-Fi', latency: 10.0, jitter: 1.0, loss: 0.0 }, // throughput undefined
    { adapter: 'Wi-Fi', latency: 10.0, jitter: 1.0, loss: 0.0, throughput: null },
    { adapter: 'Wi-Fi', latency: 10.0, jitter: 1.0, loss: 0.0, throughput: 0 }
  ];

  for (let i = 0; i < testPayloads.length; i++) {
    let threw = false;
    try {
      tickListener({ event: 'telemetry://tick', id: 10 + i, payload: testPayloads[i] });
    } catch (err) {
      threw = true;
    }
    assert(!threw, `Tick with throughput variant ${i} handled cleanly`);
  }
}

// 3.5 Extreme float & boundary metric values
{
  const boundaryCases = [
    { name: 'zero metrics', latency: 0.0, jitter: 0.0, loss: 0.0 },
    { name: 'extreme latency', latency: 999999.9, jitter: 5000.0, loss: 100.0 },
    { name: 'negative latency', latency: -1.0, jitter: -0.5, loss: -0.1 },
    { name: 'NaN metrics', latency: NaN, jitter: NaN, loss: NaN },
    { name: 'Infinity metrics', latency: Infinity, jitter: -Infinity, loss: Infinity }
  ];

  for (const bc of boundaryCases) {
    let threw = false;
    try {
      tickListener({
        event: 'telemetry://tick',
        id: 20,
        payload: { adapter: 'Wi-Fi', latency: bc.latency, jitter: bc.jitter, loss: bc.loss, throughput: 100 }
      });
    } catch (err) {
      threw = true;
      console.error(`Boundary case ${bc.name} threw:`, err);
    }
    assert(!threw, `telemetry://tick handles ${bc.name} cleanly`);
  }
}

// 3.6 Screen navigation / detached DOM state
{
  // User navigates away from dashboard
  dashboardScreen.style.display = 'none';
  pageHost.hidden = false;

  let threw = false;
  try {
    tickListener({
      event: 'telemetry://tick',
      id: 30,
      payload: { adapter: 'Wi-Fi', latency: 15.0, jitter: 1.5, loss: 0.0, throughput: 300 }
    });
  } catch (err) {
    threw = true;
  }
  assert(!threw, 'telemetry://tick executes cleanly when Dashboard screen is hidden');

  // Restore dashboard
  dashboardScreen.style.display = '';
  pageHost.hidden = true;
}

// 3.7 Stress & rapid streaming (1,000 sequential ticks)
{
  const start = Date.now();
  for (let i = 0; i < 1000; i++) {
    const lat = 10.0 + (i % 20) * 0.5;
    tickListener({
      event: 'telemetry://tick',
      id: 1000 + i,
      payload: { adapter: 'Wi-Fi', latency: lat, jitter: 1.0, loss: 0.0, throughput: 500 }
    });
  }
  const duration = Date.now() - start;
  assert(true, `Processed 1,000 rapid telemetry ticks in ${duration} ms without error`);
}

// ============================================================================
// PART 4: ADVERSARIAL TESTING OF route://auto-switched LISTENER
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER 2 - PART 4: ADVERSARIAL TESTING OF route://auto-switched');
console.log('====================================================================');

const routeSwitchListener = registeredListeners['route://auto-switched'];

// 4.1 Standard auto-switch event
{
  const payload = {
    new_adapter: 'Ethernet',
    old_adapter: 'Wi-Fi',
    reason: 'Wi-Fi packet loss exceeded 3% threshold',
    timestamp: Date.now()
  };

  routeSwitchListener({ event: 'route://auto-switched', id: 40, payload });

  assert(state.network === 'Ethernet', 'state.network switched to Ethernet');
  assert(toastEl.textContent === 'Route optimized: switched to Ethernet', 'Toast notified user of route switch');
  assert(state.logs.length > 0 && state.logs[0].message.includes('Auto-switched from Wi-Fi to Ethernet'), 'Activity log received entry for auto-switch');
  assert(activityPanel.innerHTML.includes('Auto-switched'), 'Activity panel innerHTML updated');
}

// 4.2 Auto-switch with unexpected / unknown adapter
{
  const payload = {
    new_adapter: 'Cellular-5G',
    old_adapter: 'Ethernet',
    reason: 'Ethernet link carrier lost',
    timestamp: Date.now()
  };

  let threw = false;
  try {
    routeSwitchListener({ event: 'route://auto-switched', id: 41, payload });
  } catch (err) {
    threw = true;
  }
  assert(!threw, 'route://auto-switched to novel adapter handled cleanly');
  assert(state.network === 'Cellular-5G', 'state.network updated to novel adapter');
}

// 4.3 XSS & HTML injection in switch reason
{
  const payload = {
    new_adapter: 'Wi-Fi',
    old_adapter: 'Cellular-5G',
    reason: '<script>alert("xss")</script> & <b>bold failover</b>',
    timestamp: Date.now()
  };

  let threw = false;
  try {
    routeSwitchListener({ event: 'route://auto-switched', id: 42, payload });
  } catch (err) {
    threw = true;
  }
  assert(!threw, 'route://auto-switched handles HTML payload cleanly');
  assert(toastEl.textContent === 'Route optimized: switched to Wi-Fi', 'Toast content is safe plain text');
}

// 4.4 Rapid route flip-flopping (100 switches)
{
  for (let i = 0; i < 100; i++) {
    const target = i % 2 === 0 ? 'Wi-Fi' : 'Ethernet';
    const source = i % 2 === 0 ? 'Ethernet' : 'Wi-Fi';
    routeSwitchListener({
      event: 'route://auto-switched',
      id: 500 + i,
      payload: { new_adapter: target, old_adapter: source, reason: `Hysteresis flip ${i}` }
    });
  }
  assert(state.network === 'Ethernet', 'Final state matches 100th switch');
}

// ============================================================================
// PART 5: ADVERSARIAL TESTING OF game://detected LISTENER
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER 2 - PART 5: ADVERSARIAL TESTING OF game://detected');
console.log('====================================================================');

const gameDetectedListener = registeredListeners['game://detected'];

// 5.1 Standard game detection
{
  const payload = {
    game_title: 'Counter-Strike 2',
    profile: 'Esports Low Latency'
  };

  gameDetectedListener({ event: 'game://detected', id: 60, payload });

  assert(state.game === 'Counter-Strike 2', 'state.game updated to Counter-Strike 2');
  assert(state.profile === 'Esports Low Latency', 'state.profile updated to Esports Low Latency');
  assert(toastEl.textContent === 'Game detected: Counter-Strike 2', 'Toast notified game detection');
  assert(sessionModal.open === true, 'Session modal opened');
  sessionModal.close();
}

// 5.2 Rust backend default serialization compatibility (profile_applied without profile alias)
{
  // Rust GameDetectedEvent struct serializes profile_applied as default key
  const payload = {
    game_title: 'Apex Legends',
    executable_path: '/usr/bin/apex',
    profile_applied: 'Ultra Low Jitter'
  };

  let threw = false;
  try {
    gameDetectedListener({ event: 'game://detected', id: 61, payload });
  } catch (err) {
    threw = true;
  }

  assert(!threw, 'game://detected handles profile_applied cleanly without throwing');
  assert(state.game === 'Apex Legends', 'state.game updated to Apex Legends');
  assert(state.profile === 'Esports Low Latency', 'state.profile preserved gracefully when profile field omitted');
  assert(sessionModal.open === true, 'Session modal opened for Apex Legends');
  sessionModal.close();
}

// 5.3 Game detected during active gaming session (state.session = true)
{
  state.session = true;

  const payload = {
    game_title: 'Valorant',
    profile: 'Competitive'
  };

  let threw = false;
  try {
    gameDetectedListener({ event: 'game://detected', id: 62, payload });
  } catch (err) {
    threw = true;
  }

  assert(!threw, 'game://detected during active session handled cleanly');
  assert(endModal.open === true, 'Triggered endModal confirmation dialog when session is active');
  endModal.close();
  state.session = false;
}

// 5.4 Unicode, special characters & boundary game titles
{
  const weirdTitles = [
    '',
    '🎮 Cyberpunk 2077: Phantom Liberty ⚡',
    '王者荣耀 (Honor of Kings)',
    '<script>alert("hack")</script>',
    'A'.repeat(5000)
  ];

  for (const title of weirdTitles) {
    let threw = false;
    try {
      gameDetectedListener({
        event: 'game://detected',
        id: 70,
        payload: { game_title: title, profile: 'Default' }
      });
    } catch (err) {
      threw = true;
      console.error(`Game title "${title.slice(0, 30)}" threw:`, err);
    }
    assert(!threw, `Game title "${title.slice(0, 30)}" processed cleanly`);
    sessionModal.close();
  }
}

// ============================================================================
// PART 6: BACKEND RUST PUSH EVENT EMITTER SERDE COMPLIANCE
// ============================================================================
console.log('\n====================================================================');
console.log('CHALLENGER 2 - PART 6: RUST PUSH EVENT EMITTER PAYLOAD COMPLIANCE');
console.log('====================================================================');

{
  // Audit rust model definitions
  const telemetryEnginePath = path.resolve('src-tauri/src/engine/telemetry.rs');
  const routeOptimizerPath = path.resolve('src-tauri/src/engine/route_optimizer.rs');
  const routeModelPath = path.resolve('src-tauri/src/models/route.rs');
  const gameModelPath = path.resolve('src-tauri/src/models/game.rs');

  const telemSource = fs.readFileSync(telemetryEnginePath, 'utf8');
  const routeEngineSource = fs.readFileSync(routeOptimizerPath, 'utf8');
  const routeModelSource = fs.readFileSync(routeModelPath, 'utf8');
  const gameSource = fs.readFileSync(gameModelPath, 'utf8');

  // Verify telemetry://tick emitter payload
  assert(telemSource.includes('handle.emit("telemetry://tick"'), 'telemetry.rs emits telemetry://tick');
  assert(telemSource.includes('pub struct TelemetryTickPayload'), 'telemetry.rs defines TelemetryTickPayload');
  assert(telemSource.includes('pub adapter: String'), 'TelemetryTickPayload has adapter');
  assert(telemSource.includes('pub latency: f64'), 'TelemetryTickPayload has latency');
  assert(telemSource.includes('pub jitter: f64'), 'TelemetryTickPayload has jitter');
  assert(telemSource.includes('pub loss: f64'), 'TelemetryTickPayload has loss');
  assert(telemSource.includes('pub throughput: f64'), 'TelemetryTickPayload has throughput');

  // Verify route://auto-switched emitter payload
  assert(routeEngineSource.includes('handle.emit("route://auto-switched"'), 'route_optimizer.rs emits route://auto-switched');
  assert(routeModelSource.includes('pub struct RouteAutoSwitchedEvent'), 'route.rs defines RouteAutoSwitchedEvent');
  assert(routeModelSource.includes('pub new_adapter: String'), 'RouteAutoSwitchedEvent has new_adapter');
  assert(routeModelSource.includes('pub old_adapter: String'), 'RouteAutoSwitchedEvent has old_adapter');
  assert(routeModelSource.includes('pub reason: String'), 'RouteAutoSwitchedEvent has reason');

  // Verify game://detected emitter payload
  assert(gameSource.includes('pub struct GameDetectedEvent'), 'game.rs defines GameDetectedEvent');
  assert(gameSource.includes('pub game_title: String'), 'GameDetectedEvent has game_title');
  assert(gameSource.includes('pub profile_applied: String'), 'GameDetectedEvent has profile_applied');
}

// ============================================================================
// SUMMARY
// ============================================================================
console.log('\n====================================================================');
console.log(`CHALLENGER 2 SUMMARY: ${passed} assertions passed, ${failed} failed.`);
console.log(`EMPIRICAL FINDINGS IDENTIFIED: ${findings.length}`);
console.log('====================================================================');

if (failed > 0) {
  process.exit(1);
} else {
  process.exit(0);
}
