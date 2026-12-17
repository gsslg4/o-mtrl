#![cfg_attr(windows, windows_subsystem = "windows")]

mod discord;
mod import;
mod profile;
mod scan;
mod taskbar;

use discord::{DiscordClient, TrackPresence};
use scan::LibraryResult;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_shell::ShellExt;

#[derive(Default)]
struct AppState {
    roots: Mutex<Vec<String>>,
    view: Mutex<String>,
    bar_visible: Mutex<bool>,
    full_bounds: Mutex<Option<(i32, i32, u32, u32)>>,
    discord: std::sync::Arc<DiscordClient>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewTrack {
    artist: String,
    title: String,
    mapper: String,
    set_id: i64,
    source: String,
    audio: String,
    cover: String,
}

fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("o-mtrl"))
}

fn config_file(app: &AppHandle) -> PathBuf {
    app_data_dir(app).join("folders.json")
}

fn cache_file(app: &AppHandle) -> PathBuf {
    app_data_dir(app).join("library-v1.json")
}

fn downloads_dir(app: &AppHandle) -> PathBuf {
    app_data_dir(app).join("OWC")
}

fn default_roots() -> Vec<String> {
    let mut out = Vec::new();
    for env_key in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            for sub in ["osu", "osulazer"] {
                let lazer = PathBuf::from(&base).join(sub);
                if lazer.join("client.realm").is_file() {
                    let s = lazer.to_string_lossy().into_owned();
                    if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&s)) {
                        out.push(s);
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        let lazer = PathBuf::from(&home).join("Library/Application Support/osu");
        if lazer.join("client.realm").is_file() {
            out.push(lazer.to_string_lossy().into_owned());
        }
    }
    #[cfg(target_os = "linux")]
    if let Ok(home) = std::env::var("HOME") {
        let mut candidates = vec![
            PathBuf::from(&home).join(".local/share/osu"),
            PathBuf::from(&home).join(".var/app/sh.ppy.osu/data/osu"),
        ];
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            candidates.insert(0, PathBuf::from(xdg).join("osu"));
        }
        for lazer in candidates {
            if lazer.join("client.realm").is_file() {
                let s = lazer.to_string_lossy().into_owned();
                if !out.iter().any(|x: &String| x == &s) {
                    out.push(s);
                }
            }
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let stable = PathBuf::from(local).join("osu!").join("Songs");
        if stable.is_dir() {
            out.push(stable.to_string_lossy().into_owned());
        }
    }
    out
}

fn load_roots(app: &AppHandle) -> Vec<String> {
    let cfg = config_file(app);
    let defaults = default_roots();
    if let Ok(raw) = fs::read_to_string(&cfg) {
        if let Ok(mut parsed) = serde_json::from_str::<Vec<String>>(&raw) {
            let mut changed = false;
            for d in defaults {
                if !parsed.iter().any(|r| r.eq_ignore_ascii_case(&d)) {
                    parsed.push(d);
                    changed = true;
                }
            }
            if changed {
                save_roots(app, &parsed);
            }
            return parsed;
        }
    }
    save_roots(app, &defaults);
    defaults
}

fn save_roots(app: &AppHandle, roots: &[String]) {
    let cfg = config_file(app);
    if let Some(parent) = cfg.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(cfg, serde_json::to_string(roots).unwrap_or_default());
}

#[tauri::command]
fn library_cache(app: AppHandle, state: State<AppState>) -> Option<LibraryResult> {
    let roots = load_roots(&app);
    *state.roots.lock().unwrap() = roots.clone();
    let cache = cache_file(&app);
    let raw = fs::read_to_string(cache).ok()?;
    let mut res: LibraryResult = serde_json::from_str(&raw).ok()?;
    res.roots = roots;
    res.has_downloads = downloads_dir(&app).exists();
    Some(res)
}

#[tauri::command]
async fn library_refresh(app: AppHandle, state: State<'_, AppState>) -> Result<LibraryResult, String> {
    let mut roots = state.roots.lock().unwrap().clone();
    if roots.is_empty() {
        roots = load_roots(&app);
        *state.roots.lock().unwrap() = roots.clone();
    }
    let dl = downloads_dir(&app);
    let res = tokio::task::spawn_blocking(move || scan::scan_all(&roots, Some(&dl)))
        .await
        .map_err(|e| e.to_string())?;
    let cache = cache_file(&app);
    if let Some(parent) = cache.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json_str) = serde_json::to_string(&res) {
        let _ = fs::write(cache, json_str);
    }
    Ok(res)
}

