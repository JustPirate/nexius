/**
 * Games Screen Controller — Dynamic Catalog & Local Persistence
 */

import { esc } from '../state.js';
import { invoke, isTauri } from '../ipc.js';

export const STORAGE_KEY_GAMES = 'nexus_games_catalog';

export const INITIAL_GAME_CATALOG = [
  { name: 'VALORANT', abbr: 'V', genre: 'Tactical shooter', desc: 'Competitive profile · low latency', profile: 'Competitive', status: 'Ready', isCustom: false },
  { name: 'Counter-Strike 2', abbr: 'CS', genre: 'Tactical shooter', desc: 'Stable routes · low jitter', profile: 'Competitive', status: 'Ready', isCustom: false },
  { name: 'Apex Legends', abbr: 'A', genre: 'Battle royale', desc: 'Adaptive route selection', profile: 'Balanced', status: 'Ready', isCustom: false },
  { name: 'Fortnite', abbr: 'F', genre: 'Battle royale', desc: 'Game traffic prioritized', profile: 'Competitive', status: 'Ready', isCustom: false },
  { name: 'Overwatch 2', abbr: 'O', genre: 'Team shooter', desc: 'Latency-aware network profile', profile: 'Balanced', status: 'Ready', isCustom: false }
];

const memoryFallback = new Map();

export function getStorage() {
  try {
    if (typeof localStorage !== 'undefined' && localStorage !== null) {
      return localStorage;
    }
  } catch (e) {
    // Restricted environment
  }
  return {
    getItem: key => memoryFallback.get(key) ?? null,
    setItem: (key, val) => memoryFallback.set(key, String(val)),
    removeItem: key => memoryFallback.delete(key),
    clear: () => memoryFallback.clear()
  };
}

export const defaultGames = [];

export function loadGameCatalog() {
  const storage = getStorage();
  try {
    const raw = storage.getItem(STORAGE_KEY_GAMES);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.length > 0) {
        defaultGames.length = 0;
        defaultGames.push(...parsed);
        return [...defaultGames];
      }
    }
  } catch (e) {
    console.warn('[Games Catalog] Error parsing stored catalog:', e);
  }

  // Fallback to factory baseline
  defaultGames.length = 0;
  defaultGames.push(...INITIAL_GAME_CATALOG.map(g => ({ ...g })));
  try {
    storage.setItem(STORAGE_KEY_GAMES, JSON.stringify(defaultGames));
  } catch (e) {}
  return [...defaultGames];
}

export function saveGameCatalog(catalog) {
  const storage = getStorage();
  defaultGames.length = 0;
  defaultGames.push(...catalog);
  try {
    storage.setItem(STORAGE_KEY_GAMES, JSON.stringify(defaultGames));
  } catch (e) {
    console.warn('[Games Catalog] Error persisting catalog:', e);
  }
  return [...defaultGames];
}

export function getGameCatalog() {
  return [...defaultGames];
}

export function registerCustomGame(gameData) {
  if (!gameData || typeof gameData !== 'object') {
    throw new Error('Invalid game data: expected an object');
  }
  const cleanName = (gameData.name || '').trim();
  if (!cleanName || cleanName.length > 60) {
    throw new Error('Game name must be between 1 and 60 characters');
  }

  // Duplicate check (case-insensitive)
  if (defaultGames.some(g => g.name.toLowerCase() === cleanName.toLowerCase())) {
    throw new Error(`Game already exists in catalog: ${cleanName}`);
  }

  const newGame = {
    name: cleanName,
    abbr: (gameData.abbr || cleanName.slice(0, 2)).toUpperCase(),
    genre: gameData.genre || 'Custom game',
    desc: gameData.desc || 'Custom profile · review dependencies',
    profile: gameData.profile || 'Competitive',
    status: gameData.status || 'Ready',
    isCustom: true
  };

  const updated = [...defaultGames, newGame];
  saveGameCatalog(updated);
  return newGame;
}

