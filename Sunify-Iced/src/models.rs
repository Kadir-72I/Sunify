use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub query: String,
    #[serde(default, rename = "localPath")]
    pub local_path: Option<String>,
    #[serde(default)]
    pub explicit: bool,
}

impl Track {
    pub fn key(&self) -> String {
        if !self.id.is_empty() {
            self.id.clone()
        } else {
            format!("{}|{}", self.artist.to_lowercase(), self.title.to_lowercase())
        }
    }

    pub fn lyric_offset_key(&self) -> String {
        format!(
            "{}|{}",
            self.artist.trim().to_lowercase(),
            self.title.trim().to_lowercase()
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    #[serde(default = "default_pl_type", rename = "type")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

fn default_pl_type() -> String {
    "playlists".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListeningStat {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub plays: u64,
    #[serde(default)]
    pub thumbnail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccount {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersistedState {
    #[serde(default)]
    pub playlists: Vec<Playlist>,
    #[serde(default)]
    pub liked: Vec<Track>,
    #[serde(default)]
    pub recent: Vec<Track>,
    #[serde(default)]
    pub search_history: Vec<Track>,
    #[serde(default)]
    pub stats: HashMap<String, ListeningStat>,
    #[serde(default)]
    pub eq_gains: Vec<f32>,
    #[serde(default)]
    pub speed: Option<f32>,
    #[serde(default)]
    pub reverb: Option<f32>,
    #[serde(default)]
    pub normalization: Option<bool>,
    #[serde(default)]
    pub discord_rpc_enabled: Option<bool>,
    #[serde(default)]
    pub autoplay_enabled: Option<bool>,
    #[serde(default)]
    pub auto_sync_enabled: Option<bool>,
    #[serde(default)]
    pub dynamic_theme_enabled: Option<bool>,
    #[serde(default)]
    pub account: Option<UserAccount>,
    #[serde(default)]
    pub manual_lyric_offsets: HashMap<String, f64>,
    #[serde(default)]
    pub preferred_lyric_sources: HashMap<String, String>,
    #[serde(default)]
    pub lyrics_translate_lang: Option<String>,
    #[serde(default)]
    pub lyrics_romanize_enabled: Option<bool>,
    #[serde(default)]
    pub lyrics_focus_mode: Option<bool>,
    #[serde(default)]
    pub mini_player_enabled: Option<bool>,
    #[serde(default)]
    pub volume: Option<f32>,
    #[serde(default)]
    pub muted: Option<bool>,
    #[serde(default)]
    pub last_track: Option<Track>,
    #[serde(default)]
    pub last_position: Option<f64>,
    #[serde(default)]
    pub last_queue: Vec<Track>,
    #[serde(default)]
    pub last_queue_idx: Option<usize>,
    #[serde(default)]
    pub last_playlist_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CachedHomeData {
    #[serde(default)]
    pub saved_at_unix: u64,
    #[serde(default)]
    pub recommended_tracks: Vec<Track>,
    #[serde(default)]
    pub recommended_playlists: Vec<RemotePlaylist>,
    #[serde(default)]
    pub daily_mixes: Vec<Playlist>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimerMode {
    Off,
    Minutes(u64),
    EndOfTrack,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricsCandidate {
    #[serde(default, rename = "syncedLyrics")]
    pub synced_lyrics: String,
    #[serde(default, rename = "plainLyrics")]
    pub plain_lyrics: String,
    #[serde(default)]
    pub source: String,
    #[serde(default, rename = "lyricsDuration")]
    pub lyrics_duration: f64,
    #[serde(default, rename = "durationGap")]
    pub duration_gap: f64,
}

#[derive(Debug, Clone)]
pub struct AutoSyncResult {
    pub offset_sec: f64,
    pub high_confidence: bool,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct LyricWord {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time: f64,
    pub end_time: f64,
    pub text: Arc<str>,
    pub is_backing: bool,
    pub speaker: u8,
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistRelease {
    pub title: String,
    pub cover: String,
    pub year: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistProfile {
    pub name: String,
    pub avatar: String,
    pub fans: u64,
    pub tracks: Vec<Track>,
    pub releases: Vec<ArtistRelease>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFilter {
    All,
    Tracks,
    Artists,
    Playlists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Account,
    Playback,
    App,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchArtist {
    pub name: String,
    pub avatar: String,
    pub fans: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemotePlaylist {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover: String,
    pub source: String,
    pub url: String,
    pub track_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Library,
    Playlist(String),
    Artist(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Playlists,
    Albums,
    Artists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryLayout {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemCollection {
    Liked,
    Cached,
    Device,
}

impl SystemCollection {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Liked => "liked",
            Self::Cached => "cached_sys",
            Self::Device => "device_sys",
        }
    }
}

pub fn fmt_time(secs: f64) -> String {
    let n = secs.max(0.0).floor() as u64;
    format!("{}:{:02}", n / 60, n % 60)
}

pub fn fmt_listeners(n: u64) -> String {
    if n >= 1_000_000 {
        let v = n as f64 / 1_000_000.0;
        if (v - v.round()).abs() < 0.05 {
            format!("{}M", v.round() as u64)
        } else {
            format!("{v:.1}M")
        }
    } else if n >= 1_000 {
        format!("{}K", n / 1_000)
    } else {
        n.to_string()
    }
}

pub fn split_artists(raw: &str) -> Vec<String> {
    let s = raw.trim();
    if s.is_empty() {
        return vec!["Sanatçı".to_string()];
    }
    let normalized = s
        .replace(" feat. ", ",")
        .replace(" Feat. ", ",")
        .replace(" ft. ", ",")
        .replace(" Ft. ", ",")
        .replace(" featuring ", ",")
        .replace(" & ", ",");
    let parts: Vec<String> = normalized
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        vec![s.to_string()]
    } else {
        parts
    }
}

fn parse_mm_ss(tag: &str) -> Option<f64> {
    let (m_str, rest) = tag.split_once(':')?;
    let m: f64 = m_str.trim().parse().ok()?;
    let s: f64 = rest.replace(':', ".").trim().parse().ok()?;
    if s >= 60.0 || s < 0.0 || m < 0.0 {
        return None;
    }
    Some(m * 60.0 + s)
}

fn word_weight(word: &str) -> f64 {
    let mut vowels = 0usize;
    let mut prev_vowel = false;
    for ch in word.chars() {
        let lower = ch.to_ascii_lowercase();
        let is_v = matches!(lower, 'a' | 'e' | 'i' | 'o' | 'u' | 'ı' | 'ö' | 'ü');
        if is_v && !prev_vowel {
            vowels += 1;
        }
        prev_vowel = is_v;
    }
    let pause = if word.ends_with(['.', ',', '!', '?', ';', ':']) {
        0.25
    } else {
        0.0
    };
    (vowels.max(1) as f64) + pause
}

fn distribute_words(text: &str, start: f64, end: f64) -> Vec<LyricWord> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let dur = (end - start).max(0.0);
    let total_w: f64 = tokens.iter().map(|w| word_weight(w)).sum::<f64>().max(1.0);
    let mut cursor = start;
    let len = tokens.len();
    tokens
        .into_iter()
        .enumerate()
        .map(|(i, tok)| {
            let w_end = if i + 1 == len {
                end
            } else {
                cursor + dur * word_weight(tok) / total_w
            };
            let lw = LyricWord {
                start: cursor,
                end: w_end.max(cursor + 0.06),
                text: tok.to_string(),
            };
            cursor = w_end;
            lw
        })
        .collect()
}

pub fn parse_lrc(raw: &str, total_duration: f64) -> Arc<[LyricLine]> {
    if raw.contains("<tt") || raw.contains("<p begin=") {
        let ttml = parse_ttml(raw, total_duration);
        if !ttml.is_empty() {
            return ttml;
        }
    }

    // Entries: (start_sec, plain_clean, timed_text, explicit_end_sec, explicit_words, speaker, is_backing)
    struct ParsedEntry {
        start: f64,
        plain: String,
        timed: String,
        explicit_end: Option<f64>,
        explicit_words: Option<Vec<LyricWord>>,
        speaker: u8,
        is_backing: bool,
    }

    let mut entries: Vec<ParsedEntry> = Vec::new();
    let mut file_offset = 0.0f64;

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("[offset:") {
            if let Some(val_str) = rest.strip_suffix(']') {
                if let Ok(ms) = val_str.trim().parse::<f64>() {
                    // Guard against malformed LRC headers with extreme offsets (e.g. +50000ms)
                    file_offset = (ms / 1000.0).clamp(-10.0, 10.0);
                }
            }
            continue;
        }

        // NetEase YRC format: [lineStartMs,lineDurMs](wordStartMs,wordDurMs,0)word...
        if let Some(yrc) = try_parse_yrc_line(trimmed, file_offset) {
            entries.push(ParsedEntry {
                start: yrc.0,
                plain: yrc.1,
                timed: String::new(),
                explicit_end: Some(yrc.2),
                explicit_words: Some(yrc.3),
                speaker: yrc.4,
                is_backing: yrc.5,
            });
            continue;
        }

        // Support multiple timestamps per line e.g. [00:12.00][01:02.00]Chorus
        let mut cursor = trimmed;
        let mut stamps = Vec::new();
        while cursor.starts_with('[') {
            let Some(close_idx) = cursor.find(']') else {
                break;
            };
            let tag = &cursor[1..close_idx];
            if let Some(t) = parse_mm_ss(tag) {
                stamps.push(t);
                cursor = cursor[close_idx + 1..].trim_start();
            } else {
                // Skip non-timestamp tags like [ar:...], [ti:...]
                cursor = "";
                break;
            }
        }
        if stamps.is_empty() || cursor.is_empty() {
            continue;
        }

        let (speaker, is_backing_tag, stripped_cursor) = extract_speaker_prefix(cursor);
        let plain_clean = strip_word_stamps(stripped_cursor);
        if plain_clean.is_empty() {
            continue;
        }
        let is_backing =
            is_backing_tag || (plain_clean.starts_with('(') && plain_clean.ends_with(')'));
        for t in stamps {
            entries.push(ParsedEntry {
                start: (t + file_offset).max(0.0),
                plain: plain_clean.clone(),
                timed: stripped_cursor.to_string(),
                explicit_end: None,
                explicit_words: None,
                speaker,
                is_backing,
            });
        }
    }

    entries.sort_by(|a, b| a.start.total_cmp(&b.start));
    entries.dedup_by(|a, b| (a.start - b.start).abs() < 0.005 && a.plain == b.plain);

    let mut out = Vec::with_capacity(entries.len());
    for i in 0..entries.len() {
        let start = entries[i].start;
        let line_end = if let Some(exp_end) = entries[i].explicit_end {
            exp_end.max(start + 0.3)
        } else {
            let interval_end = if i + 1 < entries.len() {
                entries[i + 1].start.max(start + 0.3)
            } else if total_duration > start {
                total_duration
            } else {
                start + 4.5
            };
            let fallback_cap = if i + 1 == entries.len() { 7.0 } else { 4.8 };
            start + (interval_end - start).min(fallback_cap).max(0.4)
        };

        let words = if let Some(exp_words) = entries[i].explicit_words.take() {
            exp_words
        } else {
            let timed_text = &entries[i].timed;
            if timed_text.contains('<') && timed_text.contains('>') {
                parse_enhanced_words(timed_text, start, line_end, file_offset)
            } else {
                distribute_words(&entries[i].plain, start, line_end)
            }
        };

        out.push(LyricLine {
            time: start,
            end_time: line_end,
            text: Arc::from(entries[i].plain.as_str()),
            is_backing: entries[i].is_backing,
            speaker: entries[i].speaker,
            words,
        });
    }
    Arc::from(out)
}

fn extract_speaker_prefix(s: &str) -> (u8, bool, &str) {
    let trimmed = s.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    for (prefix, spk, bg) in [
        ("v1:", 0u8, false),
        ("[v1]", 0u8, false),
        ("v2:", 1u8, false),
        ("[v2]", 1u8, false),
        ("bg:", 0u8, true),
        ("[bg]", 0u8, true),
    ] {
        if lower.starts_with(prefix) {
            return (spk, bg, trimmed[prefix.len()..].trim_start());
        }
    }
    (0, false, trimmed)
}

/// Parses NetEase YRC word-synced line: `[lineStartMs,lineDurMs](wordStartMs,wordDurMs,0)word...`
fn try_parse_yrc_line(
    line: &str,
    file_offset: f64,
) -> Option<(f64, String, f64, Vec<LyricWord>, u8, bool)> {
    if !line.starts_with('[') {
        return None;
    }
    let close = line.find(']')?;
    let header = &line[1..close];
    let (l_start_s, l_dur_s) = header.split_once(',')?;
    let l_start_ms: f64 = l_start_s.trim().parse().ok()?;
    let l_dur_ms: f64 = l_dur_s.trim().parse().ok()?;
    let rest = line[close + 1..].trim();
    if !rest.starts_with('(') {
        return None;
    }

    let line_start = (l_start_ms / 1000.0 + file_offset).max(0.0);
    let line_end = (line_start + (l_dur_ms / 1000.0).max(0.3)).max(line_start + 0.3);
    let mut words: Vec<LyricWord> = Vec::new();
    let mut plain_parts: Vec<String> = Vec::new();

    let mut cursor = rest;
    while let Some(open) = cursor.find('(') {
        let Some(end_paren) = cursor[open + 1..].find(')') else {
            break;
        };
        let meta = &cursor[open + 1..open + 1 + end_paren];
        let after_paren = &cursor[open + 1 + end_paren + 1..];
        let next_open = after_paren.find('(').unwrap_or(after_paren.len());
        let word_raw = &after_paren[..next_open];
        cursor = &after_paren[next_open..];

        let mut parts = meta.split(',');
        let w_start_ms: f64 = parts.next()?.trim().parse().ok()?;
        let w_dur_ms: f64 = parts.next()?.trim().parse().ok()?;

        let w_text = word_raw.trim();
        if w_text.is_empty() {
            continue;
        }
        let w_start = (w_start_ms / 1000.0 + file_offset).max(line_start);
        let w_end = (w_start + (w_dur_ms / 1000.0).max(0.06)).min(line_end.max(w_start + 0.06));
        plain_parts.push(w_text.to_string());
        words.push(LyricWord {
            start: w_start,
            end: w_end,
            text: w_text.to_string(),
        });
    }

    if words.is_empty() {
        return None;
    }
    let plain = plain_parts.join(" ");
    let (speaker, is_backing_tag, _) = extract_speaker_prefix(&plain);
    let is_backing = is_backing_tag || (plain.starts_with('(') && plain.ends_with(')'));
    Some((line_start, plain, line_end, words, speaker, is_backing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_yrc_word_sync() {
        let raw = "[12000,3000](12000,500,0)Hello (12500,1000,0)world (13500,1500,0)today";
        let lines = parse_lrc(raw, 180.0);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].time - 12.0).abs() < 0.01);
        assert!((lines[0].end_time - 15.0).abs() < 0.01);
        assert_eq!(lines[0].text.as_ref(), "Hello world today");
        assert_eq!(lines[0].words.len(), 3);
        assert_eq!(lines[0].words[1].text, "world");
        assert!((lines[0].words[1].start - 12.5).abs() < 0.01);
    }

    #[test]
    fn test_parse_duet_and_backing_lines() {
        let raw = "[00:10.00]v1: First singer\n[00:14.00]v2: Second singer\n[00:18.00](ooh yeah)\n[00:22.00]bg: echo line";
        let lines = parse_lrc(raw, 60.0);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].speaker, 0);
        assert_eq!(lines[0].text.as_ref(), "First singer");
        assert_eq!(lines[1].speaker, 1);
        assert!(!lines[1].is_backing);
        assert_eq!(lines[1].text.as_ref(), "Second singer");
        assert!(lines[2].is_backing);
        assert!(lines[3].is_backing);
        assert_eq!(lines[3].text.as_ref(), "echo line");
    }
}

fn strip_word_stamps(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        if let Some(gt) = rest[lt + 1..].find('>') {
            let inner = &rest[lt + 1..lt + 1 + gt];
            if parse_mm_ss(inner).is_some() {
                rest = &rest[lt + 1 + gt + 1..];
                continue;
            }
        }
        out.push('<');
        rest = &rest[lt + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_enhanced_words(s: &str, line_start: f64, line_end: f64, file_offset: f64) -> Vec<LyricWord> {
    let mut segments: Vec<(f64, String)> = Vec::new();
    let mut cursor = s;
    let mut cur_time = line_start;

    while let Some(lt) = cursor.find('<') {
        let before = cursor[..lt].trim();
        if !before.is_empty() {
            segments.push((cur_time, before.to_string()));
        }
        if let Some(gt) = cursor[lt + 1..].find('>') {
            let tag = &cursor[lt + 1..lt + 1 + gt];
            if let Some(t) = parse_mm_ss(tag) {
                cur_time = (t + file_offset).clamp(line_start, line_end);
            }
            cursor = &cursor[lt + 1 + gt + 1..];
        } else {
            break;
        }
    }
    let tail = cursor.trim();
    if !tail.is_empty() {
        segments.push((cur_time, tail.to_string()));
    }
    if segments.is_empty() {
        return distribute_words(&strip_word_stamps(s), line_start, line_end);
    }

    let mut words = Vec::new();
    for i in 0..segments.len() {
        let seg_start = segments[i].0;
        let seg_end = segments
            .get(i + 1)
            .map(|x| x.0)
            .unwrap_or(line_end)
            .max(seg_start + 0.08);
        words.extend(distribute_words(&segments[i].1, seg_start, seg_end));
    }
    words
}

fn parse_ttml_time(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if let Some(sec_s) = s.strip_suffix('s') {
        return sec_s.trim().parse::<f64>().ok();
    }
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        2 => {
            let m: f64 = parts[0].trim().parse().ok()?;
            let sec: f64 = parts[1].trim().parse().ok()?;
            Some(m * 60.0 + sec)
        }
        3 => {
            let h: f64 = parts[0].trim().parse().ok()?;
            let m: f64 = parts[1].trim().parse().ok()?;
            let sec: f64 = parts[2].trim().parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        }
        _ => s.parse::<f64>().ok(),
    }
}

fn extract_xml_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let idx = attrs.find(&needle)?;
    let rest = &attrs[idx + needle.len()..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn strip_xml_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_ttml(raw: &str, total_duration: f64) -> Arc<[LyricLine]> {
    let mut out: Vec<LyricLine> = Vec::new();
    let mut cursor = raw;
    while let Some(p_start) = cursor.find("<p ") {
        let after_p = &cursor[p_start + 3..];
        let Some(tag_end) = after_p.find('>') else {
            break;
        };
        let attrs = &after_p[..tag_end];
        let body_start = &after_p[tag_end + 1..];
        let Some(p_close) = body_start.find("</p>") else {
            break;
        };
        let body = &body_start[..p_close];
        cursor = &body_start[p_close + 4..];

        let Some(begin_s) = extract_xml_attr(attrs, "begin").and_then(parse_ttml_time) else {
            continue;
        };
        let end_s = extract_xml_attr(attrs, "end")
            .and_then(parse_ttml_time)
            .unwrap_or_else(|| {
                if total_duration > begin_s {
                    (begin_s + 4.0).min(total_duration)
                } else {
                    begin_s + 4.0
                }
            })
            .max(begin_s + 0.3);

        let speaker = if attrs.contains("agent=\"v2\"") || attrs.contains("agent=\"v1000\"") {
            1u8
        } else {
            0u8
        };
        let mut is_backing = attrs.contains("x-bg");

        let mut words: Vec<LyricWord> = Vec::new();
        let mut w_cursor = body;
        while let Some(sp_idx) = w_cursor.find("<span ") {
            let after_sp = &w_cursor[sp_idx + 6..];
            let Some(sp_tag_end) = after_sp.find('>') else {
                break;
            };
            let sp_attrs = &after_sp[..sp_tag_end];
            let sp_body_start = &after_sp[sp_tag_end + 1..];
            let Some(sp_close) = sp_body_start.find("</span>") else {
                break;
            };
            let sp_text = strip_xml_tags(&sp_body_start[..sp_close]);
            w_cursor = &sp_body_start[sp_close + 7..];
            if sp_text.is_empty() {
                continue;
            }
            if let Some(wb) = extract_xml_attr(sp_attrs, "begin").and_then(parse_ttml_time) {
                let we = extract_xml_attr(sp_attrs, "end")
                    .and_then(parse_ttml_time)
                    .unwrap_or(wb + 0.25)
                    .max(wb + 0.06);
                words.push(LyricWord {
                    start: wb,
                    end: we,
                    text: sp_text,
                });
            }
        }

        let plain = if !words.is_empty() {
            words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            strip_xml_tags(body)
        };
        if plain.is_empty() {
            continue;
        }
        if plain.starts_with('(') && plain.ends_with(')') {
            is_backing = true;
        }
        if words.is_empty() {
            words = distribute_words(&plain, begin_s, end_s);
        }
        out.push(LyricLine {
            time: begin_s,
            end_time: end_s,
            text: Arc::from(plain.as_str()),
            is_backing,
            speaker,
            words,
        });
    }
    out.sort_by(|a, b| a.time.total_cmp(&b.time));
    Arc::from(out)
}

#[cfg(test)]
mod ttml_tests {
    use super::*;

    #[test]
    fn test_parse_ttml_word_sync() {
        let xml = r#"<tt><body><div>
<p begin="00:10.000" end="00:13.000" ttm:agent="v1"><span begin="00:10.000" end="00:10.800">Hello</span> <span begin="00:10.800" end="00:12.000">world</span></p>
<p begin="00:14.000" end="00:16.000" ttm:agent="v2" ttm:role="x-bg"><span>(yeah)</span></p>
</div></body></tt>"#;
        let lines = parse_lrc(xml, 180.0);
        assert_eq!(lines.len(), 2);
        assert!((lines[0].time - 10.0).abs() < 0.01);
        assert_eq!(lines[0].words.len(), 2);
        assert_eq!(lines[0].words[1].text, "world");
        assert_eq!(lines[1].speaker, 1);
        assert!(lines[1].is_backing);
    }
}
