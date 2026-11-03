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
  network: 'Wi-Fi',
  optimizerGoal: 'latency', // 'latency' | 'balanced' | 'throughput' | 'stability'
  routeDecision: null,
  timeout: 15,
  profile: 'Competitive',
  activityCount: 2,

  // Network & Telemetry Buffers
  adapters: [],
  networkData: {
    'Wi-Fi': { latency: 9.2, jitter: 1.1, loss: 0 },
    'Ethernet': { latency: 21.0, jitter: 2.4, loss: 0 },
    'USB tethering': { latency: 28.0, jitter: 4.8, loss: 0 }
  },
  throughputMap: {
    'Wi-Fi': 512,
    'Ethernet': 1000,
    'USB tethering': 312
  },

  // Firewall & Allowlist
  allowedApps: ['Selected game', 'Game launcher', 'Voice chat'],
  appRoutes: {
    'Game launcher': 'Wi-Fi',
    'Voice chat': 'Auto',
    'Browser': 'Wi-Fi',
    'Download client': 'USB tethering'
  },

  // Hardware Tuning
  adapterSettings: {
    transmit: 'Highest',
    powerSaving: 'Maximum Performance',
    band: '5 GHz',
    roaming: 'Medium',
    channelWidth: 'Auto',
    wirelessMode: 'Auto'
  },
  pendingAdapterSettings: {},

  // User Settings
  settings: {
    autoDetect: true,
    localAI: true,
    startup: false,
    adaptiveProbes: true,
    anonymize: true,
    notifications: true
  },

  // Dynamic Lists & Audit Logs
  customGames: [],
  communityInstalled: ['VALORANT Low-Latency'],
  lastDiag: null,
  logs: [
    { message: 'Network check completed — Wi-Fi is the current best route.', time: 'Just now', kind: 'red' },
    { message: 'Gaming profile is ready. Waiting for a game selection.', time: 'Earlier', kind: '' }
  ]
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
