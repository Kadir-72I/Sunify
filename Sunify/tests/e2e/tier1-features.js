'use strict';

const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const { sleep, REPO_ROOT } = require('./cdp-harness');

function parseOffsetNum(text) {
  const m = String(text || '').match(/([+-]?\d+(?:\.\d+)?)\s*s/i);
  return m ? Number(m[1]) : NaN;
}

function buildTier1Tests() {
  const tests = [];
  const add = (id, feature, fn) => tests.push({ id, tier: 1, feature, fn });

  // =========================================================================
  // Feature 1: Design System & CSS Architecture (5 checks)
  // =========================================================================
  add('T1-F01-01', 'F1: Design System', async (h) => {
    await h.seedGuestState();
    const info = await h.evaluate(`(() => {
      const theme = document.body.dataset.theme;
      const fontReady = document.fonts.check('14px "Plus Jakarta Sans"');
      const sheets = Array.from(document.styleSheets).map((s) => ({
        href: s.href || 'inline',
        ok: (() => { try { return s.cssRules.length > 0; } catch { return true; } })(),
      }));
      return { theme, fontReady, sheets };
    })()`);
    assert.equal(info.theme, 'dark', 'Expected dark theme active');
    assert.ok(info.fontReady, 'Expected Plus Jakarta Sans font loaded');
    const failedSheets = info.sheets.filter((s) => !s.ok);
    assert.equal(failedSheets.length, 0, `Empty/failed stylesheets: ${JSON.stringify(failedSheets)}`);
  });

  add('T1-F01-02', 'F1: Design System', async (h) => {
    await h.seedGuestState();
    const initialRgb = await h.evaluate(`getComputedStyle(document.documentElement).getPropertyValue('--cover-rgb').trim()`);
    assert.match(initialRgb, /^\d+,\s*\d+,\s*\d+$/, `Invalid --cover-rgb: ${initialRgb}`);

    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="appearance"]');
    await h.click('#settingAccentTheme .pill-btn[data-accent="emerald"]');
    const updated = await h.evaluate(`({
      coverRgb: document.documentElement.style.getPropertyValue('--cover-rgb').trim(),
      accent: document.body.style.getPropertyValue('--accent-color').trim(),
      preset: localStorage.getItem('sunify_accent_preset'),
    })`);
    assert.equal(updated.preset, 'emerald');
    assert.equal(updated.coverRgb, '16, 185, 129');
    assert.ok(updated.accent.length > 0, 'Expected --accent-color to be set');
    await h.click('#closeSettingsBtn');
  });

  add('T1-F01-03', 'F1: Design System', async (h) => {
    await h.seedGuestState();
    const hasAcrylicAtBoot = await h.evaluate(`document.documentElement.classList.contains('acrylic')`);
    assert.equal(hasAcrylicAtBoot, false, 'Under --no-acrylic, html.acrylic should be absent');
    await h.assertTextContrast('#viewHome h1, #viewHome h2, .hm-section-head h2', 4.5);

    await h.evaluate(`document.documentElement.classList.add('acrylic')`);
    await sleep(80);
    await h.assertTextContrast('#viewHome h1, #viewHome h2, .hm-section-head h2', 4.5);
    await h.evaluate(`document.documentElement.classList.remove('acrylic')`);
  });

  add('T1-F01-04', 'F1: Design System', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="appearance"]');
    await h.evaluate(`(() => {
      const chk = document.getElementById('settingLowPowerMode');
      if (!chk.checked) chk.click();
    })()`);
    await sleep(100);
    const active = await h.evaluate(`({
      hasClass: document.body.classList.contains('perf-low-power'),
      stored: localStorage.getItem('sunify_low_power_mode'),
    })`);
    assert.equal(active.hasClass, true);
    assert.equal(active.stored, 'true');

    await h.reloadPage();
    const afterReload = await h.evaluate(`document.body.classList.contains('perf-low-power')`);
    assert.equal(afterReload, true, 'perf-low-power must persist across reload');
  });

  add('T1-F01-05', 'F1: Design System', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.assertNoHorizontalOverflow('Home 1280x800');
  });

  // =========================================================================
  // Feature 2: Frameless Titlebar & Window Controls (5 checks)
  // =========================================================================
  add('T1-F02-01', 'F2: Titlebar', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.assertVisible('.custom-titlebar');
    await h.assertVisible('.titlebar-window-controls');
    const boxes = await h.evaluate(`(() => {
      const ids = ['winFullscreenBtn', 'winMinimizeBtn', 'winMaximizeBtn', 'winCloseBtn'];
      return ids.map((id) => {
        const r = document.getElementById(id).getBoundingClientRect();
        return { id, top: r.top, w: r.width, h: r.height };
      });
    })()`);
    for (const b of boxes) {
      assert.ok(b.top < 60, `${b.id} top=${b.top} should be < 60`);
      assert.ok(b.w >= 20 && b.h >= 20, `${b.id} clickable box too small: ${b.w}x${b.h}`);
    }
    await h.assertNoSiblingOverlap(['#winFullscreenBtn', '#winMinimizeBtn', '#winMaximizeBtn', '#winCloseBtn']);
  });

  add('T1-F02-02', 'F2: Titlebar', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    assert.equal(await h.evaluate(`document.getElementById('viewLibrary').hidden`), false);
    await h.click('#titlebarBrandBtn');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('viewHome').hidden`), false);
    assert.equal(await h.evaluate(`document.getElementById('viewLibrary').hidden`), true);
  });

  add('T1-F02-03', 'F2: Titlebar', async (h) => {
    await h.seedGuestState();
    await h.click('#winMaximizeBtn');
    await sleep(150);
    await h.click('#winMaximizeBtn');
    await sleep(150);
    await h.setViewport(1280, 800);
    await h.assertVisible('#winMaximizeBtn');
  });

  add('T1-F02-04', 'F2: Titlebar', async (h) => {
    await h.seedGuestState();
    await h.click('#winFullscreenBtn');
    await sleep(150);
    await h.click('#winFullscreenBtn');
    await sleep(150);
    await h.setViewport(1280, 800);
    await h.assertNoHorizontalOverflow('After fullscreen toggle');
  });

  add('T1-F02-05', 'F2: Titlebar', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="playback"]');
    await h.evaluate(`(() => {
      const el = document.getElementById('settingCloseToTray');
      if (el) { el.checked = !el.checked; el.dispatchEvent(new Event('change', { bubbles: true })); }
    })()`);
    const stored = await h.evaluate(`localStorage.getItem('sunify_close_to_tray')`);
    assert.ok(stored === 'true' || stored === 'false', 'Expected sunify_close_to_tray to persist');
    await h.click('#closeSettingsBtn');
    const canMin = await h.evaluate(`typeof window.sunifyAPI?.minimizeWindow === 'function' && typeof window.sunifyAPI?.closeWindow === 'function'`);
    assert.equal(canMin, true);
  });

  // =========================================================================
  // Feature 3: Slim Left Icon Rail (5 checks)
  // =========================================================================
  add('T1-F03-01', 'F3: Left Rail', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    const rect = await h.evaluate(`(() => {
      const r = document.querySelector('.sidebar').getBoundingClientRect();
      return { left: r.left, width: r.width, height: r.height };
    })()`);
    assert.ok(rect.left <= 4, `Sidebar left=${rect.left}`);
    assert.ok(rect.width > 30 && rect.width <= 80, `Sidebar width=${rect.width} should be <= 80`);
    await h.assertNoSiblingOverlap(['#brandLogoBtn', '#navHomeBtn', '#navSearchTriggerBtn', '#navLibraryBtn', '#navSettingsBtn']);
  });

  add('T1-F03-02', 'F3: Left Rail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await sleep(150);
    const state = await h.evaluate(`({
      libHidden: document.getElementById('viewLibrary').hidden,
      homeHidden: document.getElementById('viewHome').hidden,
      libActive: document.getElementById('navLibraryBtn').classList.contains('active'),
      homeActive: document.getElementById('navHomeBtn').classList.contains('active'),
    })`);
    assert.equal(state.libHidden, false);
    assert.equal(state.homeHidden, true);
    assert.equal(state.libActive, true);
    assert.equal(state.homeActive, false);
  });

  add('T1-F03-03', 'F3: Left Rail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#navHomeBtn');
    await sleep(150);
    const state = await h.evaluate(`({
      homeHidden: document.getElementById('viewHome').hidden,
      libHidden: document.getElementById('viewLibrary').hidden,
      homeActive: document.getElementById('navHomeBtn').classList.contains('active'),
    })`);
    assert.equal(state.homeHidden, false);
    assert.equal(state.libHidden, true);
    assert.equal(state.homeActive, true);
  });

  add('T1-F03-04', 'F3: Left Rail', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await sleep(150);
    const state = await h.evaluate(`({
      active: document.getElementById('inlineSearchOverlay').classList.contains('active'),
      focused: document.activeElement === document.getElementById('spotlightInput'),
    })`);
    assert.equal(state.active, true);
    assert.equal(state.focused, true);
    await h.dispatchKey('Escape');
  });

  add('T1-F03-05', 'F3: Left Rail', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('viewSettings').classList.contains('active')`), true);
    await h.assertWithinViewport('#viewSettings .settings-window-modal, #viewSettings .settings-modal, #viewSettings');
    await h.click('#closeSettingsBtn');
  });

  // =========================================================================
  // Feature 4: Floating Bottom Player Capsule (6 checks)
  // =========================================================================
  add('T1-F04-01', 'F4: Bottom Player', async (h) => {
    await h.seedGuestState();
    await h.setViewport(1280, 800);
    await h.assertVisible('.player-floating-capsule');
    await h.assertWithinViewport('.player-floating-capsule');
    await h.assertNoSiblingOverlap(['#prevBtn', '#playPauseBtn', '#nextBtn']);
    await h.assertNoSiblingOverlap(['#shuffleBtn', '#repeatBtn', '#equalizerBtn', '#sleepTimerBtn', '#connectJamBtn', '#audioOutputBtn', '#openLyricsBtn', '#volumeIconBtn', '#queueBtn']);
  });

  add('T1-F04-02', 'F4: Bottom Player', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_f4', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === true && !document.getElementById('playPauseBtn').classList.contains('is-loading')`), 8000, 'playback start');
    const ui = await h.evaluate(`({
      title: document.getElementById('currentTitle').textContent.trim(),
      artist: document.getElementById('currentArtist').textContent.trim(),
      isPlayingClass: document.body.classList.contains('is-playing'),
      thumb: document.getElementById('currentThumb').getAttribute('src'),
    })`);
    assert.equal(ui.title, 'Fırtınadayım');
    assert.equal(ui.artist, 'Mabel Matiz');
    assert.equal(ui.isPlayingClass, true);
    assert.ok(ui.thumb && ui.thumb.startsWith('data:image/svg+xml'));

    await h.click('#playPauseBtn');
    await sleep(120);
    assert.equal(await h.evaluate(`window.SunifyDesktopHost.getState().isPlaying`), false);
  });

  add('T1-F04-03', 'F4: Bottom Player', async (h) => {
    await h.seedGuestState({ liked: [] });
    const tr = h.makeTrack('e2e_like_1', 'Yeni Şarkı', 'Duman', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().track?.title === 'Yeni Şarkı'`), 5000, 'track loaded');

    await h.click('#playerLikeBtn');
    await sleep(120);
    const likedNow = await h.evaluate(`({
      hasClass: document.getElementById('playerLikeBtn').classList.contains('liked'),
      stored: JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').map((t) => t.title),
    })`);
    assert.equal(likedNow.hasClass, true);
    assert.ok(likedNow.stored.includes('Yeni Şarkı'));

    await h.reloadPage();
    const afterReload = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').map((t) => t.title)`);
    assert.ok(afterReload.includes('Yeni Şarkı'));
  });

  add('T1-F04-04', 'F4: Bottom Player', async (h) => {
    await h.seedGuestState();
    await h.click('#shuffleBtn');
    assert.equal(await h.evaluate(`document.getElementById('shuffleBtn').classList.contains('is-active')`), true);
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_shuffle')`), '1');

    await h.click('#repeatBtn');
    assert.equal(await h.evaluate(`document.getElementById('repeatBtn').dataset.repeat`), 'all');
    await h.click('#repeatBtn');
    assert.equal(await h.evaluate(`document.getElementById('repeatBtn').dataset.repeat`), 'one');
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_repeat')`), 'one');
    await h.click('#repeatBtn');
    assert.equal(await h.evaluate(`document.getElementById('repeatBtn').dataset.repeat`), 'off');
  });

  add('T1-F04-05', 'F4: Bottom Player', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_seek_1', 'Seek Test', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().duration >= 5`), 8000, 'audio duration ready');

    const pt = await h.evaluate(`(() => {
      const r = document.getElementById('progressBarContainer').getBoundingClientRect();
      return { x: Math.round(r.left + r.width * 0.5), y: Math.round(r.top + r.height / 2) };
    })()`);
    await h.cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: pt.x, y: pt.y, button: 'none' });
    await sleep(80);
    const tipVisible = await h.evaluate(`({
      visible: document.getElementById('playerSeekTooltip')?.classList.contains('is-visible'),
      text: document.getElementById('playerSeekTooltip')?.textContent?.trim(),
    })`);
    assert.equal(tipVisible.visible, true);
    assert.match(tipVisible.text || '', /\d+:\d{2}\s*\/\s*\d+:\d{2}/);

    await h.cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x: pt.x, y: pt.y, button: 'left', buttons: 1, clickCount: 1 });
    await h.cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: pt.x, y: pt.y, button: 'left', buttons: 0, clickCount: 1 });
    await sleep(160);
    const prog = await h.evaluate(`({
      width: document.getElementById('progressBarFill').style.width,
      val: Number(document.getElementById('progressBarContainer').getAttribute('aria-valuenow')),
    })`);
    assert.ok(prog.val >= 25 && prog.val <= 75, `Expected aria-valuenow near 50, got ${prog.val}`);
  });

  add('T1-F04-06', 'F4: Bottom Player', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_nav_1', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await sleep(200);
    await h.click('#currentTitle');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), true);
    await h.click('#closeLyricsBtn');
    await sleep(150);
    await h.click('#currentArtist');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewArtist').classList.contains('active')`), 6000, 'artist page from bottom player');
  });

  // =========================================================================
  // Feature 5: Mini Player & Liquid Sheen (5 checks)
  // =========================================================================
  add('T1-F05-01', 'F5: Mini Player', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="overlay"]');
    await h.click('#btnToggleOverlayNow');
    const mini = await h.openAndAttachMiniPlayer();
    const title = await mini.evaluate(`document.getElementById('title')?.textContent`);
    assert.ok(typeof title === 'string' && title.length > 0);
    await h.closeMiniPlayer();
    await h.click('#closeSettingsBtn');
  });

  add('T1-F05-02', 'F5: Mini Player', async (h) => {
    await h.seedGuestState();
    const mini = await h.openAndAttachMiniPlayer();
    const dom = await mini.evaluate(`(() => {
      const req = ['#cover', '#title', '#artist', '#seek-track', '[data-action="previous"]', '[data-action="toggle"]', '[data-action="next"]', '[data-action="close"]', '#volume-control', '#volume-slider', '#time'];
      return {
        missing: req.filter((s) => !document.querySelector(s)),
        overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth + 1,
      };
    })()`);
    assert.deepEqual(dom.missing, []);
    assert.equal(dom.overflow, false);
    await h.closeMiniPlayer();
  });

  add('T1-F05-03', 'F5: Mini Player', async (h) => {
    await h.seedGuestState();
    const mini = await h.openAndAttachMiniPlayer();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="overlay"]');
    await h.click('#settingOverlaySize .pill-btn[data-val="large"]');
    await h.evaluate(`(() => {
      const op = document.getElementById('settingOverlayOpacity');
      op.value = '55';
      op.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    await sleep(220);
    const miniState = await mini.evaluate(`({
      size: document.body.dataset.size,
      opacity: document.querySelector('.mini-player').style.getPropertyValue('--glass-opacity'),
    })`);
    assert.equal(miniState.size, 'large');
    assert.equal(Number(miniState.opacity), 0.55);
    await h.closeMiniPlayer();
    await h.click('#closeSettingsBtn');
  });

  add('T1-F05-04', 'F5: Mini Player', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_mini_1', 'Mini Sync', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, true)`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === true`), 6000, 'playback active');
    const mini = await h.openAndAttachMiniPlayer();
    await mini.evaluate(`document.querySelector('[data-action="toggle"]').click()`);
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().isPlaying === false`), 5000, 'mini toggle paused main');
    await mini.evaluate(`document.getElementById('volume-toggle').click()`);
    await h.waitFor(() => h.evaluate(`Number(document.getElementById('volumeSlider').value) === 0 && window.SunifyDesktopHost.audio.volume === 0`), 5000, 'mini mute muted main');
    await h.closeMiniPlayer();
  });

  add('T1-F05-05', 'F5: Mini Player', async (h) => {
    await h.seedGuestState();
    await h.cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }] });
    try {
      await h.evaluate(`(() => {
        document.body.classList.remove('perf-low-power');
        const btn = document.getElementById('navLibraryBtn');
        const r = btn.getBoundingClientRect();
        btn.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: r.left + 8, clientY: r.top + 8 }));
      })()`);
      await sleep(80);
      const mxNormal = await h.evaluate(`document.getElementById('navLibraryBtn').style.getPropertyValue('--mx')`);
      assert.ok(mxNormal.endsWith('px'), `Expected liquid --mx when low-power OFF, got ${mxNormal}`);

      await h.evaluate(`(() => {
        const btn = document.getElementById('navLibraryBtn');
        btn.style.removeProperty('--mx');
        document.body.classList.add('perf-low-power');
        const r = btn.getBoundingClientRect();
        btn.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, clientX: r.left + 12, clientY: r.top + 12 }));
      })()`);
      await sleep(80);
      const mxLow = await h.evaluate(`document.getElementById('navLibraryBtn').style.getPropertyValue('--mx')`);
      assert.equal(mxLow, '', 'liquid.js must NOT write --mx when perf-low-power is ON');
    } finally {
      await h.cdp.send('Emulation.setEmulatedMedia', { features: [] });
    }
  });

  // =========================================================================
  // Feature 6: Library View (6 checks)
  // =========================================================================
  add('T1-F06-01', 'F6: Library', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    const titles = await h.evaluate(`Array.from(document.querySelectorAll('#libraryCardsGrid .lib-card h3')).map((e) => e.textContent.trim())`);
    assert.ok(titles.includes('Beğenilen Şarkılar'));
    assert.ok(titles.includes('Önbelleğe Alınan Şarkılar'));
    assert.ok(titles.includes('Bu Cihazdaki Müzikler'));
    assert.ok(titles.includes('Gece Sürüşü'));
  });

  add('T1-F06-02', 'F6: Library', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    for (const filter of ['playlists', 'albums', 'artists', 'all']) {
      await h.click(`.filter-tab[data-filter="${filter}"]`);
      const active = await h.evaluate(`document.querySelector('.filter-tab.active')?.dataset.filter`);
      assert.equal(active, filter);
      await h.assertNoHorizontalOverflow(`Library filter ${filter}`);
    }
  });

  add('T1-F06-03', 'F6: Library', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.typeValue('#libSearchInput', 'gece');
    const countMatch = await h.evaluate(`document.querySelectorAll('#libraryCardsGrid .lib-card').length`);
    assert.equal(countMatch, 1);
    await h.typeValue('#libSearchInput', 'olmayan_liste_xyz');
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#libraryCardsGrid .empty-state-card'))`));
    await h.typeValue('#libSearchInput', '');
  });

  add('T1-F06-04', 'F6: Library', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#libraryViewToggle [data-library-view="list"]');
    assert.equal(await h.evaluate(`document.getElementById('libraryCardsGrid').classList.contains('list-view')`), true);
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_library_view')`), 'list');
    await h.click('#libraryViewToggle [data-library-view="grid"]');
    assert.equal(await h.evaluate(`document.getElementById('libraryCardsGrid').classList.contains('list-view')`), false);
  });

  add('T1-F06-05', 'F6: Library', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#openImportModalBtn');
    assert.equal(await h.evaluate(`document.getElementById('importModal').classList.contains('active')`), true);
    await h.click('#tabScratch');
    await h.typeValue('#scratchPlaylistNameInput', 'E2E Yeni Liste');
    await h.click('#confirmImportBtn');
    await sleep(160);
    assert.equal(await h.evaluate(`document.getElementById('viewPlaylistDetail').classList.contains('active')`), true);
    assert.equal(await h.evaluate(`document.getElementById('plHeroTitle').textContent.trim()`), 'E2E Yeni Liste');
  });

  add('T1-F06-06', 'F6: Library', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    const before = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists')).map((p) => p.name)`);
    assert.deepEqual(before, ['Gece Sürüşü', 'Sabah Kahvesi']);
    await h.dragAndDrop('.lib-card[data-pl-drag-index="0"]', '.lib-card[data-pl-drag-index="1"]');
    const after = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists')).map((p) => p.name)`);
    assert.deepEqual(after, ['Sabah Kahvesi', 'Gece Sürüşü']);
  });

  // =========================================================================
  // Feature 7: Album / Playlist Detail View (6 checks)
  // =========================================================================
  add('T1-F07-01', 'F7: Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), 3000, 'viewLibrary');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewPlaylistDetail').classList.contains('active')`), 3000, 'viewPlaylistDetail');
    await h.assertVisible('#plHeroImg');
    await h.assertVisible('#plHeroTitle');
    await h.assertVisible('#plHeroAuthor');
    await h.assertVisible('#plHeroStats');
    const rowCount = await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`);
    assert.equal(rowCount, 4);
    await h.assertNoSiblingOverlap(['#plPlayAllBtn', '#plShuffleBtn']);
  });

  add('T1-F07-02', 'F7: Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.typeValue('#plSearchInput', 'duman');
    const visible = await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`);
    assert.equal(visible, 1);
    await h.typeValue('#plSearchInput', '');
    assert.equal(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`), 4);
  });

  add('T1-F07-03', 'F7: Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#plPlayAllBtn');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().playlist.length === 4`), 5000, 'play all queue');
    await h.click('#plShuffleBtn');
    await sleep(150);
    assert.equal(await h.evaluate(`window.SunifyDesktopHost.getState().playlist.length`), 4);
  });

  add('T1-F07-04', 'F7: Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#plAddToQueueBtn');
    await sleep(120);
    assert.ok(await h.evaluate(`window.SunifyDesktopHost.getState().playlist.length >= 4`));
    assert.match(await h.evaluate(`document.getElementById('queueTrackCount').textContent`), /\d+\s+parça/);
  });

  add('T1-F07-05', 'F7: Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.clickPlaylistTool('plSortBtn');
    const firstSorted = await h.evaluate(`document.querySelector('#playlistTracksContainer .pl-track-name')?.textContent?.trim()`);
    assert.equal(firstSorted, 'Antidepresan');

    await h.clickPlaylistTool('plAddTrackBtn');
    await h.assertVisible('#addTrackModal.active');
    await h.typeValue('#addTrackSearchInput', 'Kömür');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#addTrackResultsContainer .add-result-item').length > 0`), 5000, 'add track results');
    await h.click('#addTrackResultsContainer .add-result-item');
    await sleep(120);
    assert.equal(await h.evaluate(`document.querySelectorAll('#playlistTracksContainer .pl-track-row').length`), 5);

    await h.clickPlaylistTool('plEditMetaBtn');
    await h.assertVisible('#editPlaylistModal.active');
    await h.typeValue('#deskEditPlNameInput', 'Düzenlenen Liste');
    await h.click('#saveEditPlaylistBtn');
    assert.equal(await h.evaluate(`document.getElementById('plHeroTitle').textContent.trim()`), 'Düzenlenen Liste');

    await h.evaluate(`window.confirm = () => true`);
    await h.clickPlaylistTool('plDeleteBtn');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), true);
  });

  add('T1-F07-06', 'F7: Playlist Detail', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), 3000, 'viewLibrary');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewPlaylistDetail').classList.contains('active')`), 3000, 'viewPlaylistDetail');
    await h.click('#backFromPlaylistBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), 3000, 'back to viewLibrary');
    assert.equal(await h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), true);

    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Gece');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-playlist-result').length > 0`), 5000, 'playlist search result');
    await h.click('.spotlight-playlist-result');
    await h.waitFor(() => h.evaluate(`!document.getElementById('plSaveLibraryBtn').hidden`), 5000, 'save button visible for preview playlist');
    await h.click('#plSaveLibraryBtn');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('plSaveLibraryBtn').hidden`), true);
  });

  // =========================================================================
  // Feature 8: Home View (6 checks)
  // =========================================================================
  add('T1-F08-01', 'F8: Home View', async (h) => {
    await h.seedGuestState();
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#dailyMixesGrid .hm-mix').length === 5`), 5000, '5 daily mixes');
    await h.waitFor(() => h.evaluate(`!document.querySelector('#dailyMixesGrid .hm-mix').disabled`), 5000, 'daily mix enabled');
    await h.click('#dailyMixesGrid .hm-mix:not(:disabled)');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('viewPlaylistDetail').classList.contains('active')`), true);
    await h.click('#backFromPlaylistBtn');
  });

  add('T1-F08-02', 'F8: Home View', async (h) => {
    await h.seedGuestState();
    const cards = await h.evaluate(`document.querySelectorAll('#continueCards .hm-cover').length`);
    assert.equal(cards, 4);
    await h.click('#continueNextBtn');
    await h.click('#continuePreviousBtn');
  });

  add('T1-F08-03', 'F8: Home View', async (h) => {
    await h.seedGuestState();
    for (const mode of ['discovery', 'energetic', 'chill', 'all']) {
      await h.click(`#homeRecommendationModeTabs .hm-rec-pill[data-rec-mode="${mode}"]`);
      await h.waitFor(() => h.evaluate(`document.querySelector('#homeRecommendationModeTabs .hm-rec-pill.active')?.dataset.recMode === '${mode}'`), 3000, `rec mode ${mode}`);
    }
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#homeRecommendationsGrid .hm-recommendation-card').length > 0`), 5000, 'recommendation cards');
  });

  add('T1-F08-04', 'F8: Home View', async (h) => {
    await h.seedGuestState();
    await h.click('#refreshHomeRecommendationsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('refreshHomeRecommendationsBtn').disabled`), 5000, 'refresh complete');
    await h.click('#playHomeRecommendationsRadioBtn');
    await h.waitFor(() => h.evaluate(`Boolean(window.SunifyDesktopHost.getState().track)`), 5000, 'radio playback');
  });

  add('T1-F08-05', 'F8: Home View', async (h) => {
    await h.seedGuestState();
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#nowPlayingDualGrid .hm-track').length > 0`), 5000, 'top tracks');
    const count = await h.evaluate(`document.querySelectorAll('#nowPlayingDualGrid .hm-track').length`);
    assert.ok(count >= 1 && count <= 6, `Expected 1..6 top tracks, got ${count}`);
    await h.click('#nowPlayingDualGrid .hm-track');
    await h.waitFor(() => h.evaluate(`Boolean(window.SunifyDesktopHost.getState().track)`), 5000, 'top track clicked');
  });

  add('T1-F08-06', 'F8: Home View', async (h) => {
    await h.seedGuestState();
    const stats = await h.evaluate(`({
      statCount: document.querySelectorAll('#listeningStatsGrid .hm-stat').length,
      hmCells: document.querySelectorAll('#desktopHeatmapBox .sfx-hm-cell').length,
      goalBtns: document.querySelectorAll('#desktopHeatmapBox .sfx-goal-btn').length,
    })`);
    assert.equal(stats.statCount, 4);
    assert.equal(stats.hmCells, 70);
    assert.ok(stats.goalBtns >= 3);
    await h.click('#openWrappedModalBtn');
    await h.assertVisible('#wrappedModal.active');
    await h.click('#closeWrappedModalBtn');
  });

  // =========================================================================
  // Feature 9: Artist Profile View (5 checks)
  // =========================================================================
  add('T1-F09-01', 'F9: Artist View', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistPopularTracks .artist-track-row').length > 0`), 5000, 'artist profile loaded');
    assert.equal(await h.evaluate(`document.getElementById('artistPageName').textContent.trim()`), 'Mabel Matiz');
    assert.ok(await h.evaluate(`document.querySelectorAll('#artistAlbumsGrid .artist-album-card').length > 0`));
  });

  add('T1-F09-02', 'F9: Artist View', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`!document.getElementById('artistShowAllTracksBtn').hidden`), 5000, 'show all tracks button');
    assert.equal(await h.evaluate(`document.querySelectorAll('#artistPopularTracks .artist-track-row').length`), 5);
    await h.click('#artistShowAllTracksBtn');
    assert.equal(await h.evaluate(`document.querySelectorAll('#artistPopularTracks .artist-track-row').length`), 6);
  });

  add('T1-F09-03', 'F9: Artist View', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`!document.getElementById('artistBioToggle').hidden`), 5000, 'bio toggle visible');
    await h.click('#artistBioToggle');
    assert.equal(await h.evaluate(`document.getElementById('artistPageBio').classList.contains('expanded')`), true);
    await h.click('#artistBioToggle');
    assert.equal(await h.evaluate(`document.getElementById('artistPageBio').classList.contains('expanded')`), false);
  });

  add('T1-F09-04', 'F9: Artist View', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistPopularTracks .artist-track-row').length > 0`), 5000, 'artist tracks');
    await h.click('#artistPlayBtn');
    await h.waitFor(() => h.evaluate(`Boolean(window.SunifyDesktopHost.getState().track)`), 5000, 'artist play');
    await h.click('#artistSaveBtn');
    await sleep(120);
    const saved = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_custom_playlists') || '[]').some((p) => p.id.startsWith('artist_'))`);
    assert.equal(saved, true);
    await h.click('#artistShareBtn');
  });

  add('T1-F09-05', 'F9: Artist View', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistAlbumsGrid .artist-album-card').length > 0`), 5000, 'albums');
    await h.click('#artistPageBackBtn');
    await sleep(120);
    assert.equal(await h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), true);

    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length > 0`), 5000, 'artist result');
    await h.click('.spotlight-artist-result');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#artistAlbumsGrid .artist-album-card').length > 0`), 5000, 'albums');
    await h.click('#artistAlbumsGrid .artist-album-card');
    await sleep(120);
    assert.equal(await h.evaluate(`document.getElementById('viewPlaylistDetail').classList.contains('active')`), true);
  });

  // =========================================================================
  // Feature 10: Fullscreen Now Playing / Lyrics (7 checks)
  // =========================================================================
  add('T1-F10-01', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_1', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics rendered');
    await h.assertVisible('#lyricsBigCover');
    await h.assertVisible('#lyricsTrackTitle');
    await h.assertVisible('#lyricsTrackArtist');
    await h.assertVisible('#lyricsProgressContainer');
    await h.assertVisible('#lyricsVolumeSlider');
    await h.click('#closeLyricsBtn');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), false);
  });

  add('T1-F10-02', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_src', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics');
    await h.click('#sourceDropBtn');
    await h.assertWithinViewport('#sourceMenu');
    await h.click('#sourceMenu .source-opt[data-val="genius"]');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsCurrentSourceBadge').textContent.includes('GENIUS')`), 5000, 'source changed to genius');
    await h.click('#closeLyricsBtn');
  });

  add('T1-F10-03', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_off', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'offset trigger enabled');
    await h.click('#lyricsOffsetTriggerBtn');
    await h.assertWithinViewport('#lyricsOffsetPopup');
    await h.click('#offsetPlusStepBtn');
    await h.click('.offset-pill-btn[data-offset="0.5"]');
    const val = parseOffsetNum(await h.evaluate(`document.getElementById('offsetValText').textContent`));
    assert.equal(val, 0.6);
    const saved = await h.evaluate(`Object.values(JSON.parse(localStorage.getItem('sunify_lyric_offsets') || '{}'))[0]`);
    assert.equal(saved, 0.6);
    await h.click('#offsetResetBtn');
    assert.equal(parseOffsetNum(await h.evaluate(`document.getElementById('offsetValText').textContent`)), 0);
    await h.click('#closeLyricsBtn');
  });

  add('T1-F10-04', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_align', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 2, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`!document.getElementById('lyricsOffsetTriggerBtn').disabled`), 5000, 'synced lyrics');
    await h.click('#lyricsOffsetTriggerBtn');
    await h.evaluate(`(() => {
      const t = document.getElementById('autoLyricsSyncToggle');
      if (t) t.click();
    })()`);
    await h.click('#lyricsAlignModeBtn');
    assert.equal(await h.evaluate(`document.getElementById('lyricsAlignBanner').hidden`), false);
    await h.click('#lyricsLinesContainer .lyric-line');
    assert.equal(await h.evaluate(`document.getElementById('lyricsAlignBanner').hidden`), true);
    await h.click('#closeLyricsBtn');
  });

  add('T1-F10-05', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_flt', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics');
    await h.typeValue('#lyricsFilterInput', 'yıldız');
    const visibleLines = await h.evaluate(`Array.from(document.querySelectorAll('#lyricsLinesContainer .lyric-line')).filter((l) => !l.hidden && getComputedStyle(l).display !== 'none').length`);
    assert.equal(visibleLines, 1);
    await h.typeValue('#lyricsFilterInput', 'zzz_no_match_zzz');
    assert.ok(await h.evaluate(`Boolean(document.querySelector('#lyricsLinesContainer .lyrics-no-filter-match'))`));
    await h.typeValue('#lyricsFilterInput', '');

    const fBefore = await h.evaluate(`parseFloat(getComputedStyle(document.getElementById('lyricsLinesContainer')).getPropertyValue('--lyrics-font-size')) || 28`);
    await h.click('#lyricsFontUpBtn');
    const fAfter = await h.evaluate(`parseFloat(getComputedStyle(document.getElementById('lyricsLinesContainer')).getPropertyValue('--lyrics-font-size'))`);
    assert.ok(fAfter > fBefore, `Expected font size increase (${fBefore} -> ${fAfter})`);
    await h.click('#closeLyricsBtn');
  });

  add('T1-F10-06', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_tr', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .lyric-line').length >= 4`), 5000, 'lyrics');
    await h.click('#lyricsTranslateBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .sfx-lyric-tr').length >= 4`), 5000, 'translations');
    await h.click('#lyricsTranslateBtn');
    assert.equal(await h.evaluate(`document.querySelectorAll('#lyricsLinesContainer .sfx-lyric-tr').length`), 0);

    await h.click('#lyricsCardModeBtn');
    assert.equal(await h.evaluate(`document.getElementById('lyricsCardActionBar').hidden`), false);
    await h.click('#lyricsLinesContainer .lyric-line');
    assert.match(await h.evaluate(`document.getElementById('lyricsCardSelectedCount').textContent`), /1/);
    await h.click('#lyricsCardCancelBtn');
    assert.equal(await h.evaluate(`document.getElementById('lyricsCardActionBar').hidden`), true);
    await h.click('#closeLyricsBtn');
  });

  add('T1-F10-07', 'F10: Fullscreen Lyrics', async (h) => {
    await h.seedGuestState();
    h.mockConfig.lyricsMode = 'synced';
    const tr = h.makeTrack('e2e_lyr_cin', 'Fırtınadayım', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.click('#openLyricsBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('active')`), 5000, 'lyrics open');
    await h.click('#lyricsCinemaModeBtn');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('cinema-mode')`), true);
    await h.dispatchKey('c');
    assert.equal(await h.evaluate(`document.getElementById('lyricsOverlay').classList.contains('cinema-mode')`), false);
    await h.click('#lyricsShuffleBtn');
    assert.equal(await h.evaluate(`document.getElementById('shuffleBtn').classList.contains('is-active')`), true);
    await h.click('#closeLyricsBtn');
  });

  // =========================================================================
  // Feature 11: Spotlight Search Overlay (5 checks)
  // =========================================================================
  add('T1-F11-01', 'F11: Spotlight Search', async (h) => {
    await h.seedGuestState();
    await h.dispatchKey('k', { ctrl: true });
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), true);
    assert.equal(await h.evaluate(`document.activeElement === document.getElementById('spotlightInput')`), true);
    await h.dispatchKey('Escape');
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), false);
  });

  add('T1-F11-02', 'F11: Spotlight Search', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#spotlightListContainer .spotlight-item').length >= 3`), 5000, 'spotlight results');
    const counts = await h.evaluate(`({
      artists: document.querySelectorAll('.spotlight-artist-result').length,
      playlists: document.querySelectorAll('.spotlight-playlist-result').length,
      tracks: document.querySelectorAll('.spotlight-item:not(.spotlight-artist-result):not(.spotlight-playlist-result)').length,
    })`);
    assert.ok(counts.artists >= 1 && counts.playlists >= 1 && counts.tracks >= 1);
    await h.dispatchKey('Escape');
  });

  add('T1-F11-03', 'F11: Spotlight Search', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Mabel');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#spotlightListContainer .spotlight-item').length >= 3`), 5000, 'results');
    await h.click('#spotlightFilterTabs [data-search-filter="tracks"]');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length === 0 && document.querySelectorAll('.spotlight-item').length >= 1`), 3000, 'tracks-only filter');
    await h.click('#spotlightFilterTabs [data-search-filter="artists"]');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('.spotlight-artist-result').length >= 1`), 3000, 'artists-only filter');
    await h.dispatchKey('Escape');
  });

  add('T1-F11-04', 'F11: Spotlight Search', async (h) => {
    await h.seedGuestState({ searchHistory: [] });
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Fırtına');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#spotlightListContainer .spotlight-kind-heading').length >= 1 && document.querySelectorAll('.spotlight-item:not(.spotlight-artist-result):not(.spotlight-playlist-result)').length >= 1`), 5000, 'track result');
    await h.click('.spotlight-item:not(.spotlight-artist-result):not(.spotlight-playlist-result)');
    await sleep(150);
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), false);
    const hist = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_search_history') || '[]').length`);
    assert.ok(hist >= 1);
    await h.click('#navSearchTriggerBtn');
    await h.click('#clearSearchHistoryBtn');
    assert.equal(await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_search_history') || '[]').length`), 0);
    await h.dispatchKey('Escape');
  });

  add('T1-F11-05', 'F11: Spotlight Search', async (h) => {
    await h.seedGuestState();
    await h.click('#navSearchTriggerBtn');
    await h.typeValue('#spotlightInput', 'Duman');
    await h.click('#spotlightClearBtn');
    assert.equal(await h.evaluate(`document.getElementById('spotlightInput').value`), '');
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), true);
    await h.click('#spotlightClearBtn');
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), false);
  });

  // =========================================================================
  // Feature 12: Queue Drawer, Popovers & Context Menu (6 checks)
  // =========================================================================
  add('T1-F12-01', 'F12: Queue & Popovers', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#plPlayAllBtn');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().playlist.length === 4`), 5000, 'queue loaded');
    await h.click('#queueBtn');
    assert.equal(await h.evaluate(`document.getElementById('queueDrawer').classList.contains('open')`), true);
    assert.equal(await h.evaluate(`document.getElementById('queueDrawer').getAttribute('aria-hidden')`), 'false');
    await h.assertVisible('#queueCurrentTrack');
    await h.click('#closeQueueBtn');
    assert.equal(await h.evaluate(`document.getElementById('queueDrawer').classList.contains('open')`), false);
  });

  add('T1-F12-02', 'F12: Queue & Popovers', async (h) => {
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#plPlayAllBtn');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getState().playlist.length === 4`), 5000, 'queue');
    await h.click('#queueBtn');
    const beforeTitles = await h.evaluate(`Array.from(document.querySelectorAll('#queueList .queue-track-row')).map((r) => r.dataset.trackTitle)`);
    assert.equal(beforeTitles.length, 3);
    await h.dragAndDrop('#queueList .queue-track-row[data-queue-index="1"]', '#queueList .queue-track-row[data-queue-index="2"]');
    const afterDrag = await h.evaluate(`Array.from(document.querySelectorAll('#queueList .queue-track-row')).map((r) => r.dataset.trackTitle)`);
    assert.notDeepEqual(afterDrag, beforeTitles);

    await h.click('#queueList .queue-track-row button');
    assert.equal(await h.evaluate(`document.querySelectorAll('#queueList .queue-track-row').length`), 2);
    await h.click('#clearQueueBtn');
    assert.equal(await h.evaluate(`document.querySelectorAll('#queueList .queue-track-row').length`), 0);
    await h.click('#smartQueueBtn');
    await h.waitFor(() => h.evaluate(`document.querySelectorAll('#queueList .queue-track-row').length > 0`), 5000, 'smart queue populated');
    await h.click('#closeQueueBtn');
  });

  add('T1-F12-03', 'F12: Queue & Popovers', async (h) => {
    await h.seedGuestState();
    await h.click('#equalizerBtn');
    await h.assertWithinViewport('#equalizerPopover');
    await h.click('#deskEqPresets [data-eq-preset="bass"]');
    await h.click('#equalizerPopover [data-desk-fx-tab="speed"]');
    await h.assertVisible('#equalizerPopover [data-desk-fx-pane="speed"]');
    await h.click('#deskMoodPresetBtns [data-desk-mood="slowed"]');
    await h.click('#equalizerPopover [data-desk-fx-tab="sleep"]');
    await h.assertVisible('#equalizerPopover [data-desk-fx-pane="sleep"]');
    await h.click('#deskSleepPresetBtns [data-desk-sleep="15"]');
    assert.equal(await h.evaluate(`document.getElementById('sleepTimerBtn').classList.contains('sfx-connect-active')`), true);
    await h.click('[data-close-audio-tool="equalizerPopover"]');
  });

  add('T1-F12-04', 'F12: Queue & Popovers', async (h) => {
    await h.seedGuestState();
    await h.click('#audioOutputBtn');
    await h.assertWithinViewport('#audioOutputPopover');
    await h.click('#audioOutputTrigger');
    await h.assertWithinViewport('#audioOutputOptions');
    await h.click('#audioOutputOptions .output-device-option');
    const lbl = await h.evaluate(`document.getElementById('audioOutputSelectedLabel').textContent.trim()`);
    assert.ok(lbl.length > 0);
    await h.click('[data-close-audio-tool="audioOutputPopover"]');
  });

  add('T1-F12-05', 'F12: Queue & Popovers', async (h) => {
    await h.seedGuestState();
    await h.click('#volumeIconBtn');
    await h.assertWithinViewport('#playerVolumePopover');
    await h.typeValue('#volumeSlider', '0.25');
    assert.equal(await h.evaluate(`document.getElementById('volumePercent').textContent.trim()`), '25%');
    assert.ok(await h.evaluate(`document.getElementById('volumeIcon').classList.contains('fa-volume-low')`));
    await h.typeValue('#volumeSlider', '0');
    assert.ok(await h.evaluate(`document.getElementById('volumeIcon').classList.contains('fa-volume-xmark')`));
    await h.typeValue('#volumeSlider', '0.75');
    assert.ok(await h.evaluate(`document.getElementById('volumeIcon').classList.contains('fa-volume-high')`));
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_volume')`), '0.75');
    await h.dispatchKey('Escape');
  });

  add('T1-F12-06', 'F12: Queue & Popovers', async (h) => {
    await h.seedGuestState({ liked: [] });
    await h.click('#navLibraryBtn');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewLibrary').classList.contains('active')`), 3000, 'viewLibrary');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.waitFor(() => h.evaluate(`document.getElementById('viewPlaylistDetail').classList.contains('active')`), 3000, 'viewPlaylistDetail');
    await h.rightClick('#playlistTracksContainer .pl-track-row');
    await h.assertWithinViewport('.sunify-context-menu');
    const items = await h.evaluate(`Array.from(document.querySelectorAll('.sunify-context-menu .sunify-ctx-item')).map((b) => b.textContent.trim())`);
    assert.ok(items.some((t) => t.includes('Şimdi Çal')));
    assert.ok(items.some((t) => t.includes('Beğenilenlere Ekle')));
    await h.evaluate(`Array.from(document.querySelectorAll('.sunify-context-menu .sunify-ctx-item')).find((b) => b.textContent.includes('Beğenilenlere Ekle')).click()`);
    await sleep(140);
    const persisted = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').length`);
    assert.equal(persisted, 1, 'Context menu Like must persist to sunify_account_guest_sunify_liked');
    await h.reloadPage();
    const afterReload = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_guest_sunify_liked') || '[]').length`);
    assert.equal(afterReload, 1, 'Context menu Like must survive reload');
  });

  // =========================================================================
  // Feature 13: Settings Modal (11 Tabs + Admin) & Modals/Auth Gate (8 checks)
  // =========================================================================
  add('T1-F13-01', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    const tabMap = {
      appearance: 'paneAppearance',
      playback: 'panePlayback',
      shortcuts: 'paneShortcuts',
      overlay: 'paneOverlay',
      discord: 'paneDiscord',
      account: 'paneAccount',
      storage: 'paneStorage',
      about: 'paneAbout',
      docs: 'paneDocs',
      support: 'paneSupport',
    };
    for (const [tab, pane] of Object.entries(tabMap)) {
      await h.click(`#viewSettings .settings-menu-item[data-tab="${tab}"]`);
      await h.waitFor(() => h.evaluate(`document.getElementById('${pane}').classList.contains('active')`), 2000, `${pane} active`);
    }
    await h.click('#closeSettingsBtn');
  });

  add('T1-F13-02', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.typeValue('#settingsSearchInput', 'discord');
    const visibleTabs = await h.evaluate(`Array.from(document.querySelectorAll('#viewSettings .settings-menu-item')).filter((b) => !b.hidden && !b.closest('[hidden]')).map((b) => b.dataset.tab)`);
    assert.deepEqual(visibleTabs, ['discord']);
    await h.typeValue('#settingsSearchInput', '');

    await h.click('#viewSettings .settings-menu-item[data-tab="shortcuts"]');
    await h.click('#shortcutCategoryGroup [data-cat="global"]');
    const globalCount = await h.evaluate(`Array.from(document.querySelectorAll('#shortcutCardsGrid .shortcut-card-item')).filter((c) => !c.hidden).length`);
    assert.ok(globalCount >= 1 && globalCount < 13);
    await h.typeValue('#shortcutSearchInput', 'Mini');
    assert.ok(await h.evaluate(`Array.from(document.querySelectorAll('#shortcutCardsGrid .shortcut-card-item')).filter((c) => !c.hidden).length >= 1`));
    await h.click('#closeSettingsBtn');
  });

  add('T1-F13-03', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="discord"]');
    await h.click('#paneDiscord .glass-select-trigger');
    await h.evaluate(`Array.from(document.querySelectorAll('#paneDiscord .glass-select-option')).find((o) => o.textContent.includes('Şarkı Adı')).click()`);
    await sleep(100);
    assert.equal(await h.evaluate(`localStorage.getItem('sunify_discord_rpc_format')`), 'title');
    await h.evaluate(`(() => {
      const m = document.getElementById('settingRpcMasterToggle');
      if (m) { m.checked = !m.checked; m.dispatchEvent(new Event('change', { bubbles: true })); }
    })()`);
    assert.ok(await h.evaluate(`localStorage.getItem('sunify_rpc_master') !== null`));
    await h.click('#closeSettingsBtn');
  });

  add('T1-F13-04', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="storage"]');
    await h.waitFor(() => h.evaluate(`document.getElementById('paneStorage').classList.contains('active')`), 2000, 'paneStorage active');
    await h.assertVisible('#storageTotalSizeLabel');
    await h.click('#downloadLimitGroup .pill-btn[data-limit="2"]');
    await h.click('#cacheLimitGroup .pill-btn[data-limit="1"]');
    await h.click('#viewSettings .settings-menu-item[data-tab="about"]');
    await h.click('#btnCheckUpdates');
    await h.waitFor(() => h.evaluate(`document.getElementById('updateStatusText').textContent.length > 0`), 5000, 'update status text');
    await h.click('#closeSettingsBtn');
  });

  add('T1-F13-05', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.click('#navSettingsBtn');
    assert.equal(await h.evaluate(`document.getElementById('adminSettingsNav').hidden`), true);
    await h.click('#closeSettingsBtn');

    h.mockConfig.customAuthHandlers = {
      '/api/auth/login': () => ({
        status: 200,
        body: {
          session: {
            access_token: 'local_session_admin_token',
            user: { id: 'admin_1', email: 'abdulkadirguness72@gmail.com', user_metadata: { username: 'Admin' } },
          },
          user: { id: 'admin_1', email: 'abdulkadirguness72@gmail.com', user_metadata: { username: 'Admin' } },
        },
      }),
    };
    h.mockConfig.customAdminHandler = (payload) => {
      if (payload.action === 'admin-login') return { status: 200, body: { accessToken: 'adm_tok' } };
      if (payload.action === 'list-users') return { status: 200, body: { users: [{ id: 'u1', email: 'user@example.com', emailConfirmed: true }] } };
      return { status: 200, body: {} };
    };
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="account"]');
    await h.click('#btnOpenAuthGateModal');
    await h.typeValue('#gateLoginEmail', 'abdulkadirguness72@gmail.com');
    await h.typeValue('#gateLoginPass', 'AdminPass123!');
    await h.click('#btnGateDoLogin');
    await h.waitFor(() => h.evaluate(`!document.getElementById('adminSettingsNav').hidden`), 5000, 'admin tab visible');
    await h.click('#adminSettingsNav');
    await h.typeValue('#adminEmailInput', 'abdulkadirguness72@gmail.com');
    await h.typeValue('#adminPasswordInput', 'AdminPass123!');
    await h.typeValue('#adminPinInput', '1234');
    await h.click('#adminLoginButton');
    await h.waitFor(() => h.evaluate(`!document.getElementById('adminDashboard').hidden`), 5000, 'admin dashboard unlocked');
    await h.click('#adminLockButton');
    await h.click('#closeSettingsBtn');
    h.mockConfig.customAuthHandlers = null;
    h.mockConfig.customAdminHandler = null;
  });

  add('T1-F13-06', 'F13: Settings & Modals', async (h) => {
    await h.resetToGuest({ dismissAuthGate: false });
    await h.assertVisible('#authFullscreenGate.active');
    await h.click('#authGateTabRegister');
    assert.equal(await h.evaluate(`document.getElementById('authGateRegisterForm').style.display`), 'block');
    await h.click('#authGateRegisterForm .auth-password-toggle');
    assert.equal(await h.evaluate(`document.getElementById('gateRegPass').type`), 'text');
    await h.click('#btnGateDoRegister');
    assert.equal(await h.evaluate(`document.getElementById('authGateRegisterStatus').hidden`), false);
    await h.click('#authGateTabGuest');
    assert.equal(await h.evaluate(`document.getElementById('authFullscreenGate').classList.contains('active')`), false);
  });

  add('T1-F13-07', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.click('#connectJamBtn');
    await h.assertVisible('#connectJamModal.active');
    await h.click('#closeConnectJamModalBtn');

    await h.click('#openWrappedModalBtn');
    await h.assertVisible('#wrappedModal.active');
    await h.click('#closeWrappedModalBtn');

    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.clickPlaylistTool('plEditMetaBtn');
    await h.assertVisible('#editPlaylistModal.active');
    await h.click('#closeEditPlaylistModalBtn');
    await h.click('.pl-track-row .edit-track');
    await h.assertVisible('#editTrackModal.active');
    await h.typeValue('#editTrackTitleInput', 'Düzenlenen Parça');
    await h.click('#saveEditTrackBtn');
    assert.equal(await h.evaluate(`document.querySelector('.pl-track-row .pl-track-name').textContent.trim()`), 'Düzenlenen Parça');
  });

  add('T1-F13-08', 'F13: Settings & Modals', async (h) => {
    await h.seedGuestState();
    await h.evaluate(`window.SunifyDesktopHost.showToast('Test Başlığı', 'Test Mesajı', true)`);
    const toast = await h.evaluate(`({
      show: document.getElementById('sunifyToast').classList.contains('show'),
      err: document.getElementById('sunifyToast').classList.contains('error'),
      title: document.getElementById('toastTitle').textContent.trim(),
      msg: document.getElementById('toastMsg').textContent.trim(),
    })`);
    assert.equal(toast.show, true);
    assert.equal(toast.err, true);
    assert.equal(toast.title, 'Test Başlığı');
    assert.equal(toast.msg, 'Test Mesajı');
  });

  // =========================================================================
  // Feature 14: Core Playback, Storage, Sync, Shortcuts & Guardrails (6 checks)
  // =========================================================================
  add('T1-F14-01', 'F14: Core & Guardrails', async (h) => {
    await h.seedGuestState();
    await h.dispatchKey('/');
    assert.equal(await h.evaluate(`document.getElementById('inlineSearchOverlay').classList.contains('active')`), true);
    await h.dispatchKey('q');
    assert.equal(await h.evaluate(`document.getElementById('queueDrawer').classList.contains('open')`), false, 'Q must be suppressed while typing in #spotlightInput');
    await h.dispatchKey('Escape');
    await h.dispatchKey('q');
    assert.equal(await h.evaluate(`document.getElementById('queueDrawer').classList.contains('open')`), true);
    await h.dispatchKey('Escape');
    await h.dispatchKey('m');
    assert.equal(await h.evaluate(`Number(document.getElementById('volumeSlider').value)`), 0);
    await h.dispatchKey('m');
    assert.ok(await h.evaluate(`Number(document.getElementById('volumeSlider').value) > 0`));
  });

  add('T1-F14-02', 'F14: Core & Guardrails', async (h) => {
    await h.seedGuestState();
    h.mockConfig.customAuthHandlers = {
      '/api/auth/login': () => ({
        status: 200,
        body: {
          session: {
            access_token: 'local_session_u2',
            user: { id: 'user_2', email: 'u2@example.com', user_metadata: { username: 'UserTwo' } },
          },
          user: { id: 'user_2', email: 'u2@example.com', user_metadata: { username: 'UserTwo' } },
        },
      }),
    };
    await h.click('#navSettingsBtn');
    await h.click('#viewSettings .settings-menu-item[data-tab="account"]');
    await h.click('#btnOpenAuthGateModal');
    await h.typeValue('#gateLoginEmail', 'u2@example.com');
    await h.typeValue('#gateLoginPass', 'Password123!');
    await h.click('#btnGateDoLogin');
    await h.waitFor(() => h.evaluate(`window.SunifyDesktopHost.getCurrentUser()?.id === 'user_2'`), 5000, 'user_2 logged in');
    await h.click('#closeSettingsBtn');
    await h.click('#navLibraryBtn');
    const user2Playlists = await h.evaluate(`JSON.parse(localStorage.getItem('sunify_account_user_2_sunify_custom_playlists') || '[]').length`);
    assert.equal(user2Playlists, 0, 'User 2 must not inherit Guest playlists');
    h.mockConfig.customAuthHandlers = null;
  });

  add('T1-F14-03', 'F14: Core & Guardrails', async (h) => {
    await h.seedGuestState();
    const tr = h.makeTrack('e2e_resume_1', 'Resume Şarkısı', 'Mabel Matiz', 8);
    await h.evaluate(`window.SunifyDesktopHost.playTrackAt(${JSON.stringify(tr)}, 0, false)`);
    await h.waitFor(() => h.evaluate(`Boolean(localStorage.getItem('sunify_account_guest_sunify_playback_state'))`), 5000, 'playback state persisted');
    await h.reloadPage();
    assert.equal(await h.evaluate(`document.getElementById('currentTitle').textContent.trim()`), 'Resume Şarkısı');

    await h.evaluate(`localStorage.setItem('sunify_setting_play_context', 'empty')`);
    await h.reloadPage();
    assert.equal(await h.evaluate(`window.SunifyDesktopHost.getState().track`), null);
  });

  add('T1-F14-04', 'F14: Core & Guardrails', async (h) => {
    h.clearRuntimeErrors();
    await h.seedGuestState();
    await h.click('#navLibraryBtn');
    await h.click('.lib-card[data-pl-drag-index="0"]');
    await h.click('#backFromPlaylistBtn');
    await h.click('#navHomeBtn');
    await h.click('#navSettingsBtn');
    await h.click('#closeSettingsBtn');
    await h.click('#queueBtn');
    await h.click('#closeQueueBtn');
    h.assertNoRuntimeErrors();
  });

  add('T1-F14-05', 'F14: Core & Guardrails', async () => {
    execFileSync('npm.cmd', ['run', 'lint'], { cwd: REPO_ROOT, stdio: 'pipe', shell: true });
    execFileSync(
      'node',
      ['--test', 'tests/localAuthService.test.js', 'tests/lyricsTiming.test.js', 'tests/server.test.js', 'tests/streamProxy.test.js'],
      { cwd: REPO_ROOT, stdio: 'pipe' }
    );
  });

  add('T1-F14-06', 'F14: Core & Guardrails', async () => {
    const mobileDiff = execFileSync('git', ['diff', '--', 'src/renderer/mobile.html', 'src/renderer/mobile-app.css', 'src/renderer/mobile-app.js', 'src/renderer/sunify-qr.js'], {
      cwd: REPO_ROOT,
      encoding: 'utf8',
    });
    assert.equal(mobileDiff.trim(), '', 'Untouchable mobile files must have zero git diff');
    const pkg = JSON.parse(fs.readFileSync(path.join(REPO_ROOT, 'package.json'), 'utf8'));
    const allDeps = { ...(pkg.dependencies || {}), ...(pkg.devDependencies || {}) };
    for (const bundler of ['webpack', 'vite', 'esbuild', 'rollup', 'parcel']) {
      assert.equal(bundler in allDeps, false, `Unexpected bundler dependency: ${bundler}`);
    }
    const html = fs.readFileSync(path.join(REPO_ROOT, 'src/renderer/index.html'), 'utf8');
    assert.equal(html.includes('type="module"'), false, 'index.html must keep classic defer scripts without bundler/ESM');
  });

  return tests;
}

module.exports = { buildTier1Tests };
