//! What the window looked like when it was closed, so it opens the same
//! way next time. Kept in `~/.config/gloaming/state.json`.

use gtk::glib;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Id of the generator that was selected.
    pub generator: String,
    pub seed: i64,
    /// The size, by name (`screens`, `7680x2160`, `custom`), and the custom
    /// size. `size` is the list position older versions wrote.
    pub size: u32,
    pub size_name: String,
    pub custom_width: u32,
    pub custom_height: u32,
    pub show_dividers: bool,
    /// Each generator's settings, by id.
    pub settings: BTreeMap<String, serde_json::Value>,
    pub window_width: i32,
    pub window_height: i32,
    pub maximized: bool,
    /// Folder of the last saved picture.
    pub folder: Option<PathBuf>,
}

fn path() -> PathBuf {
    glib::user_config_dir().join("gloaming").join("state.json")
}

impl State {
    /// The saved state; `None` on the first run or when it cannot be read.
    pub fn load() -> Option<State> {
        let data = std::fs::read(path()).ok()?;
        serde_json::from_slice(&data).ok()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}
