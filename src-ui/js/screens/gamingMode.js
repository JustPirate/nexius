/**
 * Gaming Mode (Lockdown) Screen Controller
 */

import { esc } from '../state.js';

export function render(state) {
  const candidates = [
    'Selected game',
    'Game launcher',
    'Anti-cheat / helper',
    'Voice chat',
    'Game updater',
    'Platform services'
  ];
  const allowed = state.allowedApps;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">SESSION CONTROL</div>
        <h1>Gaming Mode</h1>
        <p>Choose exactly which applications may use the network during play.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="start-session">START / REVIEW SESSION</button>
      </div>
    </div>

    <div class="status-banner">
      <div class="status-icon">⬟</div>
      <div style="flex:1">
        <strong>${state.lockdown ? 'Gaming Lockdown is active' : 'Gaming Lockdown is off'}</strong>
        <span>${state.lockdown ? 'Strict traffic isolation active — only allowlisted processes may access the network.' : 'Review the allowlist before turning on strict mode.'}</span>
      </div>
      <button class="btn ${state.lockdown ? 'btn-secondary' : 'btn-primary'}" data-action="toggle-lockdown-page">
        ${state.lockdown ? 'DISABLE LOCKDOWN' : 'ENABLE LOCKDOWN'}
      </button>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Allowed applications</h2>
            <div class="panel-sub">Required game processes and optional helpers</div>
          </div>
          <span class="pill red" id="modeAllowCount">${allowed.length} ALLOWED</span>
        </div>
        <div class="callout" style="margin:14px 0">
          Strict mode blocks unapproved application traffic. All traffic outside this allowlist is filtered by native firewall rules.
        </div>
        ${candidates.map((app, i) => `
          <label class="allow-row">
            <div class="device-icon">${i === 0 ? '🎮' : i === 1 ? '◈' : i === 2 ? '⬡' : i === 3 ? '◉' : i === 4 ? '↻' : '⚙'}</div>
            <div class="row-main">
              <div class="row-title">${esc(app)}</div>
              <div class="row-sub">${i === 0 ? 'Required · selected game' : i === 2 ? 'Verify for the chosen game' : i === 3 ? 'Optional communication app' : 'Optional dependency'}</div>
            </div>
            <input class="toggle" type="checkbox" data-allow-app="${esc(app)}" ${allowed.includes(app) ? 'checked' : ''} ${i === 0 ? 'disabled' : ''} aria-label="Allow ${esc(app)}">
          </label>
        `).join('')}
        <div class="page-footnote">Kernel firewall filtering protects against background network contention.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Session safety</h2>
            <div class="panel-sub">Controls for fail-safe watchdog and recovery</div>
          </div>
        </div>
        <div class="field">
          <label for="timeoutSelect">SAFETY TIMEOUT</label>
          <select id="timeoutSelect" class="page-select">
            <option value="5" ${state.timeout === 5 ? 'selected' : ''}>5 minutes</option>
            <option value="15" ${state.timeout === 15 ? 'selected' : ''}>15 minutes</option>
            <option value="30" ${state.timeout === 30 ? 'selected' : ''}>30 minutes</option>
            <option value="60" ${state.timeout === 60 ? 'selected' : ''}>60 minutes</option>
            <option value="0" ${state.timeout === 0 ? 'selected' : ''}>No automatic timeout</option>
          </select>
          <div class="small muted">Fail-safe watchdog thread releases firewall rules if lease expires or application terminates.</div>
        </div>
        <div class="metric-line"><span>Selected game</span><strong>${esc(state.game || 'Not selected')}</strong></div>
        <div class="metric-line"><span>Applications allowed</span><strong>${state.allowedApps.length}</strong></div>
        <div class="metric-line"><span>Other apps</span><strong>${Math.max(0, 15 - state.allowedApps.length)} blocked (estimate)</strong></div>
        <hr class="page-divider">
        <button class="btn btn-secondary" style="width:100%" data-action="emergency-unlock">EMERGENCY UNLOCK</button>
        <div class="page-footnote">Emergency unlock unconditionally flushes all firewall rules and restores default routing metrics.</div>
      </section>
    </div>
  `;
}
