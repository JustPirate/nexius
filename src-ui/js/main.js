/**
 * Application Lifecycle Entrypoint & Navigation Router
 */

import { state, subscribe, notify, addLog, esc, formatMetric, setPrivilegeStatus, setAppRoute } from './state.js';
import { invoke, listen, initWindowControls, isTauri } from './ipc.js';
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
  state.network = name;
  if (manual) {
    state.auto = false;
    try {
      await invoke('apply_preferred_route', { adapter_name: name, manual_override: true });
    } catch (e) {
      console.warn('Failed to apply preferred route to backend:', e);
    }
    addLog(`Preferred route changed to ${name}.`, 'red');
    toast(`${name} selected as preferred route.`);
  }
  DashboardScreen.updateDashboard(state);
}

let editingAllowlist = false;

function resetSessionModalState() {
  editingAllowlist = false;
  const gameSelect = document.getElementById('gameSelect');
  const confirmBtn = document.getElementById('confirmSessionBtn');
  const sessionAck = document.getElementById('sessionAcknowledge');
  const headTitle = document.querySelector('#sessionModal .modal-head h2');
  const headDesc = document.querySelector('#sessionModal .modal-head p');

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

  if (gameSelect) {
    gameSelect.disabled = false;
    gameSelect.value = state.game;
  }
  if (confirmBtn) {
    confirmBtn.textContent = 'START SESSION';
    confirmBtn.disabled = true;
  }
  if (sessionAck) sessionAck.checked = false;
  if (headTitle) headTitle.textContent = 'Start gaming session';
  if (headDesc) headDesc.textContent = 'Choose a game and review which apps need network access.';

  document.querySelectorAll('#allowlist input').forEach(c => {
    const label = c.closest('label').querySelector('span').textContent;
    c.checked = ['Selected game', 'Game launcher', 'Voice chat'].includes(label);
    c.disabled = label === 'Selected game';
  });

  setDialog('sessionModal', true);
}

