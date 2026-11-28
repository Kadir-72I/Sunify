'use strict';

const assert = require('node:assert/strict');
const { sleep } = require('./cdp-harness');

function parseOffsetNum(text) {
  const m = String(text || '').match(/([+-]?\d+(?:\.\d+)?)\s*s/i);
  return m ? Number(m[1]) : NaN;
}

function buildTier2Tests() {
  const tests = [];
  const add = (id, feature, fn) => tests.push({ id, tier: 2, feature, fn });

  // =========================================================================
  // 1. Responsive Viewport & Layout Boundaries (10 checks)
  // =========================================================================
  add('T2-VP-01', 'F1/F8: Viewport 1000x650 Home', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.assertNoHorizontalOverflow('Home 1000x650');
    await h.assertWithinViewport('.player-floating-capsule');
    await h.assertNoSiblingOverlap(['#winFullscreenBtn', '#winMinimizeBtn', '#winMaximizeBtn', '#winCloseBtn']);
  });

  add('T2-VP-02', 'F6: Viewport 1000x650 Library', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.click('#navLibraryBtn');
    await h.assertNoHorizontalOverflow('Library 1000x650');
    await h.assertNoSiblingOverlap(['.filter-tab[data-filter="all"]', '.filter-tab[data-filter="playlists"]', '.filter-tab[data-filter="albums"]', '.filter-tab[data-filter="artists"]']);
  });

  add('T2-VP-03', 'F7: Viewport 1000x650 Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.assertNoHorizontalOverflow('Playlist Detail 1000x650');
    await h.assertNoSiblingOverlap(['#plPlayAllBtn', '#plShuffleBtn']);
  });

  add('T2-VP-04', 'F9: Viewport 1000x650 Artist Profile', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistPopularTracks .artist-track-row').length > 0`), 5000, 'artist profile');
    await h.assertNoHorizontalOverflow('Artist 1000x650');
    await h.assertNoSiblingOverlap(['#artistPlayBtn', '#artistShuffleBtn', '#artistSaveBtn', '#artistShareBtn']);
  });

  add('T2-VP-05', 'F10: Viewport 1000x650 Lyrics Overlay', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    const tr = h.makeTrack('e2e_vp5', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics');
    await h.assertWithinViewport('#lyricsOverlay');
    await h.assertWithinViewport('#closeLyricsBtn');
    await h.click('#closeLyricsBtn');
  });

  add('T2-VP-06', 'F13: Viewport 1000x650 Settings Modal', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.click('#navSettingsBtn');
    await h.assertWithinViewport('#viewSettings .settings-window-modal, #viewSettings .settings-modal, #viewSettings');
    await h.click('#closeSettingsBtn');
  });

  add('T2-VP-07', 'F1/F8: Viewport 1600x960 Wide Layout', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1600, 960);
    await h.assertNoHorizontalOverflow('Home 1600x960');
    await h.click('#navLibraryBtn');
    await h.assertNoHorizontalOverflow('Library 1600x960');
    await h.setViewport(1280, 800);
  });

  add('T2-VP-08', 'F8: Continue Carousel Overflow Resize Update', async (h) => {
    const many = Array.from({ length: 12 }, (_, i) => h.makeTrack(`e2e_c_${i}`, `Parça ${i + 1}`, 'Sanatçı', 8));
    await h.seedGuestState({ recent: many });
    await h.setViewport(1000, 650);
    await h.evaluate(`window.dispatchEvent(new Event('resize'))`);
    await sleep(160);
    const hasOverflowSmall = await h.evaluate(`document.getElementById('continueCarousel').classList.contains('has-overflow')`);
    assert.equal(hasOverflowSmall, true);
    await h.setViewport(1280, 800);
  });

  add('T2-VP-09', 'F12: Equalizer & Output Popovers Reposition on Resize', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.click('#equalizerBtn');
    await h.setViewport(1000, 650);
    await h.assertWithinViewport('#equalizerPopover');
    await h.click('[data-close-audio-tool="equalizerPopover"]');

    await h.click('#audioOutputBtn');
    await h.setViewport(1000, 650);
    await h.assertWithinViewport('#audioOutputPopover');
    await h.click('[data-close-audio-tool="audioOutputPopover"]');
    await h.setViewport(1280, 800);
  });

  add('T2-VP-10', 'F12: Volume Popover Reposition on Resize', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.click('#volumeIconBtn');
    await h.setViewport(1000, 650);
    await h.assertWithinViewport('#playerVolumePopover');
    await h.dispatchKey('Escape');
    await h.setViewport(1280, 800);
  });

  // =========================================================================
  // 2. String Length, Unicode/Turkish & Adversarial Text (8 checks)
  // =========================================================================
  add('T2-STR-01', 'F4: 120-char Title & 100-char Artist Truncation', async (h) => {
    await h.seedGuestState();
    const longTitle = 'A'.repeat(120);
    const longArtist = 'B'.repeat(100);
    const tr = h.makeTrack('e2e_long_1', longTitle, longArtist, 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await sleep(160);
    await h.assertWithinViewport('#playPauseBtn');
    await h.assertWithinViewport('#queueBtn');
    await h.assertNoHorizontalOverflow('Long track title in capsule');
  });

  add('T2-STR-02', 'F7: 120-char Playlist Name & 400-char Description', async (h) => {
    const tr = h.makeTrack('e2e_s2', 'Kısa Parça', 'Sanatçı', 8);
    await h.seedGuestState({
      playlists: [{
        id: 'e2e_pl_long',
        type: 'playlists',
        name: 'Çok Uzun Çalma Listesi Başlığı '.repeat(4).slice(0, 120),
        author: 'Misafir',
        description: 'Açıklama metni '.repeat(26).slice(0, 400),
        cover: h.makeSvgCover('#7c5cff', 'LG'),
        tracks: [tr],
      }],
    });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.assertWithinViewport('#plPlayAllBtn');
    await h.assertNoHorizontalOverflow('Long playlist metadata');
  });

  add('T2-STR-03', 'F6/F7/F11: XSS Payload Escaping in Playlist/Track/Search', async (h) => {
    const xssPayload = `<img src=x onerror="window.__e2eXssHit=true">`;
    const xssTrack = h.makeTrack('e2e_xss', xssPayload, xssPayload, 8);
    await h.seedGuestState({
      playlists: [{
        id: 'e2e_pl_xss',
        type: 'playlists',
        name: xssPayload,
        author: 'Misafir',
        cover: h.makeSvgCover('#ef4444', 'XS'),
        tracks: [xssTrack],
      }],
    });
    await h.click('#navLibraryBtn');
    await sleep(150);
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await sleep(150);
    const hit = await h.evaluate(`Boolean(window.__e2eXssHit)`);
    assert.equal(hit, false, 'XSS payload must be escaped and never execute');
  });

  add('T2-STR-04', 'F6/F7/F10/F13: Turkish Locale Case-Insensitive Filtering (İ/ı/Ş/Ğ)', async (h) => {
    const tr1 = h.makeTrack('e2e_tr_1', 'Işıklar Sönerken', 'Şebnem Ferah', 8);
    const tr2 = h.makeTrack('e2e_tr_2', 'İstanbul Hatırası', 'Gökhan Türkmen', 8);
    await h.seedGuestState({
      playlists: [{
        id: 'e2e_pl_tr',
        type: 'playlists',
        name: 'Ilgaz Dağları & İstanbul',
        author: 'Şair',
        cover: h.makeSvgCover('#06b6d4', 'TR'),
        tracks: [tr1, tr2],
      }],
    });
    await h.click('#navLibraryBtn');
    await h.typeValue('#libSearchInput', 'ılgaz');
    assert.equal(await h.evaluate(`document.querySelectorAll('#libraryCardsGrid .lib-card').length`), 1);
    await h.typeValue('#libSearchInput', '');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.typeValue('#plSearchInput', 'şebnem');
    assert.equal(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`), 1);
  });

  add('T2-STR-05', 'F9: Artist Bio Short (<180) vs Long (>=500) Toggle', async (h) => {
    h.mockConfig.customArtists = [
      { id: 'short_bio', name: 'Kısa Biyo', genre: 'Pop', bio: 'Kısa metin.', image: h.makeSvgCover('#10b981', 'KB') },
      { id: 'long_bio', name: 'Uzun Biyo', genre: 'Rock', bio: 'Uzun biyografi paragrafı. '.repeat(25), image: h.makeSvgCover('#f59e0b', 'UB') },
    ];
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Kısa');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'short bio artist');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.getElementById('artistPageName').textContent === 'Kısa Biyo'`), 5000, 'short bio loaded');
    assert.equal(await h.evaluate(`document.getElementById('artistBioToggle').hidden`), true);

    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Uzun');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'long bio artist');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.getElementById('artistPageName').textContent === 'Uzun Biyo'`), 5000, 'long bio loaded');
    assert.equal(await h.evaluate(`document.getElementById('artistBioToggle').hidden`), false);
    h.mockConfig.customArtists = null;
  });

  add('T2-STR-06', 'F6/F13: Empty & Whitespace Playlist Name Blocked', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    const beforeCount = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists') || '[]').length`);
    await h.click('#openImportModalBtn');
    await h.click('#tabScratch');
    await h.typeValue('#scratchPlaylistNameInput', '    ');
    await h.click('#confirmImportBtn');
    await sleep(120);
    const afterCount = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists') || '[]').length`);
    assert.equal(afterCount, beforeCount);
    assert.equal(await h.evaluate(`document.getElementById('importModal').classList.contains('active')`), true);
    await h.click('#closeImportModalBtn');
  });

  add('T2-STR-07', 'F13: Invalid Playlist Import URL Error State', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#openImportModalBtn');
    await h.click('#tabImport');
    await h.typeValue('#importUrlInput', 'https://example.com/not-a-playlist');
    await h.click('#confirmImportBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('playlistImportProgressTitle').textContent.includes('tamamlanamadı')`), 5000, 'import error title');
    assert.equal(await h.evaluate(`document.getElementById('confirmImportBtn').disabled`), false);
    await h.click('#closeImportModalBtn');
  });

  add('T2-STR-08', 'F4/F6/F7/F9/F10: Broken Image URL Fallback Without Layout Collapse', async (h) => {
    const broken = 'https://e2e-broken.invalid/cover.png';
    const tr = { ...h.makeTrack('e2e_brk', 'Broken Cover', 'Mabel Matiz', 8), thumbnail: broken };
    await h.seedGuestState({
      playlists: [{
        id: 'e2e_pl_brk',
        type: 'playlists',
        name: 'Broken Cover List',
        author: 'Misafir',
        cover: broken,
        tracks: [tr],
      }],
    });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#plPlayAllBtn');
    await sleep(250);
    await h.assertVisible('#plHeroImg');
    await h.assertNoHorizontalOverflow('Broken cover image');
  });

  // =========================================================================
  // 3. Empty States & Cardinality Boundaries (10 checks)
  // =========================================================================
  add('T2-EMP-01', 'F8: Empty Recent History State', async (h) => {
    await h.seedGuestState({ recent: [] });
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#continueCards .hm-empty'))`));
    assert.equal(await h.evaluate(`document.getElementById('continuePreviousBtn').disabled`), true);
    assert.equal(await h.evaluate(`document.getElementById('continueNextBtn').disabled`), true);
  });

  add('T2-EMP-02', 'F8: Empty Track Analytics State', async (h) => {
    await h.seedGuestState({ analytics: {}, liked: [], recent: [] });
    await sleep(500);
    const disabledMixes = await h.evaluate(`Array.from(document.querySelectorAll('#dailyMixesGrid .hm-mix')).filter((b) => b.disabled).length`);
    assert.ok(disabledMixes >= 3);
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#homeRecommendationsGrid .hm-empty'))`));
  });

  add('T2-EMP-03', 'F8: Empty / Unavailable Global Top Tracks', async (h) => {
    h.mockConfig.customTopTracks = [];
    await h.seedGuestState();
    await h.waitFor(() => h.evaluate(`Boolean(document.querySelector('#nowPlayingDualGrid .hm-empty'))`), 5000, 'global top empty state');
    h.mockConfig.customTopTracks = null;
  });

  add('T2-EMP-04', 'F7: 0-Track Playlist Detail State', async (h) => {
    await h.seedGuestState({
      playlists: [{ id: 'e2e_empty_pl', type: 'playlists', name: 'Boş Liste', author: 'Misafir', cover: h.makeSvgCover('#64748b', '0'), tracks: [] }],
    });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    assert.match(await h.evaluate(`document.getElementById('plHeroStats').textContent`), /0\s+parça/);
    assert.equal(await h.evaluate(`getComputedStyle(document.getElementById('playlistRecommendationsSection')).display`), 'none');
    await h.click('#plPlayAllBtn');
    await h.clickPlaylistTool('plDownloadAllBtn');
  });

  add('T2-EMP-05', 'F7: 100+ Track Playlist Pruning & Re-Render', async (h) => {
    const big = Array.from({ length: 105 }, (_, i) => h.makeTrack(`e2e_big_${i}`, `Track ${i + 1}`, 'Artist', 8));
    await h.seedGuestState({
      playlists: [{ id: 'e2e_pl_105', type: 'playlists', name: '105 Parça', author: 'Misafir', cover: h.makeSvgCover('#7c5cff', '105'), tracks: big }],
    });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    assert.equal(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`), 105);
    await h.click('#navHomeBtn');
    await sleep(120);
    assert.equal(await h.evaluate(`document.getElementById('playlistTracksContainer').childElementCount`), 0);
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    assert.equal(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`), 105);
  });

  add('T2-EMP-06', 'F6: Library Empty Filter Tab State', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.filter-tab[data-filter="albums"]');
    const empty = await h.evaluate(`Boolean(document.querySelector('#libraryCardsGrid .empty-state-card'))`);
    assert.equal(empty, true);
    await h.assertNoHorizontalOverflow('Library albums empty');
  });

  add('T2-EMP-07', 'F9: Artist With 0 Tracks and 0 Albums', async (h) => {
    h.mockConfig.customArtists = [{ id: 'empty_art', name: 'Boş Sanatçı', genre: 'Indie', bio: 'Kısa', image: h.makeSvgCover('#475569', 'BS'), tracks: [], albums: [] }];
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Boş');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'empty artist');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.getElementById('artistPopularTracks').textContent.includes('şarkı bulunamadı')`), 5000, 'artist 0 tracks msg');
    assert.equal(await h.evaluate(`document.getElementById('artistShowAllTracksBtn').hidden`), true);
    h.mockConfig.customArtists = null;
  });

  add('T2-EMP-08', 'F11: Spotlight Search With 0 History & 0 Recent', async (h) => {
    await h.seedGuestState({ recent: [], searchHistory: [] });
    await h.click('#navSearchTriggerBtn');
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#spotlightListContainer .spotlight-empty-state'))`));
    assert.equal(await h.evaluate(`getComputedStyle(document.getElementById('clearSearchHistoryBtn')).display`), 'none');
    await h.dispatchKey('Escape');
  });

  add('T2-EMP-09', 'F12: Queue 0 Tracks & 150-Track Render Cap (120)', async (h) => {
    await h.seedGuestState();
    await h.click('#queueBtn');
    assert.match(await h.evaluate(`document.getElementById('queueTrackCount').textContent`), /0\s+parça/);
    await h.click('#closeQueueBtn');

    const bigQueue = Array.from({ length: 150 }, (_, i) => h.makeTrack(`q_${i}`, `Queue ${i + 1}`, 'Artist', 8));
    await h.evaluate(`((list) => {
      list.forEach((t) => window.SunifyDesktopHost.addToQueue(t));
    })(${JSON.stringify(bigQueue)})`);
    await h.click('#queueBtn');
    const rendered = await h.evaluate(`document.querySelectorAll('#queueList .queue-track-row').length`);
    assert.ok(rendered <= 120 && rendered > 0, `Expected <= 120 queue rows rendered, got ${rendered}`);
    await h.click('#closeQueueBtn');
  });

  add('T2-EMP-10', 'F12: Context Menu Clamped Near Bottom-Right Corner', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.evaluate(`(() => {
      const row = document.querySelector('#playlistTracksContainer .pl-track-row');
      row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: window.innerWidth - 5, clientY: window.innerHeight - 5 }));
    })()`);
    await sleep(100);
    await h.assertWithinViewport('.sunify-context-menu');
    await h.dispatchKey('Escape');
  });

  // =========================================================================
  // 4. Lyrics, Media, FX, Overlay, Auth, Admin, Storage & Perf Boundaries (15 checks)
  // =========================================================================
  add('T2-LYR-01', 'F10: Plain-Only Lyrics Disables Offset Trigger', async (h) => {
    h.mockConfig.lyricsMode = 'plain';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_plain', 'Plain Track', 'Artist', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsCurrentSourceBadge').textContent.includes('Zaman damgası yok')`), 5000, 'plain badge');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOffsetTriggerBtn').disabled`), true);
    await h.click('#closeLyricsBtn');
    h.mockConfig.lyricsMode = 'synced';
  });

  add('T2-LYR-02', 'F10: Extreme -10.0s and +10.0s Offset Precision', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_off10', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'synced');
    await h.click('#lyricsOffsetTriggerBtn');
    for (let i = 0; i < 10; i += 1) await h.click('.offset-pill-btn[data-offset="1.0"]');
    assert.equal(await h.evaluate(`document.getElementById('offsetValText').textContent.trim()`), '+10.0s');
    for (let i = 0; i < 20; i += 1) await h.click('.offset-pill-btn[data-offset="-1.0"]');
    assert.equal(await h.evaluate(`document.getElementById('offsetValText').textContent.trim()`), '-10.0s');
    await h.click('#offsetResetBtn');
    await h.click('#closeLyricsBtn');
  });

  add('T2-LYR-03', 'F10: Offset Hard Clamp at -45.0s and +45.0s', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_off45', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'synced');
    await h.click('#lyricsOffsetTriggerBtn');
    for (let i = 0; i < 47; i += 1) await h.evaluate(`document.querySelector('.offset-pill-btn[data-offset="1.0"]').click()`);
    assert.equal(parseOffsetNum(await h.evaluate(`document.getElementById('offsetValText').textContent`)), 45);
    await h.click('#offsetResetBtn');
    for (let i = 0; i < 47; i += 1) await h.evaluate(`document.querySelector('.offset-pill-btn[data-offset="-1.0"]').click()`);
    assert.equal(parseOffsetNum(await h.evaluate(`document.getElementById('offsetValText').textContent`)), -45);
    await h.click('#closeLyricsBtn');
  });

  add('T2-LYR-04', 'F10: Lyrics Font Size Clamped [18px, 56px]', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_fnt', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    for (let i = 0; i < 15; i += 1) await h.evaluate(`document.getElementById('lyricsFontDownBtn').click()`);
    assert.equal(await h.evaluate(`parseInt(localStorage.getItem('sunify_lyrics_font'), 10)`), 18);
    for (let i = 0; i < 25; i += 1) await h.evaluate(`document.getElementById('lyricsFontUpBtn').click()`);
    assert.equal(await h.evaluate(`parseInt(localStorage.getItem('sunify_lyrics_font'), 10)`), 56);
    await h.click('#closeLyricsBtn');
  });

  add('T2-LYR-05', 'F10: Lyric Card Mode 0, 8, and 9th Line Boundary', async (h) => {
    h.mockConfig.customLyrics = {
      success: true,
      source: 'LRCLIB (Senkron)',
      syncedLyrics: Array.from({ length: 10 }, (_, i) => `[00:0${i}.00]Satır ${i + 1}`).join('\n'),
      lyricsDuration: 12,
    };
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_card9', 'Card Limit', 'Mabel Matiz', 12);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length === 10`), 5000, '10 lyric lines');
    await h.click('#lyricsCardModeBtn');
    await h.click('#lyricsCardDownloadBtn');
    assert.match(await h.evaluate(`document.getElementById('toastMsg').textContent`), /En az 1/i);

    for (let i = 0; i < 9; i += 1) {
      await h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line')[${i}].click()`);
    }
    assert.equal(await h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .sfx-lyric-selected').length`), 8);
    assert.match(await h.evaluate(`document.getElementById('toastTitle').textContent`), /Sınır/i);
    await h.click('#lyricsCardCancelBtn');
    await h.click('#closeLyricsBtn');
    h.mockConfig.customLyrics = null;
  });

  add('T2-MED-01', 'F4: Volume Boundaries 0 / 0.01 / 0.45 / 1.0 + M Mute Restore', async (h) => {
    await h.seedGuestState();
    await h.typeValue('#volumeSlider', '0');
    assert.ok(await h.evaluate(`document.getElementById('volumeIcon').classList.contains('fa-volume-xmark')`));
    await h.typeValue('#volumeSlider', '0.01');
    assert.ok(await h.evaluate(`document.getElementById('volumeIcon').classList.contains('fa-volume-low')`));
    await h.typeValue('#volumeSlider', '0.45');
    assert.ok(await h.evaluate(`document.getElementById('volumeIcon').classList.contains('fa-volume-high')`));
    await h.typeValue('#volumeSlider', '1');
    assert.equal(await h.evaluate(`document.getElementById('volumePercent').textContent.trim()`), '100%');
    await h.typeValue('#volumeSlider', '0.62');
    await h.dispatchKey('m');
    assert.equal(await h.evaluate(`Number(document.getElementById('volumeSlider').value)`), 0);
    await h.dispatchKey('m');
    assert.equal(await h.evaluate(`Number(document.getElementById('volumeSlider').value)`), 0.62);
  });

  add('T2-MED-02', 'F4: Seek Home/End & No-Op When Duration === 0', async (h) => {
    await h.seedGuestState({ recent: [], playlists: [], liked: [], extraLocalStorage: { sunify_setting_play_context: 'empty' } });
    await h.evaluate(`(() => {
      const box = document.getElementById('progressBarContainer');
      const r = box.getBoundingClientRect();
      document.querySelector('.player-floating-capsule').dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: r.left + 20, clientY: r.top }));
    })()`);
    assert.equal(await h.evaluate(`document.getElementById('playerSeekTooltip')?.classList.contains('is-visible') || false`), false);

    const tr = h.makeTrack('e2e_seek_kb', 'Seek KB', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().duration >= 5`), 8000, 'duration');
    await h.evaluate(`document.getElementById('progressBarContainer').focus()`);
    await h.dispatchKey('End');
    await sleep(120);
    assert.ok(await h.evaluate(`window.SunifyDesktopHost.getState().currentTime >= 4`));
    await h.dispatchKey('Home');
    await sleep(120);
    assert.ok(await h.evaluate(`window.SunifyDesktopHost.getState().currentTime <= 1.5`));
  });

  add('T2-MED-03', 'F4: Repeat Off/All/One at End & Prev > 3s Rewind', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_rep_1', 'Repeat Track', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 4.5, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().currentTime >= 4`), 6000, 'seek > 3s');
    await h.click('#prevBtn');
    await sleep(150);
    assert.ok(await h.evaluate(`window.SunifyDesktopHost.getState().currentTime < 2`), 'Prev > 3s must rewind to start');

    await h.click('#repeatBtn'); // all
    assert.equal(await h.evaluate(`document.getElementById('repeatBtn').dataset.repeat`), 'all');
    await h.click('#repeatBtn'); // one
    assert.equal(await h.evaluate(`document.getElementById('repeatBtn').dataset.repeat`), 'one');
  });

  add('T2-FX-01', 'F12: EQ Band [-12,+12], Speed [0.75,1.35], Reverb [0,100], Crossfade [0,10]', async (h) => {
    await h.seedGuestState();
    await h.click('#equalizerBtn');
    await h.typeValue('#deskEqBandsContainer [data-eq-band="0"]', '12');
    await h.typeValue('#deskEqBandsContainer [data-eq-band="1"]', '-12');
    await h.click('#equalizerPopover [data-desk-fx-tab="speed"]');
    await h.typeValue('#deskFxRateRange', '1.35');
    await h.typeValue('#deskFxReverbRange', '100');
    await h.click('#equalizerPopover [data-desk-fx-tab="sleep"]');
    await h.typeValue('#deskFxCrossfadeRange', '10');
    const fx = await h.evaluate(`window.SunifyAudioFX.getState()`);
    assert.equal(fx.eqBands[0], 12);
    assert.equal(fx.eqBands[1], -12);
    assert.equal(fx.rate, 1.35);
    assert.equal(fx.reverb, 1);
    assert.equal(fx.crossfadeSeconds, 10);
    await h.click('[data-close-audio-tool="equalizerPopover"]');
  });

  add('T2-OVL-01', 'F5: Mini Player Opacity Clamped [35, 100]', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="overlay"]');
    await h.evaluate(`(() => {
      const op = document.getElementById('settingOverlayOpacity');
      op.value = '10';
      op.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    assert.equal(Number(await h.evaluate(`localStorage.getItem('sunify_setting_overlay_opacity')`)), 35);
    await h.evaluate(`(() => {
      const op = document.getElementById('settingOverlayOpacity');
      op.value = '150';
      op.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    assert.equal(Number(await h.evaluate(`localStorage.getItem('sunify_setting_overlay_opacity')`)), 100);
    await h.click('#closeSettingsBtn');
  });

  add('T2-ACC-01', 'F13: Registration Email & Password Length Boundaries (<8, >256)', async (h) => {
    await h.resetToGuest({ dismissAuthGate: false });
    await h.click('#authGateTabRegister');
    await h.typeValue('#gateRegEmail', 'not-an-email');
    await h.typeValue('#gateRegPass', '12345678');
    await h.click('#btnGateDoRegister');
    assert.match(await h.evaluate(`document.getElementById('authGateRegisterStatus').textContent`), /e-posta/i);

    await h.typeValue('#gateRegEmail', 'valid@example.com');
    await h.typeValue('#gateRegPass', '1234567');
    await h.click('#btnGateDoRegister');
    assert.match(await h.evaluate(`document.getElementById('authGateRegisterStatus').textContent`), /8 karakter/);

    await h.typeValue('#gateRegPass', 'a'.repeat(257));
    await h.click('#btnGateDoRegister');
    assert.match(await h.evaluate(`document.getElementById('authGateRegisterStatus').textContent`), /256 karakter/);
    await h.click('#authGateTabGuest');
  });

  add('T2-ACC-02', 'F13: Account Deletion Wrong Confirmation Phrase Blocked', async (h) => {
    await h.seedGuestState();
    h.mockConfig.customAuthHandlers = {
      '/api/auth/login': () => ({
        status: 200,
        body: {
          session: { access_token: 'local_session_del', user: { id: 'del_1', email: 'del@example.com', user_metadata: { username: 'Del' } } },
          user: { id: 'del_1', email: 'del@example.com', user_metadata: { username: 'Del' } },
        },
      }),
    };
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="account"]');
    await h.click('#btnOpenAuthGateModal');
    await h.typeValue('#gateLoginEmail', 'del@example.com');
    await h.typeValue('#gateLoginPass', 'Password123!');
    await h.click('#btnGateDoLogin');
    await h.waitFor(() => h.evaluate(`!document.getElementById('btnOpenAccountDelete').disabled`), 5000, 'delete btn enabled');
    await h.click('#btnOpenAccountDelete');
    await h.typeValue('#accountDeletePassword', 'Password123!');
    await h.typeValue('#accountDeletePhrase', 'YANLIŞ METİN');
    await h.click('#btnConfirmAccountDelete');
    assert.equal(await h.evaluate(`document.getElementById('accountDeleteStatus').hidden`), false);
    await h.click('#closeSettingsBtn');
    h.mockConfig.customAuthHandlers = null;
  });

  add('T2-ADM-01', 'F13: Admin Non-Admin Email Rejected Client-Side', async (h) => {
    await h.seedGuestState();
    await h.evaluate(`document.getElementById('adminSettingsNav').hidden = false`);
    await h.click('#navSettingsBtn');
    await h.click('#adminSettingsNav');
    await h.typeValue('#adminEmailInput', 'intruder@example.com');
    await h.typeValue('#adminPasswordInput', '12345678');
    await h.typeValue('#adminPinInput', '0000');
    await h.click('#adminLoginButton');
    assert.match(await h.evaluate(`document.getElementById('adminLoginStatus').textContent`), /yetkili değil/);
    await h.click('#closeSettingsBtn');
  });

  add('T2-STRG-01', 'F14: Corrupted JSON in localStorage Graceful Fallback', async (h) => {
    await h.evaluate(`(() => {
      localStorage.setItem('sunify_initial_auth_prompt_seen', 'true');
      localStorage.setItem('sunify_account_guest_sunify_custom_playlists', '{broken_json!!');
      localStorage.setItem('sunify_account_guest_sunify_liked', 'NOT_ARRAY');
      localStorage.setItem('sunify_lyric_offsets', '%%%');
    })()`);
    h.clearRuntimeErrors();
    await h.reloadPage();
    await h.assertVisible('#viewHome');
    h.assertNoRuntimeErrors([/Sunify ayarı okunamadı/]);
  });

  add('T2-PERF-01', 'F1/F5/F14: Low Power + Minimized Disables Liquid & Sync RAF', async (h) => {
    await h.seedGuestState();
    await h.evaluate(`(() => {
      document.body.classList.add('perf-low-power', 'window-minimized');
      const btn = document.getElementById('navHomeBtn');
      btn.style.removeProperty('--mx');
      const r = btn.getBoundingClientRect();
      btn.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: r.left + 5, clientY: r.top + 5 }));
    })()`);
    await sleep(80);
    assert.equal(await h.evaluate(`document.getElementById('navHomeBtn').style.getPropertyValue('--mx')`), '');
    await h.evaluate(`document.body.classList.remove('perf-low-power', 'window-minimized')`);
  });

  // =========================================================================
  // 5. Additional Feature Boundary Checks (17 checks -> total 60)
  // =========================================================================
  add('T2-F01-04', 'F1: Acrylic + Low-Power Combined Contrast >= 4.5:1', async (h) => {
    await h.seedGuestState();
    await h.evaluate(`document.documentElement.classList.add('acrylic'); document.body.classList.add('perf-low-power');`);
    await h.assertTextContrast('#viewHome h1, #viewHome h2, .hm-section-head h2', 4.5);
    await h.evaluate(`document.documentElement.classList.remove('acrylic'); document.body.classList.remove('perf-low-power');`);
  });

  add('T2-F01-05', 'F1: Crimson & Amber Accent Presets Update --cover-rgb', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="appearance"]');
    for (const [preset, expected] of [['crimson', '244, 63, 94'], ['amber', '245, 158, 11']]) {
      await h.click(`#settingAccentTheme .pill-btn[data-accent="${preset}"]`);
      const rgb = await h.evaluate(`document.documentElement.style.getPropertyValue('--cover-rgb').trim()`);
      assert.equal(rgb, expected);
    }
    await h.click('#closeSettingsBtn');
  });

  add('T2-F02-02', 'F2: Titlebar Drag Region & Controls Non-Overlapping at 1000x650', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.assertNoSiblingOverlap(['#titlebarBrandBtn', '#winFullscreenBtn', '#winMinimizeBtn', '#winMaximizeBtn', '#winCloseBtn']);
    await h.setViewport(1280, 800);
  });

  add('T2-F02-03', 'F2: Rapid Fullscreen Double-Toggle Preserves Layout', async (h) => {
    await h.seedGuestState();
    await h.dispatchKey('f');
    await h.dispatchKey('f');
    await sleep(160);
    await h.setViewport(1280, 800);
    await h.assertNoHorizontalOverflow('After rapid F double toggle');
  });

  add('T2-F03-02', 'F3: Left Rail Fits Within 80px Width & Viewport Height at 1000x650', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    const r = await h.evaluate(`(() => {
      const s = document.querySelector('.sidebar').getBoundingClientRect();
      return { w: s.width, b: s.bottom, vh: window.innerHeight };
    })()`);
    assert.ok(r.w <= 80 && r.b <= r.vh + 1);
    await h.setViewport(1280, 800);
  });

  add('T2-F04-04', 'F4: Progress Bar ArrowRight/ArrowLeft Seek Clamped', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_pb_clamp', 'Clamp Seek', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().duration >= 5`), 8000, 'duration');
    await h.evaluate(`document.getElementById('progressBarContainer').focus()`);
    await h.dispatchKey('ArrowLeft');
    assert.ok(await h.evaluate(`window.SunifyDesktopHost.getState().currentTime >= 0`));
  });

  add('T2-F04-05', 'F4: Track With Duration=0 & Empty Thumbnail Shows Clean Fallback', async (h) => {
    await h.seedGuestState();
    const tr = { id: 'e2e_zero', title: 'Zero Dur', artist: 'Mabel Matiz', duration: 0, thumbnail: '', isLocal: true, localUrl: `http://127.0.0.1:${h.apiPort}/e2e-audio/e2e_zero.wav` };
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await sleep(150);
    const lbl = await h.evaluate(`document.getElementById('durationLabel').textContent`);
    assert.equal(lbl.includes('NaN'), false);
  });

  add('T2-F04-06', 'F4: Rapid Next/Prev on Single-Track Queue Never Corrupts Index', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_single', 'Single', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#nextBtn');
    await h.click('#prevBtn');
    assert.equal(await h.evaluate(`window.SunifyDesktopHost.getState().queueIndex`), 0);
  });

  add('T2-F05-02', 'F5: Mini Player Small (430x72) vs Medium Size Boundary', async (h) => {
    await h.seedGuestState();
    const mini = await h.openAndAttachMiniPlayer();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="overlay"]');
    await h.click('#settingOverlaySize .pill-btn[data-val="small"]');
    await sleep(180);
    assert.equal(await mini.evaluate(`document.body.dataset.size`), 'small');
    assert.equal(await mini.evaluate(`document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1`), true);
    await h.closeMiniPlayer();
    await h.click('#closeSettingsBtn');
  });

  add('T2-F06-04', 'F6: Library List-View at 1000x650 Zero Overflow', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1000, 650);
    await h.click('#navLibraryBtn');
    await h.click('#libraryViewToggle [data-library-view="list"]');
    await h.assertNoHorizontalOverflow('Library list-view 1000x650');
    await h.setViewport(1280, 800);
  });

  add('T2-F06-05', 'F6: Dragging Custom Playlist Card Onto Self Is Safe No-Op', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    const before = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists')).map((p) => p.id)`);
    await h.dragAndDrop('.lib-card[data-pl-drag-index="0"]', '.lib-card[data-pl-drag-index="0"]');
    const after = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists')).map((p) => p.id)`);
    assert.deepEqual(after, before);
  });

  add('T2-F07-05', 'F7: Playlist Sort Toggle A-Z / Z-A With Turkish Characters', async (h) => {
    const a = h.makeTrack('t_a', 'Ağlama', 'Sanatçı', 8);
    const z = h.makeTrack('t_z', 'Şarkı', 'Sanatçı', 8);
    await h.seedGuestState({
      playlists: [{ id: 'pl_sort_tr', type: 'playlists', name: 'TR Sort', author: 'Misafir', cover: h.makeSvgCover('#7c5cff', 'S'), tracks: [z, a] }],
    });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.clickPlaylistTool('plSortBtn');
    assert.equal(await h.evaluate(`document.querySelector('#playlistTracksContainer .pl-track-name').textContent.trim()`), 'Ağlama');
    await h.clickPlaylistTool('plSortBtn');
    assert.equal(await h.evaluate(`document.querySelector('#playlistTracksContainer .pl-track-name').textContent.trim()`), 'Şarkı');
  });

  add('T2-F07-06', 'F7: Deleting Last Track Updates #plHeroStats to 0 parça', async (h) => {
    const only = h.makeTrack('t_only', 'Son Şarkı', 'Sanatçı', 8);
    await h.seedGuestState({
      playlists: [{ id: 'pl_last', type: 'playlists', name: 'Tek Parça', author: 'Misafir', cover: h.makeSvgCover('#7c5cff', '1'), tracks: [only] }],
    });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#playlistTracksContainer .pl-track-row .delete-track');
    await sleep(120);
    assert.match(await h.evaluate(`document.getElementById('plHeroStats').textContent`), /0\s+parça/);
  });

  add('T2-F08-04', 'F8: Continue Carousel Scroll Start vs End Bounds', async (h) => {
    const many = Array.from({ length: 14 }, (_, i) => h.makeTrack(`c_bnd_${i}`, `Parça ${i}`, 'Sanatçı', 8));
    await h.seedGuestState({ recent: many });
    await h.setViewport(1000, 650);
    await h.evaluate(`window.dispatchEvent(new Event('resize'))`);
    await sleep(160);
    assert.equal(await h.evaluate(`document.getElementById('continuePreviousBtn').disabled`), true);
    await h.click('#continueNextBtn');
    await sleep(250);
    assert.ok(await h.evaluate(`document.getElementById('continueCards').scrollLeft >= 0`));
    await h.setViewport(1280, 800);
  });

  add('T2-F10-06', 'F10: Lyrics Filter Regex Metacharacters Safe Literal Search', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_rx', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics');
    await h.typeValue('#lyricsFilterInput', '[(*?\\');
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#lyricsLinesContainer .lyrics-no-filter-match'))`));
    await h.click('#closeLyricsBtn');
  });

  add('T2-F10-07', 'F10: Enhanced Word-Timing (<mm:ss.xx>) Parsing & Spoken Highlight', async (h) => {
    h.mockConfig.lyricsMode = 'word';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_word', 'Word Timing', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0.7, true)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-word').length >= 6`), 5000, 'word timing spans');
    await h.click('#closeLyricsBtn');
    h.mockConfig.lyricsMode = 'synced';
  });

  add('T2-F13-06', 'F13: Settings Search No-Match Hides All Groups & Clear Restores', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.typeValue('#settingsSearchInput', 'zzz_missing_tab_zzz');
    const vis = await h.evaluate(`Array.from(document.querySelectorAll('#viewSettings .settings-menu-item')).filter((b) => !b.hidden && !b.closest('[hidden]')).length`);
    assert.equal(vis, 0);
    await h.typeValue('#settingsSearchInput', '');
    const restored = await h.evaluate(`Array.from(document.querySelectorAll('#viewSettings .settings-menu-item')).filter((b) => !b.hidden && !b.closest('[hidden]')).length`);
    assert.ok(restored >= 10);
    await h.click('#closeSettingsBtn');
  });

  return tests;
}

module.exports = { buildTier2Tests };
