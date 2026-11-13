/**
 * Route Optimizer Screen Controller & Mathematical Scoring Engine
 */

import { esc, formatMetric } from '../state.js';

export function calculateRouteRankings(networkData, throughputMap = {}, goal = 'latency') {
  if (!networkData || typeof networkData !== 'object') return [];
  const entries = Object.entries(networkData).filter(([_, d]) => d && typeof d.latency === 'number' && !isNaN(d.latency));
  return entries.map(([name, d]) => {
    // Latency formula: S_lat = max(0, min(100, 100 - 2*RTT - 3*Jitter - 30*Loss))
    const latencyScore = Math.max(0, Math.min(100, 100 - d.latency * 2 - d.jitter * 3 - d.loss * 30));
    // Stability formula: S_stab = max(0, min(100, 100 - 10*Jitter - 40*Loss))
    const stabilityScore = Math.max(0, Math.min(100, 100 - d.jitter * 10 - d.loss * 40));
    // Throughput formula: S_tp = min(100, Capacity / 10)
    const tpCapacity = throughputMap[name] || 100;
    const throughputScore = Math.min(100, tpCapacity / 10);

    let score = latencyScore;
    if (goal === 'balanced' || goal === 'balanced-gaming') {
      score = latencyScore * 0.55 + stabilityScore * 0.30 + throughputScore * 0.15;
    } else if (goal === 'throughput' || goal === 'maximum-throughput') {
      score = throughputScore;
    } else if (goal === 'stability' || goal === 'most-stable') {
      score = stabilityScore;
    }

    return {
      name,
      ...d,
      throughput: tpCapacity,
      latencyScore: Math.round(latencyScore),
      stabilityScore: Math.round(stabilityScore),
      throughputScore: Math.round(throughputScore),
      score: Math.round(score)
    };
  }).sort((a, b) => b.score - a.score);
}

