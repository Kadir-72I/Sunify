use crate::colors::{extract_palette_from_rgba, AmbientPalette};
use crate::models::{
    ArtistProfile, ArtistRelease, AutoSyncResult, LyricsCandidate, PersistedState, Playlist,
    RemotePlaylist, SearchArtist, Track,
};
use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::RwLock;

const SUPABASE_URL: &str = "https://wkphoyochjczmqdmuazo.supabase.co";
const SUPABASE_ANON_KEY: &str = "sb_publishable_mEBku9YdyAUCUXGy96Y7UQ_erV1j-9L";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone)]
pub struct CachedStream {
    pub url: String,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub enum AudioReady {
    File(PathBuf),
    Progressive {
        stream: Arc<crate::audio::ProgressiveBuffer>,
        total_len: u64,
        hint: String,
        disk_path: PathBuf,
    },
}

#[derive(Clone)]
pub struct Backend {
    pub http: reqwest::Client,
    pub audio_http: reqwest::Client,
    pub stream_cache: Arc<RwLock<HashMap<String, CachedStream>>>,
    pub video_id_cache: Arc<RwLock<HashMap<String, String>>>,
    pub audio_file_cache: Arc<RwLock<HashMap<String, PathBuf>>>,
    pub inflight_audio: Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Notify>>>>,
    pub image_bytes_cache: Arc<RwLock<HashMap<String, Vec<u8>>>>,
    pub artist_cache: Arc<RwLock<HashMap<String, ArtistProfile>>>,
    pub lyrics_cache: Arc<RwLock<HashMap<String, Vec<LyricsCandidate>>>>,
    pub translation_cache: Arc<RwLock<HashMap<String, Vec<String>>>>,
    pub romanize_cache: Arc<RwLock<HashMap<String, Vec<String>>>>,
    pub musixmatch_token: Arc<RwLock<Option<String>>>,
    pub sponsor_cache: Arc<RwLock<HashMap<String, Vec<Value>>>>,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub img_cache_dir: PathBuf,
}

impl Backend {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(14))
            .pool_idle_timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(8)
            .build()
            .expect("HTTP client init failed");
        // Dedicated resilient client for YouTube / audio CDN streams:
        // HTTP/1.1 + no compression decoding avoids chunked/h2 response body decode errors.
        let audio_http = reqwest::Client::builder()
            .http1_only()
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(8)
            .build()
            .expect("Audio HTTP client init failed");
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("SunifyTauri");
        let cache_dir = std::env::temp_dir().join("sunify_audio_cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        let img_cache_dir = std::env::temp_dir().join("sunify_img_cache");
        let _ = std::fs::create_dir_all(&img_cache_dir);
        Self {
            http,
            audio_http,
            stream_cache: Arc::new(RwLock::new(HashMap::new())),
            video_id_cache: Arc::new(RwLock::new(HashMap::new())),
            audio_file_cache: Arc::new(RwLock::new(HashMap::new())),
            inflight_audio: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            image_bytes_cache: Arc::new(RwLock::new(HashMap::new())),
            artist_cache: Arc::new(RwLock::new(HashMap::new())),
            lyrics_cache: Arc::new(RwLock::new(HashMap::new())),
            translation_cache: Arc::new(RwLock::new(HashMap::new())),
            romanize_cache: Arc::new(RwLock::new(HashMap::new())),
            musixmatch_token: Arc::new(RwLock::new(None)),
            sponsor_cache: Arc::new(RwLock::new(HashMap::new())),
            data_dir,
            cache_dir,
            img_cache_dir,
        }
    }

