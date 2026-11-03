/**
 * Networks Screen Controller
 */

import { esc } from '../state.js';

function deviceIcon(name) {
  return name === 'Wi-Fi' ? '◉' : (name === 'Ethernet' ? '▣' : '▯');
}

function networkCardHtml(name, state) {
  const d = state.networkData[name] || { latency: 10, jitter: 1, loss: 0 };
  const selected = state.network === name;
  const speed = state.throughputMap[name] || 500;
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
        <div class="metric"><div class="value ${selected ? 'red' : ''}">${d.latency} <small style="font-size:11px">ms</small></div><div class="name">Latency</div></div>
        <div class="metric"><div class="value">${d.jitter} <small style="font-size:11px">ms</small></div><div class="name">Jitter</div></div>
        <div class="metric"><div class="value">${d.loss}<small style="font-size:11px">%</small></div><div class="name">Loss</div></div>
      </div>
      <div class="network-foot">
        <span>↓ <b>${speed >= 1000 ? '1 Gbps' : speed + ' Mbps'}</b></span>
        <span>↑ <b>${name === 'Ethernet' ? '1 Gbps' : (name === 'Wi-Fi' ? '148 Mbps' : '96 Mbps')}</b></span>
      </div>
    </button>
  `;
}

export function render(state) {
  const routeRows = Object.entries(state.appRoutes).map(([app, route]) => `
    <tr>
      <td>${esc(app)}</td>
      <td>
        <select data-route-app="${esc(app)}">
          <option value="Auto" ${route === 'Auto' ? 'selected' : ''}>Auto</option>
          <option value="Wi-Fi" ${route === 'Wi-Fi' ? 'selected' : ''}>Wi-Fi</option>
          <option value="Ethernet" ${route === 'Ethernet' ? 'selected' : ''}>Ethernet</option>
          <option value="USB tethering" ${route === 'USB tethering' ? 'selected' : ''}>USB tethering</option>
          <option value="No Internet" ${route === 'No Internet' ? 'selected' : ''}>No Internet (Block)</option>
        </select>
      </td>
      <td>
        <span class="pill ${route === 'No Internet' ? 'red' : ''}">
          ${route === 'Auto' ? 'Automatic' : (route === 'No Internet' ? 'Blocked · no internet' : `Pinned to ${esc(route)}`)}
        </span>
      </td>
    </tr>
  `).join('');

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
              <tr><th>APPLICATION</th><th>ROUTE POLICY</th><th>BEHAVIOR</th></tr>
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
