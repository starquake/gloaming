//! Development aids, switched on with environment variables. They let a
//! script open the app in a known state and capture the window without a
//! screen-grab permission:
//!
//! - `GLOAMING_GENERATOR=neon`: start with that generator (by id), or with
//!   the Background page (`background`)
//! - `GLOAMING_PRESET="City 7"`: start with that preset
//! - `GLOAMING_SIZE=7680x2160`: start with that size (`screens`, `custom`,
//!   or a size from the list)
//! - `GLOAMING_ZOOM=1`: start at actual size
//! - `GLOAMING_VARIATIONS=1`: start in the variations grid
//! - `GLOAMING_TEST=wallpaper` or `cycle`: once the picture is rendered, make
//!   it the wallpaper (or a pre-rendered day cycle of it), print what was
//!   set and quit. Only with `GSETTINGS_BACKEND=memory`, so the real desktop
//!   is never touched (`keyfile` also counts: a file of GLib's own).
//! - `GLOAMING_TEST=background`: believe the stored settings that Gloaming
//!   makes the wallpaper (the in-memory settings start at GNOME's default),
//!   for trying the background service with `--background`
//! - `GLOAMING_LIVE=yes`: let `GLOAMING_TEST` write the real settings
//! - `GLOAMING_SCREENS=3840x2160+3840x2160`: pretend these screens are
//!   connected, side by side (read again at every check, from the file it
//!   names if it is a path)
//! - `GLOAMING_NOW=2026-12-07T19:59:00`: pretend it is that moment (also
//!   read again every time, also from a file)
//! - `GLOAMING_TICK=1`: seconds between the background service's checks
//! - `GLOAMING_LOG=1`: the background service says on stderr what it does
//! - `GLOAMING_ROUTE=portal`: use the wallpaper portal even when the
//!   settings are reachable
//! - `GLOAMING_SCREENSHOT=/path/shot.png`: once the pictures are rendered,
//!   write the window's contents to that file and quit

use gtk::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Dev {
    pub generator: Option<String>,
    pub preset: Option<String>,
    pub size: Option<String>,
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
            size: std::env::var("GLOAMING_SIZE").ok(),
            zoom: std::env::var_os("GLOAMING_ZOOM").is_some(),
            variations: std::env::var_os("GLOAMING_VARIATIONS").is_some(),
            screenshot: std::env::var_os("GLOAMING_SCREENSHOT").map(PathBuf::from),
            test: std::env::var("GLOAMING_TEST").ok(),
            report: false,
        }
    }
}

/// The value of a variable, or the contents of the file it names (so a
/// running application can be told that something changed).
fn value_or_file(name: &str) -> Option<String> {
    let value = std::env::var(name).ok()?;
    Some(std::fs::read_to_string(&value).unwrap_or(value))
}

/// `GLOAMING_SCREENS`.
pub fn fake_screens() -> Option<crate::size::Screens> {
    crate::size::side_by_side(&value_or_file("GLOAMING_SCREENS")?)
}

/// The moment it is: the clock, or `GLOAMING_NOW`.
pub fn now() -> gtk::glib::DateTime {
    use gtk::glib::{DateTime, TimeZone};
    value_or_file("GLOAMING_NOW")
        .and_then(|text| DateTime::from_iso8601(text.trim(), Some(&TimeZone::local())).ok())
        .or_else(|| DateTime::now_local().ok())
        .expect("the time")
}

/// `GLOAMING_TICK`.
pub fn tick() -> Option<u32> {
    std::env::var("GLOAMING_TICK")
        .ok()?
        .parse()
        .ok()
        .filter(|&s| s > 0)
}

/// `GLOAMING_LOG`: say what the background service does.
pub fn log(text: &str) {
    if std::env::var_os("GLOAMING_LOG").is_some() {
        eprintln!("gloaming: {text}");
    }
}

/// `GLOAMING_TEST=background`.
pub fn trust_config() -> bool {
    std::env::var("GLOAMING_TEST").as_deref() == Ok("background") && test_allowed()
}

/// `GLOAMING_ROUTE=portal`.
pub fn forced_portal() -> bool {
    std::env::var("GLOAMING_ROUTE").as_deref() == Ok("portal")
}

/// Whether a scripted wallpaper test may run: against the in-memory
/// settings, or on the real desktop when that was asked for in so many words.
pub fn test_allowed() -> bool {
    // Neither is where GNOME keeps its settings: one is forgotten when the
    // process ends, the other is a file of GLib's own that a second process
    // can change, to stand in for someone choosing another wallpaper.
    matches!(
        std::env::var("GSETTINGS_BACKEND").as_deref(),
        Ok("memory" | "keyfile")
    ) || std::env::var("GLOAMING_LIVE").as_deref() == Ok("yes")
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
