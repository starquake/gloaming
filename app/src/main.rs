//! Gloaming: seeded wallpapers for wide desktops, as a GTK4 + libadwaita
//! application.

mod cache;
mod dev;
mod generators;
mod presets;
mod preview;
mod render;
mod size;
mod state;
mod wallpaper;
mod window;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use wallpaper::Desktop;

pub const APP_ID: &str = "io.github.starquake.Gloaming";

const CSS: &str = "
.busy-pill { border-radius: 999px; padding: 6px 16px 6px 10px; }
.thumb { border-radius: 8px; }
.seed-tag { border-radius: 6px; padding: 2px 8px; margin: 6px; font-feature-settings: 'tnum'; }
.thumb-button { padding: 4px; border-radius: 12px; }
";

fn main() -> glib::ExitCode {
    gio::resources_register_include!("gloaming.gresource").expect("bundled resources");
    glib::set_application_name("Gloaming");
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .resource_base_path("/io/github/starquake/Gloaming")
        .build();
    if std::env::var_os("GLOAMING_SCREENSHOT").is_some()
        || std::env::var_os("GLOAMING_TEST").is_some()
    {
        // A scripted capture must not land in a window that is already open.
        app.set_flags(gio::ApplicationFlags::NON_UNIQUE);
    }
    app.connect_startup(|app| {
        gtk::Window::set_default_icon_name(APP_ID);
        let provider = gtk::CssProvider::new();
        provider.load_from_string(CSS);
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let quit = gio::ActionEntry::builder("quit")
            .activate(|app: &adw::Application, _, _| app.quit())
            .build();
        app.add_action_entries([quit]);
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        app.set_accels_for_action("win.save", &["<Control>s"]);
        app.set_accels_for_action("win.random-seed", &["<Control>r"]);
        app.set_accels_for_action("win.variations", &["<Control>g"]);
        app.set_accels_for_action("win.zoom", &["<Control>1"]);
    });
    // `--background` (how the desktop starts Gloaming at login) opens no
    // window: the application only keeps a wallpaper right for the screens,
    // and quits at once if the wallpaper is not one of its own.
    let background = std::env::args().any(|a| a == "--background");
    let args: Vec<String> = std::env::args().filter(|a| a != "--background").collect();
    let desktop: Rc<OnceCell<Rc<Desktop>>> = Rc::default();
    let first = Cell::new(true);
    app.connect_activate(move |app| {
        let desktop = desktop.get_or_init(|| Desktop::new(app)).clone();
        if let Some(window) = app.windows().first() {
            window.present();
        } else if background && first.get() {
            if !desktop.is_keeping() {
                app.quit();
            }
        } else {
            window::open(app, desktop);
        }
        first.set(false);
    });
    app.run_with_args(&args)
}
