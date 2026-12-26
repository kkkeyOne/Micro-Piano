//! MIDI library: recursive folder scan with quick stats per song.

use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

use super::file::load_song;

#[derive(Serialize, Clone, Debug)]
pub struct LibEntry {
    pub name: String,
    pub path: String,
    /// Folder label, e.g. "songs/classical".
    pub folder: String,
    pub duration: f64,
    pub notes: usize,
    /// Notes per second (rough difficulty).
    pub nps: f32,
    /// Distinct pitches span in semitones.
    pub span: u8,
    pub ok: bool,
}

fn walk(root: &Path, dir: &Path, depth: u32, out: &mut Vec<(PathBuf, PathBuf)>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut items: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            walk(root, &p, depth + 1, out);
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let ext = ext.to_ascii_lowercase();
            if ext == "mid" || ext == "midi" {
                out.push((root.to_path_buf(), p));
            }
        }
    }
}

/// Label of the group for favourite files that live outside the library folders.
pub const OTHER_FOLDER: &str = "Другие файлы";

/// Internal folder marker for built-in demo songs shipped with the app.
pub const DEMO_FOLDER: &str = "__demo__";

/// Cheap fingerprint of the library folders (file names, sizes, dates): changes when a
/// MIDI file is added, removed, renamed or rewritten. No file is parsed.
pub fn signature(dirs: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut files = Vec::new();
    for d in dirs {
        let p = Path::new(d);
        if p.is_dir() {
            walk(p, p, 0, &mut files);
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    dirs.hash(&mut h);
    for (_, f) in &files {
        f.hash(&mut h);
        if let Ok(md) = std::fs::metadata(f) {
            md.len().hash(&mut h);
            if let Ok(t) = md.modified() {
                t.hash(&mut h);
            }
        }
    }
    h.finish()
}

/// Scan the library folders, plus `extra` single files (favourites opened from elsewhere).
pub fn scan(dirs: &[String], extra: &[String]) -> Vec<LibEntry> {
    scan_with_demo(dirs, extra, None)
}

/// Scan the library folders, optional built-in `demo_dir`, and `extra` single files.
pub fn scan_with_demo(dirs: &[String], extra: &[String], demo_dir: Option<&Path>) -> Vec<LibEntry> {
    let mut files: Vec<(Option<PathBuf>, PathBuf, bool)> = Vec::new();
    for d in dirs {
        let p = Path::new(d);
        if p.is_dir() {
            let mut found = Vec::new();
            walk(p, p, 0, &mut found);
            for (r, f) in found {
                files.push((Some(r), f, false));
            }
        }
    }
    files.dedup_by(|a, b| a.1 == b.1);
    if let Some(demo) = demo_dir {
        if demo.is_dir() {
            let mut found = Vec::new();
            walk(demo, demo, 0, &mut found);
            for (_, f) in found {
                if !files.iter().any(|(_, existing, _)| existing == &f) {
                    files.push((None, f, true));
                }
            }
        }
    }
    for x in extra {
        let p = PathBuf::from(x);
        if p.is_file() && !files.iter().any(|(_, f, _)| f == &p) {
            files.push((None, p, false));
        }
    }
    let mut out: Vec<LibEntry> = files
        .par_iter()
        .map(|(root, p, is_demo)| {
            let folder = if *is_demo {
                DEMO_FOLDER.to_string()
            } else if let Some(root) = root {
                let root_name = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let rel_parent = p.parent().and_then(|pp| pp.strip_prefix(root).ok()).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                if rel_parent.is_empty() { root_name } else { format!("{root_name}/{rel_parent}") }
            } else {
                OTHER_FOLDER.to_string()
            };
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            match load_song(p) {
                Ok(song) => {
                    let (mut lo, mut hi) = (127u8, 0u8);
                    for n in &song.notes {
                        lo = lo.min(n.n);
                        hi = hi.max(n.n);
                    }
                    let dur = song.duration.max(0.1);
                    LibEntry {
                        name,
                        path: p.to_string_lossy().to_string(),
                        folder,
                        duration: song.duration,
                        notes: song.notes.len(),
                        nps: (song.notes.len() as f64 / dur) as f32,
                        span: hi.saturating_sub(lo),
                        ok: !song.notes.is_empty(),
                    }
                }
                Err(_) => LibEntry { name, path: p.to_string_lossy().to_string(), folder, duration: 0.0, notes: 0, nps: 0.0, span: 0, ok: false },
            }
        })
        .collect();
    out.sort_by(|a, b| {
        let rank = |f: &str| if f == DEMO_FOLDER { 1u8 } else { 0u8 };
        rank(&a.folder)
            .cmp(&rank(&b.folder))
            .then(a.folder.to_lowercase().cmp(&b.folder.to_lowercase()))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_follows_files_and_extra_files_are_listed() {
        let dir = std::env::temp_dir().join(format!("mp_libtest_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let dirs = vec![dir.to_string_lossy().to_string()];
        std::fs::write(dir.join("a.mid"), b"MThd").unwrap();
        let s1 = signature(&dirs);
        assert_eq!(s1, signature(&dirs), "stable while nothing changes");
        std::fs::write(dir.join("readme.txt"), b"x").unwrap();
        assert_eq!(s1, signature(&dirs), "non-MIDI files don't count");
        std::fs::write(dir.join("sub").join("new song.mid"), b"MThd").unwrap();
        let s2 = signature(&dirs);
        assert_ne!(s1, s2, "a dropped-in file changes it");
        std::fs::rename(dir.join("sub").join("new song.mid"), dir.join("sub").join("renamed.MID")).unwrap();
        let s3 = signature(&dirs);
        assert_ne!(s2, s3, "a rename changes it");
        std::fs::remove_file(dir.join("sub").join("renamed.MID")).unwrap();
        assert_eq!(s1, signature(&dirs), "removing it restores the original");

        // a favourite outside the folders is listed under OTHER_FOLDER, once
        let outside = std::env::temp_dir().join(format!("mp_outside_{}.mid", std::process::id()));
        std::fs::write(&outside, b"MThd").unwrap();
        let extra = vec![outside.to_string_lossy().to_string(), dir.join("a.mid").to_string_lossy().to_string()];
        let list = scan(&dirs, &extra);
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(list.iter().filter(|e| e.folder == OTHER_FOLDER).count(), 1);
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_demo_songs_parse_with_two_hands() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("demo");
        let list = scan_with_demo(&[], &[], Some(&demo));
        assert!(list.len() >= 2, "expected demo songs in {demo:?}, got {list:?}");
        for entry in &list {
            assert_eq!(entry.folder, DEMO_FOLDER);
            assert!(entry.ok, "demo failed to parse: {}", entry.name);
            let song = load_song(Path::new(&entry.path)).unwrap();
            assert!(song.notes.iter().any(|n| n.hand == 0), "no RH in {}", entry.name);
            assert!(song.notes.iter().any(|n| n.hand == 1), "no LH in {}", entry.name);
        }
    }
}