export function unregisterCustomGame(name) {
  if (!name || typeof name !== 'string') return false;
  const cleanName = name.trim().toLowerCase();
  const index = defaultGames.findIndex(g => g.name.toLowerCase() === cleanName);
  if (index === -1) return false;

  const target = defaultGames[index];
  if (!target.isCustom) {
    // Factory presets are protected from deletion
    return false;
  }

  const updated = defaultGames.filter((_, i) => i !== index);
  saveGameCatalog(updated);
  return true;
}

export function resetGameCatalog() {
  const resetList = INITIAL_GAME_CATALOG.map(g => ({ ...g }));
  saveGameCatalog(resetList);
  return [...defaultGames];
}

// Auto-seed catalog on module initialization
loadGameCatalog();

/**
 * Synchronizes real installed games and running gaming processes from the host OS via Tauri.
 */
export async function syncInstalledGames(state) {
  if (!isTauri) return;
  try {
    const [installed, running] = await Promise.all([
      invoke('get_installed_games').catch(() => []),
      invoke('get_running_games').catch(() => [])
    ]);

    if (Array.isArray(running) && state) {
      state.detectedProcesses = running;
    }

    if (Array.isArray(installed) && installed.length > 0) {
      const installedMap = new Map(installed.map(g => [g.name.toLowerCase(), g]));

      // 1. Mark existing games that are installed on host
      for (const g of defaultGames) {
        if (installedMap.has(g.name.toLowerCase())) {
          const hostGame = installedMap.get(g.name.toLowerCase());
          g.is_installed = true;
          g.status = 'Ready';
          g.source = hostGame.source || 'Steam';
          g.executable_path = hostGame.executable_path;
          installedMap.delete(g.name.toLowerCase());
        } else if (!g.isCustom) {
          g.is_installed = false;
          g.status = 'Preset';
        }
      }

      // 2. Prepend newly discovered installed games (like Aimlabs!) to defaultGames
      for (const [_, hostGame] of installedMap) {
        if (!defaultGames.some(g => g.name.toLowerCase() === hostGame.name.toLowerCase())) {
          defaultGames.unshift({
            name: hostGame.name,
            abbr: hostGame.abbr || hostGame.name.slice(0, 2).toUpperCase(),
            genre: hostGame.genre || 'Action / Gaming',
            desc: hostGame.desc || (hostGame.source ? `${hostGame.source} Library` : 'Installed game'),
            profile: hostGame.profile || 'Competitive',
            status: 'Ready',
            isCustom: false,
            is_installed: true,
            source: hostGame.source || 'Steam',
            app_id: hostGame.app_id,
            executable_path: hostGame.executable_path
          });
        }
      }
      saveGameCatalog(defaultGames);
    }
  } catch (err) {
    console.warn('[Game Discovery] Failed to sync host games:', err);
  }
}

