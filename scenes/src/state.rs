//! What the window looked like when it was closed, so it opens the same
//! way next time. Kept in `~/.config/gloaming/state.json`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What `state.json` holds. Sizes of the window are in its own (logical)
/// pixels, sizes of pictures in device pixels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Id of the generator that was selected.
    pub generator: String,
    /// The seed in the editor.
    pub seed: i64,
    /// The size, by name (`screens`, `7680x2160`, `custom`), and the custom
    /// size. `size` is the list position older versions wrote.
    pub size: u32,
    /// See `size`.
    pub size_name: String,
    /// See `size`.
    pub custom_width: u32,
    /// See `size`.
    pub custom_height: u32,
    /// The lines where screens meet, over the preview.
    pub show_dividers: bool,
    /// Each generator's settings, by id.
    pub settings: BTreeMap<String, serde_json::Value>,
    /// Width of the window.
    pub window_width: i32,
    /// Height of the window.
    pub window_height: i32,
    /// Whether the window was maximized (its size is then the one before).
    pub maximized: bool,
    /// Folder of the last saved picture.
    pub folder: Option<PathBuf>,
}

fn path() -> PathBuf {
    crate::paths::config_dir().join("state.json")
}

impl State {
    /// The saved state; `None` on the first run or when it cannot be read.
    pub fn load() -> Option<State> {
        let data = std::fs::read(path()).ok()?;
        serde_json::from_slice(&data).ok()
    }

    /// Write `state.json`.
    ///
    /// # Errors
    ///
    /// If the folder or the file cannot be written.
    pub fn save(&self) -> std::io::Result<()> {
        let path = path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}
