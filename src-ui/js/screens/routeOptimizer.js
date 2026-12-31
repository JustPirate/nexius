/**
 * Route Optimizer Screen Controller & Mathematical Scoring Engine
 */

import { esc } from '../state.js';

export function calculateRouteRankings(networkData, throughputMap, goal = 'latency') {
  return Object.entries(networkData || {}).map(([name, d]) => {
    const latency = Number.isFinite(d?.latency) ? d.latency : 0;
    const jitter = Number.isFinite(d?.jitter) ? d.jitter : 0;
    const loss = Number.isFinite(d?.loss) ? d.loss : 0;
    // Latency formula: S_lat = max(0, min(100, 100 - 2*RTT - 3*Jitter - 30*Loss))
    const latencyScore = Math.max(0, Math.min(100, 100 - latency * 2 - jitter * 3 - loss * 30));
    // Stability formula: S_stab = max(0, min(100, 100 - 10*Jitter - 40*Loss))
    const stabilityScore = Math.max(0, Math.min(100, 100 - jitter * 10 - loss * 40));
    // Throughput formula: S_tp = min(100, Capacity / 10)
    const tpCapacity = Number.isFinite(throughputMap?.[name]) ? throughputMap[name] : 0;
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
      latency,
      jitter,
      loss,
      throughput: tpCapacity,
      latencyScore: Math.round(latencyScore),
      stabilityScore: Math.round(stabilityScore),
      throughputScore: Math.round(throughputScore),
      score: Math.round(score)
    };
  }).sort((a, b) => b.score - a.score);
}

function formatThroughput(mbps) {
  if (!Number.isFinite(mbps) || mbps <= 0) return '—';
  if (mbps >= 1000) {
    const gbps = mbps / 1000;
    return `${Number.isInteger(gbps) ? gbps : gbps.toFixed(1)} Gbps`;
  }
  return `${Math.round(mbps)} Mbps`;
}

export function render(state) {
  const decision = state.routeDecision;
  let ranking;

  if (decision && Array.isArray(decision.rankings) && decision.rankings.length) {
    ranking = decision.rankings.map(r => {
      const d = state.networkData?.[r.name] || {};
      const tp = state.throughputMap?.[r.name] ?? 0;
      return {
        name: r.name,
        latency: Number.isFinite(d.latency) ? d.latency : null,
        jitter: Number.isFinite(d.jitter) ? d.jitter : null,
        loss: Number.isFinite(d.loss) ? d.loss : null,
        throughput: tp,
        latencyScore: r.latency_score,
        stabilityScore: r.stability_score,
        throughputScore: r.throughput_score,
        score: r.score
      };
    });
  } else {
    ranking = calculateRouteRankings(state.networkData, state.throughputMap, state.optimizerGoal);
  }

  const recommended = decision?.recommended_adapter || decision?.network || ranking[0]?.name || '';
  const winner = ranking.find(x => x.name === recommended) || ranking[0] || null;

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

  let reason = decision?.explanation || '';
  if (!reason && winner) {
    reason = (state.optimizerGoal === 'throughput' || state.optimizerGoal === 'maximum-throughput')
      ? `${winner.name} has the highest measured throughput at ${formatThroughput(winner.throughput)}.`
      : ((state.optimizerGoal === 'stability' || state.optimizerGoal === 'most-stable')
        ? `${winner.name} has the best measured stability score from jitter and packet-loss measurements.`
        : ((state.optimizerGoal === 'balanced' || state.optimizerGoal === 'balanced-gaming')
          ? `${winner.name} scores highest when latency, stability and throughput are combined with the current balanced weights.`
          : `${winner.name} has the strongest latency-first score: ${winner.latency ?? '—'} ms RTT, ${winner.jitter ?? '—'} ms jitter and ${winner.loss ?? '—'}% measured loss.`));
  }

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">INTELLIGENT ROUTING</div>
        <h1>Route Optimizer</h1>
        <p>Compare available paths, choose an optimization goal, and see why a route is recommended.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-primary" data-action="run-route-optimization">⌁ ANALYZE &amp; SELECT ROUTE</button>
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
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        ${winner ? `
          <div class="panel-header">
            <div>
              <div class="eyebrow">CURRENT RECOMMENDATION</div>
              <h2 style="font-size:20px;margin-top:6px">${esc(winner.name)}</h2>
              <div class="panel-sub">Goal: ${esc(goalLabel)}</div>
            </div>
            <span class="pill red">${decision ? 'ANALYSIS COMPLETE' : 'MEASURED CANDIDATE'}</span>
          </div>
          <div class="page-grid three" style="margin:17px 0 4px">
            <div class="stat-tile">
              <div class="stat-label">LATENCY</div>
              <div class="stat-value" style="color:#ff696f">${winner.latency !== null ? `${winner.latency} <small style="font-size:12px">ms</small>` : '—'}</div>
              <div class="stat-foot">Measured round-trip time</div>
            </div>
            <div class="stat-tile">
              <div class="stat-label">JITTER</div>
              <div class="stat-value">${winner.jitter !== null ? `${winner.jitter} <small style="font-size:12px">ms</small>` : '—'}</div>
              <div class="stat-foot">Variation in latency</div>
            </div>
            <div class="stat-tile">
              <div class="stat-label">PACKET LOSS</div>
              <div class="stat-value">${winner.loss !== null ? `${winner.loss}<small style="font-size:12px">%</small>` : '—'}</div>
              <div class="stat-foot">Measured loss</div>
            </div>
          </div>
          <div class="status-banner" style="margin-top:14px">
            <div class="status-icon">✦</div>
            <div>
              <strong>Why this route?</strong>
              <span>${esc(reason)}</span>
            </div>
          </div>
        ` : `
          <div class="empty-state">
            <strong>No measured routes available yet</strong>
            Click ANALYZE &amp; SELECT ROUTE to probe active physical interfaces and evaluate route rankings.
          </div>
        `}
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Optimizer behavior</h2>
            <div class="panel-sub">Multi-objective metric ranking</div>
          </div>
        </div>
        <div class="metric-line"><span>Current preferred route</span><strong>${esc(state.network || 'None selected')}</strong></div>
        <div class="metric-line"><span>Automatic selection</span><strong>${state.auto ? 'Enabled' : 'Disabled'}</strong></div>
        <div class="metric-line"><span>Anti-flapping hysteresis</span><strong>15% threshold · 5s hold</strong></div>
        <hr class="page-divider">
        <div class="callout">
          Candidate paths are evaluated continuously using non-intrusive 48-byte UDP probes with rolling 30-probe sliding windows.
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
            ${ranking.length ? ranking.map((r, i) => `
              <tr>
                <td>
                  <strong>${esc(r.name)}</strong>
                  <div class="small muted">${i === 0 ? 'Top-ranked for current goal' : (r.name === state.network ? 'Currently preferred' : 'Available candidate')}</div>
                </td>
                <td>${r.latency !== null ? `${r.latency} ms` : '—'}</td>
                <td>${r.jitter !== null ? `${r.jitter} ms` : '—'}</td>
                <td>${r.loss !== null ? `${r.loss}%` : '—'}</td>
                <td>${formatThroughput(r.throughput)}</td>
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
              <tr><td colspan="7" class="muted">No candidate routes measured yet.</td></tr>
            `}
          </tbody>
        </table>
      </div>
    </section>
    <div class="page-footnote">Telemetry scores are continuously recalculated from live link probes.</div>
  `;
}