export function render(state) {
  const customFromState = (state?.customGames || [])
    .filter(name => !defaultGames.some(g => g.name.toLowerCase() === (name || '').toLowerCase()))
    .map(name => ({
      name,
      abbr: name.slice(0, 2).toUpperCase(),
      genre: 'Custom game',
      desc: 'Custom profile · review dependencies',
      profile: state?.profile || 'Competitive',
      status: 'Added',
      isCustom: true
    }));

  const games = [...defaultGames, ...customFromState];
  const detected = Array.isArray(state?.detectedProcesses) ? state.detectedProcesses : [];

  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">LIBRARY</div>
        <h1>Your games</h1>
        <p>Game-aware profiles, real-time process monitoring and session controls.</p>
      </div>
      <div class="page-intro-actions" style="display:flex;gap:8px">
        <button class="btn btn-secondary" data-action="scan-games">⟳ SCAN SYSTEM</button>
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
        <input class="toggle" type="checkbox" data-setting="autoDetect" ${state?.settings?.autoDetect ? 'checked' : ''} aria-label="Automatically detect games">
      </label>
    </div>

    <div class="game-grid" id="gameGrid">
      ${games.map(g => {
        const isReady = g.is_installed || g.status === 'Ready' || g.status === 'Added';
        const pillText = g.is_installed ? 'INSTALLED' : (g.status === 'Added' ? 'ADDED' : (g.status === 'Preset' ? 'PRESET' : 'READY'));
        const pillClass = isReady ? 'good' : '';
        return `
        <article class="game-card" data-game-card data-game-name="${esc(g.name.toLowerCase())}">
          <div class="game-title-row">
            <div class="game-symbol">${esc(g.abbr)}</div>
            <span class="pill ${pillClass}">${esc(pillText)}</span>
          </div>
          <div class="game-title">
            ${esc(g.name)}
            ${g.source ? `<span class="pill" style="font-size:9px;padding:2px 5px;vertical-align:middle;margin-left:4px">${esc(g.source)}</span>` : ''}
          </div>
          <div class="row-sub">${esc(g.genre)}</div>
          <p>${esc(g.desc)}</p>
          <div><span class="setting-badge">${esc(g.profile)}</span></div>
          <div class="game-card-footer">
            <button class="btn btn-primary btn-sm" data-action="play-game" data-game="${esc(g.name)}">START SESSION</button>
            <button class="btn btn-secondary btn-sm" data-action="game-profile" data-game="${esc(g.name)}" data-profile="${esc(g.profile)}">PROFILE</button>
            ${g.isCustom ? `<button class="btn btn-quiet btn-sm" data-action="remove-game" data-game="${esc(g.name)}">REMOVE</button>` : ''}
          </div>
        </article>
      `;}).join('')}
    </div>

    <div class="page-grid wide-left">
      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Recently detected</h2>
            <div class="panel-sub">Real-time gaming, launcher and anti-cheat processes</div>
          </div>
          <span class="pill good">AUTO-SCAN ACTIVE</span>
        </div>
        ${detected.length > 0 ? detected.map(p => `
          <div class="device-row">
            <div class="device-icon">${p.category === 'Game' ? '◈' : (p.category === 'Launcher' ? '▣' : '◉')}</div>
            <div class="row-main">
              <div class="row-title">${esc(p.name)} <span class="small muted">(${esc(p.category)})</span></div>
              <div class="row-sub">PID ${esc(p.pid)} ${p.exe_path ? '· ' + esc(p.exe_path) : ''}</div>
            </div>
            <span class="pill ${p.status === 'ACTIVE' ? 'good' : (p.status === 'KNOWN' ? 'good' : '')}">${esc(p.status)}</span>
          </div>
        `).join('') : `
          <div class="device-row" style="opacity:0.8">
            <div class="device-icon">◈</div>
            <div class="row-main">
              <div class="row-title">No gaming processes currently running</div>
              <div class="row-sub">Background detector is active. Launch Steam or a game to automatically apply rules.</div>
            </div>
            <span class="pill">LISTENING</span>
          </div>
        `}
        <div class="page-footnote">Detection engine verifies processes before applying isolation.</div>
      </section>

      <section class="page-panel">
        <div class="panel-header">
          <div>
            <h2>Game profile behavior</h2>
            <div class="panel-sub">Active session rules and network binding</div>
          </div>
        </div>
        <div class="metric-line"><span>Current profile</span><strong>${esc(state?.profile || 'Competitive')}</strong></div>
        <div class="metric-line"><span>Preferred network</span><strong>${esc(state?.network || 'Wi-Fi')}</strong></div>
        <div class="metric-line"><span>Gaming Lockdown</span><strong>${state?.lockdown ? 'On' : 'Off'}</strong></div>
        <button class="btn btn-secondary btn-sm" data-action="goto-page" data-page="Gaming Mode" style="margin-top:14px">OPEN GAMING MODE</button>
      </section>
    </div>
  `;
}
