/**
 * Milestone 13 Verification Test: UI Preset Catalogs & Dynamic Store Audit
 *
 * Verifies mock.readme Items 17, 18, 19, 20, 21:
 * - Item 17: src-ui/js/screens/games.js dynamic catalog & persistence
 * - Item 18: src-ui/js/screens/community.js dynamic profile store & security
 * - Item 19: src-ui/js/screens/profiles.js dynamic profile store & concrete rules
 * - Item 20: src-ui/js/screens/adapterCenter.js dynamic capabilities & tunings
 * - Item 21: src-ui/js/screens/settings.js dynamic settings registry & export/import
 */

import * as GamesScreen from '../src-ui/js/screens/games.js';
import * as CommunityScreen from '../src-ui/js/screens/community.js';
import * as ProfilesScreen from '../src-ui/js/screens/profiles.js';
import * as AdapterCenterScreen from '../src-ui/js/screens/adapterCenter.js';
import * as SettingsScreen from '../src-ui/js/screens/settings.js';
import { state } from '../src-ui/js/state.js';

function assert(condition, message) {
  if (!condition) {
    console.error(`  FAIL: ${message}`);
    throw new Error(message);
  }
  console.log(`  PASS: ${message}`);
}

async function runTestSuite() {
  console.log('====================================================');
  console.log('MILESTONE 13: UI PRESET CATALOGS & DYNAMIC STORES AUDIT');
  console.log('====================================================\n');

  // =================================================================
  // ITEM 17: DYNAMIC GAME CATALOG & PERSISTENCE
  // =================================================================
  console.log('--- Phase 1: Games Dynamic Catalog (Item 17) ---');
  {
    assert(Array.isArray(GamesScreen.INITIAL_GAME_CATALOG), 'INITIAL_GAME_CATALOG is exported as array');
    assert(GamesScreen.INITIAL_GAME_CATALOG.length === 5, 'INITIAL_GAME_CATALOG contains 5 factory games');
    assert(Array.isArray(GamesScreen.defaultGames), 'defaultGames is an active exported array');
    assert(GamesScreen.defaultGames.length === 5, 'defaultGames starts with factory catalog length');

    // Backward compatibility: map function works
    const names = GamesScreen.defaultGames.map(g => g.name);
    assert(names.includes('VALORANT') && names.includes('Counter-Strike 2'), 'defaultGames includes factory titles');

    // Register a custom game
    const customGame = GamesScreen.registerCustomGame({
      name: 'Cyberpunk 2077',
      genre: 'Action RPG',
      desc: 'High bandwidth ray-tracing stream',
      profile: 'Balanced'
    });
    assert(customGame.isCustom === true, 'Registered game has isCustom flag');
    assert(GamesScreen.defaultGames.some(g => g.name === 'Cyberpunk 2077'), 'defaultGames array contains new game in-place');

    // Persistence reload test
    const reloaded = GamesScreen.loadGameCatalog();
    assert(reloaded.some(g => g.name === 'Cyberpunk 2077'), 'Custom game persists across loadGameCatalog');

    // Duplicate rejection
    let duplicateRejected = false;
    try {
      GamesScreen.registerCustomGame({ name: 'cyberpunk 2077' });
    } catch (e) {
      duplicateRejected = true;
    }
    assert(duplicateRejected, 'Case-insensitive duplicate game name is rejected');

    // Factory protection: factory games cannot be deleted
    const protectedDelete = GamesScreen.unregisterCustomGame('VALORANT');
    assert(protectedDelete === false, 'unregisterCustomGame protects factory defaults from deletion');
    assert(GamesScreen.defaultGames.some(g => g.name === 'VALORANT'), 'VALORANT remains in catalog');

    // Unregister custom game
    const deletedCustom = GamesScreen.unregisterCustomGame('Cyberpunk 2077');
    assert(deletedCustom === true, 'Custom game successfully unregistered');
    assert(!GamesScreen.defaultGames.some(g => g.name === 'Cyberpunk 2077'), 'Cyberpunk 2077 removed from catalog');

    // Reset catalog
    GamesScreen.resetGameCatalog();
    assert(GamesScreen.defaultGames.length === 5, 'resetGameCatalog restores catalog to 5 items');

    // Render test
    const html = GamesScreen.render({ settings: { autoDetect: true }, profile: 'Competitive', customGames: ['Starfield'] });
    assert(typeof html === 'string' && html.length > 100, 'GamesScreen.render returns valid HTML');
    assert(html.includes('Starfield'), 'GamesScreen.render displays custom games');
  }

  // =================================================================
  // ITEM 18: DYNAMIC COMMUNITY PROFILES & SECURITY SANITIZATION
  // =================================================================
  console.log('\n--- Phase 2: Community Profiles & Security Sanitization (Item 18) ---');
  {
    assert(Array.isArray(CommunityScreen.INITIAL_COMMUNITY_PROFILES), 'INITIAL_COMMUNITY_PROFILES is exported');
    assert(CommunityScreen.INITIAL_COMMUNITY_PROFILES.length === 3, 'Contains 3 baseline profiles');
    assert(Array.isArray(CommunityScreen.communityProfiles), 'communityProfiles is an active exported array');

    // Verification check on factory profile
    const v1 = CommunityScreen.verifyCommunityProfile(CommunityScreen.INITIAL_COMMUNITY_PROFILES[0]);
    assert(v1.isValid === true, 'Factory profile passes verification');
    assert(v1.isVerified === true, 'Signed factory profile is marked verified');

    // Security sanitization: dangerous binaries rejection
    const dangerousTest = {
      name: 'Malicious Utility',
      game: 'TestGame',
      description: 'Dangerous profile',
      author: 'Attacker',
      version: '1.0.0',
      allowedExecutables: ['game.exe', 'cmd.exe', 'powershell.exe', 'bash']
    };
    const vDanger = CommunityScreen.verifyCommunityProfile(dangerousTest);
    assert(vDanger.isValid === false, 'Dangerous executables strictly rejected by verification engine');
    assert(vDanger.errors.some(e => e.includes('cmd.exe')), 'Error message cites cmd.exe');

    // Security sanitization: path traversal rejection
    const traversalTest = {
      name: 'Traversal Utility',
      game: 'TestGame',
      description: 'Traversal profile',
      author: 'Attacker',
      version: '1.0.0',
      allowedExecutables: ['../../windows/system32/calc.exe']
    };
    const vTraversal = CommunityScreen.verifyCommunityProfile(traversalTest);
    assert(vTraversal.isValid === false, 'Path traversal executables strictly rejected');

    // Semver validation
    const invalidVersion = {
      name: 'Bad Version',
      game: 'TestGame',
      description: 'Bad ver',
      author: 'Draft',
      version: 'v1.0-beta',
      allowedExecutables: ['game.exe']
    };
    const vVersion = CommunityScreen.verifyCommunityProfile(invalidVersion);
    assert(vVersion.isValid === false, 'Non-semver string rejected by verification engine');

    // Export envelope test
    const exportedJson = CommunityScreen.exportCommunityProfile('VALORANT Low-Latency');
    assert(typeof exportedJson === 'string', 'exportCommunityProfile returns string');
    const parsedEnvelope = JSON.parse(exportedJson);
    assert(parsedEnvelope.schema === 'nexus-profile-v1', 'Exported envelope specifies schema "nexus-profile-v1"');
    assert(parsedEnvelope.profile.name === 'VALORANT Low-Latency', 'Exported envelope contains profile data');

    // Import valid profile test
    const newProfile = {
      name: 'Overwatch Pro Low-Lag',
      game: 'Overwatch 2',
      description: 'Verified team shooter tuning',
      author: 'Nexus community',
      version: '2.1.0',
      allowedExecutables: ['overwatch.exe'],
      rules: { goal: 'latency', lockdown: true },
      signature: 'sig_ow2_210_reviewed'
    };
    const imported = CommunityScreen.importCommunityProfile(newProfile);
    assert(imported.name === 'Overwatch Pro Low-Lag', 'Valid profile imported successfully');
    assert(CommunityScreen.communityProfiles.some(p => p.name === 'Overwatch Pro Low-Lag'), 'Imported profile added to active store');

    // Import rejection test
    let importRejected = false;
    try {
      CommunityScreen.importCommunityProfile(dangerousTest);
    } catch (e) {
      importRejected = true;
    }
    assert(importRejected, 'importCommunityProfile strictly rejects dangerous profiles');

    // Clean up
    CommunityScreen.removeCommunityProfile('Overwatch Pro Low-Lag');
    CommunityScreen.resetCommunityProfiles();
    assert(CommunityScreen.communityProfiles.length === 3, 'resetCommunityProfiles restores factory baseline');

    // Render test
    const html = CommunityScreen.render({ communityInstalled: [] });
    assert(html.includes('VALORANT Low-Latency'), 'CommunityScreen.render includes factory profiles');
    assert(html.includes('INSTALL PROFILE'), 'CommunityScreen.render contains INSTALL button');
  }

  // =================================================================
  // ITEM 19: DYNAMIC PROFILE RULES STORE & CONCRETE TUNINGS
  // =================================================================
  console.log('\n--- Phase 3: Profile Rules Store & Concrete Tunings (Item 19) ---');
  {
    assert(typeof ProfilesScreen.INITIAL_PROFILE_DETAILS === 'object', 'INITIAL_PROFILE_DETAILS is exported');
    assert(typeof ProfilesScreen.profileDetails === 'object', 'profileDetails is an active exported object');

    // Check concrete rules model in factory presets
    const compConfig = ProfilesScreen.getProfileRuleConfig('Competitive');
    assert(compConfig !== null, 'Competitive profile has concrete rule config');
    assert(compConfig.optimizerGoal === 'latency', 'Competitive goal is latency');
    assert(compConfig.lockdown === true, 'Competitive lockdown is true');
    assert(typeof compConfig.maxJitterMs === 'number', 'maxJitterMs is a numeric threshold');
    assert(typeof compConfig.maxLossPct === 'number', 'maxLossPct is a numeric threshold');

    // Custom profile saving
    const custom = ProfilesScreen.saveCustomProfile('Esports Arena Pro', {
      desc: 'Strict esports tournament configuration',
      config: {
        optimizerGoal: 'latency',
        lockdown: true,
        maxJitterMs: 1.5,
        maxLossPct: 0.1,
        probeIntervalMs: 1000
      }
    });
    assert(custom.isCustom === true, 'Created profile isCustom is true');
    assert(ProfilesScreen.profileDetails['Esports Arena Pro'] !== undefined, 'Custom profile added to profileDetails');

    // Check persistence
    const reloaded = ProfilesScreen.loadProfileDetails();
    assert(reloaded['Esports Arena Pro'] !== undefined, 'Custom profile persisted in store');

    // Built-in deletion protection
    let builtInProtected = false;
    try {
      ProfilesScreen.deleteCustomProfile('Competitive');
    } catch (e) {
      builtInProtected = true;
    }
    assert(builtInProtected, 'deleteCustomProfile prevents deletion of built-in Competitive profile');
    assert(ProfilesScreen.profileDetails['Competitive'] !== undefined, 'Competitive remains intact');

    // Delete custom profile
    const deleted = ProfilesScreen.deleteCustomProfile('Esports Arena Pro');
    assert(deleted === true, 'Custom profile deleted successfully');
    assert(ProfilesScreen.profileDetails['Esports Arena Pro'] === undefined, 'Custom profile removed from store');

    // Reset store
    ProfilesScreen.resetProfileDetails();
    assert(Object.keys(ProfilesScreen.profileDetails).length === 4, 'resetProfileDetails restores 4 built-in presets');

    // Render test
    const html = ProfilesScreen.render({ profile: 'Competitive', network: 'Wi-Fi', auto: true });
    assert(html.includes('Lowest stable latency'), 'ProfilesScreen.render includes Competitive description');
    assert(html.includes('SAVE CUSTOM PROFILE'), 'ProfilesScreen.render includes custom profile form');
  }

  // =================================================================
  // ITEM 20: DYNAMIC ADAPTER CAPABILITIES & HARDWARE TUNINGS
  // =================================================================
  console.log('\n--- Phase 4: Adapter Capabilities Resolution (Item 20) ---');
  {
    // Generic cold-start fallback
    const generic = AdapterCenterScreen.getAdapterCapabilities(null);
    assert(generic.type === 'generic', 'Null adapter resolves to generic capability model');
    assert(generic.options.transmit !== undefined, 'Generic options contain transmit');

    // Wi-Fi 6E adapter
    const wifi6E = AdapterCenterScreen.getAdapterCapabilities({
      name: 'wlp2s0',
      display_name: 'Intel Wi-Fi 6E AX211 160MHz',
      is_wireless: true,
      link_speed_mbps: 1200
    });
    assert(wifi6E.type === 'wireless', 'Wi-Fi 6E resolves to wireless type');
    assert(wifi6E.options.band.includes('6 GHz'), 'Wi-Fi 6E includes 6 GHz band');
    assert(wifi6E.options.channelWidth.includes('160 MHz'), 'Wi-Fi 6E includes 160 MHz width');
    assert(wifi6E.options.wirelessMode.includes('802.11ax'), 'Wi-Fi 6E includes 802.11ax');
    assert(wifi6E.defaultSettings.powerSaving === 'Maximum Performance', 'Wi-Fi defaults to Maximum Performance');

    // Wi-Fi 7 adapter
    const wifi7 = AdapterCenterScreen.getAdapterCapabilities({
      name: 'wlan0',
      display_name: 'Qualcomm FastConnect 7800 Wi-Fi 7',
      is_wireless: true,
      link_speed_mbps: 2400
    });
    assert(wifi7.options.channelWidth.includes('320 MHz'), 'Wi-Fi 7 includes 320 MHz channel width');
    assert(wifi7.options.wirelessMode.includes('802.11be'), 'Wi-Fi 7 includes 802.11be standard');

    // Standard Wi-Fi 5 adapter (no 6 GHz)
    const wifi5 = AdapterCenterScreen.getAdapterCapabilities({
      name: 'wlan1',
      display_name: 'Realtek 802.11ac Wireless Adapter',
      is_wireless: true,
      link_speed_mbps: 433
    });
    assert(!wifi5.options.band.includes('6 GHz'), 'Wi-Fi 5 excludes 6 GHz band');
    assert(!wifi5.options.channelWidth.includes('160 MHz'), 'Wi-Fi 5 excludes 160 MHz width');

    // Ethernet 2.5 Gbps adapter
    const eth25 = AdapterCenterScreen.getAdapterCapabilities({
      name: 'eth0',
      display_name: 'Intel Ethernet Controller I225-V 2.5G',
      is_wireless: false,
      link_speed_mbps: 2500
    });
    assert(eth25.type === 'wired', 'Ethernet resolves to wired type');
    assert(eth25.options.flowControl !== undefined, 'Wired adapter includes Flow Control option');
    assert(eth25.options.speedDuplex.includes('2.5 Gbps Full Duplex'), '2.5G NIC includes 2.5 Gbps speed option');
    assert(eth25.defaultSettings.flowControl === 'Disabled (Low Latency)', 'Wired gaming defaults disable flow control');
    assert(eth25.defaultSettings.energyEfficient === 'Disabled (Low Latency)', 'Wired gaming defaults disable EEE');

    // Cellular / USB tethering adapter
    const cellular = AdapterCenterScreen.getAdapterCapabilities({
      name: 'usb0',
      adapter_type: 'Cellular',
      display_name: 'Android USB RNDIS/CDC Tethering'
    });
    assert(cellular.type === 'cellular', 'Resolves to cellular type');
    assert(cellular.options.tetheringMode !== undefined, 'Cellular includes tetheringMode');

    // Render test
    const html = AdapterCenterScreen.render({
      adapters: [{ name: 'eth0', display_name: 'Intel I225-V', is_wireless: false, link_speed_mbps: 2500, is_up: true }],
      adapterSettings: {},
      pendingAdapterSettings: {}
    });
    assert(html.includes('Disable Flow Control'), 'AdapterCenterScreen.render displays wired optimization guidelines');
    assert(html.includes('Intel I225-V'), 'AdapterCenterScreen.render displays active adapter name');
  }

  // =================================================================
  // ITEM 21: DYNAMIC SETTINGS REGISTRY & EXPORT/IMPORT
  // =================================================================
  console.log('\n--- Phase 5: Dynamic Settings Registry & Safe Persistence (Item 21) ---');
  {
    assert(typeof SettingsScreen.DEFAULT_SETTINGS === 'object', 'DEFAULT_SETTINGS is exported');
    assert(Array.isArray(SettingsScreen.settingItems), 'settingItems is exported array');
    assert(SettingsScreen.settingItems.length === 6, 'settingItems contains 6 configuration entries');

    // Validation engine
    const valid = SettingsScreen.validateSettings({ autoDetect: false, startup: true, invalidProp: 123 });
    assert(valid.autoDetect === false, 'validateSettings preserves valid boolean false');
    assert(valid.startup === true, 'validateSettings preserves valid boolean true');
    assert(valid.localAI === true, 'validateSettings fills unprovided fields with defaults');
    assert(valid.invalidProp === undefined, 'validateSettings strips unknown fields');

    // Prototype pollution defense
    const pollutedPayload = JSON.parse('{"__proto__": {"polluted": true}, "constructor": {"prototype": {"admin": true}}, "autoDetect": false}');
    const sanitized = SettingsScreen.validateSettings(pollutedPayload);
    assert(Object.prototype.polluted === undefined, 'Prototype pollution vector __proto__ neutralized');
    assert(Object.prototype.admin === undefined, 'Prototype pollution vector constructor neutralized');
    assert(sanitized.autoDetect === false, 'Legitimate setting parsed cleanly');

    // Storage persistence
    SettingsScreen.saveSettings({ autoDetect: false, startup: true });
    const loaded = SettingsScreen.loadSettings();
    assert(loaded.autoDetect === false, 'Persisted setting reloads correctly');
    assert(loaded.startup === true, 'Persisted setting reloads correctly');

    // Configuration export test
    const exportJson = SettingsScreen.exportSettingsJson({
      profile: 'Competitive',
      auto: true,
      network: 'Ethernet',
      settings: loaded,
      adapterSettings: { flowControl: 'Disabled (Low Latency)' }
    });
    assert(typeof exportJson === 'string', 'exportSettingsJson returns JSON string');
    const parsedExport = JSON.parse(exportJson);
    assert(parsedExport.schema === 'nexus-settings-v1', 'Exported config declares schema');
    assert(parsedExport.settings.autoDetect === false, 'Exported config contains user settings');

    // Configuration import test
    const importedConfig = SettingsScreen.importSettingsJson(exportJson);
    assert(importedConfig.settings.autoDetect === false, 'importSettingsJson restores settings');
    assert(importedConfig.adapterSettings.flowControl === 'Disabled (Low Latency)', 'importSettingsJson restores adapter settings');

    // Reset settings
    const reset = SettingsScreen.resetSettings();
    assert(reset.autoDetect === true, 'resetSettings restores factory defaults');

    // Render test
    const html = SettingsScreen.render({ settings: SettingsScreen.DEFAULT_SETTINGS });
    assert(html.includes('Detect games automatically'), 'SettingsScreen.render includes autoDetect toggle');
    assert(html.includes('EXPORT CONFIG'), 'SettingsScreen.render includes EXPORT CONFIG button');
    assert(html.includes('IMPORT CONFIG'), 'SettingsScreen.render includes IMPORT CONFIG button');
  }

  console.log('\n====================================================');
  console.log('SUMMARY: All Milestone 13 UI preset tests passed.');
  console.log('====================================================');
}

runTestSuite().catch(err => {
  console.error('\nVerification FAILED:', err);
  process.exit(1);
});
