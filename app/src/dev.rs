//! Development aids, switched on with environment variables. They let a
//! script open the app in a known state and capture the window without a
//! screen-grab permission:
//!
//! - `GLOAMING_GENERATOR=neon`: start with that generator (by id)
//! - `GLOAMING_PRESET="City 7"`: start with that preset
//! - `GLOAMING_SIZE=1`: start with that entry of the size list (0 is the
//!   connected screens, 1 is 7680 × 2160)
//! - `GLOAMING_ZOOM=1`: start at actual size
//! - `GLOAMING_VARIATIONS=1`: start in the variations grid
//! - `GLOAMING_TEST=wallpaper` or `cycle`: once the picture is rendered, set
//!   it as the wallpaper (or build an hourly day cycle and set that), print
//!   the wallpaper settings and quit. Only with `GSETTINGS_BACKEND=memory`,
//!   so the real desktop is never touched.
//! - `GLOAMING_SCREENSHOT=/path/shot.png`: once the pictures are rendered,
//!   write the window's contents to that file and quit

use gtk::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Dev {
    pub generator: Option<String>,
    pub preset: Option<String>,
    pub size: Option<u32>,
    pub zoom: bool,
    pub variations: bool,
    pub screenshot: Option<PathBuf>,
    pub test: Option<String>,
    /// Set while a test is running: report the settings when it is done.
    pub report: bool,
}

impl Dev {
    pub fn from_env() -> Dev {
        Dev {
            generator: std::env::var("GLOAMING_GENERATOR").ok(),
            preset: std::env::var("GLOAMING_PRESET").ok(),
            size: std::env::var("GLOAMING_SIZE")
                .ok()
                .and_then(|v| v.parse().ok()),
            zoom: std::env::var_os("GLOAMING_ZOOM").is_some(),
            variations: std::env::var_os("GLOAMING_VARIATIONS").is_some(),
            screenshot: std::env::var_os("GLOAMING_SCREENSHOT").map(PathBuf::from),
            test: std::env::var("GLOAMING_TEST").ok(),
            report: false,
        }
    }
}

/// Write what the window shows to a PNG file.
pub fn screenshot(window: &gtk::Window, path: &Path) -> Result<(), String> {
    // A window hidden behind others gets no frames, so a pending layout
    // would leave nothing to capture; lay it out now.
    window.allocate(window.width(), window.height(), -1, None);
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let scale = f64::from(window.scale_factor());
    let snapshot = gtk::Snapshot::new();
    snapshot.scale(scale as f32, scale as f32);
    paintable.snapshot(
        &snapshot,
        f64::from(window.width()),
        f64::from(window.height()),
    );
    let node = snapshot.to_node().ok_or_else(|| {
        format!(
            "the window is empty (mapped: {}, size: {}x{})",
            window.is_mapped(),
            window.width(),
            window.height()
        )
    })?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let texture = renderer.render_texture(&node, None);
    texture.save_to_png(path).map_err(|e| e.to_string())
}
