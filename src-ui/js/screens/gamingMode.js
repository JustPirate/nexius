/**
 * Gaming Mode (Lockdown) Screen Controller
 */

import { esc } from '../state.js';

export const standardAllowCategories = [
  'Selected game',
  'Game launcher',
  'Anti-cheat / helper',
  'Voice chat',
  'Game updater',
  'Platform services'
];

export function render(state) {
  const allowed = Array.isArray(state.allowedApps) ? state.allowedApps : [];
  const customExecutables = allowed.filter(a => !standardAllowCategories.includes(a));
  const blockedCount = Number.isFinite(state.blockedAppCount) ? state.blockedAppCount : 0;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">SESSION CONTROL</div>
        <h1>Gaming Mode</h1>
        <p>Choose exactly which applications and executables may use the network during play.</p>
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
            <h2>Allowed applications &amp; executables</h2>
            <div class="panel-sub">Game categories resolved on backend plus explicit executable names or paths</div>
          </div>
          <span class="pill red" id="modeAllowCount">${allowed.length} ALLOWED</span>
        </div>
        <div class="callout" style="margin:14px 0">
          Strict mode blocks unapproved application traffic. Category entries resolve to live OS executables and custom entries pass directly to native firewall rules.
        </div>
        ${standardAllowCategories.map((app, i) => `
          <label class="allow-row">
            <div class="device-icon">${i === 0 ? '🎮' : i === 1 ? '◈' : i === 2 ? '⬡' : i === 3 ? '◉' : i === 4 ? '↻' : '⚙'}</div>
            <div class="row-main">
              <div class="row-title">${esc(app)}</div>
              <div class="row-sub">${i === 0 ? 'Required · selected game executables' : i === 2 ? 'Anti-cheat services (vgc.exe, EAC, BattlEye)' : i === 3 ? 'Discord / TeamSpeak executables' : 'Resolved to active OS executables'}</div>
            </div>
            <input class="toggle" type="checkbox" data-allow-app="${esc(app)}" ${allowed.includes(app) ? 'checked' : ''} ${i === 0 ? 'disabled' : ''} aria-label="Allow ${esc(app)}">
          </label>
        `).join('')}

        ${customExecutables.map(execName => `
          <div class="allow-row">
            <div class="device-icon">▤</div>
            <div class="row-main">
              <div class="row-title">${esc(execName)}</div>
              <div class="row-sub">Custom executable allowlist entry</div>
            </div>
            <button class="btn btn-quiet btn-sm" data-action="remove-allow-exec" data-exec="${esc(execName)}">REMOVE</button>
          </div>
        `).join('')}

        <div class="inline-actions" style="margin-top:14px">
          <input id="customAllowExecInput" class="page-input" type="text" placeholder="Add executable name or path (e.g. cs2.exe, discord, /usr/bin/mumble)" style="flex:1">
          <button class="btn btn-secondary btn-sm" data-action="add-allow-exec">＋ ADD EXECUTABLE</button>
        </div>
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
          <div class="small muted">Fail-safe watchdog thread releases firewall rules if lease expires or 5s heartbeat stops.</div>
        </div>
        <div class="metric-line"><span>Selected game</span><strong>${esc(state.game || 'Not selected')}</strong></div>
        <div class="metric-line"><span>Allowlist entries</span><strong>${allowed.length}</strong></div>
        <div class="metric-line"><span>Non-allowlisted running processes</span><strong>${blockedCount}</strong></div>
        <hr class="page-divider">
        <button class="btn btn-secondary" style="width:100%" data-action="emergency-unlock">EMERGENCY UNLOCK</button>
        <div class="page-footnote">Emergency unlock unconditionally flushes all firewall rules and restores default routing metrics.</div>
      </section>
    </div>
  `;
}