    pub fn prune_img_cache(&self, max_bytes: u64) {
        let Ok(entries) = std::fs::read_dir(&self.img_cache_dir) else {
            return;
        };
        let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let mut total = 0u64;
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Ok(meta) = e.metadata() {
                    let sz = meta.len();
                    total += sz;
                    let mt = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    files.push((p, sz, mt));
                }
            }
        }
        if total <= max_bytes {
            return;
        }
        files.sort_by_key(|f| f.2);
        for (p, sz, _) in files {
            if total <= max_bytes {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                total = total.saturating_sub(sz);
            }
        }
    }

    pub async fn load_home_cache(&self) -> Option<crate::models::CachedHomeData> {
        let path = self.data_dir.join("home_cache.json");
        let raw = tokio::fs::read_to_string(path).await.ok()?;
        let data: crate::models::CachedHomeData = serde_json::from_str(&raw).ok()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now.saturating_sub(data.saved_at_unix) > 3 * 3600 {
            return None;
        }
        Some(data)
    }

    pub async fn save_home_cache(&self, mut data: crate::models::CachedHomeData) {
        let _ = tokio::fs::create_dir_all(&self.data_dir).await;
        data.saved_at_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Ok(raw) = serde_json::to_string(&data) {
            let _ = tokio::fs::write(self.data_dir.join("home_cache.json"), raw).await;
        }
    }

    pub async fn load_state(&self) -> PersistedState {
        let path = self.data_dir.join("state.json");
        let Ok(raw) = tokio::fs::read_to_string(path).await else {
            return PersistedState::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub async fn save_state(&self, state: PersistedState) -> Result<(), String> {
        tokio::fs::create_dir_all(&self.data_dir)
            .await
            .map_err(|e| format!("Klasör hatası: {e}"))?;
        let path = self.data_dir.join("state.json");
        let raw = serde_json::to_string(&state).map_err(|e| e.to_string())?;
        tokio::fs::write(path, raw)
            .await
            .map_err(|e| format!("Kaydedilemedi: {e}"))?;
        Ok(())
    }

    pub fn save_state_sync(&self, state: &PersistedState) {
        let _ = std::fs::create_dir_all(&self.data_dir);
        let path = self.data_dir.join("state.json");
        if let Ok(raw) = serde_json::to_string(state) {
            let _ = std::fs::write(path, raw);
        }
    }

    pub async fn search_tracks(&self, query: String, limit: usize) -> Result<Vec<Track>, String> {
        let q = query.trim().to_string();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let lim = limit.clamp(1, 25);
        let ytdlp = find_ytdlp();
        let out = hidden_cmd(&ytdlp)
            .args([
                "--flat-playlist",
                "--dump-json",
                "--no-warnings",
                &format!("ytsearch{lim}:{q}"),
            ])
            .output()
            .await
            .map_err(|e| format!("Arama hatası: {e}"))?;

        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut tracks = Vec::new();
        for line in stdout.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let id = v["id"].as_str().unwrap_or("").to_string();
            let title = v["title"].as_str().unwrap_or("").trim().to_string();
            if id.is_empty() || title.is_empty() {
                continue;
            }
            let mut artist = v["artist"]
                .as_str()
                .or_else(|| v["creator"].as_str())
                .or_else(|| v["uploader"].as_str())
                .or_else(|| v["channel"].as_str())
                .unwrap_or("")
                .replace(" - Topic", "")
                .replace("VEVO", "")
                .trim()
                .to_string();
            // If uploader was missing or generic, extract "Artist - Track" from title
            if artist.is_empty() || artist.eq_ignore_ascii_case("sanatçı") {
                if let Some((left, _)) = title.split_once(" - ").or_else(|| title.split_once(" – ")) {
                    let l = left.trim();
                    if !l.is_empty() && l.len() <= 48 {
                        artist = l.to_string();
                    }
                }
            }
            if artist.is_empty() {
                artist = "Sanatçı".to_string();
            }
            let duration = v["duration"].as_f64().unwrap_or(0.0);
            let thumbnail = v["thumbnails"]
                .as_array()
                .and_then(|arr| arr.last())
                .and_then(|t| t["url"].as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));

            tracks.push(Track {
                id,
                title: title.clone(),
                artist: artist.clone(),
                duration,
                thumbnail,
                query: format!("{artist} {title}").trim().to_string(),
                local_path: None,
                explicit: false,
            });
        }
        Ok(tracks)
    }

    /// Instant progressive playback starter:
    /// Returns immediately after fetching the first 256 KB chunk (~150ms) while
    /// downloading the rest of the track in 6 parallel streams and caching to disk.
    pub async fn resolve_and_stream_audio(&self, track: &Track) -> Result<AudioReady, String> {
        if let Some(lp) = &track.local_path {
            let pb = PathBuf::from(lp);
            if pb.is_file() {
                return Ok(AudioReady::File(pb));
            }
        }
        let cache_key = if !track.id.is_empty() {
            track.id.clone()
        } else {
            track.query.to_lowercase()
        };
        if let Some(cached) = self.audio_file_cache.read().await.get(&cache_key).cloned() {
            if cached.is_file() {
                return Ok(AudioReady::File(cached));
            }
        }
        let safe_key: String = cache_key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(64)
            .collect();
        let disk_path = self.cache_dir.join(format!("{safe_key}.m4a"));
        if disk_path.is_file() && is_valid_audio_file(&disk_path) {
            self.audio_file_cache
                .write()
                .await
                .insert(cache_key, disk_path.clone());
            return Ok(AudioReady::File(disk_path));
        }

        // If a background prefetch is already downloading this exact track, wait briefly for it
        let existing_notify = self.inflight_audio.lock().await.get(&cache_key).cloned();
        if let Some(n) = existing_notify {
            let _ = tokio::time::timeout(Duration::from_secs(10), n.notified()).await;
            if disk_path.is_file() && is_valid_audio_file(&disk_path) {
                self.audio_file_cache
                    .write()
                    .await
                    .insert(cache_key, disk_path.clone());
                return Ok(AudioReady::File(disk_path));
            }
        }

        // Try progressive streaming from first 256 KB
        if let Ok(stream_url) = self.resolve_ytdlp_stream(&track.id, &track.query).await {
            let first_end = 262_143usize;
            if let Ok(mut resp) = self
                .audio_http
                .get(&stream_url)
                .header("User-Agent", USER_AGENT)
                .header("Accept", "*/*")
                .header("Accept-Encoding", "identity")
                .header("Range", format!("bytes=0-{first_end}"))
                .send()
                .await
            {
                let status = resp.status().as_u16();
                let total_size: Option<usize> = resp
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.rsplit('/').next())
                    .and_then(|n| n.parse::<usize>().ok());

                let mut first_buf = Vec::with_capacity(262_144);
                while let Ok(Some(chunk)) = resp.chunk().await {
                    first_buf.extend_from_slice(&chunk);
                }

                if (status == 206 || status == 200)
                    && first_buf.len() > 2048
                    && !looks_like_html(&first_buf)
                {
                    if let Some(total) = total_size {
                        if status == 206
                            && first_buf.len() < total
                            && total > 262_144
                            && total <= 35 * 1024 * 1024
                        {
                            let hint = detect_audio_hint_from_bytes(&first_buf);
                            let prog = crate::audio::ProgressiveBuffer::new(total as u64);
                            prog.write_chunk(0, &first_buf);

                            let notify = Arc::new(tokio::sync::Notify::new());
                            self.inflight_audio
                                .lock()
                                .await
                                .insert(cache_key.clone(), notify.clone());

                            let bg_http = self.audio_http.clone();
                            let bg_url = stream_url;
                            let bg_prog = prog.clone();
                            let bg_disk = disk_path.clone();
                            let bg_tmp = self.cache_dir.join(format!("{safe_key}.part"));
                            let bg_cache = self.audio_file_cache.clone();
                            let bg_inflight = self.inflight_audio.clone();
                            let bg_key = cache_key.clone();
                            let start_base = first_buf.len();

                            tokio::spawn(async move {
                                let remaining = total - start_base;
                                let parts = 6usize.min((remaining / 262_144).max(1));
                                let part_size = remaining.div_ceil(parts);
                                let mut join_set = tokio::task::JoinSet::new();

                                for idx in 0..parts {
                                    let r_start = start_base + idx * part_size;
                                    if r_start >= total {
                                        break;
                                    }
                                    let r_end = (r_start + part_size - 1).min(total - 1);
                                    let client = bg_http.clone();
                                    let url = bg_url.clone();
                                    let p_ref = bg_prog.clone();
                                    join_set.spawn(async move {
                                        for _ in 0..2 {
                                            if let Ok(mut r) = client
                                                .get(&url)
                                                .header("User-Agent", USER_AGENT)
                                                .header("Accept", "*/*")
                                                .header("Accept-Encoding", "identity")
                                                .header("Range", format!("bytes={r_start}-{r_end}"))
                                                .send()
                                                .await
                                            {
                                                if r.status().as_u16() == 206
                                                    || r.status().as_u16() == 200
                                                {
                                                    let mut offset = r_start;
                                                    let mut ok = true;
                                                    let mut accum = Vec::with_capacity(65_536);
                                                    loop {
                                                        match r.chunk().await {
                                                            Ok(Some(c)) => {
                                                                accum.extend_from_slice(&c);
                                                                if accum.len() >= 65_536 {
                                                                    p_ref.write_chunk(offset, &accum);
                                                                    offset += accum.len();
                                                                    accum.clear();
                                                                }
                                                            }
                                                            Ok(None) => {
                                                                if !accum.is_empty() {
                                                                    p_ref.write_chunk(offset, &accum);
                                                                    offset += accum.len();
                                                                }
                                                                break;
                                                            }
                                                            Err(_) => {
                                                                ok = false;
                                                                break;
                                                            }
                                                        }
                                                    }
                                                    if ok && offset > r_start {
                                                        return Ok(());
                                                    }
                                                }
                                            }
                                        }
                                        Err(format!("Parça {idx} indirilemedi"))
                                    });
                                }

                                let mut all_ok = true;
                                while let Some(res) = join_set.join_next().await {
                                    if !matches!(res, Ok(Ok(()))) {
                                        all_ok = false;
                                    }
                                }
                                if all_ok {
                                    bg_prog.mark_finished();
                                    let full_bytes = bg_prog.snapshot_bytes();
                                    if tokio::fs::write(&bg_tmp, &full_bytes).await.is_ok() {
                                        let _ = tokio::fs::rename(&bg_tmp, &bg_disk).await;
                                        if is_valid_audio_file(&bg_disk) {
                                            bg_cache.write().await.insert(bg_key.clone(), bg_disk);
                                        }
                                    }
                                } else {
                                    bg_prog.mark_failed("Ses parçası indirilemedi".to_string());
                                }
                                bg_inflight.lock().await.remove(&bg_key);
                                notify.notify_waiters();
                            });

                            return Ok(AudioReady::Progressive {
                                stream: prog,
                                total_len: total as u64,
                                hint,
                                disk_path,
                            });
                        }
                    }

                    // Already complete (small track or 200 OK)
                    if tokio::fs::write(&tmp_path_helper(&self.cache_dir, &safe_key), &first_buf)
                        .await
                        .is_ok()
                    {
                        let _ = tokio::fs::rename(
                            tmp_path_helper(&self.cache_dir, &safe_key),
                            &disk_path,
                        )
                        .await;
                        if is_valid_audio_file(&disk_path) {
                            self.audio_file_cache
                                .write()
                                .await
                                .insert(cache_key, disk_path.clone());
                            return Ok(AudioReady::File(disk_path));
                        }
                    }
                }
            }
        }

        // Full fallback (retries + yt-dlp direct download)
        self.resolve_and_cache_audio(track).await.map(AudioReady::File)
    }

    /// Pre-warm stream URLs (2 KB JSON, zero audio bytes) for visible tracks
    pub async fn prewarm_stream_urls(&self, tracks: Vec<Track>) {
        let sem = Arc::new(tokio::sync::Semaphore::new(3));
        let mut set = tokio::task::JoinSet::new();
        for t in tracks.into_iter().take(5) {
            if t.local_path.is_some() || (t.id.is_empty() && t.query.trim().is_empty()) {
                continue;
            }
            let b = self.clone();
            let s = sem.clone();
            set.spawn(async move {
                let _permit = s.acquire().await;
                let _ = b.resolve_ytdlp_stream(&t.id, &t.query).await;
            });
        }
        while set.join_next().await.is_some() {}
    }

    pub async fn resolve_and_cache_audio(&self, track: &Track) -> Result<PathBuf, String> {
        if let Some(lp) = &track.local_path {
            let pb = PathBuf::from(lp);
            if pb.is_file() {
                return Ok(pb);
            }
        }
        let cache_key = if !track.id.is_empty() {
            track.id.clone()
        } else {
            track.query.to_lowercase()
        };

        if let Some(cached) = self.audio_file_cache.read().await.get(&cache_key).cloned() {
            if cached.is_file() {
                return Ok(cached);
            }
        }

        let safe_key: String = cache_key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(64)
            .collect();
        let disk_path = self.cache_dir.join(format!("{safe_key}.m4a"));
        if disk_path.is_file() && is_valid_audio_file(&disk_path) {
            self.audio_file_cache
                .write()
                .await
                .insert(cache_key, disk_path.clone());
            return Ok(disk_path);
        } else if disk_path.is_file() {
            // Remove corrupt/partial cached file automatically
            let _ = tokio::fs::remove_file(&disk_path).await;
        }

        let existing_notify = self.inflight_audio.lock().await.get(&cache_key).cloned();
        if let Some(n) = existing_notify {
            let _ = tokio::time::timeout(Duration::from_secs(15), n.notified()).await;
            if disk_path.is_file() && is_valid_audio_file(&disk_path) {
                self.audio_file_cache
                    .write()
                    .await
                    .insert(cache_key, disk_path.clone());
                return Ok(disk_path);
            }
        }
        let my_notify = Arc::new(tokio::sync::Notify::new());
        self.inflight_audio
            .lock()
            .await
            .insert(cache_key.clone(), my_notify.clone());

        let tmp_path = self.cache_dir.join(format!("{safe_key}.part"));
        let mut last_err = String::from("Bilinmeyen akış hatası");
        let mut force_refresh = false;

        for attempt in 0..2 {
            if force_refresh {
                self.stream_cache.write().await.remove(&cache_key);
            }
            let stream_url = match self.resolve_ytdlp_stream(&track.id, &track.query).await {
                Ok(u) => u,
                Err(e) => {
                    last_err = e;
                    force_refresh = true;
                    continue;
                }
            };

            match self.download_stream_fast(&stream_url).await {
                Ok(downloaded) if downloaded.len() > 2048 && !looks_like_html(&downloaded) => {
                    let mut f = tokio::fs::File::create(&tmp_path)
                        .await
                        .map_err(|e| format!("Önbellek dosyası açılamadı: {e}"))?;
                    f.write_all(&downloaded)
                        .await
                        .map_err(|e| format!("Önbellek yazılamadı: {e}"))?;
                    f.flush()
                        .await
                        .map_err(|e| format!("Önbellek diske yazılamadı: {e}"))?;
                    let _ = tokio::fs::rename(&tmp_path, &disk_path).await;
                    if is_valid_audio_file(&disk_path) {
                        self.audio_file_cache
                            .write()
                            .await
                            .insert(cache_key.clone(), disk_path.clone());
                        self.inflight_audio.lock().await.remove(&cache_key);
                        my_notify.notify_waiters();
                        return Ok(disk_path);
                    }
                    let _ = tokio::fs::remove_file(&disk_path).await;
                    last_err = "Bozuk ses verisi alındı".to_string();
                    force_refresh = true;
                }
                Ok(_) => {
                    last_err = "Geçersiz ses akışı alındı".to_string();
                    force_refresh = true;
                }
                Err(e) => {
                    eprintln!("[SunifyAudio] fast download attempt={} err={e}", attempt + 1);
                    last_err = e;
                    force_refresh = true;
                }
            }
        }

        // Fallback 1: yt-dlp direct download of original ID/query
        // Fallback 2: if video ID is unavailable/region-locked, search by artist+title!
        let mut targets: Vec<String> = Vec::new();
        if !track.id.is_empty() && track.id.len() == 11 {
            targets.push(format!("https://www.youtube.com/watch?v={}", track.id));
        }
        let search_fallback = if !track.query.trim().is_empty() {
            format!("ytsearch1:{}", track.query.trim())
        } else if !track.title.trim().is_empty() {
            format!("ytsearch1:{} {} audio", track.artist.trim(), track.title.trim())
        } else {
            String::new()
        };
        if !search_fallback.is_empty() && !targets.contains(&search_fallback) {
            targets.push(search_fallback);
        }

        let ytdlp = find_ytdlp();
        for target in targets {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            let _ = tokio::fs::remove_file(&disk_path).await;
            if let Ok(Ok(out)) = tokio::time::timeout(
                Duration::from_secs(24),
                hidden_cmd(&ytdlp)
                    .args([
                        "--no-playlist",
                        "--no-warnings",
                        "--no-check-certificates",
                        "--no-cache-dir",
                        "--force-overwrites",
                        "--extractor-args",
                        "youtube:player_client=android,web",
                        "-f",
                        "140/bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio",
                        "-o",
                        &disk_path.to_string_lossy(),
                        &target,
                    ])
                    .output(),
            )
            .await
            {
                if out.status.success() && is_valid_audio_file(&disk_path) {
                    self.audio_file_cache
                        .write()
                        .await
                        .insert(cache_key.clone(), disk_path.clone());
                    self.inflight_audio.lock().await.remove(&cache_key);
                    my_notify.notify_waiters();
                    return Ok(disk_path);
                }
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !stderr.is_empty() {
                    last_err = format!(
                        "yt-dlp indirme hatası: {}",
                        stderr.lines().last().unwrap_or(&stderr)
                    );
                }
            }
        }

        self.inflight_audio.lock().await.remove(&cache_key);
        my_notify.notify_waiters();
        Err(last_err)
    }

    /// Parallel multi-range downloader: fetches first 512KB to read total size,
    /// then downloads remaining chunks concurrently (up to 4 streams) to bypass YouTube throttling.
    async fn download_stream_fast(&self, stream_url: &str) -> Result<Vec<u8>, String> {
        let first_end = 524_287usize;
        let mut resp = self
            .audio_http
            .get(stream_url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "*/*")
            .header("Accept-Encoding", "identity")
            .header("Range", format!("bytes=0-{first_end}"))
            .send()
            .await
            .map_err(|e| format!("Bağlantı hatası: {e}"))?;

        let status = resp.status().as_u16();
        if status != 200 && status != 206 {
            return Err(format!("HTTP {status}"));
        }

        let total_size: Option<usize> = resp
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|n| n.parse::<usize>().ok());

        let mut first_buf = Vec::with_capacity(524_288);
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Ses verisi okunamadı: {e}"))?
        {
            first_buf.extend_from_slice(&chunk);
        }

        // If server returned full file (200) or file fits inside first chunk, we're done!
        let Some(total) = total_size else {
            return Ok(first_buf);
        };
        if status == 200 || first_buf.len() >= total || total > 35 * 1024 * 1024 {
            return Ok(first_buf);
        }

        // Split remaining bytes into up to 6 parallel range requests
        let remaining = total - first_buf.len();
        let parts = 6usize.min((remaining / 262_144).max(1));
        let part_size = remaining.div_ceil(parts);
        let mut join_set = tokio::task::JoinSet::new();
        let start_base = first_buf.len();

        for idx in 0..parts {
            let range_start = start_base + idx * part_size;
            if range_start >= total {
                break;
            }
            let range_end = (range_start + part_size - 1).min(total - 1);
            let client = self.audio_http.clone();
            let url = stream_url.to_string();
            join_set.spawn(async move {
                for _ in 0..2 {
                    let req = client
                        .get(&url)
                        .header("User-Agent", USER_AGENT)
                        .header("Accept", "*/*")
                        .header("Accept-Encoding", "identity")
                        .header("Range", format!("bytes={range_start}-{range_end}"));
                    if let Ok(mut r) = req.send().await {
                        if r.status().as_u16() == 206 || r.status().as_u16() == 200 {
                            let mut buf = Vec::with_capacity(range_end - range_start + 1);
                            let mut ok = true;
                            loop {
                                match r.chunk().await {
                                    Ok(Some(c)) => buf.extend_from_slice(&c),
                                    Ok(None) => break,
                                    Err(_) => {
                                        ok = false;
                                        break;
                                    }
                                }
                            }
                            if ok && !buf.is_empty() {
                                return Ok((idx, buf));
                            }
                        }
                    }
                }
                Err(format!("Parça {idx} indirilemedi"))
            });
        }

        let mut chunks: Vec<(usize, Vec<u8>)> = Vec::with_capacity(parts);
        while let Some(res) = join_set.join_next().await {
            let pair = res
                .map_err(|e| format!("İndirme görevi hatası: {e}"))??;
            chunks.push(pair);
        }
        chunks.sort_by_key(|(idx, _)| *idx);

        let mut full = Vec::with_capacity(total);
        full.extend_from_slice(&first_buf);
        for (_, buf) in chunks {
            full.extend_from_slice(&buf);
        }
        Ok(full)
    }

    async fn resolve_innertube_with_client(
        &self,
        video_id: &str,
        client_name: &str,
        client_version: &str,
        user_agent: &str,
    ) -> Option<String> {
        let url = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
        let body = serde_json::json!({
            "context": {
                "client": {
                    "clientName": client_name,
                    "clientVersion": client_version,
                    "hl": "en",
                    "gl": "US"
                }
            },
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true
        });
        let res = self
            .http
            .post(url)
            .header("User-Agent", user_agent)
            .json(&body)
            .timeout(Duration::from_millis(3200))
            .send()
            .await
            .ok()?;
        if !res.status().is_success() {
            return None;
        }
        let v: Value = res.json().await.ok()?;
        let formats = v["streamingData"]["adaptiveFormats"].as_array()?;
        let mut best: Option<(u64, String)> = None;
        for f in formats {
            let mime = f["mimeType"].as_str().unwrap_or("");
            if !mime.starts_with("audio/mp4") && !mime.starts_with("audio/webm") {
                continue;
            }
            let Some(u) = f["url"].as_str().filter(|s| s.starts_with("http")) else {
                continue;
            };
            let bitrate = f["bitrate"].as_u64().unwrap_or(0);
            let bonus = if mime.starts_with("audio/mp4") { 50_000 } else { 0 };
            let score = bitrate + bonus;
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, u.to_string()));
            }
        }
        best.map(|b| b.1)
    }

    async fn resolve_innertube_stream(&self, video_id: &str) -> Option<String> {
        let (ios_res, avr_res) = tokio::join!(
            self.resolve_innertube_with_client(
                video_id,
                "IOS",
                "19.29.1",
                "com.google.ios.youtube/19.29.1 (iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)",
            ),
            self.resolve_innertube_with_client(
                video_id,
                "ANDROID_VR",
                "1.56.21",
                "com.google.android.apps.youtube.vr.oculus/1.56.21 (Linux; U; Android 12L; Quest 3 Build/SQ3A.220605.009.A1)",
            ),
        );
        ios_res.or(avr_res)
    }

    pub async fn resolve_ytdlp_stream(&self, id: &str, query: &str) -> Result<String, String> {
        let cache_key = if !id.is_empty() {
            id.to_string()
        } else {
            query.to_lowercase()
        };
        {
            let guard = self.stream_cache.read().await;
            if let Some(entry) = guard.get(&cache_key) {
                if entry.expires_at > Instant::now() {
                    return Ok(entry.url.clone());
                }
            }
        }

        let target = if !id.is_empty() && id.len() == 11 {
            // Fast native InnerTube API first (~120ms, zero yt-dlp subprocess overhead)
            if let Some(fast_url) = self.resolve_innertube_stream(id).await {
                self.stream_cache.write().await.insert(
                    cache_key,
                    CachedStream {
                        url: fast_url.clone(),
                        expires_at: Instant::now() + Duration::from_secs(7200),
                    },
                );
                return Ok(fast_url);
            }
            format!("https://www.youtube.com/watch?v={id}")
        } else if !query.is_empty() {
            // Prioritize Official Audio / Topic uploads (avoids cinematic music video intros!)
            if let Some(best_vid) = self.pick_official_audio_video_id(query).await {
                if let Some(fast_url) = self.resolve_innertube_stream(&best_vid).await {
                    self.stream_cache.write().await.insert(
                        cache_key,
                        CachedStream {
                            url: fast_url.clone(),
                            expires_at: Instant::now() + Duration::from_secs(7200),
                        },
                    );
                    return Ok(fast_url);
                }
                format!("https://www.youtube.com/watch?v={best_vid}")
            } else {
                format!("ytsearch1:{query}")
            }
        } else {
            return Err("Geçersiz parça kimliği".to_string());
        };

        let ytdlp = find_ytdlp();
        // Try fast Android/iOS client first (bypasses JS n-sig throttling -> ~3x faster!)
        let attempts = [
            vec![
                "--no-playlist",
                "--no-warnings",
                "--no-check-certificates",
                "--no-cache-dir",
                "--extractor-args",
                "youtube:player_client=android,ios",
                "-f",
                "140/bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio",
                "-g",
                target.as_str(),
            ],
            vec![
                "--no-playlist",
                "--no-warnings",
                "--no-check-certificates",
                "-f",
                "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio",
                "-g",
                target.as_str(),
            ],
        ];

        let mut last_err = String::from("Ses akışı çözülemedi");
        for args in attempts {
            let out_res = tokio::time::timeout(
                Duration::from_secs(16),
                hidden_cmd(&ytdlp).args(args).output(),
            )
            .await;
            let Ok(Ok(out)) = out_res else {
                last_err = "Ses akışı zaman aşımına uğradı".to_string();
                continue;
            };
            if out.status.success() {
                let stream_url = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !stream_url.is_empty() {
                    self.stream_cache.write().await.insert(
                        cache_key,
                        CachedStream {
                            url: stream_url.clone(),
                            expires_at: Instant::now() + Duration::from_secs(60 * 90),
                        },
                    );
                    return Ok(stream_url);
                }
            } else {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if !err.is_empty() {
                    last_err = format!("Ses akışı çözülemedi: {}", err.lines().last().unwrap_or(&err));
                }
            }
        }
        Err(last_err)
    }

    /// Multi-provider concurrent lyrics aggregator:
    /// Local .lrc + LRCLIB + Kugou + NetEase (LRC/YRC) + Musixmatch + Genius + SarkiSozum + Lyrics.ovh
    pub async fn get_lyrics(&self, track: &Track) -> Vec<LyricsCandidate> {
        self.get_lyrics_with_override(track, None, None).await
    }

    pub async fn get_lyrics_with_override(
        &self,
        track: &Track,
        custom_title: Option<&str>,
        custom_artist: Option<&str>,
    ) -> Vec<LyricsCandidate> {
        let has_override = custom_title.is_some() || custom_artist.is_some();
        let eff_title = custom_title
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| track.title.trim());
        let eff_artist = custom_artist
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| track.artist.trim());

        if eff_title.is_empty() {
            return Vec::new();
        }
        let cache_key = format!(
            "{}|{}|{}",
            normalize_text(&track.title),
            normalize_text(&track.artist),
            track.duration.round() as i64
        );
        if !has_override {
            if let Some(cached) = self.lyrics_cache.read().await.get(&cache_key).cloned() {
                return cached;
            }
        }

        let (cleaned_title, primary_artist, full_artist, is_tempo_variant) =
            clean_track_metadata(eff_title, eff_artist);
        let dur = track.duration;

        let local_fut = fetch_local_lrc(&self.data_dir, track, &cleaned_title, &primary_artist);
        let lrclib_fut = fetch_lrclib(
            &self.http,
            &cleaned_title,
            &primary_artist,
            &full_artist,
            dur,
            is_tempo_variant,
        );
        let kugou_fut = fetch_kugou(
            &self.http,
            &cleaned_title,
            &primary_artist,
            dur,
            is_tempo_variant,
        );
        let netease_fut = fetch_netease(
            &self.http,
            &cleaned_title,
            &primary_artist,
            dur,
            is_tempo_variant,
        );
        let mxm_fut = fetch_musixmatch(
            &self.http,
            &self.musixmatch_token,
            &cleaned_title,
            &primary_artist,
            dur,
        );
        let yt_cap_fut = fetch_youtube_captions(&self.http, &track.id, dur);
        let lp_fut = fetch_lyricsplus(&self.http, &cleaned_title, &primary_artist, dur);
        let genius_fut = fetch_genius(&self.http, &cleaned_title, &primary_artist, &full_artist);
        let tr_fut = fetch_sarkisozum(&self.http, &cleaned_title, &primary_artist);
        let ovh_fut = fetch_lyrics_ovh(&self.http, &cleaned_title, &primary_artist);

        let (
            local_res,
            lrclib_res,
            kugou_res,
            netease_res,
            mxm_res,
            yt_cap_res,
            lp_res,
            genius_res,
            tr_res,
            ovh_res,
        ) = tokio::join!(
            local_fut,
            lrclib_fut,
            kugou_fut,
            netease_fut,
            mxm_fut,
            yt_cap_fut,
            lp_fut,
            genius_fut,
            tr_fut,
            ovh_fut
        );

        let mut all: Vec<LyricsCandidate> = Vec::new();
        if let Some(c) = local_res {
            all.push(c);
        }
        all.extend(lrclib_res);
        if let Some(c) = kugou_res {
            all.push(c);
        }
        if let Some(c) = netease_res {
            all.push(c);
        }
        if let Some(c) = mxm_res {
            all.push(c);
        }
        if let Some(c) = yt_cap_res {
            all.push(c);
        }
        if let Some(c) = lp_res {
            all.push(c);
        }
        if let Some(c) = genius_res {
            all.push(c);
        }
        if let Some(c) = tr_res {
            all.push(c);
        }
        if let Some(c) = ovh_res {
            all.push(c);
        }

        // Smart 2-Stage Retry: if pass 1 found zero synced lyrics, retry with ASCII-folded bare title/artist
        if !all.iter().any(|c| !c.synced_lyrics.trim().is_empty()) {
            let bare_title = fold_turkish_ascii(&strip_feat_and_brackets(&cleaned_title));
            let bare_artist = fold_turkish_ascii(&strip_feat_and_brackets(&primary_artist));
            if !bare_title.is_empty()
                && (bare_title != cleaned_title || bare_artist != primary_artist)
            {
                let (lrc2, kugou2, ne2) = tokio::join!(
                    fetch_lrclib(&self.http, &bare_title, &bare_artist, &bare_artist, dur, is_tempo_variant),
                    fetch_kugou(&self.http, &bare_title, &bare_artist, dur, is_tempo_variant),
                    fetch_netease(&self.http, &bare_title, &bare_artist, dur, is_tempo_variant),
                );
                all.extend(lrc2);
                if let Some(c) = kugou2 {
                    all.push(c);
                }
                if let Some(c) = ne2 {
                    all.push(c);
                }
            }
        }

        // Deduplicate, then rank by Smart Candidate Scoring
        let mut unique: Vec<LyricsCandidate> = Vec::new();
        for c in all {
            let is_synced = !c.synced_lyrics.trim().is_empty();
            if is_synced {
                if !unique
                    .iter()
                    .any(|x| !x.synced_lyrics.trim().is_empty() && x.synced_lyrics == c.synced_lyrics)
                {
                    unique.push(c);
                }
            } else if !c.plain_lyrics.trim().is_empty()
                && !unique
                    .iter()
                    .any(|x| x.synced_lyrics.trim().is_empty() && x.plain_lyrics == c.plain_lyrics)
            {
                unique.push(c);
            }
        }
        unique.sort_by(|a, b| {
            let sa = score_lyrics_candidate(a, dur, is_tempo_variant);
            let sb = score_lyrics_candidate(b, dur, is_tempo_variant);
            sb.total_cmp(&sa)
        });

        let mut guard = self.lyrics_cache.write().await;
        if guard.len() > 80 {
            guard.clear();
        }
        guard.insert(cache_key, unique.clone());
        unique
    }

    pub async fn save_local_lrc(
        &self,
        track: &Track,
        lrc_content: &str,
        offset_sec: f64,
    ) -> Result<PathBuf, String> {
        let trimmed = lrc_content.trim();
        if trimmed.is_empty() {
            return Err("Kaydedilecek söz içeriği boş.".to_string());
        }
        let lyrics_dir = self.data_dir.join("lyrics");
        tokio::fs::create_dir_all(&lyrics_dir)
            .await
            .map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;

        let (_, primary_artist, _, _) = clean_track_metadata(&track.title, &track.artist);
        let (clean_title, _, _, _) = clean_track_metadata(&track.title, &track.artist);
        let safe = |s: &str| -> String {
            s.chars()
                .map(|c| {
                    if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect::<String>()
                .trim()
                .to_string()
        };
        let fname = format!("{} - {}.lrc", safe(&primary_artist), safe(&clean_title));
        let path = lyrics_dir.join(fname);

        let body_no_offset: Vec<&str> = trimmed
            .lines()
            .filter(|l| !l.trim().to_ascii_lowercase().starts_with("[offset:"))
            .collect();
        let final_content = if offset_sec.abs() >= 0.05 {
            let ms = (offset_sec * 1000.0).round() as i64;
            format!("[offset:{ms}]\n{}", body_no_offset.join("\n"))
        } else {
            body_no_offset.join("\n")
        };

        tokio::fs::write(&path, final_content)
            .await
            .map_err(|e| format!("Dosya yazılamadı: {e}"))?;

        let cache_key = format!(
            "{}|{}|{}",
            normalize_text(&track.title),
            normalize_text(&track.artist),
            track.duration.round() as i64
        );
        self.lyrics_cache.write().await.remove(&cache_key);
        Ok(path)
    }

    /// SponsorBlock + Audio Onset + Duration Delta + Tempo Scale automatic offset detector
    #[allow(clippy::too_many_arguments)]
    pub async fn compute_auto_lyrics_offset(
        &self,
        video_id: &str,
        actual_duration: f64,
        lyrics_duration: f64,
        first_lyric_time: f64,
        last_lyric_time: f64,
        audio_onset_sec: Option<f64>,
        tempo_scale: f64,
    ) -> AutoSyncResult {
        let scale = tempo_scale.clamp(0.55, 1.65);
        let scaled_first = if first_lyric_time >= 0.0 {
            first_lyric_time * scale
        } else {
            -1.0
        };
        let scaled_last = last_lyric_time * scale;
        let scaled_lyrics_dur = lyrics_duration * scale;

        let mut intro_end = 0.0f64;
        let mut outro_sec = 0.0f64;

        if video_id.len() == 11
            && video_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            let segments = self.fetch_sponsor_segments(video_id).await;
            for seg in segments {
                let cat = seg["category"].as_str().unwrap_or("");
                let Some(range) = seg["segment"].as_array() else {
                    continue;
                };
                if range.len() < 2 {
                    continue;
                }
                let seg_start = range[0].as_f64().unwrap_or(0.0);
                let seg_end = range[1].as_f64().unwrap_or(0.0);
                let seg_len = (seg_end - seg_start).max(0.0);
                if (cat == "music_offtopic" || cat == "intro")
                    && seg_start <= 2.5
                    && (0.8..=60.0).contains(&seg_end)
                    && (actual_duration <= 0.0 || seg_end < actual_duration * 0.45)
                {
                    intro_end = intro_end.max(seg_end);
                } else if (cat == "music_offtopic" || cat == "outro")
                    && ((actual_duration > 0.0 && seg_start >= actual_duration * 0.65)
                        || seg_start > 30.0)
                {
                    outro_sec += seg_len;
                }
            }
        }

        outro_sec = round_offset(outro_sec);
        if (0.8..=25.0).contains(&intro_end) {
            let shift = round_offset(intro_end);
            return AutoSyncResult {
                offset_sec: shift,
                high_confidence: true,
                reason: format!("Video girişi algılandı (+{shift:.1}s)"),
            };
        }

        let dur_delta = if actual_duration > 15.0 && scaled_lyrics_dur > 15.0 {
            actual_duration - scaled_lyrics_dur
        } else {
            0.0
        };
        let net_delta = dur_delta - outro_sec;

        // 1) Audio onset alignment (exact silent-intro or early-start detection)
        if let Some(onset) = audio_onset_sec {
            if (0.5..=25.0).contains(&onset) && scaled_first >= 0.0 {
                // Audio starts AFTER lyric file expects (extra silence/intro in video)
                if scaled_first < onset - 0.5 && net_delta >= 0.8 && (onset - net_delta).abs() <= 4.0 {
                    let shift = round_offset(onset.clamp(0.4, 25.0));
                    return AutoSyncResult {
                        offset_sec: shift,
                        high_confidence: true,
                        reason: format!("Ses başlangıcı hizalandı (+{shift:.1}s)"),
                    };
                }
                // Audio starts BEFORE lyric file expects (trimmed intro -> lyrics are behind!)
                if net_delta <= -0.8 && scaled_first > onset + 0.8 {
                    let shift = round_offset(net_delta.max(-(scaled_first - onset)).max(-25.0));
                    if shift <= -0.4 {
                        return AutoSyncResult {
                            offset_sec: shift,
                            high_confidence: true,
                            reason: format!("Erken başlangıç hizalandı ({shift:.1}s)"),
                        };
                    }
                }
            }
        }

        if outro_sec >= 2.0 && net_delta > -1.2 && net_delta < 1.2 {
            return AutoSyncResult {
                offset_sec: 0.0,
                high_confidence: true,
                reason: "Fark şarkı sonunda (outro), sözler senkron".to_string(),
            };
        }

        // 2) Negative delta: audio is shorter than lyrics (trimmed intro -> lyrics lag behind!)
        if (-25.0..=-1.0).contains(&net_delta) {
            let runs_past_end =
                scaled_last > 0.0 && actual_duration > 15.0 && scaled_last > actual_duration - 2.0;
            if runs_past_end {
                let max_advance = if scaled_first >= 0.0 {
                    (scaled_first - 0.25).max(0.0)
                } else {
                    25.0
                };
                let shift = round_offset(net_delta.max(-max_advance).max(-25.0));
                if shift <= -0.4 {
                    return AutoSyncResult {
                        offset_sec: shift,
                        high_confidence: true,
                        reason: format!("Kısa giriş algılandı ({shift:.1}s)"),
                    };
                }
            }
        }

        AutoSyncResult {
            offset_sec: 0.0,
            high_confidence: false,
            reason: "Canlı senkron izleniyor (0.0s)".to_string(),
        }
    }

    async fn fetch_sponsor_segments(&self, video_id: &str) -> Vec<Value> {
        if let Some(cached) = self.sponsor_cache.read().await.get(video_id).cloned() {
            return cached;
        }
        let url = format!(
            "https://sponsor.ajay.app/api/skipSegments?videoID={}&categories=%5B%22music_offtopic%22%2C%22intro%22%2C%22outro%22%5D",
            urlencoding::encode(video_id)
        );
        let segs = if let Ok(res) = self
            .http
            .get(&url)
            .header("User-Agent", "Sunify/3.0")
            .timeout(Duration::from_millis(2500))
            .send()
            .await
        {
            if res.status().is_success() {
                res.json::<Vec<Value>>().await.unwrap_or_default()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        let mut guard = self.sponsor_cache.write().await;
        if guard.len() > 250 {
            guard.clear();
        }
        guard.insert(video_id.to_string(), segs.clone());
        segs
    }

    pub async fn get_local_tracks(&self) -> (Vec<Track>, Vec<Track>) {
        let mut cached = Vec::new();
        if let Some(dl) = dirs::download_dir() {
            scan_audio_dir(&dl.join("Sunify"), &mut cached, 1);
        }
        let mut device = Vec::new();
        if let Some(music) = dirs::audio_dir() {
            scan_audio_dir(&music, &mut device, 2);
        }
        (cached, device)
    }

    pub fn download_dir_path(&self) -> PathBuf {
        dirs::download_dir()
            .or_else(dirs::audio_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Sunify")
    }

    pub fn track_download_stem(track: &Track) -> String {
        format!("{} - {}", track.artist, track.title)
            .chars()
            .map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c })
            .collect()
    }

    pub fn find_downloaded_file(&self, track: &Track) -> Option<PathBuf> {
        let dir = self.download_dir_path();
        let stem = Self::track_download_stem(track);
        for ext in ["m4a", "mp3", "webm", "opus", "ogg", "flac", "wav"] {
            let p = dir.join(format!("{stem}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    pub fn delete_downloaded_track(&self, track: &Track) -> bool {
        if let Some(p) = self.find_downloaded_file(track) {
            return std::fs::remove_file(p).is_ok();
        }
        false
    }

    /// Prunes temporary audio cache: removes files older than 30 minutes and keeps
    /// total cache size under `max_bytes` (default 180 MB) so it never bloats to 1 GB!
    pub fn prune_audio_cache(&self, max_bytes: u64, max_age_secs: u64) -> usize {
        let mut entries: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let now = std::time::SystemTime::now();
        let mut removed = 0usize;

        if let Ok(rd) = std::fs::read_dir(&self.cache_dir) {
            for ent in rd.flatten() {
                let path = ent.path();
                if !path.is_file() {
                    continue;
                }
                let Ok(meta) = ent.metadata() else {
                    continue;
                };
                let mtime = meta.modified().unwrap_or(now);
                let age = now.duration_since(mtime).map(|d| d.as_secs()).unwrap_or(0);
                if age >= max_age_secs {
                    if std::fs::remove_file(&path).is_ok() {
                        removed += 1;
                    }
                } else {
                    entries.push((path, meta.len(), mtime));
                }
            }
        }

        let mut total: u64 = entries.iter().map(|e| e.1).sum();
        if total > max_bytes {
            // Sort oldest first
            entries.sort_by_key(|e| e.2);
            for (path, sz, _) in entries {
                if total <= max_bytes {
                    break;
                }
                if std::fs::remove_file(&path).is_ok() {
                    total = total.saturating_sub(sz);
                    removed += 1;
                }
            }
        }
        removed
    }

    /// Fetch crowdsourced median lyrics offset from Supabase (`get_sunify_lyrics_offset` RPC)
    pub async fn get_community_lyrics_offset(
        &self,
        track_key: &str,
        source_name: &str,
    ) -> Option<(f64, i64)> {
        let url = format!("{SUPABASE_URL}/rest/v1/rpc/get_sunify_lyrics_offset");
        let res = self
            .http
            .post(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Authorization", format!("Bearer {SUPABASE_ANON_KEY}"))
            .json(&serde_json::json!({
                "p_track_key": track_key,
                "p_source_name": source_name,
            }))
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .ok()?;
        if !res.status().is_success() {
            return None;
        }
        let rows: Vec<Value> = res.json().await.ok()?;
        let row = rows.first()?;
        let med = row["median_offset"].as_f64()?;
        let cnt = row["sample_count"].as_i64().unwrap_or(1);
        if cnt > 0 && (-45.0..=45.0).contains(&med) {
            Some(((med * 10.0).round() / 10.0, cnt))
        } else {
            None
        }
    }

    /// Submit a verified user lyrics offset vote to Supabase (`submit_sunify_lyrics_offset` RPC)
    pub async fn submit_community_lyrics_offset(
        &self,
        track_key: &str,
        source_name: &str,
        offset_sec: f64,
    ) {
        if track_key.trim().is_empty() || source_name.trim().is_empty() {
            return;
        }
        let url = format!("{SUPABASE_URL}/rest/v1/rpc/submit_sunify_lyrics_offset");
        let _ = self
            .http
            .post(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Authorization", format!("Bearer {SUPABASE_ANON_KEY}"))
            .json(&serde_json::json!({
                "p_track_key": track_key,
                "p_source_name": source_name,
                "p_offset_sec": offset_sec.clamp(-45.0, 45.0),
            }))
            .timeout(Duration::from_secs(4))
            .send()
            .await;
    }

    async fn pick_official_audio_video_id(&self, query: &str) -> Option<String> {
        let q_key = query.trim().to_lowercase();
        if let Some(cached) = self.video_id_cache.read().await.get(&q_key).cloned() {
            return Some(cached);
        }

        // Fast native InnerTube search (~130ms, zero yt-dlp subprocess!)
        let search_url = "https://www.youtube.com/youtubei/v1/search?prettyPrint=false";
        let body = serde_json::json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20241120.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            },
            "query": format!("{query} official audio")
        });
        if let Ok(res) = self
            .http
            .post(search_url)
            .header("User-Agent", USER_AGENT)
            .json(&body)
            .timeout(Duration::from_millis(3000))
            .send()
            .await
        {
            if let Ok(v) = res.json::<Value>().await {
                let mut candidates: Vec<(i32, String)> = Vec::new();
                collect_innertube_video_renderers(&v, &mut candidates);
                if let Some((_, best_id)) = candidates.into_iter().max_by_key(|x| x.0) {
                    let mut g = self.video_id_cache.write().await;
                    if g.len() > 250 {
                        g.clear();
                    }
                    g.insert(q_key, best_id.clone());
                    return Some(best_id);
                }
            }
        }

        // Fallback to yt-dlp flat-playlist search
        let ytdlp = find_ytdlp();
        let res = tokio::time::timeout(
            Duration::from_secs(6),
            hidden_cmd(&ytdlp)
                .args([
                    "--flat-playlist",
                    "--dump-json",
                    "--no-warnings",
                    &format!("ytsearch3:{query} official audio"),
                ])
                .output(),
        )
        .await
        .ok()?
        .ok()?;
        let stdout = String::from_utf8_lossy(&res.stdout);
        let mut best: Option<(i32, String)> = None;
        for line in stdout.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let id = v["id"].as_str().unwrap_or("").trim();
            if id.len() != 11 {
                continue;
            }
            let title = v["title"].as_str().unwrap_or("").to_lowercase();
            let uploader = v["uploader"]
                .as_str()
                .or_else(|| v["channel"].as_str())
                .unwrap_or("")
                .to_lowercase();
            let mut score = 0i32;
            if uploader.ends_with("- topic") {
                score += 50;
            }
            if title.contains("official audio") || title.contains("audio") {
                score += 30;
            }
            if title.contains("official video")
                || title.contains("music video")
                || title.contains("live")
            {
                score -= 40;
            }
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
                best = Some((score, id.to_string()));
            }
        }
        let picked = best.map(|b| b.1);
        if let Some(ref pid) = picked {
            self.video_id_cache.write().await.insert(q_key, pid.clone());
        }
        picked
    }

    /// Record a play event in the shared Sunify community chart (`record_sunify_play` RPC)
    pub async fn record_community_play(&self, track: &Track) {
        let title = track.title.trim();
        if title.is_empty() || track.id.starts_with("local:") {
            return;
        }
        let url = format!("{SUPABASE_URL}/rest/v1/rpc/record_sunify_play");
        let payload = serde_json::json!({
            "track_id": track.id,
            "track_title": title,
            "track_artist": track.artist.trim(),
            "track_thumbnail": track.thumbnail.trim(),
        });
        let _ = self
            .http
            .post(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Authorization", format!("Bearer {SUPABASE_ANON_KEY}"))
            .json(&payload)
            .timeout(Duration::from_secs(6))
            .send()
            .await;
    }

    /// Fetch shared Sunify community top tracks (`get_sunify_daily_top` + `get_sunify_global_top` fallback)
    pub async fn fetch_community_daily_top(&self, limit: usize) -> Vec<Track> {
        let mut out: Vec<Track> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let norm_k = |a: &str, t: &str| -> String {
            format!(
                "{}|{}",
                a.trim().to_lowercase(),
                t.trim().to_lowercase()
            )
        };

        let parse_rows = |rows: Vec<Value>, out: &mut Vec<Track>, seen: &mut HashSet<String>| {
            for r in rows {
                let title = r["title"].as_str().unwrap_or("").trim().to_string();
                if title.is_empty() {
                    continue;
                }
                let artist = r["artist"].as_str().unwrap_or("").trim().to_string();
                let key = norm_k(&artist, &title);
                if !seen.insert(key) {
                    continue;
                }
                let raw_id = r["track_id"].as_str().unwrap_or("").trim().to_string();
                let id = if raw_id.is_empty() {
                    format!("comm_{}", out.len())
                } else {
                    raw_id
                };
                let thumb = r["thumbnail"].as_str().unwrap_or("").trim().to_string();
                out.push(Track {
                    id,
                    title: title.clone(),
                    artist: if artist.is_empty() {
                        "Sanatçı".to_string()
                    } else {
                        artist.clone()
                    },
                    duration: 0.0,
                    thumbnail: thumb,
                    query: if artist.is_empty() {
                        title
                    } else {
                        format!("{artist} - {title}")
                    },
                    local_path: None,
                    explicit: false,
                });
            }
        };

        let daily_url = format!("{SUPABASE_URL}/rest/v1/rpc/get_sunify_daily_top");
        if let Ok(res) = self
            .http
            .post(&daily_url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Authorization", format!("Bearer {SUPABASE_ANON_KEY}"))
            .json(&serde_json::json!({ "result_limit": limit.min(25) }))
            .timeout(Duration::from_secs(7))
            .send()
            .await
        {
            if res.status().is_success() {
                if let Ok(rows) = res.json::<Vec<Value>>().await {
                    parse_rows(rows, &mut out, &mut seen);
                }
            }
        }

        if out.len() < 15 {
            let global_url = format!("{SUPABASE_URL}/rest/v1/rpc/get_sunify_global_top");
            if let Ok(res) = self
                .http
                .post(&global_url)
                .header("apikey", SUPABASE_ANON_KEY)
                .header("Authorization", format!("Bearer {SUPABASE_ANON_KEY}"))
                .json(&serde_json::json!({ "result_limit": 20 }))
                .timeout(Duration::from_secs(7))
                .send()
                .await
            {
                if res.status().is_success() {
                    if let Ok(rows) = res.json::<Vec<Value>>().await {
                        parse_rows(rows, &mut out, &mut seen);
                    }
                }
            }
        }
        out.truncate(limit);
        out
    }

    /// Build personalized Daily Mix 2..5 (`mix_idx` 1..=4) using YouTube Music radio & multi-artist queries
    pub async fn build_daily_mix(
        &self,
        mix_idx: usize,
        favorite_artists: Vec<String>,
        seed_video_ids: Vec<String>,
        seed_titles: Vec<String>,
        excluded_titles: HashSet<String>,
    ) -> Vec<Track> {
        let mut out: Vec<Track> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        fn norm_simple(s: &str) -> String {
            s.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        }
        fn push_clean(
            out: &mut Vec<Track>,
            seen: &mut HashSet<String>,
            excluded_titles: &HashSet<String>,
            t: Track,
            filter_excluded: bool,
        ) {
            if !is_clean_rec_track(&t.title, t.duration) {
                return;
            }
            let nt = norm_simple(&t.title);
            if nt.is_empty() || (filter_excluded && excluded_titles.contains(&nt)) {
                return;
            }
            let k = format!("{nt}|{}", norm_simple(&t.artist));
            if seen.insert(k) && out.len() < 22 {
                out.push(t);
            }
        }

        match mix_idx {
            1 => {
                let mut set = tokio::task::JoinSet::new();
                for vid in seed_video_ids.iter().filter(|v| v.len() == 11).take(2).cloned() {
                    set.spawn(async move { fetch_ytm_radio_for_seed(&vid, 14).await });
                }
                while let Some(res) = set.join_next().await {
                    if let Ok(tracks) = res {
                        for t in tracks {
                            push_clean(&mut out, &mut seen, &excluded_titles, t, true);
                        }
                    }
                }
                if out.len() < 10 {
                    for seed in seed_titles.iter().take(2) {
                        if let Ok(found) = self.search_tracks(seed.clone(), 8).await {
                            for t in found {
                                push_clean(&mut out, &mut seen, &excluded_titles, t, true);
                            }
                        }
                    }
                }
                if out.len() < 8 {
                    if let Ok(found) = self.search_tracks("Türkçe Pop Hit".to_string(), 14).await {
                        for t in found {
                            push_clean(&mut out, &mut seen, &excluded_titles, t, false);
                        }
                    }
                }
            }
            2 => {
                out = self.fetch_community_daily_top(25).await;
                if out.is_empty() {
                    if let Ok(found) = self.search_tracks("Türkçe Pop Hit 2026".to_string(), 18).await {
                        for t in found {
                            push_clean(&mut out, &mut seen, &excluded_titles, t, false);
                        }
                    }
                }
            }
            3 => {
                let artists: Vec<String> = favorite_artists
                    .into_iter()
                    .filter(|a| !a.trim().is_empty() && a != "Sanatçı")
                    .take(4)
                    .collect();
                if !artists.is_empty() {
                    let mut set = tokio::task::JoinSet::new();
                    for art in artists {
                        let b = self.clone();
                        set.spawn(async move { b.search_tracks(art, 7).await.unwrap_or_default() });
                    }
                    let mut buckets: Vec<Vec<Track>> = Vec::new();
                    while let Some(res) = set.join_next().await {
                        if let Ok(list) = res {
                            if !list.is_empty() {
                                buckets.push(list);
                            }
                        }
                    }
                    let max_len = buckets.iter().map(|b| b.len()).max().unwrap_or(0);
                    for i in 0..max_len {
                        for bucket in &buckets {
                            if let Some(t) = bucket.get(i) {
                                push_clean(&mut out, &mut seen, &excluded_titles, t.clone(), false);
                            }
                        }
                    }
                }
                if out.len() < 8 {
                    if let Ok(found) = self.search_tracks("Türkçe Pop".to_string(), 18).await {
                        for t in found {
                            push_clean(&mut out, &mut seen, &excluded_titles, t, false);
                        }
                    }
                }
            }
            _ => {
                let vids: Vec<String> = seed_video_ids
                    .iter()
                    .filter(|v| v.len() == 11)
                    .skip(if seed_video_ids.len() > 2 { 1 } else { 0 })
                    .take(2)
                    .cloned()
                    .collect();
                let mut set = tokio::task::JoinSet::new();
                for vid in vids {
                    set.spawn(async move { fetch_ytm_radio_for_seed(&vid, 16).await });
                }
                while let Some(res) = set.join_next().await {
                    if let Ok(tracks) = res {
                        for t in tracks {
                            push_clean(&mut out, &mut seen, &excluded_titles, t, true);
                        }
                    }
                }
                if out.len() < 10 {
                    for seed in seed_titles.iter().skip(1).take(2) {
                        if let Ok(found) = self.search_tracks(seed.clone(), 8).await {
                            for t in found {
                                push_clean(&mut out, &mut seen, &excluded_titles, t, true);
                            }
                        }
                    }
                }
                if out.len() < 8 {
                    if let Ok(found) = self
                        .search_tracks("Indie Alternative Discovery".to_string(), 18)
                        .await
                    {
                        for t in found {
                            push_clean(&mut out, &mut seen, &excluded_titles, t, false);
                        }
                    }
                }
            }
        }
        out
    }

    pub async fn get_smart_recommendations(
        &self,
        seed_titles: Vec<String>,
        seed_video_ids: Vec<String>,
        excluded_titles: HashSet<String>,
    ) -> (Vec<Track>, Vec<RemotePlaylist>) {
        let is_clean_rec = |title: &str, dur: f64| is_clean_rec_track(title, dur);

        // --- PART 1: Song-based Recommended Songs via YouTube Music RD{video_id} ML Radio ---
        let mut active_vids: Vec<String> = seed_video_ids
            .into_iter()
            .filter(|v| v.len() == 11)
            .take(3)
            .collect();

        // If user mostly has Spotify-imported tracks (no YT ID yet), resolve up to 2 top song titles to YT IDs
        if active_vids.len() < 2 {
            for t in seed_titles.iter().take(3) {
                if active_vids.len() >= 2 {
                    break;
                }
                if let Ok(found) = self.search_tracks(t.clone(), 1).await {
                    if let Some(first) = found.first() {
                        if first.id.len() == 11 && !active_vids.contains(&first.id) {
                            active_vids.push(first.id.clone());
                        }
                    }
                }
            }
        }

        let mut rec_tracks: Vec<Track> = Vec::new();
        let mut seen_base_titles: HashSet<String> = excluded_titles.clone();
        let mut per_artist_count: HashMap<String, usize> = HashMap::new();

        let mut rd_set = tokio::task::JoinSet::new();
        for vid in active_vids.into_iter().take(3) {
            rd_set.spawn(async move {
                let ytdlp = find_ytdlp();
                let rd_url = format!("https://music.youtube.com/watch?v={vid}&list=RD{vid}");
                let mut out = Vec::new();
                if let Ok(Ok(res)) = tokio::time::timeout(
                    Duration::from_secs(9),
                    hidden_cmd(&ytdlp)
                        .args([
                            "--flat-playlist",
                            "--dump-json",
                            "--no-warnings",
                            "--playlist-end",
                            "14",
                            &rd_url,
                        ])
                        .output(),
                )
                .await
                {
                    let stdout = String::from_utf8_lossy(&res.stdout);
                    for line in stdout.lines().skip(1) {
                        let Ok(v) = serde_json::from_str::<Value>(line) else {
                            continue;
                        };
                        let id = v["id"].as_str().unwrap_or("").to_string();
                        let title = v["title"].as_str().unwrap_or("").trim().to_string();
                        let dur = v["duration"].as_f64().unwrap_or(0.0);
                        if id.is_empty() || title.is_empty() {
                            continue;
                        }
                        let mut artist = v["artist"]
                            .as_str()
                            .or_else(|| v["uploader"].as_str())
                            .or_else(|| v["channel"].as_str())
                            .unwrap_or("")
                            .replace(" - Topic", "")
                            .replace("VEVO", "")
                            .trim()
                            .to_string();
                        if artist.is_empty() {
                            if let Some((l, _)) = title.split_once(" - ") {
                                artist = l.trim().to_string();
                            }
                        }
                        if artist.is_empty() {
                            continue;
                        }
                        let thumb = v["thumbnails"]
                            .as_array()
                            .and_then(|a| a.last())
                            .and_then(|t| t["url"].as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
                        out.push(Track {
                            id,
                            title: title.clone(),
                            artist: artist.clone(),
                            duration: dur,
                            thumbnail: thumb,
                            query: format!("{artist} {title}"),
                            local_path: None,
                            explicit: false,
                        });
                    }
                }
                out
            });
        }

        while let Some(Ok(batch)) = rd_set.join_next().await {
            for t in batch {
                if rec_tracks.len() >= 10 {
                    break;
                }
                if !is_clean_rec(&t.title, t.duration) {
                    continue;
                }
                let (clean_t, _, _, is_tv) = clean_track_metadata(&t.title, &t.artist);
                if is_tv {
                    continue;
                }
                let base_key = normalize_text(&clean_t);
                if base_key.is_empty() || !seen_base_titles.insert(base_key) {
                    continue;
                }
                let ak = normalize_text(&t.artist);
                let cnt = per_artist_count.entry(ak).or_insert(0);
                if *cnt >= 2 {
                    continue;
                }
                *cnt += 1;
                rec_tracks.push(t);
            }
        }

        // --- PART 2: Song-Title-Based + Content-Verified Recommended Playlists ---
        let bad_pl_words = [
            "quilt", "edit", "edits", "vlog", "tutorial", "podcast", "reaction", "gameplay",
            "funny", "meme", "tiktok", "shorts", "like the artist",
        ];

        // Clean & deduplicate up to 5 distinct song titles as playlist search queries
        let mut song_queries: Vec<String> = Vec::new();
        for raw_t in &seed_titles {
            let (ct, _, _, _) = clean_track_metadata(raw_t, "");
            let trimmed = ct.trim().to_string();
            if trimmed.len() >= 3
                && !song_queries
                    .iter()
                    .any(|x| normalize_text(x) == normalize_text(&trimmed))
            {
                song_queries.push(trimmed);
                if song_queries.len() >= 5 {
                    break;
                }
            }
        }
        if song_queries.is_empty() {
            song_queries.push("Midnight Vibes".to_string());
            song_queries.push("Chill Hits".to_string());
        }

        let mut pl_search_set = tokio::task::JoinSet::new();
        for sq in song_queries {
            let http = self.http.clone();
            pl_search_set.spawn(async move {
                let dz_url = format!(
                    "https://api.deezer.com/search/playlist?q={}&limit=6",
                    urlencoding::encode(&sq)
                );
                let mut found = Vec::new();
                if let Ok(res) = http
                    .get(&dz_url)
                    .header("User-Agent", USER_AGENT)
                    .timeout(Duration::from_secs(4))
                    .send()
                    .await
                {
                    if let Ok(v) = res.json::<Value>().await {
                        if let Some(arr) = v["data"].as_array() {
                            for p in arr {
                                let Some(pid) = p["id"].as_u64() else {
                                    continue;
                                };
                                let title = p["title"].as_str().unwrap_or("").trim().to_string();
                                let count = p["nb_tracks"].as_u64().unwrap_or(0) as usize;
                                if title.is_empty() || count < 8 {
                                    continue;
                                }
                                let author = p["user"]["name"]
                                    .as_str()
                                    .unwrap_or("Sunify Seçkisi")
                                    .to_string();
                                let cover = p["picture_big"]
                                    .as_str()
                                    .or_else(|| p["picture_medium"].as_str())
                                    .unwrap_or("")
                                    .to_string();
                                found.push(RemotePlaylist {
                                    id: format!("dz_pl_{pid}"),
                                    title,
                                    author,
                                    cover,
                                    source: "Spotify / Deezer".to_string(),
                                    url: format!(
                                        "https://api.deezer.com/playlist/{pid}/tracks?limit=30"
                                    ),
                                    track_count: count,
                                });
                            }
                        }
                    }
                }
                found
            });
        }

        // Collect diverse candidates (max 2 per song query, strict title deduplication < 0.70!)
        let mut candidates: Vec<RemotePlaylist> = Vec::new();
        let mut seen_pl_ids: HashSet<String> = HashSet::new();
        while let Some(Ok(batch)) = pl_search_set.join_next().await {
            let mut taken_from_song = 0usize;
            for p in batch {
                if taken_from_song >= 2 || candidates.len() >= 12 {
                    break;
                }
                let tl = p.title.to_lowercase();
                if bad_pl_words.iter().any(|w| tl.contains(w)) {
                    continue;
                }
                if !seen_pl_ids.insert(p.id.clone()) {
                    continue;
                }
                // Reject duplicate/near-duplicate playlist titles (e.g. "Kobz", "kobz", "KOBZ")
                let dup_title = candidates
                    .iter()
                    .any(|existing| title_similarity(&existing.title, &p.title) >= 0.70);
                if dup_title {
                    continue;
                }
                candidates.push(p);
                taken_from_song += 1;
            }
        }

        // Content-verify each candidate playlist: check how many of user's known songs are inside!
        let known_norm: Arc<HashSet<String>> = Arc::new(excluded_titles);
        let mut verify_set = tokio::task::JoinSet::new();
        for pl in candidates {
            let http = self.http.clone();
            let known = Arc::clone(&known_norm);
            verify_set.spawn(async move {
                let mut overlap = 0usize;
                if let Ok(res) = http
                    .get(&pl.url)
                    .header("User-Agent", USER_AGENT)
                    .timeout(Duration::from_secs(3))
                    .send()
                    .await
                {
                    if let Ok(v) = res.json::<Value>().await {
                        if let Some(arr) = v["data"].as_array() {
                            for item in arr {
                                let t = item["title"].as_str().unwrap_or("");
                                let (ct, _, _, _) = clean_track_metadata(t, "");
                                let nk = normalize_text(&ct);
                                if !nk.is_empty() && known.contains(&nk) {
                                    overlap += 1;
                                }
                            }
                        }
                    }
                }
                (overlap, pl)
            });
        }

        let mut scored: Vec<(usize, RemotePlaylist)> = Vec::new();
        while let Some(Ok((overlap, mut pl))) = verify_set.join_next().await {
            if overlap > 0 {
                pl.author = format!("Dinlediğin {overlap} şarkıyı içeriyor");
            }
            scored.push((overlap, pl));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.track_count.cmp(&a.1.track_count)));
        let rec_playlists: Vec<RemotePlaylist> =
            scored.into_iter().take(10).map(|(_, p)| p).collect();

        (rec_tracks, rec_playlists)
    }

    pub async fn download_track(&self, track: &Track) -> Result<String, String> {
        let dl_dir = dirs::download_dir()
            .or_else(dirs::audio_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Sunify");
        tokio::fs::create_dir_all(&dl_dir)
            .await
            .map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;

        let safe_name: String = format!("{} - {}", track.artist, track.title)
            .chars()
            .map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c })
            .collect();
        let template = dl_dir.join(format!("{safe_name}.%(ext)s"));
        let target = if !track.id.is_empty() && track.id.len() == 11 {
            format!("https://www.youtube.com/watch?v={}", track.id)
        } else {
            format!("ytsearch1:{} {}", track.artist, track.title)
        };

        let ytdlp = find_ytdlp();
        let out = hidden_cmd(&ytdlp)
            .args([
                "--no-playlist",
                "-f",
                "bestaudio",
                "-o",
                &template.to_string_lossy(),
                &target,
            ])
            .output()
            .await
            .map_err(|e| format!("İndirme başlatılamadı: {e}"))?;

        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).to_string());
        }
        Ok(dl_dir.to_string_lossy().to_string())
    }

    /// Fetch, downscale cover art off-thread to exact display bucket, and extract ambient palette
    pub async fn fetch_image_rgba(
        &self,
        url: String,
        target_px: u32,
    ) -> Option<(u32, u32, Vec<u8>, AmbientPalette)> {
        let clean = url.trim().to_string();
        if !clean.starts_with("http://") && !clean.starts_with("https://") {
            return None;
        }
        let hash_url = |u: &str| -> String {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            u.hash(&mut h);
            format!("{:016x}.img", h.finish())
        };
        let img_disk_path = self.img_cache_dir.join(hash_url(&clean));
        let raw_bytes = if let Some(cached) = self.image_bytes_cache.read().await.get(&clean).cloned() {
            cached
        } else if let Ok(disk_bytes) = tokio::fs::read(&img_disk_path).await {
            if !disk_bytes.is_empty() {
                disk_bytes
            } else {
                let _ = tokio::fs::remove_file(&img_disk_path).await;
                return None;
            }
        } else {
            let mut fetched: Option<Vec<u8>> = None;
            for _ in 0..2 {
                if let Ok(resp) = self
                    .http
                    .get(&clean)
                    .header("User-Agent", USER_AGENT)
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        if let Ok(b) = resp.bytes().await {
                            if !b.is_empty() {
                                fetched = Some(b.to_vec());
                                break;
                            }
                        }
                    }
                }
            }
            let bytes = fetched?;
            let _ = tokio::fs::write(&img_disk_path, &bytes).await;
            let mut guard = self.image_bytes_cache.write().await;
            if guard.len() >= 48 {
                let keys_to_drop: Vec<String> = guard.keys().take(16).cloned().collect();
                for k in keys_to_drop {
                    guard.remove(&k);
                }
            }
            guard.insert(clean, bytes.clone());
            bytes
        };

        let px = target_px.clamp(48, 512);
        tokio::task::spawn_blocking(move || {
            let img = image::load_from_memory(&raw_bytes).ok()?;
            let (orig_w, orig_h) = (img.width().max(1), img.height().max(1));
            let aspect = orig_w as f32 / orig_h as f32;
            let final_rgba = if (aspect - 1.0).abs() < 0.12 {
                img.resize_to_fill(px, px, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            } else {
                // Fit entire non-square artwork directly into exact square with zero cropping or bars
                img.resize_exact(px, px, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            };
            let (w, h) = final_rgba.dimensions();
            let raw = final_rgba.into_raw();
            let pal = extract_palette_from_rgba(&raw);
            Some((w, h, raw, pal))
        })
        .await
        .ok()
        .flatten()
    }

    pub async fn get_artist_profile(&self, name: String) -> Result<ArtistProfile, String> {
        let clean = name.trim().to_string();
        if clean.is_empty() {
            return Err("Sanatçı adı boş".to_string());
        }
        let cache_key = clean.to_lowercase();
        if let Some(cached) = self.artist_cache.read().await.get(&cache_key).cloned() {
            return Ok(cached);
        }

        let dz_search_url = format!(
            "https://api.deezer.com/search/artist?q={}&limit=8",
            urlencoding::encode(&clean)
        );
        let http = self.http.clone();
        let clean_for_dz = clean.clone();

        let dz_res = async move {
            let res = http
                .get(&dz_search_url)
                .header("User-Agent", USER_AGENT)
                .send()
                .await
                .ok()?;
            let v: Value = res.json().await.ok()?;
            let arr = v["data"].as_array()?;
            if arr.is_empty() {
                return None;
            }
            // Pick exact / closest artist name match (weighted by fan count) so we never show wrong artist!
            let wanted_norm = normalize_text(&clean_for_dz);
            let best_artist = arr
                .iter()
                .max_by(|a, b| {
                    let score = |item: &Value| -> f64 {
                        let nm = item["name"].as_str().unwrap_or("");
                        let sim = title_similarity(&clean_for_dz, nm);
                        let exact_bonus = if normalize_text(nm) == wanted_norm {
                            2.0
                        } else {
                            0.0
                        };
                        let fans = item["nb_fan"].as_f64().unwrap_or(0.0).ln_1p() * 0.04;
                        exact_bonus + sim * 1.5 + fans
                    };
                    score(a).total_cmp(&score(b))
                })?
                .clone();

            let dz_id = best_artist["id"].as_u64()?;
            let avatar = best_artist["picture_xl"]
                .as_str()
                .or_else(|| best_artist["picture_big"].as_str())
                .or_else(|| best_artist["picture_medium"].as_str())
                .unwrap_or("")
                .to_string();
            let fans = best_artist["nb_fan"].as_u64().unwrap_or(0);
            let verified_name = best_artist["name"]
                .as_str()
                .unwrap_or(&clean_for_dz)
                .to_string();

            // Fetch official top tracks AND albums concurrently from Deezer
            let top_url = format!("https://api.deezer.com/artist/{dz_id}/top?limit=20");
            let albums_url = format!("https://api.deezer.com/artist/{dz_id}/albums?limit=14");

            let http_t = http.clone();
            let vname_for_t = verified_name.clone();
            let top_fut = async move {
                let mut out = Vec::new();
                if let Ok(tr) = http_t
                    .get(&top_url)
                    .header("User-Agent", USER_AGENT)
                    .send()
                    .await
                {
                    if let Ok(tv) = tr.json::<Value>().await {
                        if let Some(tarr) = tv["data"].as_array() {
                            for item in tarr {
                                let t_title = item["title"].as_str().unwrap_or("").trim().to_string();
                                if t_title.is_empty() {
                                    continue;
                                }
                                let t_artist = item["contributors"]
                                    .as_array()
                                    .map(|c| {
                                        c.iter()
                                            .filter_map(|x| x["name"].as_str())
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    })
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| {
                                        item["artist"]["name"]
                                            .as_str()
                                            .unwrap_or(&vname_for_t)
                                            .to_string()
                                    });
                                let dur = item["duration"].as_f64().unwrap_or(0.0);
                                let cover = item["album"]["cover_big"]
                                    .as_str()
                                    .or_else(|| item["album"]["cover_medium"].as_str())
                                    .unwrap_or("")
                                    .to_string();
                                out.push(Track {
                                    id: String::new(),
                                    title: t_title.clone(),
                                    artist: t_artist.clone(),
                                    duration: dur,
                                    thumbnail: cover,
                                    query: format!("{t_artist} {t_title} official audio"),
                                    local_path: None,
                                    explicit: item["explicit_lyrics"].as_bool().unwrap_or(false),
                                });
                            }
                        }
                    }
                }
                out
            };

            let albums_fut = async move {
                if let Ok(ar) = http
                    .get(&albums_url)
                    .header("User-Agent", USER_AGENT)
                    .send()
                    .await
                {
                    if let Ok(av) = ar.json::<Value>().await {
                        return av["data"]
                            .as_array()
                            .map(|arr| {
                                arr.iter()
                                    .map(|a| {
                                        let rd = a["release_date"].as_str().unwrap_or("2026");
                                        let year = rd.split('-').next().unwrap_or("2026").to_string();
                                        let kind = match a["record_type"].as_str().unwrap_or("single") {
                                            "album" => "Albüm",
                                            "ep" => "EP",
                                            _ => "Single",
                                        }
                                        .to_string();
                                        ArtistRelease {
                                            title: a["title"].as_str().unwrap_or("").to_string(),
                                            cover: a["cover_big"]
                                                .as_str()
                                                .or_else(|| a["cover_medium"].as_str())
                                                .unwrap_or("")
                                                .to_string(),
                                            year,
                                            kind,
                                        }
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                    }
                }
                Vec::new()
            };

            let (top_tracks, releases) = tokio::join!(top_fut, albums_fut);
            Some((verified_name, avatar, fans, top_tracks, releases))
        }
        .await;

        let (disp_name, avatar, fans, mut tracks, releases) = match dz_res {
            Some((n, av, f, t, rel)) => (n, av, f, t, rel),
            None => (clean.clone(), String::new(), 0u64, Vec::new(), Vec::new()),
        };

        // Fallback to YouTube Topic search only if Deezer returned no tracks
        if tracks.is_empty() {
            let yt = self
                .search_tracks(format!("{disp_name} official audio"), 12)
                .await
                .unwrap_or_default();
            tracks = yt;
        }
        let final_avatar = if !avatar.is_empty() {
            avatar
        } else {
            tracks.first().map(|t| t.thumbnail.clone()).unwrap_or_default()
        };

        let profile = ArtistProfile {
            name: disp_name,
            avatar: final_avatar,
            fans,
            tracks,
            releases,
        };
        self.artist_cache
            .write()
            .await
            .insert(cache_key, profile.clone());
        Ok(profile)
    }

    pub async fn search_artists(&self, query: String, limit: usize) -> Vec<SearchArtist> {
        let q = query.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let url = format!(
            "https://api.deezer.com/search/artist?q={}&limit={}",
            urlencoding::encode(q),
            limit.clamp(1, 10)
        );
        let Ok(res) = self
            .http
            .get(&url)
            .header("User-Agent", USER_AGENT)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            return Vec::new();
        };
        let Ok(v) = res.json::<Value>().await else {
            return Vec::new();
        };
        v["data"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| {
                        let name = a["name"].as_str()?.trim().to_string();
                        if name.is_empty() {
                            return None;
                        }
                        let avatar = a["picture_big"]
                            .as_str()
                            .or_else(|| a["picture_medium"].as_str())
                            .unwrap_or("")
                            .to_string();
                        let fans = a["nb_fan"].as_u64().unwrap_or(0);
                        Some(SearchArtist { name, avatar, fans })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Searches public playlists across Deezer/Spotify-style catalogs AND YouTube playlists
    pub async fn search_playlists(&self, query: String, limit: usize) -> Vec<RemotePlaylist> {
        let q = query.trim().to_string();
        if q.is_empty() {
            return Vec::new();
        }
        let lim = limit.clamp(1, 10);
        let http = self.http.clone();
        let q_dz = q.clone();

        let dz_fut = async move {
            let url = format!(
                "https://api.deezer.com/search/playlist?q={}&limit={lim}",
                urlencoding::encode(&q_dz)
            );
            let mut out = Vec::new();
            if let Ok(res) = http
                .get(&url)
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(5))
                .send()
                .await
            {
                if let Ok(v) = res.json::<Value>().await {
                    if let Some(arr) = v["data"].as_array() {
                        for p in arr {
                            let Some(pid) = p["id"].as_u64() else {
                                continue;
                            };
                            let title = p["title"].as_str().unwrap_or("").trim().to_string();
                            if title.is_empty() {
                                continue;
                            }
                            let author = p["user"]["name"]
                                .as_str()
                                .unwrap_or("Sunify Seçkisi")
                                .to_string();
                            let cover = p["picture_big"]
                                .as_str()
                                .or_else(|| p["picture_medium"].as_str())
                                .unwrap_or("")
                                .to_string();
                            let count = p["nb_tracks"].as_u64().unwrap_or(0) as usize;
                            out.push(RemotePlaylist {
                                id: format!("dz_pl_{pid}"),
                                title,
                                author,
                                cover,
                                source: "Spotify / Deezer".to_string(),
                                url: format!("https://api.deezer.com/playlist/{pid}/tracks?limit=50"),
                                track_count: count,
                            });
                        }
                    }
                }
            }
            out
        };

        let q_yt = q.clone();
        let yt_fut = async move {
            let ytdlp = find_ytdlp();
            let search_url = format!(
                "https://www.youtube.com/results?search_query={}&sp=EgIQAw%253D%253D",
                urlencoding::encode(&q_yt)
            );
            let mut out = Vec::new();
            if let Ok(Ok(res)) = tokio::time::timeout(
                Duration::from_secs(8),
                hidden_cmd(&ytdlp)
                    .args([
                        "--flat-playlist",
                        "--dump-json",
                        "--no-warnings",
                        "--playlist-end",
                        "5",
                        &search_url,
                    ])
                    .output(),
            )
            .await
            {
                let stdout = String::from_utf8_lossy(&res.stdout);
                for line in stdout.lines().take(5) {
                    let Ok(v) = serde_json::from_str::<Value>(line) else {
                        continue;
                    };
                    let id = v["id"].as_str().unwrap_or("").trim().to_string();
                    let title = v["title"].as_str().unwrap_or("").trim().to_string();
                    if id.is_empty() || title.is_empty() {
                        continue;
                    }
                    let author = v["uploader"]
                        .as_str()
                        .or_else(|| v["channel"].as_str())
                        .unwrap_or("YouTube")
                        .to_string();
                    let cover = v["thumbnails"]
                        .as_array()
                        .and_then(|a| a.last())
                        .and_then(|t| t["url"].as_str())
                        .unwrap_or("")
                        .to_string();
                    let url = v["url"]
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("https://www.youtube.com/playlist?list={id}"));
                    out.push(RemotePlaylist {
                        id: format!("yt_pl_{id}"),
                        title,
                        author,
                        cover,
                        source: "YouTube".to_string(),
                        url,
                        track_count: v["playlist_count"].as_u64().unwrap_or(0) as usize,
                    });
                }
            }
            out
        };

        let (mut dz, yt) = tokio::join!(dz_fut, yt_fut);
        dz.extend(yt);
        dz
    }

    pub async fn load_remote_playlist(&self, rp: &RemotePlaylist) -> Result<Playlist, String> {
        if rp.id.starts_with("dz_pl_") {
            let res = self
                .http
                .get(&rp.url)
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(8))
                .send()
                .await
                .map_err(|e| format!("Playlist yüklenemedi: {e}"))?;
            let v: Value = res
                .json()
                .await
                .map_err(|e| format!("Playlist verisi okunamadı: {e}"))?;
            let mut tracks = Vec::new();
            if let Some(arr) = v["data"].as_array() {
                for item in arr.iter().take(60) {
                    let title = item["title"].as_str().unwrap_or("").trim().to_string();
                    let artist = item["artist"]["name"]
                        .as_str()
                        .unwrap_or("Sanatçı")
                        .trim()
                        .to_string();
                    if title.is_empty() {
                        continue;
                    }
                    let dur = item["duration"].as_f64().unwrap_or(0.0);
                    let cover = item["album"]["cover_big"]
                        .as_str()
                        .or_else(|| item["album"]["cover_medium"].as_str())
                        .unwrap_or(&rp.cover)
                        .to_string();
                    tracks.push(Track {
                        id: String::new(),
                        title: title.clone(),
                        artist: artist.clone(),
                        duration: dur,
                        thumbnail: cover,
                        query: format!("{artist} {title}"),
                        local_path: None,
                        explicit: item["explicit_lyrics"].as_bool().unwrap_or(false),
                    });
                }
            }
            if tracks.is_empty() {
                return Err("Playlist içinde parça bulunamadı.".to_string());
            }
            return Ok(Playlist {
                id: rp.id.clone(),
                kind: "playlists".to_string(),
                name: rp.title.clone(),
                author: Some(format!("{} • {}", rp.author, rp.source)),
                tracks,
            });
        }

        let mut pl = self.import_playlist(rp.url.clone()).await?;
        pl.id = rp.id.clone();
        if !rp.title.is_empty() {
            pl.name = rp.title.clone();
        }
        Ok(pl)
    }

    pub async fn supabase_login(&self, email: String, password: String) -> Result<Value, String> {
        let url = format!("{SUPABASE_URL}/auth/v1/token?grant_type=password");
        let res = self
            .http
            .post(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Content-Type", "application/json")
            .json(&json!({ "email": email.trim(), "password": password }))
            .send()
            .await
            .map_err(|e| format!("Bağlantı hatası: {e}"))?;

        let status = res.status();
        let v: Value = res.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let msg = v["error_description"]
                .as_str()
                .or_else(|| v["msg"].as_str())
                .unwrap_or("Giriş başarısız.");
            return Err(msg.to_string());
        }
        Ok(v)
    }

    pub async fn supabase_refresh(&self, refresh_token: &str) -> Result<(String, String), String> {
        if refresh_token.trim().is_empty() {
            return Err("Oturum süresi dolmuş — lütfen çıkış yapıp tekrar giriş yapın.".to_string());
        }
        let url = format!("{SUPABASE_URL}/auth/v1/token?grant_type=refresh_token");
        let res = self
            .http
            .post(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Content-Type", "application/json")
            .json(&json!({ "refresh_token": refresh_token.trim() }))
            .send()
            .await
            .map_err(|e| format!("Oturum yenileme hatası: {e}"))?;
        let status = res.status();
        let v: Value = res.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err("Oturum süresi dolmuş — lütfen çıkış yapıp tekrar giriş yapın.".to_string());
        }
        let new_access = v["access_token"].as_str().unwrap_or("").to_string();
        let new_refresh = v["refresh_token"]
            .as_str()
            .unwrap_or(refresh_token)
            .to_string();
        if new_access.is_empty() {
            return Err("Oturum yenilenemedi.".to_string());
        }
        Ok((new_access, new_refresh))
    }

    pub async fn supabase_pull(
        &self,
        access_token: &str,
        refresh_token: &str,
        user_id: &str,
    ) -> Result<(Value, Option<(String, String)>), String> {
        let mut tok = access_token.to_string();
        let mut refreshed: Option<(String, String)> = None;

        for attempt in 0..2 {
            let pl_url = format!(
                "{SUPABASE_URL}/rest/v1/user_playlists?select=*&user_id=eq.{}",
                urlencoding::encode(user_id)
            );
            let an_url = format!(
                "{SUPABASE_URL}/rest/v1/user_analytics?select=*&user_id=eq.{}",
                urlencoding::encode(user_id)
            );

            let pl_res = self
                .http
                .get(&pl_url)
                .header("apikey", SUPABASE_ANON_KEY)
                .header("Authorization", format!("Bearer {tok}"))
                .send()
                .await
                .map_err(|e| format!("Bulut bağlantı hatası: {e}"))?;

            if pl_res.status().as_u16() == 401 && attempt == 0 {
                let (na, nr) = self.supabase_refresh(refresh_token).await?;
                tok = na.clone();
                refreshed = Some((na, nr));
                continue;
            }
            if !pl_res.status().is_success() {
                let st = pl_res.status();
                let body = pl_res.text().await.unwrap_or_default();
                return Err(format!("Buluttan çekilemedi (HTTP {st}): {body}"));
            }
            let pl_arr: Value = pl_res.json().await.unwrap_or_else(|_| json!([]));

            let an_res = self
                .http
                .get(&an_url)
                .header("apikey", SUPABASE_ANON_KEY)
                .header("Authorization", format!("Bearer {tok}"))
                .send()
                .await
                .map_err(|e| format!("Analitik çekme hatası: {e}"))?;
            let an_arr: Value = if an_res.status().is_success() {
                an_res.json().await.unwrap_or_else(|_| json!([]))
            } else {
                json!([])
            };
            let an_row = an_arr
                .as_array()
                .and_then(|a| a.first())
                .cloned()
                .unwrap_or_else(|| json!({}));

            // Normalize playlists (use client_id || id)
            let norm_pls: Vec<Value> = pl_arr
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|p| {
                            let id = p["client_id"]
                                .as_str()
                                .or_else(|| p["id"].as_str())
                                .unwrap_or("pl_cloud")
                                .to_string();
                            json!({
                                "id": id,
                                "type": "playlists",
                                "name": p["name"].as_str().unwrap_or("Çalma Listesi"),
                                "author": "Bulut Listesi",
                                "tracks": p["tracks"].clone()
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            let combined = json!({
                "playlists": norm_pls,
                "liked_tracks": an_row["liked_tracks"].clone(),
                "listening_stats": an_row["listening_stats"].clone(),
            });
            return Ok((combined, refreshed));
        }
        Err("Oturum süresi dolmuş — lütfen çıkış yapıp tekrar giriş yapın.".to_string())
    }

    pub async fn supabase_register(&self, email: String, password: String) -> Result<Value, String> {
        let url = format!("{SUPABASE_URL}/auth/v1/signup");
        let res = self
            .http
            .post(&url)
            .header("apikey", SUPABASE_ANON_KEY)
            .header("Content-Type", "application/json")
            .json(&json!({ "email": email.trim(), "password": password }))
            .send()
            .await
            .map_err(|e| format!("Kayıt bağlantı hatası: {e}"))?;
        let status = res.status();
        let v: Value = res.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let msg = v["msg"]
                .as_str()
                .or_else(|| v["error_description"].as_str())
                .unwrap_or("Kayıt başarısız.");
            return Err(msg.to_string());
        }
        Ok(v)
    }

    /// Pushes playlists, liked tracks & listening stats via the real Supabase RPC
    /// `sync_sunify_account_data` with automatic JWT refresh on 401!
    pub async fn supabase_push(
        &self,
        access_token: &str,
        refresh_token: &str,
        _user_id: &str,
        playlists: &[Playlist],
        liked: &[Track],
        stats: &HashMap<String, crate::models::ListeningStat>,
    ) -> Result<Option<(String, String)>, String> {
        let compact_track = |t: &Track| {
            json!({
                "id": t.id,
                "title": t.title,
                "artist": t.artist,
                "thumbnail": if t.thumbnail.starts_with("http") { t.thumbnail.as_str() } else { "" },
                "duration": t.duration,
                "query": if t.query.is_empty() { format!("{} {}", t.artist, t.title) } else { t.query.clone() }
            })
        };
        let sanitized_pls: Vec<Value> = playlists
            .iter()
            .map(|pl| {
                let cover = pl
                    .tracks
                    .first()
                    .map(|t| t.thumbnail.as_str())
                    .filter(|u| u.starts_with("http"))
                    .unwrap_or("");
                json!({
                    "id": pl.id,
                    "name": pl.name,
                    "cover": cover,
                    "tracks": pl.tracks.iter().map(compact_track).collect::<Vec<_>>()
                })
            })
            .collect();
        let sanitized_liked: Vec<Value> = liked.iter().map(compact_track).collect();
        let mut sanitized_stats = serde_json::Map::new();
        for (k, st) in stats {
            sanitized_stats.insert(
                k.clone(),
                json!({
                    "title": st.title,
                    "artist": st.artist,
                    "thumbnail": st.thumbnail,
                    "playCount": st.plays,
                    "plays": st.plays
                }),
            );
        }

        let rpc_url = format!("{SUPABASE_URL}/rest/v1/rpc/sync_sunify_account_data");
        let body = json!({
            "p_playlists": sanitized_pls,
            "p_liked_tracks": sanitized_liked,
            "p_listening_stats": sanitized_stats
        });

        let mut tok = access_token.to_string();
        let mut refreshed: Option<(String, String)> = None;

        for attempt in 0..2 {
            let res = self
                .http
                .post(&rpc_url)
                .header("apikey", SUPABASE_ANON_KEY)
                .header("Authorization", format!("Bearer {tok}"))
                .header("Content-Type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| format!("Bulut kaydı bağlantı hatası: {e}"))?;

            let st = res.status();
            if st.is_success() {
                return Ok(refreshed);
            }
            if st.as_u16() == 401 && attempt == 0 {
                let (na, nr) = self.supabase_refresh(refresh_token).await?;
                tok = na.clone();
                refreshed = Some((na, nr));
                continue;
            }
            let err_body = res.text().await.unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&err_body)
                .ok()
                .and_then(|v| {
                    v["message"]
                        .as_str()
                        .or_else(|| v["error"].as_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| format!("HTTP {st}"));
            return Err(format!("Bulut kaydı hatası: {detail}"));
        }
        Err("Oturum süresi dolmuş — lütfen çıkış yapıp tekrar giriş yapın.".to_string())
    }

    /// Batched lyrics translation via Google Translate + MyMemory fallback (cached)
    pub async fn translate_lyrics(&self, lines: Vec<String>, target_lang: &str) -> Vec<String> {
        let clean_lines: Vec<String> = lines
            .into_iter()
            .take(180)
            .map(|l| l.replace(['\r', '\n'], " ").trim().to_string())
            .collect();
        let cache_key = format!("{target_lang}|{:x}", hash_lines(&clean_lines));
        if let Some(cached) = self.translation_cache.read().await.get(&cache_key).cloned() {
            return cached;
        }
        let mut out = vec![String::new(); clean_lines.len()];
        let non_empty: Vec<usize> = clean_lines
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (!s.is_empty()).then_some(i))
            .collect();

        let mut cursor = 0usize;
        while cursor < non_empty.len() {
            let mut batch = Vec::new();
            let mut char_len = 0usize;
            while cursor < non_empty.len() && batch.len() < 18 {
                let idx = non_empty[cursor];
                let next_len = char_len + clean_lines[idx].len() + 1;
                if !batch.is_empty() && next_len > 1400 {
                    break;
                }
                batch.push(idx);
                char_len = next_len;
                cursor += 1;
            }
            let query = batch
                .iter()
                .map(|&i| clean_lines[i].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let g_url = format!(
                "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
                urlencoding::encode(target_lang),
                urlencoding::encode(&query)
            );
            let mut translated_lines: Vec<String> = Vec::new();
            if let Ok(res) = self
                .http
                .get(&g_url)
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(7))
                .send()
                .await
            {
                if let Ok(v) = res.json::<Value>().await {
                    if let Some(segs) = v[0].as_array() {
                        let joined: String = segs
                            .iter()
                            .filter_map(|s| s[0].as_str())
                            .collect();
                        translated_lines = joined.lines().map(|s| s.trim().to_string()).collect();
                    }
                }
            }
            if translated_lines.is_empty() {
                let mm_q: String = query.chars().take(420).collect();
                let mm_url = format!(
                    "https://api.mymemory.translated.net/get?q={}&langpair=en|{}",
                    urlencoding::encode(&mm_q),
                    urlencoding::encode(target_lang)
                );
                if let Ok(res) = self.http.get(&mm_url).timeout(Duration::from_secs(6)).send().await {
                    if let Ok(v) = res.json::<Value>().await {
                        if let Some(t) = v["responseData"]["translatedText"].as_str() {
                            translated_lines = t.lines().map(|s| s.trim().to_string()).collect();
                        }
                    }
                }
            }
            for (bi, &orig_idx) in batch.iter().enumerate() {
                if let Some(tr) = translated_lines.get(bi) {
                    out[orig_idx] = tr.clone();
                }
            }
        }
        if out.iter().any(|s| !s.is_empty()) {
            let mut g = self.translation_cache.write().await;
            if g.len() > 80 {
                g.clear();
            }
            g.insert(cache_key, out.clone());
        }
        out
    }

    /// Romanization (transliteration) for non-Latin scripts (Japanese, Korean, Cyrillic, Arabic, Greek, etc.)
    pub async fn romanize_lyrics(&self, lines: Vec<String>) -> Vec<String> {
        let clean_lines: Vec<String> = lines
            .into_iter()
            .take(180)
            .map(|l| l.replace(['\r', '\n'], " ").trim().to_string())
            .collect();
        let cache_key = format!("rm|{:x}", hash_lines(&clean_lines));
        if let Some(cached) = self.romanize_cache.read().await.get(&cache_key).cloned() {
            return cached;
        }
        let mut out = vec![String::new(); clean_lines.len()];
        let non_latin: Vec<usize> = clean_lines
            .iter()
            .enumerate()
            .filter_map(|(i, s)| (!s.is_empty() && has_non_latin_script(s)).then_some(i))
            .collect();

        let mut cursor = 0usize;
        while cursor < non_latin.len() {
            let mut batch = Vec::new();
            let mut char_len = 0usize;
            while cursor < non_latin.len() && batch.len() < 16 {
                let idx = non_latin[cursor];
                let next_len = char_len + clean_lines[idx].len() + 1;
                if !batch.is_empty() && next_len > 1200 {
                    break;
                }
                batch.push(idx);
                char_len = next_len;
                cursor += 1;
            }
            let query = batch
                .iter()
                .map(|&i| clean_lines[i].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let g_url = format!(
                "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=en&dt=rm&q={}",
                urlencoding::encode(&query)
            );
            let mut rom_lines: Vec<String> = Vec::new();
            if let Ok(res) = self
                .http
                .get(&g_url)
                .header("User-Agent", USER_AGENT)
                .timeout(Duration::from_secs(6))
                .send()
                .await
            {
                if let Ok(v) = res.json::<Value>().await {
                    if let Some(segs) = v[0].as_array() {
                        // In dt=rm, transliteration lives in the last array element at index 3 (source) or 2 (target)
                        for seg in segs {
                            if let Some(rm) = seg.get(3).and_then(|x| x.as_str()).or_else(|| seg.get(2).and_then(|x| x.as_str())) {
                                let parts: Vec<String> = rm.lines().map(|s| s.trim().to_string()).collect();
                                if parts.len() > 1 {
                                    rom_lines.extend(parts);
                                } else if !rm.trim().is_empty() {
                                    rom_lines.push(rm.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
            for (bi, &orig_idx) in batch.iter().enumerate() {
                let candidate = rom_lines.get(bi).map(|s| s.trim()).unwrap_or("");
                if !candidate.is_empty() && candidate != clean_lines[orig_idx] {
                    out[orig_idx] = candidate.to_string();
                } else {
                    let fb = fallback_transliterate(&clean_lines[orig_idx]);
                    if !fb.is_empty() && fb != clean_lines[orig_idx] {
                        out[orig_idx] = fb;
                    }
                }
            }
        }

        if out.iter().any(|s| !s.is_empty()) {
            let mut g = self.romanize_cache.write().await;
            if g.len() > 80 {
                g.clear();
            }
            g.insert(cache_key, out.clone());
        }
        out
    }

    /// Import YouTube or Spotify playlist URL into a native Sunify Playlist
    pub async fn import_playlist(&self, raw_url: String) -> Result<Playlist, String> {
        let url = raw_url.trim().to_string();
        if url.is_empty() || url.len() > 2048 {
            return Err("Geçerli bir çalma listesi URL adresi gerekli.".to_string());
        }
        let pl_id = format!(
            "pl_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(1)
        );

        if url.contains("open.spotify.com/playlist/") {
            let after = url.split("playlist/").nth(1).unwrap_or("");
            let sp_id: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if sp_id.is_empty() {
                return Err("Geçersiz Spotify çalma listesi URL'si.".to_string());
            }
            let embed_url = format!("https://open.spotify.com/embed/playlist/{sp_id}");
            let html = self
                .http
                .get(&embed_url)
                .header("User-Agent", USER_AGENT)
                .send()
                .await
                .map_err(|e| format!("Spotify sayfası alınamadı: {e}"))?
                .text()
                .await
                .map_err(|e| format!("Spotify içeriği okunamadı: {e}"))?;

            let marker = "<script id=\"__NEXT_DATA__\"";
            let start = html
                .find(marker)
                .and_then(|p| html[p..].find('>').map(|gt| p + gt + 1))
                .ok_or_else(|| "Spotify çalma listesi verisi bulunamadı.".to_string())?;
            let end = html[start..]
                .find("</script>")
                .map(|e| start + e)
                .ok_or_else(|| "Spotify JSON sonu bulunamadı.".to_string())?;
            let v: Value = serde_json::from_str(&html[start..end])
                .map_err(|e| format!("Spotify JSON hatası: {e}"))?;
            let entity = &v["props"]["pageProps"]["state"]["data"]["entity"];
            let name = entity["title"]
                .as_str()
                .or_else(|| entity["name"].as_str())
                .unwrap_or("Spotify Çalma Listesi")
                .to_string();
            let thumb = entity["visualIdentity"]["image"][0]["url"]
                .as_str()
                .unwrap_or("")
                .to_string();

            let mut tracks = Vec::new();
            if let Some(arr) = entity["trackList"].as_array() {
                for item in arr.iter().take(100) {
                    let title = item["title"]
                        .as_str()
                        .or_else(|| item["name"].as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let artist = item["subtitle"]
                        .as_str()
                        .unwrap_or("Sanatçı")
                        .trim()
                        .to_string();
                    if title.is_empty() {
                        continue;
                    }
                    let dur = item["duration"].as_f64().unwrap_or(0.0) / 1000.0;
                    // Prefer per-track artwork if present; otherwise resolve real album cover below!
                    let track_thumb = item["visualIdentity"]["image"][0]["url"]
                        .as_str()
                        .or_else(|| item["album"]["images"][0]["url"].as_str())
                        .unwrap_or("")
                        .to_string();
                    tracks.push(Track {
                        id: String::new(),
                        title: title.clone(),
                        artist: artist.clone(),
                        duration: dur,
                        thumbnail: track_thumb,
                        query: format!("{artist} {title}"),
                        local_path: None,
                        explicit: item["isExplicit"].as_bool().unwrap_or(false),
                    });
                }
            }
            if tracks.is_empty() {
                return Err("Spotify listesinde parça bulunamadı.".to_string());
            }
            // Fetch real per-track album covers concurrently (Deezer / iTunes) so tracks
            // never share the playlist cover!
            let missing_indices: Vec<usize> = tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.thumbnail.is_empty().then_some(i))
                .collect();
            for chunk in missing_indices.chunks(10) {
                let mut js = tokio::task::JoinSet::new();
                for &idx in chunk {
                    let b = self.clone();
                    let art = tracks[idx].artist.clone();
                    let ttl = tracks[idx].title.clone();
                    js.spawn(async move {
                        let cov = b.fetch_track_album_cover(&art, &ttl).await.unwrap_or_default();
                        (idx, cov)
                    });
                }
                while let Some(Ok((idx, cov))) = js.join_next().await {
                    if !cov.is_empty() {
                        tracks[idx].thumbnail = cov;
                    } else if !thumb.is_empty() {
                        tracks[idx].thumbnail = thumb.clone();
                    }
                }
            }
            return Ok(Playlist {
                id: pl_id,
                kind: "playlists".to_string(),
                name,
                author: Some("Spotify İçe Aktarma".to_string()),
                tracks,
            });
        }

        if url.contains("youtube.com") || url.contains("youtu.be") {
            let ytdlp = find_ytdlp();
            let out = hidden_cmd(&ytdlp)
                .args(["--flat-playlist", "--dump-json", "--no-warnings", &url])
                .output()
                .await
                .map_err(|e| format!("yt-dlp başlatılamadı: {e}"))?;
            let stdout = String::from_utf8_lossy(&out.stdout);
            let mut tracks = Vec::new();
            let mut pl_name = "YouTube Çalma Listesi".to_string();
            for line in stdout.lines().take(120) {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                if let Some(pt) = v["playlist_title"].as_str() {
                    if !pt.trim().is_empty() {
                        pl_name = pt.trim().to_string();
                    }
                }
                let id = v["id"].as_str().unwrap_or("").to_string();
                let title = v["title"].as_str().unwrap_or("").trim().to_string();
                if id.is_empty() || title.is_empty() {
                    continue;
                }
                let artist = v["uploader"]
                    .as_str()
                    .or_else(|| v["channel"].as_str())
                    .unwrap_or("YouTube")
                    .replace(" - Topic", "")
                    .trim()
                    .to_string();
                let duration = v["duration"].as_f64().unwrap_or(0.0);
                let thumbnail = v["thumbnails"]
                    .as_array()
                    .and_then(|arr| arr.last())
                    .and_then(|t| t["url"].as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
                tracks.push(Track {
                    id,
                    title: title.clone(),
                    artist: artist.clone(),
                    duration,
                    thumbnail,
                    query: format!("{artist} {title}"),
                    local_path: None,
                    explicit: false,
                });
            }
            if tracks.is_empty() {
                return Err("YouTube çalma listesi okunamadı.".to_string());
            }
            return Ok(Playlist {
                id: pl_id,
                kind: "playlists".to_string(),
                name: pl_name,
                author: Some("YouTube İçe Aktarma".to_string()),
                tracks,
            });
        }

        Err("Desteklenen URL'ler: YouTube veya Spotify çalma listesi bağlantısı.".to_string())
    }

    /// Fast per-track album cover lookup: Deezer Track Search -> iTunes HD Cover fallback
    pub async fn fetch_track_album_cover(&self, artist: &str, title: &str) -> Option<String> {
        let q = format!("{artist} {title}").trim().to_string();
        if q.is_empty() {
            return None;
        }
        let dz_url = format!(
            "https://api.deezer.com/search?q={}&limit=1",
            urlencoding::encode(&q)
        );
        if let Ok(res) = self
            .http
            .get(&dz_url)
            .header("User-Agent", USER_AGENT)
            .timeout(Duration::from_secs(3))
            .send()
            .await
        {
            if let Ok(v) = res.json::<Value>().await {
                if let Some(cov) = v["data"][0]["album"]["cover_big"]
                    .as_str()
                    .or_else(|| v["data"][0]["album"]["cover_medium"].as_str())
                {
                    if !cov.is_empty() {
                        return Some(cov.to_string());
                    }
                }
            }
        }
        self.fetch_itunes_hd_cover(artist, title).await
    }

    /// iTunes 600x600 HD cover fallback for local files or missing thumbnails
    pub async fn fetch_itunes_hd_cover(&self, artist: &str, title: &str) -> Option<String> {
        let term = format!("{artist} {title}").trim().to_string();
        if term.is_empty() {
            return None;
        }
        let url = format!(
            "https://itunes.apple.com/search?term={}&entity=song&limit=1",
            urlencoding::encode(&term)
        );
        let res = self
            .http
            .get(&url)
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .ok()?;
        let v: Value = res.json().await.ok()?;
        let art = v["results"][0]["artworkUrl100"].as_str()?;
        Some(art.replace("100x100bb", "600x600bb"))
    }

    pub fn get_audio_cache_stats(&self) -> (usize, f64) {
        let mut count = 0usize;
        let mut bytes = 0u64;
        if let Ok(rd) = std::fs::read_dir(&self.cache_dir) {
            for ent in rd.flatten() {
                if let Ok(m) = ent.metadata() {
                    if m.is_file() {
                        count += 1;
                        bytes += m.len();
                    }
                }
            }
        }
        (count, (bytes as f64) / (1024.0 * 1024.0))
    }

    pub async fn clear_audio_cache(&self) -> Result<usize, String> {
        let mut removed = 0usize;
        if let Ok(rd) = std::fs::read_dir(&self.cache_dir) {
            for ent in rd.flatten() {
                if ent.path().is_file() && std::fs::remove_file(ent.path()).is_ok() {
                    removed += 1;
                }
            }
        }
        self.audio_file_cache.write().await.clear();
        Ok(removed)
    }
}

fn looks_like_html(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(64)];
    let s = String::from_utf8_lossy(head).trim_start().to_ascii_lowercase();
    s.starts_with("<!doctype") || s.starts_with("<html") || s.starts_with("<?xml")
}

fn is_valid_audio_file(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() < 2048 {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 64];
    let Ok(n) = f.read(&mut hdr) else {
        return false;
    };
    if n < 12 || looks_like_html(&hdr[..n]) {
        return false;
    }
    true
}

fn round_offset(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

/// Smarter continuous live audio-to-lyrics cross-correlation sync.
/// - Starts strictly at 0.0s and waits for >= 6.0s of audio energy.
/// - Scans -8.0s .. +8.0s (both negative and positive) with a gentle proximity prior
///   so distant repeated choruses (e.g. +12s) never hijack the lock.
/// - Once locked (`cur_score >= 0.24`), switches to fine-tune hysteresis (±1.0s) so
///   a good sync is never broken by a noisy drum break, while still re-acquiring if
///   the song genuinely drifts mid-track.
pub fn estimate_live_lyrics_offset(
    energy_bins: &[f32],
    lines: &[crate::models::LyricLine],
    pos: f64,
    tempo_scale: f64,
    current_offset: f64,
) -> Option<f64> {
    if lines.len() < 3 || pos < 6.0 || energy_bins.len() < 60 {
        return None;
    }
    let scale = tempo_scale.clamp(0.55, 1.65);
    let end_bin = ((pos * 10.0).floor() as usize).min(energy_bins.len());
    let start_bin = end_bin.saturating_sub(280);
    let slice = &energy_bins[start_bin..end_bin];
    if slice.len() < 60 {
        return None;
    }

    let mut sum = 0.0f64;
    let mut non_zero = 0usize;
    for &v in slice {
        if v > 0.0001 {
            sum += v as f64;
            non_zero += 1;
        }
    }
    if non_zero < 40 {
        return None;
    }
    let mean = sum / slice.len() as f64;
    let mut e_norm_sq = 0.0f64;
    let centered: Vec<f64> = slice
        .iter()
        .map(|&v| {
            let c = v as f64 - mean;
            e_norm_sq += c * c;
            c
        })
        .collect();
    if e_norm_sq < 1e-7 {
        return None;
    }
    let e_norm = e_norm_sq.sqrt();

    let eval_offset = |off: f64| -> f64 {
        let mut dot = 0.0f64;
        let mut active_cnt = 0usize;
        let mut total_cnt = 0usize;
        for (k, &ec) in centered.iter().enumerate() {
            let t_audio = (start_bin + k) as f64 * 0.1;
            let t_lyr = (t_audio - off) / scale;
            let idx = lines.partition_point(|l| l.time <= t_lyr);
            let is_vocal = if idx > 0 {
                let l = &lines[idx - 1];
                t_lyr <= l.end_time
            } else {
                false
            };
            if is_vocal {
                dot += ec;
                active_cnt += 1;
            } else {
                dot -= ec;
            }
            total_cnt += 1;
        }
        if active_cnt < 8 || total_cnt.saturating_sub(active_cnt) < 8 {
            return -1.0;
        }
        let raw = dot / (e_norm * (total_cnt as f64).sqrt());
        // Gentle proximity prior: prefers realistic offsets near 0s over distant chorus aliases
        let prior = 1.0 / (1.0 + (off / 6.5).powi(2) * 0.22);
        raw * prior
    };

    let cur_score = eval_offset(current_offset);
    let already_locked = cur_score >= 0.24;

    let (min_step, max_step, required_gain) = if already_locked {
        // Locked on target: only allow small ±1.0s fine-tuning with a strict margin
        let c = (current_offset * 5.0).round() as i32;
        ((c - 5).max(-40), (c + 5).min(40), 0.09)
    } else {
        // Searching for lock across -8.0s .. +8.0s
        (-40i32, 40i32, 0.06)
    };

    let mut best_off = current_offset;
    let mut best_score = cur_score;
    for step in min_step..=max_step {
        let cand = step as f64 * 0.2;
        let sc = eval_offset(cand);
        if sc > best_score {
            best_score = sc;
            best_off = cand;
        }
    }

    if best_score >= 0.24
        && best_score >= cur_score + required_gain
        && (best_off - current_offset).abs() >= 0.2
    {
        Some(round_offset(best_off))
    } else {
        None
    }
}

fn normalize_text(s: &str) -> String {
    let mapped: String = s
        .chars()
        .map(|c| match c {
            'ı' | 'İ' => 'i',
            'ş' | 'Ş' => 's',
            'ğ' | 'Ğ' => 'g',
            'ü' | 'Ü' => 'u',
            'ö' | 'Ö' => 'o',
            'ç' | 'Ç' => 'c',
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    let mut out = String::with_capacity(mapped.len());
    let mut prev_space = true;
    for ch in mapped.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn clean_track_metadata(raw_title: &str, raw_artist: &str) -> (String, String, String, bool) {
    let lower_raw = raw_title.to_lowercase();
    let is_tempo_variant = [
        "sped up",
        "speed up",
        "nightcore",
        "slowed",
        "reverb",
        "anti nightcore",
    ]
    .iter()
    .any(|k| lower_raw.contains(k));

    let mut title = raw_title.split('|').next().unwrap_or(raw_title).to_string();
    let mut artist = raw_artist
        .replace(" - Topic", "")
        .replace("VEVO", "")
        .replace("Official", "")
        .trim()
        .to_string();

    // Always extract "Artist - Track" from YouTube titles (especially when uploaded by fan/audio channels!)
    if let Some((left, right)) = title.split_once(" - ") {
        let l = left.trim();
        let r = right.trim();
        if !l.is_empty() && !r.is_empty() && l.len() <= 48 {
            artist = l.to_string();
            title = r.to_string();
        }
    }

    // Strip common YouTube noise & tempo tags in () or []
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        let mut cursor = 0usize;
        while let Some(rel_start) = title[cursor..].find(open) {
            let start = cursor + rel_start;
            let Some(rel_end) = title[start..].find(close) else {
                break;
            };
            let inner = title[start + 1..start + rel_end].to_ascii_lowercase();
            let is_noise = [
                "official", "video", "audio", "visualizer", "lyric", "lyrics", "clip", "klip",
                "4k", "hd", "hq", "remastered", "live", "prod", "feat", "ft.", "explicit",
                "sarki", "şarkı", "sped up", "speed up", "slowed", "nightcore", "reverb",
                "8d", "bass", "tiktok", "edit", "version", "full",
            ]
            .iter()
            .any(|k| inner.contains(k));
            if is_noise {
                let mut next = String::with_capacity(title.len());
                next.push_str(&title[..start]);
                next.push(' ');
                next.push_str(&title[start + rel_end + 1..]);
                title = next;
                cursor = start.min(title.len());
            } else {
                cursor = (start + rel_end + 1).min(title.len());
            }
        }
    }

    for marker in [" feat. ", " ft. ", " Feat. ", " Ft. "] {
        if let Some(pos) = title.find(marker) {
            title.truncate(pos);
        }
    }
    let clean_title = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches('"')
        .trim_matches('\'')
        .trim_end_matches('.')
        .trim()
        .to_string();
    let primary_artist = artist
        .split([',', '&'])
        .next()
        .unwrap_or(&artist)
        .trim()
        .to_string();

    (clean_title, primary_artist, artist, is_tempo_variant)
}

fn title_similarity(a_raw: &str, b_raw: &str) -> f64 {
    let a = normalize_text(a_raw);
    let b = normalize_text(b_raw);
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if a.contains(&b) || b.contains(&a) {
        return (a.len().min(b.len()) as f64) / (a.len().max(b.len()) as f64);
    }
    let aw: HashSet<&str> = a.split_whitespace().collect();
    let bw: HashSet<&str> = b.split_whitespace().collect();
    let common = aw.intersection(&bw).count();
    (2.0 * common as f64) / ((aw.len() + bw.len()).max(1) as f64)
}

fn candidate_score(
    cand_title: &str,
    cand_artist: &str,
    cand_dur: f64,
    wanted_title: &str,
    wanted_artist: &str,
    wanted_dur: f64,
    is_tempo_variant: bool,
) -> f64 {
    let title_score = title_similarity(wanted_title, cand_title);
    let wanted_norm = normalize_text(wanted_artist);
    let cand_norm = normalize_text(cand_artist);
    let artist_score = title_similarity(wanted_artist, cand_artist);
    if !wanted_norm.is_empty() && !cand_norm.is_empty() && artist_score < 0.30 {
        return 0.0;
    }
    let max_dur_diff = if is_tempo_variant { 90.0 } else { 32.0 };
    if cand_dur > 0.0 && wanted_dur > 0.0 && (cand_dur - wanted_dur).abs() > max_dur_diff {
        return 0.0;
    }
    let dur_score = if is_tempo_variant {
        0.7
    } else if cand_dur > 0.0 && wanted_dur > 0.0 {
        (1.0 - (cand_dur - wanted_dur).abs() / (wanted_dur * 0.22).max(12.0)).max(0.0)
    } else {
        0.5
    };
    title_score * 0.58 + artist_score * 0.30 + dur_score * 0.12
}

// Provider 1: Local .lrc files
async fn fetch_local_lrc(
    data_dir: &Path,
    track: &Track,
    clean_title: &str,
    primary_artist: &str,
) -> Option<LyricsCandidate> {
    let mut paths = Vec::new();
    if let Some(lp) = &track.local_path {
        paths.push(Path::new(lp).with_extension("lrc"));
    }
    let safe = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                    '_'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim()
            .to_string()
    };
    let safe_stem = format!("{} - {}.lrc", safe(primary_artist), safe(clean_title));
    paths.push(data_dir.join("lyrics").join(&safe_stem));
    let file_stem = format!("{primary_artist} - {clean_title}.lrc");
    if let Some(dl) = dirs::download_dir() {
        paths.push(dl.join("Sunify").join(&file_stem));
    }
    if let Some(music) = dirs::audio_dir() {
        paths.push(music.join(&file_stem));
        paths.push(music.join("Sunify").join(&file_stem));
    }
    for p in paths {
        if let Ok(content) = tokio::fs::read_to_string(&p).await {
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                let has_ts = trimmed.contains('[') && trimmed.contains(':');
                return Some(LyricsCandidate {
                    synced_lyrics: if has_ts { trimmed.clone() } else { String::new() },
                    plain_lyrics: if has_ts { String::new() } else { trimmed },
                    source: "Yerel .LRC".to_string(),
                    lyrics_duration: track.duration,
                    duration_gap: 0.0,
                });
            }
        }
    }
    None
}

// Provider 2: LRCLIB
async fn fetch_lrclib(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
    full_artist: &str,
    duration: f64,
    is_tempo_variant: bool,
) -> Vec<LyricsCandidate> {
    let mut out = Vec::new();
    let target_artist = if !primary_artist.is_empty() {
        primary_artist
    } else {
        full_artist
    };

    if !is_tempo_variant {
        let get_url = format!(
            "https://lrclib.net/api/get?track_name={}&artist_name={}{}",
            urlencoding::encode(clean_title),
            urlencoding::encode(target_artist),
            if duration > 10.0 {
                format!("&duration={}", duration.round() as i64)
            } else {
                String::new()
            }
        );

        if let Ok(res) = http
            .get(&get_url)
            .header("User-Agent", USER_AGENT)
            .timeout(Duration::from_millis(3500))
            .send()
            .await
        {
            if res.status().is_success() {
                if let Ok(v) = res.json::<Value>().await {
                    let synced = v["syncedLyrics"].as_str().unwrap_or("").to_string();
                    let plain = v["plainLyrics"].as_str().unwrap_or("").to_string();
                    let l_dur = v["duration"].as_f64().unwrap_or(0.0);
                    if (!synced.is_empty() || !plain.is_empty())
                        && candidate_score(
                            v["trackName"].as_str().unwrap_or(clean_title),
                            v["artistName"].as_str().unwrap_or(target_artist),
                            l_dur,
                            clean_title,
                            target_artist,
                            duration,
                            is_tempo_variant,
                        ) >= 0.42
                    {
                        let gap = if duration > 0.0 && l_dur > 0.0 {
                            (duration - l_dur).abs()
                        } else {
                            0.0
                        };
                        out.push(LyricsCandidate {
                            source: if !synced.is_empty() {
                                "LRCLIB (Senkron)".to_string()
                            } else {
                                "LRCLIB (Düz)".to_string()
                            },
                            synced_lyrics: synced,
                            plain_lyrics: plain,
                            lyrics_duration: l_dur,
                            duration_gap: gap,
                        });
                    }
                }
            }
        }
    }

    let search_q = format!("{target_artist} {clean_title}").trim().to_string();
    let search_url = format!(
        "https://lrclib.net/api/search?q={}",
        urlencoding::encode(&search_q)
    );
    if let Ok(res) = http
        .get(&search_url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3500))
        .send()
        .await
    {
        if res.status().is_success() {
            if let Ok(arr) = res.json::<Vec<Value>>().await {
                for item in arr.iter().take(6) {
                    let synced = item["syncedLyrics"].as_str().unwrap_or("").to_string();
                    let plain = item["plainLyrics"].as_str().unwrap_or("").to_string();
                    if synced.is_empty() && plain.is_empty() {
                        continue;
                    }
                    let l_dur = item["duration"].as_f64().unwrap_or(0.0);
                    let score = candidate_score(
                        item["trackName"].as_str().unwrap_or(""),
                        item["artistName"].as_str().unwrap_or(""),
                        l_dur,
                        clean_title,
                        target_artist,
                        duration,
                        is_tempo_variant,
                    );
                    if score < 0.42 {
                        continue;
                    }
                    let gap = if duration > 0.0 && l_dur > 0.0 {
                        (duration - l_dur).abs()
                    } else {
                        0.0
                    };
                    out.push(LyricsCandidate {
                        source: if !synced.is_empty() {
                            "LRCLIB (Senkron)".to_string()
                        } else {
                            "LRCLIB (Düz)".to_string()
                        },
                        synced_lyrics: synced,
                        plain_lyrics: plain,
                        lyrics_duration: l_dur,
                        duration_gap: gap,
                    });
                }
            }
        }
    }
    out
}

// Provider 3: Kugou
async fn fetch_kugou(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
    duration: f64,
    is_tempo_variant: bool,
) -> Option<LyricsCandidate> {
    let keyword = format!("{primary_artist} {clean_title}").trim().to_string();
    let search_url = format!(
        "http://mobilecdn.kugou.com/api/v3/search/song?format=json&keyword={}&page=1&pagesize=8&showtype=1",
        urlencoding::encode(&keyword)
    );
    let res = http
        .get(&search_url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3000))
        .send()
        .await
        .ok()?;
    let v: Value = res.json().await.ok()?;
    let info = v["data"]["info"].as_array()?;

    let mut best: Option<(f64, String, String, f64)> = None;
    for s in info {
        let hash = s["hash"].as_str().unwrap_or("").to_string();
        if hash.is_empty() {
            continue;
        }
        let sdur = s["duration"].as_f64().unwrap_or(0.0);
        let sname = s["songname"].as_str().unwrap_or(clean_title);
        let singer = s["singername"].as_str().unwrap_or(primary_artist);
        let fname = s["filename"]
            .as_str()
            .map(|x| x.to_string())
            .unwrap_or_else(|| format!("{singer} - {sname}"));
        let sc = candidate_score(
            sname,
            singer,
            sdur,
            clean_title,
            primary_artist,
            duration,
            is_tempo_variant,
        );
        if sc >= 0.48 && best.as_ref().map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, hash, fname, sdur));
        }
    }
    let (_, hash, fname, song_dur) = best?;

    let dur_ms = ((if song_dur > 0.0 { song_dur } else { duration }) * 1000.0).round() as i64;
    let lrc_search_url = format!(
        "http://lyrics.kugou.com/search?ver=1&man=yes&client=pc&keyword={}&hash={}&duration={}",
        urlencoding::encode(&fname),
        urlencoding::encode(&hash),
        dur_ms
    );
    let lrc_res = http
        .get(&lrc_search_url)
        .header("User-Agent", "KuGou")
        .timeout(Duration::from_millis(2600))
        .send()
        .await
        .ok()?;
    let lv: Value = lrc_res.json().await.ok()?;
    let cand = lv["candidates"].as_array()?.first()?;
    let cid = cand["id"].as_str()?;
    let accesskey = cand["accesskey"].as_str()?;

    let dl_url = format!(
        "http://lyrics.kugou.com/download?ver=1&client=pc&id={}&accesskey={}&fmt=lrc&charset=utf8",
        urlencoding::encode(cid),
        urlencoding::encode(accesskey)
    );
    let dl_res = http
        .get(&dl_url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(2600))
        .send()
        .await
        .ok()?;
    let dlv: Value = dl_res.json().await.ok()?;
    let b64 = dlv["content"].as_str()?;
    let raw_bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let decoded = String::from_utf8_lossy(&raw_bytes).trim().to_string();
    if decoded.is_empty() || !decoded.contains('[') {
        return None;
    }
    let gap = if duration > 0.0 && song_dur > 0.0 {
        (duration - song_dur).abs()
    } else {
        0.0
    };
    Some(LyricsCandidate {
        synced_lyrics: decoded,
        plain_lyrics: String::new(),
        source: "Kugou (Senkron)".to_string(),
        lyrics_duration: song_dur,
        duration_gap: gap,
    })
}

// Provider 4: NetEase
async fn fetch_netease(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
    duration: f64,
    is_tempo_variant: bool,
) -> Option<LyricsCandidate> {
    let query = format!("{clean_title} {primary_artist}").trim().to_string();
    let urls = [
        format!(
            "https://music.163.com/api/search/get/web?csrf_token=&s={}&type=1&limit=8",
            urlencoding::encode(&query)
        ),
        format!(
            "https://music.163.com/api/cloudsearch/pc?s={}&type=1&limit=8",
            urlencoding::encode(&query)
        ),
    ];
    let mut songs_vec: Vec<Value> = Vec::new();
    for url in urls {
        if let Ok(res) = http
            .get(&url)
            .header("User-Agent", USER_AGENT)
            .header("Referer", "https://music.163.com/")
            .timeout(Duration::from_millis(3200))
            .send()
            .await
        {
            if let Ok(v) = res.json::<Value>().await {
                if let Some(arr) = v["result"]["songs"].as_array() {
                    if !arr.is_empty() {
                        songs_vec = arr.clone();
                        break;
                    }
                }
            }
        }
    }
    if songs_vec.is_empty() {
        return None;
    }

    let mut best: Option<(f64, u64, f64)> = None;
    for s in &songs_vec {
        let Some(sid) = s["id"].as_u64() else {
            continue;
        };
        let sname = s["name"].as_str().unwrap_or("");
        let artists_joined = s["ar"]
            .as_array()
            .or_else(|| s["artists"].as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x["name"].as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let sdur = s["dt"].as_f64().or_else(|| s["duration"].as_f64()).unwrap_or(0.0) / 1000.0;
        let sc = candidate_score(
            sname,
            &artists_joined,
            sdur,
            clean_title,
            primary_artist,
            duration,
            is_tempo_variant,
        );
        if sc >= 0.44 && best.as_ref().map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, sid, sdur));
        }
    }
    let (_, sid, song_dur) = best?;

    let lyric_url = format!("https://music.163.com/api/song/lyric?id={sid}&lv=1&kv=1&tv=1&yv=1&rv=1");
    let lres = http
        .get(&lyric_url)
        .header("User-Agent", USER_AGENT)
        .header("Referer", "https://music.163.com/")
        .timeout(Duration::from_millis(3000))
        .send()
        .await
        .ok()?;
    let lv: Value = lres.json().await.ok()?;
    let raw_yrc = lv["yrc"]["lyric"].as_str().unwrap_or("").trim();
    let raw_lrc = lv["lrc"]["lyric"].as_str().unwrap_or("").trim();
    let yrc_valid = !raw_yrc.is_empty() && raw_yrc.contains('[') && raw_yrc.contains('(');
    let chosen_raw = if yrc_valid { raw_yrc } else { raw_lrc };
    if chosen_raw.is_empty() {
        return None;
    }
    let cleaned_lrc: String = chosen_raw
        .lines()
        .filter(|line| {
            !["作词", "作曲", "编曲", "制作人", "混音", "母带", "录音", "出品"]
                .iter()
                .any(|kw| line.contains(kw))
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let has_ts = cleaned_lrc.contains('[') && (cleaned_lrc.contains(':') || yrc_valid);
    let gap = if duration > 0.0 && song_dur > 0.0 {
        (duration - song_dur).abs()
    } else {
        0.0
    };
    Some(LyricsCandidate {
        synced_lyrics: if has_ts {
            cleaned_lrc.clone()
        } else {
            String::new()
        },
        plain_lyrics: if has_ts {
            lv["tlyric"]["lyric"].as_str().unwrap_or("").trim().to_string()
        } else {
            cleaned_lrc
        },
        source: if yrc_valid {
            "NetEase (Kelime)".to_string()
        } else if has_ts {
            "NetEase (Senkron)".to_string()
        } else {
            "NetEase (Düz)".to_string()
        },
        lyrics_duration: song_dur,
        duration_gap: gap,
    })
}

// Provider 4b: Musixmatch (graceful anonymous desktop token)
async fn fetch_musixmatch(
    http: &reqwest::Client,
    token_cache: &Arc<RwLock<Option<String>>>,
    clean_title: &str,
    primary_artist: &str,
    duration: f64,
) -> Option<LyricsCandidate> {
    if clean_title.is_empty() {
        return None;
    }
    let mut tok = token_cache.read().await.clone();
    if tok.is_none() {
        let tok_res = http
            .get("https://apic-desktop.musixmatch.com/ws/1.1/token.get?app_id=web-desktop-app-v1.0")
            .header("User-Agent", USER_AGENT)
            .header("Cookie", "x-mxm-user-id=")
            .timeout(Duration::from_millis(2500))
            .send()
            .await
            .ok()?;
        let tv: Value = tok_res.json().await.ok()?;
        let t = tv["message"]["body"]["user_token"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        if t.is_empty() || t == "UpgradeOnlyUpgradeOnlyUpgradeOnlyUpgradeOnly" {
            return None;
        }
        *token_cache.write().await = Some(t.clone());
        tok = Some(t);
    }
    let usertoken = tok?;
    let sub_url = format!(
        "https://apic-desktop.musixmatch.com/ws/1.1/macro.subtitles.get?format=json&namespace=lyrics_richsynched&subtitle_format=lrc&app_id=web-desktop-app-v1.0&q_track={}&q_artist={}&usertoken={}",
        urlencoding::encode(clean_title),
        urlencoding::encode(primary_artist),
        urlencoding::encode(&usertoken)
    );
    let res = http
        .get(&sub_url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3200))
        .send()
        .await
        .ok()?;
    let v: Value = res.json().await.ok()?;
    let status = v["message"]["header"]["status_code"].as_i64().unwrap_or(0);
    if status == 401 || status == 403 {
        *token_cache.write().await = None;
        return None;
    }
    let calls = &v["message"]["body"]["macro_calls"];
    let sub_body = calls["track.subtitles.get"]["message"]["body"]["subtitle_list"][0]["subtitle"]["subtitle_body"]
        .as_str()
        .unwrap_or("")
        .trim();
    let plain_body = calls["track.lyrics.get"]["message"]["body"]["lyrics"]["lyrics_body"]
        .as_str()
        .unwrap_or("")
        .trim();
    if sub_body.is_empty() && plain_body.is_empty() {
        return None;
    }
    let mxm_dur = calls["matcher.track.get"]["message"]["body"]["track"]["track_length"]
        .as_f64()
        .unwrap_or(0.0);
    let gap = if duration > 0.0 && mxm_dur > 0.0 {
        (duration - mxm_dur).abs()
    } else {
        0.0
    };
    Some(LyricsCandidate {
        synced_lyrics: sub_body.to_string(),
        plain_lyrics: plain_body.to_string(),
        source: if !sub_body.is_empty() {
            "Musixmatch (Senkron)".to_string()
        } else {
            "Musixmatch (Düz)".to_string()
        },
        lyrics_duration: mxm_dur,
        duration_gap: gap,
    })
}

fn score_lyrics_candidate(c: &LyricsCandidate, track_duration: f64, is_tempo_variant: bool) -> f64 {
    let mut score = 0.0;
    if c.source.contains("Yerel") {
        score += 1000.0;
    }
    let synced = c.synced_lyrics.trim();
    if !synced.is_empty() {
        score += 500.0;
        let has_word_sync = (synced.contains('<') && synced.contains('>'))
            || (synced.contains('[') && synced.contains('(') && synced.contains(','));
        if has_word_sync {
            score += 120.0;
        }
        let ts_lines = synced
            .lines()
            .filter(|l| l.trim_start().starts_with('['))
            .count();
        if ts_lines < 4 {
            score -= 300.0;
        }
    }
    if track_duration > 15.0 && c.lyrics_duration > 15.0 && !is_tempo_variant {
        let gap = (track_duration - c.lyrics_duration).abs();
        score -= (gap * 3.0).min(180.0);
        if gap > 25.0 {
            score -= 150.0;
        }
    }
    score
}

fn is_clean_rec_track(title: &str, dur: f64) -> bool {
    if dur > 0.0 && !(45.0..=420.0).contains(&dur) {
        return false;
    }
    const BANNED: [&str; 24] = [
        "mix", "remix", "mashup", "sped up", "speed up", "slowed", "reverb", "nightcore", "8d",
        "bass boosted", "dj set", "nonstop", "full album", "karaoke", "instrumental", "live",
        "cover", "tribute", "megamix", "dakika", "playlist", "compilation", "1 hour", "saat",
    ];
    let lower = title.to_lowercase();
    !BANNED.iter().any(|kw| lower.contains(kw))
}

async fn fetch_ytm_radio_for_seed(vid: &str, limit: usize) -> Vec<Track> {
    let ytdlp = find_ytdlp();
    let rd_url = format!("https://music.youtube.com/watch?v={vid}&list=RD{vid}");
    let limit_s = limit.to_string();
    let mut out = Vec::new();
    if let Ok(Ok(res)) = tokio::time::timeout(
        Duration::from_secs(9),
        hidden_cmd(&ytdlp)
            .args([
                "--flat-playlist",
                "--dump-json",
                "--no-warnings",
                "--playlist-end",
                &limit_s,
                &rd_url,
            ])
            .output(),
    )
    .await
    {
        let stdout = String::from_utf8_lossy(&res.stdout);
        for line in stdout.lines().skip(1) {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let id = v["id"].as_str().unwrap_or("").to_string();
            let title = v["title"].as_str().unwrap_or("").trim().to_string();
            let dur = v["duration"].as_f64().unwrap_or(0.0);
            if id.is_empty() || title.is_empty() {
                continue;
            }
            let mut artist = v["artist"]
                .as_str()
                .or_else(|| v["uploader"].as_str())
                .or_else(|| v["channel"].as_str())
                .unwrap_or("")
                .replace(" - Topic", "")
                .replace("VEVO", "")
                .trim()
                .to_string();
            if artist.is_empty() {
                if let Some((l, _)) = title.split_once(" - ") {
                    artist = l.trim().to_string();
                }
            }
            if artist.is_empty() {
                continue;
            }
            let thumb = v["thumbnails"]
                .as_array()
                .and_then(|a| a.last())
                .and_then(|t| t["url"].as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
            out.push(Track {
                id,
                title: title.clone(),
                artist: artist.clone(),
                duration: dur,
                thumbnail: thumb,
                query: format!("{artist} - {title}"),
                local_path: None,
                explicit: false,
            });
        }
    }
    out
}

/// Full-track cross-correlation between 10Hz AI/Mid-Side vocal envelope and lyric + gap intervals.
/// Includes signed positive+negative gap mask, "0.0s" protection, and 2D `(offset, tempo_scale)` search.
pub fn compute_full_track_vocal_offset(
    bins: &[f32],
    lines: &[crate::models::LyricLine],
    base_tempo_scale: f64,
    is_tempo_variant: bool,
) -> Option<(f64, f64, f64)> {
    if bins.len() < 80 || lines.len() < 4 {
        return None;
    }
    let base_scale = base_tempo_scale.clamp(0.55, 1.65);
    let mut sorted = bins.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p25 = sorted[sorted.len() / 4];
    let p85 = sorted[(sorted.len() * 85) / 100];
    let floor = (p25 * 1.35).max(0.015);
    let norm = (p85 - floor).max(0.04);

    // Precompute non-lyric instrumental/silence gap intervals (intro, inter-line >= 2.0s, outro)
    let mut gaps: Vec<(f64, f64)> = Vec::new();
    if let Some(first) = lines.first() {
        if first.time > 2.0 {
            gaps.push(((first.time - 12.0).max(0.0), first.time - 0.25));
        }
    }
    for i in 1..lines.len() {
        let prev_e = lines[i - 1].end_time;
        let cur_s = lines[i].time;
        if cur_s - prev_e >= 2.0 {
            gaps.push((prev_e + 0.25, cur_s - 0.25));
        }
    }
    if let Some(last) = lines.last() {
        gaps.push((last.end_time + 0.3, last.end_time + 6.0));
    }

    let score_candidate = |off: f64, scale: f64| -> f64 {
        let mut s = 0.0f64;
        for line in lines {
            let a = ((line.time * scale + off) * 10.0).round() as isize;
            let b = ((line.end_time * scale + off) * 10.0).round() as isize;
            if b <= 0 || a >= bins.len() as isize {
                continue;
            }
            let start = a.max(0) as usize;
            let end = b.min(bins.len() as isize) as usize;
            if end <= start {
                continue;
            }
            let sum: f32 = bins[start..end].iter().sum();
            let avg = sum / (end - start) as f32;
            s += ((avg - floor) / norm).clamp(-0.6, 1.4) as f64;
        }
        // Negative mask: reward low vocal activity during instrumental gaps/intros/outros
        for &(gs, ge) in &gaps {
            let a = ((gs * scale + off) * 10.0).round() as isize;
            let b = ((ge * scale + off) * 10.0).round() as isize;
            if b <= 0 || a >= bins.len() as isize {
                continue;
            }
            let start = a.max(0) as usize;
            let end = b.min(bins.len() as isize) as usize;
            if end <= start {
                continue;
            }
            let sum: f32 = bins[start..end].iter().sum();
            let avg = sum / (end - start) as f32;
            s -= 0.75 * (((avg - floor) / norm).clamp(-0.4, 1.2) as f64);
        }
        s
    };

    let mut scale_candidates: Vec<f64> = if is_tempo_variant {
        let mut v = Vec::new();
        let lo = (base_scale - 0.14).max(0.65);
        let hi = (base_scale + 0.14).min(1.45);
        let mut sc = lo;
        while sc <= hi + 0.001 {
            v.push((sc * 100.0).round() / 100.0);
            sc += 0.02;
        }
        v
    } else {
        vec![base_scale]
    };
    if !scale_candidates.iter().any(|&x| (x - base_scale).abs() < 0.005) {
        scale_candidates.push(base_scale);
    }

    let mut best_off = 0.0f64;
    let mut best_scale = base_scale;
    let mut best_score = f64::NEG_INFINITY;
    let mut second_far_score = f64::NEG_INFINITY;

    for &sc_cand in &scale_candidates {
        let mut off = -18.0f64;
        while off <= 18.01 {
            let sc = score_candidate(off, sc_cand);
            if sc > best_score {
                if (off - best_off).abs() >= 1.2 {
                    second_far_score = second_far_score.max(best_score);
                }
                best_score = sc;
                best_off = off;
                best_scale = sc_cand;
            } else if (off - best_off).abs() >= 1.2 {
                second_far_score = second_far_score.max(sc);
            }
            off += 0.2;
        }
    }

    // Fine 0.1s & 0.01x refinement around best
    let c_off = best_off;
    let c_scale = best_scale;
    let fine_scales: Vec<f64> = if is_tempo_variant {
        vec![
            (c_scale - 0.01).clamp(0.65, 1.45),
            c_scale,
            (c_scale + 0.01).clamp(0.65, 1.45),
        ]
    } else {
        vec![c_scale]
    };
    for &fs in &fine_scales {
        for step in -4..=4 {
            let cand_off = c_off + (step as f64) * 0.1;
            let sc = score_candidate(cand_off, fs);
            if sc > best_score {
                best_score = sc;
                best_off = cand_off;
                best_scale = fs;
            }
        }
    }

    let score_zero = score_candidate(0.0, base_scale);
    let margin = (best_score - second_far_score).max(0.0);

    // "Don't Break 0.0s" protection: keep 0.0s unless an alternative offset beats it decisively
    if score_zero > 0.5
        && best_score < score_zero * 1.22
        && (best_score - score_zero) < 0.6
        && (best_scale - base_scale).abs() < 0.02
    {
        return Some((0.0, (base_scale * 100.0).round() / 100.0, margin));
    }
    if best_off.abs() < 0.3 {
        return Some((0.0, (best_scale * 100.0).round() / 100.0, margin));
    }

    if best_score > 1.5 && margin >= 0.45 {
        Some((
            (best_off * 10.0).round() / 10.0,
            (best_scale * 100.0).round() / 100.0,
            margin,
        ))
    } else {
        None
    }
}

/// Distribute plain-text-only lyrics across active vocal-band blocks in the audio envelope.
pub fn align_plain_lyrics_to_envelope(
    plain_text: &str,
    bins: &[f32],
    duration: f64,
) -> std::sync::Arc<[crate::models::LyricLine]> {
    let raw_lines: Vec<String> = plain_text
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with('['))
        .collect();
    if raw_lines.is_empty() {
        return std::sync::Arc::from(Vec::new());
    }

    let total_dur = if duration > 5.0 {
        duration
    } else {
        (bins.len() as f64) / 10.0
    }
    .max(10.0);

    // Find active vocal start & end bounds from envelope
    let (v_start, v_end) = if bins.len() >= 30 {
        let mut sorted = bins.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let thr = (sorted[sorted.len() / 3] * 1.6).max(0.014);
        let first_idx = bins.iter().position(|&v| v >= thr).unwrap_or(10);
        let last_idx = bins
            .iter()
            .rposition(|&v| v >= thr)
            .unwrap_or(bins.len().saturating_sub(10));
        let s = (first_idx as f64 / 10.0).clamp(0.5, total_dur * 0.35);
        let e = (last_idx as f64 / 10.0).clamp(s + 8.0, total_dur);
        (s, e)
    } else {
        (total_dur * 0.06, total_dur * 0.94)
    };

    let span = (v_end - v_start).max(5.0);
    let total_chars: f64 = raw_lines
        .iter()
        .map(|l| l.chars().count().max(6) as f64)
        .sum::<f64>()
        .max(1.0);

    let mut out = Vec::with_capacity(raw_lines.len());
    let mut cursor = v_start;
    for l in raw_lines {
        let w = l.chars().count().max(6) as f64;
        let line_dur = (span * (w / total_chars)).clamp(1.2, 7.5);
        let end = (cursor + line_dur).min(total_dur);
        let is_backing = l.starts_with('(') && l.ends_with(')');
        out.push(crate::models::LyricLine {
            time: cursor,
            end_time: end,
            text: std::sync::Arc::from(l.as_str()),
            is_backing,
            speaker: 0,
            words: Vec::new(),
        });
        cursor = end;
    }
    std::sync::Arc::from(out)
}

fn strip_feat_and_brackets(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth_paren = 0i32;
    let mut depth_brack = 0i32;
    for ch in s.chars() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = (depth_paren - 1).max(0),
            '[' => depth_brack += 1,
            ']' => depth_brack = (depth_brack - 1).max(0),
            _ if depth_paren == 0 && depth_brack == 0 => out.push(ch),
            _ => {}
        }
    }
    let lower = out.to_lowercase();
    for sep in [" feat.", " ft.", " feat ", " ft ", " x ", " & "] {
        if let Some(idx) = lower.find(sep) {
            return out[..idx].trim().to_string();
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fold_turkish_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ç' => 'c', 'Ç' => 'C',
            'ğ' => 'g', 'Ğ' => 'G',
            'ı' => 'i', 'İ' => 'I',
            'ö' => 'o', 'Ö' => 'O',
            'ş' => 's', 'Ş' => 'S',
            'ü' => 'u', 'Ü' => 'U',
            _ => c,
        })
        .collect()
}

fn fmt_lrc_ts(sec: f64) -> String {
    let clamped = sec.max(0.0);
    let mins = (clamped / 60.0).floor() as u64;
    let rem = clamped - (mins as f64) * 60.0;
    format!("{mins:02}:{rem:05.2}")
}

// Provider 4c: YouTube TimedText (CC / Altyazı) -> Enhanced LRC
async fn fetch_youtube_captions(
    http: &reqwest::Client,
    video_id: &str,
    duration: f64,
) -> Option<LyricsCandidate> {
    if video_id.len() != 11
        || !video_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let player_url = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20241120.01.00"
            }
        },
        "videoId": video_id
    });
    let res = http
        .post(player_url)
        .header("User-Agent", USER_AGENT)
        .json(&body)
        .timeout(Duration::from_millis(3200))
        .send()
        .await
        .ok()?;
    let pv: Value = res.json().await.ok()?;
    let tracks = pv["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"].as_array()?;
    let chosen = tracks
        .iter()
        .find(|t| t["kind"].as_str() != Some("asr"))
        .or_else(|| tracks.first())?;
    let base_url = chosen["baseUrl"].as_str()?;
    let json3_url = if base_url.contains("fmt=") {
        base_url.to_string()
    } else {
        format!("{base_url}&fmt=json3")
    };
    let cap_res = http
        .get(&json3_url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3200))
        .send()
        .await
        .ok()?;
    let cv: Value = cap_res.json().await.ok()?;
    let events = cv["events"].as_array()?;
    let mut lrc_lines = Vec::new();
    for ev in events {
        let start_ms = ev["tStartMs"].as_f64()?;
        let Some(segs) = ev["segs"].as_array() else {
            continue;
        };
        let mut line_words = Vec::new();
        for seg in segs {
            let txt = seg["utf8"].as_str().unwrap_or("").replace('\n', " ");
            let trimmed = txt.trim();
            if trimmed.is_empty() {
                continue;
            }
            let off_ms = seg["tOffsetMs"].as_f64().unwrap_or(0.0);
            let w_sec = (start_ms + off_ms) / 1000.0;
            line_words.push(format!("<{}>{}", fmt_lrc_ts(w_sec), trimmed));
        }
        if !line_words.is_empty() {
            let line_sec = start_ms / 1000.0;
            lrc_lines.push(format!("[{}]{}", fmt_lrc_ts(line_sec), line_words.join(" ")));
        }
    }
    if lrc_lines.len() < 3 {
        return None;
    }
    Some(LyricsCandidate {
        synced_lyrics: lrc_lines.join("\n"),
        plain_lyrics: String::new(),
        source: "YouTube Altyazı (Senkron)".to_string(),
        lyrics_duration: duration,
        duration_gap: 0.0,
    })
}

// Provider 4d: LyricsPlus (word-synced / TTML)
async fn fetch_lyricsplus(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
    duration: f64,
) -> Option<LyricsCandidate> {
    if clean_title.is_empty() {
        return None;
    }
    let url = format!(
        "https://lyricsplus.prjktla.workers.dev/v2/lyrics/get?title={}&artist={}",
        urlencoding::encode(clean_title),
        urlencoding::encode(primary_artist),
    );
    let res = http
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3000))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let v: Value = res.json().await.ok()?;
    let arr = v["lyrics"].as_array()?;
    let mut lrc_lines = Vec::new();
    for item in arr {
        let line_ms = item["time"].as_f64()?;
        if let Some(syllabus) = item["syllabus"].as_array() {
            let mut parts = Vec::new();
            for syl in syllabus {
                let t_ms = syl["time"].as_f64().unwrap_or(line_ms);
                let txt = syl["text"].as_str().unwrap_or("").trim();
                if !txt.is_empty() {
                    parts.push(format!("<{}>{}", fmt_lrc_ts(t_ms / 1000.0), txt));
                }
            }
            if !parts.is_empty() {
                lrc_lines.push(format!("[{}]{}", fmt_lrc_ts(line_ms / 1000.0), parts.join(" ")));
                continue;
            }
        }
        let txt = item["text"].as_str().unwrap_or("").trim();
        if !txt.is_empty() {
            lrc_lines.push(format!("[{}]{}", fmt_lrc_ts(line_ms / 1000.0), txt));
        }
    }
    if lrc_lines.len() < 4 {
        return None;
    }
    Some(LyricsCandidate {
        synced_lyrics: lrc_lines.join("\n"),
        plain_lyrics: String::new(),
        source: "LyricsPlus (Kelime)".to_string(),
        lyrics_duration: duration,
        duration_gap: 0.0,
    })
}

