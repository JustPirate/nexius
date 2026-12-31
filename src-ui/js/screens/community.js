/**
 * Community & Saved Profiles Screen Controller
 */

import { esc } from '../state.js';

export function render(state) {
  const profiles = Array.isArray(state.savedProfiles) ? state.savedProfiles : [];
  const details = state.selectedProfileDetails;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">LOCAL PROFILE CATALOG</div>
        <h1>Saved &amp; Community Profiles</h1>
        <p>Import, inspect, apply, and remove local JSON game profiles with explicit executable allowlists.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="refresh-saved-profiles">↻ REFRESH PROFILES</button>
      </div>
    </div>

    <div class="callout" style="margin-bottom:14px">
      Security rule: imported JSON profiles must declare explicit target executables and suggested allowlists. Review all entries before enabling Gaming Lockdown.
    </div>

    <section class="page-panel" style="margin-bottom:14px">
      <div class="panel-header">
        <div>
          <h2>Import profile JSON</h2>
          <div class="panel-sub">Paste a profile JSON document matching the SavedProfile schema to validate and store locally</div>
        </div>
      </div>
      <div class="field">
        <label for="profileJsonInput">PROFILE JSON</label>
        <textarea id="profileJsonInput" placeholder='{"name":"My CS2 Profile","version":"1.0.0","game":"Counter-Strike 2","target_executables":["cs2","cs2.exe"],"recommended_objective":"latency","suggested_allowlist":["Selected game","Voice chat"],"author":"Local user","verified":false}'></textarea>
      </div>
      <div class="inline-actions">
        <button class="btn btn-primary btn-sm" data-action="import-profile-json">IMPORT PROFILE JSON</button>
      </div>
    </section>

    ${details ? `
      <section class="page-panel" style="margin-bottom:14px">
        <div class="panel-header">
          <div>
            <h2>Profile details: ${esc(details.name)}</h2>
            <div class="panel-sub">Game: ${esc(details.game)} · Version ${esc(details.version)} · Author: ${esc(details.author)}</div>
          </div>
          <button class="btn btn-quiet btn-sm" data-action="close-profile-details">CLOSE</button>
        </div>
        <div class="metric-line"><span>Recommended objective</span><strong>${esc(details.recommended_objective)}</strong></div>
        <div class="metric-line"><span>Target executables</span><strong>${esc((details.target_executables || []).join(', ') || 'None specified')}</strong></div>
        <div class="metric-line"><span>Suggested allowlist</span><strong>${esc((details.suggested_allowlist || []).join(', ') || 'None specified')}</strong></div>
        <div class="metric-line"><span>Verification status</span><strong>${details.verified ? 'Reviewed' : 'Local / Unverified'}</strong></div>
      </section>
    ` : ''}

    <div class="page-grid three">
      ${profiles.length ? profiles.map(p => `
        <article class="profile-card">
          <div class="game-title-row">
            <span class="setting-badge">${esc(p.game)}</span>
            <span class="pill ${p.verified ? 'good' : 'red'}">${p.verified ? 'REVIEWED' : 'LOCAL'}</span>
          </div>
          <h3>${esc(p.name)}</h3>
          <p>Objective: ${esc(p.recommended_objective)} · ${(p.target_executables || []).length} target executables</p>
          <div class="metric-line"><span>Version</span><strong>${esc(p.version)}</strong></div>
          <div class="metric-line"><span>Author</span><strong>${esc(p.author)}</strong></div>
          <div class="inline-actions">
            <button class="btn btn-primary btn-sm" data-action="apply-saved-profile" data-saved-profile="${esc(p.name)}">APPLY</button>
            <button class="btn btn-quiet btn-sm" data-action="saved-profile-details" data-saved-profile="${esc(p.name)}">DETAILS</button>
            <button class="btn btn-quiet btn-sm" data-action="delete-saved-profile" data-saved-profile="${esc(p.name)}">DELETE</button>
          </div>
        </article>
      `).join('') : `
        <div class="empty-state" style="grid-column:1 / -1">
          <strong>No saved profiles stored locally</strong>
          Import a JSON profile above to save and apply custom game allowlists and routing objectives.
        </div>
      `}
    </div>
    <div class="page-footnote">Profiles are persisted locally as JSON files under your Nexus Net configuration directory.</div>
  `;
}
