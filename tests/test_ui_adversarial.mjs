/**
 * Adversarial UI Integration & Screen Navigation Test Suite for Nexus Net
 * Empirical Challenger: challenger_m1_it2_2
 *
 * Verifies:
 * 1. withGlobalTauri in src-tauri/tauri.conf.json
 * 2. ROUTE OPTIMIZER ↗ button on #dashboardScreen switches screens
 * 3. Allowlist modal reset and re-enabling of #gameSelect
 * 4. Dual-mode IPC bridge & global Tauri injection contracts
 * 5. Edge cases: nested click targets, rapid screen switches, modal dismiss methods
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

// -------------------------------------------------------------
// PART 1: TAURI CONFIGURATION EMPIRICAL AUDIT
// -------------------------------------------------------------
console.log('====================================================');
console.log('1. TAURI CONFIGURATION & GLOBAL TAURI VERIFICATION');
console.log('====================================================');

{
  const confPath = path.resolve('src-tauri/tauri.conf.json');
  assert(fs.existsSync(confPath), 'tauri.conf.json exists');

  const confRaw = fs.readFileSync(confPath, 'utf8');
  let conf;
  try {
    conf = JSON.parse(confRaw);
    assert(true, 'tauri.conf.json is strictly valid JSON');
  } catch (e) {
    assert(false, `tauri.conf.json failed to parse: ${e.message}`);
  }

  // Verify withGlobalTauri
  assert(conf.app && conf.app.withGlobalTauri === true, 'app.withGlobalTauri is explicitly set to true');

  // Verify frontendDist
  assert(conf.build && conf.build.frontendDist === '../src-ui', 'build.frontendDist correctly points to ../src-ui');

  // Verify windows config
  assert(Array.isArray(conf.app.windows) && conf.app.windows.length > 0, 'app.windows contains main window');
  const win = conf.app.windows[0];
  assert(win.decorations === false, 'Main window is frameless (decorations: false)');
  assert(win.theme === 'Dark', 'Main window theme is Dark');
  assert(win.width >= 1024 && win.height >= 700, 'Main window dimensions meet HD gaming requirements');

  // Verify CSP allows IPC
  const csp = conf.app.security?.csp || '';
  assert(csp.includes('ipc:') && csp.includes('http://ipc.localhost'), 'CSP includes required Tauri IPC connect-src domains');
}

// -------------------------------------------------------------
// PART 2: DUAL-MODE IPC BRIDGE INJECTION VERIFICATION
// -------------------------------------------------------------
console.log('\n====================================================');
console.log('2. DUAL-MODE IPC GLOBAL TAURI INJECTION LOGIC');
console.log('====================================================');

{
  const ipcCode = fs.readFileSync('src-ui/js/ipc.js', 'utf8');
  assert(ipcCode.includes('window.__TAURI__?.core?.invoke'), 'ipc.js checks window.__TAURI__?.core?.invoke for Tauri detection');
  assert(ipcCode.includes('export const isTauri'), 'ipc.js exports isTauri boolean indicator');
  assert(ipcCode.includes('safeArgs = args || {}'), 'ipc.js defensively handles null/undefined arguments');
}

// -------------------------------------------------------------
// PART 3: DOM SIMULATION & SCREEN NAVIGATION EMPIRICAL TESTING
// -------------------------------------------------------------
console.log('\n====================================================');
console.log('3. DOM SIMULATION & SCREEN NAVIGATION EMPIRICAL HARNESS');
console.log('====================================================');

// Build a lightweight, spec-compliant DOM environment in Node.js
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

    // Parse data- attributes
    for (const [k, v] of Object.entries(attributes)) {
      if (k.startsWith('data-')) {
        const camel = k.slice(5).replace(/-([a-z])/g, (_, l) => l.toUpperCase());
        this.dataset[camel] = v;
      }
    }

    // Class list mock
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
      if (curr.matches && curr.matches(selector)) {
        return curr;
      }
      curr = curr.parentNode;
    }
    return null;
  }

  matches(selector) {
    if (!selector) return false;
    // Support compound selectors like button[data-action="goto-page"][data-page="Route Optimizer"] or .close-modal[data-close="sessionModal"]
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

// Simple HTML Parser to turn src-ui/index.html into MockDOMElement tree
function parseHtmlToDom(htmlString) {
  const root = new MockDOMElement('body');
  const tagRegex = /<\/?([a-zA-Z0-9\-]+)([^>]*)>/g;
  let match;
  let lastIndex = 0;
  const stack = [root];

  // Self-closing tags in HTML
  const voidTags = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);

  while ((match = tagRegex.exec(htmlString)) !== null) {
    const [fullTag, rawTagName, rawAttrs] = match;
    const tagName = rawTagName.toLowerCase();
    const isClosing = fullTag.startsWith('</');
    const isSelfClosing = fullTag.endsWith('/>') || voidTags.has(tagName);

    if (isClosing) {
      // Find matching tag on stack
      for (let i = stack.length - 1; i > 0; i--) {
        if (stack[i].tagName.toLowerCase() === tagName) {
          stack.splice(i);
          break;
        }
      }
    } else {
      // Parse attributes
      const attrs = {};
      const attrRegex = /([a-zA-Z0-9\-:]+)(?:=["']([^"']*)["'])?/g;
      let attrMatch;
      while ((attrMatch = attrRegex.exec(rawAttrs)) !== null) {
        const key = attrMatch[1];
        const val = attrMatch[2] !== undefined ? attrMatch[2] : true;
        attrs[key] = val;
      }

      const el = new MockDOMElement(tagName, attrs);
      const parent = stack[stack.length - 1];
      parent.appendChild(el);

      if (!isSelfClosing) {
        stack.push(el);
      }
    }
  }
  return root;
}

// Setup Global Environment before importing main.js
const htmlContent = fs.readFileSync('src-ui/index.html', 'utf8');
const body = parseHtmlToDom(htmlContent);

const documentMock = {
  body: body,
  title: 'Nexus Net',
  createElement: (tag) => new MockDOMElement(tag),
  getElementById: (id) => {
    return body.querySelector(`#${id}`);
  },
  querySelector: (sel) => body.querySelector(sel),
  querySelectorAll: (sel) => body.querySelectorAll(sel),
  addEventListener: (event, fn) => body.addEventListener(event, fn),
  removeEventListener: (event, fn) => body.removeEventListener(event, fn),
  dispatchEvent: (evt) => body.dispatchEvent(evt)
};

global.window = {
  scrollTo: () => {},
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  addEventListener: () => {},
  document: documentMock
};
global.document = documentMock;

// Import state and screen renderers
const { state, addLog } = await import('../src-ui/js/state.js');
const { showScreen, setDialog, toast } = await import('../src-ui/js/main.js');
const { invoke } = await import('../src-ui/js/ipc.js');
const DashboardScreen = await import('../src-ui/js/screens/dashboard.js');
const GamesScreen = await import('../src-ui/js/screens/games.js');
const RouteOptimizerScreen = await import('../src-ui/js/screens/routeOptimizer.js');

// Dynamically run the event bindings from main.js on our parsed DOM
// We read main.js to extract initEventBindings and execute it
const mainJsSource = fs.readFileSync('src-ui/js/main.js', 'utf8');

// Ensure body has document.body click delegation active
// In main.js, document.body.addEventListener('click', ...) handles [data-action]
// Let's execute the event binding code by loading it into the DOM context
const AsyncFunction = Object.getPrototypeOf(async function(){}).constructor;

// We extract initEventBindings content from main.js
const initBindingsMatch = mainJsSource.match(/function initEventBindings\(\)\s*\{([\s\S]*?)\n\}\s*\nfunction downloadText/);
assert(initBindingsMatch && initBindingsMatch[0], 'Successfully extracted initEventBindings implementation from main.js');

// Also extract resetSessionModalState and openSessionModal
const helperFunctionsMatch = mainJsSource.match(/let editingAllowlist = false;[\s\S]*?(?=function initEventBindings)/);
assert(helperFunctionsMatch, 'Successfully extracted modal helper functions from main.js');

// Create the module execution context
const execContext = new AsyncFunction(
  'document', 'window', 'state', 'showScreen', 'setDialog', 'toast', 'addLog', 'invoke',
  'DashboardScreen', 'GamesScreen', 'RouteOptimizerScreen',
  `
  ${helperFunctionsMatch[0]}
  function initEventBindings() {
    ${initBindingsMatch[1]}
  }
  initEventBindings();
  return {
    resetSessionModalState,
    openSessionModal,
    getEditingAllowlist: () => editingAllowlist,
    setEditingAllowlist: (val) => { editingAllowlist = val; }
  };
  `
);

const { resetSessionModalState, openSessionModal, getEditingAllowlist, setEditingAllowlist } = await execContext(
  documentMock, global.window, state, showScreen, setDialog, toast, addLog, invoke,
  DashboardScreen, GamesScreen, RouteOptimizerScreen
);

console.log('  Initialized DOM and bound main.js event listeners successfully.');

// -------------------------------------------------------------
// TEST SUITE 1: ROUTE OPTIMIZER ↗ BUTTON SCREEN NAVIGATION
// -------------------------------------------------------------
console.log('\n--- Test Suite 1: Screen Navigation via [data-action="goto-page"] ---');

{
  const dashboard = documentMock.getElementById('dashboardScreen');
  const pageHost = documentMock.getElementById('pageHost');
  assert(dashboard !== null, '#dashboardScreen exists in parsed DOM');
  assert(pageHost !== null, '#pageHost exists in parsed DOM');

  // Verify initial state
  showScreen('Dashboard');
  assert(dashboard.style.display !== 'none', '#dashboardScreen is initially visible');
  assert(pageHost.hidden === true, '#pageHost is initially hidden');
  assert(documentMock.getElementById('currentCrumb').textContent === 'Dashboard', 'currentCrumb is "Dashboard"');

  // Find the ROUTE OPTIMIZER ↗ button inside #dashboardScreen
  const routeBtn = dashboard.querySelector('[data-action="goto-page"][data-page="Route Optimizer"]');
  assert(routeBtn !== null, 'Found button[data-action="goto-page"][data-page="Route Optimizer"] inside #dashboardScreen');
  assert(routeBtn.dataset.page === 'Route Optimizer', 'Button dataset.page is "Route Optimizer"');
  assert(routeBtn.dataset.action === 'goto-page', 'Button dataset.action is "goto-page"');

  // Simulate user click event with event bubbling
  const clickEvent = {
    type: 'click',
    bubbles: true,
    target: routeBtn,
    currentTarget: routeBtn
  };
  routeBtn.dispatchEvent(clickEvent);

  // Assert screen transition
  assert(state.currentPage === 'Route Optimizer', 'state.currentPage updated to "Route Optimizer"');
  assert(dashboard.style.display === 'none', '#dashboardScreen is hidden (display: none)');
  assert(pageHost.hidden === false, '#pageHost is unhidden (hidden: false)');
  assert(pageHost.innerHTML.length > 50, '#pageHost has rendered content for Route Optimizer');
  assert(documentMock.getElementById('currentCrumb').textContent === 'Route Optimizer', 'currentCrumb updated to "Route Optimizer"');
  assert(documentMock.title === 'Nexus Net — Route Optimizer', 'document.title updated to "Nexus Net — Route Optimizer"');

  // Check nav item active state
  const navItems = documentMock.querySelectorAll('.nav-item');
  const routeNavItem = Array.from(navItems).find(n => n.dataset.screen === 'Route Optimizer');
  const dashNavItem = Array.from(navItems).find(n => n.dataset.screen === 'Dashboard');
  assert(routeNavItem && routeNavItem.classList.contains('active'), 'Route Optimizer nav-item has .active class');
  assert(dashNavItem && !dashNavItem.classList.contains('active'), 'Dashboard nav-item does NOT have .active class');

  // Test switching back to Dashboard
  showScreen('Dashboard');
  assert(state.currentPage === 'Dashboard', 'state.currentPage returned to "Dashboard"');
  assert(dashboard.style.display === '', '#dashboardScreen display restored to visible ("")');
  assert(pageHost.hidden === true, '#pageHost hidden restored to true');
}

// -------------------------------------------------------------
// TEST SUITE 2: ADVERSARIAL NESTED CLICK TARGETS & RAPID SWITCHING
// -------------------------------------------------------------
console.log('\n--- Test Suite 2: Adversarial Nested Targets & Rapid Navigation ---');

{
  const dashboard = documentMock.getElementById('dashboardScreen');
  const routeBtn = dashboard.querySelector('[data-action="goto-page"][data-page="Route Optimizer"]');

  // Create an adversarial child element inside the button (e.g. an icon or span)
  const innerSpan = new MockDOMElement('span', { class: 'arrow' });
  innerSpan.textContent = '↗';
  routeBtn.appendChild(innerSpan);

  // Click on the INNER span - tests event.target.closest('[data-action]')
  const nestedClick = {
    type: 'click',
    bubbles: true,
    target: innerSpan,
    currentTarget: innerSpan
  };
  innerSpan.dispatchEvent(nestedClick);

  assert(state.currentPage === 'Route Optimizer', 'Clicking nested span inside button correctly resolved closest [data-action]');
  assert(dashboard.style.display === 'none', '#dashboardScreen hidden on nested span click');

  // Stress test: Rapidly switch screens 500 times in a loop
  const screens = ['Dashboard', 'Route Optimizer', 'Gaming Mode', 'Networks', 'Adapter Center'];
  for (let i = 0; i < 500; i++) {
    const target = screens[i % screens.length];
    showScreen(target);
    assert(state.currentPage === target, `Rapid switch iteration ${i} correctly reached ${target}`);
  }
  console.log('  PASS: 500 rapid consecutive screen transitions executed without desync');

  // Reset back to Dashboard
  showScreen('Dashboard');
}

// -------------------------------------------------------------
// TEST SUITE 3: ALLOWLIST MODAL & #gameSelect STATE RECOVERY
// -------------------------------------------------------------
console.log('\n--- Test Suite 3: Allowlist Modal & #gameSelect State Recovery ---');

{
  const gameSelect = documentMock.getElementById('gameSelect');
  const sessionModal = documentMock.getElementById('sessionModal');
  const manageAllowlistBtn = documentMock.getElementById('manageAllowlistBtn');
  const confirmSessionBtn = documentMock.getElementById('confirmSessionBtn');
  const sessionAck = documentMock.getElementById('sessionAcknowledge');

  assert(gameSelect !== null, '#gameSelect exists');
  assert(sessionModal !== null, '#sessionModal exists');
  assert(manageAllowlistBtn !== null, '#manageAllowlistBtn exists');
  assert(confirmSessionBtn !== null, '#confirmSessionBtn exists');

  // Scenario 3A: Open Review Allowlist -> Close via (✕) close-modal button
  {
    state.session = true;
    state.game = 'Counter-Strike 2';
    manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });

    assert(getEditingAllowlist() === true, 'Scenario 3A: editingAllowlist is true after clicking REVIEW ALLOWLIST');
    assert(gameSelect.disabled === true, 'Scenario 3A: gameSelect is disabled while editing allowlist');
    assert(confirmSessionBtn.textContent === 'SAVE ALLOWLIST', 'Scenario 3A: confirm button text is "SAVE ALLOWLIST"');

    // Click modal close button (✕)
    const closeBtn = sessionModal.querySelector('.close-modal[data-close="sessionModal"]');
    assert(closeBtn !== null, 'Close modal button found in sessionModal');
    closeBtn.dispatchEvent({ type: 'click', bubbles: true, target: closeBtn });

    // Assert complete state restoration
    assert(getEditingAllowlist() === false, 'Scenario 3A: editingAllowlist reset to false on modal close button');
    assert(gameSelect.disabled === false, 'Scenario 3A: gameSelect is re-enabled (disabled === false)');
    assert(confirmSessionBtn.textContent === 'START SESSION', 'Scenario 3A: confirm button restored to "START SESSION"');
    assert(sessionModal.open === false, 'Scenario 3A: sessionModal dialog is closed');
  }

  // Scenario 3B: Open Review Allowlist -> Close via Cancel button
  {
    manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });
    assert(gameSelect.disabled === true, 'Scenario 3B: gameSelect disabled on entry');

    const cancelBtn = sessionModal.querySelector('button.btn-quiet.close-modal');
    assert(cancelBtn !== null, 'Cancel button found in sessionModal');
    cancelBtn.dispatchEvent({ type: 'click', bubbles: true, target: cancelBtn });

    assert(getEditingAllowlist() === false, 'Scenario 3B: editingAllowlist reset to false on Cancel click');
    assert(gameSelect.disabled === false, 'Scenario 3B: gameSelect re-enabled on Cancel click');
    assert(confirmSessionBtn.textContent === 'START SESSION', 'Scenario 3B: confirm button restored to "START SESSION"');
  }

  // Scenario 3C: Open Review Allowlist -> Dismiss via Dialog Backdrop Click
  {
    manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });
    assert(gameSelect.disabled === true, 'Scenario 3C: gameSelect disabled on entry');

    // Backdrop click: e.target === dialog
    sessionModal.dispatchEvent({
      type: 'click',
      bubbles: true,
      target: sessionModal,
      currentTarget: sessionModal
    });

    assert(getEditingAllowlist() === false, 'Scenario 3C: editingAllowlist reset on backdrop click');
    assert(gameSelect.disabled === false, 'Scenario 3C: gameSelect re-enabled on backdrop click');
    assert(confirmSessionBtn.textContent === 'START SESSION', 'Scenario 3C: confirm button restored to "START SESSION"');
  }

  // Scenario 3D: Open Review Allowlist -> Dismiss via Native Dialog Close Event (e.g. Escape key)
  {
    manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });
    assert(gameSelect.disabled === true, 'Scenario 3D: gameSelect disabled on entry');

    // Trigger native close event
    sessionModal.dispatchEvent({
      type: 'close',
      bubbles: false,
      target: sessionModal,
      currentTarget: sessionModal
    });

    assert(getEditingAllowlist() === false, 'Scenario 3D: editingAllowlist reset on native close event');
    assert(gameSelect.disabled === false, 'Scenario 3D: gameSelect re-enabled on native close event');
    assert(confirmSessionBtn.textContent === 'START SESSION', 'Scenario 3D: confirm button restored to "START SESSION"');
  }

  // Scenario 3E: Normal Save Allowlist Flow
  {
    manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });
    assert(getEditingAllowlist() === true, 'Scenario 3E: editingAllowlist is true');

    // Click SAVE ALLOWLIST
    confirmSessionBtn.dispatchEvent({ type: 'click', bubbles: true, target: confirmSessionBtn });

    assert(getEditingAllowlist() === false, 'Scenario 3E: editingAllowlist reset to false after saving');
    assert(gameSelect.disabled === false, 'Scenario 3E: gameSelect re-enabled after saving');
    assert(confirmSessionBtn.textContent === 'START SESSION', 'Scenario 3E: confirm button restored to "START SESSION"');
  }

  // Scenario 3F: Re-opening normal session modal after allowlist edits
  {
    state.session = false;
    openSessionModal();

    assert(getEditingAllowlist() === false, 'Scenario 3F: editingAllowlist is false in fresh session modal');
    assert(gameSelect.disabled === false, 'Scenario 3F: gameSelect is enabled in fresh session modal');
    assert(confirmSessionBtn.textContent === 'START SESSION', 'Scenario 3F: confirm button is "START SESSION"');
    const modalTitle = sessionModal.querySelector('.modal-head h2').textContent;
    assert(modalTitle === 'Start gaming session', 'Scenario 3F: modal title is "Start gaming session"');

    // Close session modal
    const closeBtn = sessionModal.querySelector('.close-modal');
    closeBtn.dispatchEvent({ type: 'click', bubbles: true, target: closeBtn });
  }

  // Scenario 3G: High-Frequency Modal Cycling (100 cycles)
  {
    for (let i = 0; i < 100; i++) {
      state.session = true;
      manageAllowlistBtn.dispatchEvent({ type: 'click', bubbles: true, target: manageAllowlistBtn });
      assert(gameSelect.disabled === true, `Cycle ${i}: gameSelect disabled while open`);

      const closeBtn = sessionModal.querySelector('.close-modal');
      closeBtn.dispatchEvent({ type: 'click', bubbles: true, target: closeBtn });
      assert(gameSelect.disabled === false, `Cycle ${i}: gameSelect re-enabled upon close`);
      assert(getEditingAllowlist() === false, `Cycle ${i}: editingAllowlist reset to false`);
    }
    console.log('  PASS: 100 consecutive allowlist open/close cycles executed without state corruption');
  }
}

console.log('\n====================================================');
console.log(`SUMMARY: ${passed} assertions passed, ${failed} failed.`);
console.log(`EMPIRICAL FINDINGS IDENTIFIED: ${findings.length}`);
console.log('====================================================');