#[tauri::command]
async fn library_add_folder(app: AppHandle, state: State<'_, AppState>) -> Result<Option<LibraryResult>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("Select osu! Songs folder")
        .blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let path_str = folder.to_string();
    let mut roots = state.roots.lock().unwrap().clone();
    if !roots.iter().any(|r| r.eq_ignore_ascii_case(&path_str)) {
        roots.push(path_str);
    }
    *state.roots.lock().unwrap() = roots.clone();
    save_roots(&app, &roots);
    Ok(Some(library_refresh(app, state).await?))
}

#[tauri::command]
async fn library_remove_folder(app: AppHandle, state: State<'_, AppState>, index: usize) -> Result<LibraryResult, String> {
    let mut roots = state.roots.lock().unwrap().clone();
    if index < roots.len() {
        roots.remove(index);
    }
    *state.roots.lock().unwrap() = roots.clone();
    save_roots(&app, &roots);
    library_refresh(app, state).await
}

#[tauri::command]
async fn import_osz(app: AppHandle, state: State<'_, AppState>) -> Result<Option<LibraryResult>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("Import .osz beatmap")
        .add_filter("osu! Beatmap (.osz)", &["osz"])
        .blocking_pick_file();
    let Some(file) = picked else {
        return Ok(None);
    };
    let path = PathBuf::from(file.to_string());
    let dl = downloads_dir(&app);
    import::import_osz_file(&path, &dl)?;
    Ok(Some(library_refresh(app, state).await?))
}

#[tauri::command]
fn owc_catalogue() -> Result<Value, String> {
    import::owc_catalogue()
}

#[tauri::command]
fn open_downloads(app: AppHandle) -> Result<(), String> {
    let dl = downloads_dir(&app);
    if !dl.exists() {
        fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
    }
    #[allow(deprecated)]
    app.shell().open(dl.to_string_lossy().to_string(), None).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only HTTPS URLs are allowed".into());
    }
    #[allow(deprecated)]
    app.shell().open(url, None).map_err(|e| e.to_string())
}

#[tauri::command]
async fn osu_site_login(app: AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window("osu-login") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let url: tauri::Url = "https://osu.ppy.sh/home".parse().unwrap();
    let handled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handled_nav = handled.clone();
    let app_nav = app.clone();

    let init_js = r#"(() => {
        if (window.__omtrlLoginPoller) return;
        window.__omtrlLoginPoller = true;
        let busy = false;
        const check = async () => {
            if (busy || location.origin !== 'https://osu.ppy.sh') return;
            try {
                const el = document.getElementById('json-current-user');
                if (el) {
                    const u = JSON.parse(el.textContent || '{}');
                    if (u && Number.isSafeInteger(u.id) && u.id > 0) {
                        location.replace('https://osu.ppy.sh/home?omtrl_uid=' + u.id);
                        return;
                    }
                }
                busy = true;
                const res = await fetch('https://osu.ppy.sh/', { credentials: 'same-origin', cache: 'no-store' });
                const html = await res.text();
                const m = html.match(/<script\b[^>]*\sid\s*=\s*["']json-current-user["'][^>]*>([\s\S]*?)<\/script>/i);
                if (m) {
                    const u = JSON.parse(m[1] || '{}');
                    if (u && Number.isSafeInteger(u.id) && u.id > 0) {
                        location.replace('https://osu.ppy.sh/home?omtrl_uid=' + u.id);
                    }
                }
            } catch {} finally { busy = false; }
        };
        setInterval(check, 800);
        window.addEventListener('DOMContentLoaded', check);
    })();"#;

    let win = WebviewWindowBuilder::new(&app, "osu-login", WebviewUrl::External(url))
        .title("osu! — Вход в аккаунт")
        .inner_size(980.0, 740.0)
        .center()
        .initialization_script(init_js)
        .on_navigation(move |nav_url| {
            let s = nav_url.as_str();
            if let Some(pos) = s.find("omtrl_uid=") {
                let uid: String = s[pos + 10..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if !uid.is_empty() && !handled_nav.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    let ah = app_nav.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(w) = ah.get_webview_window("osu-login") {
                            let _ = w.close();
                        }
                        if let Ok(prof) = profile::connect_profile(&uid).await {
                            let _ = ah.emit("osu-logged-in", prof);
                        }
                    });
                    return false;
                }
            }
            true
        })
        .build()
        .map_err(|e| e.to_string())?;

    let _ = win.show();
    Ok(())
}

#[tauri::command]
async fn profile_connect(key: String) -> Result<profile::OsuProfile, String> {
    profile::connect_profile(&key).await
}

