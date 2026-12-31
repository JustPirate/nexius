/**
 * Dashboard Screen Controller
 */

import { esc } from '../state.js';
import { generateSparklinePath, updateLivePerformanceChart } from '../chart.js';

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

function adapterIconSvg(adapter) {
  if (adapter.is_wireless) {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M2 8.5a16 16 0 0 1 20 0M5.5 12a10.5 10.5 0 0 1 13 0M9 15.5a5 5 0 0 1 6 0M12 19h.01"/></svg>';
  }
  if (adapter.adapter_type === 'Cellular') {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="6" y="2" width="12" height="20" rx="2"/><path d="M10 5h4m-3 14h2"/></svg>';
  }
  return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 7h8v6H8zM9 17h1m4 0h1"/></svg>';
}

function renderNetworkCards(state) {
  const grid = document.getElementById('networkGrid');
  if (!grid) return;

  const adapters = Array.isArray(state.adapters) ? state.adapters : [];
  if (adapters.length === 0) {
    grid.innerHTML = `
      <div class="empty-state" style="grid-column:1 / -1">
        <strong>No physical network adapters detected</strong>
        Verify that a wired or wireless network interface is connected and enabled.
      </div>
    `;
    return;
  }

  grid.innerHTML = adapters.map(adapter => {
    const net = adapter.name;
    const isSelected = net === state.network;
    const d = state.networkData?.[net];
    const hasMetrics = Boolean(d && Number.isFinite(d.latency));
    const buf = state.perAdapterBuffers?.[net];
    const sparkVals = buf && typeof buf.getValues === 'function' ? buf.getValues() : [];

    const pillClass = isSelected ? 'pill red' : (adapter.is_up ? 'pill good' : 'pill');
    const pillText = isSelected ? 'PREFERRED' : (adapter.is_up ? 'AVAILABLE' : 'DOWN');

    const latHtml = hasMetrics ? `${d.latency} <small style="font-size:11px">ms</small>` : '—';
    const jitHtml = hasMetrics ? `${d.jitter} <small style="font-size:11px">ms</small>` : '—';
    const lossHtml = hasMetrics ? `${d.loss}<small style="font-size:11px">%</small>` : '—';

    const linkStr = formatLinkSpeed(adapter.link_speed_mbps);
    const rxStr = d && Number.isFinite(d.bytes_rx_sec) ? formatByteRate(d.bytes_rx_sec) : '—';
    const txStr = d && Number.isFinite(d.bytes_tx_sec) ? formatByteRate(d.bytes_tx_sec) : '—';

    return `
      <button class="network-card ${isSelected ? 'selected' : ''}" data-network="${esc(net)}" data-action="dashboard-select-network" aria-pressed="${isSelected}">
        <div class="network-top">
          <div class="network-icon">${adapterIconSvg(adapter)}</div>
          <div style="min-width:0;flex:1">
            <div class="network-label">${esc(net)}</div>
            <div class="network-state">${esc(adapter.display_name || adapter.id)}</div>
          </div>
          <span class="${pillClass}">${pillText}</span>
        </div>
        <div class="metrics">
          <div class="metric"><div class="value ${isSelected ? 'red' : ''}">${latHtml}</div><div class="name">Latency</div></div>
          <div class="metric"><div class="value">${jitHtml}</div><div class="name">Jitter</div></div>
          <div class="metric"><div class="value">${lossHtml}</div><div class="name">Loss</div></div>
        </div>
        <svg class="spark" viewBox="0 0 240 34" preserveAspectRatio="none">
          <path d="${generateSparklinePath(sparkVals)}"/>
        </svg>
        <div class="network-foot"><span>Link <b>${linkStr}</b></span><span>↓ <b>${rxStr}</b> · ↑ <b>${txStr}</b></span></div>
      </button>
    `;
  }).join('');
}

