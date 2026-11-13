/**
 * Profiles Screen Controller — Dynamic Profile Rules Store & Concrete Tuning Rules
 */

import { esc } from '../state.js';

export const STORAGE_KEY_PROFILES = 'nexus_profile_rules_store';

export const INITIAL_PROFILE_DETAILS = {
  'Competitive': {
    desc: 'Lowest stable latency with strict session controls.',
    rules: 'Latency-first route scoring',
    lock: 'Optional allowlist lockdown',
    icon: '⚡',
    isCustom: false,
    config: {
      optimizerGoal: 'latency',
      lockdown: true,
      maxJitterMs: 2.0,
      maxLossPct: 0.2,
      probeIntervalMs: 1500,
      enforceRouteMetric: true
    }
  },
  'Balanced': {
    desc: 'A practical balance of gaming performance, reliability and background access.',
    rules: 'Stability-first route scoring',
    lock: 'Lockdown off by default',
    icon: '◈',
    isCustom: false,
    config: {
      optimizerGoal: 'balanced',
      lockdown: false,
      maxJitterMs: 5.0,
      maxLossPct: 1.0,
      probeIntervalMs: 2500,
      enforceRouteMetric: true
    }
  },
  'Download': {
    desc: 'Favor throughput and keep gaming traffic from being crowded out.',
    rules: 'Throughput-first route scoring',
    lock: 'Background downloads permitted',
    icon: '⇩',
    isCustom: false,
    config: {
      optimizerGoal: 'throughput',
      lockdown: false,
      maxJitterMs: 15.0,
      maxLossPct: 2.5,
      probeIntervalMs: 5000,
      enforceRouteMetric: false
    }
  },
  'Custom': {
    desc: 'Your own combination of route, traffic and session rules.',
    rules: 'User-defined',
    lock: 'User-defined',
    icon: '⚙',
    isCustom: false,
    config: {
      optimizerGoal: 'stability',
      lockdown: false,
      maxJitterMs: 4.0,
      maxLossPct: 1.0,
      probeIntervalMs: 2000,
      enforceRouteMetric: true
    }
  }
};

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

export const profileDetails = {};

export function loadProfileDetails() {
  const storage = getStorage();
  try {
    const raw = storage.getItem(STORAGE_KEY_PROFILES);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object') {
        const merged = { ...INITIAL_PROFILE_DETAILS };
        for (const [k, v] of Object.entries(parsed)) {
          if (v && typeof v === 'object') {
            merged[k] = { ...v, config: { ...(v.config || {}) } };
          }
        }
        for (const k of Object.keys(profileDetails)) delete profileDetails[k];
        Object.assign(profileDetails, merged);
        return { ...profileDetails };
      }
    }
  } catch (e) {
    console.warn('[Profiles Store] Error parsing stored profiles:', e);
  }

  // Fallback to baseline
  for (const k of Object.keys(profileDetails)) delete profileDetails[k];
  Object.assign(profileDetails, JSON.parse(JSON.stringify(INITIAL_PROFILE_DETAILS)));
  try {
    storage.setItem(STORAGE_KEY_PROFILES, JSON.stringify(profileDetails));
  } catch (e) {}
  return { ...profileDetails };
}

export function saveProfileDetails(store) {
  const storage = getStorage();
  const copy = { ...store };
  for (const k of Object.keys(profileDetails)) delete profileDetails[k];
  Object.assign(profileDetails, copy);
  try {
    storage.setItem(STORAGE_KEY_PROFILES, JSON.stringify(profileDetails));
  } catch (e) {
    console.warn('[Profiles Store] Error persisting profiles:', e);
  }
  return { ...profileDetails };
}

export function getProfileDetails() {
  return { ...profileDetails };
}

export function getProfileRuleConfig(name) {
  return profileDetails[name]?.config ? { ...profileDetails[name].config } : null;
}

export function saveCustomProfile(name, configOrSettings) {
  if (!name || typeof name !== 'string') {
    throw new Error('Profile name is required');
  }
  const cleanName = name.trim();
  if (cleanName.length === 0 || cleanName.length > 50) {
    throw new Error('Profile name must be between 1 and 50 characters');
  }

  const rawConfig = configOrSettings?.config || configOrSettings || {};
  const goal = (rawConfig.optimizerGoal || 'latency').toLowerCase();
  const validGoals = ['latency', 'balanced', 'throughput', 'stability'];
  const optimizerGoal = validGoals.includes(goal) ? goal : 'latency';

  const entry = {
    desc: configOrSettings?.desc || `Custom profile configured with ${optimizerGoal} optimization goal.`,
    rules: `${optimizerGoal.charAt(0).toUpperCase() + optimizerGoal.slice(1)}-first route scoring`,
    lock: rawConfig.lockdown ? 'Strict allowlist lockdown' : 'Standard traffic policy',
    icon: '⚙',
    isCustom: true,
    config: {
      optimizerGoal,
      lockdown: Boolean(rawConfig.lockdown),
      maxJitterMs: Number(rawConfig.maxJitterMs) || 3.0,
      maxLossPct: Number(rawConfig.maxLossPct) || 0.5,
      probeIntervalMs: Number(rawConfig.probeIntervalMs) || 2000,
      enforceRouteMetric: rawConfig.enforceRouteMetric ?? true
    }
  };

  // If overriding a built-in profile name, preserve isCustom = false and icon
  if (INITIAL_PROFILE_DETAILS[cleanName]) {
    entry.isCustom = false;
    entry.icon = INITIAL_PROFILE_DETAILS[cleanName].icon;
  }

  profileDetails[cleanName] = entry;
  saveProfileDetails(profileDetails);
  return entry;
}

