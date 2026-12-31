/**
 * Application Lifecycle Entrypoint & Navigation Router
 */

import { state, addLog, esc } from './state.js';
import { invoke, listen, initWindowControls } from './ipc.js';
import { updateLivePerformanceChart, generateSparklinePath, RollingBuffer } from './chart.js';

import * as DashboardScreen from './screens/dashboard.js';
import * as GamesScreen from './screens/games.js';
import * as GamingModeScreen from './screens/gamingMode.js';
import * as NetworksScreen from './screens/networks.js';
import * as RouteOptimizerScreen from './screens/routeOptimizer.js';
import * as AdapterCenterScreen from './screens/adapterCenter.js';
import * as DiagnosticsScreen from './screens/diagnostics.js';
import * as ProfilesScreen from './screens/profiles.js';
import * as CommunityScreen from './screens/community.js';
import * as HistoryScreen from './screens/history.js';
import * as SettingsScreen from './screens/settings.js';

const screens = {
  'Dashboard': DashboardScreen,
  'Games': GamesScreen,
  'Gaming Mode': GamingModeScreen,
  'Networks': NetworksScreen,
  'Route Optimizer': RouteOptimizerScreen,
  'Adapter Center': AdapterCenterScreen,
  'Diagnostics': DiagnosticsScreen,
  'Profiles': ProfilesScreen,
  'Community': CommunityScreen,
  'History': HistoryScreen,
  'Settings': SettingsScreen
};

let toastTimer;
let heartbeatTimer = null;

function formatError(err) {
  if (!err) return 'Unknown backend error';
  if (typeof err === 'string') return err;
  return err.message || String(err);
}

function getAdapterBuffer(adapterName) {
  if (!adapterName) return null;
  if (!state.perAdapterBuffers[adapterName]) {
    state.perAdapterBuffers[adapterName] = new RollingBuffer(30);
  }
  return state.perAdapterBuffers[adapterName];
}

function getLockdownAllowlist() {
  const list = Array.isArray(state.allowedApps) ? state.allowedApps : [];
  return list.map(entry => (entry === 'Selected game' && state.game ? state.game : entry));
}

function startHeartbeat() {
  if (heartbeatTimer) return;
  heartbeatTimer = setInterval(() => {
    invoke('pulse_heartbeat').catch(err => {
      console.warn('Watchdog heartbeat pulse failed:', err);
    });
  }, 5000);
}

function stopHeartbeat() {
  if (heartbeatTimer) {
    clearInterval(heartbeatTimer);
    heartbeatTimer = null;
  }
}

function buildAppConfig() {
  return {
    profile: state.profile,
    optimizer_goal: state.optimizerGoal,
    auto_route: Boolean(state.auto),
    preferred_network: state.network || '',
    timeout_minutes: Number(state.timeout) || 0,
    custom_games: Array.isArray(state.customGames) ? [...state.customGames] : [],
    allowed_apps: Array.isArray(state.allowedApps) ? [...state.allowedApps] : [],
    settings: {
      autoDetect: Boolean(state.settings?.autoDetect),
      adaptiveProbes: Boolean(state.settings?.adaptiveProbes),
      notifications: Boolean(state.settings?.notifications)
    }
  };
}

const VALID_PROFILES = ['Competitive', 'Balanced', 'Download', 'Custom'];

function resolveProfileName(value) {
  if (typeof value !== 'string') return 'Competitive';
  const trimmed = value.trim();
  const exact = VALID_PROFILES.find(p => p === trimmed);
  if (exact) return exact;
  const ci = VALID_PROFILES.find(p => p.toLowerCase() === trimmed.toLowerCase());
  return ci || 'Competitive';
}

function updateSelectedNetwork(nextName) {
  const normalized = nextName || '';
  if (state.network !== normalized) {
    state.adapterProperties = [];
    state.pendingAdapterSettings = {};
  }
  state.network = normalized;
}

async function saveAppConfig() {
  try {
    await invoke('save_app_config', { config: buildAppConfig() });
    return true;
  } catch (err) {
    console.warn('Failed to persist app config:', err);
    toast(`Failed to save configuration: ${formatError(err)}`);
    return false;
  }
}

function parseMetricNumber(value) {
  if (value === null || value === undefined || value === '') return null;
  const num = Number(value);
  return Number.isFinite(num) ? num : null;
}

function applyMetricsSnapshot(metrics) {
  if (!metrics || typeof metrics !== 'object') return;
  Object.entries(metrics).forEach(([adapterName, v]) => {
    if (!v || typeof v !== 'object') return;
    const latency = (v.latency_ms !== null && v.latency_ms !== undefined && v.latency_ms !== '' && Number.isFinite(Number(v.latency_ms)))
      ? Number(v.latency_ms)
      : null;
    const jitter = (v.jitter_ms !== null && v.jitter_ms !== undefined && v.jitter_ms !== '' && Number.isFinite(Number(v.jitter_ms)))
      ? Number(v.jitter_ms)
      : null;
    const loss = (v.packet_loss_pct !== null && v.packet_loss_pct !== undefined && v.packet_loss_pct !== '' && Number.isFinite(Number(v.packet_loss_pct)))
      ? Number(v.packet_loss_pct)
      : null;
    const rxRate = parseMetricNumber(v.bytes_rx_sec);
    const txRate = parseMetricNumber(v.bytes_tx_sec);
    const throughput = parseMetricNumber(v.throughput_mbps);
    state.networkData[adapterName] = {
      latency,
      jitter,
      loss,
      bytes_rx_sec: rxRate ?? 0,
      bytes_tx_sec: txRate ?? 0
    };
    if (throughput !== null) {
      state.throughputMap[adapterName] = throughput;
    }
    if (latency !== null) {
      const buf = getAdapterBuffer(adapterName);
      if (buf) buf.push(latency);
    }
  });
}

function applyAdapterList(adapters) {
  state.adapters = Array.isArray(adapters) ? adapters : [];
  state.adapters.forEach(a => {
    if (Number.isFinite(a.link_speed_mbps) && !state.throughputMap[a.name]) {
      state.throughputMap[a.name] = a.link_speed_mbps;
    }
  });
  const stillExists = state.adapters.some(a => a.name === state.network);
  if (!stillExists) {
    const preferred = state.adapters.find(a => a.is_default)
      || state.adapters.find(a => a.is_up)
      || state.adapters[0];
    updateSelectedNetwork(preferred ? preferred.name : '');
  }
}

export function toast(message) {
  const t = document.getElementById('toast');
  if (!t) return;
  t.textContent = message;
  t.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove('show'), 3100);
}

export function setDialog(id, show = true) {
  const d = document.getElementById(id);
  if (!d) return;
  if (show) {
    if (!d.open) d.showModal();
  } else if (d.open) {
    d.close();
  }
}

