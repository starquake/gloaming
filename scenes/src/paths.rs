//! Where Gloaming keeps its files: the platform's own places.
//!
//! On Linux these are the XDG folders (`~/.config/gloaming`, …), as GLib
//! gives them; on macOS `~/Library/Application Support/Gloaming` and
//! `~/Library/Caches/Gloaming`.

use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// An XDG folder: the variable when it names an absolute path, else the
/// default under the home folder.
#[cfg(not(target_os = "macos"))]
fn xdg(variable: &str, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(default))
        .join("gloaming")
}

/// Settings: `background.json`, `presets.json`, `state.json`.
pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    return home().join("Library/Application Support/Gloaming");
    #[cfg(not(target_os = "macos"))]
    xdg("XDG_CONFIG_HOME", ".config")
}

/// Files Gloaming makes and keeps: the wallpaper's pictures and day cycles.
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    return home().join("Library/Application Support/Gloaming");
    #[cfg(not(target_os = "macos"))]
    xdg("XDG_DATA_HOME", ".local/share")
}

/// Files that can be made again.
pub fn cache_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    return home().join("Library/Caches/Gloaming");
    #[cfg(not(target_os = "macos"))]
    xdg("XDG_CACHE_HOME", ".cache")
}
