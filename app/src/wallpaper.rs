//! The two ways a wallpaper reaches the desktop (see `docs/permissions.md`,
//! choice B with A as the fallback). The background service decides what to
//! render and when; this module only hands a finished file over.
//!
//! - **Settings.** When GNOME's settings can be written from here, Gloaming
//!   writes `picture-uri`, `picture-uri-dark` and `picture-options` in
//!   `org.gnome.desktop.background`, and nothing else. The picture is made
//!   for the bounding box of all screens and set `spanned`.
//! - **Portal.** Otherwise the XDG wallpaper portal gets the file. GNOME then
//!   shows the same picture on every screen, so it is made for the largest.
//!
//! The files live in the application's own data folder, which GNOME Shell
//! can read also when Gloaming is a Flatpak.

use ashpd::desktop::wallpaper::{SetOn, WallpaperRequest};
use gtk::prelude::*;
use gtk::{gio, glib};
use std::path::{Path, PathBuf};

const SCHEMA: &str = "org.gnome.desktop.background";
/// One picture over all screens.
const PLACEMENT: &str = "spanned";

fn data_dir() -> PathBuf {
    glib::user_data_dir().join("gloaming").join("background")
}

/// Where pre-rendered day cycles are kept: one folder per cycle.
pub(crate) fn cycles_dir() -> PathBuf {
    data_dir().join("cycles")
}

/// Where the current still wallpaper is kept. GNOME remembers pictures by
/// file name, so every render gets a new name.
pub(crate) fn pictures_dir() -> PathBuf {
    data_dir().join("pictures")
}

/// Where the black picture is kept (see [`black_picture`]).
pub(crate) fn black_path() -> PathBuf {
    data_dir().join("black.png")
}

/// A small black picture. It is shown while a wallpaper for a new screen
/// size is rendered, so the old one is not stretched over the new screens in
/// the meantime. A picture and not a colour, so that Gloaming still writes
/// nothing but the three wallpaper keys.
pub(crate) fn black_picture() -> std::io::Result<PathBuf> {
    let path = black_path();
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let black = gloaming_core::pil::new("RGB", 16, 16, (0, 0, 0, 255));
        gloaming_core::save::save(&black, &path)?;
    }
    Ok(path)
}

/// Whether this process runs inside a Flatpak sandbox.
pub(crate) fn sandboxed() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// GNOME's background settings, if writing them reaches the desktop.
///
/// Outside a sandbox they always do. Inside one, GSettings silently falls
/// back to a key file of its own unless the dconf permission is there, so
/// only the dconf backend counts.
pub(crate) fn desktop_settings() -> Option<gio::Settings> {
    if crate::dev::forced_portal() {
        return None;
    }
    gio::SettingsSchemaSource::default()?.lookup(SCHEMA, true)?;
    if sandboxed() {
        let backend = gio::SettingsBackend::default();
        if backend.type_().name() != "DConfSettingsBackend" {
            return None;
        }
    }
    Some(gio::Settings::new(SCHEMA))
}

/// The wallpaper the settings name now.
pub(crate) fn current_uri(settings: &gio::Settings) -> String {
    settings.string("picture-uri").into()
}

/// Write the three keys, only where they differ (each write wakes GNOME).
pub(crate) fn write(settings: &gio::Settings, uri: &str) {
    for (key, value) in [
        ("picture-uri", uri),
        ("picture-uri-dark", uri),
        ("picture-options", PLACEMENT),
    ] {
        if settings.string(key) != value
            && let Err(e) = settings.set_string(key, value)
        {
            eprintln!("gloaming: could not set {key}: {e}");
        }
    }
}

/// Ask the desktop, through the wallpaper portal, to use the file at `path`
/// (a picture, or a slideshow XML) as the wallpaper. GNOME asks the user
/// once whether Gloaming may set backgrounds. `Ok(false)` means they said no.
pub(crate) async fn set_through_portal(path: &Path) -> Result<bool, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let request = WallpaperRequest::default()
        .set_on(SetOn::Background)
        .show_preview(false)
        .build_file(&file)
        .await
        .map_err(|e| e.to_string())?;
    match request.response() {
        Ok(()) => Ok(true),
        Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

/// Ask to keep running without a window and to start at login (`ask`, once
/// per run), and show `status` in GNOME's Background Apps list. The
/// Background portal only serves sandboxed applications; outside a sandbox
/// the application simply keeps running until it is quit.
pub(crate) fn tell_background(status: &str, ask: bool) {
    /// The longest status line the Background portal accepts.
    const STATUS_MAX: usize = 96;
    if !sandboxed() {
        return;
    }
    let status: String = status.chars().take(STATUS_MAX).collect();
    glib::spawn_future_local(async move {
        use ashpd::desktop::background::{Background, BackgroundProxy, SetStatusOptions};
        if ask {
            let request = Background::request()
                .reason("Render the wallpaper for the connected screens and the time of day")
                .auto_start(true)
                .dbus_activatable(false)
                .command(["gloaming-app", "--background"])
                .send()
                .await
                .and_then(|request| request.response());
            if let Err(e) = request {
                eprintln!("gloaming: could not ask to run in the background: {e}");
            }
        }
        let result = match BackgroundProxy::new().await {
            Ok(proxy) => {
                proxy
                    .set_status(SetStatusOptions::default().set_message(&status))
                    .await
            }
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            eprintln!("gloaming: could not set the background status: {e}");
        }
    });
}
