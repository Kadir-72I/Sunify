'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { SunifyHarness } = require('./cdp-harness');
const { buildTier1Tests } = require('./tier1-features');
const { buildTier2Tests } = require('./tier2-boundaries');
const { buildTier3Tests } = require('./tier3-pairwise');
const { buildTier4Tests } = require('./tier4-scenarios');

function parseArgs(argv) {
  const opts = {
    tier: 'all',
    screenshotsDir: '',
    keepScreenshots: false,
    failFast: false,
    filter: '',
  };
  for (const arg of argv) {
    if (arg.startsWith('--tier=')) opts.tier = arg.slice('--tier='.length).trim().toLowerCase();
    else if (arg.startsWith('--screenshots-dir=')) opts.screenshotsDir = arg.slice('--screenshots-dir='.length).trim();
    else if (arg === '--keep-screenshots') opts.keepScreenshots = true;
    else if (arg === '--fail-fast') opts.failFast = true;
    else if (arg.startsWith('--filter=')) opts.filter = arg.slice('--filter='.length).trim();
  }
  return opts;
}

const INTENTIONAL_CONSOLE_ERROR_FILTERS = {
  'T2-STR-07': [/import/i, /400/, /Failed to load resource/i],
  'T2-STR-08': [/Failed to load resource/i, /ERR_NAME_NOT_RESOLVED/i, /e2e-broken/i],
  'T2-STRG-01': [/Sunify ayarı okunamadı/i],
  'T4-J8': [/503/, /Failed to load resource/i, /Daily Mix/i, /çevrimdışı/i],
};

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const usingTempShots = !opts.screenshotsDir;
  const screenshotsDir = opts.screenshotsDir
    ? path.resolve(opts.screenshotsDir)
    : fs.mkdtempSync(path.join(os.tmpdir(), 'sunify-e2e-shots-'));

  fs.mkdirSync(screenshotsDir, { recursive: true });

  const allTests = [
    ...buildTier1Tests(),
    ...buildTier2Tests(),
    ...buildTier3Tests(),
    ...buildTier4Tests({ screenshotsDir }),
  ];

  const selected = allTests.filter((t) => {
    if (opts.tier !== 'all' && String(t.tier) !== opts.tier) return false;
    if (opts.filter && !t.id.includes(opts.filter)) return false;
    return true;
  });

  if (!selected.length) {
    console.error(`No tests matched --tier=${opts.tier} --filter=${opts.filter}`);
    process.exit(1);
  }

  console.log(`Sunify E2E Runner — ${selected.length} tests selected (tier=${opts.tier})`);
  console.log(`Screenshots dir: ${screenshotsDir}`);

  let harness = null;
  const results = [];
  const startedAt = Date.now();
  let currentTierRunning = null;

  const ensureHarness = async (tier) => {
    const needsRestart = !harness || currentTierRunning !== tier || !harness.cdp?.ws || harness.cdp.ws.readyState !== 1;
    if (!needsRestart) return;
    if (harness) {
      await harness.close();
      harness = null;
    }
    harness = new SunifyHarness();
    await harness.launch({ cleanStart: true, dismissAuthGate: true });
    currentTierRunning = tier;
  };

  try {
    for (const test of selected) {
      await ensureHarness(test.tier);
      const t0 = Date.now();
      harness.clearRuntimeErrors();
      harness.mockConfig.offlineMode = false;
      harness.mockConfig.lyricsMode = 'synced';
      harness.mockConfig.customLyrics = null;
      harness.mockConfig.customArtists = null;
      harness.mockConfig.customTopTracks = null;
      harness.mockConfig.customAuthHandlers = null;
      harness.mockConfig.customAdminHandler = null;

      let status = 'PASS';
      let errorMsg = '';
      for (let attempt = 0; attempt < 2; attempt += 1) {
        try {
          if (attempt > 0) {
            await harness.close();
            harness = new SunifyHarness();
            await harness.launch({ cleanStart: true, dismissAuthGate: true });
            harness.clearRuntimeErrors();
          }
          await test.fn(harness);
          const allowRx = INTENTIONAL_CONSOLE_ERROR_FILTERS[test.id] || [];
          harness.assertNoRuntimeErrors(allowRx);
          status = 'PASS';
          errorMsg = '';
          break;
        } catch (err) {
          status = 'FAIL';
          errorMsg = err?.stack || err?.message || String(err);
          const isWsDrop = /CDP WebSocket (not open|closed)/i.test(errorMsg);
          if (!isWsDrop || attempt === 1) break;
        }
      }

      const durationMs = Date.now() - t0;
      results.push({ id: test.id, tier: test.tier, feature: test.feature, status, durationMs, errorMsg });

      const tag = status === 'PASS' ? '[PASS]' : '[FAIL]';
      console.log(`${tag} ${test.id} (${test.feature}) — ${durationMs}ms`);
      if (status === 'FAIL') {
        console.log(`  -> ${errorMsg.split('\n').slice(0, 4).join('\n     ')}`);
        if (opts.failFast) break;
      }
    }
  } finally {
    if (harness) await harness.close();
    if (usingTempShots && !opts.keepScreenshots) {
      try {
        fs.rmSync(screenshotsDir, { recursive: true, force: true });
      } catch {
        // ignore
      }
    }
  }

  const totalMs = Date.now() - startedAt;
  const passed = results.filter((r) => r.status === 'PASS').length;
  const failed = results.filter((r) => r.status === 'FAIL').length;

  console.log('\n==================== E2E SUMMARY ====================');
  for (const tier of [1, 2, 3, 4]) {
    const tierRows = results.filter((r) => r.tier === tier);
    if (!tierRows.length) continue;
    const tp = tierRows.filter((r) => r.status === 'PASS').length;
    const tf = tierRows.filter((r) => r.status === 'FAIL').length;
    console.log(`Tier ${tier}: ${tp}/${tierRows.length} passed (${tf} failed)`);
  }
  console.log(`Total : ${passed}/${results.length} passed, ${failed} failed in ${(totalMs / 1000).toFixed(1)}s`);
  if (failed > 0) {
    console.log('\nFailed tests:');
    for (const r of results.filter((x) => x.status === 'FAIL')) {
      console.log(`- ${r.id} (${r.feature}): ${r.errorMsg.split('\n')[0]}`);
    }
  }
  console.log('=====================================================\n');

  process.exit(failed > 0 ? 1 : 0);
}

main().catch((err) => {
  console.error('Fatal E2E runner error:', err);
  process.exit(1);
});
