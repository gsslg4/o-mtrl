use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub audio: String,
    pub cover: Option<String>,
    pub set_id: Option<i64>,
    pub map_id: Option<i64>,
    pub artist: String,
    pub title: String,
    pub mapper: String,
    pub source: String,
    pub added: u64,
    pub map: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsuCollection {
    pub id: String,
    pub name: String,
    pub source: String,
    pub count: usize,
    pub missing: usize,
    pub songs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryResult {
    pub tracks: Vec<Track>,
    pub collections: Vec<OsuCollection>,
    pub warnings: Vec<String>,
    pub roots: Vec<String>,
    pub has_downloads: bool,
}

fn read_uleb128(cur: &mut Cursor<&[u8]>) -> Result<usize, ()> {
    let mut result: usize = 0;
    let mut shift = 0;
    loop {
        let mut buf = [0u8; 1];
        cur.read_exact(&mut buf).map_err(|_| ())?;
        let b = buf[0];
        result |= ((b & 0x7f) as usize) << shift;
        if b & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift > 28 {
            return Err(());
        }
    }
}

fn read_osu_string(cur: &mut Cursor<&[u8]>) -> Result<String, ()> {
    let mut flag = [0u8; 1];
    cur.read_exact(&mut flag).map_err(|_| ())?;
    if flag[0] == 0 {
        return Ok(String::new());
    }
    if flag[0] != 11 {
        return Err(());
    }
    let len = read_uleb128(cur)?;
    let mut buf = vec![0u8; len];
    cur.read_exact(&mut buf).map_err(|_| ())?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn read_i32(cur: &mut Cursor<&[u8]>) -> Result<i32, ()> {
    let mut buf = [0u8; 4];
    cur.read_exact(&mut buf).map_err(|_| ())?;
    Ok(i32::from_le_bytes(buf))
}

fn parse_collection_db(path: &Path) -> Vec<(String, Vec<String>)> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let mut cur = Cursor::new(bytes.as_slice());
    if read_i32(&mut cur).is_err() {
        return Vec::new();
    }
    let Ok(count) = read_i32(&mut cur) else {
        return Vec::new();
    };
    if count < 0 || count > 100_000 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Ok(name) = read_osu_string(&mut cur) else {
            break;
        };
        let Ok(n_hashes) = read_i32(&mut cur) else {
            break;
        };
        if n_hashes < 0 || n_hashes > 1_000_000 {
            break;
        }
        let mut hashes = Vec::with_capacity(n_hashes as usize);
        for _ in 0..n_hashes {
            if let Ok(h) = read_osu_string(&mut cur) {
                hashes.push(h.to_lowercase());
            } else {
                break;
            }
        }
        out.push((name, hashes));
    }
    out
}

fn parse_osu_file(
    path: &Path,
    base_dir: &Path,
    source: &str,
    added: u64,
    need_md5: bool,
) -> Option<(Track, Option<String>)> {
    let bytes = fs::read(path).ok()?;
    let content = String::from_utf8_lossy(&bytes);

    let mut artist = None;
    let mut title = None;
    let mut mapper = None;
    let mut audio_file = None;
    let mut set_id = None;
    let mut map_id = None;
    let mut cover_file = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            match key {
                "AudioFilename" => audio_file = Some(val.trim_matches('"').to_string()),
                "Title" => title = Some(val.to_string()),
                "Artist" => artist = Some(val.to_string()),
                "Creator" => mapper = Some(val.to_string()),
                "BeatmapSetID" => set_id = val.parse::<i64>().ok().filter(|&n| n > 0),
                "BeatmapID" => map_id = val.parse::<i64>().ok().filter(|&n| n > 0),
                _ => {}
            }
        } else if cover_file.is_none()
            && (trimmed.starts_with("0,0,\"") || trimmed.starts_with("Background,0,\""))
        {
            if let Some(start) = trimmed.find('"') {
                if let Some(end) = trimmed[start + 1..].find('"') {
                    cover_file = Some(trimmed[start + 1..start + 1 + end].to_string());
                }
            }
        }
    }

    let audio_rel = audio_file?;
    if audio_rel.is_empty() || audio_rel.contains("..") || audio_rel.contains(':') {
        return None;
    }
    let audio_path = base_dir.join(&audio_rel);
    if !audio_path.is_file() {
        return None;
    }

    let cover = cover_file.and_then(|rel| {
        if rel.is_empty() || rel.contains("..") || rel.contains(':') {
            return None;
        }
        let p = base_dir.join(rel);
        if p.is_file() {
            Some(p.to_string_lossy().into_owned())
        } else {
            None
        }
    });

    let hash = if need_md5 {
        Some(format!("{:x}", md5::compute(&bytes)))
    } else {
        None
    };

    let track = Track {
        audio: audio_path.to_string_lossy().into_owned(),
        cover,
        set_id,
        map_id,
        artist: artist.unwrap_or_else(|| "Unknown Artist".into()),
        title: title.unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Untitled".into())
        }),
        mapper: mapper.unwrap_or_default(),
        source: source.to_string(),
        added,
        map: Some(path.to_string_lossy().into_owned()),
    };

    Some((track, hash))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LazerOutput {
    pub tracks: Vec<Track>,
    pub collections: Vec<OsuCollection>,
}