#[tauri::command]
async fn preview_beatmap(id: String) -> Result<Option<PreviewTrack>, String> {
    let clean: String = id.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.is_empty() {
        return Ok(None);
    }
    let set_id: i64 = clean.parse().map_err(|_| "Invalid ID".to_string())?;
    let url = format!("https://osu.ppy.sh/beatmapsets/{}", set_id);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(9))
        .build()
        .map_err(|e| e.to_string())?;
    let html = client
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    for part in html.split("<script") {
        if !part.contains("\"preview_url\"") {
            continue;
        }
        if let Some(gt) = part.find('>') {
            if let Some(end) = part[gt + 1..].find("</script>") {
                let body = &part[gt + 1..gt + 1 + end];
                if let Ok(v) = serde_json::from_str::<Value>(body) {
                    if v.get("id").and_then(|x| x.as_i64()) == Some(set_id) {
                        let cache_dir = std::env::temp_dir();
                        let mut audio_path = ["mp3", "ogg", "wav", "flac"]
                            .iter()
                            .map(|ext| cache_dir.join(format!("omtrl-owc-{}.{}", set_id, ext)))
                            .find(|p| p.is_file());

                        if audio_path.is_none() {
                            let dl_client = reqwest::Client::builder()
                                .timeout(std::time::Duration::from_secs(60))
                                .build()
                                .unwrap_or_else(|_| client.clone());
                            for mirror in [
                                format!("https://catboy.best/d/{}", set_id),
                                format!("https://api.nerinyan.moe/d/{}", set_id),
                            ] {
                                if let Ok(resp) = dl_client.get(&mirror).send().await {
                                    if resp.status().is_success() {
                                        if let Ok(bytes) = resp.bytes().await {
                                            if let Some(extracted) = extract_osz_audio(&bytes, set_id, &cache_dir) {
                                                audio_path = Some(extracted);
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if audio_path.is_none() {
                            let preview_url = format!("https://b.ppy.sh/preview/{}.mp3", set_id);
                            let fallback_path = cache_dir.join(format!("omtrl-preview-{}.mp3", set_id));
                            if !fallback_path.is_file() {
                                if let Ok(resp) = client.get(&preview_url).send().await {
                                    if let Ok(bytes) = resp.bytes().await {
                                        let _ = fs::write(&fallback_path, &bytes);
                                    }
                                }
                            }
                            if fallback_path.is_file() {
                                audio_path = Some(fallback_path);
                            }
                        }

                        let audio = audio_path
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_else(|| format!("https://b.ppy.sh/preview/{}.mp3", set_id));
                        return Ok(Some(PreviewTrack {
                            artist: v
                                .get("artist")
                                .and_then(|x| x.as_str())
                                .unwrap_or("Unknown")
                                .into(),
                            title: v
                                .get("title")
                                .and_then(|x| x.as_str())
                                .unwrap_or("Preview")
                                .into(),
                            mapper: v
                                .get("creator")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .into(),
                            set_id,
                            source: "превью".into(),
                            audio,
                            cover: format!(
                                "https://assets.ppy.sh/beatmaps/{}/covers/cover.jpg",
                                set_id
                            ),
                        }));
                    }
                }
            }
        }
    }
    Ok(None)
}

fn extract_osz_audio(bytes: &[u8], set_id: i64, cache_dir: &std::path::Path) -> Option<PathBuf> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut audio_name: Option<String> = None;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).ok()?;
        if file.name().to_lowercase().ends_with(".osu") {
            let mut text = String::new();
            let _ = file.read_to_string(&mut text);
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("AudioFilename:") {
                    audio_name = Some(rest.trim().to_string());
                    break;
                }
            }
            if audio_name.is_some() {
                break;
            }
        }
    }
    let target = audio_name?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).ok()?;
        if file.name().eq_ignore_ascii_case(&target) {
            let ext = std::path::Path::new(&target)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("mp3")
                .to_lowercase();
            let out_path = cache_dir.join(format!("omtrl-owc-{}.{}", set_id, ext));
            let mut data = Vec::new();
            file.read_to_end(&mut data).ok()?;
            fs::write(&out_path, &data).ok()?;
            return Some(out_path);
        }
    }
    None
}

#[tauri::command]
async fn save_cover(app: AppHandle, src: String) -> Result<String, String> {
    let src_path = PathBuf::from(&src);
    if !src_path.is_file() {
        return Ok("error".into());
    }
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg");
    let picked = app
        .dialog()
        .file()
        .set_title("Save original cover")
        .set_file_name(format!("cover.{}", ext))
        .add_filter("Image", &[ext])
        .blocking_save_file();
    let Some(dest) = picked else {
        return Ok("cancel".into());
    };
    fs::copy(&src_path, dest.to_string()).map_err(|e| e.to_string())?;
    Ok("saved".into())
}

