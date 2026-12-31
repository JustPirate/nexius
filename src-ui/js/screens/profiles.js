/**
 * Profiles Screen Controller
 */

import { esc } from '../state.js';

export const profileDetails = {
  'Competitive': {
    desc: 'Lowest stable latency with strict session controls.',
    rules: 'Latency-first route scoring',
    lock: 'Optional allowlist lockdown',
    icon: '⚡'
  },
  'Balanced': {
    desc: 'A practical balance of gaming performance, reliability and background access.',
    rules: 'Stability-first route scoring',
    lock: 'Lockdown off by default',
    icon: '◈'
  },
  'Download': {
    desc: 'Favor throughput and keep gaming traffic from being crowded out.',
    rules: 'Throughput-first route scoring',
    lock: 'Background downloads permitted',
    icon: '⇩'
  },
  'Custom': {
    desc: 'Your own combination of route, traffic and session rules.',
    rules: 'User-defined',
    lock: 'User-defined',
    icon: '⚙'
  }
};

export function normalizeProfile(profile) {
  if (typeof profile === 'string') {
    const trimmed = profile.trim();
    const match = Object.keys(profileDetails).find(
      name => name.toLowerCase() === trimmed.toLowerCase()
    );
    if (match) return match;
  }
  return 'Competitive';
}

export function render(state) {
  const activeProfile = normalizeProfile(state.profile);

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
          <button class="btn ${activeProfile === name ? 'btn-secondary' : 'btn-primary'} btn-sm" data-action="apply-profile" data-profile="${esc(name)}">
            ${activeProfile === name ? 'CURRENT PROFILE' : 'APPLY PROFILE'}
          </button>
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
        <div class="metric-line"><span>Preferred network</span><strong>${esc(state.network || 'None selected')}</strong></div>
        <div class="metric-line"><span>Auto route</span><strong>${state.auto ? 'Enabled' : 'Disabled'}</strong></div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Custom profile</h2>
            <div class="panel-sub">Persist current settings as a named JSON profile</div>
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
