use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::f32::consts::PI;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const EQ_FREQS_HZ: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Debug, Clone, Default)]
pub struct AudioSnapshot {
    pub track_seq: u64,
    pub is_playing: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub has_track: bool,
    pub finished: bool,
    pub detected_onset_sec: Option<f64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DspParams {
    pub eq_gains: [f32; 10],
    pub reverb: f32,
    pub normalization: bool,
    pub version: u64,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            eq_gains: [0.0; 10],
            reverb: 0.0,
            normalization: false,
            version: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    fn set_peaking(&mut self, sr: f32, freq: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 || freq >= sr * 0.48 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Real-time 10-band Biquad EQ + Loudness Normalization + Schroeder Reverb DSP Source
struct DspSource<S> {
    inner: S,
    channels: usize,
    sample_rate: f32,
    ch_cursor: usize,
    shared_dsp: Arc<Mutex<DspParams>>,
    applied_version: u64,
    eq_active: bool,
    reverb_mix: f32,
    normalization: bool,
    filters: Vec<[Biquad; 10]>,
    // Simple stereo comb delay lines for smooth hall reverb
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_idx_l: usize,
    delay_idx_r: usize,
    env: f32,
}

impl<S: Source<Item = f32>> DspSource<S> {
    fn new(inner: S, shared_dsp: Arc<Mutex<DspParams>>) -> Self {
        let channels = (inner.channels().get() as usize).max(1);
        let sr = inner.sample_rate().get().max(8000) as f32;
        let delay_len_l = ((sr * 0.047) as usize).max(256);
        let delay_len_r = ((sr * 0.059) as usize).max(256);
        let mut s = Self {
            inner,
            channels,
            sample_rate: sr,
            ch_cursor: 0,
            shared_dsp,
            applied_version: u64::MAX,
            eq_active: false,
            reverb_mix: 0.0,
            normalization: false,
            filters: vec![[Biquad::identity(); 10]; channels],
            delay_l: vec![0.0; delay_len_l],
            delay_r: vec![0.0; delay_len_r],
            delay_idx_l: 0,
            delay_idx_r: 0,
            env: 0.1,
        };
        s.sync_params();
        s
    }

    fn sync_params(&mut self) {
        let Ok(g) = self.shared_dsp.try_lock() else {
            return;
        };
        if g.version == self.applied_version {
            return;
        }
        self.applied_version = g.version;
        self.reverb_mix = g.reverb.clamp(0.0, 1.0);
        self.normalization = g.normalization;
        self.eq_active = g.eq_gains.iter().any(|v| v.abs() >= 0.05);
        for ch in 0..self.channels {
            for b in 0..10 {
                self.filters[ch][b].set_peaking(
                    self.sample_rate,
                    EQ_FREQS_HZ[b],
                    1.1,
                    g.eq_gains[b].clamp(-12.0, 12.0),
                );
            }
        }
    }
}

impl<S: Source<Item = f32>> Iterator for DspSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let mut x = self.inner.next()?;
        let ch = self.ch_cursor;
        self.ch_cursor = (self.ch_cursor + 1) % self.channels;
        if ch == 0 {
            self.sync_params();
        }

        if self.eq_active {
            for b in 0..10 {
                x = self.filters[ch][b].process(x);
            }
        }

        if self.reverb_mix > 0.005 {
            let fb = 0.42 + 0.28 * self.reverb_mix;
            let wet = if ch % 2 == 0 {
                let d = self.delay_l[self.delay_idx_l];
                self.delay_l[self.delay_idx_l] = (x + d * fb).clamp(-1.5, 1.5);
                self.delay_idx_l = (self.delay_idx_l + 1) % self.delay_l.len();
                d
            } else {
                let d = self.delay_r[self.delay_idx_r];
                self.delay_r[self.delay_idx_r] = (x + d * fb).clamp(-1.5, 1.5);
                self.delay_idx_r = (self.delay_idx_r + 1) % self.delay_r.len();
                d
            };
            x = x * (1.0 - self.reverb_mix * 0.35) + wet * (self.reverb_mix * 0.65);
        }

        if self.normalization {
            let abs_x = x.abs();
            let coeff = if abs_x > self.env { 0.004 } else { 0.0002 };
            self.env += (abs_x - self.env) * coeff;
            let target_rms = 0.24;
            let gain = (target_rms / self.env.max(0.06)).clamp(0.55, 2.2);
            x *= gain;
        }

        // Soft limiter to prevent digital clipping when boosting bass/EQ
        if x.abs() > 0.92 {
            x = x.tanh();
        }
        Some(x)
    }
}

impl<S: Source<Item = f32>> Source for DspSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> std::num::NonZero<u16> {
        self.inner.channels()
    }
    fn sample_rate(&self) -> std::num::NonZero<u32> {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)
    }
}

