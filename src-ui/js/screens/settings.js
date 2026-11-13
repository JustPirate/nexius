/**
 * Settings Screen Controller — Dynamic Settings Registry, Persistence & Config Export/Import
 */

import { esc } from '../state.js';

export const STORAGE_KEY_SETTINGS = 'nexus_net_settings_v1';

export const DEFAULT_SETTINGS = {
  autoDetect: true,
  localAI: true,
  startup: false,
  adaptiveProbes: true,
  anonymize: true,
  notifications: true
};

// Structured registry: [key, title, description, category, defaultVal]
export const settingItems = [
  ['autoDetect', 'Detect games automatically', 'Suggest profiles when a known game starts.', 'Automation', true],
  ['localAI', 'Local-first optimization', 'Keep optimization decisions on this computer.', 'Privacy & AI', true],
  ['startup', 'Launch at system startup', 'Start the background service automatically.', 'System', false],
  ['adaptiveProbes', 'Adaptive network probes', 'Use light measurements while idle and fast ticks during gaming.', 'Engine', true],
  ['anonymize', 'Privacy-conscious telemetry', 'Keep sample data local and avoid payload inspection.', 'Privacy & AI', true],
  ['notifications', 'Desktop notifications', 'Show session and route switch notifications.', 'User Interface', true]
];

const memoryFallback = new Map();

export function getStorage() {
  try {
    if (typeof localStorage !== 'undefined' && localStorage !== null) {
      return localStorage;
    }
  } catch (e) {
    // Restricted environment
  }
  return {
    getItem: key => memoryFallback.get(key) ?? null,
    setItem: (key, val) => memoryFallback.set(key, String(val)),
    removeItem: key => memoryFallback.delete(key),
    clear: () => memoryFallback.clear()
  };
}

export function validateSettings(settings) {
  if (!settings || typeof settings !== 'object') {
    return { ...DEFAULT_SETTINGS };
  }
  const validated = { ...DEFAULT_SETTINGS };
  for (const [key] of settingItems) {
    if (key === '__proto__' || key === 'constructor' || key === 'prototype') continue;
    if (typeof settings[key] === 'boolean') {
      validated[key] = settings[key];
    }
  }
  return validated;
}

export function loadSettings() {
  const storage = getStorage();
  try {
    const raw = storage.getItem(STORAGE_KEY_SETTINGS);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object') {
        return validateSettings(parsed);
      }
    }
  } catch (e) {
    console.warn('[Settings Store] Error reading stored settings:', e);
  }
  return { ...DEFAULT_SETTINGS };
}

export function saveSettings(settings) {
  const storage = getStorage();
  const valid = validateSettings(settings);
  try {
    storage.setItem(STORAGE_KEY_SETTINGS, JSON.stringify(valid));
  } catch (e) {
    console.warn('[Settings Store] Error persisting settings:', e);
  }
  return valid;
}

export function resetSettings() {
  const storage = getStorage();
  const defaults = { ...DEFAULT_SETTINGS };
  try {
    storage.setItem(STORAGE_KEY_SETTINGS, JSON.stringify(defaults));
  } catch (e) {}
  return defaults;
}

export function exportSettingsJson(state) {
  const config = {
    schema: 'nexus-settings-v1',
    version: 1,
    exportedAt: new Date().toISOString(),
    profile: state?.profile || 'Competitive',
    autoRoute: Boolean(state?.auto),
    network: state?.network || 'Wi-Fi',
    settings: validateSettings(state?.settings),
    adapterSettings: {}
  };

  if (state?.adapterSettings && typeof state.adapterSettings === 'object') {
    for (const [k, v] of Object.entries(state.adapterSettings)) {
      if (k !== '__proto__' && k !== 'constructor' && k !== 'prototype' && typeof v === 'string') {
        config.adapterSettings[k] = v;
      }
    }
  }

  return JSON.stringify(config, null, 2);
}

export function importSettingsJson(input) {
  let parsed;
  if (typeof input === 'string') {
    try {
      parsed = JSON.parse(input);
    } catch (e) {
      throw new Error(`Invalid JSON syntax in config file: ${e.message}`);
    }
  } else if (input && typeof input === 'object') {
    parsed = input;
  } else {
    throw new Error('Expected configuration JSON string or object');
  }

  // Defensive validation against prototype pollution
  const result = {
    settings: validateSettings(parsed.settings || parsed),
    adapterSettings: {},
    profile: typeof parsed.profile === 'string' && parsed.profile.length <= 50 ? parsed.profile : 'Competitive',
    autoRoute: typeof parsed.autoRoute === 'boolean' ? parsed.autoRoute : true
  };

  if (parsed.adapterSettings && typeof parsed.adapterSettings === 'object') {
    for (const [k, v] of Object.entries(parsed.adapterSettings)) {
      if (k !== '__proto__' && k !== 'constructor' && k !== 'prototype' && typeof v === 'string') {
        result.adapterSettings[k] = v;
      }
    }
  }

  return result;
}

export function render(state) {
  const currentSettings = state?.settings || DEFAULT_SETTINGS;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">PREFERENCES</div>
        <h1>Settings</h1>
        <p>Configure how Nexus Net behaves. Preferences are persisted locally.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="export-settings">EXPORT CONFIG</button>
        <button class="btn btn-secondary" data-action="trigger-import-settings">IMPORT CONFIG</button>
        <input type="file" id="importConfigFile" accept=".json,application/json" style="display:none">
      </div>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>General</h2>
            <div class="panel-sub">App behavior and optimization preferences</div>
          </div>
        </div>
        ${settingItems.map(([key, title, desc, category]) => `
          <label class="setting-row">
            <div class="row-main">
              <div class="row-title">${esc(title)}</div>
              <div class="row-sub">${esc(desc)} ${category ? `<span class="setting-badge" style="margin-left:6px">${esc(category)}</span>` : ''}</div>
            </div>
            <input class="toggle" type="checkbox" data-setting="${esc(key)}" ${currentSettings[key] ? 'checked' : ''} aria-label="${esc(title)}">
          </label>
        `).join('')}
        <div class="page-footnote">Preferences take effect immediately and apply across desktop runtime sessions.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>System & recovery</h2>
            <div class="panel-sub">Fail-safe configuration & persistent store</div>
          </div>
        </div>
        <div class="metric-line"><span>Interface</span><strong>Tauri v2 Desktop Shell</strong></div>
        <div class="metric-line"><span>Watchdog thread</span><strong>Active (5s heartbeat)</strong></div>
        <div class="metric-line"><span>Firewall hook</span><strong>Native OS dynamic session</strong></div>
        <div class="metric-line"><span>Config storage</span><strong>Local HTML5 Persistent Store</strong></div>
        <div class="callout" style="margin:14px 0">
          Emergency unlock and watchdog safety mechanisms ensure network metrics and firewall rules are always restored safely.
        </div>
        <button class="btn btn-quiet" data-action="reset-settings">RESTORE PREFERENCES</button>
      </section>
    </div>
  `;
}
