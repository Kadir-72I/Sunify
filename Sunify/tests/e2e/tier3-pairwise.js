'use strict';

const assert = require('node:assert/strict');
const { sleep } = require('./cdp-harness');

function buildTier3Tests() {
  const tests = [];
  const add = (id, feature, fn) => tests.push({ id, tier: 3, feature, fn });

  add('T3-01', 'Library <-> Playlist Detail <-> Playback', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#openImportModalBtn');
    await h.click('#tabScratch');
    await h.typeValue('#scratchPlaylistNameInput', 'Pairwise Mix');
    await h.click('#confirmImportBtn');
    await sleep(140);
    await h.clickPlaylistTool('plAddTrackBtn');
    await h.typeValue('#addTrackSearchInput', 'Fırtına');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#addTrackResultsContainer .add-result-item').length > 0`), 5000, 'add track results');
    await h.click('#addTrackResultsContainer .add-result-item');
    await sleep(140);
    await h.click('#plPlayAllBtn');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === true`), 6000, 'playback running');
    const title = await h.evaluate(`document.getElementById('currentTitle').textContent.trim()`);
    assert.ok(title.length > 0);
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#playlistTracksContainer .pl-track-row.is-current-track'))`));
  });

  add('T3-02', 'Context Menu Like <-> Player Like <-> Library lib_liked <-> Reload', async (h) => {
    await h.seedGuestState({ liked: [] });
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#plPlayAllBtn');
    await h.waitFor(() => h.evaluate(`Boolean(window.SunifyDesktopHost.getState().track)`), 5000, 'track playing');

    await h.rightClick('#playlistTracksContainer .pl-track-row');
    await h.evaluate(`Array.from(document.querySelectorAll('.sunify-context-menu .sunify-ctx-item')).find((b) => b.textContent.includes('Beğenilenlere Ekle')).click()`);
    await sleep(150);

    assert.equal(await h.evaluate(`document.getElementById('playerLikeBtn').classList.contains('liked')`), true, 'playerLikeBtn must sync with context menu like');
    const stored = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').length`);
    assert.equal(stored, 1, 'sunify_account_guest_sunify_liked must contain liked track');
    await h.click('#navLibraryBtn');
    const likedCardText = await h.evaluate(`Array.from(document.querySelectorAll('#libraryCardsGrid .lib-card')).find((c) => c.textContent.includes('Beğenilen Şarkılar'))?.textContent`);
    assert.match(likedCardText || '', /1\s+şarkı/);

    await h.reloadPage();
    assert.equal(await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').length`), 1);
  });

  add('T3-03', 'Spotlight Search <-> Artist Profile <-> Album Detail <-> Queue', async (h) => {
    await h.seedGuestState();
    await h.dispatchKey('k', { ctrl: true });
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistAlbumsGrid .artist-album-card').length > 0`), 5000, 'artist albums');
    await h.click('#artistAlbumsGrid .artist-album-card');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length >= 2`), 5000, 'album tracks');
    await h.click('#plAddToQueueBtn');
    await h.dispatchKey('q');
    assert.equal(await h.evaluate(`document.getElementById('queueDrawer').classList.contains('open')`), true);
    assert.ok(await h.evaluate(`document.querySelectorAll('#queueList .queue-track-row').length >= 1`));
    await h.click('#closeQueueBtn');
  });

  add('T3-04', 'Fullscreen Lyrics Artist Click <-> Artist View <-> Back', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    const tr = h.makeTrack('e2e_t3_4', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), 5000, 'lyrics open');
    await h.click('#lyricsTrackArtist');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewArtist').classList.contains('active')`), 5000, 'artist view');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), false);
    await h.click('#artistPageBackBtn');
    await sleep(140);
    assert.equal(await h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), true);
  });

  add('T3-05', 'Bottom Player <-> Fullscreen Lyrics Control Sync', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_t3_5', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.click('#shuffleBtn');
    await h.click('#repeatBtn');
    await h.typeValue('#volumeSlider', '0.33');
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), 5000, 'lyrics');
    assert.equal(await h.evaluate(`document.getElementById('lyricsShuffleBtn').classList.contains('is-active')`), true);
    assert.equal(await h.evaluate(`document.getElementById('lyricsRepeatBtn').dataset.repeat`), 'all');
    assert.equal(await h.evaluate(`Number(document.getElementById('lyricsVolumeSlider').value).toFixed(2)`), '0.33');

    await h.click('#lyricsShuffleBtn');
    await h.click('#closeLyricsBtn');
    assert.equal(await h.evaluate(`document.getElementById('shuffleBtn').classList.contains('is-active')`), false);
  });

  add('T3-06', 'Lyrics Sync <-> Offset Stepper <-> Audio Seek <-> Persistence', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    const tr1 = h.makeTrack('e2e_t3_6a', 'Fırtınadayım', 'Mabel Matiz', 8);
    const tr2 = h.makeTrack('e2e_t3_6b', 'Antidepresan', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr1)}, 2.5, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'synced');
    await h.click('#lyricsOffsetTriggerBtn');
    await h.click('.offset-pill-btn[data-offset="0.5"]');
    await sleep(100);
    await h.click('#closeLyricsBtn');

    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr2)}, 0, false)`);
    await sleep(150);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr1)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsOffsetLabel').textContent.includes('0.5')`), 5000, 'saved offset restored');
    await h.click('#closeLyricsBtn');
  });

  add('T3-07', 'Lyrics Translate + Lyric Card PNG Selection', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_t3_7', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics');
    await h.click('#lyricsTranslateBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .sfx-lyric-tr').length >= 4`), 5000, 'translations');
    await h.click('#lyricsCardModeBtn');
    await h.evaluate(`(() => {
      const lines = document.querySelectorAll('#lyricsLinesContainer .lyric-line');
      lines[0].click(); lines[1].click(); lines[2].click();
    })()`);
    await h.click('#lyricsCardDownloadBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsCardActionBar').hidden === true`), 5000, 'card mode exited');
    await h.click('#closeLyricsBtn');
  });

  add('T3-08', 'Equalizer <-> Sleep Timer <-> AudioFX Sync', async (h) => {
    await h.seedGuestState();
    await h.click('#sleepTimerBtn');
    await h.assertVisible('#equalizerPopover.open');
    await h.assertVisible('#equalizerPopover [data-desk-fx-pane="sleep"]');
    await h.click('#deskSleepPresetBtns [data-desk-sleep="15"]');
    assert.equal(await h.evaluate(`document.getElementById('sleepTimerBtn').classList.contains('sfx-connect-active')`), true);
    await h.click('[data-close-audio-tool="equalizerPopover"]');
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="playback"]');
    const status = await h.evaluate(`document.getElementById('sleepTimerStatusText')?.textContent?.trim() || ''`);
    assert.ok(status.length > 0 && !status.includes('Kapalı'), `Expected active sleep timer text, got "${status}"`);
    await h.click('#closeSettingsBtn');
  });

  add('T3-09', 'Playback Speed & Normalization: Settings <-> EQ Popover', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="playback"]');
    await h.evaluate(`(() => {
      const n = document.getElementById('settingAudioNormalize');
      if (n && !n.checked) { n.checked = true; n.dispatchEvent(new Event('change', { bubbles: true })); }
    })()`);
    await h.click('#settingPlaybackSpeed .pill-btn[data-val="1.25"]');
    await h.click('#closeSettingsBtn');
    await h.click('#equalizerBtn');
    await h.click('#equalizerPopover [data-desk-fx-tab="speed"]');
    const rate = await h.evaluate(`window.SunifyAudioFX.getState().rate`);
    assert.equal(rate, 1.25);
    await h.click('[data-close-audio-tool="equalizerPopover"]');
  });

  add('T3-10', 'Settings Appearance Accent + Low Power <-> Visual Tokens + Liquid', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="appearance"]');
    await h.click('#settingAccentTheme .pill-btn[data-accent="emerald"]');
    await h.evaluate(`(() => {
      const lp = document.getElementById('settingLowPowerMode');
      if (!lp.checked) lp.click();
    })()`);
    await h.click('#closeSettingsBtn');
    assert.equal(await h.evaluate(`document.documentElement.style.getPropertyValue('--cover-rgb').trim()`), '16, 185, 129');
    assert.equal(await h.evaluate(`document.body.classList.contains('perf-low-power')`), true);
    await h.evaluate(`(() => {
      const btn = document.getElementById('navLibraryBtn');
      btn.style.removeProperty('--mx');
      const r = btn.getBoundingClientRect();
      btn.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: r.left + 8, clientY: r.top + 8 }));
    })()`);
    await sleep(80);
    assert.equal(await h.evaluate(`document.getElementById('navLibraryBtn').style.getPropertyValue('--mx')`), '');
  });

  add('T3-11', 'Playlist Edit Meta <-> Library Cards <-> Reload Persistence', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.clickPlaylistTool('plEditMetaBtn');
    await h.typeValue('#deskEditPlNameInput', 'Güncel Liste Adı');
    await h.typeValue('#deskEditPlDescInput', 'Güncel açıklama metni');
    await h.click('#saveEditPlaylistBtn');
    assert.equal(await h.evaluate(`document.getElementById('plHeroTitle').textContent.trim()`), 'Güncel Liste Adı');
    await h.click('#backFromPlaylistBtn');
    const cardTitles = await h.evaluate(`Array.from(document.querySelectorAll('#libraryCardsGrid .lib-card h3')).map((e) => e.textContent.trim())`);
    assert.ok(cardTitles.includes('Güncel Liste Adı'));
    await h.reloadPage();
    await h.click('#navLibraryBtn');
    const afterReload = await h.evaluate(`Array.from(document.querySelectorAll('#libraryCardsGrid .lib-card h3')).map((e) => e.textContent.trim())`);
    assert.ok(afterReload.includes('Güncel Liste Adı'));
  });

  add('T3-12', 'Home Recommendations <-> Playlist Picker <-> Library', async (h) => {
    await h.seedGuestState();
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#homeRecommendationsGrid .hm-recommendation-card').length > 0`), 5000, 'home recs');
    await h.click('#homeRecommendationsGrid .hm-recommendation-card button[title="Çalma listesine ekle"]');
    await h.waitFor(() => h.evaluate(`Boolean(document.querySelector('.hm-recommendation-playlist-picker button'))`), 3000, 'playlist picker open');
    await h.click('.hm-recommendation-playlist-picker button');
    await sleep(150);
    await h.click('#navLibraryBtn');
    await sleep(150);
    await h.assertVisible('#viewLibrary');
  });

  add('T3-13', 'Library Filter + Search <-> View Toggle <-> Playlist Return', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#libraryViewToggle [data-library-view="list"]');
    await h.click('.filter-tab[data-filter="playlists"]');
    await h.typeValue('#libSearchInput', 'Gece');
    await h.click('#libraryCardsGrid .lib-card');
    await sleep(120);
    await h.click('#backFromPlaylistBtn');
    await sleep(120);
    assert.equal(await h.evaluate(`document.getElementById('libraryCardsGrid').classList.contains('list-view')`), true);
  });

  add('T3-14', 'Overlay Stacking & Layered Escape Dismissal', async (h) => {
    h.mockConfig.lyricsMode = 'synced';
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_t3_14', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'synced');
    await h.click('#lyricsOffsetTriggerBtn');
    await h.dispatchKey('k', { ctrl: true });

    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), true);
    await h.dispatchKey('Escape');
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), false);
    assert.equal(await h.evaluate(`document.getElementById('lyricsOffsetPopup').classList.contains('active')`), true);
    await h.dispatchKey('Escape');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOffsetPopup').classList.contains('active')`), false);
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), true);
    await h.dispatchKey('Escape');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), false);
  });

  add('T3-15', 'Mini Player <-> Main Window Sync', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_t3_15', 'Mini Pairwise', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === true`), 6000, 'playing');
    const mini = await h.openAndAttachMiniPlayer();
    await h.waitFor(() => mini.evaluate(`document.getElementById('title').textContent.trim() === 'Mini Pairwise'`), 5000, 'mini title synced');
    await mini.evaluate(`(() => {
      const s = document.getElementById('volume-slider');
      s.value = '0.4';
      s.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    await h.waitFor(() => h.evaluate(`document.getElementById('volumePercent').textContent.trim() === '40%'`), 5000, 'main volume synced');
    await h.closeMiniPlayer();
  });

  add('T3-16', 'Multi-Account Switch <-> Data Isolation', async (h) => {
    await h.seedGuestState();
    h.mockConfig.customAuthHandlers = {
      '/api/auth/login': () => ({
        status: 200,
        body: {
          session: { access_token: 'local_session_p2', user: { id: 'p2', email: 'p2@example.com', user_metadata: { username: 'ProfileTwo' } } },
          user: { id: 'p2', email: 'p2@example.com', user_metadata: { username: 'ProfileTwo' } },
        },
      }),
    };
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="account"]');
    await h.click('#btnOpenAuthGateModal');
    await h.typeValue('#gateLoginEmail', 'p2@example.com');
    await h.typeValue('#gateLoginPass', 'Password123!');
    await h.click('#btnGateDoLogin');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getCurrentUser()?.id === 'p2'`), 5000, 'p2 active');
    await h.click('#closeSettingsBtn');
    await h.click('#navLibraryBtn');
    const p2Cards = await h.evaluate(`Array.from(document.querySelectorAll('#libraryCardsGrid .lib-card h3')).map((e) => e.textContent.trim())`);
    assert.equal(p2Cards.includes('Gece Sürüşü'), false);

    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="account"]');
    await h.evaluate(`(() => {
      const rows = Array.from(document.querySelectorAll('#settingsAccountProfilesList .settings-account-profile-row'));
      const guestRow = rows.find((r) => r.textContent.includes('Misafir'));
      guestRow?.querySelector('.settings-account-switch-btn')?.click();
    })()`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getCurrentUser() === null`), 5000, 'switched back to guest');
    await h.click('#closeSettingsBtn');
    const guestCards = await h.evaluate(`Array.from(document.querySelectorAll('#libraryCardsGrid .lib-card h3')).map((e) => e.textContent.trim())`);
    assert.ok(guestCards.includes('Gece Sürüşü'));
    h.mockConfig.customAuthHandlers = null;
  });

  return tests;
}

module.exports = { buildTier3Tests };
