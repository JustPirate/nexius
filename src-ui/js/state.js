/**
 * Reactive Application State Store for Nexus Net
 */

export const state = {
  // Navigation & Session
  currentPage: 'Dashboard',
  game: '',
  session: false,
  lockdown: false,
  auto: true,
  network: '',
  optimizerGoal: 'latency', // 'latency' | 'balanced' | 'throughput' | 'stability'
  routeDecision: null,
  timeout: 15,
  profile: 'Competitive',
  activityCount: 0,

  // Network & Telemetry Buffers
  adapters: [],
  networkData: {},
  throughputMap: {},
  perAdapterBuffers: {},

  // Firewall & Allowlist
  allowedApps: ['Selected game', 'Game launcher', 'Voice chat'],
  blockedAppCount: 0,
  appRoutes: [],
  discoveredSockets: [],

  // Privilege Status & Operating Mode
  privilegeStatus: {
    is_elevated: false,
    mode: 'Recommendation & Telemetry Mode',
    platform: 'linux',
    polkit_available: true,
    uac_available: false,
    message: 'Operating in unprivileged telemetry and recommendation mode.',
    badge_label: 'Recommendation & Telemetry Mode',
    badge_css_class: 'badge-unprivileged-telemetry'
  },

  // Hardware Tuning
  adapterProperties: [],
  adapterSettings: {},
  pendingAdapterSettings: {},

  // User Settings (strictly backend-wired toggles)
  settings: {
    autoDetect: true,
    adaptiveProbes: true,
    notifications: true
  },

  // Dynamic Lists & Audit Logs
  customGames: [],
  detectedProcesses: [],
  savedProfiles: [],
  selectedProfileDetails: null,
  communityInstalled: [],
  lastDiag: null,
  logs: []
};

const listeners = new Set();

export function subscribe(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function notify(property) {
  listeners.forEach(fn => {
    try {
      fn(state, property);
    } catch (err) {
      console.error('[State Listener Error]', err);
    }
  });
}

export function updateNetworkData(adapter, metrics) {
  if (!adapter || !metrics) return;
  state.networkData[adapter] = {
    latency: metrics.latency ?? metrics.latency_ms ?? 0,
    jitter: metrics.jitter ?? metrics.jitter_ms ?? 0,
    loss: metrics.loss ?? metrics.packet_loss_pct ?? 0
  };
  if (metrics.throughput != null || metrics.throughput_mbps != null) {
    state.throughputMap[adapter] = metrics.throughput ?? metrics.throughput_mbps;
  }
  notify('networkData');
}

state.updateNetworkData = updateNetworkData;

export function addLog(message, kind = '') {
  const now = new Date();
  const time = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  state.logs.unshift({ message, time, kind });
  if (state.logs.length > 200) state.logs.length = 200;
  state.activityCount++;
  notify('logs');
}

export function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, c => ({
    '&': '&amp;',
    '<': '&lt;',
    '>': '&gt;',
    '"': '&quot;',
    "'": '&#39;'
  }[c]));
}

export function formatMetric(val, decimals = 1) {
  if (val === null || val === undefined || val === '--') return '--';
  const num = Number(val);
  if (isNaN(num)) return String(val);
  return num.toFixed(decimals);
}

export function setPrivilegeStatus(status) {
  if (!status) return;
  state.privilegeStatus = status;
  notify('privilegeStatus');
}

export function setAppRoute(appName, targetAdapter, block = false) {
  if (!appName) return;
  const isBlock = block || targetAdapter === 'No Internet';
  if (Array.isArray(state.appRoutes)) {
    const idx = state.appRoutes.findIndex(r => r.app_name === appName);
    const rule = {
      app_name: appName,
      target_adapter: isBlock ? 'No Internet' : targetAdapter,
      block: isBlock,
      updated_at: Date.now()
    };
    if (idx >= 0) {
      state.appRoutes[idx] = rule;
    } else {
      state.appRoutes.push(rule);
    }
  } else {
    if (!state.appRoutes) state.appRoutes = {};
    state.appRoutes[appName] = isBlock ? 'No Internet' : targetAdapter;
  }
  notify('appRoutes');
}

state.setPrivilegeStatus = setPrivilegeStatus;
state.setAppRoute = setAppRoute;


