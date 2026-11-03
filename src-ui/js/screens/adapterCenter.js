/**
 * Adapter Center Screen Controller
 */

import { esc } from '../state.js';

export const adapterOptions = {
  transmit: ['Highest', 'Medium', 'Lowest'],
  powerSaving: ['Maximum Performance', 'Balanced', 'Maximum Power Saving'],
  band: ['Auto', '2.4 GHz', '5 GHz', '6 GHz'],
  roaming: ['Lowest', 'Medium-Low', 'Medium', 'Medium-High', 'Highest'],
  channelWidth: ['Auto', '20 MHz', '40 MHz', '80 MHz', '160 MHz'],
  wirelessMode: ['Auto', '802.11ax', '802.11ac', '802.11n']
};

export const adapterMeta = {
  transmit: ['Transmit power', 'Set the adapter to its highest supported transmit-power level.', 'Driver dependent'],
  powerSaving: ['Wi-Fi power saving', 'Controls power efficiency where exposed by the driver or OS power plan.', 'Performance'],
  band: ['Preferred band', 'Prefer a band supported by the adapter and access point.', 'Connectivity'],
  roaming: ['Roaming aggressiveness', 'Controls how readily the adapter searches for another access point.', 'Mobility'],
  channelWidth: ['Channel width', 'Wider channels can improve throughput but may increase interference.', 'Advanced'],
  wirelessMode: ['Wireless mode', 'Choose a supported wireless standard or let the driver decide.', 'Advanced']
};

export function render(state) {
  const settings = Object.keys(adapterMeta);

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">DEVICE CONTROL</div>
        <h1>Adapter Center</h1>
        <p>Find adapter settings without hunting through system panels.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="scan-adapter">⌕ SCAN CAPABILITIES</button>
      </div>
    </div>

    <div class="status-banner">
      <div class="status-icon">⌁</div>
      <div style="flex:1">
        <strong>Hardware Abstraction Layer active</strong>
        <span>Low-level link configuration and driver optimization.</span>
      </div>
      <span class="pill good">READY</span>
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Searchable adapter settings</h2>
            <div class="panel-sub">Configure tuning parameters and stage changes</div>
          </div>
        </div>
        <label class="page-search" style="margin:14px 0;width:100%;max-width:none">
          <span>⌕</span>
          <input id="adapterSearch" type="search" placeholder="Search e.g. transmit power, roaming…">
        </label>
        <div class="page-grid-2" id="adapterSettingGrid">
          ${settings.map(key => `
            <div class="setting-item adapter-setting" data-setting-search="${(adapterMeta[key][0] + ' ' + adapterMeta[key][1] + ' ' + key).toLowerCase()}">
              <div class="setting-item-top">
                <div>
                  <h3>${adapterMeta[key][0]}</h3>
                  <p>${adapterMeta[key][1]}</p>
                </div>
                <span class="setting-badge">${adapterMeta[key][2]}</span>
              </div>
              <select data-adapter-key="${key}" aria-label="${adapterMeta[key][0]}">
                ${adapterOptions[key].map(v => `
                  <option ${((state.pendingAdapterSettings[key] ?? state.adapterSettings[key]) === v) ? 'selected' : ''}>${v}</option>
                `).join('')}
              </select>
            </div>
          `).join('')}
        </div>
        <div class="inline-actions" style="margin-top:15px">
          <button class="btn btn-primary" data-action="apply-adapter">APPLY CHANGES</button>
          <button class="btn btn-quiet" data-action="reset-adapter">RESTORE DEFAULTS</button>
        </div>
        <div class="page-footnote">Applies driver registry keys on Windows and sysfs/ethtool parameters on Linux.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Quick recommendations</h2>
            <div class="panel-sub">Suggestions based on connection type</div>
          </div>
        </div>
        <div class="device-row">
          <div class="device-icon">⌁</div>
          <div class="row-main">
            <div class="row-title">Gaming on battery or AC?</div>
            <div class="row-sub">Maximum performance prevents Wi-Fi power saving sleep states.</div>
          </div>
        </div>
        <div class="device-row">
          <div class="device-icon">◉</div>
          <div class="row-main">
            <div class="row-title">Preferred 5 GHz / 6 GHz</div>
            <div class="row-sub">Reduces packet contention from Bluetooth and household devices.</div>
          </div>
        </div>
        <div class="device-row">
          <div class="device-icon">↻</div>
          <div class="row-main">
            <div class="row-title">Fast channel width</div>
            <div class="row-sub">80 MHz / 160 MHz width delivers highest link rates on Wi-Fi 6E.</div>
          </div>
        </div>
        <div class="callout" style="margin-top:12px">
          Changes are validated through the Hardware Abstraction Layer before being committed to operating system devices.
        </div>
      </section>
    </div>
  `;
}
