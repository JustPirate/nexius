/**
 * Adversarial UI Integration & Screen Navigation Test Suite for Nexus Net
 *
 * Verifies:
 * 1. withGlobalTauri in src-tauri/tauri.conf.json
 * 2. Strict fail-closed ipc.js behavior when window.__TAURI__ is absent vs test-injected window.__TAURI__
 * 3. Screen navigation across all 11 screens and ROUTE OPTIMIZER ↗ button
 * 4. Allowlist modal reset and re-enabling of #gameSelect
 * 5. Post-IPC state mutation (no optimistic state mutation on IPC failure) & dynamic counts
 * 6. Edge cases: nested click targets, rapid screen switches, modal dismiss methods
 */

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

// -------------------------------------------------------------
// PART 1: TAURI CONFIGURATION & HTML AUDIT
// -------------------------------------------------------------
console.log('====================================================');
console.log('1. TAURI CONFIGURATION & HTML TEMPLATE VERIFICATION');
console.log('====================================================');

{
  const confPath = path.resolve('src-tauri/tauri.conf.json');
  assert(fs.existsSync(confPath), 'tauri.conf.json exists');

  const conf = JSON.parse(fs.readFileSync(confPath, 'utf8'));
  assert(conf.app && conf.app.withGlobalTauri === true, 'app.withGlobalTauri is explicitly set to true');
  assert(conf.build && conf.build.frontendDist === '../src-ui', 'build.frontendDist correctly points to ../src-ui');

  assert(Array.isArray(conf.app.windows) && conf.app.windows.length > 0, 'app.windows contains main window');
  const win = conf.app.windows[0];
  assert(win.decorations === false, 'Main window is frameless (decorations: false)');
  assert(win.theme === 'Dark', 'Main window theme is Dark');
  assert(win.width >= 1024 && win.height >= 700, 'Main window dimensions meet HD gaming requirements');

  const csp = conf.app.security?.csp || '';
  assert(csp.includes('ipc:') && csp.includes('http://ipc.localhost'), 'CSP includes required Tauri IPC connect-src domains');

  const htmlRaw = fs.readFileSync('src-ui/index.html', 'utf8');
  assert(!htmlRaw.includes('demo-note'), 'index.html no longer contains .demo-note');
  assert(htmlRaw.includes('status-banner-inline'), 'index.html uses .status-banner-inline');
}

// -------------------------------------------------------------
// PART 2: STRICT TAURI IPC BRIDGE VERIFICATION
// -------------------------------------------------------------
console.log('\n====================================================');
console.log('2. TAURI IPC BRIDGE FAIL-CLOSED VERIFICATION');
console.log('====================================================');

{
  const ipcCode = fs.readFileSync('src-ui/js/ipc.js', 'utf8');
  assert(ipcCode.includes('window.__TAURI__?.core?.invoke'), 'ipc.js checks window.__TAURI__?.core?.invoke');
  assert(ipcCode.includes('window.__TAURI__?.event?.listen'), 'ipc.js checks window.__TAURI__?.event?.listen');
  assert(ipcCode.includes('Tauri IPC runtime unavailable'), 'ipc.js throws Tauri IPC runtime unavailable when missing');
  assert(ipcCode.includes('Tauri event runtime unavailable'), 'ipc.js throws Tauri event runtime unavailable when missing');
  assert(ipcCode.includes('export const isTauri'), 'ipc.js exports isTauri boolean indicator');
}

// -------------------------------------------------------------
// PART 3: DOM SIMULATION & SCREEN NAVIGATION HARNESS
// -------------------------------------------------------------
console.log('\n====================================================');
console.log('3. DOM SIMULATION & SCREEN NAVIGATION HARNESS');
console.log('====================================================');