fn tmp_path_helper(cache_dir: &Path, safe_key: &str) -> PathBuf {
    cache_dir.join(format!("{safe_key}.part"))
}

fn detect_audio_hint_from_bytes(buf: &[u8]) -> String {
    if buf.len() >= 12 && &buf[4..8] == b"ftyp" {
        "m4a".to_string()
    } else if buf.starts_with(b"\x1A\x45\xDF\xA3") {
        "webm".to_string()
    } else if buf.starts_with(b"OggS") {
        "ogg".to_string()
    } else if buf.starts_with(b"ID3")
        || (buf.len() >= 2 && buf[0] == 0xFF && (buf[1] & 0xE0) == 0xE0)
    {
        "mp3".to_string()
    } else {
        "m4a".to_string()
    }
}

fn collect_innertube_video_renderers(v: &Value, out: &mut Vec<(i32, String)>) {
    if out.len() >= 6 {
        return;
    }
    match v {
        Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(id) = vr["videoId"].as_str().filter(|s| s.len() == 11) {
                    let title = vr["title"]["runs"][0]["text"]
                        .as_str()
                        .unwrap_or("")
                        .to_lowercase();
                    let owner = vr["ownerText"]["runs"][0]["text"]
                        .as_str()
                        .unwrap_or("")
                        .to_lowercase();
                    let mut score = 0i32;
                    if owner.ends_with("- topic") {
                        score += 50;
                    }
                    if title.contains("official audio") || title.contains("audio") {
                        score += 30;
                    }
                    if title.contains("official video")
                        || title.contains("music video")
                        || title.contains("live")
                    {
                        score -= 40;
                    }
                    out.push((score, id.to_string()));
                }
                return;
            }
            for val in map.values() {
                collect_innertube_video_renderers(val, out);
            }
        }
        Value::Array(arr) => {
            for val in arr {
                collect_innertube_video_renderers(val, out);
            }
        }
        _ => {}
    }
}