export function render(state) {
  const priv = state.privilegeStatus || {
    is_elevated: false,
    mode: 'Recommendation & Telemetry Mode',
    badge_label: 'Recommendation & Telemetry Mode',
    badge_css_class: 'badge-unprivileged-telemetry'
  };
  const isElevated = Boolean(priv.is_elevated);
  const badgeClass = priv.badge_css_class || (isElevated ? 'badge-elevated-kernel' : 'badge-unprivileged-telemetry');
  const badgeLabel = priv.badge_label || (isElevated ? 'Active Kernel Routing Mode' : 'Recommendation & Telemetry Mode');

  const ranking = calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
  const recommended = state.routeDecision?.network || (ranking[0]?.name ?? 'None');
  const winner = ranking.length > 0
    ? (ranking.find(x => x.name === recommended) || ranking[0])
    : { name: 'Awaiting Telemetry', latency: '--', jitter: '--', loss: '--', throughput: 0, score: 0 };

  const goalLabel = {
    latency: 'Lowest latency',
    'lowest-latency': 'Lowest latency',
    balanced: 'Balanced gaming',
    'balanced-gaming': 'Balanced gaming',
    throughput: 'Maximum throughput',
    'maximum-throughput': 'Maximum throughput',
    stability: 'Most stable connection',
    'most-stable': 'Most stable connection'
  }[state.optimizerGoal] || 'Lowest latency';

  const reason = ranking.length === 0
    ? 'Awaiting live telemetry probes to evaluate candidate routes.'
    : ((state.optimizerGoal === 'throughput' || state.optimizerGoal === 'maximum-throughput')
      ? `${winner.name} has the highest sample throughput at ${winner.throughput >= 1000 ? '1 Gbps' : winner.throughput + ' Mbps'}. This favors downloads and high-throughput tasks over minimum ping.`
      : ((state.optimizerGoal === 'stability' || state.optimizerGoal === 'most-stable')
        ? `${winner.name} has the best sample stability score from jitter and packet-loss measurements.`
        : ((state.optimizerGoal === 'balanced' || state.optimizerGoal === 'balanced-gaming')
          ? `${winner.name} scores highest when latency, stability and throughput are combined with the current balanced weights.`
          : `${winner.name} has the strongest latency-first score: ${winner.latency} ms RTT, ${winner.jitter} ms jitter and ${winner.loss}% sample loss.`)));

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">INTELLIGENT ROUTING</div>
        <h1>Route Optimizer</h1>
        <p>Compare available paths, choose an optimization goal, and see why a route is recommended.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-primary" data-action="run-route-optimization">⌁ ANALYZE & SELECT ROUTE</button>
      </div>
    </div>

    <div class="page-toolbar">
      <label class="field" style="margin:0;min-width:210px;max-width:320px;flex:1">
        <span class="setting-label">OPTIMIZATION GOAL</span>
        <select class="page-select" id="routeGoal" data-route-goal>
          <option value="latency" ${state.optimizerGoal === 'latency' ? 'selected' : ''}>Lowest latency</option>
          <option value="balanced" ${state.optimizerGoal === 'balanced' ? 'selected' : ''}>Balanced gaming</option>
          <option value="throughput" ${state.optimizerGoal === 'throughput' ? 'selected' : ''}>Maximum throughput</option>
          <option value="stability" ${state.optimizerGoal === 'stability' ? 'selected' : ''}>Most stable connection</option>
        </select>
      </label>
      <button class="btn ${state.auto ? 'btn-primary' : 'btn-secondary'}" data-action="toggle-route-optimizer-auto">
        AUTO ROUTING ${state.auto ? 'ON' : 'OFF'}
      </button>
      <span class="pill ${state.auto ? 'good' : ''}">
        ${state.auto ? 'Automatic decisions enabled' : 'Manual route selection'}
      </span>
      <div class="privilege-mode-indicator" style="display:flex;align-items:center;gap:8px;margin-left:auto">
        <span class="pill ${esc(badgeClass)}" id="privilegeModeBadge" title="${esc(priv.message || '')}">
          ${esc(badgeLabel)}
        </span>
        ${!isElevated ? `
          <button class="btn btn-secondary btn-sm" data-action="request-privilege-elevation" id="btnRequestElevation" title="Elevate via Polkit/UAC to activate kernel policy routing">
            ⚡ ELEVATE
          </button>
        ` : `
          <span class="pill good" style="font-size:10px">✓ KERNEL ACTIVE</span>
        `}
      </div>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <div class="eyebrow">CURRENT RECOMMENDATION</div>
            <h2 style="font-size:20px;margin-top:6px">${esc(winner.name)}</h2>
            <div class="panel-sub">Goal: ${esc(goalLabel)}</div>
          </div>
          <span class="pill red">${state.routeDecision ? 'ANALYSIS COMPLETE' : 'OPTIMAL CANDIDATE'}</span>
        </div>
        <div class="page-grid three" style="margin:17px 0 4px">
          <div class="stat-tile">
            <div class="stat-label">LATENCY</div>
            <div class="stat-value" style="color:#ff696f">${winner.latency} <small style="font-size:12px">ms</small></div>
            <div class="stat-foot">Round-trip sample</div>
          </div>
          <div class="stat-tile">
            <div class="stat-label">JITTER</div>
            <div class="stat-value">${winner.jitter} <small style="font-size:12px">ms</small></div>
            <div class="stat-foot">Variation in latency</div>
          </div>
          <div class="stat-tile">
            <div class="stat-label">PACKET LOSS</div>
            <div class="stat-value">${winner.loss}<small style="font-size:12px">%</small></div>
            <div class="stat-foot">Sample measurement</div>
          </div>
        </div>
        <div class="status-banner" style="margin-top:14px">
          <div class="status-icon">✦</div>
          <div>
            <strong>Why this route?</strong>
            <span>${esc(reason)}</span>
          </div>
        </div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Optimizer behavior</h2>
            <div class="panel-sub">Multi-objective metric ranking</div>
          </div>
        </div>
        <div class="metric-line"><span>Current preferred route</span><strong>${esc(state.network)}</strong></div>
        <div class="metric-line"><span>Automatic selection</span><strong>${state.auto ? 'Enabled' : 'Disabled'}</strong></div>
        <div class="metric-line"><span>Anti-flapping hysteresis</span><strong>15% threshold · 5s hold</strong></div>
        <div class="metric-line"><span>Privilege Mode</span><strong class="${isElevated ? 'good' : 'warning'}">${esc(badgeLabel)}</strong></div>
        <div class="metric-line"><span>Kernel Table 100</span><strong>${isElevated ? 'Active & Enforcing' : 'Simulation & Recommendations'}</strong></div>
        <hr class="page-divider">
        <div class="callout">
          Candidate paths are evaluated continuously using non-intrusive 48-byte UDP probes with rolling 30-sample sliding windows.
        </div>
        <div class="page-footnote">Route adjustments manipulate OS default gateway metrics without terminating open TCP sockets.</div>
      </section>
    </div>

    <div class="page-section-head">
      <div>
        <h2>Candidate routes</h2>
        <p>Choose a route manually or compare the normalized score for your selected goal.</p>
      </div>
      <span class="pill">${ranking.length} CONNECTIONS</span>
    </div>

    <section class="page-panel">
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>CONNECTION</th>
              <th>LATENCY</th>
              <th>JITTER</th>
              <th>LOSS</th>
              <th>THROUGHPUT</th>
              <th>SCORE</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            ${ranking.length > 0 ? ranking.map((r, i) => `
              <tr>
                <td>
                  <strong>${esc(r.name)}</strong>
                  <div class="small muted">${i === 0 ? 'Top-ranked for current goal' : (r.name === state.network ? 'Currently preferred' : 'Available candidate')}</div>
                </td>
                <td>${r.latency} ms</td>
                <td>${r.jitter} ms</td>
                <td>${r.loss}%</td>
                <td>${r.throughput >= 1000 ? '1 Gbps' : r.throughput + ' Mbps'}</td>
                <td>
                  <strong>${r.score}/100</strong>
                  <div class="progress" style="width:90px;margin-top:5px">
                    <span style="width:${r.score}%"></span>
                  </div>
                </td>
                <td>
                  <button class="btn ${r.name === state.network ? 'btn-secondary' : 'btn-quiet'} btn-sm" data-action="choose-optimizer-route" data-network="${esc(r.name)}">
                    ${r.name === state.network ? 'PREFERRED' : 'USE ROUTE'}
                  </button>
                </td>
              </tr>
            `).join('') : `
              <tr>
                <td colspan="7" style="text-align:center;padding:24px;color:rgba(255,255,255,0.5)">
                  No network telemetry samples available yet. Probing candidate routes...
                </td>
              </tr>
            `}
          </tbody>
        </table>
      </div>
    </section>
    <div class="page-footnote">Telemetry scores are continuously recalculated from active link probes.</div>
  `;
}