fn scan_lazer(root: &Path) -> Result<LazerOutput, String> {
    use std::process::Command;
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    let script = include_str!("../lazer-scan.cjs");
    let temp_script = std::env::temp_dir().join("omtrl-lazer-scan.cjs");
    fs::write(&temp_script, script).map_err(|e| e.to_string())?;

    let mut realm_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            realm_candidates.push(dir.join("realm"));
            realm_candidates.push(dir.join("node_modules").join("realm"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        realm_candidates.push(PathBuf::from(&home).join("node_modules/realm"));
        realm_candidates.push(PathBuf::from(&home).join(".local/lib/node_modules/realm"));
    }
    let realm_path = realm_candidates
        .iter()
        .find(|p| p.exists())
        .ok_or_else(|| "LAZER_REALM_MISSING".to_string())?;

    let mut cmd = Command::new("node");
    cmd.arg(&temp_script)
        .arg(root.to_string_lossy().as_ref())
        .arg(realm_path);
    #[cfg(target_os = "linux")]
    cmd.env_remove("LD_LIBRARY_PATH");
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let output = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "LAZER_NODE_MISSING".to_string()
        } else {
            e.to_string()
        }
    })?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let mut parsed: LazerOutput =
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    {
        for t in &mut parsed.tracks {
            t.audio = ensure_lazer_ext(&t.audio, "mp3");
            if let Some(ref c) = t.cover {
                t.cover = Some(ensure_lazer_ext(c, "jpg"));
            }
        }
    }
    Ok(parsed)
}

#[cfg(target_os = "linux")]
fn ensure_lazer_ext(src: &str, default_ext: &str) -> String {
    use std::io::Read;
    let src_path = Path::new(src);
    if src_path.extension().is_some() || !src_path.is_file() {
        return src.to_string();
    }
    let mut buf = [0u8; 12];
    let n = fs::File::open(src_path)
        .and_then(|mut f| f.read(&mut buf))
        .unwrap_or(0);
    let b = &buf[..n];
    let ext = if b.starts_with(b"ID3") || (b.len() >= 2 && b[0] == 0xFF && (b[1] & 0xE0) == 0xE0) {
        "mp3"
    } else if b.starts_with(b"OggS") {
        "ogg"
    } else if b.starts_with(b"fLaC") {
        "flac"
    } else if b.starts_with(b"RIFF") && b.len() >= 12 && &b[8..12] == b"WEBP" {
        "webp"
    } else if b.starts_with(b"RIFF") {
        "wav"
    } else if b.starts_with(b"\x89PNG") {
        "png"
    } else if b.starts_with(b"\xFF\xD8\xFF") {
        "jpg"
    } else {
        default_ext
    };
    let cache_dir = std::env::temp_dir().join("omtrl-lazer-cache");
    let _ = fs::create_dir_all(&cache_dir);
    let name = src_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let dst = cache_dir.join(format!("{}.{}", name, ext));
    if !dst.exists() {
        let _ = std::os::unix::fs::symlink(src_path, &dst);
    }
    if dst.exists() {
        dst.to_string_lossy().into_owned()
    } else {
        src.to_string()
    }
}