fn hash_lines(lines: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    lines.hash(&mut h);
    h.finish()
}

fn has_non_latin_script(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        (0x0370..=0x03FF).contains(&u) // Greek
            || (0x0400..=0x04FF).contains(&u) // Cyrillic
            || (0x0600..=0x06FF).contains(&u) // Arabic
            || (0x0590..=0x05FF).contains(&u) // Hebrew
            || (0x0E00..=0x0E7F).contains(&u) // Thai
            || (0x0900..=0x097F).contains(&u) // Devanagari
            || (0x3040..=0x30FF).contains(&u) // Hiragana + Katakana
            || (0xAC00..=0xD7AF).contains(&u) // Hangul
            || (0x4E00..=0x9FFF).contains(&u) // CJK
    })
}

fn fallback_transliterate(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let rep = match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'е' => "e",
            'ё' => "yo", 'ж' => "zh", 'з' => "z", 'и' => "i", 'й' => "y", 'к' => "k",
            'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r",
            'с' => "s", 'т' => "t", 'у' => "u", 'ф' => "f", 'х' => "kh", 'ц' => "ts",
            'ч' => "ch", 'ш' => "sh", 'щ' => "shch", 'ъ' => "", 'ы' => "y", 'ь' => "",
            'э' => "e", 'ю' => "yu", 'я' => "ya",
            'А' => "A", 'Б' => "B", 'В' => "V", 'Г' => "G", 'Д' => "D", 'Е' => "E",
            'Ё' => "Yo", 'Ж' => "Zh", 'З' => "Z", 'И' => "I", 'Й' => "Y", 'К' => "K",
            'Л' => "L", 'М' => "M", 'Н' => "N", 'О' => "O", 'П' => "P", 'Р' => "R",
            'С' => "S", 'Т' => "T", 'У' => "U", 'Ф' => "F", 'Х' => "Kh", 'Ц' => "Ts",
            'Ч' => "Ch", 'Ш' => "Sh", 'Щ' => "Shch", 'Ъ' => "", 'Ы' => "Y", 'Ь' => "",
            'Э' => "E", 'Ю' => "Yu", 'Я' => "Ya",
            'α' => "a", 'β' => "v", 'γ' => "g", 'δ' => "d", 'ε' => "e", 'ζ' => "z",
            'η' => "i", 'θ' => "th", 'ι' => "i", 'κ' => "k", 'λ' => "l", 'μ' => "m",
            'ν' => "n", 'ξ' => "x", 'ο' => "o", 'π' => "p", 'ρ' => "r", 'σ' | 'ς' => "s",
            'τ' => "t", 'υ' => "y", 'φ' => "f", 'χ' => "ch", 'ψ' => "ps", 'ω' => "o",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(rep);
    }
    out
}

