use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

pub fn import_osz_bytes(bytes: &[u8], dest_root: &Path, folder_name: &str) -> Result<PathBuf, String> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader).map_err(|e| e.to_string())?;
    let target_dir = dest_root.join(folder_name);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = target_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }
    Ok(target_dir)
}

pub fn import_osz_file(src: &Path, dest_root: &Path) -> Result<String, String> {
    let bytes = fs::read(src).map_err(|e| e.to_string())?;
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported-map")
        .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    let dir = import_osz_bytes(&bytes, dest_root, &stem)?;
    Ok(dir.to_string_lossy().into_owned())
}

pub fn owc_catalogue() -> Result<Value, String> {
    let raw = include_str!("owc.json");
    let data: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let packs = data.get("packs").and_then(|v| v.as_object());
    let rows = data
        .get("rows")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Invalid owc.json".to_string())?;

    let enriched: Vec<Value> = rows
        .iter()
        .map(|row| {
            let mut obj = row.clone();
            if let Some(map) = obj.as_object_mut() {
                let year = map.get("year").and_then(|v| v.as_i64()).unwrap_or(0);
                let stage = map.get("stage").and_then(|v| v.as_str()).unwrap_or("");
                let key = format!("{} {}", year, stage);
                let downloadable = packs.map(|p| p.contains_key(&key)).unwrap_or(false);
                map.insert("downloadable".into(), Value::Bool(downloadable));
            }
            obj
        })
        .collect();

    Ok(Value::Array(enriched))
}
