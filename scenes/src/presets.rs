//! Presets: a name, a seed and one generator's settings. The built-in ones
//! come from the generator; your own are kept in
//! `~/.config/gloaming/presets.json`.

use crate::saving;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A saved scene of one generator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    /// What it is called in the gallery; unique per generator.
    pub name: String,
    /// The seed, which picks everything the settings leave open.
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
    crate::paths::config_dir().join("presets.json")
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

    /// The user's presets of the generator `id`, oldest first.
    pub fn for_generator(&self, id: &str) -> &[Preset] {
        self.presets.get(id).map_or(&[], Vec::as_slice)
    }

    /// Add a preset, replacing one of the same name.
    ///
    /// # Errors
    ///
    /// If `presets.json` cannot be written; the preset is added in memory.
    pub fn add(&mut self, id: &str, preset: Preset) -> std::io::Result<()> {
        let list = self.presets.entry(id.to_owned()).or_default();
        list.retain(|p| p.name != preset.name);
        list.push(preset);
        self.write()
    }

    /// Remove the preset `name` of the generator `id`, if there is one.
    ///
    /// # Errors
    ///
    /// If `presets.json` cannot be written; the preset is gone in memory.
    pub fn remove(&mut self, id: &str, name: &str) -> std::io::Result<()> {
        if let Some(list) = self.presets.get_mut(id) {
            list.retain(|p| p.name != name);
        }
        self.write()
    }

    /// `base`, or `base 2`, `base 3`… when one of this generator's presets
    /// already has that name.
    pub fn free_name(&self, id: &str, base: &str) -> String {
        saving::free_name(&self.names(id), base)
    }

    /// The names of this generator's presets.
    pub fn names(&self, id: &str) -> Vec<&str> {
        self.for_generator(id)
            .iter()
            .map(|p| p.name.as_str())
            .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_name_does_not_replace_another_preset() {
        let preset = |name: &str| Preset {
            name: name.into(),
            seed: 7,
            settings: serde_json::Value::Null,
        };
        let mut store = Store::default();
        store.presets.insert(
            "synth".into(),
            vec![preset("Synthwave City 7"), preset("Synthwave City 7 2")],
        );
        assert_eq!(
            store.free_name("synth", "Synthwave City 7"),
            "Synthwave City 7 3"
        );
        assert_eq!(
            store.free_name("synth", "Synthwave Road 13"),
            "Synthwave Road 13"
        );
        assert_eq!(
            store.free_name("neon", "Synthwave City 7"),
            "Synthwave City 7"
        );
    }
}
