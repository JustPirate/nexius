/**
 * Adapter Center Screen Controller
 */

import { esc } from '../state.js';

export function render(state) {
  const props = Array.isArray(state.adapterProperties) ? state.adapterProperties : [];
  const hasPending = Object.keys(state.pendingAdapterSettings || {}).length > 0;
  const writableCount = props.filter(p => p.writable).length;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">DEVICE CONTROL</div>
        <h1>Adapter Center</h1>
        <p>Inspect and tune OS-supported properties for ${esc(state.network || 'the active adapter')}.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="scan-adapter">⌕ SCAN CAPABILITIES</button>
      </div>
    </div>

    <div class="status-banner">
      <div class="status-icon">⌁</div>
      <div style="flex:1">
        <strong>Hardware Abstraction Layer active</strong>
        <span>${state.network ? `Target adapter: ${esc(state.network)} (${props.length} properties discovered, ${writableCount} writable)` : 'Select a network adapter to inspect its OS properties.'}</span>
      </div>
      <span class="pill ${props.length ? 'good' : ''}">${props.length ? 'SCANNED' : 'NOT SCANNED'}</span>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Adapter capabilities &amp; properties</h2>
            <div class="panel-sub">Live properties returned by the OS Hardware Abstraction Layer</div>
          </div>
        </div>
        <label class="page-search" style="margin:14px 0;width:100%;max-width:none">
          <span>⌕</span>
          <input id="adapterSearch" type="search" placeholder="Search discovered properties…">
        </label>
        <div class="page-grid-2" id="adapterSettingGrid">
          ${props.length ? props.map(prop => {
            const currentVal = state.pendingAdapterSettings?.[prop.key] ?? prop.value;
            const searchKey = `${prop.label} ${prop.description} ${prop.category} ${prop.key}`.toLowerCase();
            const hasOptions = Array.isArray(prop.options) && prop.options.length > 0;
            return `
              <div class="setting-item adapter-setting" data-setting-search="${esc(searchKey)}">
                <div class="setting-item-top">
                  <div>
                    <h3>${esc(prop.label)}</h3>
                    <p>${esc(prop.description)}</p>
                  </div>
                  <span class="setting-badge">${prop.writable ? esc(prop.category || 'Writable') : 'Read-only'}</span>
                </div>
                ${prop.writable && hasOptions ? `
                  <select data-adapter-key="${esc(prop.key)}" aria-label="${esc(prop.label)}">
                    ${prop.options.map(opt => `
                      <option value="${esc(opt)}" ${currentVal === opt ? 'selected' : ''}>${esc(opt)}</option>
                    `).join('')}
                  </select>
                ` : `
                  <div class="metric-line" style="margin:4px 0 0">
                    <span>Current value</span>
                    <strong>${esc(currentVal || '—')}</strong>
                  </div>
                `}
              </div>
            `;
          }).join('') : `
            <div class="empty-state" style="grid-column:1 / -1">
              <strong>No adapter properties loaded</strong>
              Click SCAN CAPABILITIES to query live driver and kernel settings for ${esc(state.network || 'the selected adapter')}.
            </div>
          `}
        </div>
        <div class="inline-actions" style="margin-top:15px">
          <button class="btn btn-primary" data-action="apply-adapter" ${!hasPending ? 'disabled' : ''}>APPLY CHANGES</button>
          <button class="btn btn-quiet" data-action="reset-adapter" ${!state.network ? 'disabled' : ''}>RESTORE DEFAULTS</button>
        </div>
        <div class="page-footnote">Applies OS-supported adapter properties via PowerShell NetAdapter on Windows or sysfs/iw on Linux.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Tuning guidance</h2>
            <div class="panel-sub">Platform-accurate capability behavior</div>
          </div>
        </div>
        <div class="device-row">
          <div class="device-icon">⌁</div>
          <div class="row-main">
            <div class="row-title">Wi-Fi power management</div>
            <div class="row-sub">Disabling Wi-Fi power saving avoids radio sleep latency spikes where supported by the driver.</div>
          </div>
        </div>
        <div class="device-row">
          <div class="device-icon">◉</div>
          <div class="row-main">
            <div class="row-title">Read-only hardware metrics</div>
            <div class="row-sub">Driver-locked capabilities (link speed, regulatory domain, hardware MTU bounds) are shown read-only.</div>
          </div>
        </div>
        <div class="callout" style="margin-top:12px">
          Every property change is validated and applied directly by the backend AdapterTuner; failures are reported without silent fallbacks.
        </div>
      </section>
    </div>
  `;
}