#[tauri::command]
async fn discord_update(state: State<'_, AppState>, track: Option<TrackPresence>) -> Result<String, String> {
    Ok(state.discord.update(track).await)
}

fn switch_mode(app: &AppHandle, state: &AppState, next: &str) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let mut view = state.view.lock().unwrap();
    if next == "bar" {
        toggle_pill(app, state, Some(true));
        let _ = win.hide();
        return;
    }
    let _ = win.unminimize();
    if *view == next {
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    if *view == "full" {
        if let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) {
            *state.full_bounds.lock().unwrap() = Some((pos.x, pos.y, size.width, size.height));
        }
    }
    *view = next.to_string();
    if next == "mini" {
        let _ = win.set_min_size(Some(PhysicalSize::new(1, 1)));
        let _ = win.set_size(PhysicalSize::new(420, 160));
        let _ = win.set_resizable(false);
        let _ = win.set_always_on_top(true);
        if let Ok(Some(mon)) = win.current_monitor() {
            let area = mon.size();
            let x = (area.width as i32) - 440;
            let y = (area.height as i32) - 210;
            let _ = win.set_position(PhysicalPosition::new(x.max(16), y.max(16)));
        }
    } else {
        let _ = win.set_always_on_top(false);
        let _ = win.set_resizable(true);
        let _ = win.set_min_size(Some(PhysicalSize::new(880, 580)));
        if let Some((x, y, w, h)) = *state.full_bounds.lock().unwrap() {
            let _ = win.set_size(PhysicalSize::new(w, h));
            let _ = win.set_position(PhysicalPosition::new(x, y));
        } else {
            let _ = win.set_size(PhysicalSize::new(1240, 800));
            let _ = win.center();
        }
    }
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("mode-changed", next);
}

fn toggle_pill(app: &AppHandle, state: &AppState, force: Option<bool>) {
    let mut visible = state.bar_visible.lock().unwrap();
    let next = force.unwrap_or(!*visible);
    *visible = next;
    if !next {
        if let Some(pill) = app.get_webview_window("pill") {
            let _ = pill.close();
        }
        let _ = app.emit("bar-state", false);
        return;
    }

    let scale = app
        .get_webview_window("main")
        .and_then(|w| w.scale_factor().ok())
        .unwrap_or(1.0);
    let fallback_rect = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| {
            let s = m.size();
            let pw = (176.0 * scale) as u32;
            let ph = (34.0 * scale) as u32;
            ((s.width as i32) - (pw as i32) - (240.0 * scale) as i32, (s.height as i32) - (ph as i32) - (8.0 * scale) as i32, pw, ph)
        })
        .unwrap_or((16, 16, 176, 34));
    let rect = taskbar::compute_pill_rect(176, 34, scale).unwrap_or(fallback_rect);

    if let Some(pill) = app.get_webview_window("pill") {
        let _ = pill.set_size(PhysicalSize::new(rect.2, rect.3));
        let _ = pill.set_position(PhysicalPosition::new(rect.0, rect.1));
        let _ = pill.show();
    } else if let Ok(pill) = WebviewWindowBuilder::new(app, "pill", WebviewUrl::App("pill.html".into()))
        .title("osu!wave capsule")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .inner_size(176.0, 34.0)
        .build()
    {
        let _ = pill.set_size(PhysicalSize::new(rect.2, rect.3));
        let _ = pill.set_position(PhysicalPosition::new(rect.0, rect.1));
        let _ = pill.show();
    }
    let _ = app.emit("bar-state", true);
}

#[tauri::command]
async fn window_cmd(app: AppHandle, state: State<'_, AppState>, cmd: String) -> Result<(), String> {
    let Some(win) = app.get_webview_window("main") else {
        return Ok(());
    };
    match cmd.as_str() {
        "min" => {
            let _ = win.minimize();
        }
        "hide" => {
            let _ = win.hide();
        }
        "quit" => {
            let client = state.discord.clone();
            tauri::async_runtime::spawn(async move { client.update(None).await; });
            app.exit(0);
        }
        "mini" => {
            let next = if *state.view.lock().unwrap() == "mini" {
                "full"
            } else {
                "mini"
            };
            switch_mode(&app, &state, next);
        }
        "full" => switch_mode(&app, &state, "full"),
        "bar" => switch_mode(&app, &state, "bar"),
        "toggleBar" => toggle_pill(&app, &state, None),
        "telegram" => {
            #[allow(deprecated)]
            let _ = app.shell().open("https://t.me/osuwave", None);
        }
        _ => {}
    }
    Ok(())
}