// Provider 5: Genius
async fn fetch_genius(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
    full_artist: &str,
) -> Option<LyricsCandidate> {
    let target_artist = if !primary_artist.is_empty() {
        primary_artist
    } else {
        full_artist
    };
    let q = format!("{target_artist} {clean_title}").trim().to_string();
    let search_url = format!(
        "https://genius.com/api/search/multi?q={}",
        urlencoding::encode(&q)
    );
    let res = http
        .get(&search_url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3500))
        .send()
        .await
        .ok()?;
    let v: Value = res.json().await.ok()?;
    let sections = v["response"]["sections"].as_array()?;

    let mut best_url: Option<(f64, String)> = None;
    for sec in sections {
        let stype = sec["type"].as_str().unwrap_or("");
        if stype != "song" && stype != "top_hit" {
            continue;
        }
        let Some(hits) = sec["hits"].as_array() else {
            continue;
        };
        for h in hits {
            if stype == "top_hit" && h["type"].as_str() != Some("song") {
                continue;
            }
            let r = &h["result"];
            let Some(u) = r["url"].as_str() else {
                continue;
            };
            if !u.to_ascii_lowercase().ends_with("lyrics") {
                continue;
            }
            let t = r["title"].as_str().or_else(|| r["full_title"].as_str()).unwrap_or("");
            let a = r["primary_artist"]["name"]
                .as_str()
                .or_else(|| r["artist_names"].as_str())
                .unwrap_or("");
            let sc = candidate_score(t, a, 0.0, clean_title, target_artist, 0.0, false);
            if sc >= 0.40 && best_url.as_ref().map(|b| sc > b.0).unwrap_or(true) {
                best_url = Some((sc, u.to_string()));
            }
        }
    }
    let (_, page_url) = best_url?;
    let page_res = http
        .get(&page_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:124.0) Gecko/20100101 Firefox/124.0")
        .timeout(Duration::from_millis(4000))
        .send()
        .await
        .ok()?;
    let html = page_res.text().await.ok()?;
    let plain = extract_genius_lyrics_from_html(&html);
    if plain.len() < 25 {
        return None;
    }
    Some(LyricsCandidate {
        synced_lyrics: String::new(),
        plain_lyrics: plain,
        source: "Genius (Düz)".to_string(),
        lyrics_duration: 0.0,
        duration_gap: 0.0,
    })
}

