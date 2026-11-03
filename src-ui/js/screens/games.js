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
    ...state.customGames.map(name => ({
      name,
      abbr: name.slice(0, 2).toUpperCase(),
      genre: 'Custom game',
      desc: 'Custom profile · review dependencies',
      profile: state.profile,
      status: 'Added'
    }))
  ];

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">LIBRARY</div>
        <h1>Your games</h1>
        <p>Game-aware profiles, network rules and session controls.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-primary" data-action="add-game">＋ ADD GAME</button>
      </div>
    </div>

    <div class="page-toolbar">
      <label class="page-search">
        <span>⌕</span>
        <input id="gameFilter" type="search" placeholder="Search your library…">
      </label>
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
          </div>
        </article>
      `).join('')}
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Recently detected</h2>
            <div class="panel-sub">Apps that may be part of a game session</div>
          </div>
        </div>
        <div class="device-row">
          <div class="device-icon">◈</div>
          <div class="row-main">
            <div class="row-title">Game launcher</div>
            <div class="row-sub">Steam / Riot Client / Epic Games</div>
          </div>
          <span class="pill good">KNOWN</span>
        </div>
        <div class="device-row">
          <div class="device-icon">◉</div>
          <div class="row-main">
            <div class="row-title">Anti-cheat / helper</div>
            <div class="row-sub">Requires per-game verification</div>
          </div>
          <span class="pill">REVIEW</span>
        </div>
        <div class="page-footnote">Detection engine verifies processes before applying isolation.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Game profile behavior</h2>
            <div class="panel-sub">Active session rules and network binding</div>
          </div>
        </div>
        <div class="metric-line"><span>Current profile</span><strong>${esc(state.profile)}</strong></div>
        <div class="metric-line"><span>Preferred network</span><strong>${esc(state.network)}</strong></div>
        <div class="metric-line"><span>Gaming Lockdown</span><strong>${state.lockdown ? 'On' : 'Off'}</strong></div>
        <button class="btn btn-secondary btn-sm" data-action="goto-page" data-page="Gaming Mode" style="margin-top:14px">OPEN GAMING MODE</button>
      </section>
    </div>
  `;
}