export function updateDashboard(state) {
  // Update Hero & Session Controls
  const sessionBtnLabel = document.getElementById('sessionBtnLabel');
  const sessionBtn = document.getElementById('sessionBtn');
  const heroSubtitle = document.getElementById('heroSubtitle');
  const selectedGameText = document.getElementById('selectedGameText');
  const lockDescription = document.getElementById('lockDescription');
  const lockSwitch = document.getElementById('lockSwitch');
  const engineStatus = document.getElementById('engine-status');

  if (sessionBtnLabel) {
    sessionBtnLabel.textContent = state.session ? 'END GAMING SESSION' : 'START GAMING SESSION';
  }
  if (sessionBtn) {
    sessionBtn.classList.toggle('btn-primary', !state.session);
    sessionBtn.classList.toggle('btn-secondary', state.session);
  }
  if (heroSubtitle) {
    heroSubtitle.textContent = state.session
      ? `${state.game} session active · ${state.lockdown ? 'Gaming Lockdown enabled' : 'Lockdown off'}`
      : 'Optimize your connection. Keep distractions out.';
  }
  if (selectedGameText) {
    selectedGameText.textContent = state.game || 'SELECT GAME';
  }
  if (lockDescription) {
    lockDescription.textContent = state.lockdown
      ? 'Gaming Lockdown active · allowlisted apps only.'
      : 'Block unapproved app traffic during play.';
  }
  if (lockSwitch) {
    lockSwitch.checked = Boolean(state.lockdown);
    lockSwitch.disabled = !state.session;
  }
  if (engineStatus) {
    engineStatus.textContent = state.lockdown
      ? 'Lockdown active'
      : (state.session ? 'Gaming session active' : 'Engine ready');
  }

  // Update allow/block counts on panel and #lockModal from real backend state
  const allowedCount = Array.isArray(state.allowedApps) ? state.allowedApps.length : 0;
  const blockedCount = Number.isFinite(state.blockedAppCount) ? state.blockedAppCount : 0;
  const allowedCountEl = document.getElementById('allowedCount');
  const blockedCountEl = document.getElementById('blockedCount');
  const modalAllowedEl = document.getElementById('modalAllowed');
  const modalBlockedEl = document.getElementById('modalBlocked');
  if (allowedCountEl) allowedCountEl.textContent = String(allowedCount);
  if (blockedCountEl) blockedCountEl.textContent = String(blockedCount);
  if (modalAllowedEl) modalAllowedEl.textContent = String(allowedCount);
  if (modalBlockedEl) modalBlockedEl.textContent = String(blockedCount);

  // Update Auto Route pill
  const autoRouteState = document.getElementById('autoRouteState');
  const autoRouteBtn = document.getElementById('autoRouteBtn');
  if (autoRouteState) {
    autoRouteState.textContent = state.auto ? 'ON' : 'OFF';
    autoRouteState.className = `pill ${state.auto ? 'good' : ''}`;
  }
  if (autoRouteBtn) {
    autoRouteBtn.setAttribute('aria-pressed', String(state.auto));
  }

  // Render dynamic network cards from state.adapters
  renderNetworkCards(state);

  // Update big stat panel and main chart strictly from live metrics
  const activeData = state.network ? state.networkData?.[state.network] : null;
  const hasActiveMetrics = Boolean(activeData && Number.isFinite(activeData.latency));
  const chartLabel = document.getElementById('chartNetworkLabel');
  const bigLatency = document.getElementById('bigLatency');
  const bigJitter = document.getElementById('bigJitter');
  const bigLoss = document.getElementById('bigLoss');

  if (chartLabel) chartLabel.textContent = state.network || '—';
  if (bigLatency) {
    bigLatency.innerHTML = hasActiveMetrics ? `${activeData.latency} <em>ms</em>` : '— <em>ms</em>';
  }
  if (bigJitter) {
    bigJitter.innerHTML = hasActiveMetrics ? `${activeData.jitter} <em>ms</em>` : '— <em>ms</em>';
  }
  if (bigLoss) {
    bigLoss.innerHTML = hasActiveMetrics ? `${activeData.loss}<em>%</em>` : '—<em>%</em>';
  }

  const chartSvg = document.querySelector('.chart');
  if (chartSvg) {
    const activeBuf = state.network ? state.perAdapterBuffers?.[state.network] : null;
    const values = activeBuf && typeof activeBuf.getValues === 'function' ? activeBuf.getValues() : [];
    updateLivePerformanceChart(chartSvg, values);
  }

  // Update activity log list
  renderDashboardActivity(state);
}

export function renderDashboardActivity(state) {
  const panel = document.getElementById('activityPanel');
  if (!panel) return;
  const items = state.logs.slice(0, 4);
  if (items.length) {
    panel.innerHTML = items.map(x => `
      <div class="activity-row">
        <span class="activity-mark ${x.kind === 'red' ? 'red' : ''}"></span>
        <span class="activity-copy">${esc(x.message)}</span>
        <span class="activity-time">${esc(x.time)}</span>
      </div>
    `).join('');
  } else {
    panel.innerHTML = `
      <div class="activity-row empty-activity">
        <span class="activity-mark"></span>
        <span class="activity-copy">No recent activity.</span>
      </div>
    `;
  }
}
