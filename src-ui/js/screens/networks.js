/**
 * Networks Screen Controller
 */

import { esc } from '../state.js';

function deviceIcon(adapter) {
  if (adapter.is_wireless) return '◉';
  if (adapter.adapter_type === 'Cellular') return '▯';
  return '▣';
}

function formatLinkSpeed(mbps) {
  if (!Number.isFinite(mbps) || mbps <= 0) return '—';
  if (mbps >= 1000) {
    const gbps = mbps / 1000;
    return `${Number.isInteger(gbps) ? gbps : gbps.toFixed(1)} Gbps`;
  }
  return `${Math.round(mbps)} Mbps`;
}

function formatByteRate(bytesPerSec) {
  if (!Number.isFinite(bytesPerSec) || bytesPerSec <= 0) return '0 Kbps';
  const bps = bytesPerSec * 8;
  if (bps >= 1_000_000_000) return `${(bps / 1_000_000_000).toFixed(2)} Gbps`;
  if (bps >= 1_000_000) return `${(bps / 1_000_000).toFixed(1)} Mbps`;
  return `${Math.round(bps / 1000)} Kbps`;
}

function networkCardHtml(adapter, state) {
  const name = adapter.name;
  const d = state.networkData?.[name];
  const hasMetrics = Boolean(d && Number.isFinite(d.latency));
  const selected = state.network === name;
  const linkSpeed = formatLinkSpeed(adapter.link_speed_mbps);
  const rxRate = d && Number.isFinite(d.bytes_rx_sec) ? formatByteRate(d.bytes_rx_sec) : '—';
  const txRate = d && Number.isFinite(d.bytes_tx_sec) ? formatByteRate(d.bytes_tx_sec) : '—';

  const pillClass = selected ? 'red' : (adapter.is_up ? 'good' : '');
  const pillLabel = selected ? 'PREFERRED' : (adapter.is_up ? 'AVAILABLE' : 'DOWN');

  return `
    <button class="network-card ${selected ? 'selected' : ''}" data-action="page-select-network" data-network="${esc(name)}" aria-pressed="${selected}">
      <div class="network-top">
        <div class="network-icon">${deviceIcon(adapter)}</div>
        <div style="min-width:0;flex:1;text-align:left">
          <div class="network-label">${esc(name)}</div>
          <div class="network-state">${esc(adapter.display_name || adapter.id)} · metric ${adapter.current_metric}</div>
        </div>
        <span class="pill ${pillClass}">${pillLabel}</span>
      </div>
      <div class="metrics">
        <div class="metric"><div class="value ${selected ? 'red' : ''}">${hasMetrics ? `${d.latency} <small style="font-size:11px">ms</small>` : '—'}</div><div class="name">Latency</div></div>
        <div class="metric"><div class="value">${hasMetrics ? `${d.jitter} <small style="font-size:11px">ms</small>` : '—'}</div><div class="name">Jitter</div></div>
        <div class="metric"><div class="value">${hasMetrics ? `${d.loss}<small style="font-size:11px">%</small>` : '—'}</div><div class="name">Loss</div></div>
      </div>
      <div class="network-foot">
        <span>Link <b>${linkSpeed}</b></span>
        <span>↓ <b>${rxRate}</b> · ↑ <b>${txRate}</b></span>
      </div>
    </button>
  `;
}

export function render(state) {
  const adapters = Array.isArray(state.adapters) ? state.adapters : [];
  const activeAdapter = adapters.find(a => a.name === state.network);

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">CONNECTIONS</div>
        <h1>Network intelligence</h1>
        <p>Compare live physical interfaces and select a preferred gateway route.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="refresh-networks">↻ REFRESH ADAPTERS</button>
      </div>
    </div>

    <div class="page-toolbar">
      <button class="btn ${state.auto ? 'btn-primary' : 'btn-secondary'}" data-action="toggle-auto-route">
        AUTO ROUTE ${state.auto ? 'ON' : 'OFF'}
      </button>
      <span class="pill ${state.auto ? 'good' : ''}">
        ${state.auto ? 'AUTOMATIC SELECTION' : 'MANUAL PREFERENCE'}
      </span>
    </div>

    <div class="network-grid">
      ${adapters.length
        ? adapters.map(a => networkCardHtml(a, state)).join('')
        : `<div class="empty-state" style="grid-column:1 / -1">
             <strong>No physical network adapters detected</strong>
             Click REFRESH ADAPTERS to re-enumerate OS network interfaces.
           </div>`
      }
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Interface telemetry &amp; gateway details</h2>
            <div class="panel-sub">Real OS adapter enumeration and kernel route metrics</div>
          </div>
        </div>
        <div class="table-wrap" style="margin-top:14px">
          <table class="data-table">
            <thead>
              <tr><th>ADAPTER</th><th>IP ADDRESS</th><th>GATEWAY</th><th>METRIC</th><th>STATUS</th></tr>
            </thead>
            <tbody>
              ${adapters.length ? adapters.map(a => `
                <tr>
                  <td><strong>${esc(a.name)}</strong><div class="small muted">${esc(a.id)}</div></td>
                  <td>${esc((a.ip_addresses && a.ip_addresses[0]) || a.ip_address || '—')}</td>
                  <td>${esc(a.gateway || '—')}</td>
                  <td>${a.current_metric}</td>
                  <td><span class="pill ${a.is_up ? 'good' : ''}">${a.is_up ? 'UP' : 'DOWN'}</span></td>
                </tr>
              `).join('') : `
                <tr><td colspan="5" class="muted">No physical adapters enumerated.</td></tr>
              `}
            </tbody>
          </table>
        </div>
        <div class="page-footnote">Per-application network isolation is enforced via native OS firewall rules in Gaming Mode.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Route steering</h2>
            <div class="panel-sub">Interface metric prioritization</div>
          </div>
        </div>
        <div class="status-banner" style="margin-top:14px">
          <div class="status-icon">⇄</div>
          <div>
            <strong>Active route isolation</strong>
            <span>Dynamic routing prioritizes the optimal adapter metric rather than combining physical links.</span>
          </div>
        </div>
        <div class="metric-line"><span>Current mode</span><strong>${state.auto ? 'Automatic route selection' : 'Manual preferred route'}</strong></div>
        <div class="metric-line"><span>Active interface</span><strong>${esc(state.network || 'None selected')}</strong></div>
        <div class="metric-line"><span>Gateway</span><strong>${esc(activeAdapter?.gateway || '—')}</strong></div>
        <div class="page-footnote">Zero socket disruption switching dynamically adjusts OS default gateway metrics.</div>
      </section>
    </div>
  `;
}
