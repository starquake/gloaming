//! Development aids, switched on with environment variables. They let a
//! script open the app in a known state and capture the window without a
//! screen-grab permission:
//!
//! - `GLOAMING_GENERATOR=neon`: start in the editor with that generator (by
//!   id) instead of the gallery
//! - `GLOAMING_PRESET="City 7"`: with it, edit that built-in favourite
//! - `GLOAMING_ZOOM=1`: start the editor at actual size
//! - `GLOAMING_VARIATIONS=1`: start the editor in the variations grid
//! - `GLOAMING_TILES="synth/builtin/City 7;+synth/builtin/Road 13;+random"`:
//!   click these tiles of the gallery at the start, or tick them (`+`), in
//!   this order. Only with the settings below, as it sets the wallpaper.
//! - `GLOAMING_TEST=wallpaper` or `cycle`: once the pictures are rendered,
//!   "Use as Wallpaper" in the editor (or keep what `GLOAMING_TILES` did in
//!   the gallery), with Day Cycle chosen for `cycle`; print what was set
//!   when it is done, and quit. Only with `GSETTINGS_BACKEND=memory`, so the
//!   real desktop is never touched (`keyfile` also counts: a file of GLib's
//!   own).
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
//! - `GLOAMING_UPDATED_FILE=/path/updated`: watch this file instead of
//!   Flatpak's `/app/.updated`, also outside a Flatpak. Once it is there,
//!   Gloaming counts as updated and restarts as after `flatpak update`
//!   (the program itself, started again); the file is deleted first, as the
//!   new instance's sandbox would not have it
//! - `GLOAMING_CATEGORY=planet`: show that generator's tiles (by id) in
//!   the gallery instead of all
//! - `GLOAMING_SEARCH=drive`: search the gallery for that text (the search
//!   bar open with it, the tiles found shown)
//! - `GLOAMING_DIALOG=surprise`: once the pictures are rendered, open a
//!   dialog: `surprise` (the Surprise Me choices), `shortcuts`, `new` (the
//!   New Wallpaper tile's menu), `tile-menu` (the right-click menu of the
//!   first of your own tiles shown, else of the first preset) or `pane`
//!   (the gallery's pane, also when it overlaps the tiles), or in the
//!   editor `export`, `cycle`, `save` or `delete`
//! - `GLOAMING_SCROLL=end`: before the screenshot, scroll the gallery's
//!   tiles to their end
//! - `GLOAMING_SCREENSHOT=/path/shot.png`: once the pictures are rendered
//!   (and the dialog is open), write the window's contents to that file and
//!   quit

use gtk::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub(crate) struct Dev {
    pub(crate) generator: Option<String>,
    pub(crate) preset: Option<String>,
    pub(crate) zoom: bool,
    pub(crate) variations: bool,
    pub(crate) tiles: Vec<String>,
    pub(crate) category: Option<String>,
    pub(crate) search: Option<String>,
    pub(crate) dialog: Option<String>,
    pub(crate) screenshot: Option<PathBuf>,
    pub(crate) test: Option<String>,
}

impl Dev {
    pub(crate) fn from_env() -> Dev {
        Dev {
            generator: std::env::var("GLOAMING_GENERATOR").ok(),
            preset: std::env::var("GLOAMING_PRESET").ok(),
            zoom: std::env::var_os("GLOAMING_ZOOM").is_some(),
            variations: std::env::var_os("GLOAMING_VARIATIONS").is_some(),
            tiles: std::env::var("GLOAMING_TILES").map_or_default(|v| {
                v.split(';')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(String::from)
                    .collect()
            }),
            category: std::env::var("GLOAMING_CATEGORY").ok(),
            search: std::env::var("GLOAMING_SEARCH").ok(),
            dialog: std::env::var("GLOAMING_DIALOG").ok(),
            screenshot: std::env::var_os("GLOAMING_SCREENSHOT").map(PathBuf::from),
            test: std::env::var("GLOAMING_TEST").ok(),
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
pub(crate) fn fake_screens() -> Option<crate::size::Screens> {
    crate::size::side_by_side(&value_or_file("GLOAMING_SCREENS")?)
}

/// The moment it is: the clock, or `GLOAMING_NOW`.
pub(crate) fn now() -> gtk::glib::DateTime {
    use gtk::glib::{DateTime, TimeZone};
    value_or_file("GLOAMING_NOW")
        .and_then(|text| DateTime::from_iso8601(text.trim(), Some(&TimeZone::local())).ok())
        .or_else(|| DateTime::now_local().ok())
        .expect("the time")
}

/// `GLOAMING_TICK`.
pub(crate) fn tick() -> Option<u32> {
    std::env::var("GLOAMING_TICK")
        .ok()?
        .parse()
        .ok()
        .filter(|&s| s > 0)
}

/// `GLOAMING_LOG`: say what the background service does.
pub(crate) fn log(text: &str) {
    if std::env::var_os("GLOAMING_LOG").is_some() {
        eprintln!("gloaming: {text}");
    }
}

/// `GLOAMING_TEST=background`.
pub(crate) fn trust_config() -> bool {
    std::env::var("GLOAMING_TEST").as_deref() == Ok("background") && test_allowed()
}

/// `GLOAMING_ROUTE=portal`.
pub(crate) fn forced_portal() -> bool {
    std::env::var("GLOAMING_ROUTE").as_deref() == Ok("portal")
}

/// `GLOAMING_UPDATED_FILE`.
pub(crate) fn updated_file() -> Option<PathBuf> {
    std::env::var_os("GLOAMING_UPDATED_FILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Whether a scripted wallpaper test may run: against the in-memory
/// settings, or on the real desktop when that was asked for in so many words.
pub(crate) fn test_allowed() -> bool {
    // Neither is where GNOME keeps its settings: one is forgotten when the
    // process ends, the other is a file of GLib's own that a second process
    // can change, to stand in for someone choosing another wallpaper.
    matches!(
        std::env::var("GSETTINGS_BACKEND").as_deref(),
        Ok("memory" | "keyfile")
    ) || std::env::var("GLOAMING_LIVE").as_deref() == Ok("yes")
}

/// Write what the window shows to a PNG file.
pub(crate) fn screenshot(window: &gtk::Window, path: &Path) -> Result<(), String> {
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
