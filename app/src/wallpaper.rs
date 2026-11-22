//! Setting the desktop wallpaper.
//!
//! For now this is the XDG wallpaper portal: one picture, shown the way the
//! desktop decides (GNOME zooms it on every screen). It works inside a
//! Flatpak without extra permissions, and GNOME asks for confirmation.
//!
//! **Phase 8 goes here** (BRIEF.md section 10), next to [`set_static`]:
//!
//! - spanning one picture over two screens (`picture-options` = `spanned`),
//!   and the right half when only one screen is connected;
//! - day cycles: rendering the frames, the timed-slideshow XML and its
//!   registration in `gnome-background-properties`;
//! - following screen changes while the app runs in the background.
//!
//! Those need the host's settings and files, so they come with a permission
//! proposal first. Nothing of that is built yet.

use ashpd::WindowIdentifier;
use ashpd::desktop::wallpaper::{SetOn, WallpaperRequest};
use gtk::glib;
use gtk::prelude::*;
use std::path::{Path, PathBuf};

/// Where the picture for the portal is written. The portal makes its own
/// copy, so one file is enough.
pub fn file() -> PathBuf {
    glib::user_cache_dir()
        .join("gloaming")
        .join("wallpaper.png")
}

/// Ask the desktop to use the picture in `path` as the wallpaper.
/// `Ok(false)` means the user said no in the desktop's dialog.
pub async fn set_static(window: &impl IsA<gtk::Native>, path: &Path) -> Result<bool, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let identifier = WindowIdentifier::from_native(window).await;
    let request = WallpaperRequest::default()
        .identifier(identifier)
        .set_on(SetOn::Background)
        .show_preview(true)
        .build_file(&file)
        .await
        .map_err(|e| e.to_string())?;
    match request.response() {
        Ok(()) => Ok(true),
        Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}
