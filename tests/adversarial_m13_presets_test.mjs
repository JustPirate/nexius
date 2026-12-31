/**
 * Empirical Adversarial Challenge Suite: Milestone 13 Presets & Prototype Isolation
 *
 * Rigorous adversarial stress testing for:
 * 1. Dynamic Game Catalog (games.js) - collision resistance, boundary validation, factory protection
 * 2. Community Profiles (community.js) - security sanitization, binary blacklist, path traversal, semver
 * 3. Settings Registry (settings.js) - prototype pollution attacks, type coercion defense, config import/export
 * 4. Optimization Profiles (profiles.js) - concrete network rules, built-in preservation, rule lookups
 * 5. Hardware Capabilities (adapterCenter.js) - link speed & interface capability resolution
 * 6. Prototype Isolation (NexusNet_RouteOptimizer.html) - standalone mockup quarantine & zero production footprint
 */

import fs from 'node:fs';
import path from 'node:path';
import * as GamesScreen from '../src-ui/js/screens/games.js';
import * as CommunityScreen from '../src-ui/js/screens/community.js';
import * as ProfilesScreen from '../src-ui/js/screens/profiles.js';
import * as AdapterCenterScreen from '../src-ui/js/screens/adapterCenter.js';
import * as SettingsScreen from '../src-ui/js/screens/settings.js';

let passedAssertions = 0;
let failedAssertions = 0;

function assert(condition, message) {
  if (!condition) {
    failedAssertions++;
    console.error(`  ❌ FAIL: ${message}`);
    throw new Error(`Assertion failed: ${message}`);
  }
  passedAssertions++;
  console.log(`  ✅ PASS [${passedAssertions}]: ${message}`);
}

