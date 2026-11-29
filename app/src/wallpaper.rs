//! Setting the desktop wallpaper, and keeping it right for the screens.
//!
//! Two routes (see `docs/permissions.md`, choice B with A as the fallback):
//!
//! - **Settings.** When GNOME's settings can be written from here, Gloaming
//!   writes `picture-uri`, `picture-uri-dark` and `picture-options` in
//!   `org.gnome.desktop.background`, and nothing else. Two screens get the
//!   whole picture spanned over both; one screen, or three and more, get its
//!   right half. [`Desktop`] keeps that right while a Gloaming wallpaper is
//!   set: it watches the screens and the setting, and keeps the application
//!   running without a window to do so.
//! - **Portal.** Otherwise the XDG wallpaper portal gets the right half (the
//!   portal cannot span, so the whole picture would be cut in the middle).
//!   Nothing needs switching then.
//!
//! The pictures live in the application's own data folder, which GNOME Shell
//! can read also when Gloaming is a Flatpak.

use adw::prelude::*;
use ashpd::WindowIdentifier;
use ashpd::desktop::wallpaper::{SetOn, WallpaperRequest};
use gloaming_core::{cycle, screens};
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const SCHEMA: &str = "org.gnome.desktop.background";
const RIGHT_PICTURE: &str = "-right.png";
/// Docking changes the screens several times in a row; wait for it to end.
const SETTLE: Duration = Duration::from_secs(1);
/// The longest status line the Background portal accepts.
const STATUS_MAX: usize = 96;

/// Where day cycles are built: one folder per cycle.
pub fn cycles_dir() -> PathBuf {
    glib::user_data_dir().join("gloaming").join("cycles")
}

/// Where the current still wallpaper is kept (whole and right half), in a
/// folder of its own per picture: GNOME remembers pictures by file name, so
/// a new picture needs a new path to show up.
pub fn pictures_dir() -> PathBuf {
    glib::user_data_dir().join("gloaming").join("wallpaper")
}

/// The right half that belongs to a still wallpaper.
pub fn right_picture(whole: &Path) -> PathBuf {
    let text = whole.to_string_lossy();
    PathBuf::from(format!(
        "{}{RIGHT_PICTURE}",
        text.strip_suffix(".png").unwrap_or(&text)
    ))
}