#[derive(Debug)]
struct ProgressiveInner {
    data: Vec<u8>,
    written_ranges: Vec<(usize, usize)>,
    total_len: usize,
    finished: bool,
    failed: Option<String>,
}

/// Thread-safe progressive audio buffer shared between the 6-stream downloader and Rodio's Decoder.
/// Allows playback to start immediately after the first 256 KB chunk arrives (~150ms).
#[derive(Debug)]
pub struct ProgressiveBuffer {
    inner: Mutex<ProgressiveInner>,
    cv: Condvar,
}

impl ProgressiveBuffer {
    pub fn new(total_len: u64) -> Arc<Self> {
        let len = total_len as usize;
        Arc::new(Self {
            inner: Mutex::new(ProgressiveInner {
                data: vec![0u8; len],
                written_ranges: Vec::with_capacity(16),
                total_len: len,
                finished: false,
                failed: None,
            }),
            cv: Condvar::new(),
        })
    }

    pub fn write_chunk(&self, offset: usize, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let mut g = self.inner.lock().unwrap();
        let total = g.total_len;
        if offset >= total {
            return;
        }
        let end = (offset + bytes.len()).min(total);
        let write_len = end - offset;
        g.data[offset..end].copy_from_slice(&bytes[..write_len]);

        // Insert & merge sorted byte ranges so arbitrary/unaligned chunk boundaries work seamlessly
        g.written_ranges.push((offset, end));
        g.written_ranges.sort_unstable_by_key(|r| r.0);
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(g.written_ranges.len());
        for (s, e) in g.written_ranges.drain(..) {
            if let Some(last) = merged.last_mut() {
                if s <= last.1 {
                    last.1 = last.1.max(e);
                    continue;
                }
            }
            merged.push((s, e));
        }
        g.written_ranges = merged;
        self.cv.notify_all();
    }

    pub fn mark_finished(&self) {
        let mut g = self.inner.lock().unwrap();
        let total = g.total_len;
        g.finished = true;
        g.written_ranges.clear();
        g.written_ranges.push((0, total));
        self.cv.notify_all();
    }

    pub fn mark_failed(&self, err: String) {
        let mut g = self.inner.lock().unwrap();
        g.failed = Some(err);
        self.cv.notify_all();
    }

    pub fn snapshot_bytes(&self) -> Vec<u8> {
        self.inner.lock().unwrap().data.clone()
    }
}

pub struct ProgressiveStreamReader {
    buf: Arc<ProgressiveBuffer>,
    pos: u64,
}

impl ProgressiveStreamReader {
    pub fn new(buf: Arc<ProgressiveBuffer>) -> Self {
        Self { buf, pos: 0 }
    }
}

impl Read for ProgressiveStreamReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut g = self.buf.inner.lock().unwrap();
        loop {
            if let Some(err) = &g.failed {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    err.clone(),
                ));
            }
            let pos = self.pos as usize;
            if pos >= g.total_len {
                return Ok(0);
            }
            if g.finished {
                let n = out.len().min(g.total_len - pos);
                out[..n].copy_from_slice(&g.data[pos..pos + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            if let Some(&(_, avail_end)) = g
                .written_ranges
                .iter()
                .find(|&&(a, b)| pos >= a && pos < b)
            {
                let n = out.len().min(avail_end - pos);
                out[..n].copy_from_slice(&g.data[pos..pos + n]);
                self.pos += n as u64;
                return Ok(n);
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "Ses akışı zaman aşımına uğradı",
                ));
            }
            let rem = deadline.saturating_duration_since(now);
            let (guard, _) = self.buf.cv.wait_timeout(g, rem).unwrap();
            g = guard;
        }
    }
}

