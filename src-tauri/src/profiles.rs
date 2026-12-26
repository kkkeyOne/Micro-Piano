//! "My instruments": saved calibration presets.

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::dsp::Templates;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Unix seconds.
    pub created: u64,
    /// Microphone used for the calibration.
    pub mic: String,
    pub lo: u8,
    pub hi: u8,
    /// Keys actually recorded (the rest of the range was derived from neighbours).
    pub recorded: usize,
    pub quick: bool,
    pub a4: f32,
}

pub struct ProfileStore {
    dir: PathBuf,
    pub list: Vec<Profile>,
}

impl ProfileStore {
    pub fn open(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let list = std::fs::read_to_string(dir.join("index.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        ProfileStore { dir: dir.to_path_buf(), list }
    }

    fn save_index(&self) {
        if let Ok(s) = serde_json::to_string_pretty(&self.list) {
            let _ = std::fs::write(self.dir.join("index.json"), s);
        }
    }

    fn templates_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.mqtp"))
    }

    pub fn add(&mut self, p: Profile, t: &Templates) -> Result<()> {
        t.save(&self.templates_path(&p.id))?;
        self.list.retain(|x| x.id != p.id);
        self.list.push(p);
        self.save_index();
        Ok(())
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<()> {
        let p = self.list.iter_mut().find(|p| p.id == id).ok_or_else(|| anyhow!("not found"))?;
        p.name = name.trim().chars().take(60).collect();
        self.save_index();
        Ok(())
    }

    pub fn delete(&mut self, id: &str) {
        self.list.retain(|p| p.id != id);
        let _ = std::fs::remove_file(self.templates_path(id));
        let _ = std::fs::remove_dir_all(self.recordings_dir(id));
        self.save_index();
    }

    /// Folder with the raw calibration audio of a preset (`noise.wav`, `<midi>.wav`).
    pub fn recordings_dir(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}_rec"))
    }

    pub fn save_recordings(&self, id: &str, sr: u32, noise: &[f32], keys: &[(u8, Vec<f32>)]) -> Result<()> {
        let d = self.recordings_dir(id);
        std::fs::create_dir_all(&d)?;
        crate::audio::wav::write(&d.join("noise.wav"), noise, sr)?;
        for (k, a) in keys {
            crate::audio::wav::write(&d.join(format!("{k}.wav")), a, sr)?;
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.list.iter().find(|p| p.id == id)
    }

    pub fn load_templates(&self, id: &str) -> Result<Templates> {
        Templates::load(&self.templates_path(id))
    }

    pub fn new_id() -> String {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        format!("p{t:x}")
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
