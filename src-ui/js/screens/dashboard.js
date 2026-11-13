/**
 * Dashboard Screen Controller
 */

import { esc, formatMetric } from '../state.js';
import { generateSparklinePath } from '../chart.js';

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
    lockSwitch.checked = state.lockdown;
    lockSwitch.disabled = false;
  }
  if (engineStatus) {
    engineStatus.textContent = state.lockdown
      ? 'Lockdown active'
      : (state.session ? 'Gaming session active' : 'Engine ready');
  }

  // Update allow/block counts
  const allowedCountEl = document.getElementById('allowedCount');
  const blockedCountEl = document.getElementById('blockedCount');
  const count = (state.allowedApps && state.allowedApps.length > 0) ? state.allowedApps.length : (state.lockdown ? 0 : 3);
  if (allowedCountEl) allowedCountEl.textContent = String(count);
  if (blockedCountEl) blockedCountEl.textContent = String(Math.max(0, 15 - count));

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

  // Update network cards
  document.querySelectorAll('.network-card').forEach(card => {
    const net = card.dataset.network;
    const isSelected = net === state.network;
    card.classList.toggle('selected', isSelected);
    card.setAttribute('aria-pressed', String(isSelected));

    const badge = card.querySelector('.network-top .pill');
    if (badge) {
      if (isSelected) {
        badge.className = 'pill red';
        badge.textContent = 'PREFERRED';
      } else {
        badge.className = 'pill good';
        badge.textContent = 'AVAILABLE';
      }
    }

    const d = state.networkData[net];
    const latVal = card.querySelector('.metric:nth-child(1) .value');
    const jitVal = card.querySelector('.metric:nth-child(2) .value');
    const lossVal = card.querySelector('.metric:nth-child(3) .value');
    if (d && typeof d.latency === 'number') {
      if (latVal) latVal.innerHTML = `${formatMetric(d.latency)} <small style="font-size:11px">ms</small>`;
      if (jitVal) jitVal.innerHTML = `${formatMetric(d.jitter)} <small style="font-size:11px">ms</small>`;
      if (lossVal) lossVal.innerHTML = `${formatMetric(d.loss, 0)}<small style="font-size:11px">%</small>`;
    } else {
      if (latVal) latVal.innerHTML = `-- <small style="font-size:11px">ms</small>`;
      if (jitVal) jitVal.innerHTML = `-- <small style="font-size:11px">ms</small>`;
      if (lossVal) lossVal.innerHTML = `--<small style="font-size:11px">%</small>`;
    }
  });

  // Update big stat panel
  const activeData = state.networkData[state.network] || { latency: '--', jitter: '--', loss: '--' };
  const chartLabel = document.getElementById('chartNetworkLabel');
  const bigLatency = document.getElementById('bigLatency');
  const bigJitter = document.getElementById('bigJitter');
  const bigLoss = document.getElementById('bigLoss');

  if (chartLabel) chartLabel.textContent = state.network;
  if (bigLatency) bigLatency.innerHTML = activeData.latency === '--' ? '--' : `${formatMetric(activeData.latency)} <em>ms</em>`;
  if (bigJitter) bigJitter.innerHTML = activeData.jitter === '--' ? '--' : `${formatMetric(activeData.jitter)} <em>ms</em>`;
  if (bigLoss) bigLoss.innerHTML = activeData.loss === '--' ? '--' : `${formatMetric(activeData.loss, 0)}<em>%</em>`;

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
