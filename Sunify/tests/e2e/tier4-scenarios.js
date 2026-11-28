'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { sleep } = require('./cdp-harness');

function buildTier4Tests({ screenshotsDir }) {
  const tests = [];
  const add = (id, feature, fn) => tests.push({ id, tier: 4, feature, fn });
  const shot = (h, filename) => h.captureScreenshot(path.join(screenshotsDir, filename));

  add('T4-J1', 'J1: First-Launch Guest Onboarding & Home Discovery + Wrapped', async (h) => {
    await h.resetToGuest({ dismissAuthGate: false });
    await h.assertVisible('#authFullscreenGate.active');
    await h.click('#authGateTabGuest');
    assert.equal(await h.evaluate(`document.getElementById('authFullscreenGate').classList.contains('active')`), false);

    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#dailyMixesGrid .hm-mix').length === 5 && document.querySelectorAll('#homeRecommendationsGrid .hm-recommendation-card').length > 0`), 6000, 'home populated');
    await h.assertNoHorizontalOverflow('J1 Home');
    await shot(h, '01_home.png');

    await h.click('#openWrappedModalBtn');
    await h.assertVisible('#wrappedModal.active');
    await h.click('#closeWrappedModalBtn');
  });

  add('T4-J2', 'J2: Playlist Creation, Curation, Edit Meta, DnD & Library Grid/List', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.click('#navLibraryBtn');
    await h.click('#openImportModalBtn');
    await h.click('#tabScratch');
    await h.typeValue('#scratchPlaylistNameInput', 'Yolculuk Seçkisi');
    await h.click('#confirmImportBtn');
    await sleep(150);

    for (const q of ['Fırtına', 'Antidepresan', 'Duman', 'Kömür']) {
      await h.clickPlaylistTool('plAddTrackBtn');
      await h.typeValue('#addTrackSearchInput', q);
      await h.waitFor(() => h.evaluate(`document.querySelectorAll('#addTrackResultsContainer .add-result-item').length > 0`), 5000, `search ${q}`);
      await h.click('#addTrackResultsContainer .add-result-item');
      await sleep(100);
    }
    assert.equal(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`), 4);

    await h.clickPlaylistTool('plEditMetaBtn');
    await h.typeValue('#deskEditPlNameInput', 'Gece Sürüşü Özel');
    await h.typeValue('#deskEditPlDescInput', 'Seçkin parçalarla akşam atmosferi.');
    await h.click('#saveEditPlaylistBtn');
    await h.dragAndDrop('#playlistTracksContainer .pl-track-row:nth-child(1)', '#playlistTracksContainer .pl-track-row:nth-child(2)');
    await shot(h, '05_playlist_detail.png');

    await h.click('#backFromPlaylistBtn');
    await h.click('#libraryViewToggle [data-library-view="grid"]');
    await sleep(140);
    await shot(h, '03_library_grid.png');

    await h.click('#libraryViewToggle [data-library-view="list"]');
    await sleep(140);
    await shot(h, '04_library_list.png');
    await h.click('#libraryViewToggle [data-library-view="grid"]');
  });

  add('T4-J3', 'J3: Search-to-Play-to-Lyrics Karaoke Session', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.dispatchKey('/');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#spotlightListContainer .spotlight-item').length >= 3`), 5000, 'spotlight results');
    await shot(h, '02_search.png');

    await h.click('.spotlight-item:not(.spotlight-artist-result):not(.spotlight-playlist-result)');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === true`), 6000, 'playback started');
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'synced lyrics');

    await h.click('#sourceDropBtn');
    await h.click('#sourceMenu .source-opt[data-val="lrclib"]');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'lrclib synced');
    await h.click('#lyricsOffsetTriggerBtn');
    await h.click('.offset-pill-btn[data-offset="0.2"]');
    await h.click('#offsetPopupCloseBtn');
    await shot(h, '06_fullscreen_lyrics.png');

    await h.click('#lyricsTranslateBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .sfx-lyric-tr').length >= 4`), 5000, 'translated');
    await h.dispatchKey('c');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('cinema-mode')`), true);
    await h.dispatchKey('c');
    await h.click('#closeLyricsBtn');
  });

  add('T4-J4', 'J4: Artist Deep Dive -> Album Detail -> Search/Sort -> Queue Drawer', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistAlbumsGrid .artist-album-card').length > 0`), 5000, 'artist profile loaded');
    await h.click('#artistBioToggle');
    await h.click('#artistShowAllTracksBtn');
    await shot(h, '10_artist.png');

    await h.click('#artistAlbumsGrid .artist-album-card');
    await sleep(150);
    await h.typeValue('#plSearchInput', 'Fırtına');
    assert.ok(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length >= 1`));
    await h.typeValue('#plSearchInput', '');
    await h.clickPlaylistTool('plSortBtn');
    await h.click('#plPlayAllBtn');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().playlist.length >= 2`), 5000, 'album queue loaded');

    await h.click('#queueBtn');
    await sleep(160);
    await shot(h, '08_queue_popover.png');
    await h.click('#smartQueueBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#queueList .queue-track-row').length >= 2`), 5000, 'smart queue');
    await h.click('#clearQueueBtn');
    await h.click('#closeQueueBtn');
  });

  add('T4-J5', 'J5: Audio Customization (EQ/Speed/Sleep/Output) & Mini Player', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    const tr = h.makeTrack('e2e_j5', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === true`), 6000, 'playing');

    await h.click('#equalizerBtn');
    await h.click('#deskEqPresets [data-eq-preset="bass"]');
    await h.typeValue('#deskEqBandsContainer [data-eq-band="0"]', '6');
    await sleep(120);
    await shot(h, '09_equalizer_popover.png');

    await h.click('#equalizerPopover [data-desk-fx-tab="speed"]');
    await h.click('#deskMoodPresetBtns [data-desk-mood="slowed"]');
    await h.click('#equalizerPopover [data-desk-fx-tab="sleep"]');
    await h.typeValue('#deskFxCrossfadeRange', '3');
    await h.click('#deskSleepPresetBtns [data-desk-sleep="15"]');
    await h.click('[data-close-audio-tool="equalizerPopover"]');

    await h.click('#audioOutputBtn');
    await h.assertVisible('#audioOutputPopover.open');
    await h.click('[data-close-audio-tool="audioOutputPopover"]');

    const mini = await h.openAndAttachMiniPlayer();
    await mini.evaluate(`document.querySelector('[data-action="toggle"]').click()`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === false`), 5000, 'mini paused main');
    await h.closeMiniPlayer();
  });

  add('T4-J6', 'J6: Library Like Sync & Full Reload Persistence', async (h) => {
    await h.seedGuestState({ liked: [] });
    const tr = h.makeTrack('e2e_j6_1', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#playerLikeBtn');
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.rightClick('#playlistTracksContainer .pl-track-row:nth-child(2)');
    await h.evaluate(`Array.from(document.querySelectorAll('.sunify-context-menu .sunify-ctx-item')).find((b) => b.textContent.includes('Beğenilenlere Ekle')).click()`);
    await sleep(150);

    await h.typeValue('#volumeSlider', '0.55');
    await h.click('#shuffleBtn');
    await h.reloadPage();

    assert.equal(await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').length`), 2);
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_volume')`), '0.55');
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_shuffle')`), '1');
  });

  add('T4-J7', 'J7: Settings Audit Across All Tabs & Responsive Stress (1000/1280/1600)', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.click('#navSettingsBtn');
    assert.equal(await h.evaluate(`document.getElementById('adminSettingsNav').hidden`), true);

    await h.click('#viewSettings .settings-menu-item[data-tab="appearance"]');
    await sleep(150);
    await shot(h, '07_settings.png');

    for (const tab of ['playback', 'shortcuts', 'overlay', 'discord', 'account', 'storage', 'about', 'docs', 'support']) {
      await h.click(`#viewSettings .settings-menu-item[data-tab="${tab}"]`);
    }
    await h.typeValue('#settingsSearchInput', 'kısayol');
    await h.typeValue('#settingsSearchInput', '');
    await h.click('#closeSettingsBtn');

    for (const [w, hPx] of [[1000, 650], [1280, 800], [1600, 960]]) {
      await h.setViewport(w, hPx);
      await h.click('#navHomeBtn');
      await h.assertNoHorizontalOverflow(`J7 Home ${w}x${hPx}`);
      await h.click('#navLibraryBtn');
      await h.assertNoHorizontalOverflow(`J7 Library ${w}x${hPx}`);
    }
    await h.setViewport(1280, 800);
  });

  add('T4-J8', 'J8: Degraded/Offline Network Resilience & Screenshot Suite Verification', async (h) => {
    h.mockConfig.offlineMode = true;
    h.clearRuntimeErrors();
    await h.seedGuestState();
    await h.waitFor(() => h.evaluate(`document.getElementById('nowPlayingDualGrid').textContent.length > 0`), 5000, 'degraded top tracks fallback');

    const tr = h.makeTrack('e2e_j8', 'Çevrimdışı Parça', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsLinesContainer').textContent.includes('yüklenemedi')`), 5000, 'offline lyrics error message');
    await h.click('#closeLyricsBtn');

    h.mockConfig.offlineMode = false;
    h.assertNoRuntimeErrors([/Daily Mix/i, /503/, /Failed to load resource/i]);

    const expectedShots = [
      '01_home.png',
      '02_search.png',
      '03_library_grid.png',
      '04_library_list.png',
      '05_playlist_detail.png',
      '06_fullscreen_lyrics.png',
      '07_settings.png',
      '08_queue_popover.png',
      '09_equalizer_popover.png',
      '10_artist.png',
    ];
    for (const name of expectedShots) {
      const p = path.join(screenshotsDir, name);
      assert.ok(fs.existsSync(p), `Missing required screenshot: ${p}`);
      assert.ok(fs.statSync(p).size > 1024, `Screenshot file unexpectedly small: ${p}`);
    }
  });

  return tests;
}

module.exports = { buildTier4Tests };
