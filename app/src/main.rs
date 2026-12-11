//! Gloaming: seeded wallpapers for wide desktops, as a GTK4 + libadwaita
//! application.

mod cache;
mod config;
mod dev;
mod editor;
mod gallery;
mod generators;
mod presets;
mod preview;
mod render;
mod restart;
mod saving;
mod service;
mod size;
mod state;
mod surprise;
mod thumb;
mod updates;
mod wallpaper;
mod window;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use service::Service;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use updates::Updates;

pub(crate) const APP_ID: &str = "io.github.starquake.Gloaming";

const CSS: &str = "
.busy-pill { border-radius: 999px; padding: 6px 16px 6px 10px; }
.thumb { border-radius: 8px; }
.seed-tag { border-radius: 6px; padding: 2px 8px; margin: 6px; font-feature-settings: 'tnum'; }
.thumb-button { padding: 4px; border-radius: 12px; }
thumb { border-radius: 10px; background-color: #1d162b; }
thumb.showing { outline: 3px solid var(--accent-bg-color); outline-offset: 2px; }
flowboxchild.tile { padding: 6px; border-radius: 14px; }
thumb.new-tile { background: none; border: 2px dashed alpha(currentColor, 0.25); }
menubutton.new-tile-button > button, button.new-tile-button { padding: 0; border-radius: 10px; }
";

fn main() -> glib::ExitCode {
    gio::resources_register_include!("gloaming.gresource").expect("bundled resources");
    glib::set_application_name("Gloaming");
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .resource_base_path("/io/github/starquake/Gloaming")
        // After an update the new version is started with
        // `--gapplication-replace` and takes over from this one
        // (`updates.rs`).
        .flags(gio::ApplicationFlags::ALLOW_REPLACEMENT)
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
        app.set_accels_for_action("win.export", &["<Control>s"]);
        app.set_accels_for_action("win.toggle-pane", &["F9"]);
        app.set_accels_for_action("win.search", &["<Control>f"]);
        app.set_accels_for_action("win.random-seed", &["<Control>r"]);
        app.set_accels_for_action("win.variations", &["<Control>g"]);
        app.set_accels_for_action("win.zoom", &["<Control>1"]);
    });
    // `--background` (how the desktop starts Gloaming at login) opens no
    // window: the background service makes the wallpaper when the screens,
    // the hour or the day ask for a new one. When Gloaming does not make
    // the wallpaper there is nothing to wait for, and it quits at once.
    let background = std::env::args().any(|a| a == "--background");
    let args: Vec<String> = std::env::args().filter(|a| a != "--background").collect();
    let service: Rc<OnceCell<Rc<Service>>> = Rc::default();
    let updates: Rc<OnceCell<Rc<Updates>>> = Rc::default();
    let first = Cell::new(true);
    app.connect_activate(move |app| {
        let service = service.get_or_init(|| Service::new(app)).clone();
        let updates = updates.get_or_init(|| Updates::new(app, &service)).clone();
        if let Some(window) = app.windows().first() {
            window.present();
        } else if background && first.get() {
            if !service.keeps_running() {
                app.quit();
            }
        } else {
            window::open(app, service, updates.clone());
        }
        if first.replace(false) {
            updates.check();
        }
    });
    app.run_with_args(&args)
}
