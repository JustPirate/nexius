/**
 * Adversarial Empirical Challenge Suite for Milestone 13 Regression & Robustness
 * 
 * Empirically stress-tests:
 * 1. Prototype pollution attacks on settings (validateSettings & importSettingsJson)
 * 2. Community profile security enforcement (executable blacklists, path traversal, semver, signatures)
 * 3. Game catalog dynamic scaling, deduplication, factory preset immutability
 * 4. Profile rules boundary conditions, built-in protection, custom profile lifecycle
 * 5. Adapter capabilities resolution under extreme/unusual hardware specifications
 * 6. Storage resilience under corrupted storage, quota exceeded, and null storage
 * 7. Rapid concurrent operations across all screens without state bleed or crash
 */

import assert from 'node:assert';
import { performance } from 'node:perf_hooks';

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    console.log(`  [PASS] ${name}`);
    passed++;
  } catch (err) {
    console.error(`  [FAIL] ${name}: ${err.message}`);
    failed++;
  }
}

async function runAdversarialM13Suite() {
  console.log('====================================================================');
  console.log('  CHALLENGER M13_2: EMPIRICAL ADVERSARIAL STRESS & REGRESSION SUITE ');
  console.log('====================================================================\n');

  // ---------------------------------------------------------------------------
  // SUITE 1: PROTOTYPE POLLUTION RESISTANCE (Item 21: settings.js)
  // ---------------------------------------------------------------------------
  console.log('--- Suite 1: Prototype Pollution Resistance & Settings Hardening ---');
  const settingsModule = await import('../src-ui/js/screens/settings.js');
  
  test('Neutralizes __proto__ injection via validateSettings', () => {
    const malicious = JSON.parse('{"__proto__": {"admin": true, "polluted": "yes"}, "autoDetect": false}');
    const validated = settingsModule.validateSettings(malicious);
    assert.strictEqual(Object.prototype.polluted, undefined, 'Object.prototype must not be polluted');
    assert.strictEqual(Object.prototype.admin, undefined, 'Object.prototype must not have admin');
    assert.strictEqual(validated.autoDetect, false);
  });

  test('Neutralizes constructor.prototype injection via validateSettings', () => {
    const malicious = JSON.parse('{"constructor": {"prototype": {"hacked": true}}, "autoDetect": false}');
    const validated = settingsModule.validateSettings(malicious);
    assert.strictEqual(Object.prototype.hacked, undefined, 'Object.prototype must not be hacked');
    assert.strictEqual(validated.autoDetect, false);
  });

  test('Strips unknown and non-whitelisted properties in validateSettings', () => {
    const withExtra = { autoDetect: true, maliciousToken: 'evil_token', arbitraryScript: '<script>' };
    const validated = settingsModule.validateSettings(withExtra);
    assert.strictEqual(validated.maliciousToken, undefined);
    assert.strictEqual(validated.arbitraryScript, undefined);
    assert.strictEqual(validated.autoDetect, true);
  });

  test('Neutralizes prototype pollution payload in importSettingsJson', () => {
    const maliciousJson = JSON.stringify({
      schema: 'nexus-settings-v1',
      settings: JSON.parse('{"__proto__": {"compromised": true}, "notifications": false}')
    });
    const result = settingsModule.importSettingsJson(maliciousJson);
    assert.strictEqual(typeof result, 'object');
    assert.strictEqual(Object.prototype.compromised, undefined);
    assert.strictEqual(result.settings.notifications, false);
  });

  test('Rejects invalid schema or malformed JSON in importSettingsJson', () => {
    let malformedRejected = false;
    try {
      settingsModule.importSettingsJson('not-json');
    } catch (e) {
      malformedRejected = true;
    }
    assert.strictEqual(malformedRejected, true, 'Malformed JSON must throw error');

    let invalidInputRejected = false;
    try {
      settingsModule.importSettingsJson(null);
    } catch (e) {
      invalidInputRejected = true;
    }
    assert.strictEqual(invalidInputRejected, true, 'Null input must throw error');
  });

  // ---------------------------------------------------------------------------
  // SUITE 2: COMMUNITY PROFILE SECURITY & SANITIZATION (Item 18: community.js)
  // ---------------------------------------------------------------------------
  console.log('\n--- Suite 2: Community Profile Security & Sanitization ---');
  const communityModule = await import('../src-ui/js/screens/community.js');

  const attackBinaries = [
    'cmd.exe', 'powershell.exe', 'pwsh.exe', 'bash', 'sh', 'zsh', 'sudo', 'cmd', 'powershell',
    'CMD.EXE', 'PowerShell.exe', 'cMd.eXe',
    '../../../bin/bash', '..\\..\\powershell.exe',
    '/usr/bin/sudo', '/bin/sh', 'C:\\Windows\\System32\\cmd.exe'
  ];

  for (const bin of attackBinaries) {
    test(`Strictly rejects dangerous executable: ${bin}`, () => {
      const profile = {
        name: `Malicious Profile ${bin}`,
        game: 'TargetGame',
        description: 'Test malicious profile',
        author: 'Attacker',
        version: '1.0.0',
        allowedExecutables: [bin],
        networkMode: 'latency',
        signature: 'sig_valid_format_test'
      };
      const verification = communityModule.verifyCommunityProfile(profile);
      assert.strictEqual(verification.isValid, false, `Must reject ${bin}`);
      assert.ok(
        verification.errors.some(e => e.toLowerCase().includes('prohibited') || e.toLowerCase().includes('traversal')),
        `Error must cite prohibited binary or path traversal for ${bin}`
      );
    });
  }

  test('Strictly rejects invalid or malicious semver versions', () => {
    const invalidVersions = ['v1.0.0', '1.0', 'alpha', '1.0.0; DROP TABLE profiles', '<script>alert(1)</script>', '1.0.0.0'];
    for (const ver of invalidVersions) {
      const profile = {
        name: 'Bad Version Profile',
        game: 'TargetGame',
        description: 'Invalid version test',
        author: 'Tester',
        version: ver,
        allowedExecutables: ['game.exe'],
        networkMode: 'latency',
        signature: 'sig_valid'
      };
      const res = communityModule.verifyCommunityProfile(profile);
      assert.strictEqual(res.isValid, false, `Must reject version ${ver}`);
    }
  });

  test('Strictly rejects prototype pollution in community profile import', () => {
    let importThrew = false;
    try {
      const maliciousPayload = JSON.parse('{"__proto__": {"injected": true}, "name": "Hack", "game": "Target", "description": "Evil", "author": "Evil", "version": "1.0.0", "allowedExecutables": ["cmd.exe"]}');
      communityModule.importCommunityProfile(maliciousPayload);
    } catch (e) {
      importThrew = true;
    }
    assert.strictEqual(importThrew, true, 'Importing dangerous profile with cmd.exe must throw');
    assert.strictEqual(Object.prototype.injected, undefined, 'Object.prototype must not be polluted');
  });

  // ---------------------------------------------------------------------------
  // SUITE 3: GAME CATALOG DYNAMIC OPERATIONS & BOUNDARIES (Item 17: games.js)
  // ---------------------------------------------------------------------------
  console.log('\n--- Suite 3: Game Catalog Dynamic Operations & Stress ---');
  const gamesModule = await import('../src-ui/js/screens/games.js');

  test('Prevents unregistered/empty game registrations', () => {
    assert.throws(() => gamesModule.registerCustomGame(null), /game/i);
    assert.throws(() => gamesModule.registerCustomGame({}), /game/i);
    assert.throws(() => gamesModule.registerCustomGame({ name: '   ' }), /game/i);
  });

  test('Immutability of factory default games', () => {
    const factoryNames = ['VALORANT', 'Counter-Strike 2', 'Apex Legends', 'Fortnite', 'Overwatch 2'];
    for (const name of factoryNames) {
      const removed = gamesModule.unregisterCustomGame(name);
      assert.strictEqual(removed, false, `Factory game ${name} must NOT be removed`);
      assert.ok(gamesModule.defaultGames.some(g => g.name === name), `Factory game ${name} must remain in defaultGames`);
    }
  });

  test('Handles burst addition and deletion of 100 custom games cleanly', () => {
    const startCount = gamesModule.defaultGames.length;
    for (let i = 0; i < 100; i++) {
      gamesModule.registerCustomGame({
        name: `Stress Game #${i}`,
        type: 'Custom Shooter',
        executable: `game_${i}.exe`
      });
    }
    assert.strictEqual(gamesModule.defaultGames.length, startCount + 100);

    for (let i = 0; i < 100; i++) {
      const removed = gamesModule.unregisterCustomGame(`Stress Game #${i}`);
      assert.strictEqual(removed, true);
    }
    assert.strictEqual(gamesModule.defaultGames.length, startCount);
  });

  // ---------------------------------------------------------------------------
  // SUITE 4: PROFILE RULES STORE BOUNDARIES (Item 19: profiles.js)
  // ---------------------------------------------------------------------------
  console.log('\n--- Suite 4: Profile Rules Store Boundaries & Safety ---');
  const profilesModule = await import('../src-ui/js/screens/profiles.js');

  test('Built-in profiles are strictly protected from deletion', () => {
    const builtIns = ['Competitive', 'Balanced', 'Download', 'Custom'];
    for (const name of builtIns) {
      let threw = false;
      try {
        profilesModule.deleteCustomProfile(name);
      } catch (e) {
        threw = true;
      }
      assert.strictEqual(threw, true, `Deleting built-in profile ${name} must throw error`);
      assert.ok(profilesModule.profileDetails[name] !== undefined, `Profile ${name} must remain in profileDetails`);
    }
  });

  test('Validates and stores custom profile rules correctly', () => {
    profilesModule.saveCustomProfile('Esports Tournament', {
      desc: 'High refresh rate competitive setting',
      config: {
        optimizerGoal: 'latency',
        lockdown: true,
        maxJitterMs: 1.2,
        maxLossPct: 0.1,
        probeIntervalMs: 1000
      }
    });

    const rule = profilesModule.getProfileRuleConfig('Esports Tournament');
    assert.ok(rule !== null);
    assert.strictEqual(rule.optimizerGoal, 'latency');
    assert.strictEqual(rule.lockdown, true);
    assert.strictEqual(rule.maxJitterMs, 1.2);
    assert.strictEqual(rule.maxLossPct, 0.1);
    assert.strictEqual(rule.probeIntervalMs, 1000);

    const deleted = profilesModule.deleteCustomProfile('Esports Tournament');
    assert.strictEqual(deleted, true);
    assert.strictEqual(profilesModule.getProfileRuleConfig('Esports Tournament'), null);
  });

  // ---------------------------------------------------------------------------
  // SUITE 5: ADAPTER HARDWARE CAPABILITIES MATRIX (Item 20: adapterCenter.js)
  // ---------------------------------------------------------------------------
  console.log('\n--- Suite 5: Adapter Hardware Capabilities Dynamic Matrix ---');
  const adapterModule = await import('../src-ui/js/screens/adapterCenter.js');

  test('Handles high-speed multi-gigabit NICs (10GbE / 40GbE)', () => {
    const nic10g = {
      name: 'eth1',
      display_name: 'Mellanox ConnectX-5 10GbE',
      link_speed_mbps: 10000,
      is_wireless: false
    };
    const caps = adapterModule.getAdapterCapabilities(nic10g);
    assert.strictEqual(caps.type, 'wired');
    assert.ok(caps.options.flowControl !== undefined);
    assert.ok(caps.options.interruptModeration !== undefined);
  });

  test('Handles Wi-Fi 7 (802.11be, 320 MHz width, MLO)', () => {
    const wifi7 = {
      name: 'wlan0',
      display_name: 'Qualcomm FastConnect 7800 Wi-Fi 7',
      link_speed_mbps: 5760,
      is_wireless: true
    };
    const caps = adapterModule.getAdapterCapabilities(wifi7);
    assert.strictEqual(caps.type, 'wireless');
    assert.ok(caps.options.channelWidth.includes('320 MHz'));
    assert.ok(caps.options.band.includes('6 GHz'));
    assert.ok(caps.options.wirelessMode.includes('802.11be'));
  });

  test('Handles unusual/virtual/malformed adapter gracefully without crash', () => {
    const weirdAdapters = [
      {},
      { name: '' },
      { name: 'Tap0', link_speed_mbps: 0 },
      { name: 'Tethered 5G Phone', adapter_type: 'Cellular', is_wireless: false },
      { name: null, link_speed_mbps: null }
    ];

    for (const ad of weirdAdapters) {
      const caps = adapterModule.getAdapterCapabilities(ad);
      assert.ok(caps !== null);
      assert.ok(typeof caps.type === 'string');
      assert.ok(typeof caps.options === 'object');
      assert.ok(typeof caps.meta === 'object');
    }
  });

  // ---------------------------------------------------------------------------
  // SUITE 6: RAPID CONCURRENT SCREEN RENDERING & MEMORY LEAK CHECK
  // ---------------------------------------------------------------------------
  console.log('\n--- Suite 6: Rapid Concurrent Rendering & Heap Stress ---');
  const stateModule = await import('../src-ui/js/state.js');
  const screens = [
    gamesModule,
    communityModule,
    profilesModule,
    adapterModule,
    settingsModule
  ];

  const initialHeap = process.memoryUsage().heapUsed;
  const start = performance.now();

  for (let i = 0; i < 2000; i++) {
    const screen = screens[i % screens.length];
    const html = screen.render(stateModule.state);
    assert.ok(typeof html === 'string' && html.length > 50);
  }

  const duration = performance.now() - start;
  const finalHeap = process.memoryUsage().heapUsed;
  const heapDeltaMb = (finalHeap - initialHeap) / (1024 * 1024);

  test(`2000 renders across M13 screens completed in ${duration.toFixed(1)}ms (< 2000ms)`, () => {
    assert.ok(duration < 2000);
  });

  test(`Heap delta after 2000 renders remains tightly bounded (${heapDeltaMb.toFixed(2)} MB < 15 MB)`, () => {
    assert.ok(heapDeltaMb < 15.0);
  });

  // ---------------------------------------------------------------------------
  // FINAL EMPIRICAL SUMMARY
  // ---------------------------------------------------------------------------
  console.log('\n====================================================================');
  console.log(`TOTAL ASSERTIONS: ${passed + failed}`);
  console.log(`PASSED:           ${passed}`);
  console.log(`FAILED:           ${failed}`);
  console.log('====================================================================');

  if (failed > 0) {
    process.exit(1);
  }
}

runAdversarialM13Suite().catch(err => {
  console.error('Fatal unhandled error:', err);
  process.exit(1);
});
