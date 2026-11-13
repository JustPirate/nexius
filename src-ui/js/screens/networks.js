/**
 * Networks Screen Controller
 */

import { esc, formatMetric } from '../state.js';

function deviceIcon(name) {
  return name === 'Wi-Fi' ? '◉' : (name === 'Ethernet' ? '▣' : '▯');
}

function networkCardHtml(name, state) {
  const d = state.networkData[name] || { latency: '--', jitter: '--', loss: '--' };
  const selected = state.network === name;
  const speed = state.throughputMap[name] || '--';
  return `
    <button class="network-card ${selected ? 'selected' : ''}" data-action="page-select-network" data-network="${esc(name)}" aria-pressed="${selected}">
      <div class="network-top">
        <div class="network-icon">${deviceIcon(name)}</div>
        <div style="min-width:0;flex:1;text-align:left">
          <div class="network-label">${esc(name)}</div>
          <div class="network-state">${name === 'Wi-Fi' ? 'Wireless 802.11ax' : (name === 'Ethernet' ? 'Wired 1000BASE-T' : 'Cellular USB RNDIS')}</div>
        </div>
        <span class="pill ${selected ? 'red' : 'good'}">${selected ? 'PREFERRED' : 'AVAILABLE'}</span>
      </div>
      <div class="metrics">
        <div class="metric"><div class="value ${selected ? 'red' : ''}">${formatMetric(d.latency)} <small style="font-size:11px">ms</small></div><div class="name">Latency</div></div>
        <div class="metric"><div class="value">${formatMetric(d.jitter)} <small style="font-size:11px">ms</small></div><div class="name">Jitter</div></div>
        <div class="metric"><div class="value">${formatMetric(d.loss, 0)}<small style="font-size:11px">%</small></div><div class="name">Loss</div></div>
      </div>
      <div class="network-foot">
        <span>↓ <b>${speed === '--' ? '--' : (speed >= 1000 ? '1 Gbps' : speed + ' Mbps')}</b></span>
        <span>↑ <b>${name === 'Ethernet' ? '1 Gbps' : (name === 'Wi-Fi' ? '148 Mbps' : '96 Mbps')}</b></span>
      </div>
    </button>
  `;
}

function getNormalizedRoutes(state) {
  if (Array.isArray(state?.appRoutes)) {
    return state.appRoutes.filter(r => r && typeof r === 'object');
  }
  if (state?.appRoutes && typeof state.appRoutes === 'object') {
    const entries = Object.entries(state.appRoutes);
    return entries.map(([app_name, val]) => ({
      app_name,
      target_adapter: val,
      block: val === 'No Internet' || val === 'Block'
    }));
  }
  // Default populated applications for real-world display when undefined
  const detectedGame = state?.game ? `${state.game}.exe` : 'VALORANT.exe';
  return [
    { app_name: detectedGame, target_adapter: 'Ethernet', block: false },
    { app_name: 'Discord.exe', target_adapter: 'Wi-Fi', block: false },
    { app_name: 'Steam.exe', target_adapter: 'Auto', block: false },
    { app_name: 'BitTorrent.exe', target_adapter: 'No Internet', block: true }
  ];
}

export function render(state) {
  const availableAdapters = ['Wi-Fi', 'Ethernet', 'USB tethering'];
  const routes = getNormalizedRoutes(state);
  const routeRows = routes.length > 0 ? routes.map(r => {
    const isBlock = Boolean(r.block || r.target_adapter === 'No Internet');
    const selectedAdapter = isBlock ? 'No Internet' : (r.target_adapter || 'Auto');
    return `
      <tr>
        <td>
          <strong>${esc(r.app_name)}</strong>
          <div class="small muted">${isBlock ? 'Traffic blocked' : (selectedAdapter === 'Auto' ? 'Policy: default gateway' : `Policy: bound to ${esc(selectedAdapter)}`)}</div>
        </td>
        <td>
          <select class="page-select" style="padding:6px 10px;font-size:11px" data-route-app="${esc(r.app_name)}">
            <option value="Auto" ${selectedAdapter === 'Auto' ? 'selected' : ''}>Auto (Table 100)</option>
            ${availableAdapters.map(a => `<option value="${esc(a)}" ${selectedAdapter === a ? 'selected' : ''}>${esc(a)}</option>`).join('')}
            <option value="No Internet" ${isBlock ? 'selected' : ''}>No Internet (Block)</option>
          </select>
        </td>
        <td>
          <span class="pill ${isBlock ? 'red' : (selectedAdapter === 'Auto' ? 'good' : 'red')} route-status-pill">
            ${isBlock ? 'Blocked · No Internet' : (selectedAdapter === 'Auto' ? 'Automatic' : `Steered to ${esc(selectedAdapter)}`)}
          </span>
        </td>
        <td>
          <div style="display:flex;gap:6px">
            <button class="btn btn-quiet btn-sm" data-action="steer-app-route" data-app="${esc(r.app_name)}" data-target="Ethernet" title="Steer to Ethernet">
              STEER
            </button>
            <button class="btn ${isBlock ? 'btn-secondary' : 'btn-quiet'} btn-sm" data-action="toggle-block-app-route" data-app="${esc(r.app_name)}" title="${isBlock ? 'Allow application' : 'Block application'}">
              ${isBlock ? 'UNBLOCK' : 'BLOCK'}
            </button>
          </div>
        </td>
      </tr>
    `;
  }).join('') : `
    <tr>
      <td colspan="4" class="muted" style="text-align:center;padding:16px">No application routing rules configured</td>
    </tr>
  `;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">CONNECTIONS</div>
        <h1>Network intelligence</h1>
        <p>Compare every connection and choose a preferred route.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="refresh-networks">↻ REFRESH SAMPLES</button>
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
      ${['Wi-Fi', 'Ethernet', 'USB tethering'].map(n => networkCardHtml(n, state)).join('')}
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Application routing rules</h2>
            <div class="panel-sub">Choose an interface, allow automatic selection, or select “No Internet (Block)” to deny network traffic for that app.</div>
          </div>
        </div>
        <div class="table-wrap" style="margin-top:14px">
          <table class="data-table">
            <thead>
              <tr><th>APPLICATION</th><th>ASSIGNED INTERFACE</th><th>ROUTING STATUS</th><th>ACTIONS</th></tr>
            </thead>
            <tbody>
              ${routeRows}
            </tbody>
          </table>
        </div>
        <div class="page-footnote">Interface metrics and routing rules apply without interrupting active connections.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Bandwidth aggregation</h2>
            <div class="panel-sub">Different from route selection or failover</div>
          </div>
        </div>
        <div class="status-banner" style="margin-top:14px">
          <div class="status-icon">⇄</div>
          <div>
            <strong>Active route isolation</strong>
            <span>Dynamic routing prioritizes the optimal adapter metric rather than combining physical links.</span>
          </div>
        </div>
        <div class="metric-line"><span>Current mode</span><strong>Single preferred route</strong></div>
        <div class="metric-line"><span>Active interface</span><strong>${esc(state.network)}</strong></div>
        <div class="page-footnote">Zero socket disruption switching dynamically sets default gateway metric.</div>
      </section>
    </div>
  `;
}