export function showScreen(screenName) {
  state.currentPage = screenName;

  // 1. Update navigation items
  document.querySelectorAll('.nav-item').forEach(n => {
    const active = n.dataset.screen === screenName;
    n.classList.toggle('active', active);
    n.removeAttribute('aria-current');
    if (active) n.setAttribute('aria-current', 'page');
  });

  // 2. Update breadcrumbs & title
  const crumb = document.getElementById('currentCrumb');
  if (crumb) crumb.textContent = screenName;
  document.title = `Nexus Net — ${screenName}`;

  // 3. Render appropriate screen container
  const isDash = screenName === 'Dashboard';
  const dashEl = document.getElementById('dashboardScreen');
  const pageHost = document.getElementById('pageHost');

  if (isDash) {
    if (dashEl) dashEl.style.display = '';
    if (pageHost) pageHost.hidden = true;
    DashboardScreen.updateDashboard(state);
  } else {
    if (dashEl) dashEl.style.display = 'none';
    if (pageHost) {
      pageHost.hidden = false;
      const renderer = screens[screenName];
      pageHost.innerHTML = renderer && typeof renderer.render === 'function'
        ? renderer.render(state)
        : '<div class="empty-state">Page unavailable.</div>';
    }
  }

  window.scrollTo({ top: 0, behavior: 'smooth' });
}

export async function setNetwork(name, manual = false) {
  if (!name) return false;
  if (manual) {
    try {
      await invoke('apply_preferred_route', { adapter_name: name, manual_override: true });
    } catch (e) {
      toast(`Failed to apply preferred route for ${name}: ${formatError(e)}`);
      DashboardScreen.updateDashboard(state);
      return false;
    }
    updateSelectedNetwork(name);
    state.auto = false;
    addLog(`Preferred route changed to ${name}.`, 'red');
    if (await saveAppConfig()) {
      toast(`${name} selected as preferred route.`);
    }
  } else {
    updateSelectedNetwork(name);
  }
  DashboardScreen.updateDashboard(state);
  return true;
}

let editingAllowlist = false;

function syncGameSelectOptions() {
  const gameSelect = document.getElementById('gameSelect');
  if (!gameSelect) return;
  const current = gameSelect.value || state.game || '';
  const allGames = [...GamesScreen.defaultGames.map(g => g.name), ...(state.customGames || [])];
  gameSelect.innerHTML = [
    '<option value="">Select a game…</option>',
    ...allGames.map(g => `<option value="${esc(g)}">${esc(g)}</option>`)
  ].join('');
  if (current && allGames.includes(current)) {
    gameSelect.value = current;
  }
}

function renderCustomModalAllowlist() {
  const container = document.getElementById('customAllowlistItems');
  if (!container) return;
  const std = new Set(['Selected game', 'Game launcher', 'Voice chat', 'Anti-cheat / helper']);
  const extras = (state.allowedApps || []).filter(app => !std.has(app));
  container.innerHTML = extras.map(app => `
    <label class="app-option">
      <input type="checkbox" checked data-app="${esc(app)}">
      <span>${esc(app)}</span>
      <small>Custom executable</small>
    </label>
  `).join('');
}

function resetSessionModalState() {
  editingAllowlist = false;
  const gameSelect = document.getElementById('gameSelect');
  const confirmBtn = document.getElementById('confirmSessionBtn');
  const sessionAck = document.getElementById('sessionAcknowledge');
  const headTitle = document.querySelector('#sessionModal .modal-head h2');
  const headDesc = document.querySelector('#sessionModal .modal-head p');

  syncGameSelectOptions();
  if (gameSelect) {
    gameSelect.disabled = false;
    gameSelect.value = state.game || '';
  }
  if (confirmBtn) {
    confirmBtn.textContent = 'START SESSION';
    confirmBtn.disabled = !(gameSelect && gameSelect.value && sessionAck && sessionAck.checked);
  }
  if (sessionAck) sessionAck.checked = false;
  if (headTitle) headTitle.textContent = 'Start gaming session';
  if (headDesc) headDesc.textContent = 'Choose a game and review which apps need network access.';
}

function openSessionModal() {
  if (state.session) {
    setDialog('endModal', true);
    return;
  }
  editingAllowlist = false;
  const gameSelect = document.getElementById('gameSelect');
  const confirmBtn = document.getElementById('confirmSessionBtn');
  const sessionAck = document.getElementById('sessionAcknowledge');
  const headTitle = document.querySelector('#sessionModal .modal-head h2');
  const headDesc = document.querySelector('#sessionModal .modal-head p');

  syncGameSelectOptions();
  renderCustomModalAllowlist();
  if (gameSelect) {
    gameSelect.disabled = false;
    gameSelect.value = state.game || '';
  }
  if (confirmBtn) {
    confirmBtn.textContent = 'START SESSION';
    confirmBtn.disabled = true;
  }
  if (sessionAck) sessionAck.checked = false;
  if (headTitle) headTitle.textContent = 'Start gaming session';
  if (headDesc) headDesc.textContent = 'Choose a game and review which apps need network access.';

  document.querySelectorAll('#allowlist input').forEach(c => {
    const label = c.dataset.app || c.closest('label')?.querySelector('span')?.textContent;
    if (!label) return;
    c.checked = state.allowedApps.includes(label) || label === 'Selected game';
    c.disabled = label === 'Selected game';
  });

  setDialog('sessionModal', true);
}

