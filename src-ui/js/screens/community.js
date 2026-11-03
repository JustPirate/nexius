/**
 * Community Screen Controller
 */

import { esc } from '../state.js';

export const communityProfiles = [
  {
    name: 'VALORANT Low-Latency',
    game: 'VALORANT',
    description: 'Competitive routing suggestions and reviewed helper list.',
    author: 'Nexus community',
    version: '1.2.0',
    verified: true
  },
  {
    name: 'Counter-Strike Stable Route',
    game: 'Counter-Strike 2',
    description: 'Stability-first profile with suggested measurement endpoints.',
    author: 'Community review',
    version: '1.0.3',
    verified: true
  },
  {
    name: 'Apex Connection Basics',
    game: 'Apex Legends',
    description: 'Starter profile for monitoring jitter and packet loss.',
    author: 'Community draft',
    version: '0.8.0',
    verified: false
  }
];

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
        const installed = state.communityInstalled.includes(p.name);
        return `
          <article class="profile-card">
            <div class="game-title-row">
              <span class="setting-badge">${esc(p.game)}</span>
              <span class="pill ${p.verified ? 'good' : 'red'}">${p.verified ? 'REVIEWED' : 'UNVERIFIED'}</span>
            </div>
            <h3>${esc(p.name)}</h3>
            <p>${esc(p.description)}</p>
            <div class="metric-line"><span>Version</span><strong>${p.version}</strong></div>
            <div class="metric-line"><span>Publisher</span><strong>${esc(p.author)}</strong></div>
            <div class="inline-actions">
              <button class="btn ${installed ? 'btn-secondary' : 'btn-primary'} btn-sm" data-action="community-install" data-community-profile="${esc(p.name)}">
                ${installed ? 'INSTALLED · REMOVE' : 'INSTALL PROFILE'}
              </button>
              <button class="btn btn-quiet btn-sm" data-action="community-details" data-community-profile="${esc(p.name)}">
                DETAILS
              </button>
            </div>
          </article>
        `;
      }).join('')}
    </div>
    <div class="page-footnote">All community profiles are sandboxed and require user confirmation before applying traffic isolation.</div>
  `;
}
