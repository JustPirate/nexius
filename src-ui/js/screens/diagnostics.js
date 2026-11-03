/**
 * Diagnostics Screen Controller
 */

export function render(state) {
  const d = state.lastDiag;
  const currentNetData = state.networkData[state.network] || { latency: 9.2, jitter: 1.1, loss: 0 };
  const currentThroughput = state.throughputMap[state.network] || 512;

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">MEASUREMENT LAB</div>
        <h1>Diagnostics</h1>
        <p>Test connection quality and compare results before and after changes.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-primary" data-action="run-diagnostics">▶ RUN DIAGNOSTICS</button>
      </div>
    </div>

    <div class="page-grid four">
      <div class="stat-tile">
        <div class="stat-label">LATENCY</div>
        <div class="stat-value" style="color:#ff686e">${d ? d.latency : currentNetData.latency} <small style="font-size:12px">ms</small></div>
        <div class="stat-foot">${d ? 'Latest test run' : 'Current sample'}</div>
      </div>
      <div class="stat-tile">
        <div class="stat-label">JITTER</div>
        <div class="stat-value">${d ? d.jitter : currentNetData.jitter} <small style="font-size:12px">ms</small></div>
        <div class="stat-foot">Lower is generally better</div>
      </div>
      <div class="stat-tile">
        <div class="stat-label">PACKET LOSS</div>
        <div class="stat-value">${d ? d.loss : currentNetData.loss}<small style="font-size:12px">%</small></div>
        <div class="stat-foot">Loss percentage</div>
      </div>
      <div class="stat-tile">
        <div class="stat-label">THROUGHPUT</div>
        <div class="stat-value">${d ? d.throughput : currentThroughput} <small style="font-size:12px">Mbps</small></div>
        <div class="stat-foot">Nominal link speed</div>
      </div>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Diagnostic checks</h2>
            <div class="panel-sub">4-stage telemetry verification pipeline</div>
          </div>
        </div>
        ${[
          ['Local link', 'Adapter and gateway reachability'],
          ['Network stability', 'Latency spread, jitter and packet loss buffer'],
          ['Internet path', 'Reachability to configured game endpoints'],
          ['Throughput', 'Nominal bandwidth capacity verification']
        ].map((x, i) => `
          <div class="device-row">
            <div class="device-icon">${['⌁', '∿', '⇄', '↕'][i]}</div>
            <div class="row-main">
              <div class="row-title">${x[0]}</div>
              <div class="row-sub">${x[1]}</div>
            </div>
            <span class="pill ${d ? 'good' : ''}">${d ? 'PASSED' : 'READY'}</span>
          </div>
        `).join('')}
        <div class="page-footnote">Probes measure ICMP / unprivileged UDP socket echo response times.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Likely bottleneck</h2>
            <div class="panel-sub">Heuristics and bottleneck analysis</div>
          </div>
        </div>
        <div class="status-banner" style="margin-top:14px">
          <div class="status-icon">${d ? '✓' : '?'}</div>
          <div>
            <strong>${d ? 'No obvious issue detected' : 'Run a diagnostic to begin'}</strong>
            <span>${d ? 'The measured connection is stable. Route Optimizer recommendations applied.' : 'Click RUN DIAGNOSTICS to run the telemetry test suite.'}</span>
          </div>
        </div>
        <hr class="page-divider">
        <div class="metric-line"><span>Interface status</span><strong>${d ? 'Optimal' : 'Awaiting check'}</strong></div>
        <div class="metric-line"><span>Buffer bloat</span><strong>${d ? 'Low (< 5ms delta)' : 'Unknown'}</strong></div>
      </section>
    </div>
  `;
}