async function runAdversarialChallenge() {
  console.log('======================================================================');
  console.log('EMPIRICAL ADVERSARIAL CHALLENGE HARNESS: MILESTONE 13 PRESETS AUDIT');
  console.log('======================================================================\n');

  // =========================================================================
  // PHASE 1: DYNAMIC GAME CATALOG STRESS & BOUNDARY TESTING (games.js)
  // =========================================================================
  console.log('--- Phase 1: Dynamic Game Catalog Adversarial Stress Tests ---');
  {
    // 1.1 Initial baseline state
    GamesScreen.resetGameCatalog();
    assert(GamesScreen.defaultGames.length === 5, 'Factory game catalog initializes with exactly 5 baseline titles');
    const baselineNames = GamesScreen.defaultGames.map(g => g.name);
    assert(
      ['VALORANT', 'Counter-Strike 2', 'Apex Legends', 'Fortnite', 'Overwatch 2'].every(name => baselineNames.includes(name)),
      'All 5 baseline titles present in factory catalog'
    );

    // 1.2 Case-insensitive duplicate registration attempts
    const duplicatesToReject = [
      'valorant',
      'VALORANT',
      'Valorant',
      '  counter-strike 2  ',
      'APEX LEGENDS',
      'fortnite',
      'Overwatch 2'
    ];
    for (const dup of duplicatesToReject) {
      let rejected = false;
      try {
        GamesScreen.registerCustomGame({ name: dup });
      } catch (e) {
        rejected = true;
      }
      assert(rejected, `Duplicate game registration rejected for variant: "${dup}"`);
    }

    // 1.3 Boundary validations: empty, whitespace, null, invalid types, oversized names
    const invalidInputs = [
      null,
      undefined,
      '',
      '   ',
      {},
      { name: '' },
      { name: '   \t\n   ' },
      { name: 'A'.repeat(61) } // > 60 chars
    ];
    for (const bad of invalidInputs) {
      let rejected = false;
      try {
        GamesScreen.registerCustomGame(bad);
      } catch (e) {
        rejected = true;
      }
      assert(rejected, `Invalid game registration rejected for input: ${JSON.stringify(bad)}`);
    }

    // 1.4 Exact length boundary: exactly 60 chars accepted
    const exact60 = 'A'.repeat(60);
    const g60 = GamesScreen.registerCustomGame({ name: exact60 });
    assert(g60.name === exact60 && g60.name.length === 60, 'Boundary: exactly 60-character game name successfully registered');
    assert(GamesScreen.unregisterCustomGame(exact60) === true, '60-character boundary game cleanly unregistered');

    // 1.5 Whitespace trimming on registration
    const trimmedGame = GamesScreen.registerCustomGame({ name: '   Dota 2 Reborn   ' });
    assert(trimmedGame.name === 'Dota 2 Reborn', 'Custom game name whitespace is trimmed');
    assert(GamesScreen.defaultGames.some(g => g.name === 'Dota 2 Reborn'), 'Trimmed name stored in defaultGames');

    // 1.6 Duplicate detection against newly added custom game
    let customDupRejected = false;
    try {
      GamesScreen.registerCustomGame({ name: 'dota 2 reborn' });
    } catch (e) {
      customDupRejected = true;
    }
    assert(customDupRejected, 'Case-insensitive collision check applies to custom games');

    // 1.7 Protection of factory presets from deletion
    for (const factoryGame of ['VALORANT', 'Counter-Strike 2', 'Apex Legends', 'Fortnite', 'Overwatch 2']) {
      const deleteResult = GamesScreen.unregisterCustomGame(factoryGame);
      assert(deleteResult === false, `Factory preset "${factoryGame}" protected from unregisterCustomGame`);
      assert(GamesScreen.defaultGames.some(g => g.name === factoryGame), `Factory preset "${factoryGame}" still exists`);
    }

    // Case-insensitive attempt to delete factory preset
    assert(GamesScreen.unregisterCustomGame('valorant') === false, 'Case-insensitive deletion of factory preset rejected');

    // 1.8 Unregistering non-existent game returns false safely
    assert(GamesScreen.unregisterCustomGame('NonExistentGameXYZ') === false, 'Unregistering non-existent game returns false without throwing');
    assert(GamesScreen.unregisterCustomGame('') === false, 'Unregistering empty string returns false');
    assert(GamesScreen.unregisterCustomGame(null) === false, 'Unregistering null returns false');

    // 1.9 High volume batch registration & in-place array sync
    const batchCount = 30;
    for (let i = 0; i < batchCount; i++) {
      GamesScreen.registerCustomGame({
        name: `Batch Game ${i}`,
        genre: 'Benchmark',
        desc: `Stress game instance ${i}`,
        profile: 'Balanced'
      });
    }
    assert(GamesScreen.defaultGames.length === 5 + 1 + batchCount, `Catalog contains all ${batchCount} batch games + 1 custom + 5 factory`);

    // Reload from storage to verify persistent serialization
    const reloaded = GamesScreen.loadGameCatalog();
    assert(reloaded.length === GamesScreen.defaultGames.length, 'Loaded catalog length strictly matches in-memory catalog');
    assert(reloaded.some(g => g.name === 'Batch Game 29'), 'Last batch game persisted and reloaded successfully');

    // Clean up batch games
    for (let i = 0; i < batchCount; i++) {
      assert(GamesScreen.unregisterCustomGame(`Batch Game ${i}`) === true, `Batch Game ${i} cleanly unregistered`);
    }
    GamesScreen.unregisterCustomGame('Dota 2 Reborn');

    // 1.10 Reset catalog restores factory baseline
    const restored = GamesScreen.resetGameCatalog();
    assert(restored.length === 5, 'resetGameCatalog resets defaultGames length back to 5');
    assert(GamesScreen.defaultGames.length === 5, 'defaultGames exported array in-place length is 5');

    // 1.11 Storage corruption resilience
    const storage = GamesScreen.getStorage();
    storage.setItem(GamesScreen.STORAGE_KEY_GAMES, '{malformed: "json", invalid');
    const recovered = GamesScreen.loadGameCatalog();
    assert(Array.isArray(recovered) && recovered.length === 5, 'loadGameCatalog gracefully recovers from corrupt JSON to factory defaults');

    // 1.12 XSS and HTML injection defense in render
    const xssGame = GamesScreen.registerCustomGame({
      name: '<script>alert("xss")</script>',
      abbr: '<X>',
      genre: '<b onmouseover=evil()>',
      desc: '<img src=x onerror=alert(1)>'
    });
    const renderedHtml = GamesScreen.render({ customGames: ['<script>alert("xss")</script>'] });
    assert(!renderedHtml.includes('<script>alert("xss")</script>'), 'XSS payload in game name is strictly HTML-escaped');
    assert(renderedHtml.includes('&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;'), 'Game name rendered with valid HTML entities');
    GamesScreen.unregisterCustomGame('<script>alert("xss")</script>');
    GamesScreen.resetGameCatalog();
  }

  // =========================================================================
  // PHASE 2: COMMUNITY PROFILES SANITIZATION & SECURITY (community.js)
  // =========================================================================
  console.log('\n--- Phase 2: Community Profiles Sanitization Adversarial Stress Tests ---');
  {
    // 2.1 Initial baseline
    CommunityScreen.resetCommunityProfiles();
    assert(CommunityScreen.communityProfiles.length === 3, 'Baseline community profiles initialized to 3');

    // 2.2 Prohibited dangerous binaries blacklist: thorough check across casing
    const dangerousBinaries = [
      'cmd.exe', 'CMD.EXE', 'Cmd.Exe',
      'cmd', 'CMD',
      'powershell.exe', 'POWERSHELL.EXE', 'PowerShell.Exe',
      'powershell', 'POWERSHELL',
      'pwsh.exe', 'PWSH.EXE',
      'pwsh', 'PWSH',
      'bash', 'BASH', 'Bash',
      'sh', 'SH',
      'zsh', 'ZSH',
      'sudo', 'SUDO',
      'cscript.exe', 'CSCRIPT.EXE',
      'wscript.exe', 'WSCRIPT.EXE',
      'mshta.exe', 'MSHTA.EXE',
      'rundll32.exe', 'RUNDLL32.EXE'
    ];

    for (const binary of dangerousBinaries) {
      const payload = {
        name: `Test Exploitation ${binary}`,
        game: 'Target Game',
        author: 'Nexus community',
        description: 'Attempting execution of dangerous utility',
        version: '1.0.0',
        allowedExecutables: ['game.exe', binary]
      };
      const result = CommunityScreen.verifyCommunityProfile(payload);
      assert(result.isValid === false, `Dangerous binary "${binary}" strictly rejected by verifyCommunityProfile`);
      assert(result.errors.some(e => e.toLowerCase().includes(binary.toLowerCase())), `Error explicitly cites "${binary}"`);

      let importBlocked = false;
      try {
        CommunityScreen.importCommunityProfile(payload);
      } catch (e) {
        importBlocked = true;
      }
      assert(importBlocked, `importCommunityProfile strictly blocks dangerous binary "${binary}"`);
    }

    // 2.3 Path traversal and directory separator injection rejection
    const traversalPayloads = [
      '../../etc/passwd',
      '..\\..\\windows\\system32\\cmd.exe',
      './relative/path.exe',
      '.\\relative\\path.exe',
      '/usr/bin/python3',
      'C:\\Program Files\\Malware\\evil.exe',
      'games/launcher/start.exe',
      'games\\launcher\\start.exe',
      '....//hidden.exe'
    ];

    for (const trav of traversalPayloads) {
      const payload = {
        name: `Traversal Test ${trav}`,
        game: 'Target Game',
        author: 'Community review',
        description: 'Path traversal attempt',
        version: '1.0.0',
        allowedExecutables: [trav]
      };
      const result = CommunityScreen.verifyCommunityProfile(payload);
      assert(result.isValid === false, `Path traversal string "${trav}" strictly rejected`);
      assert(result.errors.some(e => e.includes('path traversal') || e.includes('directory separators')), 'Error message cites path traversal');
    }

    // 2.4 Semantic versioning boundary enforcement
    const invalidVersions = [
      '1',
      '1.0',
      'v1.0.0',
      '1.0.0.0',
      '1.0.0-beta@1',
      'beta',
      'latest',
      '',
      '   ',
      null,
      123
    ];
    for (const badVer of invalidVersions) {
      const payload = {
        name: 'Semver Test',
        game: 'Target Game',
        author: 'Community review',
        description: 'Semver test',
        version: badVer,
        allowedExecutables: ['game.exe']
      };
      const result = CommunityScreen.verifyCommunityProfile(payload);
      assert(result.isValid === false, `Malformed semver "${badVer}" strictly rejected`);
    }

    const validVersions = ['0.0.1', '1.0.0', '2.14.3', '1.0.0-beta', '1.2.3-rc.1', '3.0.0-0.3.7'];
    for (const goodVer of validVersions) {
      const payload = {
        name: `Valid Semver ${goodVer}`,
        game: 'Target Game',
        author: 'Nexus community',
        description: 'Valid version profile',
        version: goodVer,
        allowedExecutables: ['game.exe']
      };
      const result = CommunityScreen.verifyCommunityProfile(payload);
      assert(result.isValid === true, `Valid semver "${goodVer}" correctly accepted`);
    }

    // 2.5 Required field constraints & length limits
    const badFieldPayloads = [
      { name: '', game: 'Game', author: 'Author', description: 'Desc', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'A'.repeat(81), game: 'Game', author: 'Author', description: 'Desc', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'Name', game: '', author: 'Author', description: 'Desc', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'Name', game: 'B'.repeat(81), author: 'Author', description: 'Desc', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'Name', game: 'Game', author: '', description: 'Desc', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'Name', game: 'Game', author: 'C'.repeat(81), description: 'Desc', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'Name', game: 'Game', author: 'Author', description: '', version: '1.0.0', allowedExecutables: ['g.exe'] },
      { name: 'Name', game: 'Game', author: 'Author', description: 'Desc', version: '1.0.0', allowedExecutables: [] }
    ];
    for (const badPayload of badFieldPayloads) {
      const result = CommunityScreen.verifyCommunityProfile(badPayload);
      assert(result.isValid === false, `Constraint violation caught for missing/oversized field: ${JSON.stringify(badPayload).slice(0, 50)}...`);
    }

    // 2.6 Signature validation mechanics
    const unverifiedProfile = {
      name: 'Untrusted Modder Profile',
      game: 'Target Game',
      author: 'Unknown Random User',
      description: 'Profile from non-reviewed source',
      version: '1.0.0',
      allowedExecutables: ['moddedgame.exe'],
      signature: 'sig_unverified_payload'
    };
    const vUntrusted = CommunityScreen.verifyCommunityProfile(unverifiedProfile);
    assert(vUntrusted.isValid === true, 'Untrusted profile is structurally valid');
    assert(vUntrusted.isVerified === false, 'Signature from non-community author does NOT grant isVerified');

    // 2.7 Export / Import round-trip with envelope validation
    const exportString = CommunityScreen.exportCommunityProfile('VALORANT Low-Latency');
    assert(typeof exportString === 'string', 'exportCommunityProfile produces JSON string');
    const envelope = JSON.parse(exportString);
    assert(envelope.schema === 'nexus-profile-v1', 'Export envelope specifies schema nexus-profile-v1');
    assert(typeof envelope.exportedAt === 'string', 'Export envelope contains ISO timestamp');
    assert(envelope.profile.name === 'VALORANT Low-Latency', 'Export envelope preserves profile name');
    assert(Array.isArray(envelope.profile.allowedExecutables), 'Export envelope preserves allowedExecutables');

    // Re-importing envelope
    const reimported = CommunityScreen.importCommunityProfile(exportString);
    assert(reimported.name === 'VALORANT Low-Latency', 'Enveloped profile successfully imported');

    // Export non-existent profile throws error
    let exportFailed = false;
    try {
      CommunityScreen.exportCommunityProfile('NonExistentProfile123');
    } catch (e) {
      exportFailed = true;
    }
    assert(exportFailed, 'exportCommunityProfile throws error for non-existent profile');

    // 2.8 In-place synchronization on add and remove
    const initialLen = CommunityScreen.communityProfiles.length;
    const testAdd = CommunityScreen.addCommunityProfile({
      name: 'Apex Predator Pro',
      game: 'Apex Legends',
      author: 'Nexus community',
      description: 'Apex tournament profile',
      version: '1.1.0',
      allowedExecutables: ['r5apex.exe'],
      signature: 'sig_apex_110'
    });
    assert(CommunityScreen.communityProfiles.length === initialLen + 1, 'communityProfiles array length incremented in-place');
    assert(CommunityScreen.communityProfiles.some(p => p.name === 'Apex Predator Pro'), 'Apex Predator Pro added to active array');

    const removeSuccess = CommunityScreen.removeCommunityProfile('Apex Predator Pro');
    assert(removeSuccess === true, 'removeCommunityProfile returned true');
    assert(CommunityScreen.communityProfiles.length === initialLen, 'communityProfiles length restored after removal');

    // 2.9 Storage corruption resilience
    const commStorage = CommunityScreen.getStorage();
    commStorage.setItem(CommunityScreen.STORAGE_KEY_COMMUNITY, '{"corrupt": true');
    const recoveredComm = CommunityScreen.loadCommunityProfiles();
    assert(recoveredComm.length === 3, 'loadCommunityProfiles recovers cleanly to 3 factory profiles on storage corruption');

    // 2.10 XSS escaping in render
    CommunityScreen.addCommunityProfile({
      name: '<script>alert("hack")</script>',
      game: '<img src=x onerror=evil()>',
      author: '<b>Attacker</b>',
      description: '"><iframe src=evil.com></iframe>',
      version: '1.0.0',
      allowedExecutables: ['safe.exe']
    });
    const commHtml = CommunityScreen.render({ communityInstalled: [] });
    assert(!commHtml.includes('<script>alert("hack")</script>'), 'Profile name XSS stripped/escaped');
    assert(!commHtml.includes('<iframe src=evil.com>'), 'Profile description iframe stripped/escaped');
    CommunityScreen.removeCommunityProfile('<script>alert("hack")</script>');
    CommunityScreen.resetCommunityProfiles();
  }

  // =========================================================================
  // PHASE 3: SETTINGS REGISTRY & PROTOTYPE POLLUTION DEFENSE (settings.js)
  // =========================================================================
  console.log('\n--- Phase 3: Settings Registry & Prototype Pollution Defense ---');
  {
    // 3.1 Prototype pollution attack simulation
    const pollutionAttacks = [
      '{"__proto__": {"pollutedKey": "PWNED_1"}}',
      '{"constructor": {"prototype": {"pollutedKey": "PWNED_2"}}}',
      '{"prototype": {"pollutedKey": "PWNED_3"}}',
      '{"settings": {"__proto__": {"isAdmin": true, "superUser": true}}, "adapterSettings": {"__proto__": {"driverRoot": true}}}'
    ];

    for (const attackPayload of pollutionAttacks) {
      const parsedAttack = JSON.parse(attackPayload);
      const sanitized = SettingsScreen.validateSettings(parsedAttack);

      assert(Object.prototype.pollutedKey === undefined, `Global Object.prototype not polluted by payload: ${attackPayload.slice(0, 45)}...`);
      assert(Object.prototype.isAdmin === undefined, 'Object.prototype.isAdmin not polluted');
      assert(Object.prototype.superUser === undefined, 'Object.prototype.superUser not polluted');
      assert(Object.prototype.driverRoot === undefined, 'Object.prototype.driverRoot not polluted');
      assert(sanitized.autoDetect === true, 'Default autoDetect setting preserved');
    }

    // 3.2 Prototype pollution test inside importSettingsJson
    for (const attackPayload of pollutionAttacks) {
      const imported = SettingsScreen.importSettingsJson(attackPayload);
      assert(Object.prototype.pollutedKey === undefined, 'importSettingsJson resists prototype pollution attack');
      assert(typeof imported.settings === 'object', 'importSettingsJson produces structured settings');
      assert(typeof imported.adapterSettings === 'object', 'importSettingsJson produces structured adapterSettings');
    }

    // 3.3 Strict type defense: non-boolean values rejected
    const nonBooleanSettings = {
      autoDetect: 'true',       // string instead of boolean
      localAI: 1,               // number instead of boolean
      startup: null,            // null instead of boolean
      adaptiveProbes: [true],   // array instead of boolean
      anonymize: { value: true },// object instead of boolean
      notifications: false      // valid boolean
    };
    const validated = SettingsScreen.validateSettings(nonBooleanSettings);
    assert(validated.autoDetect === SettingsScreen.DEFAULT_SETTINGS.autoDetect, 'String "true" rejected; defaulted to boolean true');
    assert(validated.localAI === SettingsScreen.DEFAULT_SETTINGS.localAI, 'Number 1 rejected; defaulted to boolean true');
    assert(validated.startup === SettingsScreen.DEFAULT_SETTINGS.startup, 'Null value rejected; defaulted to boolean false');
    assert(validated.adaptiveProbes === SettingsScreen.DEFAULT_SETTINGS.adaptiveProbes, 'Array rejected; defaulted to boolean true');
    assert(validated.anonymize === SettingsScreen.DEFAULT_SETTINGS.anonymize, 'Object rejected; defaulted to boolean true');
    assert(validated.notifications === false, 'Valid boolean false explicitly accepted and preserved');

    // 3.4 Config export envelope and adapter settings filtering
    const fakeState = {
      profile: 'Competitive',
      auto: true,
      network: 'Ethernet',
      settings: { autoDetect: false, startup: true },
      adapterSettings: {
        flowControl: 'Disabled (Low Latency)',
        energyEfficient: 'Disabled (Low Latency)',
        __proto__: { evil: true },
        constructor: { evil: true },
        invalidNumeric: 12345
      }
    };
    const exportedJson = SettingsScreen.exportSettingsJson(fakeState);
    const parsedExport = JSON.parse(exportedJson);
    assert(parsedExport.schema === 'nexus-settings-v1', 'Exported settings envelope schema matches nexus-settings-v1');
    assert(parsedExport.settings.autoDetect === false, 'Export preserves user setting autoDetect');
    assert(parsedExport.settings.startup === true, 'Export preserves user setting startup');
    assert(parsedExport.adapterSettings.flowControl === 'Disabled (Low Latency)', 'Export preserves string adapterSettings');
    assert(parsedExport.adapterSettings.invalidNumeric === undefined, 'Export filters out non-string adapterSettings');

    // 3.5 Config import parsing and resilience against malformed strings
    const malformedInputs = [
      '{ not valid json',
      '',
      null,
      12345,
      true
    ];
    for (const badInput of malformedInputs) {
      let failed = false;
      try {
        SettingsScreen.importSettingsJson(badInput);
      } catch (e) {
        failed = true;
      }
      assert(failed, `importSettingsJson throws descriptive Error for invalid input: ${String(badInput).slice(0, 20)}`);
    }

    // 3.6 Profile length capping in importSettingsJson
    const oversizedProfileConfig = {
      profile: 'A'.repeat(100), // > 50 chars
      settings: { autoDetect: true }
    };
    const importedOversized = SettingsScreen.importSettingsJson(oversizedProfileConfig);
    assert(importedOversized.profile === 'Competitive', 'Oversized profile name in config import safely defaults to Competitive');

    // 3.7 Storage persistence and reset
    SettingsScreen.saveSettings({ autoDetect: false, startup: true });
    const loadedSettings = SettingsScreen.loadSettings();
    assert(loadedSettings.autoDetect === false && loadedSettings.startup === true, 'Saved settings load accurately from storage');

    const resetDefaults = SettingsScreen.resetSettings();
    assert(resetDefaults.autoDetect === true && resetDefaults.startup === false, 'resetSettings restores factory settings baseline');

    // 3.8 Storage corruption resilience
    const settingsStorage = SettingsScreen.getStorage();
    settingsStorage.setItem(SettingsScreen.STORAGE_KEY_SETTINGS, 'Corrupted Data !!!');
    const recoveredSettings = SettingsScreen.loadSettings();
    assert(recoveredSettings.autoDetect === true, 'loadSettings cleanly recovers to DEFAULT_SETTINGS on storage corruption');
  }

  // =========================================================================
  // PHASE 4: OPTIMIZATION PROFILES & RULES STORE (profiles.js)
  // =========================================================================
  console.log('\n--- Phase 4: Optimization Profiles & Rules Store Stress Tests ---');
  {
    // 4.1 Baseline preset models
    ProfilesScreen.resetProfileDetails();
    const baselineKeys = Object.keys(ProfilesScreen.profileDetails);
    assert(baselineKeys.length === 4, 'Four factory optimization profile presets exist');
    assert(
      ['Competitive', 'Balanced', 'Download', 'Custom'].every(k => baselineKeys.includes(k)),
      'Competitive, Balanced, Download, and Custom presets all present'
    );

    // 4.2 Factory presets immutability against deletion
    for (const name of ['Competitive', 'Balanced', 'Download', 'Custom']) {
      let threw = false;
      try {
        ProfilesScreen.deleteCustomProfile(name);
      } catch (e) {
        threw = true;
      }
      assert(threw, `deleteCustomProfile strictly throws when attempting to delete built-in preset "${name}"`);
      assert(ProfilesScreen.profileDetails[name] !== undefined, `Built-in preset "${name}" still present in profileDetails`);
    }

    // 4.3 Rule configuration verification for all built-ins
    for (const name of ['Competitive', 'Balanced', 'Download', 'Custom']) {
      const cfg = ProfilesScreen.getProfileRuleConfig(name);
      assert(cfg !== null && typeof cfg === 'object', `getProfileRuleConfig returns valid config object for "${name}"`);
      assert(typeof cfg.optimizerGoal === 'string', `"${name}" specifies valid optimizerGoal`);
      assert(typeof cfg.lockdown === 'boolean', `"${name}" specifies boolean lockdown`);
      assert(typeof cfg.maxJitterMs === 'number' && cfg.maxJitterMs > 0, `"${name}" specifies numeric maxJitterMs`);
      assert(typeof cfg.maxLossPct === 'number' && cfg.maxLossPct >= 0, `"${name}" specifies numeric maxLossPct`);
    }

    // 4.4 Custom profile saving with goals and threshold bounds
    const customGoals = ['latency', 'balanced', 'throughput', 'stability'];
    for (const goal of customGoals) {
      const profileName = `Goal Test ${goal.toUpperCase()}`;
      const saved = ProfilesScreen.saveCustomProfile(profileName, {
        config: {
          optimizerGoal: goal,
          lockdown: goal === 'latency',
          maxJitterMs: 2.5,
          maxLossPct: 0.3,
          probeIntervalMs: 1200
        }
      });
      assert(saved.isCustom === true, `Saved custom profile "${profileName}" has isCustom = true`);
      assert(ProfilesScreen.profileDetails[profileName]?.config?.optimizerGoal === goal, `Custom profile stores goal "${goal}"`);
      assert(ProfilesScreen.deleteCustomProfile(profileName) === true, `Custom profile "${profileName}" successfully deleted`);
    }

    // Invalid goal fallback to 'latency'
    const fallbackProfile = ProfilesScreen.saveCustomProfile('Invalid Goal Profile', {
      config: { optimizerGoal: 'unsupported_goal' }
    });
    assert(fallbackProfile.config.optimizerGoal === 'latency', 'Unsupported optimizerGoal falls back to latency');
    ProfilesScreen.deleteCustomProfile('Invalid Goal Profile');

    // 4.5 Boundary validations: empty string, whitespace, > 50 chars, non-string
    const badProfileNames = ['', '   ', null, undefined, 'A'.repeat(51)];
    for (const badName of badProfileNames) {
      let threw = false;
      try {
        ProfilesScreen.saveCustomProfile(badName, {});
      } catch (e) {
        threw = true;
      }
      assert(threw, `saveCustomProfile rejects invalid profile name: ${JSON.stringify(badName)}`);
    }

    // 4.6 Storage corruption recovery
    const profStorage = ProfilesScreen.getStorage();
    profStorage.setItem(ProfilesScreen.STORAGE_KEY_PROFILES, '{ corrupt profiles [');
    const recoveredProfiles = ProfilesScreen.loadProfileDetails();
    assert(Object.keys(recoveredProfiles).length === 4, 'loadProfileDetails recovers all 4 built-in presets on storage corruption');

    // 4.7 XSS escaping in profiles render
    ProfilesScreen.saveCustomProfile('<script>alert("prof")</script>', {
      desc: '<img src=x onerror=evil()>'
    });
    const profHtml = ProfilesScreen.render({ profile: 'Competitive' });
    assert(!profHtml.includes('<script>alert("prof")</script>'), 'Profile name XSS escaped in profiles render');
    ProfilesScreen.deleteCustomProfile('<script>alert("prof")</script>');
    ProfilesScreen.resetProfileDetails();
  }

  // =========================================================================
  // PHASE 5: HARDWARE CAPABILITIES RESOLUTION (adapterCenter.js)
  // =========================================================================
  console.log('\n--- Phase 5: Hardware Capabilities Resolution Stress Tests ---');
  {
    // 5.1 Null, undefined, empty, or generic adapter resolution
    const genericCases = [null, undefined, {}, { name: '' }];
    for (const c of genericCases) {
      const caps = AdapterCenterScreen.getAdapterCapabilities(c);
      assert(caps.type === 'generic', 'Unspecified adapter resolves to type "generic"');
      assert(typeof caps.options === 'object', 'Generic capabilities include options dictionary');
      assert(typeof caps.meta === 'object', 'Generic capabilities include metadata dictionary');
      assert(typeof caps.defaultSettings === 'object', 'Generic capabilities include defaultSettings');
    }

    // 5.2 Wi-Fi 6E detection & feature set
    const wifi6E = AdapterCenterScreen.getAdapterCapabilities({
      name: 'wlan0',
      display_name: 'Intel Wi-Fi 6E AX210',
      is_wireless: true,
      link_speed_mbps: 1800
    });
    assert(wifi6E.type === 'wireless', 'Wi-Fi 6E resolved as wireless');
    assert(wifi6E.options.band.includes('6 GHz'), 'Wi-Fi 6E exposes 6 GHz band option');
    assert(wifi6E.options.channelWidth.includes('160 MHz'), 'Wi-Fi 6E exposes 160 MHz channel width option');
    assert(wifi6E.options.wirelessMode.includes('802.11ax'), 'Wi-Fi 6E exposes 802.11ax wireless mode');
    assert(wifi6E.defaultSettings.band === '5 GHz', 'Wi-Fi 6E defaults to low-latency 5 GHz band');

    // 5.3 Wi-Fi 7 detection & feature set
    const wifi7 = AdapterCenterScreen.getAdapterCapabilities({
      name: 'wlan1',
      display_name: 'MediaTek Filogic 880 Wi-Fi 7 BE',
      is_wireless: true,
      link_speed_mbps: 5800
    });
    assert(wifi7.type === 'wireless', 'Wi-Fi 7 resolved as wireless');
    assert(wifi7.options.channelWidth.includes('320 MHz'), 'Wi-Fi 7 exposes ultra-wide 320 MHz channel width');
    assert(wifi7.options.wirelessMode.includes('802.11be'), 'Wi-Fi 7 exposes 802.11be mode');

    // 5.4 Legacy Wi-Fi 5 (802.11ac) adapter (no 6 GHz or 160 MHz)
    const wifi5 = AdapterCenterScreen.getAdapterCapabilities({
      name: 'wlan2',
      display_name: 'Broadcom 802.11ac Network Adapter',
      is_wireless: true,
      link_speed_mbps: 433
    });
    assert(!wifi5.options.band.includes('6 GHz'), 'Legacy Wi-Fi 5 correctly omits 6 GHz band');
    assert(!wifi5.options.channelWidth.includes('160 MHz'), 'Legacy Wi-Fi 5 correctly omits 160 MHz channel width');
    assert(!wifi5.options.wirelessMode.includes('802.11ax'), 'Legacy Wi-Fi 5 correctly omits 802.11ax');

    // 5.5 Ethernet 2.5G controller
    const ethAdapter = {
      name: 'eth0',
      display_name: 'Realtek RTL8125 2.5GbE Gaming Controller',
      is_wireless: false,
      link_speed_mbps: 2500
    };
    const eth25 = AdapterCenterScreen.getAdapterCapabilities(ethAdapter);
    assert(eth25.type === 'wired', '2.5G NIC resolved as wired');
    assert(eth25.options.speedDuplex.includes('2.5 Gbps Full Duplex'), '2.5G NIC exposes 2.5 Gbps Full Duplex option');
    assert(eth25.defaultSettings.flowControl === 'Disabled (Low Latency)', 'Wired gaming defaults disable Flow Control to prevent packet stalls');
    assert(eth25.defaultSettings.energyEfficient === 'Disabled (Low Latency)', 'Wired gaming defaults disable EEE to prevent sleep wake latency');
    assert(eth25.defaultSettings.rss === 'Enabled (Multi-Core)', 'Wired gaming defaults enable Receive Side Scaling (RSS)');

    // 5.6 Standard Gigabit Ethernet controller
    const eth1G = AdapterCenterScreen.getAdapterCapabilities({
      name: 'eth1',
      display_name: 'Intel Gigabit Network Connection',
      is_wireless: false,
      link_speed_mbps: 1000
    });
    assert(eth1G.type === 'wired', '1G NIC resolved as wired');
    assert(!eth1G.options.speedDuplex.includes('2.5 Gbps Full Duplex'), '1G NIC does not offer 2.5 Gbps option');
    assert(eth1G.options.speedDuplex.includes('1.0 Gbps Full Duplex'), '1G NIC offers 1.0 Gbps option');

    // 5.7 Cellular / USB tethering adapter
    const tether = AdapterCenterScreen.getAdapterCapabilities({
      name: 'usb-tether0',
      adapter_type: 'Cellular',
      display_name: 'Mobile USB NCM Tethering'
    });
    assert(tether.type === 'cellular', 'Cellular adapter resolved as cellular');
    assert(tether.options.tetheringMode.includes('Low-Latency CDC-NCM'), 'Cellular exposes Low-Latency CDC-NCM driver mode');
    assert(tether.defaultSettings.powerSaving === 'Disabled (Maintain Link)', 'Cellular default prevents USB host sleep');
    assert(tether.defaultSettings.meteredPolicy === 'Prioritize Game Traffic', 'Cellular default prioritizes game traffic on metered link');

    // 5.8 getDefaultAdapterSettings helper
    const defs = AdapterCenterScreen.getDefaultAdapterSettings(ethAdapter);
    assert(defs.flowControl === 'Disabled (Low Latency)', 'getDefaultAdapterSettings returns flowControl default');

    // 5.9 Adapter Center HTML rendering robustness
    const renderHtml = AdapterCenterScreen.render({
      adapters: [
        { name: 'eth0', display_name: 'Intel I225-V 2.5G', is_wireless: false, link_speed_mbps: 2500, is_up: true },
        { name: 'wlan0', display_name: 'Intel AX211 6E', is_wireless: true, link_speed_mbps: 1200, is_up: false }
      ],
      selectedAdapter: 'eth0'
    });
    assert(renderHtml.includes('Disable Flow Control'), 'Render contains wired recommendations');
    assert(renderHtml.includes('Intel I225-V 2.5G'), 'Render contains selected adapter display name');
    assert(renderHtml.includes('2500 Mbps link rate'), 'Render contains link speed indicator');
  }

  // =========================================================================
  // PHASE 6: PROTOTYPE ISOLATION & ZERO PRODUCTION FOOTPRINT (Item 16)
  // =========================================================================
  console.log('\n--- Phase 6: Prototype Isolation & Quarantine Verification ---');
  {
    const rootDir = path.resolve('.');
    const prototypeFile = path.join(rootDir, 'NexusNet_RouteOptimizer.html');
    const tauriConfigFile = path.join(rootDir, 'src-tauri/tauri.conf.json');
    const srcUiDir = path.join(rootDir, 'src-ui');
    const srcTauriSrcDir = path.join(rootDir, 'src-tauri/src');

    // 6.1 Prototype file quarantine at root
    assert(fs.existsSync(prototypeFile), 'NexusNet_RouteOptimizer.html exists at project root');
    const prototypeHtml = fs.readFileSync(prototypeFile, 'utf8');

    // 6.2 Formal status meta tag
    assert(
      prototypeHtml.includes('<meta name="nexus-net-status" content="design-prototype-retired-m13">'),
      'Prototype HTML declares <meta name="nexus-net-status" content="design-prototype-retired-m13">'
    );

    // 6.3 Disclaimer banner element and style presence
    assert(
      prototypeHtml.includes('class="prototype-disclaimer-banner"'),
      'Prototype HTML embeds .prototype-disclaimer-banner DOM element'
    );
    assert(
      prototypeHtml.includes('RETIRED FROM PRODUCTION RUNTIME (Milestone 13 / Item 16)'),
      'Prototype disclaimer banner text explicitly cites retirement under Milestone 13'
    );
    assert(
      prototypeHtml.includes('synthetic mock data'),
      'Prototype disclaimer explicitly warns that metrics are synthetic mock fixtures'
    );

    // 6.4 Title disclaimer
    assert(
      prototypeHtml.includes('<title>[DESIGN PROTOTYPE] Nexus Net — Standalone Mockup (Retired M13)</title>'),
      'Prototype <title> tag explicitly includes [DESIGN PROTOTYPE] disclaimer'
    );

    // 6.5 Tauri configuration isolation
    assert(fs.existsSync(tauriConfigFile), 'src-tauri/tauri.conf.json exists');
    const tauriConfig = JSON.parse(fs.readFileSync(tauriConfigFile, 'utf8'));
    assert(
      tauriConfig.build?.frontendDist === '../src-ui',
      'Tauri build.frontendDist is strictly restricted to "../src-ui"'
    );

    // 6.6 Prototype absence in src-ui
    const srcUiFiles = fs.readdirSync(srcUiDir);
    assert(
      !srcUiFiles.includes('NexusNet_RouteOptimizer.html'),
      'NexusNet_RouteOptimizer.html is strictly NOT present inside src-ui/'
    );

    // 6.7 Zero production code references to NexusNet_RouteOptimizer
    function checkDirForString(dir, pattern, extFilter) {
      const matches = [];
      const entries = fs.readdirSync(dir, { withFileTypes: true });
      for (const entry of entries) {
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          matches.push(...checkDirForString(full, pattern, extFilter));
        } else if (entry.isFile() && extFilter(entry.name)) {
          const content = fs.readFileSync(full, 'utf8');
          if (content.includes(pattern)) {
            matches.push(full);
          }
        }
      }
      return matches;
    }

    const uiMatches = checkDirForString(srcUiDir, 'NexusNet_RouteOptimizer', f => f.endsWith('.js') || f.endsWith('.html') || f.endsWith('.css'));
    assert(uiMatches.length === 0, `Zero references to NexusNet_RouteOptimizer in src-ui/ (found: ${uiMatches.join(', ')})`);

    const tauriMatches = checkDirForString(srcTauriSrcDir, 'NexusNet_RouteOptimizer', f => f.endsWith('.rs'));
    assert(tauriMatches.length === 0, `Zero references to NexusNet_RouteOptimizer in src-tauri/src/ (found: ${tauriMatches.join(', ')})`);
  }

  // =========================================================================
  // SUMMARY
  // =========================================================================
  console.log('\n======================================================================');
  console.log(`EMPIRICAL ADVERSARIAL CHALLENGE COMPLETE`);
  console.log(`Assertions Passed: ${passedAssertions}`);
  console.log(`Assertions Failed: ${failedAssertions}`);
  console.log('VERDICT: ALL ADVERSARIAL STRESS TESTS PASSED CLEANLY');
  console.log('======================================================================');
}

runAdversarialChallenge().catch(err => {
  console.error('\nAdversarial Challenge FAILED with unhandled error:', err);
  process.exit(1);
});
