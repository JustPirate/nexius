/**
 * Settings Screen Controller
 */

export const settingItems = [
  ['autoDetect', 'Detect games automatically', 'Suggest profiles when a known game starts.'],
  ['localAI', 'Local-first optimization', 'Keep optimization decisions on this computer.'],
  ['startup', 'Launch at system startup', 'Start the background service automatically.'],
  ['adaptiveProbes', 'Adaptive network probes', 'Use light measurements while idle and fast ticks during gaming.'],
  ['anonymize', 'Privacy-conscious telemetry', 'Keep sample data local and avoid payload inspection.'],
  ['notifications', 'Desktop notifications', 'Show session and route switch notifications.']
];

export function render(state) {
  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">PREFERENCES</div>
        <h1>Settings</h1>
        <p>Configure how Nexus Net behaves. Preferences are persisted locally.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="export-settings">EXPORT CONFIG</button>
      </div>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>General</h2>
            <div class="panel-sub">App behavior and optimization preferences</div>
          </div>
        </div>
        ${settingItems.map(([key, title, desc]) => `
          <label class="setting-row">
            <div class="row-main">
              <div class="row-title">${title}</div>
              <div class="row-sub">${desc}</div>
            </div>
            <input class="toggle" type="checkbox" data-setting="${key}" ${state.settings[key] ? 'checked' : ''} aria-label="${title}">
          </label>
        `).join('')}
        <div class="page-footnote">Preferences take effect immediately and apply across desktop runtime sessions.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>System & recovery</h2>
            <div class="panel-sub">Fail-safe configuration</div>
          </div>
        </div>
        <div class="metric-line"><span>Interface</span><strong>Tauri v2 Desktop Shell</strong></div>
        <div class="metric-line"><span>Watchdog thread</span><strong>Active (5s heartbeat)</strong></div>
        <div class="metric-line"><span>Firewall hook</span><strong>Native OS dynamic session</strong></div>
        <div class="callout" style="margin:14px 0">
          Emergency unlock and watchdog safety mechanisms ensure network metrics and firewall rules are always restored safely.
        </div>
        <button class="btn btn-quiet" data-action="reset-settings">RESTORE PREFERENCES</button>
      </section>
    </div>
  `;
}