/// Whether this process runs inside a Flatpak sandbox.
pub fn sandboxed() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// GNOME's background settings, if writing them reaches the desktop.
///
/// Outside a sandbox they always do. Inside one, GSettings silently falls
/// back to a key file of its own unless the dconf permission is there, so
/// only the dconf backend counts.
fn desktop_settings() -> Option<gio::Settings> {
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

/// How many screens show a picture: mirrored screens share a position and
/// count once.
pub fn screen_count() -> usize {
    if let Some(count) = crate::dev::fake_screens() {
        return count;
    }
    let Some(display) = gdk::Display::default() else {
        return 1;
    };
    let mut seen = Vec::new();
    for monitor in display.monitors().iter::<gdk::Monitor>().flatten() {
        let g = monitor.geometry();
        let place = (g.x(), g.y(), g.width(), g.height());
        if !seen.contains(&place) {
            seen.push(place);
        }
    }
    seen.len().max(1)
}

/// The URI a wallpaper should have with this many screens, or `None` when it
/// is not one of Gloaming's. Day cycles follow `screens::wanted`; a still
/// picture in [`pictures_dir`] follows the same rule with its `-right.png`.
fn wanted(uri: &str, count: usize) -> Option<String> {
    if let Some(uri) = screens::wanted(uri, count, |p| p.exists()) {
        return Some(uri);
    }
    let path = screens::path_from_uri(uri)?;
    if !path.starts_with(pictures_dir()) {
        return None;
    }
    let text = path.to_str()?;
    let whole = match text.strip_suffix(RIGHT_PICTURE) {
        Some(stem) => PathBuf::from(format!("{stem}.png")),
        None => path.clone(),
    };
    let right = PathBuf::from(format!(
        "{}{RIGHT_PICTURE}",
        whole.to_str()?.strip_suffix(".png")?
    ));
    let pick = if count == 2 { &whole } else { &right };
    Some(if pick.exists() {
        cycle::file_uri(pick)
    } else {
        uri.to_owned()
    })
}

/// A short line for GNOME's Background Apps list, from a wallpaper's file:
/// "Day cycle: Synthwave City 7".
fn status_line(uri: &str) -> String {
    let path = screens::path_from_uri(uri).unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = stem.strip_suffix("-right").unwrap_or(&stem);
    let kind = if path.extension().is_some_and(|e| e == "xml") {
        "Day cycle"
    } else {
        "Wallpaper"
    };
    let name: Vec<String> = stem
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect();
    let line = format!("{kind}: {}", name.join(" "));
    line.chars().take(STATUS_MAX).collect()
}

/// The desktop's wallpaper as Gloaming sees it. One per application.
pub struct Desktop {
    app: adw::Application,
    /// `None`: the portal route.
    settings: Option<gio::Settings>,
    /// Keeps the application alive without a window while one of our
    /// wallpapers is set.
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
    settle: RefCell<Option<glib::SourceId>>,
    /// The status last given to the Background portal.
    status: RefCell<String>,
    asked_background: Cell<bool>,
}

impl Desktop {
    pub fn new(app: &adw::Application) -> Rc<Desktop> {
        let desktop = Rc::new(Desktop {
            app: app.clone(),
            settings: desktop_settings(),
            hold: RefCell::default(),
            settle: RefCell::default(),
            status: RefCell::default(),
            asked_background: Cell::new(false),
        });
        if let Some(settings) = &desktop.settings {
            // The setting changes when someone picks another wallpaper; the
            // screens when one is plugged in or out.
            settings.connect_changed(
                Some("picture-uri"),
                glib::clone!(
                    #[weak]
                    desktop,
                    move |_, _| desktop.sync_soon()
                ),
            );
            if let Some(display) = gdk::Display::default() {
                display.monitors().connect_items_changed(glib::clone!(
                    #[weak]
                    desktop,
                    move |_, _, _, _| desktop.sync_soon()
                ));
            }
            desktop.sync();
        }
        desktop
    }

    /// Whether a Gloaming wallpaper is set and being kept right, so the
    /// application should stay when its window closes.
    pub fn is_keeping(&self) -> bool {
        self.hold.borrow().is_some()
    }

    /// Make `whole` (a slideshow XML or a picture, with its right-half
    /// version next to it) the wallpaper, through the settings. Returns
    /// false on the portal route, where the caller uses [`set_through_portal`].
    pub fn set(&self, whole: &Path) -> bool {
        let Some(settings) = &self.settings else {
            return false;
        };
        let uri = cycle::file_uri(whole);
        let count = screen_count();
        let uri = wanted(&uri, count).unwrap_or(uri);
        write(settings, &uri, count);
        self.sync();
        true
    }

    fn sync_soon(self: &Rc<Self>) {
        if let Some(timer) = self.settle.take() {
            timer.remove();
        }
        let timer = glib::timeout_add_local_once(
            SETTLE,
            glib::clone!(
                #[weak(rename_to = desktop)]
                self,
                move || {
                    desktop.settle.take();
                    desktop.sync();
                }
            ),
        );
        self.settle.replace(Some(timer));
    }

    /// Look at the wallpaper and the screens, and put right what is not.
    fn sync(&self) {
        let Some(settings) = &self.settings else {
            return;
        };
        let current = settings.string("picture-uri");
        let count = screen_count();
        match wanted(&current, count) {
            Some(uri) => {
                write(settings, &uri, count);
                if self.hold.borrow().is_none() {
                    self.hold.replace(Some(self.app.hold()));
                }
                self.tell_background(&status_line(&uri));
            }
            None => {
                // Someone chose another wallpaper: nothing left to keep.
                let was_keeping = self.hold.take().is_some();
                let windowless = !self.app.windows().iter().any(|w| w.is_visible());
                if was_keeping && windowless {
                    self.app.quit();
                }
            }
        }
    }

    /// Ask to keep running without a window and to start at login, and show
    /// what we are doing in GNOME's Background Apps list. The Background
    /// portal only serves sandboxed applications; outside a sandbox the
    /// application simply keeps running until it is quit.
    fn tell_background(&self, status: &str) {
        if !sandboxed() || *self.status.borrow() == status {
            return;
        }
        self.status.replace(status.to_owned());
        let ask = !self.asked_background.replace(true);
        let status = status.to_owned();
        glib::spawn_future_local(async move {
            use ashpd::desktop::background::{Background, BackgroundProxy, SetStatusOptions};
            if ask {
                let request = Background::request()
                    .reason("Keep the wallpaper right when screens are connected or removed")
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
}

/// Write the three keys, only where they differ (each write wakes GNOME).
fn write(settings: &gio::Settings, uri: &str, count: usize) {
    for (key, value) in [
        ("picture-uri", uri),
        ("picture-uri-dark", uri),
        ("picture-options", screens::placement(count)),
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
pub async fn set_through_portal(
    window: &impl IsA<gtk::Native>,
    path: &Path,
) -> Result<bool, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let identifier = WindowIdentifier::from_native(window).await;
    let request = WallpaperRequest::default()
        .identifier(identifier)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines() {
        assert_eq!(
            status_line("file:///d/cycles/synthwave-city-7/synthwave-city-7-right.xml"),
            "Day cycle: Synthwave City 7"
        );
        assert_eq!(
            status_line("file:///d/wallpaper/a1b2c3/neon-12.png"),
            "Wallpaper: Neon 12"
        );
        assert!(
            status_line(&format!("file:///d/{}.xml", "x".repeat(200)))
                .chars()
                .count()
                <= 96
        );
    }

    #[test]
    fn foreign_wallpapers_are_not_ours() {
        assert_eq!(
            wanted("file:///usr/share/backgrounds/gnome/blobs-l.svg", 2),
            None
        );
        assert_eq!(wanted("file:///usr/share/backgrounds/x.png", 1), None);
    }
}