#[tauri::command]
fn status_sync(app: AppHandle, payload: Value) {
    let _ = app.emit("pill-media", payload);
}

#[tauri::command]
async fn pill_action(app: AppHandle, state: State<'_, AppState>, id: String, value: Option<i32>) -> Result<(), String> {
    match id.as_str() {
        "full" => switch_mode(&app, &state, "full"),
        "mini" => switch_mode(&app, &state, "mini"),
        "hide" => toggle_pill(&app, &state, Some(false)),
        _ => {
            let _ = app.emit("player-action", json!({ "id": id, "value": value }));
        }
    }
    Ok(())
}

static MEDIA_PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();

#[tauri::command]
fn media_port() -> u16 {
    *MEDIA_PORT.get().unwrap_or(&0)
}

async fn serve_media(mut stream: tokio::net::TcpStream) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf).await {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let raw_target = first_line.split_whitespace().nth(1).unwrap_or("");
    let encoded_path = raw_target.split("p=").nth(1).unwrap_or("");
    let decoded_path = percent_decode(encoded_path);
    let path = std::path::Path::new(&decoded_path);
    if !path.is_file() {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    }
    let data = match tokio::fs::read(path).await {
        Ok(d) => d,
        Err(_) => {
            let _ = stream
                .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n")
                .await;
            return;
        }
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mime = match ext.as_str() {
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    };
    let total = data.len();
    let range_hdr = req
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
        .and_then(|l| l.split('=').nth(1));
    if let Some(r) = range_hdr {
        let mut parts = r.trim().split('-');
        let start = parts.next().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
        let end = parts
            .next()
            .and_then(|s| if s.is_empty() { None } else { s.parse::<usize>().ok() })
            .unwrap_or(total.saturating_sub(1))
            .min(total.saturating_sub(1));
        if start <= end && end < total {
            let slice = &data[start..=end];
            let hdr = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
                mime,
                slice.len(),
                start,
                end,
                total
            );
            let _ = stream.write_all(hdr.as_bytes()).await;
            let _ = stream.write_all(slice).await;
            return;
        }
    }
    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        mime, total
    );
    let _ = stream.write_all(hdr.as_bytes()).await;
    let _ = stream.write_all(&data).await;
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(AppState {
            view: Mutex::new("full".into()),
            discord: std::sync::Arc::new(DiscordClient::new()),
            ..Default::default()
        })
        .setup(|app| {
            if let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") {
                if let Ok(addr) = listener.local_addr() {
                    let _ = MEDIA_PORT.set(addr.port());
                    let _ = listener.set_nonblocking(true);
                    tauri::async_runtime::spawn(async move {
                        if let Ok(async_listener) = tokio::net::TcpListener::from_std(listener) {
                            loop {
                                if let Ok((stream, _)) = async_listener.accept().await {
                                    tokio::spawn(serve_media(stream));
                                }
                            }
                        }
                    });
                }
            }
            let prev_item = MenuItem::with_id(app, "prev", "Previous", true, None::<&str>)?;
            let play_item = MenuItem::with_id(app, "play", "Play / Pause", true, None::<&str>)?;
            let next_item = MenuItem::with_id(app, "next", "Next", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let lib_item = MenuItem::with_id(app, "full", "Library", true, None::<&str>)?;
            let mini_item = MenuItem::with_id(app, "mini", "Mini player", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &prev_item, &play_item, &next_item, &sep1, &lib_item, &mini_item,
                    &sep2, &quit_item,
                ],
            )?;

            let icon = app.default_window_icon().cloned().unwrap();
            TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .tooltip("o!mtrl")
                .on_menu_event(|app, event| {
                    let state = app.state::<AppState>();
                    match event.id.as_ref() {
                        "prev" | "play" | "next" => {
                            let _ = app.emit("player-action", json!({ "id": event.id.as_ref() }));
                        }
                        "full" => switch_mode(app, &state, "full"),
                        "mini" => switch_mode(app, &state, "mini"),
                        "quit" => {
                            let client = state.discord.clone();
                            tauri::async_runtime::spawn(async move { client.update(None).await; });
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        let state = app.state::<AppState>();
                        switch_mode(app, &state, "full");
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library_cache,
            library_refresh,
            library_add_folder,
            library_remove_folder,
            import_osz,
            owc_catalogue,
            open_downloads,
            open_external,
            preview_beatmap,
            profile_connect,
            osu_site_login,
            save_cover,
            discord_update,
            window_cmd,
            status_sync,
            pill_action,
            media_port,
        ])
        .run(tauri::generate_context!())
        .expect("error while running o!mtrl");
}