pub fn scan_all(roots: &[String], downloads_dir: Option<&Path>) -> LibraryResult {
    let mut warnings = Vec::new();
    let mut all_tracks: Vec<Track> = Vec::new();
    let mut seen_audio: HashSet<String> = HashSet::new();
    let mut collections: Vec<OsuCollection> = Vec::new();

    let mut scan_roots: Vec<(PathBuf, String)> = roots
        .iter()
        .map(|r| (PathBuf::from(r), "stable".to_string()))
        .collect();

    let has_downloads = downloads_dir.map(|d| d.exists()).unwrap_or(false);
    if let Some(dl) = downloads_dir {
        if dl.exists() {
            let dl_str = dl.to_string_lossy().to_string();
            if !roots.iter().any(|r| r.eq_ignore_ascii_case(&dl_str)) {
                scan_roots.push((dl.to_path_buf(), "o!mtrl".to_string()));
            }
        }
    }

    for (root_path, source_label) in &scan_roots {
        if !root_path.exists() {
            warnings.push(format!("Folder not found: {}", root_path.display()));
            continue;
        }

        if root_path.join("client.realm").is_file() {
            match scan_lazer(root_path) {
                Ok(res) => {
                    for t in res.tracks {
                        if seen_audio.insert(t.audio.to_lowercase()) {
                            all_tracks.push(t);
                        }
                    }
                    collections.extend(res.collections);
                }
                Err(e) => warnings.push(format!("lazer scan error: {}", e)),
            }
            continue;
        }

        let songs_dir = if root_path.join("Songs").is_dir() {
            root_path.join("Songs")
        } else {
            root_path.clone()
        };

        let col_file = if root_path
            .file_name()
            .map(|n| n.to_string_lossy().eq_ignore_ascii_case("songs"))
            .unwrap_or(false)
        {
            root_path
                .parent()
                .map(|p| p.join("collection.db"))
                .unwrap_or_else(|| root_path.join("collection.db"))
        } else {
            root_path.join("collection.db")
        };

        let raw_cols = if col_file.is_file() {
            parse_collection_db(&col_file)
        } else {
            Vec::new()
        };
        let need_md5 = !raw_cols.is_empty();

        let Ok(entries) = fs::read_dir(&songs_dir) else {
            continue;
        };
        let dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();

        let scanned: Vec<(Track, Option<String>)> = dirs
            .par_iter()
            .flat_map(|dir| {
                let mut local_results = Vec::new();
                let added = fs::metadata(dir)
                    .and_then(|m| m.created().or_else(|_| m.modified()))
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);

                if let Ok(files) = fs::read_dir(dir) {
                    for f in files.filter_map(|x| x.ok()) {
                        let p = f.path();
                        if p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("osu"))
                            .unwrap_or(false)
                        {
                            if let Some(parsed) =
                                parse_osu_file(&p, dir, source_label, added, need_md5)
                            {
                                local_results.push(parsed);
                            }
                        }
                    }
                }
                local_results
            })
            .collect();

        let mut hash_to_audio: HashMap<String, String> = HashMap::new();
        for (track, hash) in scanned {
            if let Some(h) = hash {
                hash_to_audio.entry(h).or_insert_with(|| track.audio.clone());
            }
            let audio_key = track.audio.to_lowercase();
            if seen_audio.insert(audio_key) {
                all_tracks.push(track);
            }
        }

        for (name, hashes) in raw_cols {
            let mut songs = Vec::new();
            let mut seen_col = HashSet::new();
            let mut missing = 0;
            for h in &hashes {
                if let Some(audio) = hash_to_audio.get(h) {
                    if seen_col.insert(audio.clone()) {
                        songs.push(audio.clone());
                    }
                } else {
                    missing += 1;
                }
            }
            collections.push(OsuCollection {
                id: format!("stable:{}:{}", col_file.display(), name),
                name,
                source: "stable".into(),
                count: hashes.len(),
                missing,
                songs,
            });
        }
    }

    all_tracks.sort_by(|a, b| b.added.cmp(&a.added));

    LibraryResult {
        tracks: all_tracks,
        collections,
        warnings,
        roots: roots.to_vec(),
        has_downloads,
    }
}
