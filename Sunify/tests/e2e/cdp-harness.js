'use strict';

const assert = require('node:assert/strict');
const { spawn, execFileSync } = require('node:child_process');
const fs = require('node:fs');
const net = require('node:net');
const os = require('node:os');
const path = require('node:path');

const REPO_ROOT = path.resolve(__dirname, '../..');

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.unref();
    srv.on('error', reject);
    srv.listen(0, '127.0.0.1', () => {
      const addr = srv.address();
      const port = addr && typeof addr === 'object' ? addr.port : 0;
      srv.close(() => resolve(port));
    });
  });
}

function makeSvgCover(bgColor = '#7c5cff', label = 'S') {
  const safeLabel = String(label || 'S').slice(0, 4).replace(/[<>&'"]/g, '');
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 120 120'><rect width='120' height='120' fill='${bgColor}'/><circle cx='60' cy='60' r='34' fill='rgba(255,255,255,0.18)'/><text x='60' y='69' text-anchor='middle' font-family='sans-serif' font-size='28' font-weight='700' fill='#ffffff'>${safeLabel}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

function createSilentWavBuffer(durationSec = 8, sampleRate = 8000) {
  const numChannels = 1;
  const bitsPerSample = 8;
  const numSamples = Math.max(1, Math.floor(durationSec * sampleRate));
  const dataSize = numSamples * numChannels * (bitsPerSample / 8);
  const buffer = Buffer.alloc(44 + dataSize);
  buffer.write('RIFF', 0);
  buffer.writeUInt32LE(36 + dataSize, 4);
  buffer.write('WAVE', 8);
  buffer.write('fmt ', 12);
  buffer.writeUInt32LE(16, 16); // PCM chunk size
  buffer.writeUInt16LE(1, 20); // PCM format
  buffer.writeUInt16LE(numChannels, 22);
  buffer.writeUInt32LE(sampleRate, 24);
  buffer.writeUInt32LE(sampleRate * numChannels * (bitsPerSample / 8), 28);
  buffer.writeUInt16LE(numChannels * (bitsPerSample / 8), 32);
  buffer.writeUInt16LE(bitsPerSample, 34);
  buffer.write('data', 36);
  buffer.writeUInt32LE(dataSize, 40);
  buffer.fill(128, 44); // 8-bit unsigned PCM silence midpoint
  return buffer;
}

class CDPConnection {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.ws = null;
    this.nextId = 1;
    this.pending = new Map();
    this.eventHandlers = new Map();
  }

  async connect() {
    await new Promise((resolve, reject) => {
      const ws = new WebSocket(this.wsUrl);
      this.ws = ws;
      const timer = setTimeout(() => reject(new Error(`CDP WebSocket connect timeout: ${this.wsUrl}`)), 15000);
      ws.addEventListener('open', () => {
        clearTimeout(timer);
        resolve();
      });
      ws.addEventListener('error', (err) => {
        clearTimeout(timer);
        reject(new Error(`CDP WebSocket error: ${err?.message || 'unknown'}`));
      });
      ws.addEventListener('message', (event) => {
        let msg;
        try {
          msg = JSON.parse(typeof event.data === 'string' ? event.data : Buffer.from(event.data).toString('utf8'));
        } catch {
          return;
        }
        if (msg.id) {
          const entry = this.pending.get(msg.id);
          if (!entry) return;
          this.pending.delete(msg.id);
          if (msg.error) {
            entry.reject(new Error(`CDP ${entry.method} failed (${msg.error.code}): ${msg.error.message}`));
          } else {
            entry.resolve(msg.result);
          }
        } else if (msg.method) {
          const handlers = this.eventHandlers.get(msg.method);
          if (handlers) {
            for (const fn of handlers) {
              try {
                fn(msg.params || {});
              } catch {
                // ignore listener error
              }
            }
          }
        }
      });
      ws.addEventListener('close', () => {
        for (const [, entry] of this.pending) {
          entry.reject(new Error(`CDP WebSocket closed while waiting for ${entry.method}`));
        }
        this.pending.clear();
      });
    });
  }

  on(method, fn) {
    if (!this.eventHandlers.has(method)) this.eventHandlers.set(method, new Set());
    this.eventHandlers.get(method).add(fn);
    return () => this.eventHandlers.get(method)?.delete(fn);
  }

  send(method, params = {}) {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      return Promise.reject(new Error(`CDP WebSocket not open for ${method}`));
    }
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async evaluate(expression, { awaitPromise = true, returnByValue = true } = {}) {
    const res = await this.send('Runtime.evaluate', {
      expression,
      awaitPromise,
      returnByValue,
    });
    if (res.exceptionDetails) {
      const text = res.exceptionDetails.exception?.description
        || res.exceptionDetails.text
        || 'Runtime.evaluate exception';
      throw new Error(text);
    }
    return res.result ? res.result.value : undefined;
  }

  close() {
    if (this.ws) {
      try {
        this.ws.close();
      } catch {
        // ignore
      }
      this.ws = null;
    }
  }
}

function defaultMockHandlers(state) {
  const wavBuf = createSilentWavBuffer(8, 8000);
  const sampleArtists = [
    {
      id: 'e2e_artist_1',
      name: 'Mabel Matiz',
      genre: 'Türkçe Alternatif Pop',
      bio: 'Mabel Matiz, Anadolu pop ve modern elektronik tınıları bir araya getiren üretken bir sanatçıdır. Uzun kariyeri boyunca pek çok albüm ve hit şarkı yayımlamış, sahne performansları ve özgün söz yazarlığı ile geniş bir dinleyici kitlesine ulaşmıştır.',
      image: makeSvgCover('#8b5cf6', 'MM'),
    },
    {
      id: 'e2e_artist_2',
      name: 'Duman',
      genre: 'Türkçe Rock',
      bio: 'Duman, İstanbul çıkışlı köklü rock grubudur.',
      image: makeSvgCover('#ef4444', 'DM'),
    },
  ];
  const sampleTracks = [
    {
      id: 'e2e_t1',
      title: 'Fırtınadayım',
      artist: 'Mabel Matiz',
      duration: 8,
      thumbnail: makeSvgCover('#7c5cff', 'F1'),
      isLocal: true,
    },
    {
      id: 'e2e_t2',
      title: 'Antidepresan',
      artist: 'Mabel Matiz',
      duration: 8,
      thumbnail: makeSvgCover('#10b981', 'AD'),
      isLocal: true,
    },
    {
      id: 'e2e_t3',
      title: 'Senden Daha Güzel',
      artist: 'Duman',
      duration: 8,
      thumbnail: makeSvgCover('#f59e0b', 'SD'),
      isLocal: true,
    },
    {
      id: 'e2e_t4',
      title: 'Öyle Kolaysa',
      artist: 'Mabel Matiz',
      duration: 8,
      thumbnail: makeSvgCover('#06b6d4', 'ÖK'),
      isLocal: true,
    },
    {
      id: 'e2e_t5',
      title: 'Kömür',
      artist: 'Mabel Matiz',
      duration: 8,
      thumbnail: makeSvgCover('#ec4899', 'KM'),
      isLocal: true,
    },
    {
      id: 'e2e_t6',
      title: 'Gök Nerede',
      artist: 'Mabel Matiz',
      duration: 8,
      thumbnail: makeSvgCover('#6366f1', 'GN'),
      isLocal: true,
    },
  ];

  const withAudio = (t) => ({
    ...t,
    query: t.query || `${t.artist} ${t.title}`,
    localUrl: t.localUrl || `http://127.0.0.1:${state.apiPort}/e2e-audio/${encodeURIComponent(t.id)}.wav`,
  });

  return { wavBuf, sampleArtists, sampleTracks, withAudio };
}

class SunifyHarness {
  constructor() {
    this.repoRoot = REPO_ROOT;
    this.cdpPort = 0;
    this.apiPort = 0;
    this.child = null;
    this.tmpRoot = null;
    this.cdp = null;
    this.miniCdp = null;
    this.runtimeErrors = [];
    this.localStorageBackup = null;
    this.secureAuthBackup = null;
    this.mockConfig = {
      offlineMode: false,
      lyricsMode: 'synced', // 'synced' | 'plain' | 'empty' | 'error' | 'word'
      customLyrics: null,
      customSearchResults: null,
      customArtists: null,
      customRecommendations: null,
      customTopTracks: null,
      customImportResponse: null,
      customAuthHandlers: null,
      customAdminHandler: null,
      updatesResponse: { version: '1.2.1', latestVersion: '1.2.1', upToDate: true },
      brokenImageUrls: [],
    };
    this.lastRequests = [];
  }

  makeSvgCover(bgColor, label) {
    return makeSvgCover(bgColor, label);
  }

  makeTrack(id, title, artist, duration = 8, bgColor = '#7c5cff') {
    return {
      id,
      title,
      artist,
      duration,
      thumbnail: makeSvgCover(bgColor, title.slice(0, 2).toUpperCase()),
      query: `${artist} ${title}`,
      isLocal: true,
      localUrl: `http://127.0.0.1:${this.apiPort}/e2e-audio/${encodeURIComponent(id)}.wav`,
    };
  }

  async launch({ extraArgs = [], extraEnv = {}, cleanStart = true, dismissAuthGate = true } = {}) {
    this.cdpPort = await getFreePort();
    this.tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'sunify-e2e-'));
    const tmpUserData = path.join(this.tmpRoot, 'userdata');
    const tmpCache = path.join(this.tmpRoot, 'cache');
    fs.mkdirSync(tmpUserData, { recursive: true });
    fs.mkdirSync(tmpCache, { recursive: true });

    const electronExe = path.join(this.repoRoot, 'node_modules', 'electron', 'dist', 'electron.exe');
    if (!fs.existsSync(electronExe)) {
      throw new Error(`Electron executable not found: ${electronExe}`);
    }

    const args = [
      'src/main/main.js',
      `--remote-debugging-port=${this.cdpPort}`,
      `--user-data-dir=${tmpUserData}`,
      ...(extraArgs.includes('--allow-acrylic') ? [] : ['--no-acrylic']),
      ...extraArgs.filter((a) => a !== '--allow-acrylic'),
    ];

    this.child = spawn(electronExe, args, {
      cwd: this.repoRoot,
      env: {
        ...process.env,
        SUNIFY_AUDIO_CACHE_DIR: tmpCache,
        SUNIFY_DISABLE_SUPABASE: '1',
        ...extraEnv,
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    this.childStderr = '';
    this.child.stdout?.on('data', () => {});
    this.child.stderr?.on('data', (chunk) => {
      this.childStderr += chunk.toString('utf8');
      if (this.childStderr.length > 8000) this.childStderr = this.childStderr.slice(-8000);
    });

    const target = await this._waitForTarget((t) => t.type === 'page' && String(t.url || '').includes('index.html'), 25000);
    this.apiPort = new URL(target.url).searchParams.get('apiPort');
    if (!this.apiPort) throw new Error(`Missing apiPort in Electron target URL: ${target.url}`);

    this.cdp = new CDPConnection(target.webSocketDebuggerUrl);
    await this.cdp.connect();

    await this.cdp.send('Runtime.enable');
    await this.cdp.send('Log.enable');
    await this.cdp.send('Page.enable');
    await this._attachErrorListeners();
    await this._setupFetchInterception();

    // Wait for initial DOM + renderer.js boot
    await this.waitFor(() => this.evaluate(`document.readyState === 'complete' && Boolean(window.SunifyDesktopHost)`), 15000, 'renderer.js boot');

    // CRITICAL: Snapshot real user localStorage and safeStorage auth values before touching anything!
    await this._snapshotUserState();

    if (cleanStart) {
      await this.resetToGuest({ dismissAuthGate });
    }
  }

  async _waitForTarget(predicate, timeoutMs = 15000) {
    const deadline = Date.now() + timeoutMs;
    let lastErr = '';
    while (Date.now() < deadline) {
      if (this.child && this.child.exitCode !== null) {
        throw new Error(`Electron exited prematurely (code=${this.child.exitCode}): ${this.childStderr}`);
      }
      try {
        const res = await fetch(`http://127.0.0.1:${this.cdpPort}/json/list`);
        if (res.ok) {
          const list = await res.json();
          const match = list.find(predicate);
          if (match && match.webSocketDebuggerUrl) return match;
        }
      } catch (err) {
        lastErr = err.message;
      }
      await sleep(150);
    }
    throw new Error(`Timed out waiting for CDP target (${lastErr})`);
  }

  async _attachErrorListeners() {
    this.cdp.on('Runtime.exceptionThrown', (params) => {
      const desc = params?.exceptionDetails?.exception?.description
        || params?.exceptionDetails?.text
        || JSON.stringify(params);
      this.runtimeErrors.push({ source: 'Runtime.exceptionThrown', message: desc });
    });
    this.cdp.on('Runtime.consoleAPICalled', (params) => {
      if (params?.type !== 'error') return;
      const args = (params.args || []).map((a) => a.value ?? a.description ?? '').join(' ');
      this.runtimeErrors.push({ source: 'console.error', message: args });
    });
    this.cdp.on('Log.entryAdded', (params) => {
      if (params?.entry?.level !== 'error') return;
      this.runtimeErrors.push({
        source: 'Log.entryAdded',
        message: `${params.entry.source || 'log'}: ${params.entry.text || ''}`,
      });
    });
  }

  async _snapshotUserState() {
    if (this.localStorageBackup !== null) return;
    const snap = await this.evaluate(`(() => {
      const ls = {};
      for (let i = 0; i < localStorage.length; i += 1) {
        const k = localStorage.key(i);
        ls[k] = localStorage.getItem(k);
      }
      const sec = {};
      for (const k of ['sunify_auth_session', 'sunify_saved_profiles']) {
        try {
          const v = window.sunifyAPI?.getSecureAuthValue?.(k);
          sec[k] = typeof v === 'string' ? v : null;
        } catch {
          sec[k] = null;
        }
      }
      return { ls, sec };
    })()`);
    this.localStorageBackup = snap.ls || {};
    this.secureAuthBackup = snap.sec || {};
  }

  async _restoreUserState() {
    if (!this.cdp || this.localStorageBackup === null) return;
    try {
      const payload = JSON.stringify({ ls: this.localStorageBackup, sec: this.secureAuthBackup });
      await this.evaluate(`((data) => {
        localStorage.clear();
        for (const [k, v] of Object.entries(data.ls || {})) {
          localStorage.setItem(k, v);
        }
        for (const [k, v] of Object.entries(data.sec || {})) {
          if (typeof v === 'string') window.sunifyAPI?.setSecureAuthValue?.(k, v);
          else window.sunifyAPI?.deleteSecureAuthValue?.(k);
        }
      })(${payload})`);
    } catch {
      // ignore if window already closed
    }
  }

  async _setupFetchInterception() {
    await this.cdp.send('Fetch.enable', {
      patterns: [
        { urlPattern: '*://127.0.0.1:*/api/*', requestStage: 'Request' },
        { urlPattern: '*://127.0.0.1:*/e2e-audio/*', requestStage: 'Request' },
        { urlPattern: 'https://e2e-broken.invalid/*', requestStage: 'Request' },
      ],
    });

    const defaults = defaultMockHandlers(this);
    this.cdp.on('Fetch.requestPaused', async (params) => {
      const { requestId, request } = params;
      const urlStr = request.url || '';
      try {
        if (urlStr.startsWith('https://e2e-broken.invalid/')) {
          await this.cdp.send('Fetch.failRequest', { requestId, errorReason: 'Failed' });
          return;
        }

        const parsed = new URL(urlStr);
        const p = parsed.pathname;
        this.lastRequests.push({ method: request.method, path: p, search: parsed.search });
        if (this.lastRequests.length > 200) this.lastRequests.shift();

        if (p.startsWith('/e2e-audio/')) {
          const wav = defaults.wavBuf;
          const rangeHeader = request.headers?.Range || request.headers?.range;
          if (rangeHeader && /^bytes=\d+-\d*$/.test(rangeHeader)) {
            const [sStr, eStr] = rangeHeader.replace('bytes=', '').split('-');
            const start = Number(sStr) || 0;
            const end = eStr ? Math.min(wav.length - 1, Number(eStr)) : wav.length - 1;
            const slice = wav.subarray(start, end + 1);
            await this.cdp.send('Fetch.fulfillRequest', {
              requestId,
              responseCode: 206,
              responseHeaders: [
                { name: 'Content-Type', value: 'audio/wav' },
                { name: 'Accept-Ranges', value: 'bytes' },
                { name: 'Content-Range', value: `bytes ${start}-${end}/${wav.length}` },
                { name: 'Access-Control-Allow-Origin', value: '*' },
              ],
              body: slice.toString('base64'),
            });
          } else {
            await this.cdp.send('Fetch.fulfillRequest', {
              requestId,
              responseCode: 200,
              responseHeaders: [
                { name: 'Content-Type', value: 'audio/wav' },
                { name: 'Accept-Ranges', value: 'bytes' },
                { name: 'Content-Length', value: String(wav.length) },
                { name: 'Access-Control-Allow-Origin', value: '*' },
              ],
              body: wav.toString('base64'),
            });
          }
          return;
        }

        const fulfillJson = async (status, obj) => {
          const body = Buffer.from(JSON.stringify(obj), 'utf8').toString('base64');
          await this.cdp.send('Fetch.fulfillRequest', {
            requestId,
            responseCode: status,
            responseHeaders: [
              { name: 'Content-Type', value: 'application/json; charset=utf-8' },
              { name: 'Access-Control-Allow-Origin', value: '*' },
            ],
            body,
          });
        };

        if (this.mockConfig.offlineMode && [
          '/api/lyrics',
          '/api/translate-lyrics',
          '/api/search',
          '/api/search/playlists',
          '/api/artists/search',
          '/api/recommendations',
          '/api/discover/top',
          '/api/discover/daily-top',
          '/api/daily-mix/artist-tracks',
          '/api/import-playlist',
        ].some((prefix) => p.startsWith(prefix))) {
          if (p === '/api/discover/top') {
            await fulfillJson(503, { unavailable: true, error: 'Sunucu çevrimdışı', tracks: [] });
          } else {
            await fulfillJson(503, { error: 'Ağ bağlantısı yok (E2E simülasyonu)' });
          }
          return;
        }

        if (p === '/api/lyrics') {
          const source = parsed.searchParams.get('source') || 'auto';
          if (this.mockConfig.customLyrics) {
            await fulfillJson(200, this.mockConfig.customLyrics);
            return;
          }
          if (this.mockConfig.lyricsMode === 'error') {
            await fulfillJson(500, { success: false, error: 'Söz servisi hatası' });
            return;
          }
          if (this.mockConfig.lyricsMode === 'empty') {
            await fulfillJson(200, { success: false, source: 'Sonuç yok' });
            return;
          }
          if (this.mockConfig.lyricsMode === 'plain') {
            await fulfillJson(200, {
              success: true,
              source: source === 'genius' ? 'Genius' : 'LRCLIB (Düz)',
              syncedLyrics: '',
              plainLyrics: 'Birinci satır düz sözler\nİkinci satır düz sözler\nÜçüncü satır düz sözler',
              lyricsDuration: 8,
            });
            return;
          }
          if (this.mockConfig.lyricsMode === 'word') {
            await fulfillJson(200, {
              success: true,
              source: 'LRCLIB (Senkron)',
              syncedLyrics: '[00:00.20]<00:00.20>Güneş <00:00.60>doğar <00:01.00>üstümüze\n[00:01.80]<00:01.80>Rüzgar <00:02.20>eser <00:02.60>sessizce\n[00:03.50]<00:03.50>Yollar <00:04.00>uzar <00:04.50>gider',
              plainLyrics: 'Güneş doğar üstümüze\nRüzgar eser sessizce\nYollar uzar gider',
              lyricsDuration: 8,
            });
            return;
          }
          const srcLabel = source === 'auto' ? 'LRCLIB (Senkron)' : `${source.toUpperCase()} (Senkron)`;
          await fulfillJson(200, {
            success: true,
            source: srcLabel,
            syncedLyrics: [
              '[00:00.20]Fırtınadayım ben yine bu gece',
              '[00:01.20]Yıldızlar sönük, sokaklar sessizce',
              '[00:02.40]Kalbimde yankılanır eski bir melodi',
              '[00:03.60]Zaman akar gider kimse bilmez nereye',
              '[00:04.80]Sabaha kadar sürer bu rüya belki de',
              '[00:06.00]Işıklar yanar yeniden şehrin üstünde',
            ].join('\n'),
            plainLyrics: 'Fırtınadayım ben yine bu gece\nYıldızlar sönük, sokaklar sessizce',
            lyricsDuration: 8,
          });
          return;
        }

        if (p === '/api/translate-lyrics') {
          let lines = [];
          if (request.postData) {
            try {
              lines = JSON.parse(request.postData).lines || [];
            } catch {
              lines = [];
            }
          }
          await fulfillJson(200, {
            translations: lines.map((line, i) => `Çeviri ${i + 1}: ${line}`),
          });
          return;
        }

        if (p === '/api/lyrics-sync-offset') {
          await fulfillJson(200, { onsetSec: 0.4, offsetSec: 0 });
          return;
        }

        if (p === '/api/artists/search') {
          const q = (parsed.searchParams.get('q') || '').toLocaleLowerCase('tr-TR');
          const base = this.mockConfig.customArtists || defaults.sampleArtists;
          const filtered = q ? base.filter((a) => a.name.toLocaleLowerCase('tr-TR').includes(q)) : base;
          await fulfillJson(200, { artists: filtered.length ? filtered : base.slice(0, 1) });
          return;
        }

        if (p.startsWith('/api/artists/')) {
          const id = decodeURIComponent(p.replace('/api/artists/', ''));
          const base = this.mockConfig.customArtists || defaults.sampleArtists;
          const artist = base.find((a) => a.id === id) || base[0];
          const albumId = `alb_${artist.id}_1`;
          const tracks = (artist.tracks || defaults.sampleTracks).map((t) => ({ ...defaults.withAudio(t), albumId }));
          const albums = artist.albums || [
            {
              id: albumId,
              title: `${artist.name} Seçkisi`,
              year: '2024',
              image: artist.image,
              tracks: tracks.slice(0, 3),
            },
          ];
          await fulfillJson(200, { artist, tracks, albums });
          return;
        }

        if (p === '/api/search/playlists') {
          const tracks = defaults.sampleTracks.slice(0, 3).map(defaults.withAudio);
          await fulfillJson(200, {
            playlists: [
              {
                id: 'e2e_yt_pl_1',
                title: 'Gece Yolculuğu Mix',
                author: 'Sunify Kürasyon',
                size: `${tracks.length} şarkı`,
                url: 'https://music.youtube.com/playlist?list=PL_E2E_TEST_1',
                thumbnail: makeSvgCover('#6366f1', 'GY'),
              },
            ],
          });
          return;
        }

        if (p === '/api/search') {
          const q = (parsed.searchParams.get('q') || '').toLocaleLowerCase('tr-TR');
          const pool = (this.mockConfig.customSearchResults || defaults.sampleTracks).map(defaults.withAudio);
          const matched = q
            ? pool.filter((t) => `${t.title} ${t.artist}`.toLocaleLowerCase('tr-TR').includes(q))
            : pool;
          await fulfillJson(200, { results: matched.length ? matched : pool });
          return;
        }

        if (p === '/api/recommendations' || p === '/api/daily-mix/artist-tracks') {
          const tracks = (this.mockConfig.customRecommendations || defaults.sampleTracks).map(defaults.withAudio);
          await fulfillJson(200, { tracks });
          return;
        }

        if (p === '/api/discover/top' || p === '/api/discover/daily-top') {
          const tracks = this.mockConfig.customTopTracks !== null
            ? this.mockConfig.customTopTracks.map(defaults.withAudio)
            : defaults.sampleTracks.map((t, idx) => ({ ...defaults.withAudio(t), play_count: 100 - idx * 10 }));
          await fulfillJson(200, { tracks });
          return;
        }

        if (p === '/api/import-playlist') {
          if (this.mockConfig.customImportResponse) {
            const { status = 200, body } = this.mockConfig.customImportResponse;
            await fulfillJson(status, body);
            return;
          }
          let body = {};
          try { body = JSON.parse(request.postData || '{}'); } catch {}
          if (!String(body.url || '').includes('list=')) {
            await fulfillJson(400, { error: 'Geçersiz çalma listesi bağlantısı.' });
            return;
          }
          await fulfillJson(200, {
            id: `imported_${Date.now()}`,
            name: 'İçe Aktarılan Liste',
            author: 'YouTube Music',
            thumbnail: makeSvgCover('#ec4899', 'İM'),
            tracks: defaults.sampleTracks.slice(0, 3).map(defaults.withAudio),
          });
          return;
        }

        if (p === '/api/updates/latest') {
          await fulfillJson(200, this.mockConfig.updatesResponse);
          return;
        }

        if (p === '/api/admin' && this.mockConfig.customAdminHandler) {
          let payload = {};
          try { payload = JSON.parse(request.postData || '{}'); } catch {}
          const resp = this.mockConfig.customAdminHandler(payload, request.headers || {});
          await fulfillJson(resp.status || 200, resp.body);
          return;
        }

        if (p.startsWith('/api/auth/') && this.mockConfig.customAuthHandlers?.[p]) {
          let payload = {};
          try { payload = JSON.parse(request.postData || '{}'); } catch {}
          const resp = this.mockConfig.customAuthHandlers[p](payload);
          await fulfillJson(resp.status || 200, resp.body);
          return;
        }
        if (p === '/api/auth/session' && this.mockConfig.customAuthHandlers) {
          await fulfillJson(200, { valid: true, refreshed: false });
          return;
        }

        if ([
          '/api/discord-rpc',
          '/api/discover/play',
          '/api/audio-prefetch',
          '/api/sync/recovered-stats',
          '/api/sync/push',
          '/api/sync/pull',
          '/api/extract-color',
        ].some((prefix) => p.startsWith(prefix))) {
          if (p === '/api/extract-color') {
            await fulfillJson(200, { rgb: [124, 92, 255] });
          } else {
            await fulfillJson(200, { ok: true, recovered: false });
          }
          return;
        }

        await this.cdp.send('Fetch.continueRequest', { requestId });
      } catch {
        try {
          await this.cdp.send('Fetch.continueRequest', { requestId });
        } catch {
          // ignore
        }
      }
    });
  }

  async resetToGuest({ dismissAuthGate = true, extraLocalStorage = {} } = {}) {
    await this.evaluate(`((opts) => {
      localStorage.clear();
      for (const k of ['sunify_auth_session', 'sunify_saved_profiles']) {
        try { window.sunifyAPI?.deleteSecureAuthValue?.(k); } catch {}
      }
      if (opts.dismissAuthGate) {
        localStorage.setItem('sunify_initial_auth_prompt_seen', 'true');
      }
      localStorage.setItem('sunify_account_data_quarantined_v2', 'true');
      localStorage.setItem('sunify_setting_cache_limit', '1');
      for (const [k, v] of Object.entries(opts.extraLocalStorage || {})) {
        localStorage.setItem(k, typeof v === 'string' ? v : JSON.stringify(v));
      }
    })(${JSON.stringify({ dismissAuthGate, extraLocalStorage })})`);
    await this.reloadPage();
  }

  async seedGuestState({
    playlists = null,
    liked = null,
    recent = null,
    searchHistory = null,
    analytics = null,
    extraLocalStorage = {},
    dismissAuthGate = true,
  } = {}) {
    const t1 = this.makeTrack('e2e_t1', 'Fırtınadayım', 'Mabel Matiz', 8, '#7c5cff');
    const t2 = this.makeTrack('e2e_t2', 'Antidepresan', 'Mabel Matiz', 8, '#10b981');
    const t3 = this.makeTrack('e2e_t3', 'Senden Daha Güzel', 'Duman', 8, '#f59e0b');
    const t4 = this.makeTrack('e2e_t4', 'Öyle Kolaysa', 'Mabel Matiz', 8, '#06b6d4');

    const defaultPlaylists = [
      {
        id: 'e2e_pl_1',
        type: 'playlists',
        name: 'Gece Sürüşü',
        author: 'Misafir',
        description: 'Yıldızların altında sakin elektronik ve pop seçkisi.',
        cover: makeSvgCover('#7c5cff', 'GS'),
        tracks: [t1, t2, t3, t4],
      },
      {
        id: 'e2e_pl_2',
        type: 'playlists',
        name: 'Sabah Kahvesi',
        author: 'Misafir',
        description: 'Güne yumuşak başlangıç.',
        cover: makeSvgCover('#10b981', 'SK'),
        tracks: [t3, t4],
      },
    ];

    const todayKey = new Date().toISOString().slice(0, 10);
    const defaultAnalytics = {
      'mabel matiz - fırtınadayım': {
        ...t1,
        playCount: 6,
        totalSeconds: 420,
        days: ['Pazartesi'],
        inPlaylistsCount: 1,
        lastPlayed: new Date().toISOString(),
        countVersion: 3,
      },
      'duman - senden daha güzel': {
        ...t3,
        playCount: 3,
        totalSeconds: 180,
        days: ['Salı'],
        inPlaylistsCount: 2,
        lastPlayed: new Date().toISOString(),
        countVersion: 3,
      },
      __dailyLog: { [todayKey]: 600 },
      __meta: { dailyGoalMinutes: 30 },
      __playlistMeta: {},
    };

    const seedMap = {
      sunify_initial_auth_prompt_seen: dismissAuthGate ? 'true' : 'false',
      sunify_account_data_quarantined_v2: 'true',
      sunify_setting_cache_limit: '1',
      sunify_account_guest_sunify_custom_playlists: JSON.stringify(playlists ?? defaultPlaylists),
      sunify_account_guest_sunify_liked: JSON.stringify(liked ?? [t1]),
      sunify_account_guest_sunify_recent_tracks: JSON.stringify(recent ?? [t1, t2, t3, t4]),
      sunify_account_guest_sunify_search_history: JSON.stringify(searchHistory ?? [t1, t3]),
      sunify_account_guest_sunify_track_analytics: JSON.stringify(analytics ?? defaultAnalytics),
      sunify_account_guest_sunify_listening_stats: JSON.stringify(analytics ?? defaultAnalytics),
    };

    for (const [k, v] of Object.entries(extraLocalStorage)) {
      seedMap[k] = typeof v === 'string' ? v : JSON.stringify(v);
    }

    await this.evaluate(`((entries) => {
      localStorage.clear();
      for (const k of ['sunify_auth_session', 'sunify_saved_profiles']) {
        try { window.sunifyAPI?.deleteSecureAuthValue?.(k); } catch {}
      }
      for (const [k, v] of Object.entries(entries)) {
        localStorage.setItem(k, v);
      }
    })(${JSON.stringify(seedMap)})`);

    await this.reloadPage();
    if (dismissAuthGate) {
      await this.waitFor(
        () => this.evaluate(`!document.getElementById('authFullscreenGate')?.classList.contains('active')`),
        10000,
        'auth gate dismissed after seed'
      );
    }
  }

  async reloadPage() {
    const loaded = new Promise((resolve) => {
      const off = this.cdp.on('Page.loadEventFired', () => {
        off();
        resolve();
      });
    });
    await this.cdp.send('Page.reload', { ignoreCache: false });
    await Promise.race([loaded, sleep(5000)]);
    await this.waitFor(
      () => this.evaluate(`document.readyState === 'complete' && Boolean(window.SunifyDesktopHost)`),
      15000,
      'page reload complete'
    );
    await sleep(300);
  }

  async evaluate(expression) {
    return this.cdp.evaluate(expression);
  }

  async waitFor(fn, timeoutMs = 10000, label = 'condition') {
    const deadline = Date.now() + timeoutMs;
    let lastError = null;
    while (Date.now() < deadline) {
      try {
        const res = await fn();
        if (res) return res;
      } catch (err) {
        lastError = err;
      }
      await sleep(80);
    }
    throw new Error(`Timed out waiting for ${label}${lastError ? ` (${lastError.message})` : ''}`);
  }

  async setViewport(width, height) {
    await this.cdp.send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await this.evaluate(`window.resizeTo(${width}, ${height})`);
    await sleep(220);
  }

  async clearViewportOverride() {
    try {
      await this.cdp.send('Emulation.clearDeviceMetricsOverride');
    } catch {
      // ignore
    }
  }

  async captureScreenshot(filePath) {
    await sleep(160);
    const res = await this.cdp.send('Page.captureScreenshot', { format: 'png' });
    const buf = Buffer.from(res.data, 'base64');
    assert.ok(buf.length > 100, `Screenshot buffer too small for ${filePath}`);
    assert.equal(buf.subarray(0, 8).toString('hex'), '89504e470d0a1a0a', `Invalid PNG signature for ${filePath}`);
    fs.mkdirSync(path.dirname(filePath), { recursive: true });
    fs.writeFileSync(filePath, buf);
    return buf;
  }

  async click(selector) {
    const ok = await this.evaluate(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return false;
      el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      el.click();
      return true;
    })()`);
    assert.ok(ok, `Element not found to click: ${selector}`);
    await sleep(100);
  }

  async clickPlaylistTool(id) {
    const result = await this.evaluate(`(() => {
      const el = document.getElementById(${JSON.stringify(id)});
      if (!el) return 'missing';
      const cs = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      if (!el.hidden && cs.display !== 'none' && cs.visibility !== 'hidden' && r.width > 0 && r.height > 0) {
        el.click();
        return 'clicked';
      }
      const moreBtn = document.getElementById('plMoreBtn');
      if (moreBtn) {
        moreBtn.click();
        return 'opened_more';
      }
      return 'hidden';
    })()`);
    if (result === 'opened_more') {
      await sleep(100);
      const retry = await this.evaluate(`(() => {
        const el = document.getElementById(${JSON.stringify(id)});
        if (!el) return false;
        el.click();
        return true;
      })()`);
      assert.ok(retry, `Playlist tool #${id} could not be clicked even after #plMoreBtn`);
    } else {
      assert.equal(result, 'clicked', `Playlist tool #${id} failed: ${result}`);
    }
    await sleep(120);
  }

  async typeValue(selector, value) {
    const ok = await this.evaluate(`((sel, val) => {
      const el = document.querySelector(sel);
      if (!el) return false;
      el.focus();
      el.value = val;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })(${JSON.stringify(selector)}, ${JSON.stringify(value)})`);
    assert.ok(ok, `Input element not found: ${selector}`);
    await sleep(80);
  }

  async dispatchKey(key, { ctrl = false, shift = false, alt = false } = {}) {
    const modifiers = (alt ? 1 : 0) | (ctrl ? 2 : 0) | (shift ? 8 : 0);
    const codeMap = {
      Escape: { code: 'Escape', keyCode: 27 },
      Enter: { code: 'Enter', keyCode: 13 },
      ' ': { code: 'Space', keyCode: 32, text: ' ' },
      ArrowRight: { code: 'ArrowRight', keyCode: 39 },
      ArrowLeft: { code: 'ArrowLeft', keyCode: 37 },
      ArrowUp: { code: 'ArrowUp', keyCode: 38 },
      ArrowDown: { code: 'ArrowDown', keyCode: 40 },
      Home: { code: 'Home', keyCode: 36 },
      End: { code: 'End', keyCode: 35 },
      '/': { code: 'Slash', keyCode: 191, text: '/' },
    };
    const info = codeMap[key] || {
      code: `Key${String(key).toUpperCase()}`,
      keyCode: String(key).toUpperCase().charCodeAt(0),
      text: ctrl ? '' : key,
    };
    await this.cdp.send('Input.dispatchKeyEvent', {
      type: 'rawKeyDown',
      key,
      code: info.code,
      windowsVirtualKeyCode: info.keyCode,
      nativeVirtualKeyCode: info.keyCode,
      modifiers,
    });
    if (info.text) {
      await this.cdp.send('Input.dispatchKeyEvent', {
        type: 'char',
        text: info.text,
        unmodifiedText: info.text,
        key,
        code: info.code,
        windowsVirtualKeyCode: info.keyCode,
        modifiers,
      });
    }
    await this.cdp.send('Input.dispatchKeyEvent', {
      type: 'keyUp',
      key,
      code: info.code,
      windowsVirtualKeyCode: info.keyCode,
      nativeVirtualKeyCode: info.keyCode,
      modifiers,
    });
    await sleep(100);
  }

  async rightClick(selector, fixedPoint = null) {
    const coords = fixedPoint || await this.evaluate(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return null;
      el.scrollIntoView({ block: 'center', inline: 'nearest' });
      const r = el.getBoundingClientRect();
      return { x: Math.round(r.left + Math.min(20, r.width / 2)), y: Math.round(r.top + r.height / 2) };
    })()`);
    assert.ok(coords, `Target missing for rightClick: ${selector}`);
    await this.cdp.send('Input.dispatchMouseEvent', {
      type: 'mousePressed',
      x: coords.x,
      y: coords.y,
      button: 'right',
      buttons: 2,
      clickCount: 1,
    });
    await this.cdp.send('Input.dispatchMouseEvent', {
      type: 'mouseReleased',
      x: coords.x,
      y: coords.y,
      button: 'right',
      buttons: 0,
      clickCount: 1,
    });
    await sleep(120);
  }

  async dragAndDrop(sourceSelector, targetSelector) {
    const ok = await this.evaluate(`((srcSel, dstSel) => {
      const src = document.querySelector(srcSel);
      const dst = document.querySelector(dstSel);
      if (!src || !dst) return false;
      const dt = new DataTransfer();
      src.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: dt }));
      dst.dispatchEvent(new DragEvent('dragenter', { bubbles: true, cancelable: true, dataTransfer: dt }));
      dst.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: dt }));
      dst.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
      src.dispatchEvent(new DragEvent('dragend', { bubbles: true, cancelable: true, dataTransfer: dt }));
      return true;
    })(${JSON.stringify(sourceSelector)}, ${JSON.stringify(targetSelector)})`);
    assert.ok(ok, `dragAndDrop failed: ${sourceSelector} -> ${targetSelector}`);
    await sleep(140);
  }

  async assertVisible(selector) {
    const info = await this.evaluate(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return { exists: false };
      const cs = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return {
        exists: true,
        hidden: el.hidden,
        display: cs.display,
        visibility: cs.visibility,
        opacity: parseFloat(cs.opacity),
        width: r.width,
        height: r.height,
      };
    })()`);
    assert.ok(info.exists, `Expected element to exist: ${selector}`);
    assert.equal(info.hidden, false, `Expected element not hidden: ${selector}`);
    assert.notEqual(info.display, 'none', `Expected display != none: ${selector}`);
    assert.notEqual(info.visibility, 'hidden', `Expected visibility != hidden: ${selector}`);
    assert.ok(info.opacity > 0, `Expected opacity > 0: ${selector}`);
    assert.ok(info.width > 0 && info.height > 0, `Expected non-zero rect for ${selector}, got ${info.width}x${info.height}`);
  }

  async assertNoHorizontalOverflow(contextLabel = 'page') {
    const metrics = await this.evaluate(`(() => {
      const doc = document.documentElement;
      const main = document.getElementById('mainScrollableArea');
      return {
        docScroll: doc.scrollWidth,
        docClient: doc.clientWidth,
        mainScroll: main ? main.scrollWidth : 0,
        mainClient: main ? main.clientWidth : 0,
      };
    })()`);
    assert.ok(
      metrics.docScroll <= metrics.docClient + 1,
      `[${contextLabel}] Horizontal overflow on documentElement: ${metrics.docScroll} > ${metrics.docClient}`
    );
    if (metrics.mainClient > 0) {
      assert.ok(
        metrics.mainScroll <= metrics.mainClient + 2,
        `[${contextLabel}] Horizontal overflow on #mainScrollableArea: ${metrics.mainScroll} > ${metrics.mainClient}`
      );
    }
  }

  async assertWithinViewport(selector) {
    const box = await this.evaluate(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
        width: r.width,
        height: r.height,
        vw: window.innerWidth,
        vh: window.innerHeight,
      };
    })()`);
    assert.ok(box && box.width > 0 && box.height > 0, `Element missing or zero-size: ${selector}`);
    assert.ok(box.left >= -1, `${selector} clipped left: ${box.left}`);
    assert.ok(box.top >= -1, `${selector} clipped top: ${box.top}`);
    assert.ok(box.right <= box.vw + 1, `${selector} overflows right: ${box.right} > ${box.vw}`);
    assert.ok(box.bottom <= box.vh + 1, `${selector} overflows bottom: ${box.bottom} > ${box.vh}`);
  }

  async assertNoSiblingOverlap(selectors) {
    const rects = await this.evaluate(`((sels) => {
      const out = [];
      for (const s of sels) {
        const el = document.querySelector(s);
        if (!el) continue;
        const cs = getComputedStyle(el);
        const r = el.getBoundingClientRect();
        if (el.hidden || cs.display === 'none' || cs.visibility === 'hidden' || r.width <= 0 || r.height <= 0) continue;
        out.push({ selector: s, left: r.left, top: r.top, right: r.right, bottom: r.bottom });
      }
      return out;
    })(${JSON.stringify(selectors)})`);

    for (let i = 0; i < rects.length; i += 1) {
      for (let j = i + 1; j < rects.length; j += 1) {
        const a = rects[i];
        const b = rects[j];
        const overlapX = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const overlapY = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        assert.ok(
          overlapX <= 1 || overlapY <= 1,
          `Sibling overlap between ${a.selector} and ${b.selector}: ${overlapX.toFixed(1)}x${overlapY.toFixed(1)}`
        );
      }
    }
  }

  async assertTextContrast(selector, minRatio = 4.5) {
    const result = await this.evaluate(`((sel) => {
      const el = document.querySelector(sel);
      if (!el) return { found: false };
      const parseRgba = (str) => {
        const m = String(str || '').match(/rgba?\\(\\s*(\\d+)\\s*,\\s*(\\d+)\\s*,\\s*(\\d+)(?:\\s*,\\s*([\\d.]+))?\\s*\\)/i);
        if (!m) return null;
        return { r: Number(m[1]), g: Number(m[2]), b: Number(m[3]), a: m[4] === undefined ? 1 : Number(m[4]) };
      };
      const blendOver = (fg, bg) => {
        const a = fg.a;
        return {
          r: fg.r * a + bg.r * (1 - a),
          g: fg.g * a + bg.g * (1 - a),
          b: fg.b * a + bg.b * (1 - a),
          a: 1,
        };
      };
      const layers = [];
      let cur = el;
      while (cur && cur.nodeType === 1) {
        const bg = parseRgba(getComputedStyle(cur).backgroundColor);
        if (bg && bg.a > 0) layers.push(bg);
        cur = cur.parentElement;
      }
      let effectiveBg = { r: 9, g: 11, b: 18, a: 1 };
      for (let i = layers.length - 1; i >= 0; i -= 1) {
        effectiveBg = blendOver(layers[i], effectiveBg);
      }
      const fgRaw = parseRgba(getComputedStyle(el).color) || { r: 255, g: 255, b: 255, a: 1 };
      const fg = blendOver(fgRaw, effectiveBg);
      const lum = (c) => {
        const ch = [c.r, c.g, c.b].map((v) => {
          const s = v / 255;
          return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
      };
      const l1 = lum(fg);
      const l2 = lum(effectiveBg);
      const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
      return { found: true, ratio, fg, effectiveBg };
    })(${JSON.stringify(selector)})`);

    assert.ok(result.found, `Element not found for contrast check: ${selector}`);
    assert.ok(
      result.ratio >= minRatio,
      `Low text contrast for ${selector}: ${result.ratio.toFixed(2)} < ${minRatio}`
    );
    return result.ratio;
  }

  async openAndAttachMiniPlayer() {
    await this.evaluate(`(() => {
      localStorage.setItem('sunify_setting_overlay_enabled', 'true');
      window.sunifyAPI?.toggleMiniPlayer?.(true);
    })()`);
    const miniTarget = await this._waitForTarget(
      (t) => t.type === 'page' && String(t.url || '').includes('mini-player.html'),
      10000
    );
    if (this.miniCdp) {
      this.miniCdp.close();
    }
    this.miniCdp = new CDPConnection(miniTarget.webSocketDebuggerUrl);
    await this.miniCdp.connect();
    await this.miniCdp.send('Runtime.enable');
    await sleep(150);
    return this.miniCdp;
  }

  async closeMiniPlayer() {
    await this.evaluate(`window.sunifyAPI?.toggleMiniPlayer?.(false)`);
    if (this.miniCdp) {
      this.miniCdp.close();
      this.miniCdp = null;
    }
    await sleep(120);
  }

  clearRuntimeErrors() {
    this.runtimeErrors = [];
  }

  assertNoRuntimeErrors(ignoreRegexes = []) {
    const remaining = this.runtimeErrors.filter((err) => !ignoreRegexes.some((rx) => rx.test(err.message)));
    assert.equal(
      remaining.length,
      0,
      `Uncaught runtime/console errors detected:\n${remaining.map((e) => `[${e.source}] ${e.message}`).join('\n')}`
    );
  }

  async close() {
    await this._restoreUserState();
    if (this.miniCdp) {
      this.miniCdp.close();
      this.miniCdp = null;
    }
    if (this.cdp) {
      this.cdp.close();
      this.cdp = null;
    }
    if (this.child && this.child.pid) {
      if (process.platform === 'win32') {
        try {
          execFileSync('taskkill', ['/PID', String(this.child.pid), '/T', '/F'], { stdio: 'ignore' });
        } catch {
          // already exited
        }
      } else {
        try {
          this.child.kill('SIGKILL');
        } catch {
          // ignore
        }
      }
      this.child = null;
    }
    await sleep(150);
    if (this.tmpRoot && fs.existsSync(this.tmpRoot)) {
      try {
        fs.rmSync(this.tmpRoot, { recursive: true, force: true });
      } catch {
        // best effort cleanup
      }
      this.tmpRoot = null;
    }
  }
}

module.exports = {
  SunifyHarness,
  sleep,
  makeSvgCover,
  createSilentWavBuffer,
  REPO_ROOT,
};