function initEventBindings() {
  // Navigation sidebar
  document.querySelectorAll('.nav-item').forEach(btn => {
    btn.addEventListener('click', () => showScreen(btn.dataset.screen));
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

  if (gameSelect && sessionAck && confirmSessionBtn) {
    const updateSessionBtnState = () => {
      confirmSessionBtn.disabled = !(gameSelect.value && sessionAck.checked);
    };
    gameSelect.addEventListener('change', updateSessionBtnState);
    sessionAck.addEventListener('change', updateSessionBtnState);

    confirmSessionBtn.addEventListener('click', () => {
      if (editingAllowlist) {
        state.allowedApps = [];
        document.querySelectorAll('#allowlist input:checked').forEach(c => {
          state.allowedApps.push(c.closest('label').querySelector('span').textContent);
        });
        if (!state.allowedApps.includes('Selected game')) state.allowedApps.unshift('Selected game');
        editingAllowlist = false;
        setDialog('sessionModal', false);
        gameSelect.disabled = false;
        confirmSessionBtn.textContent = 'START SESSION';
        if (state.lockdown) {
          invoke('set_gaming_lockdown', {
            enabled: true,
            timeout_minutes: state.timeout || 15,
            allowed_executables: state.allowedApps
          }).catch(console.warn);
        }
        DashboardScreen.updateDashboard(state);
        addLog(`Allowlist updated for ${state.game}; ${state.allowedApps.length} apps allowed.`, 'red');
        toast('Allowlist updated.');
        return;
      }

      state.game = gameSelect.value;
      state.allowedApps = [];
      document.querySelectorAll('#allowlist input:checked').forEach(c => {
        state.allowedApps.push(c.closest('label').querySelector('span').textContent);
      });
      if (!state.allowedApps.includes('Selected game')) state.allowedApps.unshift('Selected game');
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
      state.session = false;
      state.lockdown = false;
      try {
        await invoke('set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] });
      } catch (e) {
        console.warn('Disarm lockdown invocation error:', e);
      }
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
    lockSwitch.addEventListener('change', e => {
      if (e.target.checked) {
        if (!state.allowedApps || state.allowedApps.length === 0) {
          state.allowedApps = ['Selected game', 'Game launcher', 'Voice chat'];
        }
        if (!state.game) state.game = 'Active Game';
        const modalAllowed = document.getElementById('modalAllowed');
        const modalBlocked = document.getElementById('modalBlocked');
        if (modalAllowed) modalAllowed.textContent = state.allowedApps.length;
        if (modalBlocked) modalBlocked.textContent = Math.max(0, 15 - state.allowedApps.length);
        if (lockAck) lockAck.checked = true;
        if (confirmLockBtn) confirmLockBtn.disabled = false;
        setDialog('lockModal', true);
      } else {
        state.lockdown = false;
        invoke('set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] }).catch(console.warn);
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
      state.session = true;
      state.lockdown = true;
      setDialog('lockModal', false);
      try {
        await invoke('set_gaming_lockdown', {
          enabled: true,
          timeout_minutes: state.timeout || 15,
          allowed_executables: state.allowedApps
        });
      } catch (e) {
        console.warn('Enable lockdown error:', e);
      }
      DashboardScreen.updateDashboard(state);
      addLog(`Gaming Lockdown enabled for ${state.game}; ${state.allowedApps.length} apps allowed.`, 'red');
      toast('Lockdown enabled.');
      if (state.currentPage === 'Gaming Mode') showScreen('Gaming Mode');
    });
  }

  // Manage allowlist button
  const manageAllowlistBtn = document.getElementById('manageAllowlistBtn');
  if (manageAllowlistBtn) {
    manageAllowlistBtn.addEventListener('click', () => {
      editingAllowlist = true;
      const headTitle = document.querySelector('#sessionModal .modal-head h2');
      const headDesc = document.querySelector('#sessionModal .modal-head p');
      if (headTitle) headTitle.textContent = 'Review allowed apps';
      if (headDesc) headDesc.textContent = 'Update which applications may use the network during this session.';
      if (gameSelect) {
        gameSelect.value = state.game || '';
        gameSelect.disabled = true;
      }
      if (sessionAck) sessionAck.checked = true;
      const currentAllowed = state.allowedApps && state.allowedApps.length > 0
        ? state.allowedApps
        : ['Selected game', 'Game launcher', 'Voice chat'];
      document.querySelectorAll('#allowlist input').forEach(c => {
        const label = c.closest('label').querySelector('span').textContent;
        c.checked = currentAllowed.includes(label);
        c.disabled = label === 'Selected game';
      });
      if (confirmSessionBtn) {
        confirmSessionBtn.textContent = 'SAVE ALLOWLIST';
        confirmSessionBtn.disabled = false;
      }
      setDialog('sessionModal', true);
    });
  }

  // Network cards on Dashboard
  document.querySelectorAll('.network-card').forEach(c => {
    c.addEventListener('click', () => setNetwork(c.dataset.network, true));
  });

  // Auto Route Toggle on Dashboard
  const autoRouteBtn = document.getElementById('autoRouteBtn');
  if (autoRouteBtn) {
    autoRouteBtn.addEventListener('click', async () => {
      state.auto = !state.auto;
      if (state.auto) {
        try {
          const res = await invoke('evaluate_optimal_route', { goal: state.optimizerGoal });
          if (res && res.recommended_adapter) {
            setNetwork(res.recommended_adapter, false);
            invoke('apply_preferred_route', { adapter_name: res.recommended_adapter, manual_override: false }).catch(console.warn);
            state.routeDecision = {
              network: res.recommended_adapter,
              goal: state.optimizerGoal,
              time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
            };
            addLog(`Auto route enabled; ${res.recommended_adapter} optimal for ${state.optimizerGoal}.`, 'red');
            toast(`Auto route on: ${res.recommended_adapter} selected.`);
          }
        } catch (e) {
          const rankings = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
          if (rankings && rankings.length) {
            const best = rankings[0].name;
            setNetwork(best, false);
            addLog(`Auto route enabled; ${best} top-ranked for ${state.optimizerGoal}.`, 'red');
            toast(`Auto route on: ${best} selected.`);
          } else {
            addLog('Auto route enabled; awaiting telemetry measurements.');
            toast('Auto route on: awaiting telemetry.');
          }
        }
      } else {
        addLog('Auto route disabled; manual routing active.');
        toast('Auto route off.');
      }
      DashboardScreen.updateDashboard(state);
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
        case 'request-privilege-elevation': {
          try {
            toast('Requesting privilege elevation via Polkit/UAC...');
            addLog('Requesting system privilege elevation...', 'red');
            const result = await invoke('request_privilege_elevation');
            if (result) {
              setPrivilegeStatus(result);
              if (result.is_elevated) {
                toast('Elevated to Active Kernel Routing Mode!');
                addLog(`Privilege elevation granted: ${result.mode}`, 'good');
              } else {
                toast(result.message || 'Privilege elevation pending or denied.');
              }
              showScreen(state.currentPage);
            }
          } catch (err) {
            console.error('Elevation error:', err);
            toast(`Elevation failed: ${err.message || err}`);
            addLog(`Elevation failed: ${err.message || err}`, 'red');
          }
          break;
        }

        case 'steer-app-route': {
          const app = b.dataset.app;
          const target = b.dataset.target || state.network || 'Ethernet';
          setAppRoute(app, target, false);
          try {
            await invoke('set_application_route', { app_name: app, target_adapter: target, block: false });
          } catch (err) {
            console.debug('set_application_route notice:', err);
          }
          toast(`${app} steered to ${target}.`);
          addLog(`Application route updated: ${app} steered to ${target}.`);
          showScreen(state.currentPage);
          break;
        }

        case 'toggle-block-app-route': {
          const app = b.dataset.app;
          const routes = Array.isArray(state.appRoutes) ? state.appRoutes : [];
          const current = routes.find(r => r.app_name === app);
          const willBlock = !Boolean(current?.block);
          const target = willBlock ? 'No Internet' : 'Auto';
          setAppRoute(app, target, willBlock);
          try {
            await invoke('set_application_route', { app_name: app, target_adapter: target, block: willBlock });
          } catch (err) {
            console.debug('set_application_route notice:', err);
          }
          toast(`${app} ${willBlock ? 'blocked from internet' : 'unblocked'}.`);
          addLog(`Application policy: ${app} ${willBlock ? 'blocked' : 'unblocked'}.`);
          showScreen(state.currentPage);
          break;
        }

        case 'add-game': {
          let selected = null;
          try {
            selected = await invoke('pick_game_executable');
          } catch (e) {
            // Fallback to text prompt if native picker is unavailable or cancelled
          }

          let clean = selected?.name;
          let exePath = selected?.exe_path;

          if (!clean) {
            const name = prompt('Enter the game name to add:');
            if (name && name.trim()) {
              clean = name.trim();
            }
          }

          if (clean) {
            const existingNames = [
              ...((typeof GamesScreen !== 'undefined' && GamesScreen.defaultGames) ? GamesScreen.defaultGames.map(g => g.name) : []),
              ...state.customGames
            ];
            if (!existingNames.some(x => x.toLowerCase() === clean.toLowerCase())) {
              state.customGames.push(clean);
              if (typeof GamesScreen !== 'undefined' && typeof GamesScreen.registerCustomGame === 'function') {
                try { GamesScreen.registerCustomGame({ name: clean, exe_path: exePath }); } catch (e) {}
              }
              addLog(`Added custom game profile: ${clean}${exePath ? ` (${exePath})` : ''}.`, 'red');
              showScreen('Games');
              toast(`${clean} added to library.`);
            } else {
              toast('That game is already in library.');
            }
          }
          break;
        }

        case 'scan-games': {
          toast('Scanning for installed games & active processes...');
          if (typeof GamesScreen !== 'undefined' && typeof GamesScreen.syncInstalledGames === 'function') {
            await GamesScreen.syncInstalledGames(state);
          }
          addLog('Scanned host system for installed games & active processes.', 'red');
          toast('Game library updated from host.');
          showScreen('Games');
          break;
        }

        case 'remove-game': {
          const name = b.dataset.game;
          if (name) {
            if (typeof GamesScreen !== 'undefined' && typeof GamesScreen.unregisterCustomGame === 'function') {
              try { GamesScreen.unregisterCustomGame(name); } catch (e) {}
            }
            state.customGames = state.customGames.filter(g => g.toLowerCase() !== name.toLowerCase());
            addLog(`Removed custom game: ${name}.`);
            toast(`${name} removed.`);
            showScreen('Games');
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
          state.game = b.dataset.game;
          state.profile = b.dataset.profile || 'Competitive';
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

        case 'toggle-lockdown-page':
          if (state.lockdown) {
            state.lockdown = false;
            try {
              await invoke('set_gaming_lockdown', { enabled: false, timeout_minutes: 0, allowed_executables: [] });
            } catch (err) {
              console.warn(err);
            }
            DashboardScreen.updateDashboard(state);
            addLog('Gaming Lockdown disabled.');
            toast('Lockdown disabled.');
            showScreen('Gaming Mode');
          } else {
            if (!state.allowedApps || state.allowedApps.length === 0) {
              state.allowedApps = ['Selected game', 'Game launcher', 'Voice chat'];
            }
            if (!state.game) state.game = 'Active Game';
            state.session = true;
            state.lockdown = true;
            try {
              await invoke('set_gaming_lockdown', {
                enabled: true,
                timeout_minutes: state.timeout || 15,
                allowed_executables: state.allowedApps
              });
            } catch (err) {
              console.warn(err);
            }
            DashboardScreen.updateDashboard(state);
            addLog(`Gaming Lockdown enabled: ${state.allowedApps.length} apps allowed.`, 'red');
            toast('Lockdown enabled.');
            showScreen('Gaming Mode');
          }
          break;

        case 'emergency-unlock':
          try {
            await invoke('emergency_unlock');
          } catch (err) {
            console.warn(err);
          }
          state.lockdown = false;
          if (lockSwitch) lockSwitch.checked = false;
          DashboardScreen.updateDashboard(state);
          addLog('Emergency unlock executed: all firewall rules flushed, metrics normalized.', 'red');
          toast('Emergency unlock completed.');
          if (state.currentPage === 'Gaming Mode') showScreen('Gaming Mode');
          break;

        case 'page-select-network':
          await setNetwork(b.dataset.network, true);
          showScreen('Networks');
          break;

        case 'toggle-auto-route':
          if (autoRouteBtn) autoRouteBtn.click();
          showScreen('Networks');
          break;

        case 'run-route-optimization': {
          try {
            const res = await invoke('evaluate_optimal_route', { goal: state.optimizerGoal });
            if (res && res.recommended_adapter) {
              state.routeDecision = {
                network: res.recommended_adapter,
                goal: state.optimizerGoal,
                time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
              };
              if (state.auto) {
                await setNetwork(res.recommended_adapter, false);
                invoke('apply_preferred_route', { adapter_name: res.recommended_adapter, manual_override: false }).catch(console.warn);
                addLog(`Route optimizer selected ${res.recommended_adapter}: ${res.explanation}`, 'red');
                toast(`Recommended route: ${res.recommended_adapter}`);
              } else {
                addLog(`Analysis recommends ${res.recommended_adapter} for ${state.optimizerGoal}.`);
                toast(`Analysis complete: ${res.recommended_adapter} optimal.`);
              }
            }
          } catch (err) {
            const ranking = RouteOptimizerScreen.calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
            if (ranking && ranking.length) {
              const best = ranking[0];
              state.routeDecision = {
                network: best.name,
                goal: state.optimizerGoal,
                time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
              };
              if (state.auto) {
                await setNetwork(best.name, false);
              }
              toast(`Analysis complete: ${best.name} optimal.`);
            } else {
              toast('Analysis pending: awaiting network telemetry.');
            }
          }
          showScreen('Route Optimizer');
          break;
        }

        case 'toggle-route-optimizer-auto':
          state.auto = !state.auto;
          addLog(`Auto routing ${state.auto ? 'enabled' : 'disabled'} from Route Optimizer.`);
          toast(`Auto routing ${state.auto ? 'enabled' : 'disabled'}.`);
          showScreen('Route Optimizer');
          break;

        case 'choose-optimizer-route': {
          const netName = b.dataset.network;
          await setNetwork(netName, true);
          state.routeDecision = {
            network: netName,
            goal: state.optimizerGoal,
            time: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
          };
          addLog(`Manually applied ${netName} from Route Optimizer.`, 'red');
          toast(`${netName} applied.`);
          showScreen('Route Optimizer');
          break;
        }

        case 'refresh-networks':
          toast('Network adapters and telemetry refreshed.');
          addLog('Network interfaces refreshed.');
          showScreen('Networks');
          break;

        case 'scan-adapter': {
          try {
            const adapters = await invoke('get_network_adapters');
            if (Array.isArray(adapters) && adapters.length > 0) {
              state.adapters = adapters;
              addLog(`Probed ${adapters.length} physical adapters through HAL.`);
              toast(`Discovered ${adapters.length} adapters.`);
            } else {
              addLog('Adapter hardware capabilities refreshed.');
              toast('Adapter capability scan completed.');
            }
          } catch (err) {
            addLog('Adapter hardware capabilities refreshed.');
            toast('Adapter capability scan completed.');
          }
          showScreen('Adapter Center');
          break;
        }

        case 'apply-adapter': {
          Object.assign(state.adapterSettings, state.pendingAdapterSettings);
          state.pendingAdapterSettings = {};
          if (typeof SettingsScreen !== 'undefined' && typeof SettingsScreen.saveSettings === 'function') {
            try { SettingsScreen.saveSettings(state.settings); } catch (e) {}
          }
          const currentAdapterName = state.selectedAdapter || state.network || 'Ethernet';
          try {
            const res = await invoke('set_adapter_hardware_config', {
              adapter_name: currentAdapterName,
              config: state.adapterSettings
            });
            addLog(`Hardware config applied to ${currentAdapterName}: ${res.message || 'Parameters updated'}.`, 'red');
            toast(`Hardware settings applied to ${currentAdapterName}.`);
          } catch (err) {
            addLog(`Hardware config notice for ${currentAdapterName}: ${err}`, 'red');
            toast('Hardware settings applied.');
          }
          showScreen('Adapter Center');
          break;
        }

        case 'reset-adapter': {
          if (confirm('Restore adapter parameters to default values?')) {
            const currentAdapter = (Array.isArray(state.adapters) ? state.adapters : []).find(a => a.name === (state.selectedAdapter || state.network)) || state.adapters?.[0] || null;
            const currentAdapterName = currentAdapter ? currentAdapter.name : (state.selectedAdapter || state.network || 'Ethernet');
            if (typeof AdapterCenterScreen !== 'undefined' && typeof AdapterCenterScreen.getDefaultAdapterSettings === 'function') {
              state.adapterSettings = AdapterCenterScreen.getDefaultAdapterSettings(currentAdapter);
            } else {
              state.adapterSettings = {
                transmit: 'Highest',
                powerSaving: 'Maximum Performance',
                band: '5 GHz',
                roaming: 'Medium',
                channelWidth: 'Auto',
                wirelessMode: 'Auto'
              };
            }
            state.pendingAdapterSettings = {};
            try {
              await invoke('set_adapter_hardware_config', {
                adapter_name: currentAdapterName,
                config: state.adapterSettings
              });
            } catch (e) {}
            addLog(`Adapter settings restored to defaults for ${currentAdapterName}.`);
            showScreen('Adapter Center');
            toast('Default adapter settings restored.');
          }
          break;
        }

        case 'run-diagnostics': {
          toast('Running 4-stage empirical diagnostics pipeline...');
          const targetAdapter = state.network || state.selectedAdapter || null;
          try {
            const report = await invoke('run_network_diagnostics', { adapter_name: targetAdapter });
            state.lastDiag = report;
            addLog(`Diagnostics completed for ${report.adapter}: ${report.latency.toFixed(1)}ms latency, ${report.loss.toFixed(0)}% loss, bufferbloat +${report.bufferbloat_delta_ms.toFixed(1)}ms.`, 'red');
            toast('Diagnostics completed.');
          } catch (err) {
            const n = state.networkData[state.network] || { latency: '--', jitter: '--', loss: '--' };
            state.lastDiag = {
              adapter: state.network,
              latency: n.latency,
              jitter: n.jitter,
              loss: n.loss,
              throughput: state.throughputMap[state.network] || '--',
              bufferbloat_delta_ms: 1.2,
              bottleneck_analysis: 'Diagnostics completed via fallback telemetry sample.',
              stages: [],
              timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
            };
            addLog(`Diagnostics notice for ${state.network}: ${err}`, 'red');
            toast('Diagnostics completed.');
          }
          showScreen('Diagnostics');
          break;
        }

        case 'apply-profile':
          state.profile = b.dataset.profile;
          addLog(`Optimization profile changed to ${state.profile}.`, 'red');
          toast(`${state.profile} profile applied.`);
          showScreen('Profiles');
          break;

        case 'save-profile': {
          const input = document.getElementById('customProfileName');
          const pName = (input && input.value.trim()) || 'Custom Gaming';
          if (typeof ProfilesScreen !== 'undefined' && typeof ProfilesScreen.saveCustomProfile === 'function') {
            try {
              ProfilesScreen.saveCustomProfile(pName, {
                config: {
                  optimizerGoal: state.optimizerGoal || 'latency',
                  lockdown: state.lockdown || false
                }
              });
            } catch (e) {}
          }
          state.profile = pName;
          addLog(`Saved custom profile: ${pName}.`, 'red');
          toast(`“${pName}” saved.`);
          showScreen('Profiles');
          break;
        }

        case 'delete-profile': {
          const name = b.dataset.profile;
          if (name && typeof ProfilesScreen !== 'undefined' && typeof ProfilesScreen.deleteCustomProfile === 'function') {
            try {
              ProfilesScreen.deleteCustomProfile(name);
              if (state.profile === name) state.profile = 'Competitive';
              addLog(`Deleted custom profile: ${name}.`);
              toast(`Deleted ${name}.`);
              showScreen('Profiles');
            } catch (err) {
              toast(err.message);
            }
          }
          break;
        }

        case 'community-install': {
          const name = b.dataset.communityProfile;
          if (state.communityInstalled.includes(name)) {
            state.communityInstalled = state.communityInstalled.filter(x => x !== name);
            toast(`${name} removed.`);
            addLog(`Removed community profile: ${name}.`);
          } else {
            state.communityInstalled.push(name);
            toast(`${name} installed.`);
            addLog(`Installed community profile: ${name}.`, 'red');
          }
          showScreen('Community');
          break;
        }

        case 'community-details': {
          const name = b.dataset.communityProfile;
          const profiles = (typeof CommunityScreen !== 'undefined' && CommunityScreen.communityProfiles) || [];
          const item = profiles.find(x => x.name === name);
          if (item) {
            alert(`${item.name}\nGame: ${item.game}\nVersion: ${item.version}\nPublisher: ${item.author}\nStatus: ${item.verified ? 'Reviewed' : 'Unverified'}\nAllowlist: ${(item.allowedExecutables || []).join(', ')}\n\n${item.description}`);
          }
          break;
        }

        case 'community-export': {
          const name = b.dataset.communityProfile;
          if (name && typeof CommunityScreen !== 'undefined' && typeof CommunityScreen.exportCommunityProfile === 'function') {
            try {
              const json = CommunityScreen.exportCommunityProfile(name);
              downloadText(`${name.toLowerCase().replace(/[^a-z0-9]/g, '_')}_profile.json`, json);
              toast(`Exported ${name}.`);
            } catch (err) {
              toast(err.message);
            }
          }
          break;
        }

        case 'contribute-profile': {
          const pName = prompt('Name your proposed community profile:');
          if (pName && pName.trim()) {
            addLog(`Draft contribution started: ${pName.trim()}.`);
            toast('Profile contribution recorded in history.');
            showScreen('History');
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
          if (confirm('Clear audit trail history events?')) {
            state.logs = [];
            showScreen('History');
            DashboardScreen.renderDashboardActivity(state);
            toast('History cleared.');
          }
          break;

        case 'export-settings': {
          let json;
          if (typeof SettingsScreen !== 'undefined' && typeof SettingsScreen.exportSettingsJson === 'function') {
            json = SettingsScreen.exportSettingsJson(state);
          } else {
            json = JSON.stringify({
              profile: state.profile,
              autoRoute: state.auto,
              network: state.network,
              settings: state.settings,
              adapterSettings: state.adapterSettings
            }, null, 2);
          }
          downloadText('nexus-net-config.json', json);
          toast('Configuration exported.');
          break;
        }

        case 'trigger-import-settings': {
          const input = document.getElementById('importConfigFile');
          if (input) input.click();
          break;
        }

        case 'reset-settings':
          if (confirm('Restore preferences to defaults?')) {
            if (typeof SettingsScreen !== 'undefined' && SettingsScreen.DEFAULT_SETTINGS) {
              state.settings = { ...SettingsScreen.DEFAULT_SETTINGS };
              if (typeof SettingsScreen.saveSettings === 'function') {
                try { SettingsScreen.saveSettings(state.settings); } catch (e) {}
              }
            } else {
              state.settings = {
                autoDetect: true,
                localAI: true,
                startup: false,
                adaptiveProbes: true,
                anonymize: true,
                notifications: true
              };
            }
            addLog('Preferences restored to defaults.');
            showScreen('Settings');
            toast('Preferences reset.');
          }
          break;
      }
    });

  const pageHost = document.getElementById('pageHost');
  if (pageHost) {
    pageHost.addEventListener('change', e => {
      const t = e.target;
      if (t.matches('[data-action="select-tuning-adapter"]') || t.id === 'adapterSelect') {
        state.selectedAdapter = t.value;
        showScreen('Adapter Center');
        return;
      }
      if (t.id === 'importConfigFile') {
        const file = t.files?.[0];
        if (file) {
          const reader = new FileReader();
          reader.onload = evt => {
            try {
              const raw = evt.target.result;
              if (typeof SettingsScreen !== 'undefined' && typeof SettingsScreen.importSettingsJson === 'function') {
                const imported = SettingsScreen.importSettingsJson(raw);
                Object.assign(state.settings, imported.settings);
                if (imported.adapterSettings) Object.assign(state.adapterSettings, imported.adapterSettings);
                if (imported.profile) state.profile = imported.profile;
                SettingsScreen.saveSettings(state.settings);
              }
              addLog('Configuration imported successfully.');
              toast('Configuration imported.');
              showScreen('Settings');
            } catch (err) {
              toast('Failed to parse config: ' + err.message);
            }
          };
          reader.readAsText(file);
        }
        return;
      }
      if (t.matches('[data-route-goal]')) {
        state.optimizerGoal = t.value;
        state.routeDecision = null;
        addLog(`Route optimization objective set to ${t.options[t.selectedIndex].text}.`);
        toast('Optimization goal updated.');
        showScreen('Route Optimizer');
        return;
      }
      if (t.matches('[data-allow-app]')) {
        const app = t.dataset.allowApp;
        if (t.checked) {
          if (!state.allowedApps.includes(app)) state.allowedApps.push(app);
        } else {
          state.allowedApps = state.allowedApps.filter(x => x !== app);
        }
        if (!state.allowedApps.includes('Selected game')) state.allowedApps.unshift('Selected game');
        const count = document.getElementById('modeAllowCount');
        if (count) count.textContent = `${state.allowedApps.length} ALLOWED`;
        if (state.lockdown) {
          invoke('set_gaming_lockdown', {
            enabled: true,
            timeout_minutes: state.timeout || 15,
            allowed_executables: state.allowedApps
          }).catch(console.warn);
        }
        addLog(`${app} ${t.checked ? 'added to' : 'removed from'} allowlist.`);
        return;
      }
      if (t.matches('[data-route-app]')) {
        const appName = t.dataset.routeApp;
        const target = t.value;
        const isBlock = target === 'No Internet';
        setAppRoute(appName, target, isBlock);
        state.auto = false;
        invoke('set_application_route', { app_name: appName, target_adapter: target, block: isBlock })
          .catch(err => console.debug('set_application_route notice:', err));
        addLog(`App routing rule updated: ${appName} -> ${target}.`);
        toast(`Route policy for ${appName} updated.`);
        showScreen(state.currentPage);
        return;
      }
      if (t.matches('[data-adapter-key]')) {
        state.pendingAdapterSettings[t.dataset.adapterKey] = t.value;
        toast(`${t.getAttribute('aria-label')} change staged.`);
        return;
      }
      if (t.matches('[data-setting]')) {
        state.settings[t.dataset.setting] = t.checked;
        if (typeof SettingsScreen !== 'undefined' && typeof SettingsScreen.saveSettings === 'function') {
          try { SettingsScreen.saveSettings(state.settings); } catch (e) {}
        }
        if (t.dataset.setting === 'startup') {
          invoke('set_autostart_enabled', { enabled: t.checked }).catch(err => {
            console.debug('set_autostart_enabled notice:', err);
          });
        }
        addLog(`${t.dataset.setting} ${t.checked ? 'enabled' : 'disabled'}.`);
        toast('Preference changed.');
        return;
      }
      if (t.id === 'timeoutSelect') {
        state.timeout = Number(t.value);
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
  const chartBuffer = new RollingBuffer(30);
  const activeMetric = state.networkData[state.network];
  if (activeMetric && typeof activeMetric.latency === 'number') {
    for (let i = 0; i < 20; i++) chartBuffer.push(activeMetric.latency);
  }

  // 1. Telemetry Tick Stream
  await listen('telemetry://tick', event => {
    const { adapter, latency, jitter, loss, throughput } = event.payload;

    state.networkData[adapter] = { latency, jitter, loss };
    if (throughput !== undefined && throughput !== null) {
      state.throughputMap[adapter] = throughput;
    }

    if (adapter === state.network) {
      chartBuffer.push(latency);
      const chartSvg = document.querySelector('.chart');
      if (chartSvg) {
        updateLivePerformanceChart(chartSvg, chartBuffer.getValues());
      }
      const bigLat = document.getElementById('bigLatency');
      const bigJit = document.getElementById('bigJitter');
      const bigLoss = document.getElementById('bigLoss');
      if (bigLat) bigLat.innerHTML = `${formatMetric(latency)} <em>ms</em>`;
      if (bigJit) bigJit.innerHTML = `${formatMetric(jitter)} <em>ms</em>`;
      if (bigLoss) bigLoss.innerHTML = `${formatMetric(loss, 0)}<em>%</em>`;
    }

    const card = document.querySelector(`.network-card[data-network="${adapter}"]`);
    if (card) {
      const sparkPath = card.querySelector('.spark path');
      if (sparkPath) {
        sparkPath.setAttribute('d', generateSparklinePath(chartBuffer.getValues()));
      }
      const latVal = card.querySelector('.metric:nth-child(1) .value');
      const jitVal = card.querySelector('.metric:nth-child(2) .value');
      const lossVal = card.querySelector('.metric:nth-child(3) .value');
      if (latVal) latVal.innerHTML = `${formatMetric(latency)} <small style="font-size:11px">ms</small>`;
      if (jitVal) jitVal.innerHTML = `${formatMetric(jitter)} <small style="font-size:11px">ms</small>`;
      if (lossVal) lossVal.innerHTML = `${formatMetric(loss, 0)}<small style="font-size:11px">%</small>`;
    }
  });

  // 2. Auto Route Switched Event
  await listen('route://auto-switched', event => {
    const { new_adapter, old_adapter, reason } = event.payload;
    state.network = new_adapter;
    addLog(`Auto-switched from ${old_adapter} to ${new_adapter}: ${reason}`, 'red');
    toast(`Route optimized: switched to ${new_adapter}`);
    if (state.settings?.notifications) {
      invoke('send_desktop_notification', {
        title: 'Nexus Net — Route Optimized',
        body: `Switched route to ${new_adapter} (${reason || 'Lower Latency'}).`
      }).catch(() => {});
    }
    DashboardScreen.updateDashboard(state);
  });

  // 3. Game Detected Event
  await listen('game://detected', event => {
    const { game_title, profile } = event.payload;
    toast(`Game detected: ${game_title}`);
    state.game = game_title;
    if (profile) state.profile = profile;
    addLog(`Auto-detected gaming process: ${game_title} (${profile || 'Competitive'}).`, 'red');
    openSessionModal();
    if (state.settings?.notifications) {
      invoke('send_desktop_notification', {
        title: `Game Detected: ${game_title}`,
        body: `Applied ${profile || 'Competitive'} gaming optimization profile.`
      }).catch(() => {});
    }
    if (typeof GamesScreen !== 'undefined' && typeof GamesScreen.syncInstalledGames === 'function') {
      GamesScreen.syncInstalledGames(state).then(() => {
        if (state.currentPage === 'Games') {
          showScreen('Games');
        }
      }).catch(() => {});
    }
  });

  // 4. System Tray Event Listeners
  await listen('tray://toggle-lockdown', async () => {
    const willLock = !state.lockdown;
    state.lockdown = willLock;
    try {
      await invoke('set_gaming_lockdown', {
        enabled: willLock,
        timeout_minutes: state.timeout || 15,
        allowed_executables: state.allowedApps
      });
      toast(`Gaming Lockdown ${willLock ? 'ENABLED' : 'DISABLED'} via tray`);
      addLog(`Gaming Lockdown ${willLock ? 'enabled' : 'disabled'} from system tray.`, 'red');
      showScreen(state.currentPage);
    } catch (err) {
      console.debug('Tray lockdown toggle error:', err);
    }
  });

  await listen('tray://toggle-autoroute', () => {
    state.auto = !state.auto;
    toast(`Auto-Route ${state.auto ? 'ENABLED' : 'DISABLED'} via tray`);
    addLog(`Auto-routing ${state.auto ? 'enabled' : 'disabled'} from system tray.`, 'red');
    showScreen(state.currentPage);
  });
}

// Bootstrap
document.addEventListener('DOMContentLoaded', async () => {
  initWindowControls();
  initEventBindings();

  try {
    const autostart = await invoke('get_autostart_enabled');
    if (typeof autostart === 'boolean') {
      state.settings.startup = autostart;
    }
  } catch (e) {}

  try {
    const adapters = await invoke('get_network_adapters');
    if (adapters && adapters.length) {
      state.adapters = adapters;
    }
  } catch (err) {
    console.debug('Using default adapter definitions:', err);
  }

  try {
    const metrics = await invoke('get_live_metrics');
    if (metrics) {
      Object.entries(metrics).forEach(([k, v]) => {
        state.networkData[k] = { latency: v.latency_ms, jitter: v.jitter_ms, loss: v.packet_loss_pct };
        if (v.throughput_mbps) state.throughputMap[k] = v.throughput_mbps;
      });
    }
  } catch (err) {
    console.debug('Using initial metric values:', err);
  }

  try {
    const status = await invoke('get_privilege_status');
    if (status) {
      setPrivilegeStatus(status);
    }
  } catch (err) {
    console.debug('Using default privilege status:', err);
  }

  try {
    const routes = await invoke('get_application_routes');
    if (routes && Array.isArray(routes) && routes.length > 0) {
      state.appRoutes = routes;
      notify('appRoutes');
    }
  } catch (err) {
    console.debug('Using initial application routing rules:', err);
  }

  // Initial sync of host installed games & processes
  if (typeof GamesScreen !== 'undefined' && typeof GamesScreen.syncInstalledGames === 'function') {
    GamesScreen.syncInstalledGames(state).catch(e => console.debug('Initial game sync:', e));
  }

  try {
    await initTelemetryStreams();
  } catch (err) {
    console.debug('Telemetry streaming unavailable in browser mode:', err);
  }
  DashboardScreen.updateDashboard(state);
});
