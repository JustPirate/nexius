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

  // Hardware Tuning
  adapterProperties: [],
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
