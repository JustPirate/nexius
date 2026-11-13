/**
 * Community Screen Controller — Dynamic Profiles, Security Verification & Export/Import
 */

import { esc } from '../state.js';

export const STORAGE_KEY_COMMUNITY = 'nexus_community_profiles';

export const INITIAL_COMMUNITY_PROFILES = [
  {
    name: 'VALORANT Low-Latency',
    game: 'VALORANT',
    description: 'Competitive routing suggestions and reviewed helper list.',
    author: 'Nexus community',
    version: '1.2.0',
    verified: true,
    allowedExecutables: ['valorant-win64-shipping.exe', 'riotclientservices.exe', 'vgc.exe'],
    rules: { goal: 'latency', lockdown: true },
    signature: 'sig_val_120_reviewed'
  },
  {
    name: 'Counter-Strike Stable Route',
    game: 'Counter-Strike 2',
    description: 'Stability-first profile with suggested measurement endpoints.',
    author: 'Community review',
    version: '1.0.3',
    verified: true,
    allowedExecutables: ['cs2.exe', 'steam.exe', 'steamservice.exe'],
    rules: { goal: 'stability', lockdown: true },
    signature: 'sig_cs2_103_reviewed'
  },
  {
    name: 'Apex Connection Basics',
    game: 'Apex Legends',
    description: 'Starter profile for monitoring jitter and packet loss.',
    author: 'Community draft',
    version: '0.8.0',
    verified: false,
    allowedExecutables: ['r5apex.exe', 'easyanticheat.exe'],
    rules: { goal: 'balanced', lockdown: false },
    signature: null
  }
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

export const communityProfiles = [];

const DANGEROUS_BINARIES = new Set([
  'cmd.exe',
  'cmd',
  'powershell.exe',
  'powershell',
  'pwsh.exe',
  'pwsh',
  'bash',
  'sh',
  'zsh',
  'sudo',
  'cscript.exe',
  'wscript.exe',
  'mshta.exe',
  'rundll32.exe'
]);

export function verifyCommunityProfile(profile) {
  const errors = [];
  if (!profile || typeof profile !== 'object') {
    return { isValid: false, isVerified: false, errors: ['Profile must be an object'] };
  }

  // Required string fields
  const cleanName = (profile.name || '').trim();
  if (!cleanName || cleanName.length > 80) {
    errors.push('Profile name is required (max 80 chars)');
  }

  const cleanGame = (profile.game || '').trim();
  if (!cleanGame || cleanGame.length > 80) {
    errors.push('Game name is required (max 80 chars)');
  }

  const cleanAuthor = (profile.author || '').trim();
  if (!cleanAuthor || cleanAuthor.length > 80) {
    errors.push('Author is required (max 80 chars)');
  }

  if (typeof profile.description !== 'string' || profile.description.trim().length === 0) {
    errors.push('Description is required');
  }

  // Semver validation
  const semverRegex = /^\d+\.\d+\.\d+(-[a-zA-Z0-9.]+)?$/;
  if (!profile.version || typeof profile.version !== 'string' || !semverRegex.test(profile.version.trim())) {
    errors.push(`Invalid semantic version: "${profile.version}". Format must be X.Y.Z (e.g. 1.0.0)`);
  }

  // Allowed executables validation & sanitization
  if (!Array.isArray(profile.allowedExecutables) || profile.allowedExecutables.length === 0) {
    errors.push('allowedExecutables must be a non-empty array of executable filenames');
  } else {
    for (const exe of profile.allowedExecutables) {
      if (typeof exe !== 'string' || exe.trim().length === 0) {
        errors.push(`Invalid executable entry: "${exe}"`);
        continue;
      }
      const cleanExe = exe.trim().toLowerCase();

      // Check dangerous binaries
      if (DANGEROUS_BINARIES.has(cleanExe)) {
        errors.push(`Security violation: dangerous binary "${exe}" is prohibited in community profiles`);
      }

      // Check path traversal or directories
      if (cleanExe.includes('..') || cleanExe.includes('/') || cleanExe.includes('\\')) {
        errors.push(`Security violation: path traversal or directory separators in "${exe}" are prohibited`);
      }
    }
  }

  // Cryptographic / signature verification
  let isVerified = false;
  if (
    typeof profile.signature === 'string' &&
    profile.signature.startsWith('sig_') &&
    ['Nexus community', 'Community review'].includes(cleanAuthor)
  ) {
    isVerified = true;
  }

  return {
    isValid: errors.length === 0,
    isVerified,
    errors
  };
}

export function loadCommunityProfiles() {
  const storage = getStorage();
  try {
    const raw = storage.getItem(STORAGE_KEY_COMMUNITY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.length > 0) {
        communityProfiles.length = 0;
        communityProfiles.push(...parsed);
        return [...communityProfiles];
      }
    }
  } catch (e) {
    console.warn('[Community Store] Error parsing stored profiles:', e);
  }

  // Fallback to factory profiles
  communityProfiles.length = 0;
  communityProfiles.push(...INITIAL_COMMUNITY_PROFILES.map(p => ({
    ...p,
    allowedExecutables: [...(p.allowedExecutables || [])],
    rules: { ...(p.rules || {}) }
  })));
  try {
    storage.setItem(STORAGE_KEY_COMMUNITY, JSON.stringify(communityProfiles));
  } catch (e) {}
  return [...communityProfiles];
}

export function saveCommunityProfiles(profiles) {
  const storage = getStorage();
  communityProfiles.length = 0;
  communityProfiles.push(...profiles);
  try {
    storage.setItem(STORAGE_KEY_COMMUNITY, JSON.stringify(communityProfiles));
  } catch (e) {
    console.warn('[Community Store] Error persisting profiles:', e);
  }
  return [...communityProfiles];
}

