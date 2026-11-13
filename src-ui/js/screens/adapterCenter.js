/**
 * Adapter Center Screen Controller — Dynamic Hardware Capabilities & Adapter Tuning
 */

import { esc } from '../state.js';

// Standard fallback options for backward compatibility and cold-start rendering
export const adapterOptions = {
  transmit: ['Highest', 'Medium', 'Lowest'],
  powerSaving: ['Maximum Performance', 'Balanced', 'Maximum Power Saving'],
  band: ['Auto', '5 GHz', '2.4 GHz', '6 GHz'],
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

/**
 * Dynamically resolves hardware tuning options, metadata, and gaming defaults
 * based on the physical adapter's capabilities, link speed, and type.
 */
export function getAdapterCapabilities(adapter) {
  if (!adapter || typeof adapter !== 'object' || (!adapter.name && !adapter.id && !adapter.adapter_type)) {
    return {
      type: 'generic',
      displayName: 'General Network Adapter',
      options: adapterOptions,
      meta: adapterMeta,
      defaultSettings: {
        transmit: 'Highest',
        powerSaving: 'Maximum Performance',
        band: 'Auto',
        roaming: 'Medium',
        channelWidth: 'Auto',
        wirelessMode: 'Auto'
      }
    };
  }

  const isWireless = Boolean(adapter.is_wireless || adapter.adapter_type === 'Wi-Fi');
  const isCellular = Boolean(adapter.adapter_type === 'Cellular' || /usb|tether/i.test(adapter.name || ''));

  if (isCellular) {
    return {
      type: 'cellular',
      displayName: adapter.display_name || adapter.name || 'Cellular / USB Tethering',
      options: {
        tetheringMode: ['Low-Latency CDC-NCM', 'High-Throughput RNDIS', 'Standard USB'],
        powerSaving: ['Disabled (Maintain Link)', 'Balanced', 'Aggressive Sleep'],
        meteredPolicy: ['Prioritize Game Traffic', 'Standard Unrestricted', 'Bandwidth Saver']
      },
      meta: {
        tetheringMode: ['Tethering Driver Mode', 'Driver protocol used for USB/cellular encapsulation.', 'Driver dependent'],
        powerSaving: ['USB Link Suspend', 'Prevents the operating system from suspending the tethering link.', 'Low Latency'],
        meteredPolicy: ['Bandwidth Policy', 'Controls background bandwidth consumption on metered links.', 'Traffic Shaping']
      },
      defaultSettings: {
        tetheringMode: 'Low-Latency CDC-NCM',
        powerSaving: 'Disabled (Maintain Link)',
        meteredPolicy: 'Prioritize Game Traffic'
      }
    };
  }

  if (isWireless) {
    const name = adapter.display_name || adapter.name || '';
    const speed = Number(adapter.link_speed_mbps || 0);
    const is6E = speed >= 1000 || /6E|AX|BE/i.test(name);
    const isWiFi7 = /BE|Wi-Fi 7/i.test(name);

    const bands = ['Auto', '5 GHz', '2.4 GHz'];
    if (is6E) bands.splice(1, 0, '6 GHz');

    const widths = ['Auto', '80 MHz', '40 MHz', '20 MHz'];
    if (is6E) widths.splice(1, 0, '160 MHz');
    if (isWiFi7) widths.splice(1, 0, '320 MHz');

    const modes = ['Auto'];
    if (isWiFi7) modes.push('802.11be');
    if (is6E) modes.push('802.11ax');
    modes.push('802.11ac', '802.11n');

    return {
      type: 'wireless',
      displayName: adapter.display_name || adapter.name || 'Wireless Adapter',
      options: {
        transmit: ['Highest', 'Medium', 'Lowest'],
        powerSaving: ['Maximum Performance', 'Balanced', 'Maximum Power Saving'],
        band: bands,
        roaming: ['Lowest', 'Medium-Low', 'Medium', 'Medium-High', 'Highest'],
        channelWidth: widths,
        wirelessMode: modes
      },
      meta: {
        transmit: ['Transmit power', 'Set the adapter to its highest supported transmit-power level.', 'Driver dependent'],
        powerSaving: ['Wi-Fi power saving', 'Controls power efficiency where exposed by driver or OS power plan.', 'Performance'],
        band: ['Preferred band', 'Prefer a band supported by the adapter and wireless access point.', 'Connectivity'],
        roaming: ['Roaming aggressiveness', 'Controls how readily the adapter searches for another AP.', 'Mobility'],
        channelWidth: ['Channel width', 'Wider channels improve throughput on low-interference bands.', 'Advanced'],
        wirelessMode: ['Wireless mode', 'Choose a supported wireless standard or let driver decide.', 'Advanced']
      },
      defaultSettings: {
        transmit: 'Highest',
        powerSaving: 'Maximum Performance',
        band: is6E ? '5 GHz' : 'Auto',
        roaming: 'Medium-Low',
        channelWidth: 'Auto',
        wirelessMode: 'Auto'
      }
    };
  }

  // Wired / Ethernet Adapter
  const name = adapter.display_name || adapter.name || '';
  const speed = Number(adapter.link_speed_mbps || 1000);
  const is2_5G = speed >= 2500 || /2\.5G|I225|I226|RTL8125/i.test(name);

  const speedOptions = ['Auto Negotiation'];
  if (is2_5G) speedOptions.push('2.5 Gbps Full Duplex');
  speedOptions.push('1.0 Gbps Full Duplex', '100 Mbps Full Duplex');

  return {
    type: 'wired',
    displayName: adapter.display_name || adapter.name || 'Ethernet Controller',
    options: {
      flowControl: ['Disabled (Low Latency)', 'Rx & Tx Enabled', 'Rx Only', 'Tx Only'],
      energyEfficient: ['Disabled (Low Latency)', 'Enabled (Eco Power)'],
      speedDuplex: speedOptions,
      interruptModeration: ['Adaptive (Balanced)', 'Disabled (Min Ping)', 'Enabled (Low CPU)'],
      rss: ['Enabled (Multi-Core)', 'Disabled'],
      jumboFrames: ['Disabled (1500 MTU)', '9014 Bytes (Jumbo 9K)']
    },
    meta: {
      flowControl: ['Flow Control', 'Disabling avoids pause frames and micro-stutter during online gaming.', 'Performance'],
      energyEfficient: ['Energy Efficient Ethernet', 'Disabling prevents PHY transition sleep latency.', 'Low Latency'],
      speedDuplex: ['Speed & Duplex', 'Configure link negotiation mode and line rate.', 'Hardware'],
      interruptModeration: ['Interrupt Moderation', 'Controls rate at which NIC interrupts the CPU.', 'Gaming Tuning'],
      rss: ['Receive Side Scaling (RSS)', 'Distributes receive network processing across CPU cores.', 'Multi-Queue'],
      jumboFrames: ['Jumbo Packet Frame Size', 'Standard 1500 MTU for internet gaming or 9K for LAN transfers.', 'Advanced']
    },
    defaultSettings: {
      flowControl: 'Disabled (Low Latency)',
      energyEfficient: 'Disabled (Low Latency)',
      speedDuplex: 'Auto Negotiation',
      interruptModeration: 'Adaptive (Balanced)',
      rss: 'Enabled (Multi-Core)',
      jumboFrames: 'Disabled (1500 MTU)'
    }
  };
}

export function getDefaultAdapterSettings(adapter) {
  return getAdapterCapabilities(adapter).defaultSettings;
}

export function render(state) {
  const adapters = Array.isArray(state?.adapters) ? state.adapters : [];
  const selectedName = state?.selectedAdapter || state?.network || (adapters[0]?.name || '');
  const currentAdapter = adapters.find(a => a.name === selectedName || a.id === selectedName) || adapters[0] || null;

  const capabilities = getAdapterCapabilities(currentAdapter);
  const settingsKeys = Object.keys(capabilities.meta);

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">DEVICE CONTROL</div>
        <h1>Adapter Center</h1>
        <p>Dynamic hardware driver tuning and link configuration.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="scan-adapter">⌕ SCAN CAPABILITIES</button>
      </div>
    </div>

    <div class="status-banner">
      <div class="status-icon">⌁</div>
      <div style="flex:1">
        <strong>Hardware Abstraction Layer active: ${esc(capabilities.displayName)}</strong>
        <span>${currentAdapter ? `${currentAdapter.is_wireless ? 'Wireless Interface' : 'Wired Interface'} · ${currentAdapter.link_speed_mbps || '--'} Mbps link rate` : 'Cold-start mode. Click Scan to probe live adapters.'}</span>
      </div>
      <span class="pill ${currentAdapter?.is_up ? 'good' : ''}">${currentAdapter?.is_up ? 'ONLINE' : 'READY'}</span>
    </div>

    ${adapters.length > 1 ? `
      <div class="page-toolbar" style="margin-bottom:16px">
        <label style="display:flex;align-items:center;gap:10px;font-size:13px;font-weight:600">
          <span>Active Interface:</span>
          <select id="adapterSelect" data-action="select-tuning-adapter" style="padding:6px 12px;border-radius:6px;background:var(--bg-panel,#17191c);color:inherit;border:1px solid var(--border-color,#303339)">
            ${adapters.map(a => `
              <option value="${esc(a.name)}" ${a.name === selectedName ? 'selected' : ''}>${esc(a.display_name || a.name)} (${a.is_wireless ? 'Wi-Fi' : 'Ethernet'})</option>
            `).join('')}
          </select>
        </label>
      </div>
    ` : ''}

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
          <input id="adapterSearch" type="search" placeholder="Search parameters e.g. flow control, power, band…">
        </label>
        <div class="page-grid-2" id="adapterSettingGrid">
          ${settingsKeys.map(key => {
            const meta = capabilities.meta[key];
            const opts = capabilities.options[key] || [];
            const currentValue = state?.pendingAdapterSettings?.[key] ?? state?.adapterSettings?.[key] ?? capabilities.defaultSettings[key] ?? opts[0];
            return `
              <div class="setting-item adapter-setting" data-setting-search="${esc((meta[0] + ' ' + meta[1] + ' ' + key).toLowerCase())}">
                <div class="setting-item-top">
                  <div>
                    <h3>${esc(meta[0])}</h3>
                    <p>${esc(meta[1])}</p>
                  </div>
                  <span class="setting-badge">${esc(meta[2])}</span>
                </div>
                <select data-adapter-key="${esc(key)}" aria-label="${esc(meta[0])}">
                  ${opts.map(v => `
                    <option ${currentValue === v ? 'selected' : ''}>${esc(v)}</option>
                  `).join('')}
                </select>
              </div>
            `;
          }).join('')}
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
            <h2>Optimization recommendations</h2>
            <div class="panel-sub">Tuning guidelines based on interface type</div>
          </div>
        </div>
        ${capabilities.type === 'wired' ? `
          <div class="device-row">
            <div class="device-icon">⌁</div>
            <div class="row-main">
              <div class="row-title">Disable Flow Control</div>
              <div class="row-sub">Prevents latency-inducing pause frames during online gaming.</div>
            </div>
          </div>
          <div class="device-row">
            <div class="device-icon">◉</div>
            <div class="row-main">
              <div class="row-title">Disable Energy Efficient Ethernet</div>
              <div class="row-sub">Prevents PHY low-power sleep transitions and wake latency.</div>
            </div>
          </div>
          <div class="device-row">
            <div class="device-icon">↻</div>
            <div class="row-main">
              <div class="row-title">Adaptive Interrupt Moderation</div>
              <div class="row-sub">Maintains responsive packet delivery with balanced CPU overhead.</div>
            </div>
          </div>
        ` : capabilities.type === 'cellular' ? `
          <div class="device-row">
            <div class="device-icon">⌁</div>
            <div class="row-main">
              <div class="row-title">Low-Latency CDC-NCM Mode</div>
              <div class="row-sub">Minimizes packet encapsulation overhead for mobile tethering.</div>
            </div>
          </div>
          <div class="device-row">
            <div class="device-icon">◉</div>
            <div class="row-main">
              <div class="row-title">Disable USB Link Suspend</div>
              <div class="row-sub">Prevents host controller sleep latency on USB interfaces.</div>
            </div>
          </div>
          <div class="device-row">
            <div class="device-icon">↻</div>
            <div class="row-main">
              <div class="row-title">Prioritize Game Traffic</div>
              <div class="row-sub">Restricts non-gaming background bandwidth on metered links.</div>
            </div>
          </div>
        ` : `
          <div class="device-row">
            <div class="device-icon">⌁</div>
            <div class="row-main">
              <div class="row-title">Maximum Performance Power Plan</div>
              <div class="row-sub">Prevents Wi-Fi power saving sleep states during gaming.</div>
            </div>
          </div>
          <div class="device-row">
            <div class="device-icon">◉</div>
            <div class="row-main">
              <div class="row-title">Preferred 5 GHz / 6 GHz</div>
              <div class="row-sub">Minimizes packet contention from Bluetooth and 2.4 GHz interference.</div>
            </div>
          </div>
          <div class="device-row">
            <div class="device-icon">↻</div>
            <div class="row-main">
              <div class="row-title">Fast Channel Width</div>
              <div class="row-sub">Wide channels improve burst rate and airtime efficiency.</div>
            </div>
          </div>
        `}
        <div class="callout" style="margin-top:12px">
          Changes are validated through the Hardware Abstraction Layer before being committed to operating system devices.
        </div>
      </section>
    </div>
  `;
}