function initEventBindings() {
  // Navigation sidebar
  document.querySelectorAll('.nav-item').forEach(btn => {
    btn.addEventListener('click', () => {
      const target = btn.dataset.screen;
      showScreen(target);
      if (target === 'Adapter Center' && state.network && !state.adapterProperties.length) {
        const requestedAdapter = state.network;
        invoke('get_adapter_properties', { adapter_name: requestedAdapter })
          .then(props => {
            if (state.network !== requestedAdapter) return;
            state.adapterProperties = Array.isArray(props) ? props : [];
            state.pendingAdapterSettings = {};
            if (state.currentPage === 'Adapter Center') showScreen('Adapter Center');
          })
          .catch(err => {
            console.warn(`Failed to preload adapter properties for ${requestedAdapter}:`, err);
          });
      }
    });
  });

  // Hero & Dashboard Session Buttons
  const sessionBtn = document.getElementById('sessionBtn');
  const selectGameBtn = document.getElementById('selectGameBtn');
  if (sessionBtn) sessionBtn.addEventListener('click', openSessionModal);
  if (selectGameBtn) {
    selectGameBtn.addEventListener('click', () => {
      if (state.session) {
        toast(`Current game: ${state.game}`);
      } else {
        openSessionModal();
      }
    });
  }

  // Session Modal Controls
  const gameSelect = document.getElementById('gameSelect');
  const sessionAck = document.getElementById('sessionAcknowledge');
  const confirmSessionBtn = document.getElementById('confirmSessionBtn');
  const confirmEndBtn = document.getElementById('confirmEndBtn');
  const addModalExecBtn = document.getElementById('addModalExecBtn');
  const customModalExecInput = document.getElementById('customModalExecInput');

  if (addModalExecBtn && customModalExecInput) {
    addModalExecBtn.addEventListener('click', async () => {
      const val = customModalExecInput.value.trim();
      if (!val) return;
      if (state.allowedApps.includes(val)) {
        customModalExecInput.value = '';
        toast(`${val} is already in session allowlist.`);
        return;
      }
      const prevAllowedApps = [...state.allowedApps];
      const prevInputValue = customModalExecInput.value;
      state.allowedApps.push(val);
      const saved = await saveAppConfig();
      if (!saved) {
        state.allowedApps = prevAllowedApps;
        customModalExecInput.value = prevInputValue;
        renderCustomModalAllowlist();
        return;
      }
      customModalExecInput.value = '';
      renderCustomModalAllowlist();
      toast(`Added ${val} to session allowlist.`);
    });
  }

  if (gameSelect && sessionAck && confirmSessionBtn) {
    const updateSessionBtnState = () => {
      confirmSessionBtn.disabled = !(gameSelect.value && sessionAck.checked);
    };
    gameSelect.addEventListener('change', updateSessionBtnState);
    sessionAck.addEventListener('change', updateSessionBtnState);

    confirmSessionBtn.addEventListener('click', async () => {
      const selected = [];
      document.querySelectorAll('#allowlist input:checked').forEach(c => {
        const label = c.dataset.app || c.closest('label')?.querySelector('span')?.textContent;
        if (label) selected.push(label);
      });
      if (!selected.includes('Selected game')) selected.unshift('Selected game');

      if (editingAllowlist) {
        const prevAllowedApps = [...state.allowedApps];
        state.allowedApps = selected;
        const saved = await saveAppConfig();
        if (!saved) {
          state.allowedApps = prevAllowedApps;
          return;
        }
        editingAllowlist = false;
        setDialog('sessionModal', false);
        gameSelect.disabled = false;
        confirmSessionBtn.textContent = 'START SESSION';
        DashboardScreen.updateDashboard(state);
        addLog(`Allowlist updated for ${state.game}; ${state.allowedApps.length} entries allowed.`, 'red');
        toast('Allowlist updated.');
        return;
      }

      const prevGame = state.game;
      const prevAllowedApps = [...state.allowedApps];
      const prevSession = state.session;
      const prevLockdown = state.lockdown;
      state.game = gameSelect.value;
      state.allowedApps = selected;
      const saved = await saveAppConfig();
      if (!saved) {
        state.game = prevGame;
        state.allowedApps = prevAllowedApps;
        state.session = prevSession;
        state.lockdown = prevLockdown;
        return;
      }
      state.session = true;
      state.lockdown = false;
      setDialog('sessionModal', false);
      DashboardScreen.updateDashboard(state);
      addLog(`Gaming session prepared for ${state.game}.`, 'red');
      toast(`${state.game} session ready. Review network and lockdown controls.`);
    });
  }

  if (confirmEndBtn) {
    confirmEndBtn.addEventListener('click', async () => {
      if (state.lockdown) {
        try {
          await invoke('set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] });
        } catch (e) {
          toast(`Failed to disarm lockdown: ${formatError(e)}`);
          return;
        }
      }
      stopHeartbeat();
      state.session = false;
      state.lockdown = false;
      state.blockedAppCount = 0;
      setDialog('endModal', false);
      DashboardScreen.updateDashboard(state);
      addLog('Gaming session ended. Firewall rules normalized.');
      toast('Session ended. Lockdown is off.');
    });
  }

  // Lockdown switch
  const lockSwitch = document.getElementById('lockSwitch');
  const lockAck = document.getElementById('lockAcknowledge');
  const confirmLockBtn = document.getElementById('confirmLockBtn');

  if (lockSwitch) {
    lockSwitch.addEventListener('change', async e => {
      if (!state.session) {
        e.target.checked = false;
        toast('Start a gaming session before enabling lockdown.');
        return;
      }
      if (e.target.checked) {
        if (lockAck) lockAck.checked = false;
        if (confirmLockBtn) confirmLockBtn.disabled = true;
        setDialog('lockModal', true);
      } else {
        try {
          await invoke('set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] });
        } catch (err) {
          e.target.checked = state.lockdown;
          toast(`Failed to disable Gaming Lockdown: ${formatError(err)}`);
          return;
        }
        stopHeartbeat();
        state.lockdown = false;
        state.blockedAppCount = 0;
        DashboardScreen.updateDashboard(state);
        addLog('Gaming Lockdown disabled.');
        toast('Gaming Lockdown disabled.');
      }
    });
  }

  if (lockAck && confirmLockBtn) {
    lockAck.addEventListener('change', e => {
      confirmLockBtn.disabled = !e.target.checked;
    });

    confirmLockBtn.addEventListener('click', async () => {
      let res;
      try {
        res = await invoke('set_gaming_lockdown', {
          enabled: true,
          timeout_minutes: state.timeout,
          allowed_executables: getLockdownAllowlist()
        });
      } catch (e) {
        if (lockSwitch) lockSwitch.checked = state.lockdown;
        setDialog('lockModal', false);
        toast(`Gaming Lockdown failed: ${formatError(e)}`);
        return;
      }

      state.lockdown = Boolean(res?.active ?? true);
      state.blockedAppCount = Number(res?.blocked_app_count_estimate ?? 0);
      if (state.lockdown) startHeartbeat();
      setDialog('lockModal', false);
      DashboardScreen.updateDashboard(state);
      addLog(`Gaming Lockdown enabled for ${state.game}; ${state.allowedApps.length} entries allowed.`, 'red');
      toast('Lockdown enabled.');
      if (state.currentPage === 'Gaming Mode') showScreen('Gaming Mode');
    });
  }

  // Manage allowlist button
  const manageAllowlistBtn = document.getElementById('manageAllowlistBtn');
  if (manageAllowlistBtn) {
    manageAllowlistBtn.addEventListener('click', () => {
      if (!state.session) {
        toast('Start a gaming session to review its proposed allowlist.');
        openSessionModal();
        return;
      }
      editingAllowlist = true;
      const headTitle = document.querySelector('#sessionModal .modal-head h2');
      const headDesc = document.querySelector('#sessionModal .modal-head p');
      if (headTitle) headTitle.textContent = 'Review allowed apps';
      if (headDesc) headDesc.textContent = 'Update which applications may use the network during this session.';
      syncGameSelectOptions();
      renderCustomModalAllowlist();
      if (gameSelect) {
        gameSelect.value = state.game;
        gameSelect.disabled = true;
      }
      if (sessionAck) sessionAck.checked = true;
      document.querySelectorAll('#allowlist input').forEach(c => {
        const label = c.dataset.app || c.closest('label')?.querySelector('span')?.textContent;
        if (!label) return;
        c.checked = state.allowedApps.includes(label);
        c.disabled = label === 'Selected game';
      });
      if (confirmSessionBtn) {
        confirmSessionBtn.textContent = 'SAVE ALLOWLIST';
        confirmSessionBtn.disabled = false;
      }
      setDialog('sessionModal', true);
    });
  }

  async function toggleAutoRouting() {
    const nextAuto = !state.auto;
    try {
      await invoke('set_auto_routing', { enabled: nextAuto });
    } catch (err) {
      toast(`Failed to update auto routing: ${formatError(err)}`);
      DashboardScreen.updateDashboard(state);
      return false;
    }

    state.auto = nextAuto;
    if (state.auto) {
      try {
        const res = await invoke('evaluate_optimal_route', { goal: state.optimizerGoal, target_game: state.game || null });
        if (res && res.recommended_adapter) {
          state.routeDecision = {
            ...res,
            network: res.recommended_adapter,
            goal: state.optimizerGoal,
            time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
          };
          if (res.should_switch && res.recommended_adapter !== state.network) {
            try {
              await invoke('apply_preferred_route', { adapter_name: res.recommended_adapter, manual_override: false });
              updateSelectedNetwork(res.recommended_adapter);
            } catch (applyErr) {
              toast(`Auto route evaluated ${res.recommended_adapter}, but route switch failed: ${formatError(applyErr)}`);
            }
          } else if (!state.network) {
            updateSelectedNetwork(res.recommended_adapter);
          }
          addLog(`Auto route enabled; ${res.recommended_adapter} optimal for ${state.optimizerGoal}.`, 'red');
          toast(`Auto route on: ${res.recommended_adapter} recommended.`);
        }
      } catch (err) {
        addLog('Auto route enabled.');
        toast(`Auto route on, but route evaluation failed: ${formatError(err)}`);
      }
    } else {
      addLog('Auto route disabled; manual routing active.');
      toast('Auto route off.');
    }
    await saveAppConfig();
    DashboardScreen.updateDashboard(state);
    return true;
  }

  // Auto Route Toggle on Dashboard
  const autoRouteBtn = document.getElementById('autoRouteBtn');
  if (autoRouteBtn) {
    autoRouteBtn.addEventListener('click', async () => {
      await toggleAutoRouting();
    });
  }

  // Clear Activity Log
  const clearActivityBtn = document.getElementById('clearActivityBtn');
  if (clearActivityBtn) {
    clearActivityBtn.addEventListener('click', () => {
      state.logs = [];
      DashboardScreen.renderDashboardActivity(state);
      toast('Activity log cleared.');
    });
  }

  // Help button in topbar
  const helpBtn = document.getElementById('helpBtn');
  if (helpBtn) {
    helpBtn.addEventListener('click', () => {
      toast('Nexus Net: Multi-interface network optimization & gaming traffic isolation.');
    });
  }

  // Modal close buttons
  document.querySelectorAll('.close-modal').forEach(b => {
    b.addEventListener('click', () => {
      const modalId = b.dataset.close;
      setDialog(modalId, false);
      if (modalId === 'sessionModal') {
        resetSessionModalState();
      }
      if (lockSwitch && !state.lockdown) lockSwitch.checked = false;
    });
  });

  // Modal backdrop click dismissal & native dialog close handler
  ['sessionModal', 'lockModal', 'endModal'].forEach(id => {
    const dialog = document.getElementById(id);
    if (dialog) {
      dialog.addEventListener('click', e => {
        if (e.target === e.currentTarget) {
          setDialog(id, false);
          if (id === 'sessionModal') resetSessionModalState();
          if (lockSwitch && !state.lockdown) lockSwitch.checked = false;
        }
      });
      dialog.addEventListener('close', () => {
        if (id === 'sessionModal') resetSessionModalState();
        if (lockSwitch && !state.lockdown) lockSwitch.checked = false;
      });
    }
  });

  // Topbar search shortcut
  const searchInput = document.getElementById('searchInput');
  if (searchInput) {
    searchInput.addEventListener('keydown', e => {
      if (e.key === 'Enter') {
        const q = e.target.value.toLowerCase().trim();
        if (!q) return;
        const map = [
          ['route', 'Route Optimizer'],
          ['lockdown', 'Gaming Mode'],
          ['game', 'Games'],
          ['network', 'Networks'],
          ['wifi', 'Networks'],
          ['adapter', 'Adapter Center'],
          ['diagnostic', 'Diagnostics'],
          ['profile', 'Profiles'],
          ['history', 'History'],
          ['community', 'Community'],
          ['setting', 'Settings']
        ];
        const match = map.find(x => q.includes(x[0]));
        const target = match ? match[1] : 'Settings';
        showScreen(target);
        toast(`Navigated to ${target}.`);
      }
    });
  }

  document.addEventListener('keydown', e => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      if (searchInput) searchInput.focus();
    }
  });

  // Global [data-action] Event Delegation (covers both #dashboardScreen and #pageHost)
  document.body.addEventListener('click', async e => {
    const b = e.target.closest('[data-action]');
    if (!b) return;
    const action = b.dataset.action;

    switch (action) {
      case 'dashboard-select-network':
        await setNetwork(b.dataset.network, true);
        break;

      case 'add-game': {
        const input = document.getElementById('customGameInput');
        const clean = input ? input.value.trim() : '';
        if (!clean) {
          if (input) input.focus();
          toast('Enter a game title or executable name.');
          break;
        }
        const exists = [...GamesScreen.defaultGames.map(g => g.name), ...state.customGames]
          .some(x => x.toLowerCase() === clean.toLowerCase());
        if (!exists) {
          const prevCustomGames = [...state.customGames];
          state.customGames.push(clean);
          const saved = await saveAppConfig();
          if (!saved) {
            state.customGames = prevCustomGames;
            break;
          }
          addLog(`Added custom game profile: ${clean}.`, 'red');
          showScreen('Games');
          toast(`${clean} added to library.`);
        } else {
          toast('That game is already in library.');
        }
        break;
      }

      case 'remove-custom-game': {
        const target = b.dataset.game;
        const prevCustomGames = [...state.customGames];
        state.customGames = state.customGames.filter(x => x !== target);
        const saved = await saveAppConfig();
        if (!saved) {
          state.customGames = prevCustomGames;
          showScreen('Games');
          break;
        }
        addLog(`Removed custom game: ${target}.`);
        showScreen('Games');
        toast(`${target} removed.`);
        break;
      }

      case 'scan-processes': {
        try {
          const procs = await invoke('scan_running_processes');
          state.detectedProcesses = Array.isArray(procs) ? procs : [];
          addLog(`Process scan completed: ${state.detectedProcesses.length} processes inspected.`);
          toast(`Scanned ${state.detectedProcesses.length} running processes.`);
          showScreen('Games');
        } catch (err) {
          toast(`Process scan failed: ${formatError(err)}`);
        }
        break;
      }

      case 'play-game': {
        const game = b.dataset.game;
        state.game = game;
        showScreen('Dashboard');
        openSessionModal();
        toast(`Selected ${game} for gaming session.`);
        break;
      }

      case 'game-profile': {
        const prevGame = state.game;
        const prevProfile = state.profile;
        state.game = b.dataset.game;
        state.profile = resolveProfileName(b.dataset.profile || 'Competitive');
        const saved = await saveAppConfig();
        if (!saved) {
          state.game = prevGame;
          state.profile = prevProfile;
          break;
        }
        addLog(`Loaded ${state.profile} profile for ${state.game}.`, 'red');
        showScreen('Gaming Mode');
        toast(`Profile loaded for ${state.game}.`);
        break;
      }

      case 'goto-page':
        showScreen(b.dataset.page);
        break;

      case 'start-session':
        showScreen('Dashboard');
        openSessionModal();
        break;

      case 'add-allow-exec': {
        const input = document.getElementById('customAllowExecInput');
        const execName = input ? input.value.trim() : '';
        if (!execName) {
          if (input) input.focus();
          toast('Enter an executable name or path.');
          break;
        }
        if (!state.allowedApps.includes(execName)) {
          const prevAllowedApps = [...state.allowedApps];
          state.allowedApps.push(execName);
          const saved = await saveAppConfig();
          if (!saved) {
            state.allowedApps = prevAllowedApps;
            break;
          }
          addLog(`Added ${execName} to allowlist.`);
          toast(`Added ${execName} to allowlist.`);
          showScreen('Gaming Mode');
        } else {
          toast(`${execName} is already on the allowlist.`);
        }
        break;
      }

      case 'remove-allow-exec': {
        const execName = b.dataset.exec;
        const prevAllowedApps = [...state.allowedApps];
        state.allowedApps = state.allowedApps.filter(x => x !== execName);
        const saved = await saveAppConfig();
        if (!saved) {
          state.allowedApps = prevAllowedApps;
          showScreen('Gaming Mode');
          break;
        }
        addLog(`Removed ${execName} from allowlist.`);
        showScreen('Gaming Mode');
        toast(`Removed ${execName}.`);
        break;
      }

      case 'toggle-lockdown-page':
        if (!state.session) {
          toast('Start a gaming session before enabling lockdown.');
          showScreen('Dashboard');
          openSessionModal();
          break;
        }
        if (state.lockdown) {
          try {
            await invoke('set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] });
          } catch (err) {
            toast(`Failed to disable Gaming Lockdown: ${formatError(err)}`);
            break;
          }
          stopHeartbeat();
          state.lockdown = false;
          state.blockedAppCount = 0;
          DashboardScreen.updateDashboard(state);
          addLog('Gaming Lockdown disabled.');
          toast('Lockdown disabled.');
          showScreen('Gaming Mode');
        } else if (lockSwitch) {
          lockSwitch.checked = true;
          lockSwitch.dispatchEvent(new Event('change'));
        }
        break;

      case 'emergency-unlock':
        try {
          await invoke('emergency_unlock');
        } catch (err) {
          toast(`Emergency unlock failed: ${formatError(err)}`);
          break;
        }
        stopHeartbeat();
        state.lockdown = false;
        state.blockedAppCount = 0;
        if (lockSwitch) lockSwitch.checked = false;
        DashboardScreen.updateDashboard(state);
        addLog('Emergency unlock executed: all firewall rules flushed, metrics normalized.', 'red');
        toast('Emergency unlock completed.');
        if (state.currentPage === 'Gaming Mode') showScreen('Gaming Mode');
        break;

      case 'page-select-network': {
        const ok = await setNetwork(b.dataset.network, true);
        if (ok) showScreen('Networks');
        break;
      }

      case 'toggle-auto-route':
        await toggleAutoRouting();
        if (state.currentPage === 'Networks') showScreen('Networks');
        break;

      case 'run-route-optimization': {
        try {
          const res = await invoke('evaluate_optimal_route', { goal: state.optimizerGoal, target_game: state.game || null });
          if (res && res.recommended_adapter) {
            state.routeDecision = {
              ...res,
              network: res.recommended_adapter,
              goal: state.optimizerGoal,
              time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
            };
            if (state.auto && res.should_switch && res.recommended_adapter !== state.network) {
              try {
                await invoke('apply_preferred_route', { adapter_name: res.recommended_adapter, manual_override: false });
                updateSelectedNetwork(res.recommended_adapter);
                addLog(`Route optimizer selected ${res.recommended_adapter}: ${res.explanation}`, 'red');
                toast(`Recommended route applied: ${res.recommended_adapter}`);
              } catch (applyErr) {
                addLog(`Route optimizer recommended ${res.recommended_adapter}, but route apply failed: ${formatError(applyErr)}`, 'red');
                toast(`Recommended ${res.recommended_adapter}, but applying route failed: ${formatError(applyErr)}`);
              }
            } else {
              if (!state.network) updateSelectedNetwork(res.recommended_adapter);
              addLog(`Analysis recommends ${res.recommended_adapter} for ${state.optimizerGoal}.`);
              toast(`Analysis complete: ${res.recommended_adapter} optimal.`);
            }
            showScreen('Route Optimizer');
          }
        } catch (err) {
          toast(`Route evaluation failed: ${formatError(err)}`);
        }
        break;
      }

      case 'toggle-route-optimizer-auto': {
        const nextAuto = !state.auto;
        try {
          await invoke('set_auto_routing', { enabled: nextAuto });
          state.auto = nextAuto;
          const saved = await saveAppConfig();
          addLog(`Auto routing ${state.auto ? 'enabled' : 'disabled'} from Route Optimizer.`);
          if (saved) toast(`Auto routing ${state.auto ? 'enabled' : 'disabled'}.`);
          showScreen('Route Optimizer');
        } catch (err) {
          toast(`Failed to update auto routing: ${formatError(err)}`);
        }
        break;
      }

      case 'choose-optimizer-route': {
        const netName = b.dataset.network;
        const ok = await setNetwork(netName, true);
        if (ok) {
          state.routeDecision = {
            ...(state.routeDecision || {}),
            network: netName,
            recommended_adapter: netName,
            goal: state.optimizerGoal,
            time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
          };
          addLog(`Manually applied ${netName} from Route Optimizer.`, 'red');
          showScreen('Route Optimizer');
        }
        break;
      }

      case 'refresh-networks': {
        try {
          const adapters = await invoke('refresh_network_adapters');
          applyAdapterList(adapters);
          const metrics = await invoke('get_live_metrics');
          applyMetricsSnapshot(metrics);
          addLog('Network interfaces and telemetry refreshed.');
          toast('Network adapters and telemetry refreshed.');
          showScreen('Networks');
        } catch (err) {
          toast(`Failed to refresh adapters: ${formatError(err)}`);
        }
        break;
      }

      case 'scan-adapter': {
        if (!state.network) {
          toast('Select a network adapter first.');
          break;
        }
        const targetAdapter = state.network;
        try {
          const props = await invoke('get_adapter_properties', { adapter_name: targetAdapter });
          if (state.network !== targetAdapter) break;
          state.adapterProperties = Array.isArray(props) ? props : [];
          state.pendingAdapterSettings = {};
          addLog(`Scanned ${state.adapterProperties.length} properties for ${targetAdapter}.`);
          toast('Adapter capability scan completed.');
          showScreen('Adapter Center');
        } catch (err) {
          toast(`Adapter scan failed: ${formatError(err)}`);
        }
        break;
      }

      case 'apply-adapter': {
        if (!state.network) {
          toast('Select a network adapter first.');
          break;
        }
        const entries = Object.entries(state.pendingAdapterSettings || {});
        if (!entries.length) {
          toast('No pending adapter changes to apply.');
          break;
        }
        try {
          for (const [key, value] of entries) {
            await invoke('set_adapter_property', { adapter_name: state.network, key, value });
          }
          const updatedProps = await invoke('get_adapter_properties', { adapter_name: state.network });
          state.adapterProperties = Array.isArray(updatedProps) ? updatedProps : [];
          state.pendingAdapterSettings = {};
          addLog(`Committed ${entries.length} adapter property change(s) on ${state.network}.`, 'red');
          toast('Adapter settings applied.');
          showScreen('Adapter Center');
        } catch (err) {
          toast(`Failed to apply adapter property: ${formatError(err)}`);
          try {
            const refreshed = await invoke('get_adapter_properties', { adapter_name: state.network });
            state.adapterProperties = Array.isArray(refreshed) ? refreshed : [];
            state.pendingAdapterSettings = {};
            showScreen('Adapter Center');
          } catch (_) {}
        }
        break;
      }

      case 'reset-adapter': {
        if (!state.network) {
          toast('Select a network adapter first.');
          break;
        }
        try {
          const props = await invoke('reset_adapter_properties', { adapter_name: state.network });
          state.adapterProperties = Array.isArray(props) ? props : [];
          state.pendingAdapterSettings = {};
          addLog(`Adapter settings restored to defaults on ${state.network}.`);
          toast('Default adapter settings restored.');
          showScreen('Adapter Center');
        } catch (err) {
          toast(`Failed to restore adapter defaults: ${formatError(err)}`);
        }
        break;
      }

      case 'run-diagnostics': {
        try {
          const report = await invoke('run_diagnostics', { adapter_name: state.network || null });
          state.lastDiag = report;
          addLog(
            `Diagnostics completed for ${report.adapter}: ${report.measured_latency_ms} ms latency, ${report.measured_loss_pct}% loss (${report.interface_status}).`,
            'red'
          );
          toast('Diagnostics completed.');
          showScreen('Diagnostics');
        } catch (err) {
          toast(`Diagnostics failed: ${formatError(err)}`);
        }
        break;
      }

      case 'apply-profile': {
        const prevProfile = state.profile;
        const prevGoal = state.optimizerGoal;
        state.profile = resolveProfileName(b.dataset.profile);
        if (state.profile === 'Competitive') state.optimizerGoal = 'latency';
        else if (state.profile === 'Balanced') state.optimizerGoal = 'balanced';
        else if (state.profile === 'Download') state.optimizerGoal = 'throughput';
        const saved = await saveAppConfig();
        if (!saved) {
          state.profile = prevProfile;
          state.optimizerGoal = prevGoal;
          showScreen('Profiles');
          break;
        }
        addLog(`Optimization profile changed to ${state.profile}.`, 'red');
        toast(`${state.profile} profile applied.`);
        showScreen('Profiles');
        break;
      }

      case 'save-profile': {
        const input = document.getElementById('customProfileName');
        const pName = (input && input.value.trim()) || 'Custom Gaming';
        const profilePayload = {
          name: pName,
          version: '1.0.0',
          game: state.game || 'Custom',
          target_executables: getLockdownAllowlist().filter(x => x !== 'Selected game'),
          recommended_objective: state.optimizerGoal,
          suggested_allowlist: [...state.allowedApps],
          author: 'Local user',
          verified: false
        };
        try {
          await invoke('import_profile_json', { json_content: JSON.stringify(profilePayload) });
          const list = await invoke('list_saved_profiles');
          state.savedProfiles = Array.isArray(list) ? list : [];
        } catch (err) {
          console.warn('Could not save JSON profile snapshot:', err);
          toast(`Failed to save profile: ${formatError(err)}`);
          break;
        }
        const prevProfile = state.profile;
        state.profile = 'Custom';
        const configSaved = await saveAppConfig();
        if (!configSaved) {
          state.profile = prevProfile;
          showScreen('Profiles');
          break;
        }
        addLog(`Saved profile ${pName}.`, 'red');
        toast('Profile saved locally.');
        showScreen('Profiles');
        break;
      }

      case 'refresh-saved-profiles': {
        try {
          const list = await invoke('list_saved_profiles');
          state.savedProfiles = Array.isArray(list) ? list : [];
          toast(`Loaded ${state.savedProfiles.length} saved profile(s).`);
          showScreen('Community');
        } catch (err) {
          toast(`Failed to load profiles: ${formatError(err)}`);
        }
        break;
      }

      case 'import-profile-json': {
        const textarea = document.getElementById('profileJsonInput');
        const jsonContent = textarea ? textarea.value.trim() : '';
        if (!jsonContent) {
          toast('Paste a valid SavedProfile JSON payload first.');
          break;
        }
        try {
          const imported = await invoke('import_profile_json', { json_content: jsonContent });
          const list = await invoke('list_saved_profiles');
          state.savedProfiles = Array.isArray(list) ? list : [];
          if (textarea) textarea.value = '';
          addLog(`Imported saved profile: ${imported.name} (${imported.game}).`, 'red');
          toast(`Imported profile "${imported.name}".`);
          showScreen('Community');
        } catch (err) {
          toast(`Profile import failed: ${formatError(err)}`);
        }
        break;
      }

      case 'apply-saved-profile': {
        const name = b.dataset.savedProfile;
        const prof = state.savedProfiles.find(x => x.name === name);
        if (!prof) break;
        const prevGame = state.game;
        const prevGoal = state.optimizerGoal;
        const prevAllowedApps = [...state.allowedApps];
        state.game = prof.game || state.game;
        if (prof.recommended_objective) state.optimizerGoal = prof.recommended_objective;
        if (Array.isArray(prof.suggested_allowlist) && prof.suggested_allowlist.length) {
          state.allowedApps = [...new Set(['Selected game', ...prof.suggested_allowlist])];
        }
        if (Array.isArray(prof.target_executables)) {
          prof.target_executables.forEach(exe => {
            if (exe && !state.allowedApps.includes(exe)) state.allowedApps.push(exe);
          });
        }
        const saved = await saveAppConfig();
        if (!saved) {
          state.game = prevGame;
          state.optimizerGoal = prevGoal;
          state.allowedApps = prevAllowedApps;
          showScreen('Community');
          break;
        }
        addLog(`Applied saved profile: ${prof.name} (${prof.game}).`, 'red');
        toast(`Applied profile "${prof.name}".`);
        showScreen('Community');
        break;
      }

      case 'saved-profile-details': {
        const name = b.dataset.savedProfile;
        state.selectedProfileDetails = state.savedProfiles.find(x => x.name === name) || null;
        showScreen('Community');
        break;
      }

      case 'close-profile-details':
        state.selectedProfileDetails = null;
        showScreen('Community');
        break;

      case 'delete-saved-profile': {
        const name = b.dataset.savedProfile;
        try {
          await invoke('delete_saved_profile', { name });
          const list = await invoke('list_saved_profiles');
          state.savedProfiles = Array.isArray(list) ? list : [];
          if (state.selectedProfileDetails?.name === name) {
            state.selectedProfileDetails = null;
          }
          addLog(`Deleted saved profile: ${name}.`);
          toast(`Deleted profile "${name}".`);
          showScreen('Community');
        } catch (err) {
          toast(`Failed to delete profile: ${formatError(err)}`);
        }
        break;
      }

      case 'export-history': {
        const text = state.logs.map(x => `[${x.time}] ${x.message}`).join('\n');
        downloadText('nexus-net-history.txt', text);
        toast('History exported.');
        break;
      }

      case 'clear-history':
        state.logs = [];
        showScreen('History');
        DashboardScreen.renderDashboardActivity(state);
        toast('History cleared.');
        break;

      case 'export-settings':
        downloadText('nexus-net-config.json', JSON.stringify(buildAppConfig(), null, 2));
        toast('Configuration exported.');
        break;

      case 'reset-settings': {
        const prevSettings = { ...state.settings };
        state.settings = {
          autoDetect: true,
          adaptiveProbes: true,
          notifications: true
        };
        const saved = await saveAppConfig();
        if (!saved) {
          state.settings = prevSettings;
          showScreen('Settings');
          break;
        }
        addLog('Preferences restored to defaults.');
        showScreen('Settings');
        toast('Preferences reset.');
        break;
      }
    }
  });

  const pageHost = document.getElementById('pageHost');
  if (pageHost) {
    pageHost.addEventListener('change', async e => {
      const t = e.target;
      if (t.matches('[data-route-goal]')) {
        const prevGoal = state.optimizerGoal;
        const prevRouteDecision = state.routeDecision;
        state.optimizerGoal = t.value;
        state.routeDecision = null;
        const saved = await saveAppConfig();
        if (!saved) {
          state.optimizerGoal = prevGoal;
          state.routeDecision = prevRouteDecision;
          t.value = prevGoal;
          showScreen('Route Optimizer');
          return;
        }
        addLog(`Route optimization objective set to ${t.options[t.selectedIndex].text}.`);
        toast('Optimization goal updated.');
        showScreen('Route Optimizer');
        return;
      }
      if (t.matches('[data-allow-app]')) {
        const app = t.dataset.allowApp;
        const prevAllowedApps = [...state.allowedApps];
        const prevChecked = prevAllowedApps.includes(app);
        if (t.checked) {
          if (!state.allowedApps.includes(app)) state.allowedApps.push(app);
        } else {
          state.allowedApps = state.allowedApps.filter(x => x !== app);
        }
        if (!state.allowedApps.includes('Selected game')) state.allowedApps.unshift('Selected game');
        const saved = await saveAppConfig();
        if (!saved) {
          state.allowedApps = prevAllowedApps;
          t.checked = prevChecked;
          showScreen('Gaming Mode');
          return;
        }
        const count = document.getElementById('modeAllowCount');
        if (count) count.textContent = `${state.allowedApps.length} ALLOWED`;
        addLog(`${app} ${t.checked ? 'added to' : 'removed from'} allowlist.`);
        return;
      }
      if (t.matches('[data-adapter-key]')) {
        state.pendingAdapterSettings[t.dataset.adapterKey] = t.value;
        const applyBtn = pageHost.querySelector('[data-action="apply-adapter"]');
        if (applyBtn) applyBtn.disabled = false;
        toast(`${t.getAttribute('aria-label')} change staged.`);
        return;
      }
      if (t.matches('[data-setting]')) {
        const settingKey = t.dataset.setting;
        const prevSettings = { ...state.settings };
        const prevChecked = Boolean(prevSettings[settingKey]);
        state.settings[settingKey] = t.checked;
        const saved = await saveAppConfig();
        if (!saved) {
          state.settings = prevSettings;
          t.checked = prevChecked;
          showScreen('Settings');
          return;
        }
        addLog(`${settingKey} ${t.checked ? 'enabled' : 'disabled'}.`);
        toast('Preference changed.');
        return;
      }
      if (t.id === 'timeoutSelect') {
        const prevTimeout = state.timeout;
        state.timeout = Number(t.value);
        const saved = await saveAppConfig();
        if (!saved) {
          state.timeout = prevTimeout;
          t.value = String(prevTimeout);
          showScreen('Gaming Mode');
          return;
        }
        addLog(`Lockdown timeout set to ${state.timeout ? state.timeout + ' minutes' : 'disabled'}.`);
        toast('Timeout preference updated.');
      }
    });

    pageHost.addEventListener('input', e => {
      if (e.target.id === 'gameFilter') {
        const q = e.target.value.toLowerCase();
        document.querySelectorAll('[data-game-card]').forEach(card => {
          card.style.display = card.dataset.gameName.includes(q) ? '' : 'none';
        });
      }
      if (e.target.id === 'adapterSearch') {
        const q = e.target.value.toLowerCase();
        document.querySelectorAll('.adapter-setting').forEach(card => {
          card.style.display = card.dataset.settingSearch.includes(q) ? '' : 'none';
        });
      }
    });
  }
}

function downloadText(filename, content) {
  const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

async function initTelemetryStreams() {
  // 1. Telemetry Tick Stream (per-adapter RollingBuffer)
  await listen('telemetry://tick', event => {
    const payload = event?.payload;
    if (!payload || !payload.adapter) return;
    const { adapter, latency, jitter, loss, throughput, bytes_rx_sec, bytes_tx_sec } = payload;

    const prev = state.networkData[adapter] || {};
    const parsedLatency = parseMetricNumber(latency);
    const parsedJitter = parseMetricNumber(jitter);
    const parsedLoss = parseMetricNumber(loss);
    const parsedRx = parseMetricNumber(bytes_rx_sec);
    const parsedTx = parseMetricNumber(bytes_tx_sec);
    const parsedThroughput = parseMetricNumber(throughput);
    state.networkData[adapter] = {
      latency: parsedLatency !== null ? parsedLatency : (prev.latency ?? null),
      jitter: parsedJitter !== null ? parsedJitter : (prev.jitter ?? null),
      loss: parsedLoss !== null ? parsedLoss : (prev.loss ?? null),
      bytes_rx_sec: parsedRx !== null ? parsedRx : (prev.bytes_rx_sec ?? 0),
      bytes_tx_sec: parsedTx !== null ? parsedTx : (prev.bytes_tx_sec ?? 0)
    };
    if (parsedThroughput !== null) {
      state.throughputMap[adapter] = parsedThroughput;
    }

    const buf = getAdapterBuffer(adapter);
    if (buf && parsedLatency !== null) {
      buf.push(parsedLatency);
    }

    const nd = state.networkData[adapter];
    if (adapter === state.network) {
      const chartSvg = document.querySelector('.chart');
      if (chartSvg && buf) {
        updateLivePerformanceChart(chartSvg, buf.getValues());
      }
      const bigLat = document.getElementById('bigLatency');
      const bigJit = document.getElementById('bigJitter');
      const bigLoss = document.getElementById('bigLoss');
      if (bigLat) bigLat.innerHTML = Number.isFinite(nd.latency) ? `${nd.latency} <em>ms</em>` : '— <em>ms</em>';
      if (bigJit) bigJit.innerHTML = Number.isFinite(nd.jitter) ? `${nd.jitter} <em>ms</em>` : '— <em>ms</em>';
      if (bigLoss) bigLoss.innerHTML = Number.isFinite(nd.loss) ? `${nd.loss}<em>%</em>` : '—<em>%</em>';
    }

    const card = Array.from(document.querySelectorAll('.network-card'))
      .find(el => el.dataset.network === adapter);
    if (card && buf) {
      const sparkPath = card.querySelector('.spark path');
      if (sparkPath) {
        sparkPath.setAttribute('d', generateSparklinePath(buf.getValues()));
      }
      const latVal = card.querySelector('.metric:nth-child(1) .value');
      const jitVal = card.querySelector('.metric:nth-child(2) .value');
      const lossVal = card.querySelector('.metric:nth-child(3) .value');
      if (latVal) latVal.innerHTML = Number.isFinite(nd.latency) ? `${nd.latency} <small style="font-size:11px">ms</small>` : '—';
      if (jitVal) jitVal.innerHTML = Number.isFinite(nd.jitter) ? `${nd.jitter} <small style="font-size:11px">ms</small>` : '—';
      if (lossVal) lossVal.innerHTML = Number.isFinite(nd.loss) ? `${nd.loss}<small style="font-size:11px">%</small>` : '—';
    }
  });

  // 2. Auto Route Switched Event
  await listen('route://auto-switched', event => {
    const { new_adapter, old_adapter, reason } = event?.payload || {};
    if (!new_adapter) return;
    updateSelectedNetwork(new_adapter);
    addLog(`Auto-switched from ${old_adapter || 'previous route'} to ${new_adapter}: ${reason || 'route score improved'}`, 'red');
    if (state.settings.notifications) {
      toast(`Route optimized: switched to ${new_adapter}`);
    }
    if (state.currentPage === 'Dashboard') {
      DashboardScreen.updateDashboard(state);
    } else {
      showScreen(state.currentPage);
    }
  });

  // 3. Game Detected Event
  await listen('game://detected', event => {
    const { game_title, profile_applied, profile } = event?.payload || {};
    if (!game_title) return;
    const resolvedProfile = profile_applied || profile;
    state.game = game_title;
    if (resolvedProfile) state.profile = resolveProfileName(resolvedProfile);
    if (state.settings.notifications) {
      toast(`Game detected: ${game_title}`);
    }
    addLog(`Detected running game: ${game_title}.`, 'red');
    if (!state.session) {
      openSessionModal();
    }
  });

  // 4. Watchdog Tripped Event
  await listen('watchdog://tripped', () => {
    stopHeartbeat();
    state.lockdown = false;
    state.blockedAppCount = 0;
    state.session = false;
    addLog('Watchdog tripped: Gaming Lockdown automatically released and network restored.', 'red');
    if (state.settings.notifications) {
      toast('Watchdog tripped — lockdown released.');
    }
    if (state.currentPage === 'Dashboard') {
      DashboardScreen.updateDashboard(state);
    } else {
      showScreen(state.currentPage);
    }
  });
}

// Bootstrap
document.addEventListener('DOMContentLoaded', async () => {
  initWindowControls();
  initEventBindings();

  try {
    const cfg = await invoke('load_app_config');
    if (cfg && typeof cfg === 'object') {
      if (cfg.profile) state.profile = resolveProfileName(cfg.profile);
      if (cfg.optimizer_goal) state.optimizerGoal = cfg.optimizer_goal;
      if (typeof cfg.auto_route === 'boolean') state.auto = cfg.auto_route;
      if (cfg.preferred_network) updateSelectedNetwork(cfg.preferred_network);
      if (Number.isFinite(cfg.timeout_minutes)) state.timeout = cfg.timeout_minutes;
      if (Array.isArray(cfg.custom_games)) state.customGames = cfg.custom_games;
      if (Array.isArray(cfg.allowed_apps) && cfg.allowed_apps.length) state.allowedApps = cfg.allowed_apps;
      if (cfg.settings && typeof cfg.settings === 'object') {
        state.settings = {
          autoDetect: Boolean(cfg.settings.autoDetect ?? true),
          adaptiveProbes: Boolean(cfg.settings.adaptiveProbes ?? true),
          notifications: Boolean(cfg.settings.notifications ?? true)
        };
      }
    }
  } catch (err) {
    console.warn('Failed to load persisted AppConfig:', err);
  }

  try {
    const adapters = await invoke('get_network_adapters');
    applyAdapterList(adapters);
  } catch (err) {
    addLog(`Adapter enumeration failed: ${formatError(err)}`, 'red');
    toast(`Adapter enumeration failed: ${formatError(err)}`);
  }

  try {
    const metrics = await invoke('get_live_metrics');
    applyMetricsSnapshot(metrics);
  } catch (err) {
    console.warn('Initial live metrics unavailable:', err);
  }

  try {
    const lockdown = await invoke('get_lockdown_status');
    if (lockdown && typeof lockdown === 'object') {
      state.lockdown = Boolean(lockdown.active);
      state.blockedAppCount = Number(lockdown.blocked_app_count_estimate ?? 0);
      if (state.lockdown) startHeartbeat();
    }
  } catch (err) {
    console.warn('Failed to query lockdown status:', err);
  }

  try {
    const procs = await invoke('scan_running_processes');
    state.detectedProcesses = Array.isArray(procs) ? procs : [];
  } catch (err) {
    console.warn('Initial process scan failed:', err);
  }

  try {
    const saved = await invoke('list_saved_profiles');
    state.savedProfiles = Array.isArray(saved) ? saved : [];
  } catch (err) {
    console.warn('Failed to list saved profiles:', err);
  }

  try {
    await initTelemetryStreams();
  } catch (err) {
    toast(`Telemetry event subscription failed: ${formatError(err)}`);
  }

  DashboardScreen.updateDashboard(state);
});
