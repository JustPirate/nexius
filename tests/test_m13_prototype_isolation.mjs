/**
 * Milestone 13 Verification Test: Prototype Isolation & Disclaimer Banner Audit
 *
 * Verifies mock.readme Item 16:
 * 1. NexusNet_RouteOptimizer.html isolation from Tauri production build
 * 2. Mandatory disclaimer banner and metadata presence
 * 3. Zero references in production source code (src-ui/ and src-tauri/)
 */

import fs from 'node:fs';
import path from 'node:path';

function assert(condition, message) {
  if (!condition) {
    console.error(`  FAIL: ${message}`);
    throw new Error(message);
  }
  console.log(`  PASS: ${message}`);
}

async function runTestSuite() {
  console.log('====================================================');
  console.log('MILESTONE 13: PROTOTYPE ISOLATION & DISCLAIMER AUDIT');
  console.log('====================================================\n');

  const rootPath = path.resolve('.');
  const prototypePath = path.join(rootPath, 'NexusNet_RouteOptimizer.html');
  const tauriConfPath = path.join(rootPath, 'src-tauri/tauri.conf.json');
  const srcUiPath = path.join(rootPath, 'src-ui');
  const srcTauriPath = path.join(rootPath, 'src-tauri');

  // Test 1: Prototype File Existence & Metadata
  console.log('--- Phase 1: Prototype Header & Metadata ---');
  {
    assert(fs.existsSync(prototypePath), 'NexusNet_RouteOptimizer.html exists at project root');
    const content = fs.readFileSync(prototypePath, 'utf8');

    assert(
      content.includes('STATUS: RETIRED UNDER MILESTONE 13 (mock.readme Item 16)'),
      'Prototype contains formal Milestone 13 retirement comment header'
    );
    assert(
      content.includes('<meta name="nexus-net-status" content="design-prototype-retired-m13">'),
      'Prototype contains meta nexus-net-status "design-prototype-retired-m13"'
    );
    assert(
      content.includes('<title>[DESIGN PROTOTYPE] Nexus Net — Standalone Mockup (Retired M13)</title>'),
      'Prototype title explicitly identifies standalone mockup status'
    );
  }

  // Test 2: Disclaimer Banner Markup & CSS
  console.log('\n--- Phase 2: Disclaimer Banner Markup & CSS ---');
  {
    const content = fs.readFileSync(prototypePath, 'utf8');

    assert(
      content.includes('.prototype-disclaimer-banner{'),
      'Prototype CSS includes .prototype-disclaimer-banner styles'
    );
    assert(
      content.includes('<aside class="prototype-disclaimer-banner" role="alert" aria-label="Design Prototype Notice">'),
      'Prototype DOM contains <aside class="prototype-disclaimer-banner" ...>'
    );
    assert(
      content.includes('RETIRED FROM PRODUCTION RUNTIME (Milestone 13 / Item 16)'),
      'Disclaimer text states retirement under Milestone 13'
    );
    assert(
      content.includes('synthetic mock data') && content.includes('src-ui/'),
      'Disclaimer warns that metrics are synthetic mock fixtures and production executes from src-ui/'
    );
    assert(
      content.includes('Milestone 13 Mock Retirement Notice (mock.readme Item 16)'),
      'Prototype contains inline script annotation above mockup state IIFE'
    );
  }

  // Test 3: Production Build Isolation
  console.log('\n--- Phase 3: Production Build Isolation Audit ---');
  {
    assert(fs.existsSync(tauriConfPath), 'src-tauri/tauri.conf.json exists');
    const tauriConf = JSON.parse(fs.readFileSync(tauriConfPath, 'utf8'));

    assert(
      tauriConf.build?.frontendDist === '../src-ui',
      'tauri.conf.json frontendDist strictly isolates desktop build to ../src-ui'
    );

    // Verify NexusNet_RouteOptimizer.html is NOT inside src-ui/
    const srcUiFiles = fs.readdirSync(srcUiPath);
    assert(
      !srcUiFiles.includes('NexusNet_RouteOptimizer.html'),
      'src-ui/ does NOT contain NexusNet_RouteOptimizer.html'
    );

    // Verify index.html is the only HTML file in src-ui
    const htmlFiles = srcUiFiles.filter(f => f.endsWith('.html'));
    assert(
      htmlFiles.length === 1 && htmlFiles[0] === 'index.html',
      'src-ui/ exclusively contains index.html as HTML entrypoint'
    );

    const indexHtmlContent = fs.readFileSync(path.join(srcUiPath, 'index.html'), 'utf8');
    assert(
      !indexHtmlContent.includes('NexusNet_RouteOptimizer'),
      'src-ui/index.html contains zero references to NexusNet_RouteOptimizer'
    );
  }

  // Test 4: Production Source Code Zero-Footprint Lexical Scan
  console.log('\n--- Phase 4: Production Source Code Lexical Scan ---');
  {
    function scanDir(dir, pattern, extFilter) {
      const matches = [];
      const entries = fs.readdirSync(dir, { withFileTypes: true });
      for (const entry of entries) {
        const fullPath = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          matches.push(...scanDir(fullPath, pattern, extFilter));
        } else if (entry.isFile() && extFilter(entry.name)) {
          const content = fs.readFileSync(fullPath, 'utf8');
          if (content.includes(pattern)) {
            matches.push(fullPath);
          }
        }
      }
      return matches;
    }

    const srcUiMatches = scanDir(srcUiPath, 'NexusNet_RouteOptimizer', f => f.endsWith('.js') || f.endsWith('.html') || f.endsWith('.css'));
    assert(srcUiMatches.length === 0, `src-ui/ contains zero occurrences of "NexusNet_RouteOptimizer" (matches: ${srcUiMatches.join(', ')})`);

    const srcTauriMatches = scanDir(path.join(srcTauriPath, 'src'), 'NexusNet_RouteOptimizer', f => f.endsWith('.rs'));
    assert(srcTauriMatches.length === 0, `src-tauri/src contains zero occurrences of "NexusNet_RouteOptimizer" (matches: ${srcTauriMatches.join(', ')})`);
  }

  console.log('\n====================================================');
  console.log('SUMMARY: All Milestone 13 prototype isolation tests passed.');
  console.log('====================================================');
}

runTestSuite().catch(err => {
  console.error('\nVerification FAILED:', err);
  process.exit(1);
});
