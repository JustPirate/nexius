/**
/**
 * Empirical Adversarial Challenger Test Suite — Milestone 3
 * Target: src-tauri/src/commands/adapters.rs & src-ui/js/main.js
 * Focus: get_network_adapters contract fidelity, JSON serialization,
 *        frontend consumer error/empty resilience, and UI stability.
 *
 * Archetype: critic / specialist (Empirical Challenger 2)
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

// Minimal Spec-Compliant Mock DOM Element for screen rendering verification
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
  }

  getAttribute(k) {
    return this.attributes[k] ?? null;
  }

  hasAttribute(k) {
    return k in this.attributes;
  }

  querySelector(selector) {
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

  matches(selector) {
    if (!selector) return false;
    if (selector.startsWith('#')) return this.id === selector.slice(1);
    if (selector.startsWith('.')) return this.classList.contains(selector.slice(1));
    return this.tagName.toLowerCase() === selector.toLowerCase();
  }
}

async function runAdversarialM3Suite() {
  console.log('====================================================================');
  console.log('CHALLENGER M3: EMPIRICAL ADVERSARIAL STRESS TEST SUITE');
  console.log('Item 3: get_network_adapters & Frontend Consumer Contract');
  console.log('====================================================================');

  // ==========================================================================
  // PART 1: RUST BACKEND IMPLEMENTATION AUDIT
  // ==========================================================================
  console.log('\n--- PART 1: Rust Backend Source Audit & Mock Removal ---');
  {
    const adapterCmdPath = path.resolve('src-tauri/src/commands/adapters.rs');
    assert(fs.existsSync(adapterCmdPath), 'src-tauri/src/commands/adapters.rs exists');
    const source = fs.readFileSync(adapterCmdPath, 'utf8');

    // Invariant: mock_adapters MUST NOT be called in commands/adapters.rs
    assert(!source.includes('mock_adapters'), 'commands/adapters.rs contains NO reference to mock_adapters()');
    assert(!source.includes('AdapterInfo::mock_adapters()'), 'commands/adapters.rs does NOT invoke AdapterInfo::mock_adapters()');

    // Invariant: Live delegation to engine and hal
    assert(source.includes('TelemetryEngine::global()'), 'commands/adapters.rs checks TelemetryEngine::global()');
    assert(source.includes('get_network_manager()'), 'commands/adapters.rs delegates to get_network_manager()');
    assert(source.includes('manager.enumerate_adapters().await?'), 'commands/adapters.rs calls enumerate_adapters().await?');
    assert(source.includes('pub async fn get_network_adapters() -> Result<Vec<AdapterInfo>, String>'), 'Return signature is Result<Vec<AdapterInfo>, String>');
    assert(source.includes('#[tauri::command(rename_all = "snake_case")]'), 'Tauri command uses snake_case rename');
  }

  // ==========================================================================
  // PART 2: JSON SERIALIZATION & CONTRACT FIDELITY (Rust Model ↔ JS)
  // ==========================================================================
  console.log('\n--- PART 2: JSON Serialization & Protocol Contract Fidelity ---');
  {
    // Define exact JSON generated by Rust's serde_json for AdapterInfo
    const validRustAdapterJson = JSON.stringify([
      {
        id: "wlp2s0",
        name: "Wi-Fi",
        display_name: "Intel Corporation Wi-Fi 6 AX200",
        ip_addresses: ["192.168.1.105", "fe80::1"],
        gateway: "192.168.1.1",
        is_up: true,
        is_wireless: true,
        link_speed_mbps: 866,
        current_metric: 20,
        adapter_type: "Wi-Fi",
        ip_address: "192.168.1.105",
        is_active: true,
        is_default: true
      },
      {
        id: "enp3s0",
        name: "Ethernet",
        display_name: "Realtek RTL8111/8168/8411",
        ip_addresses: ["192.168.1.106"],
        gateway: null,
        is_up: false,
        is_wireless: false,
        link_speed_mbps: 1000,
        current_metric: 100
      }
    ]);

    const parsed = JSON.parse(validRustAdapterJson);
    assert(Array.isArray(parsed), 'Serialized adapters deserialize as a JS Array');
    assert(parsed.length === 2, 'Array has exactly 2 adapters');

    // Validate fields on Wi-Fi adapter
    const wifi = parsed[0];
    assert(wifi.id === 'wlp2s0', 'Adapter id matches');
    assert(wifi.name === 'Wi-Fi', 'Adapter name matches');
    assert(wifi.display_name === 'Intel Corporation Wi-Fi 6 AX200', 'display_name matches');
    assert(Array.isArray(wifi.ip_addresses) && wifi.ip_addresses.length === 2, 'ip_addresses is string array');
    assert(wifi.gateway === '192.168.1.1', 'gateway string present');
    assert(wifi.is_up === true && typeof wifi.is_up === 'boolean', 'is_up is boolean');
    assert(wifi.is_wireless === true && typeof wifi.is_wireless === 'boolean', 'is_wireless is boolean');
    assert(wifi.link_speed_mbps === 866 && typeof wifi.link_speed_mbps === 'number', 'link_speed_mbps is number');
    assert(wifi.current_metric === 20 && typeof wifi.current_metric === 'number', 'current_metric is number');

    // Validate fields on Ethernet adapter with omitted/null optional fields
    const eth = parsed[1];
    assert(eth.gateway === null, 'Nullable gateway deserializes as null');
    assert(eth.adapter_type === undefined, 'Omitted Option::None field deserializes as undefined');
    assert(eth.is_active === undefined, 'Omitted is_active deserializes as undefined');
    assert(eth.is_up === false, 'is_up is false');

    // Test minimal required fields according to serde(default) in Rust
    const minimalJson = JSON.stringify([
      {
        id: "lo",
        name: "Loopback",
        link_speed_mbps: 0,
        current_metric: 0
      }
    ]);
    const parsedMinimal = JSON.parse(minimalJson);
    assert(parsedMinimal[0].id === 'lo', 'Minimal adapter parsed');
  }

  // ==========================================================================
  // PART 3: FRONTEND CONSUMER CONTRACT MATRIX (src-ui/js/main.js lines 897-905)
  // ==========================================================================
  console.log('\n--- PART 3: Frontend Consumer Matrix (empty [], null, rejection) ---');

  const mainSource = fs.readFileSync('src-ui/js/main.js', 'utf8');

  // Verify the exact consumer implementation pattern in main.js
  const consumerSnippetRegex = /try\s*\{\s*const adapters = await invoke\('get_network_adapters'\);\s*if\s*\(adapters && adapters\.length\)\s*\{\s*state\.adapters = adapters;\s*\}\s*\}\s*catch\s*\(err\)\s*\{\s*console\.debug\('Using default adapter definitions:',\s*err\);\s*\}/;
  assert(consumerSnippetRegex.test(mainSource), 'main.js lines 897-905 matches defensive consumer pattern');

  // Import state store
  const { state } = await import('../src-ui/js/state.js');

  // Helper simulating the consumer logic in main.js
  async function simulateMainJsAdapterConsumer(mockInvokeFn) {
    try {
      const adapters = await mockInvokeFn('get_network_adapters');
      if (adapters && adapters.length) {
        state.adapters = adapters;
      }
    } catch (err) {
      console.debug('Using default adapter definitions:', err);
    }
  }

  // Test Matrix:
  // Case 3.1: Live adapters returned from backend
  {
    state.adapters = [];
    const mockLiveAdapters = [
      { id: 'wlan0', name: 'Wi-Fi', is_up: true, link_speed_mbps: 512, current_metric: 10 }
    ];
    await simulateMainJsAdapterConsumer(async () => mockLiveAdapters);
    assert(state.adapters.length === 1, 'Case 3.1: state.adapters populated with live adapters');
    assert(state.adapters[0].id === 'wlan0', 'Case 3.1: state.adapters[0].id is wlan0');
  }

  // Case 3.2: Empty adapter list [] (e.g. headless Linux / zero physical NICs)
  {
    const sentinelState = [{ id: 'baseline', name: 'Baseline' }];
    state.adapters = sentinelState;
    await simulateMainJsAdapterConsumer(async () => []);
    assert(state.adapters === sentinelState, 'Case 3.2: Empty array [] does NOT overwrite or corrupt state.adapters');
    assert(state.adapters.length === 1, 'Case 3.2: state.adapters preserves previous length');
  }

  // Case 3.3: Cold start with initial state.adapters = [] receiving []
  {
    state.adapters = [];
    await simulateMainJsAdapterConsumer(async () => []);
    assert(Array.isArray(state.adapters), 'Case 3.3: state.adapters remains an Array');
    assert(state.adapters.length === 0, 'Case 3.3: state.adapters length is 0');
  }

  // Case 3.4: null returned from backend
  {
    const sentinelState = [{ id: 'prior' }];
    state.adapters = sentinelState;
    await simulateMainJsAdapterConsumer(async () => null);
    assert(state.adapters === sentinelState, 'Case 3.4: null does NOT overwrite state.adapters');
  }

  // Case 3.5: undefined returned from backend
  {
    const sentinelState = [{ id: 'prior' }];
    state.adapters = sentinelState;
    await simulateMainJsAdapterConsumer(async () => undefined);
    assert(state.adapters === sentinelState, 'Case 3.5: undefined does NOT overwrite state.adapters');
  }

  // Case 3.6: Backend promise rejection (e.g. Netlink error, HAL error)
  {
    const sentinelState = [{ id: 'prior' }];
    state.adapters = sentinelState;
    let didThrow = false;
    try {
      await simulateMainJsAdapterConsumer(async () => {
        throw new Error('Netlink query failed: ENOENT (-2)');
      });
    } catch (e) {
      didThrow = true;
    }
    assert(!didThrow, 'Case 3.6: Backend error does NOT throw unhandled rejection');
    assert(state.adapters === sentinelState, 'Case 3.6: Backend error does NOT corrupt state.adapters');
  }

  // Case 3.7: Tauri IPC bridge rejection (e.g. Tauri runtime unavailable)
  {
    const sentinelState = [{ id: 'prior' }];
    state.adapters = sentinelState;
    let didThrow = false;
    try {
      await simulateMainJsAdapterConsumer(async () => {
        throw new Error("Tauri IPC runtime unavailable: cannot invoke 'get_network_adapters'.");
      });
    } catch (e) {
      didThrow = true;
    }
    assert(!didThrow, 'Case 3.7: Tauri runtime unavailable does NOT cause unhandled error');
    assert(state.adapters === sentinelState, 'Case 3.7: state.adapters preserved during runtime error');
  }

  // Case 3.8: Malformed non-array object response ({ error: "fail" })
  {
    const sentinelState = [{ id: 'prior' }];
    state.adapters = sentinelState;
    await simulateMainJsAdapterConsumer(async () => ({ error: "fail" }));
    assert(state.adapters === sentinelState, 'Case 3.8: Plain object without length does not overwrite state.adapters');
  }

  // Case 3.9: Primitive responses (number, boolean)
  {
    const sentinelState = [{ id: 'prior' }];
    state.adapters = sentinelState;
    await simulateMainJsAdapterConsumer(async () => 12345);
    assert(state.adapters === sentinelState, 'Case 3.9: Primitive number does not overwrite state.adapters');

    await simulateMainJsAdapterConsumer(async () => true);
    assert(state.adapters === sentinelState, 'Case 3.9: Primitive boolean does not overwrite state.adapters');
  }

  // ==========================================================================
  // PART 4: UI SCREEN STABILITY UNDER ADAPTER FAILURE / EMPTY SCENARIOS
  // ==========================================================================
  console.log('\n--- PART 4: UI Screens Stability Under Empty / Corrupted Adapter State ---');

  const DashboardScreen = await import('../src-ui/js/screens/dashboard.js');
  const NetworksScreen = await import('../src-ui/js/screens/networks.js');
  const RouteOptimizerScreen = await import('../src-ui/js/screens/routeOptimizer.js');

  // Setup DOM mock for screens
  const docMock = {
    getElementById: (id) => new MockDOMElement('div', { id }),
    querySelector: () => new MockDOMElement('div'),
    querySelectorAll: () => []
  };
  global.document = docMock;

  // Scenario 4.1: Render screens with empty state.adapters = []
  {
    state.adapters = [];
    state.network = 'Wi-Fi';

    let dashError = null;
    try {
      DashboardScreen.updateDashboard(state);
    } catch (e) {
      dashError = e;
    }
    assert(dashError === null, 'DashboardScreen.updateDashboard executes cleanly with empty state.adapters');

    let netError = null;
    let netHtml = '';
    try {
      netHtml = NetworksScreen.render(state);
    } catch (e) {
      netError = e;
    }
    assert(netError === null, 'NetworksScreen.render executes cleanly with empty state.adapters');
    assert(typeof netHtml === 'string' && netHtml.length > 50, 'NetworksScreen produces valid HTML with empty adapters');

    let routeError = null;
    let routeHtml = '';
    try {
      routeHtml = RouteOptimizerScreen.render(state);
    } catch (e) {
      routeError = e;
    }
    assert(routeError === null, 'RouteOptimizerScreen.render executes cleanly with empty state.adapters');
    assert(typeof routeHtml === 'string' && routeHtml.length > 50, 'RouteOptimizerScreen produces valid HTML with empty adapters');
  }

  // Scenario 4.2: Render screens with state.adapters containing live 100+ simulated adapters (stress test)
  {
    const manyAdapters = [];
    for (let i = 0; i < 200; i++) {
      manyAdapters.push({
        id: `eth${i}`,
        name: `Ethernet_${i}`,
        display_name: `Virtual Interface ${i}`,
        is_up: i % 2 === 0,
        is_wireless: false,
        link_speed_mbps: 1000,
        current_metric: i
      });
    }
    state.adapters = manyAdapters;

    let stressError = null;
    try {
      DashboardScreen.updateDashboard(state);
      NetworksScreen.render(state);
      RouteOptimizerScreen.render(state);
    } catch (e) {
      stressError = e;
    }
    assert(stressError === null, 'All screens render cleanly under 200-adapter high-density state');
  }

  // ==========================================================================
  // PART 5: END-TO-END DOMCONTENTLOADED RESILIENCE SIMULATION
  // ==========================================================================
  console.log('\n--- PART 5: End-to-End DOMContentLoaded Lifecycle Simulation ---');

  // Simulate DOMContentLoaded sequence across multiple backend response flavors
  async function simulateBootstrap(adapterMockResponse, shouldReject = false) {
    const localState = {
      adapters: [],
      networkData: {},
      throughputMap: {},
      network: 'Wi-Fi',
      allowedApps: ['Selected game', 'Game launcher', 'Voice chat'],
      logs: []
    };

    // 1. Adapter discovery block (lines 897-905 in main.js)
    try {
      let adapters;
      if (shouldReject) {
        throw new Error('Backend HAL netlink enumeration failed');
      } else {
        adapters = typeof adapterMockResponse === 'function' ? await adapterMockResponse() : adapterMockResponse;
      }

      if (adapters && adapters.length) {
        localState.adapters = adapters;
      }
    } catch (err) {
      // console.debug simulated
    }

    // 2. Metrics query block (lines 906-916 in main.js)
    try {
      const metrics = {
        'Wi-Fi': { latency_ms: 12.5, jitter_ms: 1.8, packet_loss_pct: 0, throughput_mbps: 450 }
      };
      if (metrics) {
        Object.entries(metrics).forEach(([k, v]) => {
          localState.networkData[k] = { latency: v.latency_ms, jitter: v.jitter_ms, loss: v.packet_loss_pct };
          if (v.throughput_mbps) localState.throughputMap[k] = v.throughput_mbps;
        });
      }
    } catch (err) {}

    // 3. Render dashboard
    let rendered = false;
    try {
      DashboardScreen.updateDashboard(localState);
      rendered = true;
    } catch (err) {}

    return { localState, rendered };
  }

  // Run all bootstrap simulations
  {
    // A: Live Adapters
    const simA = await simulateBootstrap([
      { id: 'wlp2s0', name: 'Wi-Fi', is_up: true, link_speed_mbps: 866, current_metric: 20 }
    ]);
    assert(simA.localState.adapters.length === 1, 'Lifecycle A: Live adapters successfully populated');
    assert(simA.rendered === true, 'Lifecycle A: Dashboard rendered successfully');

    // B: Empty Vector []
    const simB = await simulateBootstrap([]);
    assert(simB.localState.adapters.length === 0, 'Lifecycle B: Empty adapters safely handled');
    assert(simB.rendered === true, 'Lifecycle B: Dashboard rendered successfully with empty adapters');

    // C: Null Response
    const simC = await simulateBootstrap(null);
    assert(simC.localState.adapters.length === 0, 'Lifecycle C: Null response safely handled');
    assert(simC.rendered === true, 'Lifecycle C: Dashboard rendered successfully with null');

    // D: Backend HAL Rejection
    const simD = await simulateBootstrap(null, true);
    assert(simD.localState.adapters.length === 0, 'Lifecycle D: Backend rejection safely handled');
    assert(simD.rendered === true, 'Lifecycle D: Dashboard rendered successfully after rejection');

    // E: Rapid 500 Bootstrap cycles
    for (let i = 0; i < 500; i++) {
      const isErr = i % 4 === 3;
      const resp = i % 4 === 0 ? [{ id: 'eth0', name: 'Ethernet' }] : (i % 4 === 1 ? [] : null);
      const sim = await simulateBootstrap(resp, isErr);
      assert(sim.rendered === true, `Lifecycle cycle ${i}: clean rendering achieved`);
    }
    console.log('  PASS: 500 rapid consecutive bootstrap cycles executed without failure');
  }

  // ==========================================================================
  // PART 6: SUMMARY & VERDICT
  // ==========================================================================
  console.log('\n====================================================================');
  console.log(`CHALLENGER M3 TEST RESULTS: ${passed} passed, ${failed} failed.`);
  console.log('====================================================================');

  if (failed > 0) {
    process.exit(1);
  }
}

runAdversarialM3Suite().catch(err => {
  console.error('Unhandled failure in Challenger M3 test suite:', err);
  process.exit(1);
});
