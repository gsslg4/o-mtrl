use serde::Deserialize;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;

#[cfg(windows)]
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient as IpcStream};
#[cfg(unix)]
use tokio::net::UnixStream as IpcStream;

const APP_ID: &str = "1582441875112202364";
static NONCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPresence {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub set_id: Option<i64>,
    pub speed: Option<String>,
    pub playing: bool,
    pub position: Option<f64>,
    pub duration: Option<f64>,
}

pub struct DiscordClient {
    pipe: Mutex<Option<IpcStream>>,
}

impl Default for DiscordClient {
    fn default() -> Self {
        Self::new()
    }
}

fn pad_min_len(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() == 1 {
        format!("{}\u{200b}", trimmed)
    } else {
        trimmed.to_string()
    }
}

#[cfg(windows)]
async fn open_ipc(i: u8) -> Option<IpcStream> {
    let path = format!(r"\\.\pipe\discord-ipc-{}", i);
    ClientOptions::new().open(&path).ok()
}

#[cfg(unix)]
async fn open_ipc(i: u8) -> Option<IpcStream> {
    let mut dirs = Vec::new();
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        let base = xdg.trim_end_matches('/');
        dirs.push(base.to_string());
        dirs.push(format!("{}/app/com.discordapp.Discord", base));
        dirs.push(format!("{}/app/dev.vencord.Vesktop", base));
        dirs.push(format!("{}/snap.discord", base));
    }
    if let Ok(tmp) = std::env::var("TMPDIR") {
        dirs.push(tmp.trim_end_matches('/').to_string());
    }
    dirs.push("/tmp".into());
    for base in dirs {
        let path = format!("{}/discord-ipc-{}", base, i);
        if let Ok(stream) = IpcStream::connect(&path).await {
            return Some(stream);
        }
    }
    None
}

impl DiscordClient {
    pub fn new() -> Self {
        Self {
            pipe: Mutex::new(None),
        }
    }

    async fn connect(&self) -> Option<IpcStream> {
        for i in 0..10 {
            if let Some(mut client) = open_ipc(i).await {
                let handshake = json!({ "v": 1, "client_id": APP_ID }).to_string();
                if write_frame(&mut client, 0, handshake.as_bytes()).await.is_ok()
                    && read_frame(&mut client).await.is_ok()
                {
                    return Some(client);
                }
            }
        }
        None
    }

    pub async fn update(&self, track: Option<TrackPresence>) -> String {
        let mut guard = self.pipe.lock().await;
        if track.as_ref().map(|t| !t.playing).unwrap_or(true) {
            if let Some(mut client) = guard.take() {
                let nonce = NONCE.fetch_add(1, Ordering::Relaxed).to_string();
                let payload = json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": std::process::id(), "activity": null },
                    "nonce": nonce
                })
                .to_string();
                let _ = write_frame(&mut client, 1, payload.as_bytes()).await;
                drop(client);
            }
            return "idle".into();
        }

        if guard.is_none() {
            *guard = self.connect().await;
        }
        let Some(ref mut client) = *guard else {
            return "waiting".into();
        };

        let t = track.unwrap();
        let raw_title = t.title.unwrap_or_else(|| "o!mtrl".into());
        let title = pad_min_len(&raw_title);
        let artist = t.artist.unwrap_or_default();
        let mod_str = match t.speed.as_deref() {
            Some("ht") => " · HT",
            Some("dt") => " · DT",
            Some("nc") => " · NC",
            _ => "",
        };
        let state_text = pad_min_len(&format!(
            "{}{}",
            if artist.trim().is_empty() { "o!mtrl" } else { artist.trim() },
            mod_str
        ));

        let mut activity = json!({
            "type": 2,
            "status_display_type": 2,
            "details": title,
            "state": state_text
        });

        if let Some(id) = t.set_id.filter(|&id| id > 0) {
            activity["assets"] = json!({
                "large_image": format!("https://assets.ppy.sh/beatmaps/{}/covers/list@2x.jpg", id)
            });
        }

        if let (Some(pos), Some(dur)) = (t.position, t.duration) {
            if dur > 0.0 && dur < 86400.0 && pos >= 0.0 && pos < dur {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as f64)
                    .unwrap_or(0.0);
                let rate = match t.speed.as_deref() {
                    Some("ht") => 0.75,
                    Some("dt") | Some("nc") => 1.5,
                    _ => 1.0,
                };
                let ms_per_sec = 1000.0 / rate;
                let start = (now_ms - pos * ms_per_sec).round() as i64;
                let end = (now_ms + (dur - pos) * ms_per_sec).round() as i64;
                activity["timestamps"] = json!({ "start": start, "end": end });
            }
        }

        let nonce = NONCE.fetch_add(1, Ordering::Relaxed).to_string();
        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": nonce
        })
        .to_string();

        if write_frame(client, 1, payload.as_bytes()).await.is_err()
            || read_frame(client).await.is_err()
        {
            *guard = None;
            return "waiting".into();
        }
        "connected".into()
    }
}

async fn write_frame(client: &mut IpcStream, op: u32, payload: &[u8]) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(8 + payload.len());
    buf.extend_from_slice(&op.to_le_bytes());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(payload);
    client.write_all(&buf).await
}

async fn read_frame(client: &mut IpcStream) -> std::io::Result<()> {
    let mut header = [0u8; 8];
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        client.read_exact(&mut header),
    )
    .await
    .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "timeout"))??;
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 0 && len < 65536 {
        let mut body = vec![0u8; len];
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            client.read_exact(&mut body),
        )
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "timeout"))??;
    }
    Ok(())
}