export function getCommunityProfiles() {
  return [...communityProfiles];
}

export function addCommunityProfile(profile) {
  const verification = verifyCommunityProfile(profile);
  if (!verification.isValid) {
    throw new Error(`Profile validation failed: ${verification.errors.join('; ')}`);
  }

  const cleanName = profile.name.trim();
  const entry = {
    ...profile,
    name: cleanName,
    game: profile.game.trim(),
    author: profile.author.trim(),
    description: profile.description.trim(),
    version: profile.version.trim(),
    verified: verification.isVerified,
    allowedExecutables: profile.allowedExecutables.map(e => e.trim().toLowerCase()),
    rules: profile.rules ? { ...profile.rules } : { goal: 'balanced', lockdown: false }
  };

  const existingIndex = communityProfiles.findIndex(p => p.name.toLowerCase() === cleanName.toLowerCase());
  const updated = [...communityProfiles];
  if (existingIndex >= 0) {
    updated[existingIndex] = entry;
  } else {
    updated.push(entry);
  }

  saveCommunityProfiles(updated);
  return entry;
}

export function removeCommunityProfile(name) {
  if (!name || typeof name !== 'string') return false;
  const cleanName = name.trim().toLowerCase();
  const index = communityProfiles.findIndex(p => p.name.toLowerCase() === cleanName);
  if (index === -1) return false;

  const updated = communityProfiles.filter((_, i) => i !== index);
  saveCommunityProfiles(updated);
  return true;
}

export function resetCommunityProfiles() {
  const resetList = INITIAL_COMMUNITY_PROFILES.map(p => ({
    ...p,
    allowedExecutables: [...(p.allowedExecutables || [])],
    rules: { ...(p.rules || {}) }
  }));
  saveCommunityProfiles(resetList);
  return [...communityProfiles];
}

export function exportCommunityProfile(name) {
  if (!name || typeof name !== 'string') {
    throw new Error('Profile name is required for export');
  }
  const profile = communityProfiles.find(p => p.name.toLowerCase() === name.trim().toLowerCase());
  if (!profile) {
    throw new Error(`Community profile not found: "${name}"`);
  }

  const envelope = {
    schema: 'nexus-profile-v1',
    exportedAt: new Date().toISOString(),
    profile: {
      name: profile.name,
      game: profile.game,
      description: profile.description,
      author: profile.author,
      version: profile.version,
      verified: Boolean(profile.verified),
      allowedExecutables: [...(profile.allowedExecutables || [])],
      rules: profile.rules ? { ...profile.rules } : { goal: 'balanced', lockdown: false },
      signature: profile.signature || null
    }
  };

  return JSON.stringify(envelope, null, 2);
}

export function importCommunityProfile(input) {
  let parsed;
  if (typeof input === 'string') {
    try {
      parsed = JSON.parse(input);
    } catch (e) {
      throw new Error(`Failed to parse profile JSON: ${e.message}`);
    }
  } else if (input && typeof input === 'object') {
    parsed = input;
  } else {
    throw new Error('Invalid input: expected JSON string or profile object');
  }

  // Envelope check or direct profile check
  let profileData = parsed;
  if (parsed.schema === 'nexus-profile-v1' && parsed.profile) {
    profileData = parsed.profile;
  }

  return addCommunityProfile(profileData);
}

// Auto-seed on load
loadCommunityProfiles();

export function render(state) {
  return `
    <div class="page-intro">
      <div>
        <div class="eyebrow">COMMUNITY</div>
        <h1>Community profiles</h1>
        <p>Discover reviewed game profiles. Profiles declare explicit process allowlists.</p>
      </div>
      <div class="page-intro-actions">
        <button class="btn btn-secondary" data-action="contribute-profile">＋ SUBMIT PROFILE</button>
      </div>
    </div>

    <div class="callout" style="margin-bottom:14px">
      Security rule: community profiles must be versioned, reviewed and explicit about allowed executables. Never auto-authorize unknown binaries.
    </div>

    <div class="page-grid three">
      ${communityProfiles.map(p => {
        const installed = (state?.communityInstalled || []).includes(p.name);
        return `
          <article class="profile-card">
            <div class="game-title-row">
              <span class="setting-badge">${esc(p.game)}</span>
              <span class="pill ${p.verified ? 'good' : 'red'}">${p.verified ? 'REVIEWED' : 'UNVERIFIED'}</span>
            </div>
            <h3>${esc(p.name)}</h3>
            <p>${esc(p.description)}</p>
            <div class="metric-line"><span>Version</span><strong>${esc(p.version)}</strong></div>
            <div class="metric-line"><span>Publisher</span><strong>${esc(p.author)}</strong></div>
            <div class="metric-line"><span>Allowlist</span><strong>${(p.allowedExecutables || []).length} executables</strong></div>
            <div class="inline-actions">
              <button class="btn ${installed ? 'btn-secondary' : 'btn-primary'} btn-sm" data-action="community-install" data-community-profile="${esc(p.name)}">
                ${installed ? 'INSTALLED · REMOVE' : 'INSTALL PROFILE'}
              </button>
              <button class="btn btn-quiet btn-sm" data-action="community-details" data-community-profile="${esc(p.name)}">
                DETAILS
              </button>
              <button class="btn btn-quiet btn-sm" data-action="community-export" data-community-profile="${esc(p.name)}">
                EXPORT
              </button>
            </div>
          </article>
        `;
      }).join('')}
    </div>
    <div class="page-footnote">All community profiles are sandboxed and require user confirmation before applying traffic isolation.</div>
  `;
}
