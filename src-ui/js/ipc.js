/**
 * Dual-Mode IPC Bridge for Nexus Net (Tauri v2 Desktop + Browser Mock Fallback)
 */

export const isTauri = typeof window !== 'undefined' &&
  Boolean(window.__TAURI__?.core?.invoke);

/**
 * Invokes an IPC command or dispatches to browser mock.
 * @param {string} command - IPC command name
 * @param {Object} [args={}] - Command payload
 * @returns {Promise<any>}
 */
export async function invoke(command, args = {}) {
  const safeArgs = args || {};
  if (isTauri) {
    try {
      return await window.__TAURI__.core.invoke(command, safeArgs);
    } catch (error) {
      console.error(`[IPC Error: ${command}]`, error);
      throw error;
    }
  } else {
    return await mockInvoke(command, safeArgs);
  }
}

/**
 * Listens for backend push events or simulates mock events.
 * @param {string} event - Event name
 * @param {Function} callback - Event listener callback receiving { payload }
 * @returns {Promise<Function>} - Promise resolving to unlisten function
 */
export async function listen(event, callback) {
  if (isTauri && window.__TAURI__?.event?.listen) {
    return await window.__TAURI__.event.listen(event, callback);
  } else {
    return mockListen(event, callback);
  }
}

/**
 * Initializes custom titlebar window controls.
 */
export function initWindowControls() {
  const minBtn = document.getElementById('winMinimizeBtn');
  const maxBtn = document.getElementById('winMaximizeBtn');
  const closeBtn = document.getElementById('winCloseBtn');

  if (minBtn) {
    minBtn.addEventListener('click', async () => {
      if (isTauri && window.__TAURI__?.window) {
        await window.__TAURI__.window.getCurrentWindow().minimize();
      } else {
        console.debug('[Mock IPC] Window minimize clicked');
      }
    });
  }

  if (maxBtn) {
    maxBtn.addEventListener('click', async () => {
      if (isTauri && window.__TAURI__?.window) {
        await window.__TAURI__.window.getCurrentWindow().toggleMaximize();
      } else {
        console.debug('[Mock IPC] Window toggle maximize clicked');
      }
    });
  }

  if (closeBtn) {
    closeBtn.addEventListener('click', async () => {
      if (isTauri && window.__TAURI__?.window) {
        await window.__TAURI__.window.getCurrentWindow().close();
      } else {
        console.debug('[Mock IPC] Window close clicked (mock hide)');
      }
    });
  }
}

/**
 * Browser mock command dispatcher
 */