impl Seek for ProgressiveStreamReader {
    fn seek(&mut self, style: SeekFrom) -> std::io::Result<u64> {
        let total = self.buf.inner.lock().unwrap().total_len as i64;
        let next = match style {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => total + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if next < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Negative seek position",
            ));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

enum AudioCmd {
    LoadFile {
        path: PathBuf,
        fallback_duration: f64,
        track_seq: u64,
        start_secs: f64,
        auto_play: bool,
    },
    LoadStream {
        stream: Arc<ProgressiveBuffer>,
        total_len: u64,
        hint: String,
        fallback_duration: f64,
        track_seq: u64,
        start_secs: f64,
        auto_play: bool,
    },
    Stop,
    TogglePlay,
    Play,
    Pause,
    Seek(f64),
    SetVolume(f32),
    SetSpeed(f32),
}

pub struct AudioEngine {
    tx: std::sync::mpsc::Sender<AudioCmd>,
    snap: Arc<Mutex<AudioSnapshot>>,
    dsp: Arc<Mutex<DspParams>>,
    /// 10Hz vocal-band RMS energy envelope indexed by `(source_sec * 10.0) as usize`.
    /// Continuously updated as the track plays so live auto-sync can align lyrics mid-song.
    energy_bins: Arc<Mutex<Vec<f32>>>,
    live_rms_bits: Arc<AtomicU32>,
}

/// Lightweight vocal-band RMS envelope recorder + sample-accurate source clock.
/// Placed BEFORE rodio's `.speed(...)` filter so playback position & energy timeline
/// always match original track timestamps regardless of Slowed / Nightcore / Speed changes.
struct RmsTapSource<S> {
    inner: S,
    sample_rate: u32,
    channels: u16,
    ch_in_frame: u16,
    source_frames_played: Arc<AtomicU64>,
    sample_idx: u64,
    // Simple 1-pole lowpass (~260Hz) subtracted from signal to isolate vocal/mid-high band
    lp_state: f32,
    lp_alpha: f32,
    win_sq_sum: f64,
    win_count: u64,
    win_size: u64,
    active_windows: u32,
    first_onset_sec: Option<f64>,
    snap: Arc<Mutex<AudioSnapshot>>,
    energy_bins: Arc<Mutex<Vec<f32>>>,
    live_rms_bits: Arc<AtomicU32>,
}

impl<S: Source<Item = f32>> RmsTapSource<S> {
    fn new(
        inner: S,
        snap: Arc<Mutex<AudioSnapshot>>,
        source_frames_played: Arc<AtomicU64>,
        energy_bins: Arc<Mutex<Vec<f32>>>,
        live_rms_bits: Arc<AtomicU32>,
    ) -> Self {
        let sr = inner.sample_rate().get().max(8000);
        let ch = inner.channels().get().max(1);
        // 100ms (10Hz) window size in interleaved samples
        let win_size = ((sr as u64) * (ch as u64) / 10).max(256);
        let lp_alpha = (2.0 * PI * 260.0 / (sr as f32 * ch as f32)).clamp(0.001, 0.25);
        Self {
            inner,
            sample_rate: sr,
            channels: ch,
            ch_in_frame: 0,
            source_frames_played,
            sample_idx: 0,
            lp_state: 0.0,
            lp_alpha,
            win_sq_sum: 0.0,
            win_count: 0,
            win_size,
            active_windows: 0,
            first_onset_sec: None,
            snap,
            energy_bins,
            live_rms_bits,
        }
    }
}

impl<S: Source<Item = f32>> Iterator for RmsTapSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        self.ch_in_frame += 1;
        if self.ch_in_frame >= self.channels {
            self.ch_in_frame = 0;
            self.source_frames_played.fetch_add(1, Ordering::Relaxed);
        }

        // High-pass vocal-band energy extraction (filters out sub-bass/kick rumble)
        self.lp_state += self.lp_alpha * (sample - self.lp_state);
        let hp = (sample - self.lp_state) as f64;
        self.sample_idx += 1;
        self.win_sq_sum += hp * hp;
        self.win_count += 1;

        if self.win_count >= self.win_size {
            let rms = (self.win_sq_sum / self.win_count as f64).sqrt();
            self.win_sq_sum = 0.0;
            self.win_count = 0;
            self.live_rms_bits
                .store((rms as f32).to_bits(), Ordering::Relaxed);

            let frames = self.source_frames_played.load(Ordering::Relaxed);
            let elapsed_secs = frames as f64 / self.sample_rate as f64;
            let bin_idx = (elapsed_secs * 10.0).floor() as usize;
            if bin_idx < 6000 {
                if let Ok(mut bins) = self.energy_bins.try_lock() {
                    if bins.len() <= bin_idx {
                        bins.resize(bin_idx + 1, 0.0);
                    }
                    bins[bin_idx] = rms as f32;
                }
            }

            if self.first_onset_sec.is_none() {
                if elapsed_secs <= 24.0 {
                    if rms >= 0.018 {
                        self.active_windows += 1;
                        if self.active_windows >= 2 && elapsed_secs >= 0.4 {
                            let onset = (elapsed_secs * 10.0).round() / 10.0;
                            self.first_onset_sec = Some(onset);
                            if let Ok(mut g) = self.snap.try_lock() {
                                g.detected_onset_sec = Some(onset);
                            }
                        }
                    } else {
                        self.active_windows = 0;
                    }
                } else {
                    self.first_onset_sec = Some(-1.0);
                }
            }
        }
        Some(sample)
    }
}