fn extract_genius_lyrics_from_html(html: &str) -> String {
    let mut chunks = Vec::new();
    let mut cursor = html;
    let marker = "data-lyrics-container=\"true\"";
    while let Some(pos) = cursor.find(marker) {
        let Some(gt) = cursor[pos..].find('>') else {
            break;
        };
        let content_start = pos + gt + 1;
        let rest = &cursor[content_start..];
        // Walk nested <div> tags cleanly
        let mut depth = 1isize;
        let mut idx = 0usize;
        let mut end_idx = rest.len();
        while idx < rest.len() {
            let next_open = rest[idx..].find("<div");
            let next_close = rest[idx..].find("</div");
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    depth += 1;
                    idx += o + 4;
                }
                (_, Some(c)) => {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = idx + c;
                        break;
                    }
                    idx += c + 5;
                }
                _ => break,
            }
        }
        chunks.push(html_fragment_to_text(&rest[..end_idx]));
        cursor = &rest[end_idx.min(rest.len())..];
    }
    chunks.join("\n").trim().to_string()
}

fn html_fragment_to_text(raw: &str) -> String {
    let s = raw
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("</p>", "\n\n");
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        if ch == '<' {
            in_tag = true;
        } else if ch == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(ch);
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

// Provider 6: SarkiSozum.gen.tr (Turkish archive)
async fn fetch_sarkisozum(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
) -> Option<LyricsCandidate> {
    let a_slug = normalize_text(primary_artist).replace(' ', "-");
    let t_slug = normalize_text(clean_title).replace(' ', "-");
    if a_slug.is_empty() || t_slug.is_empty() {
        return None;
    }
    let direct = format!("https://www.sarkisozum.gen.tr/{a_slug}/{t_slug}-sarkisozu");
    let res = http
        .get(&direct)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3000))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let html = res.text().await.ok()?;
    let mut best_block = String::new();
    let mut cur = html.as_str();
    while let Some(s_pos) = cur.find("<div") {
        let Some(gt) = cur[s_pos..].find('>') else {
            break;
        };
        let body_start = s_pos + gt + 1;
        let Some(end_div) = cur[body_start..].find("</div>") else {
            break;
        };
        let block = &cur[body_start..body_start + end_div];
        let br_count = block.matches("<br").count();
        if br_count >= 5 && block.len() < 12000 && !block.contains("<script") {
            let txt = html_fragment_to_text(block);
            if txt.len() > best_block.len() {
                best_block = txt;
            }
        }
        cur = &cur[body_start + end_div + 6..];
    }
    if best_block.len() < 40 {
        return None;
    }
    Some(LyricsCandidate {
        synced_lyrics: String::new(),
        plain_lyrics: best_block,
        source: "SarkiSozum TR (Düz)".to_string(),
        lyrics_duration: 0.0,
        duration_gap: 0.0,
    })
}

