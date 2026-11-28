#![windows_subsystem = "windows"]

mod audio;
mod backend;
mod colors;
mod components;
mod discord_rpc;
mod icons;
mod message;
mod models;
mod theme;
mod tray;
mod views;

use audio::AudioEngine;
use backend::Backend;
use colors::AmbientPalette;
use components::cover::{cover_box, LruImageCache};
use discord_rpc::DiscordRpc;
use iced::keyboard::{self, key, Key};
use iced::widget::{
    button, column, container, mouse_area, operation, row, scrollable, slider, stack, svg, text,
    text_input, Id, Space,
};
use iced::{window, Alignment, Color, Element, Length, Subscription, Task, Theme};
use message::{Message, PlayPool};
use models::{
    parse_lrc, split_artists, ArtistProfile, LibraryFilter, LibraryLayout, LyricLine,
    LyricsCandidate, PersistedState, Playlist, RemotePlaylist, RepeatMode, Route, SearchArtist,
    SearchFilter, SettingsTab, SleepTimerMode, Track, UserAccount,
};
use rand::seq::SliceRandom;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{BG_BASE, TEXT_MUTED, TEXT_PRIMARY};

const EQ_FREQS: [&str; 10] = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

fn default_daily_mixes() -> Vec<Playlist> {
    vec![
        Playlist {
            id: "daily_mix_0".to_string(),
            kind: "playlists".to_string(),
            name: "En çok dinlediklerin".to_string(),
            author: Some("Dinleme geçmişin".to_string()),
            tracks: Vec::new(),
        },
        Playlist {
            id: "daily_mix_1".to_string(),
            kind: "playlists".to_string(),
            name: "Sana benzer şarkılar".to_string(),
            author: Some("Dinlediğin ve beğendiğin şarkılara göre".to_string()),
            tracks: Vec::new(),
        },
        Playlist {
            id: "daily_mix_2".to_string(),
            kind: "playlists".to_string(),
            name: "Bugün en çok dinlenenler".to_string(),
            author: Some("Tüm Sunify kullanıcıları · bugün".to_string()),
            tracks: Vec::new(),
        },
        Playlist {
            id: "daily_mix_3".to_string(),
            kind: "playlists".to_string(),
            name: "Favori sanatçıların".to_string(),
            author: Some("En çok dinlediğin sanatçılardan".to_string()),
            tracks: Vec::new(),
        },
        Playlist {
            id: "daily_mix_4".to_string(),
            kind: "playlists".to_string(),
            name: "Yeni keşifler".to_string(),
            author: Some("Tarzına uygun yeni sanatçılar ve keşifler".to_string()),
            tracks: Vec::new(),
        },
    ]
}

fn main_window_settings() -> window::Settings {
    let icon = tray::decode_app_icon_rgba()
        .and_then(|(rgba, w, h)| window::icon::from_rgba(rgba, w, h).ok());
    window::Settings {
        size: iced::Size::new(1280.0, 820.0),
        position: window::Position::Centered,
        decorations: false,
        transparent: false,
        icon,
        ..Default::default()
    }
}

pub fn main() -> iced::Result {
    iced::daemon(SunifyApp::boot, SunifyApp::update, SunifyApp::view)
        .title(SunifyApp::title)
        .theme(SunifyApp::theme)
        .style(|_, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::WHITE,
        })
        .subscription(SunifyApp::subscription)
        .run()
}

#[derive(Debug, Clone)]
enum ActiveModal {
    None,
    CreatePlaylist { name: String, import_url: String },
    AddToPlaylist(Track),
    Settings { email: String, password: String },
}

struct SunifyApp {
    backend: Backend,
    audio: AudioEngine,
    discord_rpc: DiscordRpc,
    tray: Option<tray::SystemTray>,
    win_id: Option<window::Id>,
    mini_win_id: Option<window::Id>,
    mini_player_enabled: bool,
    mini_pos: Option<iced::Point>,
    monitor_size: Option<iced::Size>,
    main_was_focused: bool,
    main_focused: bool,
    main_minimized: bool,
    mini_dismissed: bool,

    // Strict bounded RGBA texture cache + ambient palette
    images: LruImageCache,
    pending_images: HashSet<(String, u32)>,
    palette_cache: HashMap<String, AmbientPalette>,
    artist_avatars: HashMap<String, String>,
    dynamic_theme_enabled: bool,
    current_palette: AmbientPalette,
    target_palette: AmbientPalette,
    deep_link_rx: std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<(String, String)>>>,

    // Navigation
    route: Route,
    nav_stack: Vec<Route>,
    nav_pos: usize,

    // Data state
    playlists: Vec<Playlist>,
    daily_mixes: Vec<Playlist>,
    remote_playlists_loaded: Vec<Playlist>,
    liked: Vec<Track>,
    recent: Vec<Track>,
    cached_tracks: Vec<Track>,
    device_tracks: Vec<Track>,
    recommended_tracks: Vec<Track>,
    recommended_playlists: Vec<RemotePlaylist>,
    search_history: Vec<Track>,
    stats: HashMap<String, models::ListeningStat>,
    eq_gains: Vec<f32>,
    speed: f32,
    reverb: f32,
    normalization: bool,
    discord_rpc_enabled: bool,
    autoplay_enabled: bool,
    sleep_mode: SleepTimerMode,
    sleep_deadline: Option<Instant>,
    account: Option<UserAccount>,
    manual_lyric_offsets: HashMap<String, f64>,

    // Playback state
    original_queue: Vec<Track>,
    queue: Vec<Track>,
    queue_idx: usize,
    active_playlist_id: Option<String>,
    current_track: Option<Track>,
    play_req_seq: u64,
    pending_start_secs: f64,
    pending_auto_play: bool,
    last_state_save: Instant,
    last_live_sync: Instant,
    is_playing: bool,
    position: f64,
    duration: f64,
    shuffle: bool,
    repeat: RepeatMode,
    volume: f32,
    muted: bool,
    last_onset_sec: Option<f64>,

    // Library & Playlist view state
    lib_filter: LibraryFilter,
    lib_layout: LibraryLayout,
    lib_query: String,
    pl_search: String,
    pl_sort_asc: bool,

    // Artist view state
    artist_profiles: HashMap<String, ArtistProfile>,
    artist_loading: bool,
    artist_show_all: bool,
    followed_artists: HashSet<String>,

    // Lyrics view + Smart Auto-Sync + Smooth Animation state
    lyrics_open: bool,
    lyrics_source_menu_open: bool,
    lyrics_candidates: Vec<LyricsCandidate>,
    lyrics_source_idx: usize,
    parsed_lyrics: Arc<[LyricLine]>,
    lyrics_translations: Arc<[String]>,
    show_translation: bool,
    lyrics_translate_lang: String,
    lyrics_lang_menu_open: bool,
    lyrics_romanizations: Arc<[String]>,
    show_romanization: bool,
    lyrics_focus_mode: bool,
    lyrics_search_popover_open: bool,
    lyrics_search_title: String,
    lyrics_search_artist: String,
    preferred_lyric_sources: HashMap<String, String>,
    auto_sync_enabled: bool,
    lyrics_offset: f64,
    lyrics_tempo_scale: f64,
    lyrics_offset_is_auto: bool,
    auto_sync_high_confidence: bool,
    auto_sync_reason: String,
    pending_live_offset: Option<f64>,
    track_vocal_bins: Vec<f32>,
    lyrics_sync_pick_mode: bool,
    community_offset_applied: bool,
    smooth_scroll_idx: f32,
    anim_phase: f32,
    ambient_energy: f32,

    // Overlays
    spotlight_open: bool,
    spotlight_query: String,
    spotlight_filter: SearchFilter,
    spotlight_loading: bool,
    spotlight_results: Vec<Track>,
    spotlight_artists: Vec<SearchArtist>,
    spotlight_playlists: Vec<RemotePlaylist>,
    vol_popover_open: bool,
    eq_popover_open: bool,
    queue_drawer_open: bool,
    context_menu: Option<(Track, Option<String>)>,
    modal: ActiveModal,
    settings_tab: SettingsTab,
    playlist_importing: bool,
    downloaded_keys: HashSet<String>,
    downloading_keys: HashSet<String>,
    page_transition: f32,
    last_cache_prune: Instant,
    state_dirty: bool,
    home_cache_used: bool,
    toast: Option<String>,
}

impl SunifyApp {
    fn boot() -> (Self, Task<Message>) {
        let backend = Backend::new();
        let audio = AudioEngine::new();
        let discord_rpc = DiscordRpc::new();
        discord_rpc::register_windows_protocol();
        let (dl_tx, dl_rx) = std::sync::mpsc::channel::<(String, String)>();
        spawn_deep_link_listener(dl_tx);
        let deep_link_rx = Arc::new(std::sync::Mutex::new(dl_rx));

        let cli_deep_link = std::env::args()
            .skip(1)
            .find(|a| a.starts_with("sunify://"))
            .and_then(|a| discord_rpc::parse_deep_link_query(&a));

        let (main_id, open_main_task) = window::open(main_window_settings());
        let sys_tray = tray::SystemTray::new();

        let app = Self {
            backend: backend.clone(),
            audio,
            discord_rpc,
            tray: sys_tray,
            win_id: Some(main_id),
            mini_win_id: None,
            mini_player_enabled: true,
            mini_pos: None,
            monitor_size: None,
            main_was_focused: true,
            main_focused: true,
            main_minimized: false,
            mini_dismissed: false,
            images: LruImageCache::default(),
            pending_images: HashSet::new(),
            palette_cache: HashMap::new(),
            artist_avatars: HashMap::new(),
            dynamic_theme_enabled: true,
            current_palette: AmbientPalette::default(),
            target_palette: AmbientPalette::default(),
            deep_link_rx,
            route: Route::Home,
            nav_stack: vec![Route::Home],
            nav_pos: 0,
            playlists: Vec::new(),
            daily_mixes: default_daily_mixes(),
            remote_playlists_loaded: Vec::new(),
            liked: Vec::new(),
            recent: Vec::new(),
            cached_tracks: Vec::new(),
            device_tracks: Vec::new(),
            recommended_tracks: Vec::new(),
            recommended_playlists: Vec::new(),
            search_history: Vec::new(),
            stats: HashMap::new(),
            eq_gains: vec![0.0; 10],
            speed: 1.0,
            reverb: 0.0,
            normalization: false,
            discord_rpc_enabled: true,
            autoplay_enabled: true,
            sleep_mode: SleepTimerMode::Off,
            sleep_deadline: None,
            account: None,
            manual_lyric_offsets: HashMap::new(),
            original_queue: Vec::new(),
            queue: Vec::new(),
            queue_idx: 0,
            active_playlist_id: None,
            current_track: None,
            play_req_seq: 0,
            pending_start_secs: 0.0,
            pending_auto_play: true,
            last_state_save: Instant::now(),
            last_live_sync: Instant::now(),
            is_playing: false,
            position: 0.0,
            duration: 0.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            volume: 0.8,
            muted: false,
            last_onset_sec: None,
            lib_filter: LibraryFilter::All,
            lib_layout: LibraryLayout::Grid,
            lib_query: String::new(),
            pl_search: String::new(),
            pl_sort_asc: true,
            artist_profiles: HashMap::new(),
            artist_loading: false,
            artist_show_all: false,
            followed_artists: HashSet::new(),
            lyrics_open: false,
            lyrics_source_menu_open: false,
            lyrics_candidates: Vec::new(),
            lyrics_source_idx: 0,
            parsed_lyrics: Arc::from(Vec::new()),
            lyrics_translations: Arc::from(Vec::new()),
            show_translation: false,
            lyrics_translate_lang: "tr".to_string(),
            lyrics_lang_menu_open: false,
            lyrics_romanizations: Arc::from(Vec::new()),
            show_romanization: false,
            lyrics_focus_mode: false,
            lyrics_search_popover_open: false,
            lyrics_search_title: String::new(),
            lyrics_search_artist: String::new(),
            preferred_lyric_sources: HashMap::new(),
            auto_sync_enabled: true,
            lyrics_offset: 0.0,
            lyrics_tempo_scale: 1.0,
            lyrics_offset_is_auto: false,
            auto_sync_high_confidence: false,
            auto_sync_reason: "Otomatik senkron hazır".to_string(),
            pending_live_offset: None,
            track_vocal_bins: Vec::new(),
            lyrics_sync_pick_mode: false,
            community_offset_applied: false,
            smooth_scroll_idx: 0.0,
            anim_phase: 0.0,
            ambient_energy: 0.0,
            spotlight_open: false,
            spotlight_query: String::new(),
            spotlight_filter: SearchFilter::All,
            spotlight_loading: false,
            spotlight_results: Vec::new(),
            spotlight_artists: Vec::new(),
            spotlight_playlists: Vec::new(),
            vol_popover_open: false,
            eq_popover_open: false,
            queue_drawer_open: false,
            context_menu: None,
            modal: ActiveModal::None,
            settings_tab: SettingsTab::Account,
            playlist_importing: false,
            downloaded_keys: HashSet::new(),
            downloading_keys: HashSet::new(),
            page_transition: 1.0,
            last_cache_prune: Instant::now(),
            state_dirty: false,
            home_cache_used: false,
            toast: None,
        };
        // Prune bloated/stale audio cache (>180MB or >30min) and image disk cache (>40MB) on startup
        let _ = backend.prune_audio_cache(180 * 1024 * 1024, 30 * 60);
        backend.prune_img_cache(40 * 1024 * 1024);

        let b1 = backend.clone();
        let b2 = backend.clone();
        let b3 = backend.clone();
        let mut init_vec = vec![
            open_main_task.discard(),
            window::monitor_size(main_id).map(Message::MonitorSizeLoaded),
            Task::perform(async move { b3.load_home_cache().await }, Message::HomeCacheLoaded),
            Task::perform(async move { b1.load_state().await }, Message::StateLoaded),
            Task::perform(
                async move { b2.get_local_tracks().await },
                |(c, d)| Message::LocalTracksLoaded(c, d),
            ),
        ];
        if let Some((dl_id, dl_q)) = cli_deep_link {
            init_vec.push(Task::done(Message::DeepLinkPlay(dl_id, dl_q)));
        }
        let init_tasks = Task::batch(init_vec);

        (app, init_tasks)
    }

    fn title(&self, id: window::Id) -> String {
        if Some(id) == self.mini_win_id {
            "Sunify Mini".to_string()
        } else {
            "Sunify".to_string()
        }
    }

    fn theme(&self, _id: window::Id) -> Theme {
        Theme::Dark
    }

