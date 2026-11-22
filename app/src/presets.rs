//! Presets: a name, a seed and one generator's settings. The built-in ones
//! come from the generator; your own are kept in
//! `~/.config/gloaming/presets.json`.

use gtk::glib;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub seed: i64,
    /// The generator's own settings, as it wrote them.
    pub settings: serde_json::Value,
}

/// The user's presets, per generator id.
#[derive(Debug, Default)]
pub struct Store {
    presets: BTreeMap<String, Vec<Preset>>,
}

fn path() -> PathBuf {
    glib::user_config_dir()
        .join("gloaming")
        .join("presets.json")
}

impl Store {
    /// Read the saved presets; a missing or unreadable file gives none.
    pub fn load() -> Store {
        let presets = std::fs::read(path())
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Store { presets }
    }

    pub fn for_generator(&self, id: &str) -> &[Preset] {
        self.presets.get(id).map_or(&[], Vec::as_slice)
    }

    /// Add a preset, replacing one of the same name.
    pub fn add(&mut self, id: &str, preset: Preset) -> std::io::Result<()> {
        let list = self.presets.entry(id.to_owned()).or_default();
        list.retain(|p| p.name != preset.name);
        list.push(preset);
        self.write()
    }

    pub fn remove(&mut self, id: &str, name: &str) -> std::io::Result<()> {
        if let Some(list) = self.presets.get_mut(id) {
            list.retain(|p| p.name != name);
        }
        self.write()
    }

    fn write(&self) -> std::io::Result<()> {
        let path = path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let data = serde_json::to_vec_pretty(&self.presets)?;
        std::fs::write(path, data)
    }
}