// Provider 7: Lyrics.ovh
async fn fetch_lyrics_ovh(
    http: &reqwest::Client,
    clean_title: &str,
    primary_artist: &str,
) -> Option<LyricsCandidate> {
    if primary_artist.is_empty() || clean_title.is_empty() {
        return None;
    }
    let url = format!(
        "https://api.lyrics.ovh/v1/{}/{}",
        urlencoding::encode(primary_artist),
        urlencoding::encode(clean_title)
    );
    let res = http
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .timeout(Duration::from_millis(3000))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let v: Value = res.json().await.ok()?;
    let lyrics = v["lyrics"].as_str().unwrap_or("").trim().to_string();
    if lyrics.is_empty() {
        return None;
    }
    Some(LyricsCandidate {
        synced_lyrics: String::new(),
        plain_lyrics: lyrics,
        source: "Lyrics.ovh (Düz)".to_string(),
        lyrics_duration: 0.0,
        duration_gap: 0.0,
    })
}

fn find_ytdlp() -> String {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let py311 = PathBuf::from(&local)
            .join("Programs")
            .join("Python")
            .join("Python311")
            .join("Scripts")
            .join("yt-dlp.exe");
        if py311.exists() {
            return py311.to_string_lossy().to_string();
        }
    }
    "yt-dlp".to_string()
}