class DOMElementStub {
  constructor(tagName = 'div', attributes = {}) {
    this.tagName = tagName.toUpperCase();
    this.attributes = { ...attributes };
    this.id = attributes.id || '';
    this.className = attributes.class || '';
    this.style = {};
    this.hidden = attributes.hidden !== undefined;
    this.disabled = attributes.disabled !== undefined;
    this._value = attributes.value !== undefined ? String(attributes.value) : (tagName.toLowerCase() === 'select' ? undefined : '');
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
      contains: (cls) => (this.className || '').split(/\s+/).includes(cls)
    };
  }

  get textContent() {
    if (this.children.length === 0) return this._textContent;
    return this._textContent + this.children.map(c => c.textContent).join('');
  }

  set textContent(v) {
    this._textContent = String(v ?? '');
    this.children = [];
  }

  get innerHTML() {
    return this._innerHTML;
  }

  set innerHTML(val) {
    this._innerHTML = String(val ?? '');
    this._textContent = '';
    this.children = [];
    const parsed = parseHtmlToDom(this._innerHTML);
    this._textContent = parsed._textContent;
    for (const child of parsed.children) {
      child.parentNode = this;
      this.children.push(child);
    }
    if (this.tagName === 'SELECT') {
      const opts = this.options;
      const selectedOpt = opts.find(o => o.hasAttribute('selected')) || opts[0];
      this._value = selectedOpt ? selectedOpt.value : '';
    }
  }

  get options() {
    return this.querySelectorAll('option');
  }

  get selectedIndex() {
    const opts = this.options;
    const idx = opts.findIndex(o => o.value === this.value);
    return idx >= 0 ? idx : 0;
  }

  get text() {
    return this.textContent;
  }

  get value() {
    if (this.tagName === 'SELECT') {
      if (this._value !== undefined) return this._value;
      const opts = this.options;
      const selectedOpt = opts.find(o => o.hasAttribute('selected')) || opts[0];
      return selectedOpt ? selectedOpt.value : '';
    }
    return this._value ?? '';
  }

  set value(v) {
    this._value = String(v ?? '');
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
    const parts = selector.match(/(:nth-child\(\d+\)|[a-zA-Z0-9\-]+|#[a-zA-Z0-9\-_]+|\.[a-zA-Z0-9\-_]+|\[[^\]]+\])/g);
    if (!parts) return false;

    for (const part of parts) {
      if (part.startsWith(':nth-child(')) {
        const idx = Number(part.slice(11, -1)) - 1;
        if (!this.parentNode || this.parentNode.children[idx] !== this) return false;
      } else if (part.startsWith('#')) {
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

  showModal() {
    this.open = true;
    this.setAttribute('open', '');
  }

  close() {
    this.open = false;
    this.removeAttribute('open');
    this.dispatchEvent({ type: 'close', bubbles: false, target: this, currentTarget: this });
  }

  querySelector(selector) {
    const parts = selector.match(/(\[[^\]]+\]|[^\s\[\]]+)+/g);
    if (parts && parts.length > 1) {
      let curr = this;
      for (const p of parts) {
        curr = curr.querySelector(p);
        if (!curr) return null;
      }
      return curr;
    }
    const all = this.querySelectorAll(selector);
    return all.length > 0 ? all[0] : null;
  }

  querySelectorAll(selector) {
    const results = [];
    const search = (node) => {
      for (const child of node.children) {
        if (child.matches && child.matches(selector)) {
          results.push(child);
        }
        search(child);
      }
    };
    search(this);
    return results;
  }
}

function parseHtmlToDom(htmlString) {
  const root = new DOMElementStub('body');
  const tokenRegex = /<\/?([a-zA-Z0-9\-]+)([^>]*)>|([^<]+)/g;
  let match;
  const stack = [root];
  const voidTags = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);

  while ((match = tokenRegex.exec(htmlString)) !== null) {
    const [fullToken, rawTagName, rawAttrs, textNode] = match;
    if (textNode !== undefined) {
      const parent = stack[stack.length - 1];
      if (parent) {
        parent._textContent += textNode;
      }
      continue;
    }
    const tagName = rawTagName.toLowerCase();
    const isClosing = fullToken.startsWith('</');
    const isSelfClosing = fullToken.endsWith('/>') || voidTags.has(tagName);

    if (isClosing) {
      for (let i = stack.length - 1; i > 0; i--) {
        if (stack[i].tagName.toLowerCase() === tagName) {
          if (tagName === 'option') {
            stack[i]._textContent = stack[i]._textContent.trim();
            if (stack[i]._value === undefined) {
              stack[i]._value = stack[i]._textContent;
            }
          } else if (tagName === 'select') {
            const opts = stack[i].options;
            const selectedOpt = opts.find(o => o.hasAttribute('selected')) || opts[0];
            if (selectedOpt) stack[i]._value = selectedOpt.value;
          }
          stack.splice(i);
          break;
        }
      }
    } else {
      const attrs = {};
      const attrRegex = /([a-zA-Z0-9\-:]+)(?:=["']([^"']*)["'])?/g;
      let attrMatch;
      while ((attrMatch = attrRegex.exec(rawAttrs)) !== null) {
        const key = attrMatch[1];
        const val = attrMatch[2] !== undefined ? attrMatch[2] : true;
        attrs[key] = val;
      }
      const el = new DOMElementStub(tagName, attrs);
      stack[stack.length - 1].appendChild(el);
      if (!isSelfClosing) stack.push(el);
    }
  }
  return root;
}

const htmlContent = fs.readFileSync('src-ui/index.html', 'utf8');
const body = parseHtmlToDom(htmlContent);

const documentStub = {
  body: body,
  title: 'Nexus Net',
  createElement: (tag) => new DOMElementStub(tag),
  getElementById: (id) => body.querySelector(`#${id}`),
  querySelector: (sel) => body.querySelector(sel),
  querySelectorAll: (sel) => body.querySelectorAll(sel),
  addEventListener: (event, fn) => body.addEventListener(event, fn),
  removeEventListener: (event, fn) => body.removeEventListener(event, fn),
  dispatchEvent: (evt) => body.dispatchEvent(evt)
};

// Configurable test-injected window.__TAURI__ bridge
let failNextInvoke = null;
const tauriListeners = new Map();
const invokedCommands = [];

global.window = {
  scrollTo: () => {},
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  addEventListener: () => {},
  document: documentStub,
  __TAURI__: {
    core: {
      invoke: async (cmd, args) => {
        invokedCommands.push({ cmd, args });
        if (failNextInvoke && failNextInvoke.cmd === cmd) {
          const msg = failNextInvoke.message;
          failNextInvoke = null;
          throw new Error(msg);
        }
        switch (cmd) {
          case 'get_network_adapters':
          case 'refresh_network_adapters':
            return [
              { id: 'wlan0', name: 'Wi-Fi', display_name: 'Wireless', is_up: true, is_wireless: true, link_speed_mbps: 512, current_metric: 10, is_default: true },
              { id: 'eth0', name: 'Ethernet', display_name: 'Ethernet', is_up: true, is_wireless: false, link_speed_mbps: 1000, current_metric: 25, is_default: false }
            ];
          case 'get_live_metrics':
            return {
              'Wi-Fi': { latency_ms: 9.2, jitter_ms: 1.1, packet_loss_pct: 0.0, bytes_rx_sec: 1024, bytes_tx_sec: 512 },
              'Ethernet': { latency_ms: 21.0, jitter_ms: 2.4, packet_loss_pct: 0.0, bytes_rx_sec: 2048, bytes_tx_sec: 1024 }
            };
          case 'apply_preferred_route':
            return { success: true, active_preferred: args.adapter_name, metric_assigned: 5 };
          case 'set_gaming_lockdown':
            return { status: args.enabled ? 'active' : 'inactive', active: Boolean(args.enabled), blocked_app_count_estimate: args.enabled ? 17 : 0 };
          case 'set_auto_routing':
            return Boolean(args.enabled);
          case 'evaluate_optimal_route':
            return { recommended_adapter: 'Wi-Fi', explanation: 'Wi-Fi optimal', rankings: [], should_switch: false };
          case 'save_app_config':
            return null;
          case 'pulse_heartbeat':
            return true;
          case 'emergency_unlock':
            return { cleared: true, success: true, rules_flushed: 6, metrics_restored: true, message: 'Cleared' };
          case 'run_diagnostics':
            return {
              adapter: args.adapter_name || 'Wi-Fi',
              measured_latency_ms: 9.5,
              measured_jitter_ms: 1.0,
              measured_loss_pct: 0.0,
              measured_throughput_mbps: 512,
              bufferbloat_delta_ms: 2.1,
              interface_status: 'Optimal',
              bottleneck_summary: 'No obvious issue detected',
              stages: [
                { name: 'Gateway link', description: 'Local gateway check', status: 'passed', detail: 'OK' },
                { name: 'DNS probe', description: 'UDP reachability', status: 'passed', detail: '9.5 ms' },
                { name: 'Path hops', description: 'Bufferbloat check', status: 'passed', detail: '2.1 ms delta' },
                { name: 'Capacity', description: 'Link speed', status: 'passed', detail: '512 Mbps' }
              ],
              timestamp_unix: 1735689600
            };
          case 'scan_running_processes':
            return [{ pid: 4242, name: 'cs2', cmdline: '/usr/bin/cs2', matched_game: 'Counter-Strike 2' }];
          case 'get_adapter_properties':
            return [{ key: 'mtu', label: 'MTU Size', description: 'MTU', category: 'Packet Sizing', value: '1500', options: ['1500', '1480'], writable: true }];
          default:
            return null;
        }
      }
    },
    event: {
      listen: async (eventName, cb) => {
        if (!tauriListeners.has(eventName)) tauriListeners.set(eventName, new Set());
        tauriListeners.get(eventName).add(cb);
        return () => tauriListeners.get(eventName)?.delete(cb);
      }
    }
  }
};
global.document = documentStub;

const { state, addLog, esc } = await import('../src-ui/js/state.js');
const { showScreen, setDialog, toast, setNetwork } = await import('../src-ui/js/main.js');
const { invoke, listen, isTauri } = await import('../src-ui/js/ipc.js');
const { RollingBuffer, generateSparklinePath, updateLivePerformanceChart } = await import('../src-ui/js/chart.js');
const DashboardScreen = await import('../src-ui/js/screens/dashboard.js');
const GamesScreen = await import('../src-ui/js/screens/games.js');
const RouteOptimizerScreen = await import('../src-ui/js/screens/routeOptimizer.js');

assert(isTauri === true, 'isTauri is true when window.__TAURI__ is injected');

// Initialize adapters & metrics via injected bridge
state.adapters = await invoke('get_network_adapters');
state.network = 'Wi-Fi';
state.networkData = {
  'Wi-Fi': { latency: 9.2, jitter: 1.1, loss: 0.0, bytes_rx_sec: 1024, bytes_tx_sec: 512 },
  'Ethernet': { latency: 21.0, jitter: 2.4, loss: 0.0, bytes_rx_sec: 2048, bytes_tx_sec: 1024 }
};
state.throughputMap = { 'Wi-Fi': 512, 'Ethernet': 1000 };

const mainJsSource = fs.readFileSync('src-ui/js/main.js', 'utf8');
const coreHelpersMatch = mainJsSource.match(/function formatError\(err\)\s*\{[\s\S]*?(?=export function toast\()/);
assert(coreHelpersMatch, 'Extracted core metric/config helpers from main.js');

const initBindingsMatch = mainJsSource.match(/function initEventBindings\(\)\s*\{([\s\S]*?)\n\}\s*\nfunction downloadText/);
assert(initBindingsMatch && initBindingsMatch[0], 'Extracted initEventBindings implementation from main.js');

const helperFunctionsMatch = mainJsSource.match(/let editingAllowlist = false;[\s\S]*?(?=function initEventBindings)/);
assert(helperFunctionsMatch, 'Extracted modal helper functions from main.js');

const initTelemetryMatch = mainJsSource.match(/async function initTelemetryStreams\(\)\s*\{[\s\S]*?(?=\n\/\/ Bootstrap)/);
assert(initTelemetryMatch, 'Extracted initTelemetryStreams implementation from main.js');

const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;
const execContext = new AsyncFunction(
  'document', 'window', 'state', 'showScreen', 'setDialog', 'toast', 'addLog', 'invoke', 'listen', 'esc',
  'RollingBuffer', 'generateSparklinePath', 'updateLivePerformanceChart',
  'DashboardScreen', 'GamesScreen', 'RouteOptimizerScreen',
  `
  let heartbeatTimer = null;
  ${coreHelpersMatch[0]}
  ${helperFunctionsMatch[0]}
  function initEventBindings() {
    ${initBindingsMatch[1]}
  }
  ${initTelemetryMatch[0]}
  initEventBindings();
  await initTelemetryStreams();
  return {
    resetSessionModalState,
    openSessionModal,
    applyMetricsSnapshot,
    applyAdapterList,
    getEditingAllowlist: () => editingAllowlist,
    setEditingAllowlist: (val) => { editingAllowlist = val; }
  };
  `
);

const { openSessionModal, getEditingAllowlist, applyMetricsSnapshot } = await execContext(
  documentStub, global.window, state, showScreen, setDialog, toast, addLog, invoke, listen, esc,
  RollingBuffer, generateSparklinePath, updateLivePerformanceChart,
  DashboardScreen, GamesScreen, RouteOptimizerScreen
);

// -------------------------------------------------------------
// TEST SUITE 1: ALL 11 SCREENS RENDER & ROUTE OPTIMIZER NAVIGATION
// -------------------------------------------------------------
console.log('\n--- Test Suite 1: All 11 Screens & Navigation ---');

{
  const allScreens = [
    'Dashboard', 'Games', 'Gaming Mode', 'Networks', 'Route Optimizer',
    'Adapter Center', 'Diagnostics', 'Profiles', 'Community', 'History', 'Settings'
  ];
  for (const s of allScreens) {
    showScreen(s);
    assert(state.currentPage === s, `Navigated to ${s}`);
    if (s !== 'Dashboard') {
      const host = documentStub.getElementById('pageHost');
      assert(host.hidden === false && host.innerHTML.length > 50, `${s} rendered content`);
    }
  }

  const dashboard = documentStub.getElementById('dashboardScreen');
  const pageHost = documentStub.getElementById('pageHost');
  showScreen('Dashboard');
  assert(dashboard.style.display !== 'none', '#dashboardScreen is visible');
  assert(pageHost.hidden === true, '#pageHost is hidden');

  const routeBtn = dashboard.querySelector('[data-action="goto-page"][data-page="Route Optimizer"]');
  assert(routeBtn !== null, 'Found ROUTE OPTIMIZER ↗ button');
  routeBtn.dispatchEvent({ type: 'click', bubbles: true, target: routeBtn, currentTarget: routeBtn });

  assert(state.currentPage === 'Route Optimizer', 'state.currentPage updated to Route Optimizer');
  assert(dashboard.style.display === 'none', '#dashboardScreen hidden');
  assert(pageHost.hidden === false, '#pageHost visible');
  showScreen('Dashboard');
}

// -------------------------------------------------------------
// TEST SUITE 2: POST-IPC STATE MUTATION (NO OPTIMISTIC OVERRIDES)
// -------------------------------------------------------------
console.log('\n--- Test Suite 2: Post-IPC State Mutation & Privilege Failure ---');

{
  // A. When apply_preferred_route fails (e.g. missing CAP_NET_ADMIN), state.network MUST NOT change
  state.network = 'Wi-Fi';
  failNextInvoke = { cmd: 'apply_preferred_route', message: 'CAP_NET_ADMIN required' };
  const ok = await setNetwork('Ethernet', true);
  assert(ok === false, 'setNetwork returns false on IPC failure');
  assert(state.network === 'Wi-Fi', 'state.network remained Wi-Fi after failed apply_preferred_route');

  // B. When apply_preferred_route succeeds, state.network updates
  const ok2 = await setNetwork('Ethernet', true);
  assert(ok2 === true, 'setNetwork returns true on IPC success');
  assert(state.network === 'Ethernet', 'state.network updated to Ethernet after successful IPC');

  // C. When set_gaming_lockdown fails, state.lockdown MUST remain false and #lockSwitch reverts
  state.session = true;
  state.game = 'Counter-Strike 2';
  state.lockdown = false;
  const lockSwitch = documentStub.getElementById('lockSwitch');
  const lockAck = documentStub.getElementById('lockAcknowledge');
  const confirmLockBtn = documentStub.getElementById('confirmLockBtn');
  lockSwitch.checked = true;
  lockAck.checked = true;
  confirmLockBtn.disabled = false;

  failNextInvoke = { cmd: 'set_gaming_lockdown', message: 'Insufficient privileges' };
  confirmLockBtn.dispatchEvent({ type: 'click', bubbles: true, target: confirmLockBtn });
  await new Promise(r => setTimeout(r, 20));
  assert(state.lockdown === false, 'state.lockdown remained false after failed IPC');
  assert(lockSwitch.checked === false, 'lockSwitch reverted to false after failed IPC');

  // D. When set_gaming_lockdown succeeds, state.lockdown & blockedAppCount & modal counts update
  lockSwitch.checked = true;
  confirmLockBtn.dispatchEvent({ type: 'click', bubbles: true, target: confirmLockBtn });
  await new Promise(r => setTimeout(r, 20));
  assert(state.lockdown === true, 'state.lockdown became true after successful IPC');
  assert(state.blockedAppCount === 17, 'state.blockedAppCount updated from backend estimate (17)');
  assert(documentStub.getElementById('blockedCount').textContent === '17', '#blockedCount updated to 17');
  assert(documentStub.getElementById('modalBlocked').textContent === '17', '#modalBlocked updated to 17');

  // Clean up via emergency-unlock
  const unlockBtn = documentStub.createElement('button');
  unlockBtn.setAttribute('data-action', 'emergency-unlock');
  documentStub.body.appendChild(unlockBtn);
  unlockBtn.dispatchEvent({ type: 'click', bubbles: true, target: unlockBtn });
  await new Promise(r => setTimeout(r, 20));
  assert(state.lockdown === false, 'emergency-unlock cleared state.lockdown');
  assert(state.blockedAppCount === 0, 'emergency-unlock reset blockedAppCount to 0');
}

// -------------------------------------------------------------
// TEST SUITE 3: NESTED TARGETS, RAPID NAVIGATION & MODAL RECOVERY
// -------------------------------------------------------------
console.log('\n--- Test Suite 3: Nested Clicks, Rapid Switching & Modal Recovery ---');

{
  const dashboard = documentStub.getElementById('dashboardScreen');
  const routeBtn = dashboard.querySelector('[data-action="goto-page"][data-page="Route Optimizer"]');
  const innerSpan = new DOMElementStub('span', { class: 'arrow' });
  innerSpan.textContent = '↗';
  routeBtn.appendChild(innerSpan);
  innerSpan.dispatchEvent({ type: 'click', bubbles: true, target: innerSpan, currentTarget: innerSpan });
  assert(state.currentPage === 'Route Optimizer', 'Clicking nested span resolved closest [data-action]');

  const screens = ['Dashboard', 'Route Optimizer', 'Gaming Mode', 'Networks', 'Adapter Center'];
  for (let i = 0; i < 500; i++) {
    const target = screens[i % screens.length];
    showScreen(target);
    assert(state.currentPage === target, `Rapid switch iteration ${i} reached ${target}`);
  }
  showScreen('Dashboard');

  const gameSelect = documentStub.getElementById('gameSelect');
  const sessionModal = documentStub.getElementById('sessionModal');
  const manageAllowlistBtn = documentStub.getElementById('manageAllowlistBtn');
  const confirmSessionBtn = documentStub.getElementById('confirmSessionBtn');

  for (let i = 0; i < 50; i++) {
    state.session = true;
    manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });
    assert(gameSelect.disabled === true, `Cycle ${i}: gameSelect disabled`);
    assert(getEditingAllowlist() === true, `Cycle ${i}: editingAllowlist true`);
    const closeBtn = sessionModal.querySelector('.close-modal');
    closeBtn.dispatchEvent({ type: 'click', bubbles: true, target: closeBtn });
    assert(gameSelect.disabled === false, `Cycle ${i}: gameSelect re-enabled`);
    assert(getEditingAllowlist() === false, `Cycle ${i}: editingAllowlist reset`);
    assert(confirmSessionBtn.textContent === 'START SESSION', `Cycle ${i}: confirm text restored`);
  }

  state.session = false;
  openSessionModal();
  assert(gameSelect.disabled === false, 'Fresh session modal keeps gameSelect enabled');
  sessionModal.querySelector('.close-modal').dispatchEvent({ type: 'click', bubbles: true });
}

// -------------------------------------------------------------
// TEST SUITE 4: R3 CONFIG PERSISTENCE ROLLBACK REGRESSIONS
// -------------------------------------------------------------
console.log('\n--- Test Suite 4: save_app_config Rejection Rollbacks ---');

{
  const flushAsync = () => new Promise(r => setImmediate(r));

  // 4.1 apply-profile rollback on save_app_config failure
  state.profile = 'Competitive';
  state.optimizerGoal = 'latency';
  showScreen('Profiles');
  const logsBeforeProfile = state.logs.length;
  const applyBalancedBtn = documentStub.getElementById('pageHost').querySelector('[data-action="apply-profile"][data-profile="Balanced"]');
  assert(applyBalancedBtn !== null, 'Found Balanced apply-profile button');
  failNextInvoke = { cmd: 'save_app_config', message: 'disk write error' };
  applyBalancedBtn.dispatchEvent({ type: 'click', bubbles: true, target: applyBalancedBtn });
  await flushAsync();
  assert(state.profile === 'Competitive', 'apply-profile rolled back state.profile on save_app_config error');
  assert(state.optimizerGoal === 'latency', 'apply-profile rolled back state.optimizerGoal on save_app_config error');
  assert(state.logs.length === logsBeforeProfile, 'apply-profile did not append success log when save_app_config failed');

  // 4.2 add-game rollback on save_app_config failure
  state.customGames = [];
  showScreen('Games');
  const customGameInput = documentStub.getElementById('customGameInput');
  const addGameBtn = documentStub.getElementById('pageHost').querySelector('[data-action="add-game"]');
  assert(customGameInput !== null && addGameBtn !== null, 'Found add-game controls');
  customGameInput.value = 'Rocket League';
  const logsBeforeGame = state.logs.length;
  failNextInvoke = { cmd: 'save_app_config', message: 'disk write error' };
  addGameBtn.dispatchEvent({ type: 'click', bubbles: true, target: addGameBtn });
  await flushAsync();
  assert(state.customGames.length === 0, 'add-game rolled back state.customGames on save_app_config error');
  assert(state.logs.length === logsBeforeGame, 'add-game did not append success log when save_app_config failed');

  // 4.3 reset-settings rollback on save_app_config failure
  state.settings = { autoDetect: false, adaptiveProbes: false, notifications: false };
  showScreen('Settings');
  const resetSettingsBtn = documentStub.getElementById('pageHost').querySelector('[data-action="reset-settings"]');
  assert(resetSettingsBtn !== null, 'Found reset-settings button');
  const logsBeforeReset = state.logs.length;
  failNextInvoke = { cmd: 'save_app_config', message: 'disk write error' };
  resetSettingsBtn.dispatchEvent({ type: 'click', bubbles: true, target: resetSettingsBtn });
  await flushAsync();
  assert(
    state.settings.autoDetect === false && state.settings.adaptiveProbes === false && state.settings.notifications === false,
    'reset-settings rolled back state.settings on save_app_config error'
  );
  assert(state.logs.length === logsBeforeReset, 'reset-settings did not append success log when save_app_config failed');

  // 4.4 [data-route-goal] rollback on save_app_config failure
  state.optimizerGoal = 'latency';
  state.routeDecision = { recommended_adapter: 'Wi-Fi', rankings: [] };
  showScreen('Route Optimizer');
  const goalSelect = documentStub.getElementById('pageHost').querySelector('[data-route-goal]');
  assert(goalSelect !== null, 'Found [data-route-goal] select');
  goalSelect.value = 'throughput';
  const logsBeforeGoal = state.logs.length;
  failNextInvoke = { cmd: 'save_app_config', message: 'disk write error' };
  goalSelect.dispatchEvent({ type: 'change', bubbles: true, target: goalSelect });
  await flushAsync();
  assert(state.optimizerGoal === 'latency', '[data-route-goal] rolled back state.optimizerGoal');
  assert(state.routeDecision !== null, '[data-route-goal] rolled back state.routeDecision');
  assert(goalSelect.value === 'latency', '[data-route-goal] rolled back DOM select value');
  assert(
    documentStub.getElementById('pageHost').querySelector('[data-route-goal]').value === 'latency',
    'Re-rendered [data-route-goal] select has rolled back value'
  );
  assert(state.logs.length === logsBeforeGoal, '[data-route-goal] did not append success log on save_app_config error');

  // 4.5 [data-setting] rollback on save_app_config failure
  state.settings = { autoDetect: true, adaptiveProbes: true, notifications: true };
  showScreen('Settings');
  const autoDetectToggle = documentStub.getElementById('pageHost').querySelector('[data-setting="autoDetect"]');
  assert(autoDetectToggle !== null, 'Found [data-setting="autoDetect"] toggle');
  autoDetectToggle.checked = false;
  const logsBeforeSetting = state.logs.length;
  failNextInvoke = { cmd: 'save_app_config', message: 'disk write error' };
  autoDetectToggle.dispatchEvent({ type: 'change', bubbles: true, target: autoDetectToggle });
  await flushAsync();
  assert(state.settings.autoDetect === true, '[data-setting] rolled back state.settings.autoDetect');
  assert(autoDetectToggle.checked === true, '[data-setting] rolled back DOM checkbox state');
  assert(
    documentStub.getElementById('pageHost').querySelector('[data-setting="autoDetect"]').checked === true,
    'Re-rendered [data-setting] checkbox reflects rolled back value'
  );
  assert(state.logs.length === logsBeforeSetting, '[data-setting] did not append success log on save_app_config error');

  // 4.6 #timeoutSelect rollback on save_app_config failure
  state.timeout = 15;
  showScreen('Gaming Mode');
  const timeoutSelect = documentStub.getElementById('timeoutSelect');
  assert(timeoutSelect !== null, 'Found #timeoutSelect');
  timeoutSelect.value = '60';
  const logsBeforeTimeout = state.logs.length;
  failNextInvoke = { cmd: 'save_app_config', message: 'disk write error' };
  timeoutSelect.dispatchEvent({ type: 'change', bubbles: true, target: timeoutSelect });
  await flushAsync();
  assert(state.timeout === 15, '#timeoutSelect rolled back state.timeout');
  assert(timeoutSelect.value === '15', '#timeoutSelect rolled back DOM select value');
  assert(
    documentStub.getElementById('timeoutSelect').value === '15',
    'Re-rendered #timeoutSelect reflects rolled back value'
  );
  assert(state.logs.length === logsBeforeTimeout, '#timeoutSelect did not append success log on save_app_config error');
}

// -------------------------------------------------------------
// TEST SUITE 5: R3 NULL TELEMETRY PRESERVATION & RENDERING
// -------------------------------------------------------------
console.log('\n--- Test Suite 5: Null Metric Preservation & RollingBuffer ---');

{
  // 5.1 applyMetricsSnapshot with null metrics keeps null and does not push 0 into RollingBuffer
  state.network = 'Wi-Fi';
  state.networkData = {};
  state.perAdapterBuffers = {};
  applyMetricsSnapshot({
    'Wi-Fi': { latency_ms: null, jitter_ms: null, packet_loss_pct: null, bytes_rx_sec: 1200, bytes_tx_sec: 600 }
  });
  assert(state.networkData['Wi-Fi'].latency === null, 'applyMetricsSnapshot preserves null latency_ms');
  assert(state.networkData['Wi-Fi'].jitter === null, 'applyMetricsSnapshot preserves null jitter_ms');
  assert(state.networkData['Wi-Fi'].loss === null, 'applyMetricsSnapshot preserves null packet_loss_pct');
  assert(
    !state.perAdapterBuffers['Wi-Fi'] || state.perAdapterBuffers['Wi-Fi'].getValues().length === 0,
    'applyMetricsSnapshot does not push 0 into RollingBuffer when latency_ms is null'
  );

  showScreen('Dashboard');
  const bigLat = documentStub.getElementById('bigLatency');
  const bigJit = documentStub.getElementById('bigJitter');
  const bigLoss = documentStub.getElementById('bigLoss');
  assert(bigLat.innerHTML === '— <em>ms</em>', 'Dashboard renders — ms for null latency');
  assert(bigJit.innerHTML === '— <em>ms</em>', 'Dashboard renders — ms for null jitter');
  assert(bigLoss.innerHTML === '—<em>%</em>', 'Dashboard renders —% for null loss');
  const wifiCard = documentStub.querySelectorAll('.network-card').find(c => c.dataset.network === 'Wi-Fi');
  assert(wifiCard !== undefined, 'Rendered Wi-Fi network card');
  assert(wifiCard.querySelector('.metric:nth-child(1) .value').textContent === '—', 'Card latency renders — instead of 0 ms');

  // 5.2 telemetry://tick with null fields keeps null and does not push 0 into RollingBuffer
  const tickCallbacks = tauriListeners.get('telemetry://tick');
  assert(tickCallbacks && tickCallbacks.size > 0, 'Registered telemetry://tick listener');
  for (const cb of tickCallbacks) {
    cb({ payload: { adapter: 'Wi-Fi', latency: null, jitter: null, loss: null, bytes_rx_sec: 4096, bytes_tx_sec: 2048 } });
  }
  assert(state.networkData['Wi-Fi'].latency === null, 'telemetry://tick preserves null latency');
  assert(state.networkData['Wi-Fi'].jitter === null, 'telemetry://tick preserves null jitter');
  assert(state.networkData['Wi-Fi'].loss === null, 'telemetry://tick preserves null loss');
  assert(
    !state.perAdapterBuffers['Wi-Fi'] || state.perAdapterBuffers['Wi-Fi'].getValues().length === 0,
    'telemetry://tick does not push 0 into RollingBuffer when latency is null'
  );
  assert(bigLat.innerHTML === '— <em>ms</em>', 'telemetry://tick keeps — ms on null latency');
  assert(wifiCard.querySelector('.metric:nth-child(1) .value').textContent === '—', 'telemetry://tick keeps — on card metric');

  // 5.3 Genuine 0 metric still records 0 into RollingBuffer and renders 0 ms
  for (const cb of tickCallbacks) {
    cb({ payload: { adapter: 'Wi-Fi', latency: 0, jitter: 0, loss: 0, bytes_rx_sec: 4096, bytes_tx_sec: 2048 } });
  }
  assert(state.networkData['Wi-Fi'].latency === 0, 'telemetry://tick accepts genuine 0 latency');
  assert(state.perAdapterBuffers['Wi-Fi'].getValues().length === 1 && state.perAdapterBuffers['Wi-Fi'].getValues()[0] === 0, 'Genuine 0 latency pushed to RollingBuffer');
  assert(bigLat.innerHTML === '0 <em>ms</em>', 'Dashboard renders 0 ms for genuine 0 latency');
}

// -------------------------------------------------------------
// TEST SUITE 6: DETERMINISTIC toggle-auto-route ON NETWORKS SCREEN
// -------------------------------------------------------------
console.log('\n--- Test Suite 6: Deterministic toggle-auto-route on Networks ---');

{
  const flushAsync = () => new Promise(r => setImmediate(r));
  const toggleCaseMatch = mainJsSource.match(/case\s+'toggle-auto-route':[\s\S]*?break;/);
  assert(toggleCaseMatch !== null, 'Found toggle-auto-route case in main.js');
  assert(!toggleCaseMatch[0].includes('setTimeout'), 'toggle-auto-route contains no setTimeout race');

  state.auto = false;
  showScreen('Networks');
  const pageHost = documentStub.getElementById('pageHost');
  const toggleBtn = pageHost.querySelector('[data-action="toggle-auto-route"]');
  assert(toggleBtn !== null, 'Found toggle-auto-route button on Networks screen');

  toggleBtn.dispatchEvent({ type: 'click', bubbles: true, target: toggleBtn });
  await flushAsync();
  assert(state.auto === true, 'toggle-auto-route enabled state.auto');
  assert(state.currentPage === 'Networks', 'Remained on Networks screen');
  assert(pageHost.innerHTML.includes('AUTO ROUTE ON'), 'Networks re-rendered deterministically with AUTO ROUTE ON');
  assert(pageHost.innerHTML.includes('AUTOMATIC SELECTION'), 'Networks re-rendered deterministically with AUTOMATIC SELECTION');

  // Toggle back off
  const toggleBtn2 = pageHost.querySelector('[data-action="toggle-auto-route"]');
  toggleBtn2.dispatchEvent({ type: 'click', bubbles: true, target: toggleBtn2 });
  await flushAsync();
  assert(state.auto === false, 'toggle-auto-route disabled state.auto');
  assert(pageHost.innerHTML.includes('AUTO ROUTE OFF'), 'Networks re-rendered deterministically with AUTO ROUTE OFF');

  // Rejection preserves previous state.auto
  failNextInvoke = { cmd: 'set_auto_routing', message: 'backend unavailable' };
  const toggleBtn3 = pageHost.querySelector('[data-action="toggle-auto-route"]');
  toggleBtn3.dispatchEvent({ type: 'click', bubbles: true, target: toggleBtn3 });
  await flushAsync();
  assert(state.auto === false, 'toggle-auto-route preserves state.auto when set_auto_routing rejects');
}

console.log('\n====================================================');
console.log(`SUMMARY: ${passed} assertions passed, ${failed} failed.`);
console.log('====================================================');
