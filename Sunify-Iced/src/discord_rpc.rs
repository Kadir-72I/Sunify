use serde_json::json;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{self, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

const CLIENT_ID: &str = "1570821512984793228";
pub const DEEP_LINK_PORT: u16 = 47391;
const GITHUB_RELEASES_URL: &str = "https://github.com/Kadir-72I/Sunify/releases/latest";

#[derive(Debug, Clone)]
enum RpcCmd {
    Update {
        track_id: String,
        title: String,
        artist: String,
        thumbnail: String,
        position: f64,
        duration: f64,
        is_playing: bool,
    },
    Clear,
}

pub struct DiscordRpc {
    tx: Sender<RpcCmd>,
}

impl DiscordRpc {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<RpcCmd>();
        std::thread::Builder::new()
            .name("sunify-discord-rpc".into())
            .spawn(move || rpc_loop(rx))
            .ok();
        Self { tx }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &self,
        track_id: &str,
        title: &str,
        artist: &str,
        thumbnail: &str,
        position: f64,
        duration: f64,
        is_playing: bool,
    ) {
        let _ = self.tx.send(RpcCmd::Update {
            track_id: track_id.to_string(),
            title: title.to_string(),
            artist: artist.to_string(),
            thumbnail: thumbnail.to_string(),
            position,
            duration,
            is_playing,
        });
    }

    pub fn clear(&self) {
        let _ = self.tx.send(RpcCmd::Clear);
    }
}

/// Registers `sunify://` custom URL protocol in HKCU on Windows (no admin needed)
/// so clicking a Sunify deep link launches Sunify and opens that exact song.
pub fn register_windows_protocol() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let exe_str = exe.to_string_lossy().to_string();
        let cmd_val = format!("\"{exe_str}\" \"%1\"");
        let _ = std::process::Command::new("reg")
            .args([
                "add",
                r"HKCU\Software\Classes\sunify",
                "/ve",
                "/d",
                "URL:Sunify Music Protocol",
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = std::process::Command::new("reg")
            .args([
                "add",
                r"HKCU\Software\Classes\sunify",
                "/v",
                "URL Protocol",
                "/d",
                "",
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = std::process::Command::new("reg")
            .args([
                "add",
                r"HKCU\Software\Classes\sunify\shell\open\command",
                "/ve",
                "/d",
                &cmd_val,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

/// Parses a `sunify://play?id=...&q=...` or `/play?id=...&q=...` query into `(id, query)`
pub fn parse_deep_link_query(raw: &str) -> Option<(String, String)> {
    let q_part = raw.split_once('?')?.1;
    let mut id = String::new();
    let mut query = String::new();
    for pair in q_part.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let decoded = urlencoding::decode(v)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| v.to_string())
            .replace('+', " ");
        match k {
            "id" => id = decoded.trim().to_string(),
            "q" => query = decoded.trim().to_string(),
            _ => {}
        }
    }
    if id.is_empty() && query.is_empty() {
        None
    } else {
        Some((id, query))
    }
}

fn connect_pipe() -> Option<File> {
    #[cfg(windows)]
    {
        for i in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{i}");
            if let Ok(mut f) = OpenOptions::new().read(true).write(true).open(&path) {
                let hs = json!({ "v": 1, "client_id": CLIENT_ID });
                if write_packet(&mut f, 0, &hs.to_string()).is_ok() {
                    let mut hdr = [0u8; 8];
                    if f.read_exact(&mut hdr).is_ok() {
                        let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
                        if len < 65536 {
                            let mut body = vec![0u8; len];
                            let _ = f.read_exact(&mut body);
                        }
                        return Some(f);
                    }
                }
            }
        }
    }
    None
}

fn write_packet(pipe: &mut File, opcode: u32, payload: &str) -> std::io::Result<()> {
    let bytes = payload.as_bytes();
    let mut pkt = Vec::with_capacity(8 + bytes.len());
    pkt.extend_from_slice(&opcode.to_le_bytes());
    pkt.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    pkt.extend_from_slice(bytes);
    pipe.write_all(&pkt)?;
    pipe.flush()
}

fn rpc_loop(rx: mpsc::Receiver<RpcCmd>) {
    let mut pipe: Option<File> = None;

    while let Ok(cmd) = rx.recv() {
        if pipe.is_none() {
            pipe = connect_pipe();
        }
        let Some(p) = pipe.as_mut() else {
            continue;
        };
        let pid = std::process::id();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(1)
            .to_string();

        let payload = match cmd {
            RpcCmd::Clear => json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": pid },
                "nonce": nonce
            }),
            RpcCmd::Update {
                track_id,
                title,
                artist,
                thumbnail,
                position,
                duration,
                is_playing,
            } => {
                let fmt_clk = |sec: f64| -> String {
                    let s = sec.max(0.0).floor() as u64;
                    format!("{}:{:02}", s / 60, s % 60)
                };
                let mut clean_title = title
                    .replace("(Official Video)", "")
                    .replace("(Official Audio)", "")
                    .replace("(Official Music Video)", "")
                    .trim()
                    .to_string();
                if clean_title.len() < 2 {
                    clean_title.push(' ');
                }
                let details: String = clean_title.chars().take(126).collect();
                let clean_artist = artist.trim();
                let state_str: String = if is_playing {
                    format!("sanatçı: {clean_artist}")
                } else if duration > 1.0 {
                    format!(
                        "⏸ Duraklatıldı • {clean_artist} ({} / {})",
                        fmt_clk(position),
                        fmt_clk(duration)
                    )
                } else {
                    format!("⏸ Duraklatıldı • {clean_artist}")
                }
                .chars()
                .take(126)
                .collect();

                let large_text: String = if duration > 1.0 {
                    format!(
                        "{clean_title} — {clean_artist} [{} / {}]",
                        fmt_clk(position),
                        fmt_clk(duration)
                    )
                } else {
                    format!("{clean_title} — {clean_artist}")
                }
                .chars()
                .take(126)
                .collect();

                let q_raw = format!("{clean_artist} {clean_title}");
                let q_enc = urlencoding::encode(&q_raw);
                let id_enc = urlencoding::encode(track_id.trim());
                let listen_url = format!(
                    "http://127.0.0.1:{DEEP_LINK_PORT}/play?id={id_enc}&q={q_enc}"
                );

                let now_sec = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let mut activity = json!({
                    "type": 2,
                    "name": "Sunify'da",
                    "details": details,
                    "state": state_str,
                    "assets": {
                        "large_image": if thumbnail.starts_with("http") { thumbnail } else { "sunify_logo".to_string() },
                        "large_text": large_text,
                        "small_image": "sunify_logo",
                        "small_text": if is_playing { "▶ Sunify Desktop" } else { "⏸ Duraklatıldı" }
                    },
                    "buttons": [
                        { "label": "🎵 Sunify'da Dinle", "url": listen_url },
                        { "label": "✨ Sunify'ı İndir", "url": GITHUB_RELEASES_URL }
                    ]
                });
                if is_playing && duration > 1.0 {
                    let start = now_sec.saturating_sub(position.max(0.0) as u64);
                    let end = start + (duration as u64);
                    activity["timestamps"] = json!({ "start": start, "end": end });
                }
                json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": pid, "activity": activity },
                    "nonce": nonce
                })
            }
        };

        if write_packet(p, 1, &payload.to_string()).is_err() {
            pipe = None;
        }
    }
}
