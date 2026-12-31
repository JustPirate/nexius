/**
 * Dedicated Clean Frontend Reactive State Verification Suite — Milestone 10
 * Target: src-ui/js/state.js, src-ui/js/screens/routeOptimizer.js, and UI consumers
 *
 * Invariants Verified:
 * 1. Initial State Cleanliness (Zero-State Invariant)
 * 2. Source Code Cleanliness & Strict Absence of Hardcoded Mock Values
 * 3. Cold-Start UI Component & Screen Rendering Safety across all 11 Screens
 * 4. State Hydration via Live Telemetry Updates (updateNetworkData) & Adapter Discovery
 * 5. Pub/Sub Reactivity, Listener Notifications & Error Boundaries
 * 6. High-Frequency Telemetry Burst & Screen Switching Stress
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

// Lightweight DOM mock for testing controller rendering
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
      add: (...cls) => {
        const s = new Set((this.className || '').split(/\s+/).filter(Boolean));
        cls.forEach(c => s.add(c));
        this.className = Array.from(s).join(' ');
      },
      remove: (...cls) => {
        const s = new Set((this.className || '').split(/\s+/).filter(Boolean));
        cls.forEach(c => s.delete(c));
        this.className = Array.from(s).join(' ');
      },
      toggle: (c, force) => {
        const s = new Set((this.className || '').split(/\s+/).filter(Boolean));
        if (force === true || (force === undefined && !s.has(c))) s.add(c);
        else s.delete(c);
        this.className = Array.from(s).join(' ');
      },
      contains: (c) => (this.className || '').split(/\s+/).includes(c)
    };
  }

  appendChild(child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
  }

  setAttribute(k, v) {
    this.attributes[k] = String(v);
    if (k === 'id') this.id = String(v);
    if (k === 'class') this.className = String(v);
  }

  getAttribute(k) { return this.attributes[k] ?? null; }
  hasAttribute(k) { return k in this.attributes; }

  querySelector(sel) {
    const all = this.querySelectorAll(sel);
    return all.length ? all[0] : null;
  }

  querySelectorAll(sel) {
    const results = [];
    const search = (node) => {
      for (const child of node.children) {
        if (child.matches && child.matches(sel)) results.push(child);
        search(child);
      }
    };
    search(this);
    return results;
  }

  matches(sel) {
    if (!sel) return false;
    if (sel.startsWith('#')) return this.id === sel.slice(1);
    if (sel.startsWith('.')) return this.classList.contains(sel.slice(1));
    return this.tagName.toLowerCase() === sel.toLowerCase();
  }
}

// Global DOM environment setup
const rootDoc = new MockDOMElement('body');
global.document = {
  body: rootDoc,
  createElement: (t) => new MockDOMElement(t),
  getElementById: (id) => rootDoc.querySelector(`#${id}`),
  querySelector: (sel) => rootDoc.querySelector(sel),
  querySelectorAll: (sel) => rootDoc.querySelectorAll(sel)
};
global.window = { document: global.document };

async function runTestSuite() {
  console.log('====================================================');
  console.log('MILESTONE 10: CLEAN FRONTEND REACTIVE STATE TEST SUITE');
  console.log('====================================================\n');

  // Import state store
  const { state, subscribe, notify, addLog, updateNetworkData, esc } = await import('../src-ui/js/state.js');

  // -------------------------------------------------------------
  // PHASE 1: INITIAL STATE CLEANLINESS (ZERO-STATE INVARIANT)
  // -------------------------------------------------------------
  console.log('--- Phase 1: Zero-State Store Cleanliness ---');
  {
    assert(typeof state === 'object' && state !== null, 'state is an active object store');
    assert(typeof state.networkData === 'object' && Object.keys(state.networkData).length === 0, 'state.networkData is strictly an empty object ({})');
    assert(typeof state.throughputMap === 'object' && Object.keys(state.throughputMap).length === 0, 'state.throughputMap is strictly an empty object ({})');
    assert(Array.isArray(state.allowedApps) && state.allowedApps.length === 0, 'state.allowedApps is strictly an empty array ([])');
    assert(typeof state.appRoutes === 'object' && Object.keys(state.appRoutes).length === 0, 'state.appRoutes is strictly an empty object ({})');
    assert(Array.isArray(state.logs) && state.logs.length === 0, 'state.logs is strictly an empty array ([])');
    assert(state.activityCount === 0, 'state.activityCount initializes strictly at 0');
    assert(Array.isArray(state.communityInstalled) && state.communityInstalled.length === 0, 'state.communityInstalled is strictly an empty array ([])');
    assert(Array.isArray(state.adapters) && state.adapters.length === 0, 'state.adapters initializes strictly as empty array ([])');
    assert(state.routeDecision === null, 'state.routeDecision initializes strictly as null');
    assert(state.lastDiag === null, 'state.lastDiag initializes strictly as null');
    assert(Array.isArray(state.customGames) && state.customGames.length === 0, 'state.customGames initializes as empty array ([])');
    assert(state.session === false, 'state.session initializes as false');
    assert(state.lockdown === false, 'state.lockdown initializes as false');
  }

  // -------------------------------------------------------------
  // PHASE 2: SOURCE CODE LEXICAL AUDIT (ABSENCE OF MOCK TOKENS)
  // -------------------------------------------------------------
  console.log('\n--- Phase 2: Lexical Audit of src-ui/js/state.js ---');
  {
    const statePath = path.resolve('src-ui/js/state.js');
    assert(fs.existsSync(statePath), 'src-ui/js/state.js exists');
    const source = fs.readFileSync(statePath, 'utf8');

    assert(!source.includes('VALORANT Low-Latency'), 'state.js contains zero occurrences of "VALORANT Low-Latency"');
    assert(!source.includes('Network check completed'), 'state.js contains zero occurrences of canned network check log');
    assert(!source.includes('Gaming profile is ready'), 'state.js contains zero occurrences of canned gaming profile log');
    assert(!source.includes('Wi-Fi\': { latency'), 'state.js contains zero hardcoded Wi-Fi telemetry metrics');
    assert(!source.includes('Ethernet\': { latency'), 'state.js contains zero hardcoded Ethernet telemetry metrics');
    assert(!source.includes('USB tethering\': { latency'), 'state.js contains zero hardcoded USB tethering telemetry metrics');
    assert(!source.includes('Wi-Fi\': 512'), 'state.js contains zero hardcoded Wi-Fi throughput capacity');
    assert(!source.includes('Ethernet\': 1000'), 'state.js contains zero hardcoded Ethernet throughput capacity');
    assert(!source.includes('USB tethering\': 312'), 'state.js contains zero hardcoded USB tethering throughput capacity');
    assert(!source.includes('Selected game\', \'Game launcher'), 'state.js contains zero pre-seeded allowlist entries');
    assert(!source.includes('Download client\': \'USB tethering'), 'state.js contains zero pre-seeded app routes');
  }

  // -------------------------------------------------------------
  // PHASE 3: COLD-START UI COMPONENT & SCREEN RENDERING SAFETY
  // -------------------------------------------------------------
  console.log('\n--- Phase 3: Cold-Start UI Component & Screen Rendering ---');
  {
    // Test all screens with unpopulated state
    const RouteOptimizerScreen = await import('../src-ui/js/screens/routeOptimizer.js');
    const GamesScreen = await import('../src-ui/js/screens/games.js');
    const GamingModeScreen = await import('../src-ui/js/screens/gamingMode.js');
    const NetworksScreen = await import('../src-ui/js/screens/networks.js');
    const AdapterCenterScreen = await import('../src-ui/js/screens/adapterCenter.js');
    const DiagnosticsScreen = await import('../src-ui/js/screens/diagnostics.js');
    const ProfilesScreen = await import('../src-ui/js/screens/profiles.js');
    const CommunityScreen = await import('../src-ui/js/screens/community.js');
    const HistoryScreen = await import('../src-ui/js/screens/history.js');
    const SettingsScreen = await import('../src-ui/js/screens/settings.js');
    const DashboardScreen = await import('../src-ui/js/screens/dashboard.js');

    // 3.1 Route Optimizer Cold-Start
    let routeHtml = '';
    try {
      routeHtml = RouteOptimizerScreen.render(state);
      assert(typeof routeHtml === 'string' && routeHtml.length > 50, 'RouteOptimizerScreen renders valid HTML (> 50 chars) on cold-start');
      assert(routeHtml.includes('Awaiting Telemetry') || routeHtml.includes('0 CONNECTIONS'), 'RouteOptimizer displays cold-start fallback indicator');
    } catch (err) {
      assert(false, `RouteOptimizerScreen failed on cold start: ${err.message}`);
    }

    // 3.2 Games Screen Cold-Start
    const gamesHtml = GamesScreen.render(state);
    assert(typeof gamesHtml === 'string' && gamesHtml.length > 50, 'GamesScreen renders valid HTML on cold-start');

    // 3.3 Gaming Mode Screen Cold-Start
    const gamingHtml = GamingModeScreen.render(state);
    assert(typeof gamingHtml === 'string' && gamingHtml.length > 50, 'GamingModeScreen renders valid HTML on cold-start');
    assert(gamingHtml.includes('0 ALLOWED'), 'GamingModeScreen displays 0 ALLOWED apps on cold-start');

    // 3.4 Networks Screen Cold-Start
    const networksHtml = NetworksScreen.render(state);
    assert(typeof networksHtml === 'string' && networksHtml.length > 50, 'NetworksScreen renders valid HTML on cold-start');

    // 3.5 Adapter Center Screen Cold-Start
    const adapterHtml = AdapterCenterScreen.render(state);
    assert(typeof adapterHtml === 'string' && adapterHtml.length > 50, 'AdapterCenterScreen renders valid HTML on cold-start');

    // 3.6 Diagnostics Screen Cold-Start
    const diagHtml = DiagnosticsScreen.render(state);
    assert(typeof diagHtml === 'string' && diagHtml.length > 50, 'DiagnosticsScreen renders valid HTML on cold-start');

    // 3.7 Profiles Screen Cold-Start
    const profilesHtml = ProfilesScreen.render(state);
    assert(typeof profilesHtml === 'string' && profilesHtml.length > 50, 'ProfilesScreen renders valid HTML on cold-start');

    // 3.8 Community Screen Cold-Start
    const communityHtml = CommunityScreen.render(state);
    assert(typeof communityHtml === 'string' && communityHtml.length > 50, 'CommunityScreen renders valid HTML on cold-start');
    assert(!communityHtml.includes('INSTALLED · REMOVE'), 'CommunityScreen shows no pre-installed community profiles');

    // 3.9 History Screen Cold-Start
    const historyHtml = HistoryScreen.render(state);
    assert(typeof historyHtml === 'string' && historyHtml.length > 50, 'HistoryScreen renders valid HTML on cold-start');
    assert(historyHtml.includes('No events yet'), 'HistoryScreen displays "No events yet" empty-state');

    // 3.10 Settings Screen Cold-Start
    const settingsHtml = SettingsScreen.render(state);
    assert(typeof settingsHtml === 'string' && settingsHtml.length > 50, 'SettingsScreen renders valid HTML on cold-start');

    // 3.11 Dashboard Activity Panel Cold-Start
    const activityPanel = new MockDOMElement('div', { id: 'activityPanel' });
    rootDoc.appendChild(activityPanel);
    DashboardScreen.renderDashboardActivity(state);
    assert(activityPanel.innerHTML.includes('No recent activity'), 'Dashboard activity panel displays "No recent activity" when state.logs is empty');
  }

  // -------------------------------------------------------------
  // PHASE 4: STATE HYDRATION VIA LIVE TELEMETRY & ADAPTER DISCOVERY
  // -------------------------------------------------------------
  console.log('\n--- Phase 4: State Hydration & Live Telemetry Updates ---');
  {
    const RouteOptimizerScreen = await import('../src-ui/js/screens/routeOptimizer.js');

    // 4.1 Adapter discovery simulation
    const discoveredAdapters = [
      { id: 'eth0', name: 'Ethernet', ip_address: '192.168.1.100', link_speed_mbps: 1000 },
      { id: 'wlan0', name: 'Wi-Fi', ip_address: '192.168.1.101', link_speed_mbps: 512 }
    ];
    state.adapters = discoveredAdapters;
    assert(state.adapters.length === 2, 'state.adapters populated via simulated adapter discovery');

    // 4.2 Telemetry update helper invocation
    assert(typeof updateNetworkData === 'function', 'updateNetworkData helper is exported');
    assert(typeof state.updateNetworkData === 'function', 'state.updateNetworkData is attached to state store');

    updateNetworkData('Ethernet', { latency: 18.2, jitter: 1.4, loss: 0.0, throughput: 1000 });
    assert(state.networkData['Ethernet'] !== undefined, 'Ethernet telemetry metric hydrated into state.networkData');
    assert(state.networkData['Ethernet'].latency === 18.2, 'Ethernet latency correctly stored');
    assert(state.throughputMap['Ethernet'] === 1000, 'Ethernet throughput capacity correctly stored');

    state.updateNetworkData('Wi-Fi', { latency: 8.5, jitter: 0.7, loss: 0.0, throughput: 512 });
    assert(state.networkData['Wi-Fi'] !== undefined, 'Wi-Fi telemetry metric hydrated via state.updateNetworkData');
    assert(state.networkData['Wi-Fi'].latency === 8.5, 'Wi-Fi latency correctly stored');
    assert(state.throughputMap['Wi-Fi'] === 512, 'Wi-Fi throughput capacity correctly stored');

    // 4.3 Dynamic Route Optimizer evaluation on hydrated state
    const rankingsLatency = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'latency');
    assert(rankingsLatency.length === 2, 'calculateRouteRankings returns 2 candidates on hydrated state');
    assert(rankingsLatency[0].name === 'Wi-Fi', 'Wi-Fi is ranked #1 optimal route for latency goal (8.5 ms vs 18.2 ms)');

    const rankingsTp = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, 'throughput');
    assert(rankingsTp[0].name === 'Ethernet', 'Ethernet is ranked #1 optimal route for throughput goal (1000 Mbps vs 512 Mbps)');

    // 4.4 Verify RouteOptimizer renders active recommendation once hydrated
    const hydratedRouteHtml = RouteOptimizerScreen.render(state);
    assert(hydratedRouteHtml.includes('Wi-Fi') || hydratedRouteHtml.includes('Ethernet'), 'RouteOptimizer displays live adapter candidate in recommendation');
    assert(hydratedRouteHtml.includes('2 CONNECTIONS'), 'RouteOptimizer displays "2 CONNECTIONS" pill on hydrated state');
  }

  // -------------------------------------------------------------
  // PHASE 5: PUB/SUB REACTIVITY, LISTENERS & ERROR BOUNDARIES
  // -------------------------------------------------------------
  console.log('\n--- Phase 5: Pub/Sub Reactivity & Listener Boundaries ---');
  {
    let listenerFiredCount = 0;
    let lastProperty = null;

    const testListener = (currState, prop) => {
      listenerFiredCount++;
      lastProperty = prop;
    };

    // 5.1 Subscribe and notification
    const unsubscribe = subscribe(testListener);
    assert(typeof unsubscribe === 'function', 'subscribe() returns unsubscribe function');

    updateNetworkData('Ethernet', { latency: 15.0, jitter: 1.0, loss: 0.0 });
    assert(listenerFiredCount === 1, 'Subscriber received notification on updateNetworkData');
    assert(lastProperty === 'networkData', 'Notification payload contained "networkData" property name');

    // 5.2 Multiple concurrent subscribers
    let sub2Fired = false;
    const unsub2 = subscribe(() => { sub2Fired = true; });
    notify('test_prop');
    assert(listenerFiredCount === 2 && sub2Fired === true, 'All subscribed listeners invoked on notify()');
    unsub2();

    // 5.3 Unsubscribe verification
    unsubscribe();
    const countBefore = listenerFiredCount;
    notify('another_prop');
    assert(listenerFiredCount === countBefore, 'Unsubscribed listener is NOT called on subsequent notifications');

    // 5.4 addLog reactivity and buffer capping
    let logNotified = false;
    const logUnsub = subscribe((_, prop) => { if (prop === 'logs') logNotified = true; });
    addLog('Live telemetry stream active', 'red');
    assert(logNotified === true, 'addLog() triggers reactive notification with "logs" property');
    assert(state.logs.length === 1, 'state.logs contains 1 entry');
    assert(state.logs[0].message === 'Live telemetry stream active', 'Audit log message recorded correctly');
    assert(state.activityCount === 1, 'state.activityCount incremented to 1');
    logUnsub();

    // 5.5 Listener error boundary resilience
    const faultUnsub = subscribe(() => { throw new Error('Fault injection in listener'); });
    let healthySubFired = false;
    const healthyUnsub = subscribe(() => { healthySubFired = true; });

    notify('fault_boundary_check');
    assert(healthySubFired === true, 'Exception in throwing listener does not halt execution of healthy listeners');
    faultUnsub();
    healthyUnsub();
  }

  // -------------------------------------------------------------
  // PHASE 6: RAPID TELEMETRY BURST & STRESS MUTATION
  // -------------------------------------------------------------
  console.log('\n--- Phase 6: Rapid Telemetry Burst & Stress Testing ---');
  {
    state.networkData = {};
    // Burst 250 rapid telemetry updates
    const adapters = ['eth0', 'wlan0', 'usb0', 'mesh0', 'wg0'];
    for (let i = 0; i < 250; i++) {
      const ad = adapters[i % adapters.length];
      updateNetworkData(ad, { latency: 10 + (i % 20), jitter: 1.0, loss: 0.0, throughput: 100 + i });
    }
    assert(Object.keys(state.networkData).length === 5, 'Rapid telemetry burst accurately tracked 5 distinct interfaces');

    // Rapid audit log burst clamping at 200 items
    for (let i = 0; i < 300; i++) {
      addLog(`Stress log item ${i}`);
    }
    assert(state.logs.length === 200, 'state.logs strictly clamped at capacity limit of 200 items');
    assert(state.logs[0].message === 'Stress log item 299', 'state.logs preserves strict unshift FIFO ordering');
  }

  console.log('\n====================================================');
  console.log(`SUMMARY: ${passed} assertions passed, ${failed} failed.`);
  console.log('====================================================');
}

runTestSuite().catch(err => {
  console.error('Test Suite Failed:', err);
  process.exit(1);
});