fn hidden_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn scan_audio_dir(dir: &Path, out: &mut Vec<Track>, max_depth: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in entries.flatten().take(150) {
        let p = ent.path();
        if p.is_dir() {
            if max_depth > 0 {
                scan_audio_dir(&p, out, max_depth - 1);
            }
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(ext.as_str(), "mp3" | "m4a" | "webm" | "flac" | "wav" | "ogg" | "opus") {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Parça")
            .to_string();
        let (artist, title) = if let Some((a, t)) = stem.split_once(" - ") {
            (a.trim().to_string(), t.trim().to_string())
        } else {
            ("Yerel Dosya".to_string(), stem)
        };
        let path_str = p.to_string_lossy().to_string();
        if out
            .iter()
            .any(|x| x.local_path.as_deref() == Some(path_str.as_str()))
        {
            continue;
        }
        out.push(Track {
            id: format!("local:{path_str}"),
            local_path: Some(path_str),
            title,
            artist,
            duration: 0.0,
            thumbnail: String::new(),
            query: String::new(),
            explicit: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LyricLine;

    #[test]
    fn test_clean_sped_up_metadata() {
        let (title, artist, _full, is_tempo) =
            clean_track_metadata("KOBZ - only you. (sped up)", "b7r0 audios");
        assert_eq!(title, "only you");
        assert_eq!(artist, "KOBZ");
        assert!(is_tempo);
    }

    #[test]
    fn test_live_continuous_auto_sync_pos_and_neg() {
        let mk = |t: f64, end: f64| LyricLine {
            time: t,
            end_time: end,
            text: Arc::from("test"),
            is_backing: false,
            speaker: 0,
            words: Vec::new(),
        };
        let lines = vec![mk(5.0, 8.0), mk(11.0, 14.0), mk(17.0, 20.0)];

        // Case 1: Audio is 2.4s AHEAD of lyrics -> expected offset ~ -2.4s
        let mut bins_neg = vec![0.005f32; 250];
        for (a, b) in [(26, 56), (86, 116), (146, 176)] {
            for v in &mut bins_neg[a..b] {
                *v = 0.25;
            }
        }
        let off_neg = estimate_live_lyrics_offset(&bins_neg, &lines, 22.0, 1.0, 0.0)
            .expect("Should detect negative live offset");
        assert!((off_neg - (-2.4)).abs() <= 0.3, "Expected ~-2.4s, got {off_neg}");

        // Case 2: Audio is 3.2s BEHIND lyrics -> expected offset ~ +3.2s
        let mut bins_pos = vec![0.005f32; 260];
        for (a, b) in [(82, 112), (142, 172), (202, 232)] {
            for v in &mut bins_pos[a..b] {
                *v = 0.25;
            }
        }
        let off_pos = estimate_live_lyrics_offset(&bins_pos, &lines, 24.5, 1.0, 0.0)
            .expect("Should detect positive live offset");
        assert!((off_pos - 3.2).abs() <= 0.3, "Expected ~+3.2s, got {off_pos}");
    }

    #[test]
    fn test_cyrillic_romanize_fallback_and_scoring() {
        assert!(has_non_latin_script("Привет мир"));
        assert!(!has_non_latin_script("Hello world"));
        assert_eq!(fallback_transliterate("Привет"), "Privet");

        let plain = LyricsCandidate {
            synced_lyrics: String::new(),
            plain_lyrics: "hello".to_string(),
            source: "Genius".to_string(),
            lyrics_duration: 180.0,
            duration_gap: 0.0,
        };
        let synced = LyricsCandidate {
            synced_lyrics: "[00:01.00]a\n[00:05.00]b\n[00:10.00]c\n[00:15.00]d".to_string(),
            plain_lyrics: String::new(),
            source: "LRCLIB".to_string(),
            lyrics_duration: 180.0,
            duration_gap: 0.0,
        };
        assert!(score_lyrics_candidate(&synced, 180.0, false) > score_lyrics_candidate(&plain, 180.0, false));
    }

    #[test]
    fn test_full_track_vocal_offset_and_plain_alignment() {
        let mk = |t: f64, end: f64| LyricLine {
            time: t,
            end_time: end,
            text: Arc::from("vocal line"),
            is_backing: false,
            speaker: 0,
            words: Vec::new(),
        };
        let lines = vec![mk(10.0, 14.0), mk(18.0, 22.0), mk(26.0, 30.0), mk(34.0, 38.0)];
        // Shift vocals +3.5s later than LRC timestamps
        let mut bins = vec![0.004f32; 450];
        for (a, b) in [(135, 175), (215, 255), (295, 335), (375, 415)] {
            for v in &mut bins[a..b] {
                *v = 0.28;
            }
        }
        let (off, _sc, _conf) = compute_full_track_vocal_offset(&bins, &lines, 1.0, false)
            .expect("Should find +3.5s full track offset");
        assert!((off - 3.5).abs() <= 0.3, "Expected ~3.5s, got {off}");

        // 0.0s protection: already-aligned track should lock cleanly to 0.0s
        let mut bins_zero = vec![0.004f32; 450];
        for (a, b) in [(100, 140), (180, 220), (260, 300), (340, 380)] {
            for v in &mut bins_zero[a..b] {
                *v = 0.28;
            }
        }
        let (off0, _sc0, _) = compute_full_track_vocal_offset(&bins_zero, &lines, 1.0, false)
            .expect("Should lock to 0.0s");
        assert!(off0.abs() < 0.05, "Expected 0.0s protection, got {off0}");

        // 2D sped-up tempo scale detection (1.20x slower timestamps in audio)
        let mut bins_sped = vec![0.004f32; 520];
        for l in &lines {
            let a = (l.time * 1.20 * 10.0) as usize;
            let b = (l.end_time * 1.20 * 10.0) as usize;
            for v in &mut bins_sped[a..b] {
                *v = 0.28;
            }
        }
        let (_off_s, scale_s, _) = compute_full_track_vocal_offset(&bins_sped, &lines, 1.15, true)
            .expect("Should detect 2D tempo scale");
        assert!((scale_s - 1.20).abs() <= 0.04, "Expected ~1.20x scale, got {scale_s}");

        let plain = "Line one here\nLine two here\nLine three here";
        let aligned = align_plain_lyrics_to_envelope(plain, &bins, 45.0);
        assert_eq!(aligned.len(), 3);
        assert!(aligned[0].time >= 12.0);
        assert!(aligned[2].end_time <= 45.0);
    }
}
