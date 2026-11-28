/* sunify-desktop-addons.js — Masaüstü EQ/Efekt/Uyku sekmeleri, Visualizer, Connect/Jam, Çeviri/Söz Kartı, Özet/Isı Haritası, Liste Düzenleme */
(function initSunifyDesktopAddons(global) {
  function bootDesktopAddons() {
    const host = global.SunifyDesktopHost;
    const fx = global.SunifyAudioFX;
    const rt = global.SunifyRealtime;
    const cards = global.SunifyCards;
    if (!host || !fx || !rt || !cards) return;

    const $ = (id) => document.getElementById(id);

    /* ---- 1. EKOLAYZER / HIZ & EFEKT / GEÇİŞ & UYKU SEKMELERİ ---- */
    const eqPop = $('equalizerPopover');
    function switchFxTab(tabName) {
      if (!eqPop) return;
      eqPop.querySelectorAll('[data-desk-fx-tab]').forEach((b) => {
        b.classList.toggle('active', b.dataset.deskFxTab === tabName);
      });
      eqPop.querySelectorAll('[data-desk-fx-pane]').forEach((p) => {
        p.classList.toggle('active', p.dataset.deskFxPane === tabName);
      });
      syncFxControlsUI();
    }

    function syncFxControlsUI() {
      const st = fx.getState();
      const normChk = $('deskFxNormChk');
      if (normChk) normChk.checked = Boolean(st.normalization);

      const rateRange = $('deskFxRateRange');
      const rateOut = $('deskFxRateOut');
      const pitchChk = $('deskFxPitchChk');
      const revRange = $('deskFxReverbRange');
      const revOut = $('deskFxReverbOut');
      const cfRange = $('deskFxCrossfadeRange');
      const cfOut = $('deskFxCrossfadeOut');

      if (rateRange) rateRange.value = st.rate.toFixed(2);
      if (rateOut) rateOut.textContent = `${st.rate.toFixed(2)}x`;
      if (pitchChk) pitchChk.checked = Boolean(st.preservesPitch);
      if (revRange) revRange.value = st.reverb.toFixed(2);
      if (revOut) revOut.textContent = `${Math.round(st.reverb * 100)}%`;
      if (cfRange) cfRange.value = String(st.crossfadeSeconds);
      if (cfOut) cfOut.textContent = `${st.crossfadeSeconds} sn`;

      document.querySelectorAll('[data-desk-mood]').forEach((b) => {
        const m = b.dataset.deskMood;
        const active =
          (m === 'normal' && Math.abs(st.rate - 1) < 0.02 && st.reverb < 0.02) ||
          (m === 'slowed' && st.rate <= 0.88 && !st.preservesPitch) ||
          (m === 'nightcore' && st.rate >= 1.18 && !st.preservesPitch) ||
          (m === 'chill' && Math.abs(st.rate - 0.9) < 0.03 && st.preservesPitch);
        b.classList.toggle('active', active);
      });
      document.querySelectorAll('[data-desk-sleep]').forEach((b) => {
        const s = b.dataset.deskSleep;
        b.classList.toggle('active', Boolean(st.sleepMode && (st.sleepMode === s || st.sleepMode === `${s}m`)));
      });
    }

    if (eqPop) {
      eqPop.querySelectorAll('[data-desk-fx-tab]').forEach((b) => {
        b.addEventListener('click', () => switchFxTab(b.dataset.deskFxTab));
      });
    }

    $('deskFxNormChk')?.addEventListener('change', (e) => {
      fx.init(host.audio);
      fx.resume();
      host.applyLoudnessNormalization(e.target.checked);
    });

    document.querySelectorAll('[data-desk-mood]').forEach((b) => {
      b.addEventListener('click', () => {
        fx.init(host.audio);
        fx.resume();
        fx.applyMoodPreset(b.dataset.deskMood);
        syncFxControlsUI();
      });
    });

    $('deskFxRateRange')?.addEventListener('input', (e) => {
      fx.init(host.audio);
      fx.resume();
      fx.setSpeedPitch(Number(e.target.value), $('deskFxPitchChk')?.checked !== false);
      syncFxControlsUI();
    });
    $('deskFxPitchChk')?.addEventListener('change', (e) => {
      fx.init(host.audio);
      fx.resume();
      fx.setSpeedPitch(fx.getState().rate, e.target.checked);
      syncFxControlsUI();
    });
    $('deskFxReverbRange')?.addEventListener('input', (e) => {
      fx.init(host.audio);
      fx.resume();
      fx.setReverb(Number(e.target.value));
      syncFxControlsUI();
    });
    $('deskFxCrossfadeRange')?.addEventListener('input', (e) => {
      host.setCrossfadeSeconds(Number(e.target.value));
      syncFxControlsUI();
    });
    document.querySelectorAll('[data-desk-sleep]').forEach((b) => {
      b.addEventListener('click', () => {
        host.setSleepTimer(b.dataset.deskSleep);
        syncFxControlsUI();
      });
    });

    $('sleepTimerBtn')?.addEventListener('click', (e) => {
      e.stopPropagation();
      const eqBtn = $('equalizerBtn');
      if (!eqPop?.classList.contains('open')) eqBtn?.click();
      switchFxTab('sleep');
    });

    syncFxControlsUI();

    /* ---- 2. CANLI SES GÖRSELLEŞTİRİCİ ---- */
    const visCanvas = $('lyricsVisualizerCanvas');
    if (visCanvas) {
      fx.attachVisualizer(visCanvas, { bars: 32 });
    }
    const visToggle = $('settingVisualizerEnabled');
    if (visToggle) {
      visToggle.checked = fx.getState().visualizerEnabled;
      visToggle.addEventListener('change', () => fx.setVisualizerEnabled(visToggle.checked));
    }

    $('openLyricsBtn')?.addEventListener('click', () => {
      setTimeout(() => fx.startVisualizerLoop(), 120);
    });

    host.audio.addEventListener('play', () => {
      fx.init(host.audio);
      fx.resume();
      fx.startVisualizerLoop();
      rt.notifyLocalPlaybackChanged();
    });
    host.audio.addEventListener('pause', () => rt.notifyLocalPlaybackChanged());
    host.audio.addEventListener('seeked', () => rt.notifyLocalPlaybackChanged());

    /* ---- 3. ISI HARİTASI, SERİ VE WRAPPED KARTI ---- */
    function refreshHeatmap() {
      const box = $('desktopHeatmapBox');
      if (!box) return;
      cards.renderHeatmapWidget(box, host.getStats(), {
        onGoalChange: (m) => {
          const st = host.getStats();
          if (st && typeof st === 'object') {
            st.__meta = { dailyGoalMinutes: m };
            host.saveStats();
            refreshHeatmap();
          }
        },
      });
    }
    refreshHeatmap();

    $('downloadWrappedCardBtn')?.addEventListener('click', async () => {
      try {
        const user = host.getCurrentUser();
        const username = user?.user_metadata?.username || user?.email?.split('@')[0] || '';
        const url = await cards.generateWrappedCardDataUrl({
          stats: host.getStats(),
          username,
          coverRgb: host.getCoverRgb(),
          apiBase: host.API_BASE.replace(/\/api$/, ''),
        });
        cards.shareOrDownloadCard(url, `sunify-ozet-${Date.now()}.png`, 'Sunify Dinleme Özeti');
        host.showToast('İndirildi', 'Dinleme özeti PNG kartı kaydedildi.');
      } catch {
        host.showToast('Hata', 'Özet kartı oluşturulamadı.', true);
      }
    });

    /* ---- 4. ŞARKI SÖZÜ ÇEVİRİSİ & SÖZ KARTI ---- */
    let translatedActive = false;
    let translationCacheLines = [];
    let cardMode = false;
    let selectedIndices = [];

    function extractPureLineText(el) {
      const clone = el.cloneNode(true);
      clone.querySelectorAll('.sfx-lyric-tr').forEach((n) => n.remove());
      return String(clone.textContent || '').replace(/\s+/g, ' ').trim();
    }

    function updateCardBar() {
      const box = $('lyricsLinesContainer');
      const bar = $('lyricsCardActionBar');
      const countEl = $('lyricsCardSelectedCount');
      const btn = $('lyricsCardModeBtn');
      box?.classList.toggle('sfx-lyrics-selecting', cardMode);
      btn?.classList.toggle('active', cardMode);
      if (bar) bar.hidden = !cardMode;
      if (countEl) countEl.textContent = `1–8 satır seç (${selectedIndices.length}/8)`;
    }

    function renderTranslationsOnDom() {
      const box = $('lyricsLinesContainer');
      if (!box) return;
      box.querySelectorAll('.sfx-lyric-tr').forEach((n) => n.remove());
      if (!translatedActive || !translationCacheLines.length) return;
      box.querySelectorAll('.lyric-line').forEach((el, idx) => {
        const tr = String(translationCacheLines[idx] || '').trim();
        if (!tr) return;
        const span = document.createElement('span');
        span.className = 'sfx-lyric-tr';
        span.textContent = tr;
        el.appendChild(span);
      });
    }

    $('lyricsTranslateBtn')?.addEventListener('click', async () => {
      const box = $('lyricsLinesContainer');
      const btn = $('lyricsTranslateBtn');
      if (!box) return;
      if (translatedActive) {
        translatedActive = false;
        btn?.classList.remove('active');
        renderTranslationsOnDom();
        return;
      }
      const lineEls = Array.from(box.querySelectorAll('.lyric-line'));
      if (!lineEls.length) return host.showToast('Bilgi', 'Çevrilecek şarkı sözü bulunamadı.');
      const lines = lineEls.map(extractPureLineText);
      if (translationCacheLines.length === lines.length) {
        translatedActive = true;
        btn?.classList.add('active');
        renderTranslationsOnDom();
        return;
      }
      const labelSpan = btn?.querySelector('span');
      if (labelSpan) labelSpan.textContent = 'Çevriliyor…';
      try {
        const res = await fetch(`${host.API_BASE}/translate-lyrics`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ lines, targetLang: 'tr' }),
        });
        const data = await res.json();
        translationCacheLines = Array.isArray(data.translations) ? data.translations : [];
        translatedActive = true;
        btn?.classList.add('active');
        renderTranslationsOnDom();
      } catch {
        host.showToast('Çeviri alınamadı', 'Şarkı sözleri çevrilemedi.', true);
      } finally {
        if (labelSpan) labelSpan.textContent = 'Çevir';
      }
    });

    $('lyricsCardModeBtn')?.addEventListener('click', () => {
      cardMode = !cardMode;
      selectedIndices = [];
      $('lyricsLinesContainer')?.querySelectorAll('.sfx-lyric-selected').forEach((n) => n.classList.remove('sfx-lyric-selected'));
      updateCardBar();
    });

    $('lyricsCardCancelBtn')?.addEventListener('click', () => {
      cardMode = false;
      selectedIndices = [];
      $('lyricsLinesContainer')?.querySelectorAll('.sfx-lyric-selected').forEach((n) => n.classList.remove('sfx-lyric-selected'));
      updateCardBar();
    });

    $('lyricsLinesContainer')?.addEventListener('click', (e) => {
      if (!cardMode) return;
      const lineEl = e.target.closest('.lyric-line');
      if (!lineEl) return;
      e.preventDefault();
      e.stopPropagation();
      const all = Array.from($('lyricsLinesContainer')?.querySelectorAll('.lyric-line') || []);
      const idx = all.indexOf(lineEl);
      if (idx < 0) return;
      const pos = selectedIndices.indexOf(idx);
      if (pos >= 0) {
        selectedIndices.splice(pos, 1);
        lineEl.classList.remove('sfx-lyric-selected');
      } else {
        if (selectedIndices.length >= 8) {
          host.showToast('Sınır', 'Kart için en fazla 8 satır seçebilirsin.');
          return;
        }
        selectedIndices.push(idx);
        selectedIndices.sort((a, b) => a - b);
        lineEl.classList.add('sfx-lyric-selected');
      }
      updateCardBar();
    }, true);

    $('lyricsCardDownloadBtn')?.addEventListener('click', async () => {
      if (!selectedIndices.length) return host.showToast('Bilgi', 'En az 1 söz satırı seç.');
      const all = Array.from($('lyricsLinesContainer')?.querySelectorAll('.lyric-line') || []);
      const lines = [];
      const translations = [];
      selectedIndices.forEach((idx) => {
        const el = all[idx];
        if (!el) return;
        const txt = extractPureLineText(el);
        if (txt) {
          lines.push(txt);
          translations.push(translatedActive ? String(translationCacheLines[idx] || '') : '');
        }
      });
      if (!lines.length) return;
      try {
        const st = host.getState();
        const url = await cards.generateLyricCardDataUrl({
          track: st.track,
          lines,
          translations,
          coverRgb: host.getCoverRgb(),
          apiBase: host.API_BASE.replace(/\/api$/, ''),
        });
        cards.shareOrDownloadCard(url, `sunify-soz-karti-${Date.now()}.png`, 'Sunify Söz Kartı');
        host.showToast('Hazır', 'Şarkı sözü kartı indirildi.');
      } catch {
        host.showToast('Hata', 'Söz kartı oluşturulamadı.', true);
      }
      cardMode = false;
      selectedIndices = [];
      all.forEach((n) => n.classList.remove('sfx-lyric-selected'));
      updateCardBar();
    });

    /* ---- 5. SUNIFY CONNECT & JAM ODASI ---- */
    let cjTab = 'connect';
    const cjModal = $('connectJamModal');
    const cjBody = $('connectJamModalBody');

    function escapeHtml(s) {
      return String(s || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
    }

    function ensureConnectRunning() {
      const user = host.getCurrentUser();
      if (user) {
        rt.startConnect(user, host);
      } else {
        rt.stopConnect();
      }
    }

    function updateConnectBtnBadge() {
      const btn = $('connectJamBtn');
      if (!btn) return;
      const active = Boolean(rt.getRemoteDevices().length || rt.getJamRoom());
      btn.classList.toggle('sfx-connect-active', active);
    }

    function renderConnectJamModal() {
      if (!cjBody) return;
      const devices = rt.getRemoteDevices();
      const jam = rt.getJamRoom();
      const user = host.getCurrentUser();
      const displayName = user?.user_metadata?.username || user?.email?.split('@')[0] || 'Misafir';
      const curState = host.getState();

      cjBody.innerHTML = `
        <div class="sfx-tabs">
          <button type="button" class="sfx-tab-btn ${cjTab === 'connect' ? 'active' : ''}" data-dcj-tab="connect">Cihazlar (${devices.length})</button>
          <button type="button" class="sfx-tab-btn ${cjTab === 'jam' ? 'active' : ''}" data-dcj-tab="jam">Jam Odası</button>
        </div>
        ${cjTab === 'connect' ? `
          <div style="font-size:12px;opacity:0.78;">Bu cihaz: <strong>${escapeHtml(rt.getDeviceName())}</strong>${user ? '' : ' (Cihazlar arası kontrol için hesabınla giriş yap)'}</div>
          ${!devices.length ? '<div style="padding:18px;text-align:center;opacity:0.75;border-radius:14px;background:rgba(255,255,255,0.05);">Aynı hesapla açık başka Sunify cihazı bekleniyor (örn. Android uygulaman).</div>' : devices.map((d) => `
            <div class="sfx-device-card">
              <div class="sfx-device-top">
                <div class="sfx-device-title"><span class="sfx-live-dot"></span><i class="fa-solid ${d.platform === 'pc' ? 'fa-desktop' : 'fa-mobile-screen'}"></i> ${escapeHtml(d.deviceName || 'Sunify Cihazı')}</div>
                <span style="font-size:11px;opacity:0.74;">${d.isPlaying ? 'Çalıyor' : 'Duraklatıldı'}</span>
              </div>
              <div class="sfx-device-sub">${escapeHtml(d.track?.title ? `${d.track.title} · ${d.track.artist || ''}` : 'Şu an parça seçili değil')}</div>
              <div class="sfx-device-actions">
                <button type="button" class="tool-btn" data-drc-cmd="prev" data-drc-id="${escapeHtml(d.deviceId)}"><i class="fa-solid fa-backward-step"></i></button>
                <button type="button" class="tool-btn" data-drc-cmd="toggle" data-drc-id="${escapeHtml(d.deviceId)}"><i class="fa-solid ${d.isPlaying ? 'fa-pause' : 'fa-play'}"></i></button>
                <button type="button" class="tool-btn" data-drc-cmd="next" data-drc-id="${escapeHtml(d.deviceId)}"><i class="fa-solid fa-forward-step"></i></button>
                <button type="button" class="tool-btn" data-drc-here="${escapeHtml(d.deviceId)}">PC'ye Aktar</button>
                <button type="button" class="tool-btn" data-drc-to="${escapeHtml(d.deviceId)}">Cihaza Aktar</button>
              </div>
            </div>`).join('')}
        ` : `
          ${jam ? `
            <div class="sfx-jam-code">${escapeHtml(jam.code)}</div>
            <div style="font-size:13px;text-align:center;opacity:0.84;">${jam.isHost ? 'Ev sahibi sensin' : `Ev sahibi: ${escapeHtml(jam.hostName)}`} · ${(jam.members || []).length} katılımcı</div>
            <div style="display:flex;gap:8px;">
              <button type="button" class="tool-btn" id="dJamCopyBtn" style="flex:1;justify-content:center;"><i class="fa-solid fa-copy"></i> Kodu Kopyala</button>
              <button type="button" class="tool-btn" id="dJamLeaveBtn" style="flex:1;justify-content:center;color:#ff8ea1;"><i class="fa-solid fa-right-from-bracket"></i> Odadan Çık</button>
            </div>
            ${curState.track ? '<button type="button" class="btn-primary" id="dJamAddCurBtn" style="width:100%;">Çalan Şarkıyı Jam Sırasına Ekle</button>' : ''}
            <div style="font-size:12px;opacity:0.8;">Katılımcılar: ${(jam.members || []).map((m) => escapeHtml(m.name)).join(', ')}</div>
          ` : `
            <button type="button" class="btn-primary" id="dJamCreateBtn" style="width:100%;">Yeni Jam Odası Başlat</button>
            <div style="display:flex;gap:8px;margin-top:6px;">
              <div class="modal-input-wrap" style="flex:1;"><input type="text" id="dJamJoinInput" placeholder="Oda kodu (örn. SNF4K9)" maxlength="10" style="text-transform:uppercase;" /></div>
              <button type="button" class="tool-btn" id="dJamJoinBtn">Katıl</button>
            </div>
          `}
        `}`;

      cjBody.querySelectorAll('[data-dcj-tab]').forEach((b) => {
        b.onclick = () => {
          cjTab = b.dataset.dcjTab;
          renderConnectJamModal();
        };
      });
      cjBody.querySelectorAll('[data-drc-cmd]').forEach((b) => {
        b.onclick = () => rt.sendCommand(b.dataset.drcId, b.dataset.drcCmd);
      });
      cjBody.querySelectorAll('[data-drc-here]').forEach((b) => {
        b.onclick = () => {
          if (rt.transferHere(b.dataset.drcHere)) {
            cjModal?.classList.remove('active');
            host.showToast('Aktarıldı', 'Çalma masaüstüne alındı.');
          }
        };
      });
      cjBody.querySelectorAll('[data-drc-to]').forEach((b) => {
        b.onclick = () => {
          if (rt.transferTo(b.dataset.drcTo)) {
            host.showToast('Aktarıldı', 'Çalma diğer cihaza gönderildi.');
          } else {
            host.showToast('Bilgi', 'Önce bu cihazda bir şarkı başlatın.');
          }
        };
      });

      const cr = cjBody.querySelector('#dJamCreateBtn');
      if (cr) {
        cr.onclick = () => {
          const code = rt.createJam(displayName, host);
          if (code) host.showToast('Jam Odası', `Oda kodun: ${code}`);
          renderConnectJamModal();
        };
      }
      const jn = cjBody.querySelector('#dJamJoinBtn');
      if (jn) {
        jn.onclick = () => {
          const code = cjBody.querySelector('#dJamJoinInput')?.value.trim();
          if (!rt.joinJam(code, displayName, host)) {
            host.showToast('Hata', 'Geçerli bir oda kodu girin.', true);
            return;
          }
          host.showToast('Jam Odası', 'Odaya katılındı.');
          renderConnectJamModal();
        };
      }
      cjBody.querySelector('#dJamCopyBtn')?.addEventListener('click', () => {
        if (jam) {
          navigator.clipboard?.writeText(jam.code).catch(() => {});
          host.showToast('Kopyalandı', jam.code);
        }
      });
      cjBody.querySelector('#dJamLeaveBtn')?.addEventListener('click', () => {
        rt.leaveJam();
        renderConnectJamModal();
      });
      cjBody.querySelector('#dJamAddCurBtn')?.addEventListener('click', () => {
        if (curState.track) {
          rt.addJamTrack(curState.track);
          host.showToast('Jam Sırası', 'Şarkı ortak sıraya eklendi.');
        }
      });
    }

    $('connectJamBtn')?.addEventListener('click', () => {
      ensureConnectRunning();
      renderConnectJamModal();
      cjModal?.classList.add('active');
    });
    $('closeConnectJamModalBtn')?.addEventListener('click', () => cjModal?.classList.remove('active'));
    cjModal?.addEventListener('click', (e) => {
      if (e.target === cjModal) cjModal.classList.remove('active');
    });

    rt.onDevicesChanged(() => {
      updateConnectBtnBadge();
      if (cjModal?.classList.contains('active')) renderConnectJamModal();
    });
    rt.onJamChanged(() => {
      updateConnectBtnBadge();
      if (cjModal?.classList.contains('active')) renderConnectJamModal();
    });

    ensureConnectRunning();
    setInterval(ensureConnectRunning, 5000);

    /* ---- 6. ÇALMA LİSTESİ DÜZENLEME MODALI ---- */
    const editPlModal = $('editPlaylistModal');
    let editPlDraftCover = '';

    $('plEditMetaBtn')?.addEventListener('click', () => {
      const pl = host.getActivePlaylist();
      if (!pl) return;
      editPlDraftCover = pl.cover || '';
      $('deskEditPlNameInput').value = pl.name || '';
      $('deskEditPlDescInput').value = pl.description || '';
      $('deskEditPlCoverPrev').src = editPlDraftCover || pl.tracks?.[0]?.thumbnail || '';
      editPlModal?.classList.add('active');
    });
    $('deskEditPlCoverFile')?.addEventListener('change', async (e) => {
      const f = e.target.files && e.target.files[0];
      if (!f) return;
      try {
        editPlDraftCover = await cards.resizeImageFileToDataUrl(f, 192, 0.7);
        $('deskEditPlCoverPrev').src = editPlDraftCover;
      } catch {
        host.showToast('Hata', 'Görsel yüklenemedi.', true);
      }
    });
    $('deskEditPlCoverClear')?.addEventListener('click', () => {
      editPlDraftCover = '';
      const pl = host.getActivePlaylist();
      $('deskEditPlCoverPrev').src = pl?.tracks?.[0]?.thumbnail || '';
    });
    $('closeEditPlaylistModalBtn')?.addEventListener('click', () => editPlModal?.classList.remove('active'));
    editPlModal?.addEventListener('click', (e) => {
      if (e.target === editPlModal) editPlModal.classList.remove('active');
    });
    $('saveEditPlaylistBtn')?.addEventListener('click', () => {
      const pl = host.getActivePlaylist();
      const nextName = $('deskEditPlNameInput')?.value.trim();
      const nextDesc = $('deskEditPlDescInput')?.value.trim().slice(0, 400) || '';
      if (!pl || !nextName) return;
      if (host.updatePlaylistMeta(pl.id, { name: nextName, description: nextDesc, cover: editPlDraftCover })) {
        editPlModal?.classList.remove('active');
        host.showToast('Kaydedildi', 'Çalma listesi bilgileri güncellendi.');
      }
    });

    global.SunifyDesktopAddons = {
      refreshHeatmap,
      syncFxControlsUI,
      onTrackChanged: () => {
        translatedActive = false;
        translationCacheLines = [];
        cardMode = false;
        selectedIndices = [];
        $('lyricsTranslateBtn')?.classList.remove('active');
        updateCardBar();
      },
    };
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bootDesktopAddons);
  } else {
    bootDesktopAddons();
  }
})(window);