async function mockInvoke(command, args) {
  args = args || {};
  console.debug(`[Mock IPC] -> ${command}`, args);
  // Add 40ms realistic asynchronous microtask latency
  await new Promise(r => setTimeout(r, 40));

  switch (command) {
    case 'get_network_adapters':
      return [
        {
          id: 'eth0',
          name: 'Ethernet',
          display_name: 'Intel(R) Ethernet Controller I225-V',
          ip_addresses: ['192.168.1.150'],
          gateway: '192.168.1.1',
          is_up: true,
          is_wireless: false,
          link_speed_mbps: 1000,
          current_metric: 25,
          adapter_type: 'Ethernet',
          ip_address: '192.168.1.150',
          is_active: true,
          is_default: false
        },
        {
          id: 'wlan0',
          name: 'Wi-Fi',
          display_name: 'Intel(R) Wi-Fi 6E AX211 160MHz',
          ip_addresses: ['192.168.1.151'],
          gateway: '192.168.1.1',
          is_up: true,
          is_wireless: true,
          link_speed_mbps: 512,
          current_metric: 10,
          adapter_type: 'Wi-Fi',
          ip_address: '192.168.1.151',
          is_active: true,
          is_default: true
        },
        {
          id: 'usb0',
          name: 'USB tethering',
          display_name: 'Remote NDIS Compatible Device',
          ip_addresses: ['192.168.42.129'],
          gateway: '192.168.42.1',
          is_up: true,
          is_wireless: false,
          link_speed_mbps: 312,
          current_metric: 35,
          adapter_type: 'Cellular',
          ip_address: '192.168.42.129',
          is_active: true,
          is_default: false
        }
      ];

    case 'get_live_metrics':
      return {
        'Wi-Fi': { latency_ms: 9.2, jitter_ms: 1.1, packet_loss_pct: 0.0, bytes_rx_sec: 67108864, bytes_tx_sec: 19398656, throughput_mbps: 512, last_updated: Math.floor(Date.now() / 1000) },
        'Ethernet': { latency_ms: 21.0, jitter_ms: 2.4, packet_loss_pct: 0.0, bytes_rx_sec: 131072000, bytes_tx_sec: 131072000, throughput_mbps: 1000, last_updated: Math.floor(Date.now() / 1000) },
        'USB tethering': { latency_ms: 28.0, jitter_ms: 4.8, packet_loss_pct: 0.0, bytes_rx_sec: 40894464, bytes_tx_sec: 12582912, throughput_mbps: 312, last_updated: Math.floor(Date.now() / 1000) }
      };

    case 'evaluate_optimal_route': {
      const goal = args.goal || args.optimization_goal || 'latency';
      const candidates = [
        { name: 'Wi-Fi', latency: 9.2, jitter: 1.1, loss: 0.0, speed: 512, latScore: 96, stabScore: 98, tpScore: 51 },
        { name: 'Ethernet', latency: 21.0, jitter: 2.4, loss: 0.0, speed: 1000, latScore: 75, stabScore: 90, tpScore: 100 },
        { name: 'USB tethering', latency: 28.0, jitter: 4.8, loss: 0.0, speed: 312, latScore: 62, stabScore: 76, tpScore: 31 }
      ];

      const rankings = candidates.map(c => {
        let score = c.latScore;
        if (goal === 'balanced' || goal === 'balanced-gaming') {
          score = Math.round(c.latScore * 0.55 + c.stabScore * 0.30 + c.tpScore * 0.15);
        } else if (goal === 'throughput' || goal === 'maximum-throughput') {
          score = c.tpScore;
        } else if (goal === 'stability' || goal === 'most-stable') {
          score = c.stabScore;
        }
        return {
          name: c.name,
          score,
          latency_score: c.latScore,
          stability_score: c.stabScore,
          throughput_score: c.tpScore
        };
      }).sort((a, b) => b.score - a.score);

      const winner = rankings[0];
      const explanation = (goal === 'throughput' || goal === 'maximum-throughput')
        ? (winner.name === 'Ethernet'
            ? 'Ethernet has the highest sample throughput at 1 Gbps. This favors downloads and high-throughput tasks over minimum ping.'
            : `${winner.name} has the highest sample throughput at ${winner.throughput_score * 10} Mbps.`)
        : ((goal === 'stability' || goal === 'most-stable')
            ? `${winner.name} has the best sample stability score from jitter and packet-loss measurements.`
            : ((goal === 'balanced' || goal === 'balanced-gaming')
                ? `${winner.name} scores highest when latency, stability and throughput are combined with the current balanced weights.`
                : `${winner.name} has the strongest latency-first score: 9.2 ms RTT, 1.1 ms jitter, and 0.0% sample loss.`));

      const scores = {};
      const rationales = {};
      candidates.forEach(c => {
        const found = rankings.find(r => r.name === c.name);
        scores[c.name] = {
          composite: found ? found.score : c.latScore,
          latency_score: c.latScore,
          stability_score: c.stabScore,
          throughput_score: c.tpScore
        };
        rationales[c.name] = `${c.name} score is evaluated for ${goal}.`;
      });

      return {
        recommended_adapter: winner.name,
        explanation,
        rankings,
        current_adapter: 'Ethernet',
        confidence_score: winner.score,
        scores,
        rationales,
        should_switch: winner.name !== 'Ethernet'
      };
    }

    case 'apply_preferred_route': {
      const adapterName = args.adapter_name || args.adapterName || 'Wi-Fi';
      return {
        success: true,
        active_preferred: adapterName,
        metric_assigned: 5,
        adapter_name: adapterName,
        assigned_metric: 5,
        message: `Active preferred route updated: ${adapterName} assigned metric 5`
      };
    }

    case 'set_gaming_lockdown': {
      const isEnabled = Boolean(args.enabled ?? args.enable ?? true);
      const timeout = Number(args.timeout_minutes ?? args.lease_minutes ?? 15);
      const allowed = args.allowed_executables || [];
      return {
        status: isEnabled ? 'active' : 'inactive',
        blocked_app_count_estimate: isEnabled ? 12 : 0,
        expires_at_unix: isEnabled ? Math.floor(Date.now() / 1000) + timeout * 60 : 0,
        active: isEnabled,
        blocked_interfaces: [],
        firewall_rules_count: isEnabled ? 4 : 0,
        watchdog_lease_seconds: isEnabled ? timeout * 60 : 0,
        message: isEnabled
          ? `Gaming lockdown activated with ${allowed.length} allowed applications.`
          : 'Gaming lockdown disarmed. All traffic permitted.'
      };
    }

    case 'emergency_unlock':
      return {
        cleared: true,
        message: 'All firewall restrictions removed; metrics normalized.',
        success: true,
        rules_flushed: 4,
        metrics_restored: true
      };

    default:
      console.warn(`[Mock IPC] Unknown command: ${command}`);
      throw new Error(`Unknown command: ${command}`);
  }
}

/**
 * Browser mock push event subscriber
 */
function mockListen(event, callback) {
  if (event === 'telemetry://tick') {
    const timer = setInterval(() => {
      const adapters = ['Wi-Fi', 'Ethernet', 'USB tethering'];
      const target = adapters[Math.floor(Math.random() * adapters.length)];
      const baseLat = target === 'Wi-Fi' ? 9.2 : target === 'Ethernet' ? 21.0 : 28.0;
      const baseJitter = target === 'Wi-Fi' ? 1.1 : target === 'Ethernet' ? 2.4 : 4.8;

      const latency = Math.max(1, +(baseLat + (Math.random() - 0.5) * 1.6).toFixed(1));
      const jitter = Math.max(0.1, +(baseJitter + (Math.random() - 0.5) * 0.4).toFixed(1));
      const loss = Math.random() < 0.03 ? 1.0 : 0.0;
      const throughput = target === 'Ethernet' ? 1000 : target === 'Wi-Fi' ? 512 : 312;

      callback({
        payload: {
          adapter: target,
          latency,
          jitter,
          loss,
          throughput,
          timestamp: Date.now()
        }
      });
    }, 1500);

    return () => clearInterval(timer);
  }

  // Non-streaming events return a no-op unlisten function
  return () => {};
}