    /// Minimal CPU/GPU usage:
    /// - Transient 60fps window::frames() ONLY during brief ambient/page transitions while focused
    /// - Capped ~24 FPS (42ms) ONLY when playing AND Fullscreen Lyrics is open & focused
    /// - 400ms timer when playing on other views or minimized
    /// - 2000ms idle tick when paused (or 400ms briefly while debounced state flush is pending)
    fn subscription(&self) -> Subscription<Message> {
        let keys = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed { key, modifiers, .. } => {
                Some(Message::GlobalKeyPressed(key, modifiers))
            }
            _ => None,
        });
        let win_ev = window::events().map(|(id, ev)| Message::WindowEvent(id, ev));

        let animating_ambient = !self.current_palette.close_to(self.target_palette);
        let animating_ui = self.page_transition < 0.995
            || self.playlist_importing
            || !self.downloading_keys.is_empty();
        if self.main_focused && (animating_ambient || animating_ui) {
            Subscription::batch([
                keys,
                win_ev,
                window::frames().map(|_| Message::FrameTick),
                iced::time::every(Duration::from_millis(250)).map(|_| Message::Tick),
            ])
        } else if self.is_playing && self.lyrics_open && self.main_focused {
            Subscription::batch([
                keys,
                win_ev,
                iced::time::every(Duration::from_millis(42)).map(|_| Message::FrameTick),
                iced::time::every(Duration::from_millis(300)).map(|_| Message::Tick),
            ])
        } else if self.is_playing || self.state_dirty {
            Subscription::batch([
                keys,
                win_ev,
                iced::time::every(Duration::from_millis(400)).map(|_| Message::Tick),
            ])
        } else {
            Subscription::batch([
                keys,
                win_ev,
                iced::time::every(Duration::from_millis(600)).map(|_| Message::Tick),
            ])
        }
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::HomeCacheLoaded(cached) => {
                if let Some(c) = cached {
                    let mut tasks = self.queue_images_for_tracks(&c.recommended_tracks, 256);
                    for p in &c.recommended_playlists {
                        if !p.cover.is_empty() {
                            tasks.push(self.fetch_image_task(&p.cover, 256));
                        }
                    }
                    if !c.recommended_tracks.is_empty() {
                        self.recommended_tracks = c.recommended_tracks;
                    }
                    if !c.recommended_playlists.is_empty() {
                        self.recommended_playlists = c.recommended_playlists;
                    }
                    if c.daily_mixes.len() == self.daily_mixes.len() {
                        for (i, dm) in c.daily_mixes.into_iter().enumerate() {
                            if !dm.tracks.is_empty() {
                                tasks.extend(self.queue_images_for_tracks(&dm.tracks, 256));
                                self.daily_mixes[i].tracks = dm.tracks;
                            }
                        }
                    }
                    self.home_cache_used = true;
                    return Task::batch(tasks);
                }
                Task::none()
            }
            Message::DelayedHomeRefresh => {
                let mut tasks = self.build_home_recommendations_task();
                tasks.extend(self.populate_daily_mixes_tasks());
                Task::batch(tasks)
            }
            Message::WindowId(id) => {
                self.win_id = id;
                Task::none()
            }
            Message::StateLoaded(s) => {
                self.playlists = s.playlists;
                self.liked = s.liked;
                self.recent = s.recent;
                self.search_history = s.search_history;
                self.stats = s.stats;
                self.manual_lyric_offsets = s.manual_lyric_offsets;
                self.preferred_lyric_sources = s.preferred_lyric_sources;
                if let Some(lang) = s.lyrics_translate_lang {
                    if !lang.trim().is_empty() {
                        self.lyrics_translate_lang = lang;
                    }
                }
                if let Some(rom) = s.lyrics_romanize_enabled {
                    self.show_romanization = rom;
                }
                if let Some(foc) = s.lyrics_focus_mode {
                    self.lyrics_focus_mode = foc;
                }
                if let Some(mp) = s.mini_player_enabled {
                    self.mini_player_enabled = mp;
                }
                if s.eq_gains.len() == 10 {
                    self.eq_gains = s.eq_gains;
                }
                if let Some(sp) = s.speed {
                    self.speed = sp;
                    self.audio.set_speed(sp);
                }
                if let Some(rev) = s.reverb {
                    self.reverb = rev.clamp(0.0, 1.0);
                }
                if let Some(norm) = s.normalization {
                    self.normalization = norm;
                }
                if let Some(vol) = s.volume {
                    self.volume = vol.clamp(0.0, 1.0);
                }
                if let Some(m) = s.muted {
                    self.muted = m;
                }
                self.audio
                    .set_volume(if self.muted { 0.0 } else { self.volume });
                if let Some(rpc) = s.discord_rpc_enabled {
                    self.discord_rpc_enabled = rpc;
                }
                if let Some(ap) = s.autoplay_enabled {
                    self.autoplay_enabled = ap;
                }
                if let Some(asy) = s.auto_sync_enabled {
                    self.auto_sync_enabled = asy;
                }
                if let Some(dt) = s.dynamic_theme_enabled {
                    self.dynamic_theme_enabled = dt;
                }
                self.audio
                    .update_dsp(&self.eq_gains, self.reverb, self.normalization);
                self.account = s.account;
                self.active_playlist_id = s.last_playlist_id.clone().filter(|pl_id| {
                    views::playlist::resolve_playlist_tracks(
                        pl_id,
                        &self.liked,
                        &self.cached_tracks,
                        &self.device_tracks,
                        &self.playlists,
                        &self.daily_mixes,
                    )
                    .is_some()
                });

                let thumb_urls: Vec<String> = self
                    .recent
                    .iter()
                    .chain(self.liked.iter())
                    .take(20)
                    .filter(|t| !t.thumbnail.is_empty())
                    .map(|t| t.thumbnail.clone())
                    .collect();
                let mut tasks = Vec::with_capacity(thumb_urls.len() + 8);
                for url in thumb_urls {
                    tasks.push(self.fetch_image_task(&url, 256));
                }
                if self.home_cache_used {
                    // Refresh home recommendations & mixes quietly 4s after startup so resuming track gets 100% bandwidth
                    tasks.push(Task::perform(
                        async {
                            tokio::time::sleep(Duration::from_secs(4)).await;
                        },
                        |_| Message::DelayedHomeRefresh,
                    ));
                } else {
                    tasks.extend(self.build_home_recommendations_task());
                    tasks.extend(self.populate_daily_mixes_tasks());
                }

                // Resume last track, exact second, and playlist/queue!
                if let Some(last_tr) = s.last_track {
                    let saved_pos = s.last_position.unwrap_or(0.0).max(0.0);
                    let saved_queue = if !s.last_queue.is_empty() {
                        s.last_queue
                    } else {
                        vec![last_tr.clone()]
                    };
                    let saved_idx = s
                        .last_queue_idx
                        .unwrap_or(0)
                        .min(saved_queue.len().saturating_sub(1));
                    self.original_queue = saved_queue.clone();
                    self.queue = saved_queue;
                    self.queue_idx = saved_idx;
                    self.current_track = Some(last_tr.clone());
                    self.duration = last_tr.duration;
                    self.position = saved_pos;
                    self.pending_start_secs = saved_pos;
                    self.pending_auto_play = true;
                    self.is_playing = true;
                    self.play_req_seq += 1;
                    let seq = self.play_req_seq;

                    let offset_key = last_tr.lyric_offset_key();
                    if let Some(&manual) = self.manual_lyric_offsets.get(&offset_key) {
                        self.lyrics_offset = manual;
                        self.lyrics_offset_is_auto = false;
                        self.auto_sync_reason = "Manuel senkron kayıtlı".to_string();
                    }

                    if !last_tr.thumbnail.is_empty() {
                        tasks.push(self.fetch_image_task(&last_tr.thumbnail, 96));
                        tasks.push(self.fetch_image_task(&last_tr.thumbnail, 512));
                    }
                    let b_lyr = self.backend.clone();
                    let t_lyr = last_tr.clone();
                    let t_key = last_tr.key();
                    tasks.push(Task::perform(
                        async move { (t_key, b_lyr.get_lyrics(&t_lyr).await) },
                        |(k, c)| Message::LyricsLoaded(k, c),
                    ));
                    let b_aud = self.backend.clone();
                    let t_aud = last_tr.clone();
                    tasks.push(Task::perform(
                        async move { b_aud.resolve_and_stream_audio(&t_aud).await },
                        move |res| Message::AudioFileReady(seq, res),
                    ));
                    if let Some(pl_id) = self.active_playlist_id.clone() {
                        self.route = Route::Playlist(pl_id);
                    }
                }
                Task::batch(tasks)
            }
            Message::LocalTracksLoaded(cached, device) => {
                self.cached_tracks = cached;
                self.device_tracks = device;
                Task::none()
            }
            Message::HomeRecommendationsLoaded(tracks, pls) => {
                let mut tasks = self.queue_images_for_tracks(&tracks, 256);
                for p in &pls {
                    if !p.cover.is_empty() {
                        tasks.push(self.fetch_image_task(&p.cover, 256));
                    }
                }
                self.recommended_tracks = tracks.clone();
                self.recommended_playlists = pls;
                tasks.push(self.save_home_cache_task());
                let b_pw = self.backend.clone();
                tasks.push(Task::perform(
                    async move {
                        b_pw.prewarm_stream_urls(tracks).await;
                    },
                    |_| Message::DismissToast,
                ));
                Task::batch(tasks)
            }
            Message::DeepLinkPlay(id, query) => {
                let q = if !query.trim().is_empty() {
                    query
                } else {
                    id.clone()
                };
                if q.is_empty() {
                    return Task::none();
                }
                let b = self.backend.clone();
                self.toast = Some(format!("Sunify bağlantısı açılıyor: {q}"));
                Task::perform(
                    async move { b.search_tracks(q, 3).await.unwrap_or_default() },
                    |found| {
                        if let Some(first) = found.first().cloned() {
                            Message::PlayTrack(first, found, 0)
                        } else {
                            Message::DismissToast
                        }
                    },
                )
            }
            Message::DailyMixLoaded(idx, tracks) => {
                let mut tasks = self.queue_images_for_tracks(&tracks, 256);
                if let Some(mix) = self.daily_mixes.get_mut(idx) {
                    mix.tracks = tracks;
                }
                tasks.push(self.save_home_cache_task());
                Task::batch(tasks)
            }
            Message::Tick => {
                // Automatic 30-minute audio cache cleanup (keeps cache under 180 MB)
                if self.last_cache_prune.elapsed() >= Duration::from_secs(30 * 60) {
                    self.last_cache_prune = Instant::now();
                    let _ = self.backend.prune_audio_cache(180 * 1024 * 1024, 30 * 60);
                }
                let dl_pair = self
                    .deep_link_rx
                    .try_lock()
                    .ok()
                    .and_then(|rx| rx.try_recv().ok());
                if let Some((dl_id, dl_q)) = dl_pair {
                    return self.update(Message::DeepLinkPlay(dl_id, dl_q));
                }
                if let Some(tray) = &self.tray {
                    let actions = tray.poll_actions();
                    if let Some(act) = actions.into_iter().next() {
                        match act {
                            tray::TrayAction::ShowMain => {
                                return self.update(Message::RestoreMainWindow);
                            }
                            tray::TrayAction::TogglePlay => {
                                return self.update(Message::TogglePlay);
                            }
                            tray::TrayAction::Next => {
                                return self.update(Message::PlayNext);
                            }
                            tray::TrayAction::Prev => {
                                return self.update(Message::PlayPrev);
                            }
                            tray::TrayAction::Quit => {
                                return self.update(Message::QuitApp);
                            }
                        }
                    }
                }
                let snap = self.audio.snapshot();
                let mut tasks = Vec::new();
                if let Some(err) = self.audio.take_error() {
                    if snap.track_seq == self.play_req_seq {
                        self.is_playing = false;
                        self.toast = Some(format!("Oynatılamadı: {err}"));
                    }
                }
                if snap.has_track && snap.track_seq == self.play_req_seq {
                    self.is_playing = snap.is_playing;
                    self.position = snap.position_secs;
                    if snap.duration_secs > 0.0 {
                        let dur_changed = (self.duration - snap.duration_secs).abs() > 1.5;
                        self.duration = snap.duration_secs;
                        if dur_changed && !self.parsed_lyrics.is_empty() {
                            self.recompute_lyrics_tempo_scale();
                            if !self.auto_sync_high_confidence {
                                tasks.push(self.trigger_auto_sync_task());
                            }
                        }
                    }
                    if let Some(onset) = snap.detected_onset_sec {
                        if self.last_onset_sec != Some(onset) {
                            self.last_onset_sec = Some(onset);
                            if !self.auto_sync_high_confidence && !self.parsed_lyrics.is_empty() {
                                tasks.push(self.trigger_auto_sync_task());
                            }
                        }
                    }
                    if self.is_playing && self.last_state_save.elapsed() >= Duration::from_secs(5) {
                        self.state_dirty = true;
                    }
                    if self.state_dirty && self.last_state_save.elapsed() >= Duration::from_secs(2) {
                        tasks.push(self.flush_persist_task());
                    }
                    // Continuous live audio-to-lyrics alignment every 4s throughout the song
                    let has_manual = self
                        .current_track
                        .as_ref()
                        .map(|t| self.manual_lyric_offsets.contains_key(&t.lyric_offset_key()))
                        .unwrap_or(false);
                    if self.auto_sync_enabled
                        && self.is_playing
                        && !has_manual
                        && !self.parsed_lyrics.is_empty()
                        && self.last_live_sync.elapsed() >= Duration::from_secs(4)
                    {
                        self.last_live_sync = Instant::now();
                        let bins = self.audio.energy_envelope_snapshot();
                        if let Some(new_off) = backend::estimate_live_lyrics_offset(
                            &bins,
                            &self.parsed_lyrics,
                            self.position,
                            self.lyrics_tempo_scale,
                            self.lyrics_offset,
                        ) {
                            let jump = (new_off - self.lyrics_offset).abs();
                            // Require 2 consecutive consistent readings for large jumps (>1.5s)
                            let confirmed = if jump <= 1.5 {
                                true
                            } else if let Some(prev) = self.pending_live_offset {
                                (prev - new_off).abs() <= 0.8
                            } else {
                                self.pending_live_offset = Some(new_off);
                                false
                            };
                            if confirmed {
                                self.pending_live_offset = None;
                                self.lyrics_offset = new_off;
                                self.lyrics_offset_is_auto = true;
                                let sign = if new_off > 0.05 { "+" } else { "" };
                                self.auto_sync_reason =
                                    format!("Canlı ses senkronu ({sign}{new_off:.1}s)");
                            }
                        } else {
                            self.pending_live_offset = None;
                        }
                    }
                }
                if let Some(deadline) = self.sleep_deadline {
                    if Instant::now() >= deadline {
                        self.sleep_deadline = None;
                        self.sleep_mode = SleepTimerMode::Off;
                        self.audio.pause();
                        self.is_playing = false;
                        self.sync_discord_rpc();
                        self.toast = Some("Uyku zamanlayıcısı: Müzik duraklatıldı".to_string());
                    }
                }
                if snap.finished && snap.track_seq == self.play_req_seq {
                    self.audio.clear_finished();
                    if self.sleep_mode == SleepTimerMode::EndOfTrack {
                        self.sleep_mode = SleepTimerMode::Off;
                        self.sleep_deadline = None;
                        self.is_playing = false;
                        self.sync_discord_rpc();
                        self.toast = Some("Uyku zamanlayıcısı: Parça sonunda durduruldu".to_string());
                        return Task::none();
                    }
                    if self.repeat == RepeatMode::One {
                        self.audio.seek(0.0);
                        self.audio.play();
                    } else {
                        return self.update(Message::PlayNext);
                    }
                }
                if tasks.is_empty() {
                    Task::none()
                } else {
                    Task::batch(tasks)
                }
            }
            Message::FrameTick => {
                if !self.current_palette.close_to(self.target_palette) {
                    self.current_palette = self.current_palette.lerp(self.target_palette, 0.09);
                    if self.current_palette.close_to(self.target_palette) {
                        self.current_palette = self.target_palette;
                    }
                }
                let snap = self.audio.snapshot();
                if snap.has_track && snap.track_seq == self.play_req_seq {
                    self.position = snap.position_secs;
                }
                if self.page_transition < 1.0 {
                    self.page_transition = (self.page_transition + 0.12).min(1.0);
                }
                if self.playlist_importing || !self.downloading_keys.is_empty() {
                    self.anim_phase =
                        (self.anim_phase + 0.02).rem_euclid(std::f32::consts::TAU * 4.0);
                }
                if self.lyrics_open && self.is_playing {
                    self.anim_phase =
                        (self.anim_phase + 0.016).rem_euclid(std::f32::consts::TAU * 4.0);
                    let target_e = (self.audio.live_rms() * 3.8).clamp(0.0, 1.0);
                    if target_e > self.ambient_energy {
                        self.ambient_energy += (target_e - self.ambient_energy) * 0.25;
                    } else {
                        self.ambient_energy += (target_e - self.ambient_energy) * 0.08;
                    }
                    if !self.parsed_lyrics.is_empty() {
                        let eff_t = views::lyrics::effective_lyric_time(
                            self.position,
                            self.lyrics_offset,
                            self.lyrics_tempo_scale,
                        );
                        let target = views::lyrics::find_active_line(&self.parsed_lyrics, eff_t)
                            .unwrap_or(0) as f32;
                        let diff = target - self.smooth_scroll_idx;
                        if diff.abs() > 0.004 {
                            self.smooth_scroll_idx += diff * 0.14;
                            return self.scroll_lyrics_task(self.smooth_scroll_idx);
                        }
                    }
                } else if self.ambient_energy > 0.005 {
                    self.ambient_energy *= 0.85;
                }
                Task::none()
            }
            Message::GlobalKeyPressed(key, mods) => {
                if mods.command()
                    && matches!(key, Key::Character(ref c) if c.eq_ignore_ascii_case("k"))
                {
                    return self.update(Message::OpenSpotlight);
                }
                match key {
                    Key::Named(key::Named::Escape) => {
                        self.spotlight_open = false;
                        self.lyrics_open = false;
                        self.lyrics_source_menu_open = false;
                        self.lyrics_lang_menu_open = false;
                        self.lyrics_search_popover_open = false;
                        self.vol_popover_open = false;
                        self.eq_popover_open = false;
                        self.queue_drawer_open = false;
                        self.context_menu = None;
                        self.modal = ActiveModal::None;
                    }
                    Key::Named(key::Named::Space)
                        if !self.spotlight_open
                            && matches!(self.modal, ActiveModal::None)
                            && self.lib_query.is_empty()
                            && self.pl_search.is_empty() =>
                    {
                        self.audio.toggle_play();
                        self.is_playing = !self.is_playing;
                    }
                    _ => {}
                }
                Task::none()
            }
            Message::MonitorSizeLoaded(sz) => {
                self.monitor_size = sz;
                Task::none()
            }
            Message::WindowEvent(id, ev) => {
                if Some(id) == self.win_id {
                    match ev {
                        window::Event::Focused => {
                            let was_min = self.main_minimized;
                            self.main_was_focused = true;
                            self.main_focused = true;
                            self.main_minimized = false;
                            self.mini_dismissed = false;
                            let mut tasks = Vec::new();
                            if let Some(mid) = self.mini_win_id.take() {
                                tasks.push(window::close(mid));
                            }
                            if was_min {
                                tasks.extend(self.rehydrate_visible_covers());
                            }
                            if !tasks.is_empty() {
                                return Task::batch(tasks);
                            }
                        }
                        window::Event::Unfocused => {
                            self.main_focused = false;
                            if self.main_was_focused {
                                return self.open_mini_player_task();
                            }
                        }
                        window::Event::CloseRequested => {
                            return self.update(Message::CloseWindow);
                        }
                        _ => {}
                    }
                } else if Some(id) == self.mini_win_id {
                    match ev {
                        window::Event::Moved(pt) => {
                            self.mini_pos = Some(pt);
                        }
                        window::Event::CloseRequested => {
                            self.mini_win_id = None;
                            return window::close(id);
                        }
                        _ => {}
                    }
                }
                Task::none()
            }
            Message::DragWindow => self.win_id.map(window::drag).unwrap_or_else(Task::none),
            Message::DragMiniWindow => self.mini_win_id.map(window::drag).unwrap_or_else(Task::none),
            Message::CloseMiniPlayer => {
                self.mini_dismissed = true;
                if let Some(mid) = self.mini_win_id.take() {
                    return window::close(mid);
                }
                Task::none()
            }
            Message::RestoreMainWindow => {
                let mut tasks = Vec::new();
                if let Some(mid) = self.mini_win_id.take() {
                    tasks.push(window::close(mid));
                }
                self.main_minimized = false;
                self.main_focused = true;
                self.mini_dismissed = false;
                if let Some(wid) = self.win_id {
                    tasks.push(window::minimize(wid, false));
                    tasks.push(window::gain_focus(wid));
                } else {
                    let (new_id, open_task) = window::open(main_window_settings());
                    self.win_id = Some(new_id);
                    tasks.push(open_task.discard());
                }
                tasks.extend(self.rehydrate_visible_covers());
                Task::batch(tasks)
            }
            Message::ToggleMiniPlayer => {
                self.mini_player_enabled = !self.mini_player_enabled;
                let mut tasks = vec![self.persist_task()];
                if !self.mini_player_enabled {
                    if let Some(mid) = self.mini_win_id.take() {
                        tasks.push(window::close(mid));
                    }
                }
                Task::batch(tasks)
            }
            Message::MinimizeWindow => {
                self.main_minimized = true;
                self.main_focused = false;
                self.trim_background_textures();
                let mut tasks = Vec::new();
                if let Some(id) = self.win_id {
                    tasks.push(window::minimize(id, true));
                }
                tasks.push(self.open_mini_player_task());
                Task::batch(tasks)
            }
            Message::MaximizeWindow => self
                .win_id
                .map(window::toggle_maximize)
                .unwrap_or_else(Task::none),
            Message::CloseWindow => {
                // Close to system tray (zero GPU/VRAM), full exit is via tray menu "Çıkış"
                self.backend.save_state_sync(&self.build_persisted_state());
                self.main_focused = false;
                self.main_minimized = true;
                self.trim_background_textures();
                let mut tasks = Vec::new();
                if let Some(wid) = self.win_id.take() {
                    tasks.push(window::close(wid));
                }
                if self.is_playing {
                    tasks.push(self.open_mini_player_task());
                }
                Task::batch(tasks)
            }
            Message::QuitApp => {
                self.backend.save_state_sync(&self.build_persisted_state());
                let mut tasks = Vec::new();
                if let Some(mid) = self.mini_win_id.take() {
                    tasks.push(window::close(mid));
                }
                if let Some(wid) = self.win_id.take() {
                    tasks.push(window::close(wid));
                }
                tasks.push(iced::exit());
                Task::batch(tasks)
            }

            Message::Navigate(route) => self.navigate_to(route, true),
            Message::NavBack => {
                if self.nav_pos > 0 {
                    self.nav_pos -= 1;
                    let r = self.nav_stack[self.nav_pos].clone();
                    return self.navigate_to(r, false);
                }
                Task::none()
            }
            Message::NavForward => {
                if self.nav_pos + 1 < self.nav_stack.len() {
                    self.nav_pos += 1;
                    let r = self.nav_stack[self.nav_pos].clone();
                    return self.navigate_to(r, false);
                }
                Task::none()
            }
            Message::ScrollContinue(delta_x) => operation::scroll_by(
                Id::new(views::home::CONTINUE_SCROLL_ID),
                scrollable::AbsoluteOffset {
                    x: delta_x,
                    y: 0.0,
                },
            ),

            Message::PlayPoolTrack(pool_kind, idx) => {
                self.active_playlist_id = match &pool_kind {
                    PlayPool::Playlist(id) if !id.starts_with("remote_") => Some(id.clone()),
                    _ => None,
                };
                let tracks = self.resolve_pool(&pool_kind);
                if let Some(track) = tracks.get(idx).cloned() {
                    return self.update(Message::PlayTrack(track, tracks, idx));
                }
                Task::none()
            }
            Message::PlayAllPool(pool_kind, shuffle) => {
                self.active_playlist_id = match &pool_kind {
                    PlayPool::Playlist(id) if !id.starts_with("remote_") => Some(id.clone()),
                    _ => None,
                };
                let mut tracks = self.resolve_pool(&pool_kind);
                if tracks.is_empty() {
                    return Task::none();
                }
                if shuffle {
                    tracks.shuffle(&mut rand::thread_rng());
                }
                let first = tracks[0].clone();
                self.update(Message::PlayTrack(first, tracks, 0))
            }
            Message::PlayTrack(track, queue, idx) => {
                self.spotlight_open = false;
                self.context_menu = None;
                // Stop previous audio immediately so old track audio/position never bleeds into new track
                self.audio.stop();
                self.pending_start_secs = 0.0;
                self.pending_auto_play = true;
                if !queue.is_empty() {
                    self.original_queue = queue.clone();
                    if self.shuffle {
                        let mut rest: Vec<Track> = queue
                            .into_iter()
                            .enumerate()
                            .filter(|(i, _)| *i != idx)
                            .map(|(_, t)| t)
                            .collect();
                        rest.shuffle(&mut rand::thread_rng());
                        let mut shuffled = Vec::with_capacity(rest.len() + 1);
                        shuffled.push(track.clone());
                        shuffled.extend(rest);
                        self.queue = shuffled;
                        self.queue_idx = 0;
                    } else {
                        self.queue = queue;
                        self.queue_idx = idx.min(self.queue.len().saturating_sub(1));
                    }
                } else if self.queue.is_empty() {
                    self.original_queue = vec![track.clone()];
                    self.queue = vec![track.clone()];
                    self.queue_idx = 0;
                }
                self.smooth_scroll_idx = 0.0;
                self.lyrics_tempo_scale = 1.0;
                self.pending_live_offset = None;
                self.lyrics_source_menu_open = false;
                self.current_track = Some(track.clone());
                self.duration = track.duration;
                self.position = 0.0;
                self.is_playing = true;
                self.last_onset_sec = None;
                self.auto_sync_high_confidence = false;
                self.play_req_seq += 1;
                let seq = self.play_req_seq;

                let offset_key = track.lyric_offset_key();
                if let Some(&manual) = self.manual_lyric_offsets.get(&offset_key) {
                    self.lyrics_offset = manual;
                    self.lyrics_offset_is_auto = false;
                    self.auto_sync_reason = "Manuel senkron kayıtlı".to_string();
                } else {
                    self.lyrics_offset = 0.0;
                    self.lyrics_offset_is_auto = false;
                    self.auto_sync_reason = "Otomatik senkron taranıyor...".to_string();
                }

                self.recent.retain(|t| t.title != track.title);
                self.recent.insert(0, track.clone());
                self.recent.truncate(24);

                let sk = format!("{} - {}", track.artist, track.title);
                let stat = self.stats.entry(sk).or_insert_with(|| models::ListeningStat {
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    plays: 0,
                    thumbnail: track.thumbnail.clone(),
                });
                stat.plays += 1;

                let mut tasks = vec![self.persist_task()];
                if !track.thumbnail.is_empty() {
                    if self.dynamic_theme_enabled {
                        if let Some(&pal) = self.palette_cache.get(&track.thumbnail) {
                            self.target_palette = pal;
                        }
                    }
                    tasks.push(self.fetch_image_task(&track.thumbnail, 96));
                    tasks.push(self.fetch_image_task(&track.thumbnail, 512));
                }

                let b_lyr = self.backend.clone();
                let t_for_lyr = track.clone();
                let t_key = track.key();
                tasks.push(Task::perform(
                    async move {
                        let cands = b_lyr.get_lyrics(&t_for_lyr).await;
                        (t_key, cands)
                    },
                    |(k, cands)| Message::LyricsLoaded(k, cands),
                ));

                for art in split_artists(&track.artist).into_iter().take(2) {
                    let key = art.to_lowercase();
                    if !self.artist_avatars.contains_key(&key) {
                        let b_art = self.backend.clone();
                        tasks.push(Task::perform(
                            async move {
                                let res = b_art.get_artist_profile(art.clone()).await;
                                (art, res)
                            },
                            |(name, res)| Message::ArtistProfileLoaded(name, res),
                        ));
                    }
                }

                let b_aud = self.backend.clone();
                let tr = track.clone();
                tasks.push(Task::perform(
                    async move { b_aud.resolve_and_stream_audio(&tr).await },
                    move |res| Message::AudioFileReady(seq, res),
                ));

                // Background prefetch for the next 2 queued tracks so skipping is instant (0ms)
                for offset in 1..=2usize {
                    if let Some(next_tr) = self.queue.get(self.queue_idx + offset).cloned() {
                        let b_pf = self.backend.clone();
                        tasks.push(Task::perform(
                            async move {
                                let _ = b_pf.resolve_and_cache_audio(&next_tr).await;
                            },
                            |_| Message::DismissToast,
                        ));
                    }
                }

                // iTunes 600x600 HD cover fallback for local files or missing thumbnails
                if track.thumbnail.is_empty() {
                    let b_cv = self.backend.clone();
                    let t_key_cv = track.key();
                    let art_cv = track.artist.clone();
                    let ttl_cv = track.title.clone();
                    tasks.push(Task::perform(
                        async move {
                            let url = b_cv.fetch_itunes_hd_cover(&art_cv, &ttl_cv).await.unwrap_or_default();
                            (t_key_cv, url)
                        },
                        |(k, u)| Message::TrackCoverUpgraded(k, u),
                    ));
                }

                let b_comm = self.backend.clone();
                let t_comm = track.clone();
                tasks.push(Task::perform(
                    async move {
                        b_comm.record_community_play(&t_comm).await;
                    },
                    |_| Message::DismissToast,
                ));

                self.lyrics_translations = Arc::from(Vec::new());
                self.lyrics_romanizations = Arc::from(Vec::new());
                self.track_vocal_bins.clear();
                self.lyrics_sync_pick_mode = false;
                self.community_offset_applied = false;
                self.lyrics_lang_menu_open = false;
                self.lyrics_search_popover_open = false;
                self.lyrics_search_title = track.title.clone();
                self.lyrics_search_artist = track.artist.clone();
                self.sync_discord_rpc();
                self.toast = Some(format!("Yükleniyor: {}", track.title));
                Task::batch(tasks)
            }
            Message::AudioFileReady(seq, res) => {
                if seq != self.play_req_seq {
                    return Task::none();
                }
                match res {
                    Ok(backend::AudioReady::File(path)) => {
                        let dur = self.current_track.as_ref().map(|t| t.duration).unwrap_or(0.0);
                        let start = self.pending_start_secs;
                        let auto_play = self.pending_auto_play;
                        self.pending_start_secs = 0.0;
                        self.pending_auto_play = true;
                        let env_path = path.clone();
                        self.audio.load_file(path, dur, seq, start, auto_play);
                        self.toast = None;
                        return Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    audio::analyze_full_track_vocal_envelope(&env_path)
                                })
                                .await
                                .ok()
                                .flatten()
                            },
                            move |res| match res {
                                Some((bins, env_dur)) => {
                                    Message::TrackVocalEnvelopeReady(seq, bins, env_dur)
                                }
                                None => Message::DismissToast,
                            },
                        );
                    }
                    Ok(backend::AudioReady::Progressive {
                        stream,
                        total_len,
                        hint,
                        disk_path,
                    }) => {
                        let dur = self.current_track.as_ref().map(|t| t.duration).unwrap_or(0.0);
                        let start = self.pending_start_secs;
                        let auto_play = self.pending_auto_play;
                        self.pending_start_secs = 0.0;
                        self.pending_auto_play = true;
                        self.audio
                            .load_stream(stream, total_len, hint, dur, seq, start, auto_play);
                        self.toast = None;
                        return Task::perform(
                            async move {
                                for _ in 0..40 {
                                    if disk_path.is_file() {
                                        let p = disk_path.clone();
                                        if let Ok(Some(env)) = tokio::task::spawn_blocking(move || {
                                            audio::analyze_full_track_vocal_envelope(&p)
                                        })
                                        .await
                                        {
                                            return Some(env);
                                        }
                                    }
                                    tokio::time::sleep(Duration::from_millis(250)).await;
                                }
                                None
                            },
                            move |res| match res {
                                Some((bins, env_dur)) => {
                                    Message::TrackVocalEnvelopeReady(seq, bins, env_dur)
                                }
                                None => Message::DismissToast,
                            },
                        );
                    }
                    Err(e) => {
                        self.is_playing = false;
                        self.toast = Some(format!("Oynatılamadı: {e}"));
                    }
                }
                Task::none()
            }
            Message::TogglePlay => {
                self.audio.toggle_play();
                self.is_playing = !self.is_playing;
                self.sync_discord_rpc();
                self.persist_task()
            }
            Message::PlayNext => {
                if self.queue.is_empty() {
                    return Task::none();
                }
                let next_idx = self.queue_idx + 1;
                if next_idx < self.queue.len() {
                    let t = self.queue[next_idx].clone();
                    return self.update(Message::PlayTrack(t, Vec::new(), next_idx));
                } else if self.repeat == RepeatMode::All {
                    let t = self.queue[0].clone();
                    return self.update(Message::PlayTrack(t, Vec::new(), 0));
                } else if self.autoplay_enabled {
                    if let Some(cur) = &self.current_track {
                        let q = format!("{} {} mix", cur.artist, cur.title);
                        let b = self.backend.clone();
                        self.toast = Some("Otomatik radyo önerileri yükleniyor...".to_string());
                        return Task::perform(
                            async move { b.search_tracks(q, 8).await.unwrap_or_default() },
                            Message::AutoplayRadioLoaded,
                        );
                    }
                } else {
                    self.is_playing = false;
                    self.sync_discord_rpc();
                }
                Task::none()
            }
            Message::PlayPrev => {
                if self.position > 3.0 {
                    self.audio.seek(0.0);
                    return Task::none();
                }
                if self.queue_idx > 0 && !self.queue.is_empty() {
                    let prev_idx = self.queue_idx - 1;
                    let t = self.queue[prev_idx].clone();
                    return self.update(Message::PlayTrack(t, Vec::new(), prev_idx));
                } else if self.repeat == RepeatMode::All && !self.queue.is_empty() {
                    let last = self.queue.len() - 1;
                    let t = self.queue[last].clone();
                    return self.update(Message::PlayTrack(t, Vec::new(), last));
                }
                Task::none()
            }
            Message::ToggleShuffle => {
                self.shuffle = !self.shuffle;
                if self.queue.len() > 1 {
                    let cur_key = self.current_track.as_ref().map(|t| t.key());
                    if self.shuffle {
                        if self.original_queue.is_empty() {
                            self.original_queue = self.queue.clone();
                        }
                        let mut rest: Vec<Track> = self
                            .queue
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != self.queue_idx)
                            .map(|(_, t)| t.clone())
                            .collect();
                        rest.shuffle(&mut rand::thread_rng());
                        let mut new_q = Vec::with_capacity(self.queue.len());
                        if let Some(cur) = self.current_track.clone() {
                            new_q.push(cur);
                        }
                        new_q.extend(rest);
                        self.queue = new_q;
                        self.queue_idx = 0;
                    } else if !self.original_queue.is_empty() {
                        self.queue = self.original_queue.clone();
                        if let Some(ck) = cur_key {
                            if let Some(pos) = self.queue.iter().position(|t| t.key() == ck) {
                                self.queue_idx = pos;
                            }
                        }
                    }
                }
                self.toast = Some(if self.shuffle {
                    "Karıştırma açık".to_string()
                } else {
                    "Karıştırma kapalı".to_string()
                });
                Task::none()
            }
            Message::CycleRepeat => {
                self.repeat = match self.repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.toast = Some(match self.repeat {
                    RepeatMode::Off => "Tekrar kapalı".to_string(),
                    RepeatMode::All => "Tümünü tekrarla".to_string(),
                    RepeatMode::One => "Tek parçayı tekrarla".to_string(),
                });
                Task::none()
            }
            Message::SeekRatio(r) => {
                if self.duration > 0.0 {
                    let target = (r.clamp(0.0, 1.0) as f64) * self.duration;
                    self.position = target;
                    self.audio.seek(target);
                    if self.lyrics_open && !self.parsed_lyrics.is_empty() {
                        let eff_t = views::lyrics::effective_lyric_time(
                            self.position,
                            self.lyrics_offset,
                            self.lyrics_tempo_scale,
                        );
                        self.smooth_scroll_idx =
                            views::lyrics::find_active_line(&self.parsed_lyrics, eff_t)
                                .unwrap_or(0) as f32;
                        return self.scroll_lyrics_task(self.smooth_scroll_idx);
                    }
                }
                Task::none()
            }
            Message::SeekSeconds(s) => {
                self.position = s.max(0.0);
                self.audio.seek(self.position);
                if self.lyrics_open && !self.parsed_lyrics.is_empty() {
                    let eff_t = views::lyrics::effective_lyric_time(
                        self.position,
                        self.lyrics_offset,
                        self.lyrics_tempo_scale,
                    );
                    self.smooth_scroll_idx =
                        views::lyrics::find_active_line(&self.parsed_lyrics, eff_t).unwrap_or(0)
                            as f32;
                    return self.scroll_lyrics_task(self.smooth_scroll_idx);
                }
                Task::none()
            }
            Message::SetVolume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                self.muted = self.volume <= 0.001;
                self.audio
                    .set_volume(if self.muted { 0.0 } else { self.volume });
                self.persist_task()
            }
            Message::AdjustVolume(delta) => {
                self.volume = (self.volume + delta).clamp(0.0, 1.0);
                self.muted = self.volume <= 0.001;
                self.audio
                    .set_volume(if self.muted { 0.0 } else { self.volume });
                self.persist_task()
            }
            Message::ToggleMute => {
                self.muted = !self.muted;
                self.audio
                    .set_volume(if self.muted { 0.0 } else { self.volume });
                self.persist_task()
            }
            Message::ToggleVolumePopover => {
                self.vol_popover_open = !self.vol_popover_open;
                self.eq_popover_open = false;
                Task::none()
            }
            Message::ToggleLike(t) => {
                if let Some(pos) = self.liked.iter().position(|x| x.key() == t.key()) {
                    self.liked.remove(pos);
                    self.toast = Some("Beğenilenlerden çıkarıldı".to_string());
                } else {
                    self.liked.insert(0, t);
                    self.toast = Some("Beğenilenlere eklendi".to_string());
                }
                self.persist_task()
            }
            Message::AddToQueue(t) => {
                self.queue.push(t);
                self.context_menu = None;
                self.toast = Some("Sıraya eklendi".to_string());
                Task::none()
            }
            Message::AddPlaylistToQueue(pl_id) => {
                let tracks = self.resolve_pool(&PlayPool::Playlist(pl_id));
                let count = tracks.len();
                self.queue.extend(tracks);
                self.toast = Some(format!("{count} parça sıraya eklendi"));
                Task::none()
            }
            Message::ClearQueue => {
                self.queue.clear();
                self.queue_idx = 0;
                Task::none()
            }
            Message::ToggleQueueDrawer => {
                self.queue_drawer_open = !self.queue_drawer_open;
                self.eq_popover_open = false;
                self.vol_popover_open = false;
                Task::none()
            }
            Message::ToggleEqPopover => {
                self.eq_popover_open = !self.eq_popover_open;
                self.vol_popover_open = false;
                self.queue_drawer_open = false;
                Task::none()
            }
            Message::SetEqGain(idx, val) => {
                if idx < self.eq_gains.len() {
                    self.eq_gains[idx] = val;
                    self.audio
                        .update_dsp(&self.eq_gains, self.reverb, self.normalization);
                }
                self.persist_task()
            }
            Message::ApplyEqPreset(name) => {
                let preset: [f32; 10] = match name {
                    "bass" => [6.5, 5.5, 4.0, 2.0, 0.5, 0.0, -0.5, 0.0, 1.0, 1.5],
                    "vocal" => [-2.5, -2.0, -1.0, 0.5, 3.0, 4.5, 4.0, 2.5, 1.0, 0.0],
                    "acoustic" => [2.5, 2.0, 1.0, 0.0, 1.5, 2.0, 2.5, 3.0, 2.0, 1.5],
                    "night" => [3.0, 2.0, 0.5, -1.0, -1.5, 0.0, 1.0, 1.5, -1.0, -2.0],
                    "electronic" => [5.0, 4.0, 1.5, 0.0, -1.0, 1.5, 1.0, 2.5, 4.0, 4.5],
                    "treble" => [-2.0, -1.5, -1.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.5, 6.0],
                    _ => [0.0; 10],
                };
                self.eq_gains = preset.to_vec();
                self.audio
                    .update_dsp(&self.eq_gains, self.reverb, self.normalization);
                self.persist_task()
            }
            Message::ApplyMoodPreset(mood) => {
                let (sp, rev) = match mood {
                    "slowed" => (0.84, 0.36),
                    "nightcore" => (1.22, 0.08),
                    "chill" => (0.90, 0.16),
                    _ => (1.0, 0.0),
                };
                self.speed = sp;
                self.reverb = rev;
                self.audio.set_speed(sp);
                self.audio
                    .update_dsp(&self.eq_gains, self.reverb, self.normalization);
                self.persist_task()
            }
            Message::SetReverb(r) => {
                self.reverb = r.clamp(0.0, 1.0);
                self.audio
                    .update_dsp(&self.eq_gains, self.reverb, self.normalization);
                self.persist_task()
            }
            Message::ToggleNormalization => {
                self.normalization = !self.normalization;
                self.audio
                    .update_dsp(&self.eq_gains, self.reverb, self.normalization);
                self.persist_task()
            }
            Message::ResetEq => {
                self.eq_gains.fill(0.0);
                self.reverb = 0.0;
                self.normalization = false;
                self.speed = 1.0;
                self.audio.set_speed(1.0);
                self.audio.update_dsp(&self.eq_gains, 0.0, false);
                self.persist_task()
            }
            Message::SetSpeed(sp) => {
                self.speed = sp;
                self.audio.set_speed(sp);
                self.persist_task()
            }
            Message::SetSleepTimer(mode) => {
                self.sleep_mode = mode;
                self.sleep_deadline = match mode {
                    SleepTimerMode::Off | SleepTimerMode::EndOfTrack => None,
                    SleepTimerMode::Minutes(m) => Some(Instant::now() + Duration::from_secs(m * 60)),
                };
                self.toast = Some(match mode {
                    SleepTimerMode::Off => "Uyku zamanlayıcısı kapatıldı".to_string(),
                    SleepTimerMode::EndOfTrack => "Parça sonunda durdurulacak".to_string(),
                    SleepTimerMode::Minutes(m) => format!("Uyku zamanlayıcısı: {m} dk"),
                });
                Task::none()
            }
            Message::ToggleDiscordRpc => {
                self.discord_rpc_enabled = !self.discord_rpc_enabled;
                if self.discord_rpc_enabled {
                    self.sync_discord_rpc();
                } else {
                    self.discord_rpc.clear();
                }
                self.persist_task()
            }
            Message::ToggleAutoplay => {
                self.autoplay_enabled = !self.autoplay_enabled;
                self.persist_task()
            }
            Message::AutoplayRadioLoaded(found) => {
                let played_keys: HashSet<String> = self
                    .recent
                    .iter()
                    .take(15)
                    .map(|t| t.key())
                    .collect();
                let fresh: Vec<Track> = found
                    .into_iter()
                    .filter(|t| !played_keys.contains(&t.key()))
                    .collect();
                if let Some(first) = fresh.first().cloned() {
                    let start_idx = self.queue.len();
                    self.queue.extend(fresh.clone());
                    self.original_queue.extend(fresh);
                    return self.update(Message::PlayTrack(first, Vec::new(), start_idx));
                }
                self.is_playing = false;
                Task::none()
            }
            Message::TrackCoverUpgraded(track_key, url) => {
                if !url.is_empty() {
                    if let Some(ct) = &mut self.current_track {
                        if ct.key() == track_key {
                            ct.thumbnail = url.clone();
                            self.sync_discord_rpc();
                            return Task::batch([
                                self.fetch_image_task(&url, 96),
                                self.fetch_image_task(&url, 512),
                            ]);
                        }
                    }
                }
                Task::none()
            }
            Message::DownloadTrack(t) => {
                self.context_menu = None;
                let tk = t.key();
                self.downloading_keys.insert(tk.clone());
                self.toast = Some(format!("İndiriliyor: {}", t.title));
                let b = self.backend.clone();
                Task::perform(
                    async move {
                        let res = b.download_track(&t).await;
                        (String::new(), tk, res)
                    },
                    |(pl_id, k, res)| Message::PlaylistTrackDownloaded(pl_id, k, res),
                )
            }
            Message::DeleteDownloadedTrack(t) => {
                self.context_menu = None;
                let removed = self.backend.delete_downloaded_track(&t);
                self.downloaded_keys.remove(&t.key());
                if removed {
                    self.toast = Some(format!("Cihazdan silindi: {}", t.title));
                    let b = self.backend.clone();
                    return Task::perform(
                        async move { b.get_local_tracks().await },
                        |(c, d)| Message::LocalTracksLoaded(c, d),
                    );
                }
                Task::none()
            }
            Message::DownloadPlaylist(pl_id) => {
                let tracks = self.resolve_pool(&PlayPool::Playlist(pl_id.clone()));
                let mut tasks = Vec::new();
                for t in tracks {
                    let tk = t.key();
                    if self.downloaded_keys.contains(&tk) || self.downloading_keys.contains(&tk) {
                        continue;
                    }
                    self.downloading_keys.insert(tk.clone());
                    let b = self.backend.clone();
                    let pid = pl_id.clone();
                    tasks.push(Task::perform(
                        async move {
                            let res = b.download_track(&t).await;
                            (pid, tk, res)
                        },
                        |(p, k, r)| Message::PlaylistTrackDownloaded(p, k, r),
                    ));
                }
                if tasks.is_empty() {
                    self.toast = Some("Listedeki tüm parçalar zaten indirilmiş".to_string());
                    Task::none()
                } else {
                    self.toast = Some(format!("{} parça indiriliyor...", tasks.len()));
                    Task::batch(tasks)
                }
            }
            Message::PlaylistTrackDownloaded(_pl_id, tk, res) => {
                self.downloading_keys.remove(&tk);
                match res {
                    Ok(_) => {
                        self.downloaded_keys.insert(tk);
                        if self.downloading_keys.is_empty() {
                            self.toast = Some("İndirme tamamlandı".to_string());
                            let b = self.backend.clone();
                            return Task::perform(
                                async move { b.get_local_tracks().await },
                                |(c, d)| Message::LocalTracksLoaded(c, d),
                            );
                        }
                    }
                    Err(e) => {
                        self.toast = Some(format!("İndirme hatası: {e}"));
                    }
                }
                Task::none()
            }
            Message::DeletePlaylistDownloads(pl_id) => {
                let tracks = self.resolve_pool(&PlayPool::Playlist(pl_id));
                let mut count = 0usize;
                for t in &tracks {
                    if self.backend.delete_downloaded_track(t) {
                        self.downloaded_keys.remove(&t.key());
                        count += 1;
                    }
                }
                self.toast = Some(format!("{count} indirilen parça cihazdan silindi"));
                let b = self.backend.clone();
                Task::perform(
                    async move { b.get_local_tracks().await },
                    |(c, d)| Message::LocalTracksLoaded(c, d),
                )
            }
            Message::SaveRemotePlaylist(pl_id) => {
                if let Some(rp) = self
                    .remote_playlists_loaded
                    .iter()
                    .find(|p| p.id == pl_id)
                    .cloned()
                {
                    if !self.playlists.iter().any(|p| p.id == rp.id) {
                        let name = rp.name.clone();
                        self.playlists.insert(0, rp);
                        self.toast = Some(format!("\"{name}\" kitaplığa kaydedildi"));
                        let mut tasks = vec![self.persist_task()];
                        // Auto-sync to Supabase account if logged in so it's preserved across devices!
                        if let Some(acc) = &self.account {
                            let b = self.backend.clone();
                            let tok = acc.access_token.clone();
                            let rtok = acc.refresh_token.clone();
                            let uid = acc.user_id.clone();
                            let pls = self.playlists.clone();
                            let liked = self.liked.clone();
                            let stats = self.stats.clone();
                            tasks.push(Task::perform(
                                async move {
                                    b.supabase_push(&tok, &rtok, &uid, &pls, &liked, &stats).await
                                },
                                Message::SupabasePushDone,
                            ));
                        }
                        return Task::batch(tasks);
                    }
                }
                Task::none()
            }
            Message::DownloadFinished(res) => {
                match res {
                    Ok(dir) => {
                        self.toast = Some(format!("İndirildi: {dir}"));
                        let b = self.backend.clone();
                        return Task::perform(
                            async move { b.get_local_tracks().await },
                            |(c, d)| Message::LocalTracksLoaded(c, d),
                        );
                    }
                    Err(e) => self.toast = Some(format!("İndirme hatası: {e}")),
                }
                Task::none()
            }
            Message::OpenContextMenu(t, rm_target) => {
                self.context_menu = Some((t, rm_target));
                Task::none()
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
                Task::none()
            }

            Message::ImageFetched(url, bucket, data) => {
                self.pending_images.remove(&(url.clone(), bucket));
                if let Some((w, h, rgba, pal)) = data {
                    self.palette_cache.insert(url.clone(), pal);
                    let is_active_cover = self
                        .current_track
                        .as_ref()
                        .map(|t| t.thumbnail == url)
                        .unwrap_or(false);
                    let is_active_artist = matches!(
                        &self.route,
                        Route::Artist(name)
                            if self
                                .artist_profiles
                                .get(&name.to_lowercase())
                                .map(|p| p.avatar == url)
                                .unwrap_or(false)
                    );
                    if self.dynamic_theme_enabled && (is_active_cover || is_active_artist) {
                        self.target_palette = pal;
                    }
                    let handle = iced::widget::image::Handle::from_rgba(w, h, rgba);
                    self.images.insert(url, bucket, handle);
                }
                Task::none()
            }

            // Spotlight
            Message::OpenSpotlight => {
                self.spotlight_open = true;
                self.spotlight_query.clear();
                self.spotlight_filter = SearchFilter::All;
                self.spotlight_results.clear();
                self.spotlight_artists.clear();
                self.spotlight_playlists.clear();
                operation::focus(Id::new(views::search_modal::SPOTLIGHT_INPUT_ID))
            }
            Message::CloseSpotlight => {
                self.spotlight_open = false;
                Task::none()
            }
            Message::SetSearchFilter(f) => {
                self.spotlight_filter = f;
                Task::none()
            }
            Message::SpotlightQueryChanged(q) => {
                self.spotlight_query = q.clone();
                let trimmed = q.trim().to_string();
                if trimmed.is_empty() {
                    self.spotlight_loading = false;
                    self.spotlight_results.clear();
                    self.spotlight_artists.clear();
                    self.spotlight_playlists.clear();
                    return Task::none();
                }
                self.spotlight_loading = true;
                let b = self.backend.clone();
                let q_ret = trimmed.clone();
                Task::perform(
                    async move {
                        let (tr, ar, pl) = tokio::join!(
                            b.search_tracks(trimmed.clone(), 12),
                            b.search_artists(trimmed.clone(), 6),
                            b.search_playlists(trimmed, 8),
                        );
                        (q_ret, tr.unwrap_or_default(), ar, pl)
                    },
                    |(q, tr, ar, pl)| Message::SpotlightResults(q, tr, ar, pl),
                )
            }
            Message::SpotlightResults(q, tracks, artists, playlists) => {
                if self.spotlight_query.trim() == q {
                    self.spotlight_loading = false;
                    let mut tasks = self.queue_images_for_tracks(&tracks, 96);
                    for a in &artists {
                        if !a.avatar.is_empty() {
                            tasks.push(self.fetch_image_task(&a.avatar, 96));
                        }
                    }
                    for p in &playlists {
                        if !p.cover.is_empty() {
                            tasks.push(self.fetch_image_task(&p.cover, 96));
                        }
                    }
                    self.spotlight_results = tracks;
                    self.spotlight_artists = artists;
                    self.spotlight_playlists = playlists;
                    return Task::batch(tasks);
                }
                Task::none()
            }
            Message::OpenRemotePlaylist(rp) => {
                self.spotlight_open = false;
                if self.remote_playlists_loaded.iter().any(|p| p.id == rp.id) {
                    return self.navigate_to(Route::Playlist(rp.id), true);
                }
                let b = self.backend.clone();
                self.toast = Some(format!("\"{}\" yükleniyor...", rp.title));
                Task::perform(
                    async move { b.load_remote_playlist(&rp).await },
                    Message::RemotePlaylistLoaded,
                )
            }
            Message::RemotePlaylistLoaded(res) => {
                match res {
                    Ok(pl) => {
                        let pl_id = pl.id.clone();
                        let mut tasks = self.queue_images_for_tracks(&pl.tracks, 96);
                        self.remote_playlists_loaded.retain(|p| p.id != pl_id);
                        self.remote_playlists_loaded.insert(0, pl);
                        self.remote_playlists_loaded.truncate(15);
                        self.toast = None;
                        tasks.push(self.navigate_to(Route::Playlist(pl_id), true));
                        return Task::batch(tasks);
                    }
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::ClearSearchHistory => {
                self.search_history.clear();
                self.persist_task()
            }
            Message::RemoveSearchHistory(idx) => {
                if idx < self.search_history.len() {
                    self.search_history.remove(idx);
                }
                self.persist_task()
            }

            // Library & Playlists
            Message::SetLibraryFilter(f) => {
                self.lib_filter = f;
                Task::none()
            }
            Message::SetLibraryLayout(l) => {
                self.lib_layout = l;
                Task::none()
            }
            Message::SetLibrarySearch(q) => {
                self.lib_query = q;
                Task::none()
            }
            Message::OpenCreatePlaylistModal => {
                self.modal = ActiveModal::CreatePlaylist {
                    name: String::new(),
                    import_url: String::new(),
                };
                Task::none()
            }
            Message::CreatePlaylistNameChanged(name) => {
                if let ActiveModal::CreatePlaylist { import_url, .. } = &self.modal {
                    self.modal = ActiveModal::CreatePlaylist {
                        name,
                        import_url: import_url.clone(),
                    };
                }
                Task::none()
            }
            Message::ImportPlaylistUrlChanged(url) => {
                if let ActiveModal::CreatePlaylist { name, .. } = &self.modal {
                    self.modal = ActiveModal::CreatePlaylist {
                        name: name.clone(),
                        import_url: url,
                    };
                }
                Task::none()
            }
            Message::ImportPlaylistSubmit => {
                if self.playlist_importing {
                    return Task::none();
                }
                if let ActiveModal::CreatePlaylist { import_url, .. } = &self.modal {
                    let u = import_url.trim().to_string();
                    if !u.is_empty() {
                        let b = self.backend.clone();
                        self.playlist_importing = true;
                        self.toast = Some("Çalma listesi ve kapaklar içe aktarılıyor...".to_string());
                        return Task::perform(
                            async move { b.import_playlist(u).await },
                            Message::ImportPlaylistDone,
                        );
                    }
                }
                Task::none()
            }
            Message::ImportPlaylistDone(res) => {
                self.playlist_importing = false;
                match res {
                    Ok(pl) => {
                        let count = pl.tracks.len();
                        let name = pl.name.clone();
                        let tasks = self.queue_images_for_tracks(&pl.tracks, 96);
                        self.playlists.insert(0, pl);
                        self.modal = ActiveModal::None;
                        self.toast = Some(format!("\"{name}\" ({count} parça) içe aktarıldı"));
                        let mut all_t = tasks;
                        all_t.push(self.persist_task());
                        return Task::batch(all_t);
                    }
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::ConfirmCreatePlaylist => {
                if let ActiveModal::CreatePlaylist { name, .. } = &self.modal {
                    let clean = name.trim().to_string();
                    if !clean.is_empty() {
                        let id = format!(
                            "pl_{}",
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(1)
                        );
                        self.playlists.insert(
                            0,
                            Playlist {
                                id,
                                kind: "playlists".to_string(),
                                name: clean.clone(),
                                author: Some("Sunify".to_string()),
                                tracks: Vec::new(),
                            },
                        );
                        self.modal = ActiveModal::None;
                        self.toast = Some(format!("\"{clean}\" oluşturuldu"));
                        return self.persist_task();
                    }
                }
                Task::none()
            }
            Message::OpenAddToPlaylistModal(t) => {
                self.context_menu = None;
                self.modal = ActiveModal::AddToPlaylist(t);
                Task::none()
            }
            Message::AddTrackToPlaylist(pl_id, t) => {
                if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == pl_id) {
                    let name = pl.name.clone();
                    pl.tracks.push(t);
                    self.toast = Some(format!("\"{name}\" listesine eklendi"));
                }
                self.modal = ActiveModal::None;
                self.persist_task()
            }
            Message::DeletePlaylist(pl_id) => {
                self.playlists.retain(|p| p.id != pl_id);
                if self.active_playlist_id.as_deref() == Some(pl_id.as_str()) {
                    self.active_playlist_id = None;
                }
                let mut tasks = vec![self.persist_task()];
                tasks.push(self.navigate_to(Route::Library, true));
                Task::batch(tasks)
            }
            Message::RemoveTrackFromPlaylist(pl_id, idx) => {
                if pl_id == "liked" {
                    if idx < self.liked.len() {
                        self.liked.remove(idx);
                    }
                } else if let Some(pl) = self.playlists.iter_mut().find(|p| p.id == pl_id) {
                    if idx < pl.tracks.len() {
                        pl.tracks.remove(idx);
                    }
                }
                self.context_menu = None;
                self.persist_task()
            }
            Message::SetPlaylistSearch(q) => {
                self.pl_search = q;
                Task::none()
            }
            Message::TogglePlaylistSort => {
                self.pl_sort_asc = !self.pl_sort_asc;
                Task::none()
            }

            // Artist View
            Message::ArtistProfileLoaded(name, res) => {
                self.artist_loading = false;
                if let Ok(prof) = res {
                    let key = name.to_lowercase();
                    if !prof.avatar.is_empty() {
                        self.artist_avatars.insert(key.clone(), prof.avatar.clone());
                    }
                    let mut tasks = self.queue_images_for_tracks(&prof.tracks, 96);
                    for rel in &prof.releases {
                        if !rel.cover.is_empty() {
                            tasks.push(self.fetch_image_task(&rel.cover, 256));
                        }
                    }
                    if !prof.avatar.is_empty() {
                        tasks.push(self.fetch_image_task(&prof.avatar, 256));
                    }
                    self.artist_profiles.insert(key, prof);
                    return Task::batch(tasks);
                }
                Task::none()
            }
            Message::ToggleFollowArtist(name) => {
                let key = name.to_lowercase();
                if self.followed_artists.contains(&key) {
                    self.followed_artists.remove(&key);
                    self.toast = Some(format!("{name} takipten çıkarıldı"));
                } else {
                    self.followed_artists.insert(key);
                    self.toast = Some(format!("{name} takip edildi"));
                }
                Task::none()
            }
            Message::ToggleArtistShowAll => {
                self.artist_show_all = !self.artist_show_all;
                Task::none()
            }
            Message::SearchAndPlayRelease(query) => {
                let b = self.backend.clone();
                self.toast = Some("Yükleniyor...".to_string());
                Task::perform(
                    async move { b.search_tracks(query, 3).await.unwrap_or_default() },
                    |found| {
                        if let Some(first) = found.first().cloned() {
                            Message::PlayTrack(first, found, 0)
                        } else {
                            Message::DismissToast
                        }
                    },
                )
            }

            // Lyrics View + Smart Auto-Sync
            Message::OpenLyrics => {
                if self.current_track.is_some() {
                    self.lyrics_open = true;
                    if !self.parsed_lyrics.is_empty() {
                        let eff_t = views::lyrics::effective_lyric_time(
                            self.position,
                            self.lyrics_offset,
                            self.lyrics_tempo_scale,
                        );
                        self.smooth_scroll_idx =
                            views::lyrics::find_active_line(&self.parsed_lyrics, eff_t)
                                .unwrap_or(0) as f32;
                        return self.scroll_lyrics_task(self.smooth_scroll_idx);
                    }
                }
                Task::none()
            }
            Message::CloseLyrics => {
                self.lyrics_open = false;
                self.lyrics_source_menu_open = false;
                self.lyrics_lang_menu_open = false;
                self.lyrics_search_popover_open = false;
                Task::none()
            }
            Message::LyricsLoaded(track_key, cands) => {
                if let Some(t) = self.current_track.clone() {
                    if t.key() == track_key {
                        let pref_idx = self
                            .preferred_lyric_sources
                            .get(&t.lyric_offset_key())
                            .and_then(|pref| cands.iter().position(|c| &c.source == pref))
                            .unwrap_or(0);
                        let src_name = cands
                            .get(pref_idx)
                            .map(|c| c.source.clone())
                            .unwrap_or_default();
                        self.lyrics_candidates = cands;
                        self.apply_lyrics_source(pref_idx);
                        self.apply_vocal_envelope_if_ready();
                        let mut tasks = vec![self.trigger_auto_sync_task()];
                        if !src_name.is_empty()
                            && !self.manual_lyric_offsets.contains_key(&t.lyric_offset_key())
                        {
                            let b_off = self.backend.clone();
                            let tk_off = track_key.clone();
                            tasks.push(Task::perform(
                                async move {
                                    b_off.get_community_lyrics_offset(&tk_off, &src_name).await
                                },
                                move |res| match res {
                                    Some((med, cnt)) => {
                                        Message::CommunityOffsetLoaded(track_key.clone(), med, cnt)
                                    }
                                    None => Message::DismissToast,
                                },
                            ));
                        }
                        let lines = self.current_lyrics_text_lines();
                        if !lines.is_empty() {
                            if self.show_translation {
                                let b = self.backend.clone();
                                let tk = t.key();
                                let lang = self.lyrics_translate_lang.clone();
                                let lns = lines.clone();
                                tasks.push(Task::perform(
                                    async move { (tk, b.translate_lyrics(lns, &lang).await) },
                                    |(k, trs)| Message::LyricsTranslated(k, trs),
                                ));
                            }
                            if self.show_romanization {
                                let b = self.backend.clone();
                                let tk = t.key();
                                tasks.push(Task::perform(
                                    async move { (tk, b.romanize_lyrics(lines).await) },
                                    |(k, rms)| Message::LyricsRomanized(k, rms),
                                ));
                            }
                        }
                        return Task::batch(tasks);
                    }
                }
                Task::none()
            }
            Message::TrackVocalEnvelopeReady(seq, bins, env_dur) => {
                if seq != self.play_req_seq {
                    return Task::none();
                }
                if env_dur > 5.0 && self.duration <= 1.0 {
                    self.duration = env_dur;
                }
                self.track_vocal_bins = bins;
                self.apply_vocal_envelope_if_ready();
                Task::none()
            }
            Message::CommunityOffsetLoaded(track_key, med, cnt) => {
                let Some(t) = &self.current_track else {
                    return Task::none();
                };
                if t.key() != track_key
                    || !self.auto_sync_enabled
                    || self.manual_lyric_offsets.contains_key(&t.lyric_offset_key())
                {
                    return Task::none();
                }
                self.lyrics_offset = med;
                self.lyrics_offset_is_auto = true;
                self.auto_sync_high_confidence = true;
                self.community_offset_applied = true;
                self.auto_sync_reason = format!("Topluluk senkronu ({cnt} oy)");
                Task::none()
            }
            Message::ToggleLyricsSyncPickMode => {
                self.lyrics_sync_pick_mode = !self.lyrics_sync_pick_mode;
                Task::none()
            }
            Message::SyncLyricLineNow(idx) => {
                self.lyrics_sync_pick_mode = false;
                let Some(line) = self.parsed_lyrics.get(idx) else {
                    return Task::none();
                };
                let new_off = ((self.position - line.time * self.lyrics_tempo_scale) * 10.0)
                    .round()
                    / 10.0;
                self.lyrics_offset = new_off.clamp(-45.0, 45.0);
                self.lyrics_offset_is_auto = false;
                self.auto_sync_high_confidence = true;
                self.auto_sync_reason = "Tek tıkla senkron kilitlendi".to_string();
                self.toast = Some(format!("Söz gecikmesi kilitlendi ({:.1}s)", self.lyrics_offset));
                if let Some(t) = &self.current_track {
                    self.manual_lyric_offsets
                        .insert(t.lyric_offset_key(), self.lyrics_offset);
                    let src_name = self
                        .lyrics_candidates
                        .get(self.lyrics_source_idx)
                        .map(|c| c.source.clone())
                        .unwrap_or_default();
                    let b = self.backend.clone();
                    let tk = t.key();
                    let off = self.lyrics_offset;
                    return Task::batch([
                        self.persist_task(),
                        Task::perform(
                            async move {
                                b.submit_community_lyrics_offset(&tk, &src_name, off).await;
                            },
                            |_| Message::DismissToast,
                        ),
                    ]);
                }
                Task::none()
            }
            Message::AutoSyncComputed(track_key, res) => {
                let Some(t) = &self.current_track else {
                    return Task::none();
                };
                if t.key() != track_key || self.manual_lyric_offsets.contains_key(&t.lyric_offset_key())
                {
                    return Task::none();
                }
                self.auto_sync_high_confidence = res.high_confidence;
                self.lyrics_offset = (res.offset_sec * 10.0).round() / 10.0;
                self.lyrics_offset_is_auto = true;
                self.auto_sync_reason = res.reason;
                Task::none()
            }
            Message::ToggleLyricsTranslation => {
                self.show_translation = !self.show_translation;
                self.lyrics_lang_menu_open = false;
                if self.show_translation && self.lyrics_translations.is_empty() {
                    let lines = self.current_lyrics_text_lines();
                    if !lines.is_empty() {
                        if let Some(ct) = &self.current_track {
                            let b = self.backend.clone();
                            let tk = ct.key();
                            let lang = self.lyrics_translate_lang.clone();
                            self.toast = Some("Şarkı sözleri çevriliyor...".to_string());
                            return Task::perform(
                                async move {
                                    let trs = b.translate_lyrics(lines, &lang).await;
                                    (tk, trs)
                                },
                                |(k, trs)| Message::LyricsTranslated(k, trs),
                            );
                        }
                    }
                }
                Task::none()
            }
            Message::LyricsTranslated(track_key, trs) => {
                if self
                    .current_track
                    .as_ref()
                    .map(|t| t.key() == track_key)
                    .unwrap_or(false)
                {
                    self.lyrics_translations = Arc::from(trs);
                    self.toast = None;
                }
                Task::none()
            }
            Message::ToggleLyricsRomanization => {
                self.show_romanization = !self.show_romanization;
                let mut tasks = vec![self.persist_task()];
                if self.show_romanization && self.lyrics_romanizations.is_empty() {
                    let lines = self.current_lyrics_text_lines();
                    if !lines.is_empty() {
                        if let Some(ct) = &self.current_track {
                            let b = self.backend.clone();
                            let tk = ct.key();
                            tasks.push(Task::perform(
                                async move { (tk, b.romanize_lyrics(lines).await) },
                                |(k, rms)| Message::LyricsRomanized(k, rms),
                            ));
                        }
                    }
                }
                Task::batch(tasks)
            }
            Message::LyricsRomanized(track_key, rms) => {
                if self
                    .current_track
                    .as_ref()
                    .map(|t| t.key() == track_key)
                    .unwrap_or(false)
                {
                    self.lyrics_romanizations = Arc::from(rms);
                }
                Task::none()
            }
            Message::ToggleLyricsFocusMode => {
                self.lyrics_focus_mode = !self.lyrics_focus_mode;
                self.persist_task()
            }
            Message::ToggleLyricsLangMenu => {
                self.lyrics_lang_menu_open = !self.lyrics_lang_menu_open;
                self.lyrics_source_menu_open = false;
                self.lyrics_search_popover_open = false;
                Task::none()
            }
            Message::SetLyricsTranslateLang(lang) => {
                self.lyrics_translate_lang = lang.clone();
                self.lyrics_lang_menu_open = false;
                self.show_translation = true;
                self.lyrics_translations = Arc::from(Vec::new());
                let mut tasks = vec![self.persist_task()];
                let lines = self.current_lyrics_text_lines();
                if !lines.is_empty() {
                    if let Some(ct) = &self.current_track {
                        let b = self.backend.clone();
                        let tk = ct.key();
                        self.toast = Some("Şarkı sözleri çevriliyor...".to_string());
                        tasks.push(Task::perform(
                            async move { (tk, b.translate_lyrics(lines, &lang).await) },
                            |(k, trs)| Message::LyricsTranslated(k, trs),
                        ));
                    }
                }
                Task::batch(tasks)
            }
            Message::ToggleLyricsSearchPopover => {
                self.lyrics_search_popover_open = !self.lyrics_search_popover_open;
                self.lyrics_source_menu_open = false;
                self.lyrics_lang_menu_open = false;
                if self.lyrics_search_popover_open {
                    if let Some(t) = &self.current_track {
                        if self.lyrics_search_title.is_empty() {
                            self.lyrics_search_title = t.title.clone();
                        }
                        if self.lyrics_search_artist.is_empty() {
                            self.lyrics_search_artist = t.artist.clone();
                        }
                    }
                }
                Task::none()
            }
            Message::LyricsSearchTitleChanged(s) => {
                self.lyrics_search_title = s;
                Task::none()
            }
            Message::LyricsSearchArtistChanged(s) => {
                self.lyrics_search_artist = s;
                Task::none()
            }
            Message::SubmitManualLyricsSearch => {
                self.lyrics_search_popover_open = false;
                let Some(t) = self.current_track.clone() else {
                    return Task::none();
                };
                let b = self.backend.clone();
                let tk = t.key();
                let c_title = self.lyrics_search_title.trim().to_string();
                let c_artist = self.lyrics_search_artist.trim().to_string();
                self.toast = Some("Sözler aranıyor...".to_string());
                Task::perform(
                    async move {
                        let cands = b
                            .get_lyrics_with_override(
                                &t,
                                (!c_title.is_empty()).then_some(c_title.as_str()),
                                (!c_artist.is_empty()).then_some(c_artist.as_str()),
                            )
                            .await;
                        (tk, cands)
                    },
                    |(k, c)| Message::LyricsLoaded(k, c),
                )
            }
            Message::SaveCurrentLyricsLrc => {
                self.lyrics_search_popover_open = false;
                let Some(t) = self.current_track.clone() else {
                    return Task::none();
                };
                let Some(cand) = self.lyrics_candidates.get(self.lyrics_source_idx).cloned() else {
                    self.toast = Some("Kaydedilecek söz bulunamadı".to_string());
                    return Task::none();
                };
                let content = if !cand.synced_lyrics.trim().is_empty() {
                    cand.synced_lyrics
                } else {
                    cand.plain_lyrics
                };
                let b = self.backend.clone();
                let off = self.lyrics_offset;
                Task::perform(
                    async move {
                        b.save_local_lrc(&t, &content, off)
                            .await
                            .map(|p| p.display().to_string())
                    },
                    Message::LyricsLrcSaved,
                )
            }
            Message::LyricsLrcSaved(res) => {
                match res {
                    Ok(_) => self.toast = Some("Yerel .lrc dosyası kaydedildi".to_string()),
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::ToggleAutoSync => {
                self.auto_sync_enabled = !self.auto_sync_enabled;
                self.pending_live_offset = None;
                if self.auto_sync_enabled {
                    // Re-enable auto sync for current track (clears manual override on this track)
                    if let Some(t) = &self.current_track {
                        self.manual_lyric_offsets.remove(&t.lyric_offset_key());
                    }
                    self.lyrics_offset = 0.0;
                    self.lyrics_offset_is_auto = true;
                    self.auto_sync_high_confidence = false;
                    self.auto_sync_reason = "Otomatik senkron açık (0.0s)".to_string();
                    let t1 = self.persist_task();
                    let t2 = self.trigger_auto_sync_task();
                    return Task::batch([t1, t2]);
                } else {
                    self.lyrics_offset_is_auto = false;
                    self.auto_sync_reason = "Otomatik senkron kapalı".to_string();
                    return self.persist_task();
                }
            }
            Message::ToggleLyricsSourceMenu => {
                self.lyrics_source_menu_open = !self.lyrics_source_menu_open;
                self.lyrics_lang_menu_open = false;
                self.lyrics_search_popover_open = false;
                Task::none()
            }
            Message::SelectLyricsSource(idx) => {
                self.lyrics_source_menu_open = false;
                if idx < self.lyrics_candidates.len() {
                    self.pending_live_offset = None;
                    self.lyrics_translations = Arc::from(Vec::new());
                    self.lyrics_romanizations = Arc::from(Vec::new());
                    self.apply_lyrics_source(idx);
                    if let Some(t) = &self.current_track {
                        self.preferred_lyric_sources.insert(
                            t.lyric_offset_key(),
                            self.lyrics_candidates[idx].source.clone(),
                        );
                    }
                    let mut tasks = vec![self.persist_task(), self.trigger_auto_sync_task()];
                    let lines = self.current_lyrics_text_lines();
                    if !lines.is_empty() {
                        if let Some(ct) = &self.current_track {
                            let tk = ct.key();
                            if self.show_translation {
                                let b = self.backend.clone();
                                let lang = self.lyrics_translate_lang.clone();
                                let lns = lines.clone();
                                tasks.push(Task::perform(
                                    async move { (tk.clone(), b.translate_lyrics(lns, &lang).await) },
                                    |(k, trs)| Message::LyricsTranslated(k, trs),
                                ));
                            }
                            if self.show_romanization {
                                let b = self.backend.clone();
                                let tk2 = ct.key();
                                tasks.push(Task::perform(
                                    async move { (tk2, b.romanize_lyrics(lines).await) },
                                    |(k, rms)| Message::LyricsRomanized(k, rms),
                                ));
                            }
                        }
                    }
                    return Task::batch(tasks);
                }
                Task::none()
            }
            Message::PrevLyricsSource => {
                if !self.lyrics_candidates.is_empty() {
                    let idx = (self.lyrics_source_idx + self.lyrics_candidates.len() - 1)
                        % self.lyrics_candidates.len();
                    self.apply_lyrics_source(idx);
                    return self.trigger_auto_sync_task();
                }
                Task::none()
            }
            Message::NextLyricsSource => {
                if !self.lyrics_candidates.is_empty() {
                    let idx = (self.lyrics_source_idx + 1) % self.lyrics_candidates.len();
                    self.apply_lyrics_source(idx);
                    return self.trigger_auto_sync_task();
                }
                Task::none()
            }
            Message::LyricsOffsetDelta(d) => {
                self.lyrics_offset = ((self.lyrics_offset + d) * 10.0).round() / 10.0;
                self.lyrics_offset = self.lyrics_offset.clamp(-45.0, 45.0);
                self.lyrics_offset_is_auto = false;
                self.auto_sync_reason = "Manuel senkron aktif".to_string();
                if let Some(t) = &self.current_track {
                    self.manual_lyric_offsets
                        .insert(t.lyric_offset_key(), self.lyrics_offset);
                    return self.persist_task();
                }
                Task::none()
            }

            // Modals & Supabase
            Message::OpenSettings => {
                self.modal = ActiveModal::Settings {
                    email: String::new(),
                    password: String::new(),
                };
                Task::none()
            }
            Message::SetSettingsTab(tab) => {
                self.settings_tab = tab;
                Task::none()
            }
            Message::ToggleDynamicTheme => {
                self.dynamic_theme_enabled = !self.dynamic_theme_enabled;
                if !self.dynamic_theme_enabled {
                    self.target_palette = AmbientPalette::default();
                } else if let Some(t) = &self.current_track {
                    if let Some(&pal) = self.palette_cache.get(&t.thumbnail) {
                        self.target_palette = pal;
                    }
                }
                self.persist_task()
            }
            Message::CloseModal => {
                self.modal = ActiveModal::None;
                Task::none()
            }
            Message::SettingsEmailChanged(em) => {
                if let ActiveModal::Settings { password, .. } = &self.modal {
                    self.modal = ActiveModal::Settings {
                        email: em,
                        password: password.clone(),
                    };
                }
                Task::none()
            }
            Message::SettingsPasswordChanged(pw) => {
                if let ActiveModal::Settings { email, .. } = &self.modal {
                    self.modal = ActiveModal::Settings {
                        email: email.clone(),
                        password: pw,
                    };
                }
                Task::none()
            }
            Message::SupabaseLoginSubmit => {
                if let ActiveModal::Settings { email, password } = &self.modal {
                    let b = self.backend.clone();
                    let em = email.clone();
                    let pw = password.clone();
                    return Task::perform(
                        async move { b.supabase_login(em, pw).await },
                        Message::SupabaseLoginDone,
                    );
                }
                Task::none()
            }
            Message::SupabaseRegisterSubmit => {
                if let ActiveModal::Settings { email, password } = &self.modal {
                    let b = self.backend.clone();
                    let em = email.clone();
                    let pw = password.clone();
                    return Task::perform(
                        async move { b.supabase_register(em, pw).await },
                        Message::SupabaseLoginDone,
                    );
                }
                Task::none()
            }
            Message::SupabaseLoginDone(res) => {
                match res {
                    Ok(v) => {
                        let token = v["access_token"].as_str().unwrap_or("").to_string();
                        let refresh = v["refresh_token"].as_str().unwrap_or("").to_string();
                        let uid = v["user"]["id"].as_str().unwrap_or("").to_string();
                        let email = v["user"]["email"].as_str().unwrap_or("").to_string();
                        if !token.is_empty() {
                            self.account = Some(UserAccount {
                                access_token: token,
                                refresh_token: refresh,
                                user_id: uid,
                                email,
                            });
                            self.modal = ActiveModal::None;
                            self.toast = Some("Hesap bağlandı".to_string());
                            return self.persist_task();
                        } else {
                            self.toast = Some("Kayıt oluşturuldu, e-postanızı doğrulayın".to_string());
                        }
                    }
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::SupabasePull => {
                if let Some(acc) = &self.account {
                    let b = self.backend.clone();
                    let tok = acc.access_token.clone();
                    let rtok = acc.refresh_token.clone();
                    let uid = acc.user_id.clone();
                    self.toast = Some("Bulut verileri çekiliyor...".to_string());
                    return Task::perform(
                        async move { b.supabase_pull(&tok, &rtok, &uid).await },
                        Message::SupabasePullDone,
                    );
                }
                Task::none()
            }
            Message::SupabasePullDone(res) => {
                match res {
                    Ok((v, refreshed)) => {
                        if let (Some(acc), Some((na, nr))) = (&mut self.account, refreshed) {
                            acc.access_token = na;
                            acc.refresh_token = nr;
                        }
                        if let Ok(pls) =
                            serde_json::from_value::<Vec<Playlist>>(v["playlists"].clone())
                        {
                            if !pls.is_empty() {
                                self.playlists = pls;
                            }
                        }
                        if let Ok(liked) =
                            serde_json::from_value::<Vec<Track>>(v["liked_tracks"].clone())
                        {
                            if !liked.is_empty() {
                                self.liked = liked;
                            }
                        }
                        self.modal = ActiveModal::None;
                        self.toast = Some("Bulut verileri eşitlendi".to_string());
                        return self.persist_task();
                    }
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::SupabasePush => {
                if let Some(acc) = &self.account {
                    let b = self.backend.clone();
                    let tok = acc.access_token.clone();
                    let rtok = acc.refresh_token.clone();
                    let uid = acc.user_id.clone();
                    let pls = self.playlists.clone();
                    let liked = self.liked.clone();
                    let stats = self.stats.clone();
                    self.toast = Some("Buluta yedekleniyor...".to_string());
                    return Task::perform(
                        async move { b.supabase_push(&tok, &rtok, &uid, &pls, &liked, &stats).await },
                        Message::SupabasePushDone,
                    );
                }
                Task::none()
            }
            Message::SupabasePushDone(res) => {
                match res {
                    Ok(refreshed) => {
                        if let (Some(acc), Some((na, nr))) = (&mut self.account, refreshed) {
                            acc.access_token = na;
                            acc.refresh_token = nr;
                            self.toast = Some("Veriler buluta yedeklendi".to_string());
                            return self.persist_task();
                        }
                        self.toast = Some("Veriler buluta yedeklendi".to_string());
                    }
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::SupabaseLogout => {
                self.account = None;
                self.modal = ActiveModal::None;
                self.toast = Some("Çıkış yapıldı".to_string());
                self.persist_task()
            }
            Message::ClearAudioCache => {
                let b = self.backend.clone();
                Task::perform(
                    async move { b.clear_audio_cache().await },
                    Message::AudioCacheCleared,
                )
            }
            Message::AudioCacheCleared(res) => {
                match res {
                    Ok(n) => self.toast = Some(format!("Ses önbelleği temizlendi ({n} dosya)")),
                    Err(e) => self.toast = Some(e),
                }
                Task::none()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
        }
    }

    fn resolve_pool(&self, pool: &PlayPool) -> Vec<Track> {
        match pool {
            PlayPool::HomeRecommended => self.recommended_tracks.clone(),
            PlayPool::HomeContinue => {
                if !self.recent.is_empty() {
                    self.recent.iter().take(20).cloned().collect()
                } else {
                    self.recommended_tracks.iter().take(20).cloned().collect()
                }
            }
            PlayPool::Playlist(id) => {
                let all_mixes: Vec<Playlist> = self
                    .daily_mixes
                    .iter()
                    .chain(self.remote_playlists_loaded.iter())
                    .cloned()
                    .collect();
                if let Some((_, _, _, raw)) = views::playlist::resolve_playlist_tracks(
                    id,
                    &self.liked,
                    &self.cached_tracks,
                    &self.device_tracks,
                    &self.playlists,
                    &all_mixes,
                ) {
                    let indices =
                        views::playlist::build_visible_indices(raw, &self.pl_search, self.pl_sort_asc);
                    indices.into_iter().map(|i| raw[i].clone()).collect()
                } else {
                    Vec::new()
                }
            }
            PlayPool::Artist(name) => self
                .artist_profiles
                .get(&name.to_lowercase())
                .map(|p| p.tracks.clone())
                .unwrap_or_default(),
            PlayPool::SpotlightResults => self.spotlight_results.clone(),
            PlayPool::SpotlightHistory => self.search_history.clone(),
            PlayPool::Queue => self.queue.clone(),
        }
    }

    fn trigger_auto_sync_task(&self) -> Task<Message> {
        let Some(track) = &self.current_track else {
            return Task::none();
        };
        if !self.auto_sync_enabled
            || self.manual_lyric_offsets.contains_key(&track.lyric_offset_key())
            || self.parsed_lyrics.is_empty()
        {
            return Task::none();
        }
        let video_id = track.id.clone();
        let track_key = track.key();
        let actual_duration = self.duration.max(track.duration);
        let lyrics_duration = self
            .lyrics_candidates
            .get(self.lyrics_source_idx)
            .map(|c| c.lyrics_duration)
            .unwrap_or(0.0);
        let first_lyric = self.parsed_lyrics.first().map(|l| l.time).unwrap_or(-1.0);
        let last_lyric = self.parsed_lyrics.last().map(|l| l.time).unwrap_or(0.0);
        let onset = self.last_onset_sec;
        let tempo_scale = self.lyrics_tempo_scale;
        let b = self.backend.clone();

        Task::perform(
            async move {
                let res = b
                    .compute_auto_lyrics_offset(
                        &video_id,
                        actual_duration,
                        lyrics_duration,
                        first_lyric,
                        last_lyric,
                        onset,
                        tempo_scale,
                    )
                    .await;
                (track_key, res)
            },
            |(k, res)| Message::AutoSyncComputed(k, res),
        )
    }

    fn navigate_to(&mut self, route: Route, push_history: bool) -> Task<Message> {
        self.spotlight_open = false;
        self.lyrics_open = false;
        self.context_menu = None;
        self.pl_search.clear();
        self.page_transition = 0.0;

        if push_history && self.nav_stack.get(self.nav_pos) != Some(&route) {
            self.nav_stack.truncate(self.nav_pos + 1);
            self.nav_stack.push(route.clone());
            self.nav_pos = self.nav_stack.len() - 1;
        }
        self.route = route.clone();

        match route {
            Route::Artist(name) => {
                self.artist_show_all = false;
                let key = name.to_lowercase();
                if let Some(av) = self.artist_profiles.get(&key).map(|p| p.avatar.clone()) {
                    if !av.is_empty() {
                        return self.fetch_image_task(&av, 256);
                    }
                    return Task::none();
                }
                self.artist_loading = true;
                let b = self.backend.clone();
                Task::perform(
                    async move {
                        let res = b.get_artist_profile(name.clone()).await;
                        (name, res)
                    },
                    |(n, r)| Message::ArtistProfileLoaded(n, r),
                )
            }
            Route::Playlist(id) => {
                let tracks = self.resolve_pool(&PlayPool::Playlist(id));
                for t in &tracks {
                    if self.backend.find_downloaded_file(t).is_some() {
                        self.downloaded_keys.insert(t.key());
                    }
                }
                let mut tasks = self.queue_images_for_tracks(&tracks, 96);
                let b_pw = self.backend.clone();
                let pw_tracks: Vec<Track> = tracks.iter().take(5).cloned().collect();
                tasks.push(Task::perform(
                    async move {
                        b_pw.prewarm_stream_urls(pw_tracks).await;
                    },
                    |_| Message::DismissToast,
                ));
                Task::batch(tasks)
            }
            Route::Home => {
                let mut urls: Vec<String> = Vec::new();
                for mix in &self.daily_mixes {
                    for t in mix.tracks.iter().take(4) {
                        if !t.thumbnail.is_empty() {
                            urls.push(t.thumbnail.clone());
                        }
                    }
                }
                for t in self
                    .recent
                    .iter()
                    .chain(self.liked.iter())
                    .chain(self.recommended_tracks.iter())
                    .take(24)
                {
                    if !t.thumbnail.is_empty() {
                        urls.push(t.thumbnail.clone());
                    }
                }
                for p in &self.recommended_playlists {
                    if !p.cover.is_empty() {
                        urls.push(p.cover.clone());
                    }
                }
                let tasks: Vec<Task<Message>> = urls
                    .into_iter()
                    .map(|u| self.fetch_image_task(&u, 256))
                    .collect();
                Task::batch(tasks)
            }
            Route::Library => {
                let mut urls: Vec<String> = Vec::new();
                for pl in &self.playlists {
                    for t in pl.tracks.iter().take(4) {
                        if !t.thumbnail.is_empty() {
                            urls.push(t.thumbnail.clone());
                        }
                    }
                }
                for t in self.liked.iter().take(12) {
                    if !t.thumbnail.is_empty() {
                        urls.push(t.thumbnail.clone());
                    }
                }
                let mut tasks: Vec<Task<Message>> = urls
                    .into_iter()
                    .map(|u| self.fetch_image_task(&u, 256))
                    .collect();
                let b_loc = self.backend.clone();
                tasks.push(Task::perform(
                    async move { b_loc.get_local_tracks().await },
                    |(c, d)| Message::LocalTracksLoaded(c, d),
                ));
                Task::batch(tasks)
            }
        }
    }

    fn apply_vocal_envelope_if_ready(&mut self) {
        if self.track_vocal_bins.is_empty() {
            return;
        }
        let Some(t) = &self.current_track else {
            return;
        };
        if self.parsed_lyrics.is_empty() {
            if let Some(c) = self.lyrics_candidates.get(self.lyrics_source_idx) {
                if !c.plain_lyrics.trim().is_empty() {
                    let dur = self.duration.max(t.duration);
                    self.parsed_lyrics = backend::align_plain_lyrics_to_envelope(
                        &c.plain_lyrics,
                        &self.track_vocal_bins,
                        dur,
                    );
                    if !self.parsed_lyrics.is_empty() {
                        self.auto_sync_reason = "Vokal bloklarına göre hizalandı".to_string();
                    }
                }
            }
            return;
        }
        let has_manual = self.manual_lyric_offsets.contains_key(&t.lyric_offset_key());
        if self.auto_sync_enabled && !has_manual && !self.community_offset_applied {
            let lower_title = t.title.to_lowercase();
            let is_tempo_variant = lower_title.contains("sped up")
                || lower_title.contains("speed up")
                || lower_title.contains("nightcore")
                || lower_title.contains("slowed")
                || lower_title.contains("reverb");
            if let Some((off, scale, _conf)) = backend::compute_full_track_vocal_offset(
                &self.track_vocal_bins,
                &self.parsed_lyrics,
                self.lyrics_tempo_scale,
                is_tempo_variant,
            ) {
                self.lyrics_offset = off;
                self.lyrics_tempo_scale = scale;
                self.lyrics_offset_is_auto = true;
                self.auto_sync_high_confidence = true;
                self.auto_sync_reason = if off.abs() < 0.05 && (scale - 1.0).abs() < 0.02 {
                    "AI Vokal Doğrulandı (0.0s)".to_string()
                } else {
                    "AI Vokal Kilidi (Earshot)".to_string()
                };
            }
        }
    }

    fn current_lyrics_text_lines(&self) -> Vec<String> {
        if !self.parsed_lyrics.is_empty() {
            self.parsed_lyrics
                .iter()
                .map(|l| l.text.to_string())
                .collect()
        } else if let Some(c) = self.lyrics_candidates.get(self.lyrics_source_idx) {
            c.plain_lyrics
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            Vec::new()
        }
    }

    fn scroll_lyrics_task(&self, smooth_idx: f32) -> Task<Message> {
        let len = self.parsed_lyrics.len();
        if len <= 1 {
            return Task::none();
        }
        let ratio = (smooth_idx / (len - 1) as f32).clamp(0.0, 1.0);
        operation::snap_to(
            Id::new(views::lyrics::LYRICS_SCROLL_ID),
            scrollable::RelativeOffset {
                x: None,
                y: Some(ratio),
            },
        )
    }

    fn recompute_lyrics_tempo_scale(&mut self) {
        self.lyrics_tempo_scale = 1.0;
        let Some(track) = &self.current_track else {
            return;
        };
        let Some(c) = self.lyrics_candidates.get(self.lyrics_source_idx) else {
            return;
        };
        let dur = self.duration.max(track.duration);
        let lower = track.title.to_lowercase();
        let is_sped_up = lower.contains("sped up")
            || lower.contains("speed up")
            || lower.contains("nightcore");
        let is_slowed = lower.contains("slowed") || lower.contains("reverb");
        let is_tempo_variant = is_sped_up || is_slowed;
        let last_end = self.parsed_lyrics.last().map(|l| l.end_time).unwrap_or(0.0);
        let lyr_dur = if c.lyrics_duration > 20.0 {
            c.lyrics_duration
        } else if last_end > 20.0 {
            last_end * 1.06
        } else {
            0.0
        };
        if is_tempo_variant && dur > 20.0 && lyr_dur > 20.0 {
            let ratio = (dur / lyr_dur).clamp(0.62, 1.45);
            if (ratio - 1.0).abs() >= 0.03 {
                self.lyrics_tempo_scale = (ratio * 100.0).round() / 100.0;
            }
        }
    }

    fn apply_lyrics_source(&mut self, idx: usize) {
        self.lyrics_source_idx = idx;
        self.lyrics_tempo_scale = 1.0;
        if let Some(c) = self.lyrics_candidates.get(idx) {
            if !c.synced_lyrics.is_empty() {
                let dur = self
                    .duration
                    .max(self.current_track.as_ref().map(|t| t.duration).unwrap_or(0.0));
                self.parsed_lyrics = parse_lrc(&c.synced_lyrics, dur);
                if self.parsed_lyrics.is_empty() {
                    self.auto_sync_reason = "Zaman damgası okunamadı".to_string();
                } else {
                    self.recompute_lyrics_tempo_scale();
                }
            } else {
                self.parsed_lyrics = Arc::from(Vec::new());
                self.auto_sync_reason = "Bu kaynakta zaman damgası yok".to_string();
            }
        } else {
            self.parsed_lyrics = Arc::from(Vec::new());
            self.auto_sync_reason = "Şarkı sözü bulunamadı".to_string();
        }
    }

    fn populate_daily_mixes_tasks(&mut self) -> Vec<Task<Message>> {
        // MIX 1: En çok dinlediklerin (immediate from stats / recent / liked)
        let mut top_tracks: Vec<Track> = Vec::new();
        let mut seen = HashSet::new();
        let mut push_unique = |t: &Track| {
            let k = t.key();
            if seen.insert(k) && top_tracks.len() < 25 {
                top_tracks.push(t.clone());
            }
        };
        let mut stat_list: Vec<_> = self.stats.values().collect();
        stat_list.sort_by(|a, b| b.plays.cmp(&a.plays));
        for st in &stat_list {
            if let Some(t) = self
                .recent
                .iter()
                .chain(self.liked.iter())
                .find(|x| x.title == st.title && x.artist == st.artist)
            {
                push_unique(t);
            }
        }
        for t in self.recent.iter().chain(self.liked.iter()) {
            push_unique(t);
        }
        if let Some(m0) = self.daily_mixes.get_mut(0) {
            m0.tracks = top_tracks.clone();
        }

        let mut favorite_artists: Vec<String> = Vec::new();
        let mut seen_artists: HashSet<String> = HashSet::new();
        let mut seed_video_ids: Vec<String> = Vec::new();
        let mut seed_titles: Vec<String> = Vec::new();
        let mut excluded_titles: HashSet<String> = HashSet::new();

        let norm_simple = |s: &str| -> String {
            s.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };

        for t in top_tracks
            .iter()
            .chain(self.recent.iter())
            .chain(self.liked.iter())
        {
            for art in split_artists(&t.artist) {
                let k = art.to_lowercase();
                if !art.is_empty() && art != "Sanatçı" && seen_artists.insert(k) {
                    favorite_artists.push(art);
                }
            }
            if !t.title.is_empty() {
                if seed_titles.len() < 8 {
                    seed_titles.push(t.title.clone());
                }
                excluded_titles.insert(norm_simple(&t.title));
            }
            if t.id.len() == 11 && seed_video_ids.len() < 6 && !seed_video_ids.contains(&t.id) {
                seed_video_ids.push(t.id.clone());
            }
        }

        let mut tasks = self.queue_images_for_tracks(&top_tracks, 256);
        for idx in 1..=4usize {
            let b = self.backend.clone();
            let fa = favorite_artists.clone();
            let sv = seed_video_ids.clone();
            let st = seed_titles.clone();
            let ex = excluded_titles.clone();
            tasks.push(Task::perform(
                async move { (idx, b.build_daily_mix(idx, fa, sv, st, ex).await) },
                |(i, tracks)| Message::DailyMixLoaded(i, tracks),
            ));
        }
        tasks
    }

    fn fetch_image_task(&mut self, url: &str, bucket: u32) -> Task<Message> {
        let clean = url.trim().to_string();
        if clean.is_empty() || (!clean.starts_with("http://") && !clean.starts_with("https://")) {
            return Task::none();
        }
        if self.images.contains(&clean, bucket) || !self.pending_images.insert((clean.clone(), bucket))
        {
            return Task::none();
        }
        let b = self.backend.clone();
        let u_ret = clean.clone();
        Task::perform(
            async move { b.fetch_image_rgba(clean, bucket).await },
            move |res| Message::ImageFetched(u_ret, bucket, res),
        )
    }

    fn queue_images_for_tracks(&mut self, tracks: &[Track], bucket: u32) -> Vec<Task<Message>> {
        let mut tasks = Vec::new();
        for t in tracks.iter().take(48) {
            if !t.thumbnail.is_empty() && !self.images.contains(&t.thumbnail, bucket) {
                tasks.push(self.fetch_image_task(&t.thumbnail, bucket));
            }
        }
        tasks
    }

    fn sync_discord_rpc(&self) {
        if !self.discord_rpc_enabled {
            self.discord_rpc.clear();
            return;
        }
        if let Some(t) = &self.current_track {
            self.discord_rpc.update(
                &t.id,
                &t.title,
                &t.artist,
                &t.thumbnail,
                self.position,
                self.duration.max(t.duration),
                self.is_playing,
            );
        } else {
            self.discord_rpc.clear();
        }
    }

    fn build_persisted_state(&self) -> PersistedState {
        PersistedState {
            playlists: self.playlists.clone(),
            liked: self.liked.clone(),
            recent: self.recent.clone(),
            search_history: self.search_history.clone(),
            stats: self.stats.clone(),
            eq_gains: self.eq_gains.clone(),
            speed: Some(self.speed),
            reverb: Some(self.reverb),
            normalization: Some(self.normalization),
            discord_rpc_enabled: Some(self.discord_rpc_enabled),
            autoplay_enabled: Some(self.autoplay_enabled),
            auto_sync_enabled: Some(self.auto_sync_enabled),
            dynamic_theme_enabled: Some(self.dynamic_theme_enabled),
            account: self.account.clone(),
            manual_lyric_offsets: self.manual_lyric_offsets.clone(),
            preferred_lyric_sources: self.preferred_lyric_sources.clone(),
            lyrics_translate_lang: Some(self.lyrics_translate_lang.clone()),
            lyrics_romanize_enabled: Some(self.show_romanization),
            lyrics_focus_mode: Some(self.lyrics_focus_mode),
            mini_player_enabled: Some(self.mini_player_enabled),
            volume: Some(self.volume),
            muted: Some(self.muted),
            last_track: self.current_track.clone(),
            last_position: Some(self.position),
            last_queue: self.queue.iter().take(100).cloned().collect(),
            last_queue_idx: Some(self.queue_idx),
            last_playlist_id: self.active_playlist_id.clone(),
        }
    }

    fn persist_task(&mut self) -> Task<Message> {
        self.state_dirty = true;
        Task::none()
    }

    fn flush_persist_task(&mut self) -> Task<Message> {
        self.state_dirty = false;
        self.last_state_save = Instant::now();
        let state = self.build_persisted_state();
        let b = self.backend.clone();
        Task::perform(
            async move {
                let _ = b.save_state(state).await;
            },
            |_| Message::DismissToast,
        )
    }

    fn save_home_cache_task(&self) -> Task<Message> {
        let data = models::CachedHomeData {
            saved_at_unix: 0,
            recommended_tracks: self.recommended_tracks.clone(),
            recommended_playlists: self.recommended_playlists.clone(),
            daily_mixes: self.daily_mixes.clone(),
        };
        let b = self.backend.clone();
        Task::perform(
            async move {
                b.save_home_cache(data).await;
            },
            |_| Message::DismissToast,
        )
    }

    fn build_home_recommendations_task(&self) -> Vec<Task<Message>> {
        let mut stat_list: Vec<_> = self.stats.values().collect();
        stat_list.sort_by(|a, b| b.plays.cmp(&a.plays));
        let mut seed_titles: Vec<String> = Vec::new();
        let mut seed_video_ids: Vec<String> = Vec::new();
        let mut excluded_titles: HashSet<String> = HashSet::new();
        let norm_simple = |s: &str| -> String {
            s.to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        for st in stat_list.iter().take(10) {
            if !st.title.is_empty() {
                if seed_titles.len() < 8 {
                    seed_titles.push(st.title.clone());
                }
                excluded_titles.insert(norm_simple(&st.title));
            }
        }
        for pl in &self.playlists {
            for t in pl.tracks.iter().take(40) {
                if !t.title.is_empty() {
                    if seed_titles.len() < 10 {
                        seed_titles.push(t.title.clone());
                    }
                    excluded_titles.insert(norm_simple(&t.title));
                }
                if seed_video_ids.len() < 4 && t.id.len() == 11 {
                    seed_video_ids.push(t.id.clone());
                }
            }
        }
        for t in self.recent.iter().chain(self.liked.iter()) {
            if !t.title.is_empty() {
                if seed_titles.len() < 10 {
                    seed_titles.push(t.title.clone());
                }
                excluded_titles.insert(norm_simple(&t.title));
            }
            if seed_video_ids.len() < 4
                && t.id.len() == 11
                && !seed_video_ids.contains(&t.id)
            {
                seed_video_ids.push(t.id.clone());
            }
        }
        let b_rec = self.backend.clone();
        vec![Task::perform(
            async move {
                b_rec
                    .get_smart_recommendations(seed_titles, seed_video_ids, excluded_titles)
                    .await
            },
            |(tr, pls)| Message::HomeRecommendationsLoaded(tr, pls),
        )]
    }

    fn open_mini_player_task(&mut self) -> Task<Message> {
        if !self.mini_player_enabled
            || self.mini_dismissed
            || self.mini_win_id.is_some()
            || self.current_track.is_none()
        {
            return Task::none();
        }
        let pos = self.mini_pos.unwrap_or_else(|| {
            let mon_w = self.monitor_size.map(|s| s.width).unwrap_or(1920.0);
            iced::Point::new(((mon_w - 364.0) * 0.5).max(20.0), 18.0)
        });
        let icon = tray::decode_app_icon_rgba()
            .and_then(|(rgba, w, h)| window::icon::from_rgba(rgba, w, h).ok());
        let (mid, task) = window::open(window::Settings {
            size: iced::Size::new(364.0, 56.0),
            position: window::Position::Specific(pos),
            resizable: false,
            decorations: false,
            transparent: true,
            level: window::Level::AlwaysOnTop,
            icon,
            platform_specific: window::settings::PlatformSpecific {
                skip_taskbar: true,
                undecorated_shadow: false,
                drag_and_drop: false,
                ..Default::default()
            },
            ..Default::default()
        });
        self.mini_win_id = Some(mid);
        task.discard()
    }

    fn trim_background_textures(&mut self) {
        let keep = self
            .current_track
            .as_ref()
            .map(|t| t.thumbnail.as_str());
        self.images.trim_for_background(keep);
        self.pending_images.clear();
    }

    fn rehydrate_visible_covers(&mut self) -> Vec<Task<Message>> {
        let mut tasks = Vec::new();
        if let Some(ct) = self.current_track.clone() {
            if !ct.thumbnail.is_empty() {
                tasks.push(self.fetch_image_task(&ct.thumbnail, 96));
                tasks.push(self.fetch_image_task(&ct.thumbnail, 512));
            }
        }
        let rec_tr = self.recommended_tracks.clone();
        tasks.extend(self.queue_images_for_tracks(&rec_tr, 256));
        let rec_pl = self.recommended_playlists.clone();
        for p in &rec_pl {
            if !p.cover.is_empty() {
                tasks.push(self.fetch_image_task(&p.cover, 256));
            }
        }
        let recent = self.recent.clone();
        tasks.extend(self.queue_images_for_tracks(&recent, 256));
        tasks
    }

    fn view(&self, window_id: window::Id) -> Element<'_, Message> {
        if Some(window_id) == self.mini_win_id {
            let is_liked = self
                .current_track
                .as_ref()
                .map(|ct| self.liked.iter().any(|x| x.key() == ct.key()))
                .unwrap_or(false);
            return components::mini_player::view(
                self.current_track.as_ref(),
                self.is_playing,
                self.position,
                self.duration,
                is_liked,
                &self.images,
            );
        }
        if self.main_minimized {
            return container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let ambient_layer = components::ambient_bg::view(
            self.current_palette,
            if self.lyrics_open {
                self.ambient_energy
            } else {
                0.0
            },
        );

        if self.lyrics_open {
            let lyrics_layer = views::lyrics::view(views::lyrics::LyricsViewProps {
                track: self.current_track.as_ref(),
                is_playing: self.is_playing,
                position: self.position,
                duration: self.duration,
                speed: self.speed,
                shuffle: self.shuffle,
                repeat: self.repeat,
                muted: self.muted,
                volume: self.volume,
                candidates: &self.lyrics_candidates,
                source_idx: self.lyrics_source_idx,
                source_menu_open: self.lyrics_source_menu_open,
                parsed_lines: &self.parsed_lyrics,
                translations: &self.lyrics_translations,
                show_translation: self.show_translation,
                translate_lang: &self.lyrics_translate_lang,
                lang_menu_open: self.lyrics_lang_menu_open,
                romanizations: &self.lyrics_romanizations,
                show_romanization: self.show_romanization,
                focus_mode: self.lyrics_focus_mode,
                search_popover_open: self.lyrics_search_popover_open,
                search_title: &self.lyrics_search_title,
                search_artist: &self.lyrics_search_artist,
                offset: self.lyrics_offset,
                tempo_scale: self.lyrics_tempo_scale,
                auto_sync_enabled: self.auto_sync_enabled,
                sync_pick_mode: self.lyrics_sync_pick_mode,
                offset_is_auto: self.lyrics_offset_is_auto,
                auto_sync_reason: &self.auto_sync_reason,
                anim_phase: self.anim_phase,
                img_cache: &self.images,
            });
            return container(stack![ambient_layer, lyrics_layer])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let nav_pill = container(
            row![
                button(
                    container(svg(icons::handle(icons::CHEVRON_LEFT)).width(14).height(14))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(26)
                .height(26)
                .padding(0)
                .style(theme::ghost_btn(999.0, false))
                .on_press(Message::NavBack),
                button(
                    container(svg(icons::handle(icons::CHEVRON_RIGHT)).width(14).height(14))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(26)
                .height(26)
                .padding(0)
                .style(theme::ghost_btn(999.0, false))
                .on_press(Message::NavForward),
            ]
            .spacing(2),
        )
        .padding([3, 5])
        .style(theme::glass_pill_style);

        let win_pill = container(
            row![
                button(
                    container(svg(icons::handle(icons::WIN_MINIMIZE)).width(13).height(13))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(26)
                .height(26)
                .padding(0)
                .style(theme::ghost_btn(999.0, false))
                .on_press(Message::MinimizeWindow),
                button(
                    container(svg(icons::handle(icons::WIN_MAXIMIZE)).width(12).height(12))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(26)
                .height(26)
                .padding(0)
                .style(theme::ghost_btn(999.0, false))
                .on_press(Message::MaximizeWindow),
                button(
                    container(svg(icons::handle(icons::WIN_CLOSE)).width(13).height(13))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .width(26)
                .height(26)
                .padding(0)
                .style(theme::ghost_btn(999.0, false))
                .on_press(Message::CloseWindow),
            ]
            .spacing(2),
        )
        .padding([3, 5])
        .style(theme::glass_pill_style);

        let title_drag = mouse_area(container(Space::new()).width(Length::Fill).height(38))
            .on_press(Message::DragWindow);

        let top_chrome = container(
            row![title_drag, nav_pill, win_pill]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([10, 16]);

        let active_view: Element<'_, Message> = match &self.route {
            Route::Home => views::home::view(
                &self.recent,
                &self.daily_mixes,
                &self.recommended_tracks,
                &self.recommended_playlists,
                self.current_track.as_ref(),
                &self.images,
            ),
            Route::Library => views::library::view(
                self.lib_filter,
                self.lib_layout,
                &self.lib_query,
                &self.liked,
                &self.cached_tracks,
                &self.device_tracks,
                &self.playlists,
                &self.images,
            ),
            Route::Playlist(id) => {
                let extra_pls: Vec<Playlist> = self
                    .daily_mixes
                    .iter()
                    .chain(self.remote_playlists_loaded.iter())
                    .cloned()
                    .collect();
                let is_remote_unsaved = self.remote_playlists_loaded.iter().any(|p| p.id == *id)
                    && !self.playlists.iter().any(|p| p.id == *id);
                views::playlist::view(
                    id,
                    &self.liked,
                    &self.cached_tracks,
                    &self.device_tracks,
                    &self.playlists,
                    &extra_pls,
                    &self.pl_search,
                    self.pl_sort_asc,
                    self.current_track.as_ref(),
                    is_remote_unsaved,
                    &self.downloaded_keys,
                    &self.downloading_keys,
                    self.anim_phase,
                    &self.images,
                )
            }
            Route::Artist(name) => views::artist::view(
                name,
                self.artist_loading,
                self.artist_profiles.get(&name.to_lowercase()),
                self.artist_show_all,
                &self.followed_artists,
                self.current_track.as_ref(),
                &self.images,
            ),
        };

        let eased = 1.0 - (1.0 - self.page_transition).powi(3);
        let slide_top = (1.0 - eased) * 16.0;
        let animated_view = container(active_view)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: slide_top,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            });

        let workspace = column![top_chrome, animated_view]
            .width(Length::Fill)
            .height(Length::Fill);

        let shell = row![
            components::sidebar::view(&self.route, self.spotlight_open, self.current_palette),
            workspace,
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let current_liked = self
            .current_track
            .as_ref()
            .map(|ct| self.liked.iter().any(|x| x.key() == ct.key()))
            .unwrap_or(false);

        let player_overlay = container(
            container(components::player_bar::view(
                self.current_track.as_ref(),
                self.is_playing,
                self.position,
                self.duration,
                current_liked,
                self.shuffle,
                self.repeat,
                self.muted,
                self.volume,
                self.eq_popover_open,
                self.queue_drawer_open,
                self.vol_popover_open,
                self.current_palette,
                &self.images,
                &self.artist_avatars,
            ))
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: 18.0,
            bottom: 14.0,
            left: 78.0,
        })
        .align_y(Alignment::End);

        let mut layers: Vec<Element<'_, Message>> = vec![ambient_layer, shell.into(), player_overlay.into()];

        if self.vol_popover_open {
            let pop = container(components::volume_popover::view(self.volume, self.muted))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 112.0,
                    bottom: 88.0,
                    left: 0.0,
                })
                .align_x(Alignment::End)
                .align_y(Alignment::End);
            layers.push(pop.into());
        }

        if self.eq_popover_open {
            layers.push(self.view_eq_popover());
        }

        if self.queue_drawer_open {
            layers.push(self.view_queue_drawer());
        }

        if let Some((t, rm_target)) = &self.context_menu {
            layers.push(self.view_context_menu(t, rm_target.as_deref()));
        }

        if !matches!(self.modal, ActiveModal::None) {
            layers.push(self.view_modal());
        }

        if self.spotlight_open {
            layers.push(views::search_modal::view(
                &self.spotlight_query,
                self.spotlight_loading,
                self.spotlight_filter,
                &self.spotlight_results,
                &self.spotlight_artists,
                &self.spotlight_playlists,
                &self.search_history,
                &self.images,
            ));
        }

        if let Some(msg) = &self.toast {
            let toast_el = container(
                container(text(msg.clone()).size(12.5).color(TEXT_PRIMARY))
                    .padding([9, 15])
                    .style(|_| theme::dark_glass_surface(0.92, 0.14, 12.0)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 18.0,
                bottom: 88.0,
                left: 0.0,
            })
            .align_x(Alignment::End)
            .align_y(Alignment::End);
            layers.push(toast_el.into());
        }

        container(stack(layers))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_eq_popover(&self) -> Element<'_, Message> {
        let mut bands = row![].spacing(10).align_y(Alignment::Center);
        for (i, label) in EQ_FREQS.iter().enumerate() {
            let g = self.eq_gains.get(i).copied().unwrap_or(0.0);
            bands = bands.push(
                column![
                    text(format!("{g:+.0}")).size(10).color(TEXT_MUTED),
                    slider(-12.0..=12.0, g, move |v| Message::SetEqGain(i, v))
                        .width(Length::Fixed(32.0)),
                    text(*label).size(10.5).color(TEXT_MUTED),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            );
        }

        let speeds = [0.75f32, 1.0, 1.15, 1.25, 1.5];
        let mut speed_row = row![
            text("Oynatma Hızı").size(12.5).color(TEXT_MUTED),
            Space::new().width(Length::Fill)
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for sp in speeds {
            let act = (self.speed - sp).abs() < 0.02;
            speed_row = speed_row.push(
                button(
                    text(format!("{sp}x"))
                        .size(11.5)
                        .color(if act { BG_BASE } else { TEXT_PRIMARY }),
                )
                .padding([4, 9])
                .style(theme::glass_btn(999.0, act))
                .on_press(Message::SetSpeed(sp)),
            );
        }

        let eq_presets = [
            ("Flat", "flat"),
            ("Bass", "bass"),
            ("Vokal", "vocal"),
            ("Akustik", "acoustic"),
            ("Gece", "night"),
            ("Elektronik", "electronic"),
            ("Tiz", "treble"),
        ];
        let mut preset_row = row![].spacing(5).align_y(Alignment::Center);
        for (lbl, id) in eq_presets {
            preset_row = preset_row.push(
                button(text(lbl).size(10.5).color(TEXT_PRIMARY))
                    .padding([3, 7])
                    .style(theme::glass_btn(999.0, false))
                    .on_press(Message::ApplyEqPreset(id)),
            );
        }

        let moods = [
            ("Normal", "normal"),
            ("Slowed", "slowed"),
            ("Nightcore", "nightcore"),
            ("Chill", "chill"),
        ];
        let mut mood_row = row![
            text("Mod").size(12).color(TEXT_MUTED),
            Space::new().width(Length::Fill),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        for (lbl, id) in moods {
            mood_row = mood_row.push(
                button(text(lbl).size(11).color(TEXT_PRIMARY))
                    .padding([3, 8])
                    .style(theme::glass_btn(999.0, false))
                    .on_press(Message::ApplyMoodPreset(id)),
            );
        }

        let reverb_row = row![
            text(format!("Reverb ({}%)", (self.reverb * 100.0).round() as u32))
                .size(12)
                .color(TEXT_MUTED),
            Space::new().width(10),
            slider(0.0..=1.0, self.reverb, Message::SetReverb)
                .step(0.02_f32)
                .width(Length::Fill),
            button(
                text(if self.normalization {
                    "Norm: Açık"
                } else {
                    "Norm: Kapalı"
                })
                .size(11)
                .color(if self.normalization {
                    BG_BASE
                } else {
                    TEXT_PRIMARY
                }),
            )
            .padding([4, 9])
            .style(theme::glass_btn(999.0, self.normalization))
            .on_press(Message::ToggleNormalization),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let sleep_opts = [
            ("Kapalı", SleepTimerMode::Off),
            ("15d", SleepTimerMode::Minutes(15)),
            ("30d", SleepTimerMode::Minutes(30)),
            ("60d", SleepTimerMode::Minutes(60)),
            ("Parça Sonu", SleepTimerMode::EndOfTrack),
        ];
        let mut sleep_row = row![
            text("Uyku").size(12).color(TEXT_MUTED),
            Space::new().width(Length::Fill),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        for (lbl, mode) in sleep_opts {
            let act = self.sleep_mode == mode;
            sleep_row = sleep_row.push(
                button(
                    text(lbl)
                        .size(11)
                        .color(if act { BG_BASE } else { TEXT_PRIMARY }),
                )
                .padding([3, 8])
                .style(theme::glass_btn(999.0, act))
                .on_press(Message::SetSleepTimer(mode)),
            );
        }

        let card = container(
            column![
                row![
                    text("10-Bant Ekolayzır & Ses Efektleri")
                        .size(14.5)
                        .color(TEXT_PRIMARY),
                    Space::new().width(Length::Fill),
                    button(text("Sıfırla").size(11.5).color(TEXT_PRIMARY))
                        .padding([4, 10])
                        .style(theme::glass_btn(999.0, false))
                        .on_press(Message::ResetEq),
                    button(text("Kapat").size(11.5).color(TEXT_MUTED))
                        .padding([4, 8])
                        .style(theme::ghost_btn(8.0, false))
                        .on_press(Message::ToggleEqPopover),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                preset_row,
                bands,
                reverb_row,
                mood_row,
                speed_row,
                sleep_row,
            ]
            .spacing(10),
        )
        .width(Length::Fixed(468.0))
        .padding(16)
        .style(|_| theme::dark_glass_surface(0.92, 0.14, 18.0));

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 18.0,
                bottom: 88.0,
                left: 0.0,
            })
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .into()
    }

    fn view_queue_drawer(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(4);
        if self.queue.is_empty() {
            list = list.push(text("Çalma sırası boş.").size(13).color(TEXT_MUTED));
        } else {
            for (i, t) in self.queue.iter().enumerate() {
                let is_cur = i == self.queue_idx;
                list = list.push(
                    button(
                        row![
                            cover_box(&self.images, &t.thumbnail, 36.0, 6.0),
                            column![
                                text(t.title.clone()).size(12.5).color(if is_cur {
                                    Color::from_rgb(0.980, 0.800, 0.082)
                                } else {
                                    TEXT_PRIMARY
                                }),
                                text(t.artist.clone()).size(11).color(TEXT_MUTED),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(theme::track_row_btn(is_cur))
                    .on_press(Message::PlayPoolTrack(PlayPool::Queue, i)),
                );
            }
        }

        let card = container(
            column![
                row![
                    text("Sıradakiler").size(15).color(TEXT_PRIMARY),
                    Space::new().width(Length::Fill),
                    button(text("Temizle").size(11.5).color(TEXT_PRIMARY))
                        .padding([4, 10])
                        .style(theme::glass_btn(999.0, false))
                        .on_press(Message::ClearQueue),
                    button(text("Kapat").size(11.5).color(TEXT_MUTED))
                        .padding([4, 8])
                        .style(theme::ghost_btn(8.0, false))
                        .on_press(Message::ToggleQueueDrawer),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                scrollable(list)
                    .direction(theme::hidden_v_scroll())
                    .width(Length::Fill)
                    .height(Length::Fill),
            ]
            .spacing(12),
        )
        .width(Length::Fixed(330.0))
        .height(Length::Fixed(460.0))
        .padding(16)
        .style(|_| theme::dark_glass_surface(0.92, 0.14, 18.0));

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 56.0,
                right: 18.0,
                bottom: 88.0,
                left: 0.0,
            })
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .into()
    }

    fn view_context_menu(&self, t: &Track, rm_target: Option<&str>) -> Element<'_, Message> {
        let is_liked = self.liked.iter().any(|x| x.key() == t.key());
        let mut items = column![
            ctx_item(
                icons::PLAY_WHITE,
                "Oynat",
                Message::PlayTrack(t.clone(), Vec::new(), 0),
            ),
            ctx_item(icons::PLUS, "Sıraya Ekle", Message::AddToQueue(t.clone())),
            ctx_item(
                if is_liked {
                    icons::HEART_FILLED
                } else {
                    icons::HEART_OUTLINE
                },
                if is_liked {
                    "Beğenilenlerden Çıkar"
                } else {
                    "Beğenilenlere Ekle"
                },
                Message::ToggleLike(t.clone()),
            ),
            ctx_item(
                icons::MUSIC_NOTE,
                "Çalma Listesine Ekle",
                Message::OpenAddToPlaylistModal(t.clone()),
            ),
        ]
        .spacing(2);

        if t.local_path.is_none() {
            if self.downloaded_keys.contains(&t.key()) {
                items = items.push(ctx_item(
                    icons::TRASH,
                    "İndirilen Dosyayı Sil",
                    Message::DeleteDownloadedTrack(t.clone()),
                ));
            } else {
                items = items.push(ctx_item(
                    icons::DOWNLOAD,
                    "Bilgisayara İndir",
                    Message::DownloadTrack(t.clone()),
                ));
            }
        }

        if let Some(target) = rm_target {
            if let Some((pl_id, idx_str)) = target.split_once(':') {
                if let Ok(idx) = idx_str.parse::<usize>() {
                    items = items.push(ctx_item(
                        icons::TRASH,
                        "Listeden Kaldır",
                        Message::RemoveTrackFromPlaylist(pl_id.to_string(), idx),
                    ));
                }
            }
        }

        let card = container(items)
            .width(Length::Fixed(220.0))
            .padding(8)
            .style(|_| theme::dark_glass_surface(0.94, 0.14, 14.0));

        mouse_area(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(
                        0.0, 0.0, 0.0, 0.35,
                    ))),
                    ..Default::default()
                }),
        )
        .on_press(Message::CloseContextMenu)
        .into()
    }

    fn view_modal(&self) -> Element<'_, Message> {
        let card: Element<'_, Message> = match &self.modal {
            ActiveModal::None => Space::new().into(),
            ActiveModal::CreatePlaylist { name, import_url } => {
                let import_status: Element<'_, Message> = if self.playlist_importing {
                    let dot = |i: usize| {
                        let w = 0.5 + 0.5 * (self.anim_phase * 4.5 - i as f32 * 0.9).sin();
                        let sz = 7.0 + 3.0 * w;
                        container(Space::new())
                            .width(Length::Fixed(sz))
                            .height(Length::Fixed(sz))
                            .style(move |_| container::Style {
                                background: Some(iced::Background::Color(Color::from_rgba(
                                    0.980,
                                    0.800,
                                    0.082,
                                    0.35 + 0.65 * w,
                                ))),
                                border: iced::Border {
                                    radius: iced::border::Radius::from(999.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                    };
                    container(
                        row![
                            dot(0),
                            dot(1),
                            dot(2),
                            Space::new().width(6),
                            text("Çalma listesi ve albüm kapakları aktarılıyor...")
                                .size(12.5)
                                .color(Color::from_rgb(0.980, 0.800, 0.082)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([10, 12])
                    .style(|_| theme::glass_surface(0.08, 0.14, 10.0))
                    .into()
                } else {
                    Space::new().height(0).into()
                };

                let mut import_btn = button(
                    text(if self.playlist_importing {
                        "Aktarılıyor..."
                    } else {
                        "URL'den İçe Aktar"
                    })
                    .size(12.5)
                    .color(BG_BASE),
                )
                .padding([7, 16])
                .style(theme::white_cta_btn(999.0));
                if !self.playlist_importing {
                    import_btn = import_btn.on_press(Message::ImportPlaylistSubmit);
                }

                container(
                    column![
                        text("Yeni Çalma Listesi veya İçe Aktar")
                            .size(18)
                            .color(TEXT_PRIMARY),
                        text_input("Çalma listesi adı...", name)
                            .on_input(Message::CreatePlaylistNameChanged)
                            .padding([9, 12])
                            .style(theme::glass_input_style),
                        row![
                            Space::new().width(Length::Fill),
                            button(text("Oluştur").size(12.5).color(BG_BASE))
                                .padding([7, 16])
                                .style(theme::white_cta_btn(999.0))
                                .on_press(Message::ConfirmCreatePlaylist),
                        ],
                        text("Veya YouTube / Spotify URL ile İçe Aktar")
                            .size(12.5)
                            .color(TEXT_MUTED),
                        text_input("https://open.spotify.com/playlist/... veya youtube.com/playlist?list=...", import_url)
                            .on_input(Message::ImportPlaylistUrlChanged)
                            .padding([9, 12])
                            .style(theme::glass_input_style),
                        import_status,
                        row![
                            Space::new().width(Length::Fill),
                            button(text("İptal").size(12.5).color(TEXT_PRIMARY))
                                .padding([7, 14])
                                .style(theme::glass_btn(999.0, false))
                                .on_press(Message::CloseModal),
                            import_btn,
                        ]
                        .spacing(8),
                    ]
                    .spacing(12),
                )
                .width(Length::Fixed(450.0))
                .padding(22)
                .style(|_| theme::dark_glass_surface(0.94, 0.14, 18.0))
                .into()
            }
            ActiveModal::AddToPlaylist(t) => {
                let mut col =
                    column![text("Çalma Listesine Ekle").size(18).color(TEXT_PRIMARY)].spacing(10);
                if self.playlists.is_empty() {
                    col = col.push(
                        text("Önce bir çalma listesi oluşturun.")
                            .size(13)
                            .color(TEXT_MUTED),
                    );
                } else {
                    for pl in &self.playlists {
                        col = col.push(
                            button(text(pl.name.clone()).size(13).color(TEXT_PRIMARY))
                                .width(Length::Fill)
                                .padding([9, 12])
                                .style(theme::glass_btn(10.0, false))
                                .on_press(Message::AddTrackToPlaylist(pl.id.clone(), t.clone())),
                        );
                    }
                }
                col = col.push(
                    button(text("Kapat").size(12.5).color(TEXT_MUTED))
                        .padding([7, 14])
                        .style(theme::ghost_btn(999.0, false))
                        .on_press(Message::CloseModal),
                );
                container(col)
                    .width(Length::Fixed(400.0))
                    .padding(22)
                    .style(|_| theme::dark_glass_surface(0.94, 0.14, 18.0))
                    .into()
            }
            ActiveModal::Settings { email, password } => {
                let tab_btn = |label: &'static str, tab: SettingsTab| {
                    let active = self.settings_tab == tab;
                    button(
                        text(label)
                            .size(12.5)
                            .color(if active { BG_BASE } else { TEXT_PRIMARY }),
                    )
                    .padding([7, 14])
                    .style(theme::glass_btn(999.0, active))
                    .on_press(Message::SetSettingsTab(tab))
                };

                let setting_row = |title: &'static str,
                                   desc: String,
                                   active: bool,
                                   msg: Message|
                 -> Element<'_, Message> {
                    container(
                        row![
                            column![
                                text(title).size(13).color(TEXT_PRIMARY),
                                text(desc).size(11).color(TEXT_MUTED),
                            ]
                            .spacing(2)
                            .width(Length::Fill),
                            button(
                                text(if active { "Açık" } else { "Kapalı" })
                                    .size(11.5)
                                    .color(if active { BG_BASE } else { TEXT_PRIMARY }),
                            )
                            .padding([5, 13])
                            .style(theme::glass_btn(999.0, active))
                            .on_press(msg),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([10, 12])
                    .style(|_| theme::glass_surface(0.05, 0.08, 12.0))
                    .into()
                };

                let mut body = column![].spacing(10).width(Length::Fill);

                match self.settings_tab {
                    SettingsTab::Account => {
                        body = body.push(
                            container(
                                column![
                                    text("Supabase Bulut Hesabı")
                                        .size(14)
                                        .color(TEXT_PRIMARY),
                                    text(if let Some(acc) = &self.account {
                                        format!("Bağlı hesap: {}", acc.email)
                                    } else {
                                        "Misafir modundasın — beğenilerin ve listelerin yerelde saklanıyor.".to_string()
                                    })
                                    .size(12)
                                    .color(TEXT_MUTED),
                                ]
                                .spacing(4),
                            )
                            .width(Length::Fill)
                            .padding([10, 12])
                            .style(|_| theme::glass_surface(0.05, 0.08, 12.0)),
                        );

                        if self.account.is_some() {
                            body = body.push(
                                row![
                                    button(text("Buluttan Çek").size(12).color(BG_BASE))
                                        .padding([8, 14])
                                        .style(theme::white_cta_btn(999.0))
                                        .on_press(Message::SupabasePull),
                                    button(text("Buluta Yedekle").size(12).color(TEXT_PRIMARY))
                                        .padding([8, 14])
                                        .style(theme::glass_btn(999.0, false))
                                        .on_press(Message::SupabasePush),
                                    Space::new().width(Length::Fill),
                                    button(text("Çıkış Yap").size(12).color(TEXT_PRIMARY))
                                        .padding([8, 14])
                                        .style(theme::glass_btn(999.0, false))
                                        .on_press(Message::SupabaseLogout),
                                ]
                                .spacing(8),
                            );
                        } else {
                            body = body.push(
                                text_input("E-posta adresi", email)
                                    .on_input(Message::SettingsEmailChanged)
                                    .padding([9, 12])
                                    .style(theme::glass_input_style),
                            );
                            body = body.push(
                                text_input("Şifre", password)
                                    .secure(true)
                                    .on_input(Message::SettingsPasswordChanged)
                                    .padding([9, 12])
                                    .style(theme::glass_input_style),
                            );
                            body = body.push(
                                row![
                                    button(text("Giriş Yap").size(12.5).color(BG_BASE))
                                        .padding([8, 18])
                                        .style(theme::white_cta_btn(999.0))
                                        .on_press(Message::SupabaseLoginSubmit),
                                    button(text("Kayıt Ol").size(12.5).color(TEXT_PRIMARY))
                                        .padding([8, 16])
                                        .style(theme::glass_btn(999.0, false))
                                        .on_press(Message::SupabaseRegisterSubmit),
                                ]
                                .spacing(8),
                            );
                        }
                    }
                    SettingsTab::Playback => {
                        body = body.push(setting_row(
                            "Otomatik Radyo",
                            "Sıra bittiğinde benzer parçalarla kesintisiz devam eder".to_string(),
                            self.autoplay_enabled,
                            Message::ToggleAutoplay,
                        ));
                        body = body.push(setting_row(
                            "Otomatik Canlı Söz Senkronu",
                            "Şarkı çalarken söz gecikmesini sesle otomatik eşitler".to_string(),
                            self.auto_sync_enabled,
                            Message::ToggleAutoSync,
                        ));
                        body = body.push(setting_row(
                            "Ses Seviyesi Normalizasyonu",
                            "Tüm parçaları dengeli ses yüksekliğinde çalar".to_string(),
                            self.normalization,
                            Message::ToggleNormalization,
                        ));
                        let sp_btn = |lbl: &'static str, sp: f32| {
                            let act = (self.speed - sp).abs() < 0.02;
                            button(
                                text(lbl)
                                    .size(11.5)
                                    .color(if act { BG_BASE } else { TEXT_PRIMARY }),
                            )
                            .padding([5, 11])
                            .style(theme::glass_btn(999.0, act))
                            .on_press(Message::SetSpeed(sp))
                        };
                        body = body.push(
                            container(
                                row![
                                    text("Oynatma Hızı").size(13).color(TEXT_PRIMARY),
                                    Space::new().width(Length::Fill),
                                    sp_btn("0.75x", 0.75),
                                    sp_btn("1.0x", 1.0),
                                    sp_btn("1.15x", 1.15),
                                    sp_btn("1.25x", 1.25),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([10, 12])
                            .style(|_| theme::glass_surface(0.05, 0.08, 12.0)),
                        );
                    }
                    SettingsTab::App => {
                        body = body.push(setting_row(
                            "Kapak Rengine Göre Dinamik Tema",
                            "Uygulamanın tamamını çalan şarkının kapağına göre renklendirir"
                                .to_string(),
                            self.dynamic_theme_enabled,
                            Message::ToggleDynamicTheme,
                        ));
                        body = body.push(setting_row(
                            "Mini Oynatıcı (Alta alınca göster)",
                            "Uygulama alta alındığında veya başka pencereye geçildiğinde üstte kompakt oynatıcı gösterir"
                                .to_string(),
                            self.mini_player_enabled,
                            Message::ToggleMiniPlayer,
                        ));
                        body = body.push(setting_row(
                            "Discord Rich Presence",
                            "Discord profilinde Sunify'da Dinliyor. ve Dinle/İndir butonlarını gösterir"
                                .to_string(),
                            self.discord_rpc_enabled,
                            Message::ToggleDiscordRpc,
                        ));
                        let (cache_files, cache_mb) = self.backend.get_audio_cache_stats();
                        body = body.push(
                            container(
                                row![
                                    column![
                                        text("Ses Önbelleği").size(13).color(TEXT_PRIMARY),
                                        text(format!(
                                            "{cache_files} dosya ({cache_mb:.1} MB) • {} yerel parça",
                                            self.cached_tracks.len() + self.device_tracks.len()
                                        ))
                                        .size(11)
                                        .color(TEXT_MUTED),
                                    ]
                                    .spacing(2)
                                    .width(Length::Fill),
                                    button(text("Temizle").size(11.5).color(TEXT_PRIMARY))
                                        .padding([5, 12])
                                        .style(theme::glass_btn(999.0, false))
                                        .on_press(Message::ClearAudioCache),
                                ]
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .padding([10, 12])
                            .style(|_| theme::glass_surface(0.05, 0.08, 12.0)),
                        );
                        body = body.push(
                            text("Sunify v3.0.0 • Pure Rust + Iced • sunify:// protokolü aktif")
                                .size(11)
                                .color(TEXT_MUTED),
                        );
                    }
                }

                let header = row![
                    text("Ayarlar").size(19).color(TEXT_PRIMARY),
                    Space::new().width(Length::Fill),
                    button(
                        container(svg(icons::handle(icons::WIN_CLOSE)).width(14).height(14))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center),
                    )
                    .width(28)
                    .height(28)
                    .padding(0)
                    .style(theme::ghost_btn(999.0, false))
                    .on_press(Message::CloseModal),
                ]
                .align_y(Alignment::Center);

                let tabs = container(
                    row![
                        tab_btn("Hesap", SettingsTab::Account),
                        tab_btn("Çalma", SettingsTab::Playback),
                        tab_btn("Uygulama", SettingsTab::App),
                    ]
                    .spacing(6),
                )
                .padding(4)
                .style(|_| theme::glass_surface(0.05, 0.08, 999.0));

                let palette = self.current_palette;
                container(column![header, tabs, body].spacing(14))
                    .width(Length::Fixed(520.0))
                    .padding(22)
                    .style(move |_| container::Style {
                        background: Some(iced::Background::Color(palette.tinted_glass(
                            0.068, 0.070, 0.098, 0.14, 0.96,
                        ))),
                        border: iced::Border {
                            color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                            width: 1.0,
                            radius: iced::border::Radius::from(18.0),
                        },
                        ..Default::default()
                    })
                    .into()
            }
        };

        mouse_area(
            container(mouse_area(card).on_press(Message::DismissToast))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(iced::Background::Color(Color::from_rgba(
                        0.0, 0.0, 0.0, 0.62,
                    ))),
                    ..Default::default()
                }),
        )
        .on_press(Message::CloseModal)
        .into()
    }
}

fn ctx_item<'a>(icon_bytes: &'static [u8], label: &'a str, msg: Message) -> Element<'a, Message> {
    button(
        row![
            svg(icons::handle(icon_bytes)).width(14).height(14),
            text(label).size(12.5).color(TEXT_PRIMARY),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(theme::ghost_btn(8.0, false))
    .on_press(msg)
    .into()
}

/// Tiny embedded localhost HTTP listener for Discord "Sunify'da Dinle" deep links.
/// When clicked in Discord, opens that exact song inside the running Sunify window.
fn spawn_deep_link_listener(tx: std::sync::mpsc::Sender<(String, String)>) {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    std::thread::Builder::new()
        .name("sunify-deeplink".into())
        .spawn(move || {
            let Ok(listener) =
                TcpListener::bind(("127.0.0.1", discord_rpc::DEEP_LINK_PORT))
            else {
                return;
            };
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 2048];
                if let Ok(n) = s.read(&mut buf) {
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if let Some(first_line) = req.lines().next() {
                        if let Some(path) = first_line.split_whitespace().nth(1) {
                            if let Some(pair) = discord_rpc::parse_deep_link_query(path) {
                                let _ = tx.send(pair);
                            }
                        }
                    }
                }
                let body = "<html><body style='background:#0B0C10;color:#fff;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh'><h3>Sunify'da açılıyor...</h3><script>setTimeout(()=>window.close(),700)</script></body></html>";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
            }
        })
        .ok();
}