impl<S: Source<Item = f32>> Source for RmsTapSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> std::num::NonZero<u16> {
        self.inner.channels()
    }
    fn sample_rate(&self) -> std::num::NonZero<u32> {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        let res = self.inner.try_seek(pos);
        if res.is_ok() {
            let frames = (pos.as_secs_f64().max(0.0) * self.sample_rate as f64).round() as u64;
            self.source_frames_played.store(frames, Ordering::Relaxed);
            self.ch_in_frame = 0;
            self.sample_idx = frames.saturating_mul(self.channels as u64);
        }
        res
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<AudioCmd>();
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let dsp = Arc::new(Mutex::new(DspParams::default()));
        let energy_bins = Arc::new(Mutex::new(Vec::with_capacity(2400)));
        let live_rms_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let snap_clone = snap.clone();
        let dsp_clone = dsp.clone();
        let bins_clone = energy_bins.clone();
        let rms_clone = live_rms_bits.clone();

        std::thread::Builder::new()
            .name("sunify-audio".into())
            .spawn(move || audio_thread(rx, snap_clone, dsp_clone, bins_clone, rms_clone))
            .expect("Audio thread spawn failed");

        Self {
            tx,
            snap,
            dsp,
            energy_bins,
            live_rms_bits,
        }
    }

    pub fn live_rms(&self) -> f32 {
        f32::from_bits(self.live_rms_bits.load(Ordering::Relaxed))
    }

    pub fn energy_envelope_snapshot(&self) -> Vec<f32> {
        self.energy_bins
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn load_file(
        &self,
        path: PathBuf,
        fallback_duration: f64,
        track_seq: u64,
        start_secs: f64,
        auto_play: bool,
    ) {
        let _ = self.tx.send(AudioCmd::LoadFile {
            path,
            fallback_duration,
            track_seq,
            start_secs: start_secs.max(0.0),
            auto_play,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn load_stream(
        &self,
        stream: Arc<ProgressiveBuffer>,
        total_len: u64,
        hint: String,
        fallback_duration: f64,
        track_seq: u64,
        start_secs: f64,
        auto_play: bool,
    ) {
        let _ = self.tx.send(AudioCmd::LoadStream {
            stream,
            total_len,
            hint,
            fallback_duration,
            track_seq,
            start_secs: start_secs.max(0.0),
            auto_play,
        });
    }

    pub fn stop(&self) {
        let _ = self.tx.send(AudioCmd::Stop);
    }

    pub fn toggle_play(&self) {
        let _ = self.tx.send(AudioCmd::TogglePlay);
    }

    pub fn play(&self) {
        let _ = self.tx.send(AudioCmd::Play);
    }

    pub fn pause(&self) {
        let _ = self.tx.send(AudioCmd::Pause);
    }

    pub fn seek(&self, secs: f64) {
        let _ = self.tx.send(AudioCmd::Seek(secs.max(0.0)));
    }

    pub fn set_volume(&self, vol: f32) {
        let _ = self.tx.send(AudioCmd::SetVolume(vol.clamp(0.0, 1.0)));
    }

    pub fn set_speed(&self, speed: f32) {
        let _ = self.tx.send(AudioCmd::SetSpeed(speed.clamp(0.5, 2.0)));
    }

    pub fn update_dsp(&self, eq_gains: &[f32], reverb: f32, normalization: bool) {
        if let Ok(mut g) = self.dsp.lock() {
            for i in 0..10 {
                g.eq_gains[i] = eq_gains.get(i).copied().unwrap_or(0.0);
            }
            g.reverb = reverb.clamp(0.0, 1.0);
            g.normalization = normalization;
            g.version = g.version.wrapping_add(1);
        }
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        self.snap.lock().unwrap().clone()
    }

    pub fn clear_finished(&self) {
        if let Ok(mut g) = self.snap.lock() {
            g.finished = false;
        }
    }

    pub fn take_error(&self) -> Option<String> {
        self.snap.lock().ok().and_then(|mut g| g.last_error.take())
    }
}

fn detect_audio_hint(path: &PathBuf) -> Option<&'static str> {
    use std::io::Read;
    let mut f = File::open(path).ok()?;
    let mut hdr = [0u8; 16];
    let n = f.read(&mut hdr).ok()?;
    if n < 4 {
        return None;
    }
    if &hdr[4..8.min(n)] == b"ftyp" {
        return Some("m4a");
    }
    if &hdr[0..3] == b"ID3" || (hdr[0] == 0xFF && (hdr[1] & 0xE0) == 0xE0) {
        return Some("mp3");
    }
    if &hdr[0..4] == b"OggS" {
        return Some("ogg");
    }
    if &hdr[0..4] == b"fLaC" {
        return Some("flac");
    }
    if &hdr[0..4] == b"RIFF" {
        return Some("wav");
    }
    if hdr[0] == 0x1A && hdr[1] == 0x45 && hdr[2] == 0xDF && hdr[3] == 0xA3 {
        return Some("webm");
    }
    None
}

pub fn open_decoder_for_path(path: &PathBuf) -> Result<Decoder<BufReader<File>>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Dosya açılamadı: {e}"))?;
    let byte_len = meta.len();
    if byte_len < 1024 {
        let _ = std::fs::remove_file(path);
        return Err("Ses dosyası eksik veya bozuk".to_string());
    }
    let detected = detect_audio_hint(path);
    let ext_fallback = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("m4a")
        .to_ascii_lowercase();
    let hint = detected.unwrap_or(&ext_fallback);

    let try_build = |use_hint: Option<&str>| -> Result<Decoder<BufReader<File>>, String> {
        let file = File::open(path).map_err(|e| format!("Dosya açılamadı: {e}"))?;
        let reader = BufReader::new(file);
        let mut builder = Decoder::builder()
            .with_data(reader)
            .with_byte_len(byte_len)
            .with_seekable(true)
            .with_gapless(true);
        if let Some(h) = use_hint {
            if !h.is_empty() {
                builder = builder.with_hint(h);
            }
        }
        builder
            .build()
            .map_err(|e| format!("Ses çözülemedi ({hint}): {e}"))
    };

    try_build(Some(hint)).or_else(|_| try_build(None))
}

/// Fast offline single-pass Mid-Side vocal isolation + Earshot AI Voice Activity Detector (10Hz bins)
/// for full-song lyrics cross-correlation & plain-text forced alignment.
pub fn analyze_full_track_vocal_envelope(path: &std::path::Path) -> Option<(Vec<f32>, f64)> {
    let pb = path.to_path_buf();
    let decoder = open_decoder_for_path(&pb).ok()?;
    let sr = decoder.sample_rate().get().max(8000);
    let ch = decoder.channels().get().max(1) as usize;
    let win_frames = (sr as usize / 10).max(64);

    // 300Hz–3400Hz vocal bandpass per frame (Mid & Side channels)
    let hpf_alpha = (2.0 * PI * 300.0 / sr as f32).clamp(0.001, 0.35);
    let lpf_alpha = (2.0 * PI * 3400.0 / sr as f32).clamp(0.05, 0.95);
    let mut mid_hpf_lp = 0.0f32;
    let mut mid_lpf = 0.0f32;
    let mut side_hpf_lp = 0.0f32;
    let mut side_lpf = 0.0f32;

    let mut detector = earshot::Detector::default();
    let mut frame_16k = Vec::with_capacity(earshot::FRAME_SIZE);
    let rs_ratio = 16_000.0 / sr as f64;
    let mut rs_acc = 0.0f64;
    let mut prev_mid = 0.0f32;

    let mut bins = Vec::with_capacity(2400);
    let mut mid_sq = 0.0f64;
    let mut side_sq = 0.0f64;
    let mut frame_count = 0usize;
    let mut total_frames = 0u64;
    let mut vad_sum = 0.0f32;
    let mut vad_cnt = 0u32;

    let mut ch_idx = 0usize;
    let mut left = 0.0f32;
    let mut right = 0.0f32;

    for sample in decoder {
        if ch == 1 {
            left = sample;
            right = sample;
        } else {
            if ch_idx == 0 {
                left = sample;
                ch_idx += 1;
                continue;
            } else if ch_idx == 1 {
                right = sample;
                ch_idx += 1;
                if ch_idx < ch {
                    continue;
                }
            } else {
                ch_idx += 1;
                if ch_idx < ch {
                    continue;
                }
            }
            ch_idx = 0;
        }

        total_frames += 1;
        let mid = 0.5 * (left + right);
        let side = if ch >= 2 { 0.5 * (left - right) } else { 0.0 };

        // Bandpass Mid & Side
        mid_hpf_lp += hpf_alpha * (mid - mid_hpf_lp);
        let mid_hp = mid - mid_hpf_lp;
        mid_lpf += lpf_alpha * (mid_hp - mid_lpf);
        mid_sq += (mid_lpf as f64) * (mid_lpf as f64);

        side_hpf_lp += hpf_alpha * (side - side_hpf_lp);
        let side_hp = side - side_hpf_lp;
        side_lpf += lpf_alpha * (side_hp - side_lpf);
        side_sq += (side_lpf as f64) * (side_lpf as f64);

        // Resample Mid to 16kHz for Earshot neural VAD
        rs_acc += rs_ratio;
        while rs_acc >= 1.0 {
            rs_acc -= 1.0;
            let interp = prev_mid + (mid - prev_mid) * 0.5;
            frame_16k.push(interp);
            if frame_16k.len() == earshot::FRAME_SIZE {
                let score = detector.predict(&frame_16k[..]).as_f32();
                vad_sum += score;
                vad_cnt += 1;
                frame_16k.clear();
            }
        }
        prev_mid = mid;

        frame_count += 1;
        if frame_count >= win_frames {
            let mid_rms = (mid_sq / frame_count as f64).sqrt() as f32;
            let side_rms = (side_sq / frame_count as f64).sqrt() as f32;
            let center_dom = (mid_rms - 0.65 * side_rms).max(0.0);
            let ai_prob = if vad_cnt > 0 {
                vad_sum / vad_cnt as f32
            } else {
                0.0
            };
            let fused = (0.72 * ai_prob + 0.28 * (center_dom * 6.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
            bins.push(fused);

            mid_sq = 0.0;
            side_sq = 0.0;
            frame_count = 0;
            vad_sum = 0.0;
            vad_cnt = 0;
            if bins.len() >= 7200 {
                break;
            }
        }
    }
    if frame_count > 0 && bins.len() < 7200 {
        let mid_rms = (mid_sq / frame_count as f64).sqrt() as f32;
        let side_rms = (side_sq / frame_count as f64).sqrt() as f32;
        let center_dom = (mid_rms - 0.65 * side_rms).max(0.0);
        let ai_prob = if vad_cnt > 0 {
            vad_sum / vad_cnt as f32
        } else {
            0.0
        };
        bins.push((0.72 * ai_prob + 0.28 * (center_dom * 6.0).clamp(0.0, 1.0)).clamp(0.0, 1.0));
    }
    let total_secs = total_frames as f64 / sr as f64;
    Some((bins, total_secs))
}

fn audio_thread(
    rx: std::sync::mpsc::Receiver<AudioCmd>,
    snap: Arc<Mutex<AudioSnapshot>>,
    dsp: Arc<Mutex<DspParams>>,
    energy_bins: Arc<Mutex<Vec<f32>>>,
    live_rms_bits: Arc<AtomicU32>,
) {
    let sink_handle: Option<MixerDeviceSink> = DeviceSinkBuilder::open_default_sink().ok();
    let player: Option<Player> = sink_handle
        .as_ref()
        .map(|h| Player::connect_new(h.mixer()));

    let mut known_duration = 0.0f64;
    let mut active_loaded = false;
    let mut current_track_seq = 0u64;
    let mut current_vol = 0.8f32;
    let mut current_speed = 1.0f32;
    let source_frames_played = Arc::new(AtomicU64::new(0));
    let source_sample_rate = Arc::new(AtomicU32::new(44100));

    if let Some(p) = &player {
        p.set_volume(current_vol);
    }

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                AudioCmd::Stop => {
                    if let Some(p) = &player {
                        p.clear();
                    }
                    active_loaded = false;
                    known_duration = 0.0;
                    source_frames_played.store(0, Ordering::Relaxed);
                    live_rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
                    if let Ok(mut b) = energy_bins.lock() {
                        b.clear();
                    }
                    if let Ok(mut g) = snap.lock() {
                        g.has_track = false;
                        g.is_playing = false;
                        g.position_secs = 0.0;
                        g.duration_secs = 0.0;
                        g.finished = false;
                        g.detected_onset_sec = None;
                        g.last_error = None;
                    }
                }
                AudioCmd::LoadFile {
                    path,
                    fallback_duration,
                    track_seq,
                    start_secs,
                    auto_play,
                } => {
                    if let Some(p) = &player {
                        p.clear();
                        match open_decoder_for_path(&path) {
                            Ok(decoder) => {
                                let sr = decoder.sample_rate().get().max(8000);
                                source_frames_played.store(0, Ordering::Relaxed);
                                live_rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
                                source_sample_rate.store(sr, Ordering::Relaxed);
                                if let Ok(mut b) = energy_bins.lock() {
                                    b.clear();
                                }
                                let total = decoder
                                    .total_duration()
                                    .map(|d| d.as_secs_f64())
                                    .unwrap_or(fallback_duration)
                                    .max(fallback_duration);
                                known_duration = total;
                                active_loaded = true;
                                current_track_seq = track_seq;
                                let clamped_start = if total > 1.0 {
                                    start_secs.clamp(0.0, (total - 0.5).max(0.0))
                                } else {
                                    start_secs.max(0.0)
                                };
                                let tapped = RmsTapSource::new(
                                    decoder,
                                    snap.clone(),
                                    source_frames_played.clone(),
                                    energy_bins.clone(),
                                    live_rms_bits.clone(),
                                );
                                let processed = DspSource::new(tapped, dsp.clone());
                                p.set_volume(current_vol);
                                p.set_speed(current_speed);
                                p.append(processed);
                                if clamped_start > 0.25 {
                                    let _ = p.try_seek(Duration::from_secs_f64(clamped_start));
                                    source_frames_played.store(
                                        (clamped_start * sr as f64).round() as u64,
                                        Ordering::Relaxed,
                                    );
                                }
                                if auto_play {
                                    p.play();
                                } else {
                                    p.pause();
                                }
                                if let Ok(mut g) = snap.lock() {
                                    g.track_seq = track_seq;
                                    g.has_track = true;
                                    g.is_playing = auto_play;
                                    g.position_secs = clamped_start;
                                    g.duration_secs = known_duration;
                                    g.finished = false;
                                    g.detected_onset_sec = None;
                                    g.last_error = None;
                                }
                            }
                            Err(err) => {
                                eprintln!("[SunifyAudio] decode error for {:?}: {err}", path);
                                active_loaded = false;
                                if let Ok(mut g) = snap.lock() {
                                    g.track_seq = track_seq;
                                    g.is_playing = false;
                                    g.last_error = Some(err);
                                }
                            }
                        }
                    } else if let Ok(mut g) = snap.lock() {
                        g.track_seq = track_seq;
                        g.is_playing = false;
                        g.last_error = Some("Ses çıkış cihazı bulunamadı".to_string());
                    }
                }
                AudioCmd::LoadStream {
                    stream,
                    total_len,
                    hint,
                    fallback_duration,
                    track_seq,
                    start_secs,
                    auto_play,
                } => {
                    if let Some(p) = &player {
                        p.clear();
                        let try_stream = |use_hint: Option<&str>| -> Result<Decoder<ProgressiveStreamReader>, String> {
                            let reader = ProgressiveStreamReader::new(stream.clone());
                            let mut builder = Decoder::builder()
                                .with_data(reader)
                                .with_byte_len(total_len)
                                .with_seekable(true)
                                .with_gapless(true);
                            if let Some(h) = use_hint {
                                if !h.is_empty() {
                                    builder = builder.with_hint(h);
                                }
                            }
                            builder
                                .build()
                                .map_err(|e| format!("Akış çözülemedi ({hint}): {e}"))
                        };
                        match try_stream(Some(&hint)).or_else(|_| try_stream(None)) {
                            Ok(decoder) => {
                                let sr = decoder.sample_rate().get().max(8000);
                                source_frames_played.store(0, Ordering::Relaxed);
                                live_rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
                                source_sample_rate.store(sr, Ordering::Relaxed);
                                if let Ok(mut b) = energy_bins.lock() {
                                    b.clear();
                                }
                                let total = decoder
                                    .total_duration()
                                    .map(|d| d.as_secs_f64())
                                    .unwrap_or(fallback_duration)
                                    .max(fallback_duration);
                                known_duration = total;
                                active_loaded = true;
                                current_track_seq = track_seq;
                                let clamped_start = if total > 1.0 {
                                    start_secs.clamp(0.0, (total - 0.5).max(0.0))
                                } else {
                                    start_secs.max(0.0)
                                };
                                let tapped = RmsTapSource::new(
                                    decoder,
                                    snap.clone(),
                                    source_frames_played.clone(),
                                    energy_bins.clone(),
                                    live_rms_bits.clone(),
                                );
                                let processed = DspSource::new(tapped, dsp.clone());
                                p.set_volume(current_vol);
                                p.set_speed(current_speed);
                                p.append(processed);
                                if clamped_start > 0.25 {
                                    let _ = p.try_seek(Duration::from_secs_f64(clamped_start));
                                    source_frames_played.store(
                                        (clamped_start * sr as f64).round() as u64,
                                        Ordering::Relaxed,
                                    );
                                }
                                if auto_play {
                                    p.play();
                                } else {
                                    p.pause();
                                }
                                if let Ok(mut g) = snap.lock() {
                                    g.track_seq = track_seq;
                                    g.has_track = true;
                                    g.is_playing = auto_play;
                                    g.position_secs = clamped_start;
                                    g.duration_secs = known_duration;
                                    g.finished = false;
                                    g.detected_onset_sec = None;
                                    g.last_error = None;
                                }
                            }
                            Err(err) => {
                                eprintln!("[SunifyAudio] stream decode error: {err}");
                                active_loaded = false;
                                if let Ok(mut g) = snap.lock() {
                                    g.track_seq = track_seq;
                                    g.is_playing = false;
                                    g.last_error = Some(err);
                                }
                            }
                        }
                    } else if let Ok(mut g) = snap.lock() {
                        g.track_seq = track_seq;
                        g.is_playing = false;
                        g.last_error = Some("Ses çıkış cihazı bulunamadı".to_string());
                    }
                }
                AudioCmd::TogglePlay => {
                    if let Some(p) = &player {
                        if p.is_paused() {
                            p.play();
                        } else {
                            p.pause();
                        }
                    }
                }
                AudioCmd::Play => {
                    if let Some(p) = &player {
                        p.play();
                    }
                }
                AudioCmd::Pause => {
                    if let Some(p) = &player {
                        p.pause();
                    }
                }
                AudioCmd::Seek(secs) => {
                    if let Some(p) = &player {
                        let clamped = if known_duration > 0.0 {
                            secs.clamp(0.0, (known_duration - 0.1).max(0.0))
                        } else {
                            secs.max(0.0)
                        };
                        let _ = p.try_seek(Duration::from_secs_f64(clamped));
                        let sr = source_sample_rate.load(Ordering::Relaxed).max(8000);
                        source_frames_played
                            .store((clamped * sr as f64).round() as u64, Ordering::Relaxed);
                        if let Ok(mut g) = snap.lock() {
                            g.position_secs = clamped;
                        }
                    }
                }
                AudioCmd::SetVolume(v) => {
                    current_vol = v;
                    if let Some(p) = &player {
                        p.set_volume(v);
                    }
                }
                AudioCmd::SetSpeed(s) => {
                    current_speed = s;
                    if let Some(p) = &player {
                        p.set_speed(s);
                    }
                }
            }
        }

        if let Some(p) = &player {
            let empty = p.empty();
            let paused = p.is_paused();
            let sr = source_sample_rate.load(Ordering::Relaxed).max(8000) as f64;
            let frames = source_frames_played.load(Ordering::Relaxed) as f64;
            // Subtract ~140ms output-buffer latency scaled to source time so lyrics
            // stay locked to the exact moment audio reaches the speakers at any speed.
            let latency_secs = 0.14 * (current_speed as f64);
            let raw_pos = (frames / sr - latency_secs).max(0.0);
            let pos = if known_duration > 0.0 {
                raw_pos.min(known_duration)
            } else {
                raw_pos
            };
            if let Ok(mut g) = snap.lock() {
                if active_loaded && empty && !paused {
                    active_loaded = false;
                    g.track_seq = current_track_seq;
                    g.is_playing = false;
                    g.finished = true;
                    g.position_secs = known_duration;
                } else if active_loaded {
                    g.track_seq = current_track_seq;
                    g.has_track = true;
                    g.is_playing = !paused && !empty;
                    g.position_secs = pos;
                    g.duration_secs = known_duration;
                }
            }
        }

        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_cached_m4a() {
        let p = std::env::temp_dir()
            .join("sunify_audio_cache")
            .join("bMKcdqAauH4.m4a");
        if !p.is_file() {
            return;
        }
        let dec = open_decoder_for_path(&p).expect("Should decode cached YouTube m4a");
        let dsp = Arc::new(Mutex::new(DspParams {
            eq_gains: [6.0, 4.0, 2.0, 0.0, 0.0, 1.0, 2.0, 2.0, 1.0, 1.0],
            reverb: 0.25,
            normalization: true,
            version: 1,
        }));
        let mut proc_src = DspSource::new(dec, dsp);
        let samples: Vec<f32> = proc_src.by_ref().take(2048).collect();
        assert_eq!(samples.len(), 2048);
        assert!(samples.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn test_speed_independent_source_clock() {
        use std::num::NonZero;
        struct DummyStereo {
            remaining: usize,
        }
        impl Iterator for DummyStereo {
            type Item = f32;
            fn next(&mut self) -> Option<f32> {
                if self.remaining == 0 {
                    None
                } else {
                    self.remaining -= 1;
                    Some(0.0)
                }
            }
        }
        impl Source for DummyStereo {
            fn current_span_len(&self) -> Option<usize> {
                None
            }
            fn channels(&self) -> NonZero<u16> {
                NonZero::new(2).unwrap()
            }
            fn sample_rate(&self) -> NonZero<u32> {
                NonZero::new(48_000).unwrap()
            }
            fn total_duration(&self) -> Option<Duration> {
                Some(Duration::from_secs(10))
            }
        }

        // 2 seconds of 48kHz stereo = 96,000 frames = 192,000 samples
        let snap = Arc::new(Mutex::new(AudioSnapshot::default()));
        let frames = Arc::new(AtomicU64::new(0));
        let bins = Arc::new(Mutex::new(Vec::new()));
        let tapped = RmsTapSource::new(
            DummyStereo {
                remaining: 48_000 * 2 * 2,
            },
            snap,
            frames.clone(),
            bins,
            Arc::new(AtomicU32::new(0)),
        );
        // Simulate rodio applying Nightcore 1.22x speed AFTER RmsTapSource
        let sped = tapped.speed(1.22);
        let _consumed: usize = sped.count();
        let tracked_secs = frames.load(Ordering::Relaxed) as f64 / 48_000.0;
        assert!(
            (tracked_secs - 2.0).abs() < 0.01,
            "Expected 2.0s source time regardless of 1.22x speed, got {tracked_secs}"
        );
    }

    #[test]
    fn test_progressive_stream_reader_blocks_and_reads() {
        let total = 80_000u64;
        let buf = ProgressiveBuffer::new(total);
        // Write unaligned first chunk (40,123 bytes)
        buf.write_chunk(0, &vec![0xABu8; 40_123]);

        // Spawn background writer writing out-of-order chunks so reader wakes multiple times
        let bg = buf.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(15));
            bg.write_chunk(60_000, &vec![0xCDu8; 20_000]);
            std::thread::sleep(Duration::from_millis(15));
            bg.write_chunk(40_123, &vec![0xEFu8; 19_877]);
            bg.mark_finished();
        });

        let mut reader = ProgressiveStreamReader::new(buf);
        let mut all = Vec::new();
        reader.read_to_end(&mut all).expect("read_to_end");
        assert_eq!(all.len(), total as usize);
        assert_eq!(all[0], 0xAB);
        assert_eq!(all[45_000], 0xEF);
        assert_eq!(all[70_000], 0xCD);

        reader.seek(SeekFrom::Start(40_123)).expect("seek");
        let mut one = [0u8; 1];
        reader.read_exact(&mut one).expect("read_exact");
        assert_eq!(one[0], 0xEF);
    }
}
