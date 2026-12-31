/**
 * Games Screen Controller
 */

import { esc } from '../state.js';

export const defaultGames = [
  { name: 'VALORANT', abbr: 'V', genre: 'Tactical shooter', desc: 'Competitive profile · low latency', profile: 'Competitive', status: 'Ready' },
  { name: 'Counter-Strike 2', abbr: 'CS', genre: 'Tactical shooter', desc: 'Stable routes · low jitter', profile: 'Competitive', status: 'Ready' },
  { name: 'Apex Legends', abbr: 'A', genre: 'Battle royale', desc: 'Adaptive route selection', profile: 'Balanced', status: 'Ready' },
  { name: 'Fortnite', abbr: 'F', genre: 'Battle royale', desc: 'Game traffic prioritized', profile: 'Competitive', status: 'Ready' },
  { name: 'Overwatch 2', abbr: 'O', genre: 'Team shooter', desc: 'Latency-aware network profile', profile: 'Balanced', status: 'Ready' }
];

export function render(state) {
  const games = [
    ...defaultGames,
    ...(state.customGames || []).map(name => ({
      name,
      abbr: name.slice(0, 2).toUpperCase(),
      genre: 'Custom game',
      desc: 'Custom profile · review dependencies',
      profile: state.profile,
      status: 'Added',
      custom: true
    }))
  ];

  const detected = Array.isArray(state.detectedProcesses) ? state.detectedProcesses : [];

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">LIBRARY</div>
        <h1>Your games</h1>
        <p>Game-aware profiles, live process detection, and session controls.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="scan-processes">⌕ SCAN PROCESSES</button>
      </div>
    </div>

    <div class="page-toolbar">
      <label class="page-search">
        <span>⌕</span>
        <input id="gameFilter" type="search" placeholder="Search your library…">
      </label>
      <div class="inline-actions" style="flex:1;min-width:240px">
        <input id="customGameInput" class="page-input" type="text" placeholder="Add game title or executable…" style="max-width:240px">
        <button class="btn btn-primary" data-action="add-game">＋ ADD GAME</button>
      </div>
      <span class="pill">${games.length} PROFILES</span>
      <label class="pill" style="gap:8px">
        Auto-detect games
        <input class="toggle" type="checkbox" data-setting="autoDetect" ${state.settings.autoDetect ? 'checked' : ''} aria-label="Automatically detect games">
      </label>
    </div>

    <div class="game-grid" id="gameGrid">
      ${games.map(g => `
        <article class="game-card" data-game-card data-game-name="${esc(g.name.toLowerCase())}">
          <div class="game-title-row">
            <div class="game-symbol">${esc(g.abbr)}</div>
            <span class="pill ${g.status === 'Ready' ? 'good' : ''}">${g.status.toUpperCase()}</span>
          </div>
          <div class="game-title">${esc(g.name)}</div>
          <div class="row-sub">${esc(g.genre)}</div>
          <p>${esc(g.desc)}</p>
          <div><span class="setting-badge">${esc(g.profile)}</span></div>
          <div class="game-card-footer">
            <button class="btn btn-primary btn-sm" data-action="play-game" data-game="${esc(g.name)}">START SESSION</button>
            <button class="btn btn-secondary btn-sm" data-action="game-profile" data-game="${esc(g.name)}" data-profile="${esc(g.profile)}">PROFILE</button>
            ${g.custom ? `<button class="btn btn-quiet btn-sm" data-action="remove-custom-game" data-game="${esc(g.name)}">REMOVE</button>` : ''}
          </div>
        </article>
      `).join('')}
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Detected running processes</h2>
            <div class="panel-sub">Live OS process scan for known games and helpers</div>
          </div>
          <span class="pill">${detected.length} DETECTED</span>
        </div>
        ${detected.length ? detected.map(proc => `
          <div class="device-row">
            <div class="device-icon">${proc.matched_game ? '◈' : '◉'}</div>
            <div class="row-main">
              <div class="row-title">${esc(proc.name)} <span class="small muted">(PID ${proc.pid})</span></div>
              <div class="row-sub">${esc(proc.cmdline || proc.name)}</div>
            </div>
            <span class="pill ${proc.matched_game ? 'good' : ''}">${esc(proc.matched_game ? proc.matched_game.toUpperCase() : 'PROCESS')}</span>
          </div>
        `).join('') : `
          <div class="empty-state" style="margin-top:12px">
            <strong>No known game processes currently running</strong>
            Click SCAN PROCESSES to inspect live OS processes via the backend ProcessWatcher.
          </div>
        `}
        <div class="page-footnote">Detection engine inspects live OS process tables before suggesting or applying isolation.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Game profile behavior</h2>
            <div class="panel-sub">Active session rules and network binding</div>
          </div>
        </div>
        <div class="metric-line"><span>Current profile</span><strong>${esc(state.profile)}</strong></div>
        <div class="metric-line"><span>Preferred network</span><strong>${esc(state.network || 'None selected')}</strong></div>
        <div class="metric-line"><span>Gaming Lockdown</span><strong>${state.lockdown ? 'On' : 'Off'}</strong></div>
        <button class="btn btn-secondary btn-sm" data-action="goto-page" data-page="Gaming Mode" style="margin-top:14px">OPEN GAMING MODE</button>
      </section>
    </div>
  `;
}