export function deleteCustomProfile(name) {
  if (!name || typeof name !== 'string') return false;
  const cleanName = name.trim();

  // Built-in protection
  const builtIns = Object.keys(INITIAL_PROFILE_DETAILS);
  if (builtIns.includes(cleanName)) {
    throw new Error(`Cannot delete built-in profile preset: "${cleanName}"`);
  }

  if (profileDetails[cleanName]) {
    delete profileDetails[cleanName];
    saveProfileDetails(profileDetails);
    return true;
  }

  return false;
}

export function resetProfileDetails() {
  const resetDict = JSON.parse(JSON.stringify(INITIAL_PROFILE_DETAILS));
  saveProfileDetails(resetDict);
  return { ...profileDetails };
}

// Auto-seed on load
loadProfileDetails();

export function render(state) {
  const activeProfile = state?.profile || 'Competitive';

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">OPTIMIZATION</div>
        <h1>Profiles</h1>
        <p>Pick how the optimizer should balance latency, stability and throughput.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="save-profile">SAVE CURRENT AS CUSTOM</button>
      </div>
    </div>

    <div class="page-grid four">
      ${Object.entries(profileDetails).map(([name, p]) => `
        <article class="profile-card ${activeProfile === name ? 'selected' : ''}">
          <div class="device-icon" style="font-size:20px">${p.icon}</div>
          <div class="game-title-row">
            <h3>${esc(name)}</h3>
            ${activeProfile === name ? '<span class="pill red">ACTIVE</span>' : ''}
          </div>
          <p>${esc(p.desc)}</p>
          <div class="metric-line"><span>Routing</span><strong>${esc(p.rules)}</strong></div>
          <div class="metric-line"><span>Lockdown</span><strong>${esc(p.lock)}</strong></div>
          <div class="metric-line"><span>Goal</span><span class="pill">${esc(p.config?.optimizerGoal?.toUpperCase() || 'BALANCED')}</span></div>
          <div class="inline-actions" style="margin-top:auto">
            <button class="btn ${activeProfile === name ? 'btn-secondary' : 'btn-primary'} btn-sm" data-action="apply-profile" data-profile="${esc(name)}">
              ${activeProfile === name ? 'CURRENT PROFILE' : 'APPLY PROFILE'}
            </button>
            ${p.isCustom ? `
              <button class="btn btn-quiet btn-sm" data-action="delete-profile" data-profile="${esc(name)}">
                DELETE
              </button>
            ` : ''}
          </div>
        </article>
      `).join('')}
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Profile behavior</h2>
            <div class="panel-sub">Active profile settings summary</div>
          </div>
        </div>
        <div class="metric-line"><span>Selected profile</span><strong>${esc(activeProfile)}</strong></div>
        <div class="metric-line"><span>Preferred network</span><strong>${esc(state?.network || 'Wi-Fi')}</strong></div>
        <div class="metric-line"><span>Auto route</span><strong>${state?.auto ? 'Enabled' : 'Disabled'}</strong></div>
        <div class="metric-line"><span>Max Jitter Threshold</span><strong>${profileDetails[activeProfile]?.config?.maxJitterMs ? profileDetails[activeProfile].config.maxJitterMs + ' ms' : 'Adaptive'}</strong></div>
        <div class="metric-line"><span>Max Loss Threshold</span><strong>${profileDetails[activeProfile]?.config?.maxLossPct ? profileDetails[activeProfile].config.maxLossPct + '%' : 'Adaptive'}</strong></div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Custom profile</h2>
            <div class="panel-sub">Use current settings as a starting point</div>
          </div>
        </div>
        <div class="field">
          <label for="customProfileName">PROFILE NAME</label>
          <input id="customProfileName" class="page-input" placeholder="My gaming profile" value="Custom Gaming">
        </div>
        <button class="btn btn-primary" data-action="save-profile">SAVE CUSTOM PROFILE</button>
      </section>
    </div>
  `;
}
