/**
 * History Screen Controller
 */

import { esc } from '../state.js';

export function render(state) {
  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">AUDIT TRAIL</div>
        <h1>Decision history</h1>
        <p>Review profile switches, route decisions, diagnostics and session changes.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="export-history">EXPORT LOG</button>
        <button class="btn btn-quiet" data-action="clear-history">CLEAR</button>
      </div>
    </div>

    <div class="page-panel">
      <div class="panel-header">
        <div>
          <h2>Recent events</h2>
          <div class="panel-sub">Chronological system decision and auto-routing audit trail</div>
        </div>
        <span class="pill">${state.logs.length} EVENTS</span>
      </div>
      <div class="timeline" style="margin-top:10px">
        ${state.logs.length ? state.logs.map(x => `
          <div class="timeline-item">
            <span class="timeline-dot" style="${x.kind === 'red' ? 'background:#ff5259' : ''}"></span>
            <div>
              <p>${esc(x.message)}</p>
              <time>${esc(x.time)} · ${x.kind === 'red' ? 'Action' : 'Information'}</time>
            </div>
          </div>
        `).join('') : `
          <div class="empty-state">
            <strong>No events yet</strong>
            Your optimization decisions will appear here.
          </div>
        `}
      </div>
    </div>
  `;
}
