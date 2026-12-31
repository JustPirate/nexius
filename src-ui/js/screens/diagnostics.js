/**
 * Diagnostics Screen Controller
 */

import { esc } from '../state.js';

function stagePillClass(status) {
  const s = String(status || '').toLowerCase();
  if (s === 'passed' || s === 'ok') return 'good';
  if (s === 'failed' || s === 'warn') return 'red';
  return '';
}

export function render(state) {
  const d = state.lastDiag;
  const currentNetData = state.network ? state.networkData?.[state.network] : null;
  const currentThroughput = state.network ? state.throughputMap?.[state.network] : null;

  const lat = d ? d.measured_latency_ms : (currentNetData?.latency ?? null);
  const jit = d ? d.measured_jitter_ms : (currentNetData?.jitter ?? null);
  const loss = d ? d.measured_loss_pct : (currentNetData?.loss ?? null);
  const tp = d ? d.measured_throughput_mbps : (Number.isFinite(currentThroughput) && currentThroughput > 0 ? currentThroughput : null);

  const defaultStages = [
    { name: 'Local link', description: 'Adapter and gateway reachability', status: 'ready', detail: '' },
    { name: 'Network stability', description: 'Latency spread, jitter and packet loss buffer', status: 'ready', detail: '' },
    { name: 'Internet path', description: 'Reachability to configured game endpoints', status: 'ready', detail: '' },
    { name: 'Throughput', description: 'Link capacity verification', status: 'ready', detail: '' }
  ];

  const stages = (d && Array.isArray(d.stages) && d.stages.length) ? d.stages : defaultStages;
  const bloatText = d
    ? (Number.isFinite(d.bufferbloat_delta_ms) ? `${d.bufferbloat_delta_ms.toFixed(1)} ms delta` : 'Unavailable')
    : 'Not measured';

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">MEASUREMENT LAB</div>
        <h1>Diagnostics</h1>
        <p>Test real connection quality across ${esc(state.network || 'active adapters')} and inspect each stage.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-primary" data-action="run-diagnostics">▶ RUN DIAGNOSTICS</button>
      </div>
    </div>

    <div class="page-grid four">
      <div class="stat-tile">
        <div class="stat-label">LATENCY</div>
        <div class="stat-value" style="color:#ff686e">${Number.isFinite(lat) ? `${lat} <small style="font-size:12px">ms</small>` : '—'}</div>
        <div class="stat-foot">${d ? `Latest run (${esc(d.adapter)})` : 'Live telemetry'}</div>
      </div>
      <div class="stat-tile">
        <div class="stat-label">JITTER</div>
        <div class="stat-value">${Number.isFinite(jit) ? `${jit} <small style="font-size:12px">ms</small>` : '—'}</div>
        <div class="stat-foot">Latency variance</div>
      </div>
      <div class="stat-tile">
        <div class="stat-label">PACKET LOSS</div>
        <div class="stat-value">${Number.isFinite(loss) ? `${loss}<small style="font-size:12px">%</small>` : '—'}</div>
        <div class="stat-foot">Measured loss percentage</div>
      </div>
      <div class="stat-tile">
        <div class="stat-label">THROUGHPUT</div>
        <div class="stat-value">${Number.isFinite(tp) && tp > 0 ? `${tp} <small style="font-size:12px">Mbps</small>` : '—'}</div>
        <div class="stat-foot">Measured / link capacity</div>
      </div>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Diagnostic checks</h2>
            <div class="panel-sub">4-stage backend verification pipeline</div>
          </div>
        </div>
        ${stages.map((stage, i) => `
          <div class="device-row">
            <div class="device-icon">${['⌁', '∿', '⇄', '↕'][i % 4]}</div>
            <div class="row-main">
              <div class="row-title">${esc(stage.name)}</div>
              <div class="row-sub">${esc(stage.detail || stage.description)}</div>
            </div>
            <span class="pill ${stagePillClass(stage.status)}">${esc(String(stage.status || 'READY').toUpperCase())}</span>
          </div>
        `).join('')}
        <div class="page-footnote">Probes execute real UDP socket echo / gateway reachability checks in the Rust backend.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Diagnostic summary</h2>
            <div class="panel-sub">Measured bottleneck analysis</div>
          </div>
        </div>
        <div class="status-banner" style="margin-top:14px">
          <div class="status-icon">${d ? '⌁' : '?'}</div>
          <div>
            <strong>${d ? esc(d.interface_status) : 'Run diagnostics to begin'}</strong>
            <span>${d ? esc(d.bottleneck_summary) : 'Click RUN DIAGNOSTICS to execute the 4-stage telemetry test suite.'}</span>
          </div>
        </div>
        <hr class="page-divider">
        <div class="metric-line"><span>Tested adapter</span><strong>${esc(d ? d.adapter : (state.network || 'None selected'))}</strong></div>
        <div class="metric-line"><span>Interface status</span><strong>${esc(d ? d.interface_status : 'Awaiting check')}</strong></div>
        <div class="metric-line"><span>Buffer bloat</span><strong>${esc(bloatText)}</strong></div>
      </section>
    </div>
  `;
}
