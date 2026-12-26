//! "Storage" page: how much disk the app uses, and where.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug)]
pub struct LibDir {
    pub dir: String,
    pub exists: bool,
    pub files: u32,
    pub bytes: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct StorageInfo {
    pub data_dir: String,
    /// config.json and other small files in the data folder
    pub settings_bytes: u64,
    pub presets: u32,
    pub presets_bytes: u64,
    /// raw calibration recordings kept next to presets (for later rebuilds)
    pub recordings: u32,
    pub recordings_bytes: u64,
    /// WebView2 profile of the window (interface cache)
    pub webview_dir: String,
    pub webview_bytes: u64,
    pub library: Vec<LibDir>,
}

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    let mut total = 0;
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else { continue };
        if md.is_dir() {
            total += dir_size(&e.path());
        } else {
            total += md.len();
        }
    }
    total
}

fn midi_files(p: &Path, files: &mut u32, bytes: &mut u64, depth: u32) {
    if depth > 8 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(p) else { return };
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else { continue };
        let path = e.path();
        if md.is_dir() {
            midi_files(&path, files, bytes, depth + 1);
        } else if path.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi")) {
            *files += 1;
            *bytes += md.len();
        }
    }
}

pub fn info(data_dir: &Path, webview_dir: &Path, library: &[String]) -> StorageInfo {
    let profiles = data_dir.join("profiles");
    let (mut presets, mut presets_bytes, mut recordings, mut recordings_bytes) = (0, 0, 0, 0);
    if let Ok(rd) = std::fs::read_dir(&profiles) {
        for e in rd.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if path.is_dir() && name.ends_with("_rec") {
                recordings += 1;
                recordings_bytes += dir_size(&path);
            } else if name.ends_with(".mqtp") {
                presets += 1;
                presets_bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            } else if path.is_file() {
                presets_bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    let settings_bytes = dir_size(data_dir).saturating_sub(presets_bytes + recordings_bytes);
    let library = library
        .iter()
        .map(|d| {
            let p = PathBuf::from(d);
            let (mut files, mut bytes) = (0, 0);
            midi_files(&p, &mut files, &mut bytes, 0);
            LibDir { dir: d.clone(), exists: p.is_dir(), files, bytes }
        })
        .collect();
    StorageInfo {
        data_dir: data_dir.to_string_lossy().to_string(),
        settings_bytes,
        presets,
        presets_bytes,
        recordings,
        recordings_bytes,
        webview_dir: webview_dir.to_string_lossy().to_string(),
        webview_bytes: dir_size(webview_dir),
        library,
    }
}

/// Delete the raw calibration recordings of every preset (the presets themselves stay).
pub fn delete_recordings(data_dir: &Path) -> std::io::Result<()> {
    let profiles = data_dir.join("profiles");
    for e in std::fs::read_dir(&profiles)?.flatten() {
        let path = e.path();
        if path.is_dir() && e.file_name().to_string_lossy().ends_with("_rec") {
            std::fs::remove_dir_all(&path)?;
        }
    }
    Ok(())
}

pub fn open_in_explorer(p: &Path) -> Result<(), String> {
    if !p.exists() {
        return Err("папка не найдена".into());
    }
    std::process::Command::new("explorer").arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

const ALLOWED_URL_PREFIX: &str = "https://github.com/kkkeyOne/Micro-Piano";

/// Open an official project URL in the user's default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with(ALLOWED_URL_PREFIX) {
        return Err("disallowed url".into());
    }
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("explorer");
        c.arg(url);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}
