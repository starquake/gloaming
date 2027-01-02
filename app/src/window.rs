//! The main window: the gallery, with the editor pushed on top of it when a
//! wallpaper is made or changed. The window owns what both share: the
//! actions of the gallery's menus, the remembered state, and the
//! development aids.

use crate::cache::Cache;
use crate::config::{self, Time};
use crate::dev::{self, Dev};
use crate::editor::{self, Editor, Origin};
use crate::gallery::{self, Gallery};
use crate::presets::{Preset, Store};
use crate::restart::{self, Event, Step};
use crate::saving;
use crate::service::Service;
use crate::state::State;
use crate::surprise;
use crate::updates::Updates;
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub(crate) struct Window {
    toplevel: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    /// "Gloaming was updated", with Restart, under the header bar of the
    /// gallery's tiles and of the editor's picture.
    banners: [adw::Banner; 2],
    nav: adw::NavigationView,
    gallery: Rc<Gallery>,
    editor: Rc<Editor>,
    service: Rc<Service>,
    updates: Rc<Updates>,
    dev: RefCell<Dev>,
    /// A scripted test waits for the wallpaper to be done, to report it.
    reporting: Cell<bool>,
}

/// Build the window and show it.
pub(crate) fn open(app: &adw::Application, service: Rc<Service>, updates: Rc<Updates>) {
    let cache = Arc::new(Cache::new());
    // The thumbnails saved for presets that are gone, or by another version.
    gloaming_scenes::thumbs::tidy_in_background();
    app.connect_shutdown(glib::clone!(
        #[strong]
        cache,
        move |_| cache.clear()
    ));
    let toasts = adw::ToastOverlay::new();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Gloaming")
        .default_width(1280)
        .default_height(860)
        .width_request(360)
        .height_request(360)
        .content(&toasts)
        .build();
    let gallery = gallery::build(&service, &cache);
    let editor = editor::build(&window, &toasts, &service, &cache);
    // Narrower windows: first the gallery's categories, then the editor's
    // settings, then the gallery's pane slide over the content; very
    // narrow, the editor's view buttons move to the bottom. The last
    // breakpoint that matches applies, so each has all of its setters.
    for (width, level) in [(960.0, 0), (800.0, 1), (720.0, 2), (560.0, 3)] {
        let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            width,
            adw::LengthUnit::Sp,
        ));
        gallery.collapse_categories_on(&breakpoint);
        if level >= 1 {
            editor.collapse_on(&breakpoint);
        }
        if level >= 2 {
            breakpoint.add_setter(&gallery.split, "collapsed", Some(&true.to_value()));
        }
        if level >= 3 {
            editor.narrow_on(&breakpoint);
        }
        window.add_breakpoint(breakpoint);
    }
    let banners = [(); 2].map(|()| {
        adw::Banner::builder()
            .title("Gloaming was updated")
            .button_label("Restart")
            .action_name("win.restart")
            .build()
    });
    gallery.add_top_bar(&banners[0]);
    editor.add_top_bar(&banners[1]);
    let nav = adw::NavigationView::new();
    nav.add(&gallery.page);
    toasts.set_child(Some(&nav));

    let this = Rc::new(Window {
        toplevel: window,
        toasts,
        banners,
        nav,
        gallery,
        editor,
        service,
        updates,
        dev: RefCell::new(Dev::from_env()),
        reporting: Cell::new(false),
    });
    this.connect();
    this.update_banner();
    this.restore();
    this.apply_dev_state();
    this.toplevel.present();
    // The window's state lives as long as the application: the window is
    // only hidden when Gloaming keeps running without it.
    app.connect_shutdown(move |_| {
        let _ = &this;
    });
}

impl Window {
    fn connect(self: &Rc<Self>) {
        let this = self;
        let weak = Rc::downgrade(this);
        this.editor.connect_saved(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.gallery.rebuild();
            }
        }));
        let weak = Rc::downgrade(this);
        this.editor.connect_done(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.nav.pop_to_tag("gallery");
            }
        }));
        this.nav.connect_popped(glib::clone!(
            #[weak]
            this,
            move |_, page| {
                if page.tag().as_deref() == Some("editor") {
                    this.editor.leave();
                    this.gallery.resume();
                }
            }
        ));
        this.service.connect_changed(Rc::new(glib::clone!(
            #[weak]
            this,
            move || this.report_when_done()
        )));
        this.updates.connect_changed(Rc::new(glib::clone!(
            #[weak]
            this,
            move || this.update_banner()
        )));

        this.toplevel.connect_close_request(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |window| {
                // Changes in the editor that are not saved: ask first, and
                // close again once they are discarded.
                if this.editor.is_dirty() {
                    let window = window.clone();
                    this.editor.confirm_discard(glib::clone!(
                        #[weak]
                        this,
                        move || {
                            this.nav.pop_to_tag("gallery");
                            window.close();
                        }
                    ));
                    return glib::Propagation::Stop;
                }
                this.remember();
                // Updated meanwhile: the new version takes over in the
                // background, or the next start is the new version.
                this.updates.check();
                let now = this.updates.situation(false);
                match restart::step(Event::WindowClosed, now) {
                    Step::Restart { window: false } => {
                        this.updates.restart(false);
                        window.set_visible(false);
                        return glib::Propagation::Stop;
                    }
                    Step::Quit => return glib::Propagation::Proceed,
                    _ => (),
                }
                if this.service.keeps_running() {
                    // Gloaming makes the wallpaper: stay, without a window,
                    // for when the screens, the hour or the day change.
                    window.set_visible(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));
        // Quitting (Ctrl+Q, or GNOME's Background Apps button) closes no
        // window, so the settings are written down here as well.
        if let Some(app) = this.toplevel.application() {
            app.connect_shutdown(glib::clone!(
                #[weak]
                this,
                move |_| this.remember()
            ));
        }

        let action = |name: &str, f: fn(&Rc<Window>)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak]
                this,
                move |_, _| f(&this)
            ));
            this.toplevel.add_action(&action);
        };
        action("surprise-choices", |this| {
            surprise::present(&this.toplevel, &this.service);
        });
        action("about", |this| this.about());
        action("restart", Window::restart);
        // F9: the utility pane of the page on screen.
        action("toggle-pane", |this| {
            if this.nav.visible_page().and_then(|p| p.tag()).as_deref() == Some("editor") {
                this.editor.toggle_pane();
            } else {
                let split = &this.gallery.split;
                split.set_show_sidebar(!split.shows_sidebar());
            }
        });
        action("shortcuts", |this| this.shortcuts());
        // Ctrl+F: search the gallery.
        action("search", |this| {
            if this.nav.visible_page().and_then(|p| p.tag()).as_deref() == Some("gallery") {
                this.gallery.start_search();
            }
        });
        let with_key = |name: &str, f: fn(&Rc<Window>, &str)| {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
            action.connect_activate(glib::clone!(
                #[weak]
                this,
                move |_, parameter| {
                    if let Some(key) = parameter.and_then(|p| p.str()) {
                        f(&this, key);
                    }
                }
            ));
            this.toplevel.add_action(&action);
        };
        with_key("new", |this, generator| {
            this.edit(generator, None, Origin::New);
        });
        with_key("edit-tile", |this, key| this.edit_tile(key));
        with_key("duplicate-tile", Window::duplicate);
        with_key("delete-tile", Window::ask_delete);
    }

    // --- After an update -------------------------------------------------------------

    /// The banner is there while the new version can be started; its button
    /// is off while it starts.
    fn update_banner(&self) {
        for banner in &self.banners {
            banner.set_revealed(self.updates.pending());
        }
        if let Some(action) = self.toplevel.lookup_action("restart")
            && let Ok(action) = action.downcast::<gio::SimpleAction>()
        {
            action.set_enabled(self.updates.pending() && !self.updates.restarting());
        }
    }

    /// "Restart" on the banner: the new version opens its window and this
    /// one quits. Changes in the editor are discarded only when that is
    /// asked and answered.
    fn restart(self: &Rc<Self>) {
        let now = self.updates.situation(self.editor.is_dirty());
        let restart = glib::clone!(
            #[weak(rename_to = this)]
            self,
            move || {
                this.remember();
                this.updates.restart(true);
            }
        );
        match restart::step(Event::RestartClicked, now) {
            Step::AskFirst => self.editor.confirm_discard(restart),
            Step::Restart { window: true } => restart(),
            _ => (),
        }
    }

    /// Open the editor on top of the gallery.
    fn edit(&self, generator: &str, preset: Option<&Preset>, origin: Origin) {
        self.gallery.pause();
        self.editor.open(generator, preset, origin);
        if self.nav.visible_page().and_then(|p| p.tag()).as_deref() != Some("editor") {
            self.nav.push(&self.editor.page);
        }
    }

    /// "Edit" on a tile: one of your own is changed in place, a built-in
    /// one opens as a copy.
    fn edit_tile(&self, key: &str) {
        let Some(tile) = config::presets().into_iter().find(|p| p.key == key) else {
            return;
        };
        let preset = Preset {
            name: tile.name.clone(),
            seed: tile.scene.seed,
            settings: tile.scene.settings,
        };
        let origin = if tile.own {
            Origin::Own(tile.name)
        } else {
            Origin::Copy(tile.name)
        };
        self.edit(&tile.scene.generator, Some(&preset), origin);
    }

    /// "Duplicate" on a tile: one of your own with the same scene, under
    /// the next free name, shown in the gallery. It is not ticked.
    fn duplicate(self: &Rc<Self>, key: &str) {
        let Some(tile) = config::presets().into_iter().find(|p| p.key == key) else {
            return;
        };
        let generator = tile.scene.generator.clone();
        let mut store = Store::load();
        let name = saving::duplicate_name(
            &store.names(&generator),
            &tile.name,
            tile.own,
            &tile.scene.label(),
        );
        let preset = Preset {
            name: name.clone(),
            seed: tile.scene.seed,
            settings: tile.scene.settings,
        };
        if let Err(e) = store.add(&generator, preset) {
            self.toasts
                .add_toast(adw::Toast::new(&format!("Could not save the presets: {e}")));
            return;
        }
        self.gallery.rebuild();
        self.gallery
            .reveal(&config::preset_key(&generator, true, &name));
        self.toasts
            .add_toast(adw::Toast::new(&format!("Duplicated as “{name}”")));
    }

    fn ask_delete(self: &Rc<Self>, key: &str) {
        let Some((_, name)) = config::own_preset(key) else {
            return;
        };
        let dialog = adw::AlertDialog::builder()
            .heading(format!("Delete “{name}”?"))
            .body("It is removed from the gallery. A wallpaper made from it stays on the desktop until the next one.")
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", "_Cancel"), ("delete", "_Delete")]);
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        let key = key.to_owned();
        dialog.connect_response(
            Some("delete"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    if let Err(e) = this.service.delete_preset(&key) {
                        this.toasts.add_toast(adw::Toast::new(&format!(
                            "Could not save the presets: {e}"
                        )));
                    }
                    this.gallery.rebuild();
                    // Deleted from the editor's menu: back to the gallery.
                    this.nav.pop_to_tag("gallery");
                }
            ),
        );
        dialog.present(Some(&self.toplevel));
    }

    // --- Dialogs ---------------------------------------------------------------------

    fn about(&self) {
        let dialog = adw::AboutDialog::builder()
            .application_name("Gloaming")
            .application_icon(crate::APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .comments("Seeded wallpapers for wide desktops")
            .developer_name("Jan Visser")
            .license_type(gtk::License::Gpl30)
            .build();
        dialog.add_legal_section(
            "Colour Palettes",
            None,
            gtk::License::Custom,
            Some(&glib::markup_escape_text(gloaming_core::palettes::NOTICES)),
        );
        dialog.present(Some(&self.toplevel));
    }

    fn shortcuts(&self) {
        let dialog = adw::ShortcutsDialog::new();
        let general = adw::ShortcutsSection::new(None);
        general.add(adw::ShortcutsItem::new("Show or hide the side pane", "F9"));
        general.add(adw::ShortcutsItem::new("Quit", "<Control>q"));
        dialog.add(general);
        let gallery = adw::ShortcutsSection::new(Some("Gallery"));
        gallery.add(adw::ShortcutsItem::new("Search", "<Control>f"));
        dialog.add(gallery);
        let editor = adw::ShortcutsSection::new(Some("Editor"));
        for (title, accelerator) in [
            ("Export the picture", "<Control>s"),
            ("Random seed", "<Control>r"),
            ("Show variations", "<Control>g"),
            ("Actual size", "<Control>1"),
        ] {
            editor.add(adw::ShortcutsItem::new(title, accelerator));
        }
        dialog.add(editor);
        dialog.present(Some(&self.toplevel));
    }

    // --- Remembering the last settings --------------------------------------------------

    /// Set the window and the editor as they were when last closed.
    fn restore(&self) {
        let Some(state) = State::load() else {
            return;
        };
        self.editor.restore(&state);
        if state.window_width > 0 && state.window_height > 0 {
            self.toplevel
                .set_default_size(state.window_width, state.window_height);
        }
        if state.maximized {
            self.toplevel.maximize();
        }
    }

    /// Write the window and the editor down for the next start.
    fn remember(&self) {
        let mut state = State::load().unwrap_or_default();
        self.editor.remember(&mut state);
        let (window_width, window_height) = self.toplevel.default_size();
        state.window_width = window_width;
        state.window_height = window_height;
        state.maximized = self.toplevel.is_maximized();
        if let Err(e) = state.save() {
            eprintln!("gloaming: could not remember the settings: {e}");
        }
    }

    // --- Development aids --------------------------------------------------------------

    fn quit(&self) {
        if let Some(app) = self.toplevel.application() {
            app.quit();
        }
    }

    fn apply_dev_state(self: &Rc<Self>) {
        let tiles = self.dev.borrow().tiles.clone();
        if !tiles.is_empty() {
            // Scripted clicks set the wallpaper: never on the real desktop.
            if !dev::test_allowed() {
                eprintln!("GLOAMING_TILES needs GSETTINGS_BACKEND=memory or keyfile");
                self.quit();
                return;
            }
            for tile in tiles {
                match tile.strip_prefix('+') {
                    Some(key) => self.service.toggle(key),
                    None => self.service.show(&tile),
                }
            }
        }
        let (generator, preset, category) = {
            let dev = self.dev.borrow();
            (
                dev.generator.clone(),
                dev.preset.clone(),
                dev.category.clone(),
            )
        };
        if let Some(category) = category {
            self.gallery.select_category(Some(&category));
        }
        let settled = glib::clone!(
            #[weak(rename_to = this)]
            self,
            move || this.settled()
        );
        let Some(generator) = generator else {
            self.gallery.connect_settled(settled);
            return;
        };
        match preset {
            Some(name) => {
                let key = config::preset_key(&generator, false, &name);
                if config::presets().iter().any(|p| p.key == key) {
                    self.edit_tile(&key);
                } else {
                    eprintln!("GLOAMING_PRESET: no favourite called {name:?}");
                    self.edit(&generator, None, Origin::New);
                }
            }
            None => self.edit(&generator, None, Origin::New),
        }
        let (zoom, variations) = {
            let dev = self.dev.borrow();
            (dev.zoom, dev.variations)
        };
        self.editor.dev_view(zoom, variations);
        self.editor.connect_settled(settled);
    }

    /// Everything on screen is rendered: run the test, open the dialog or
    /// take the screenshot that was asked for, if any.
    fn settled(self: &Rc<Self>) {
        let test = self.dev.borrow_mut().test.take();
        if let Some(test) = test {
            // Scripted wallpaper tests must never reach the real desktop.
            if !dev::test_allowed() {
                eprintln!(
                    "GLOAMING_TEST needs GSETTINGS_BACKEND=memory or keyfile (or GLOAMING_LIVE=yes)"
                );
                self.quit();
                return;
            }
            let in_editor = self.dev.borrow().generator.is_some();
            match test.as_str() {
                "wallpaper" | "cycle" => {
                    if test == "cycle" {
                        self.service.set_time(Time::Cycle);
                    }
                    if in_editor {
                        self.editor.dev_use_as_wallpaper();
                    }
                    self.reporting.set(true);
                    self.report_when_done();
                }
                // The service runs by itself; the window is only open.
                "background" => (),
                other => eprintln!("GLOAMING_TEST: unknown test {other:?}"),
            }
            return;
        }
        // Once the window has its size, so a narrow one has its categories
        // collapsed and the search shows them.
        let search = self.dev.borrow_mut().search.take();
        if let Some(search) = search {
            self.gallery.dev_search(&search);
        }
        let dialog = self.dev.borrow_mut().dialog.take();
        if let Some(dialog) = &dialog {
            match dialog.as_str() {
                "surprise" => surprise::present(&self.toplevel, &self.service),
                "new" => self.gallery.popup_new(),
                "tile-menu" => self.gallery.dev_tile_menu(),
                "pane" => self.gallery.split.set_show_sidebar(true),
                "shortcuts" => self.shortcuts(),
                other => self.editor.dev_dialog(other),
            }
        }
        let Some(path) = self.dev.borrow_mut().screenshot.take() else {
            return;
        };
        if std::env::var("GLOAMING_SCROLL").as_deref() == Ok("end") {
            self.gallery.dev_scroll_to_end();
        }
        // Give the new picture (or the dialog) a moment to reach the screen.
        let wait = if dialog.is_some() { 1200 } else { 600 };
        let shoot = glib::clone!(
            #[weak(rename_to = this)]
            self,
            move || {
                glib::timeout_add_local_once(Duration::from_millis(wait), move || {
                    match dev::screenshot(this.toplevel.upcast_ref(), &path) {
                        Ok(()) => println!("screenshot: {}", path.display()),
                        Err(e) => eprintln!("screenshot: {e}"),
                    }
                    this.quit();
                });
            }
        );
        if self.dev.borrow().generator.is_some() {
            shoot();
        } else {
            // Scrolling and searching bring other tiles into view.
            self.gallery.connect_settled(shoot);
        }
    }

    /// After a scripted wallpaper test: once the service is done, print
    /// what the settings say, and quit.
    fn report_when_done(&self) {
        if !self.reporting.get() {
            return;
        }
        let status = self.service.status();
        let cfg = self.service.config();
        if status.rendering || cfg.shown.is_none() {
            if let Some(error) = status.error {
                eprintln!("could not set the wallpaper: {error}");
                self.reporting.set(false);
                self.quit();
            }
            return;
        }
        self.reporting.set(false);
        let app = self.toplevel.application();
        let service = self.service.clone();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let settings = gio::Settings::new("org.gnome.desktop.background");
            for key in ["picture-uri", "picture-uri-dark", "picture-options"] {
                println!("{key}: {}", settings.string(key));
            }
            let cfg = service.config();
            if let Some(shown) = &cfg.shown {
                println!("shown: {}", shown.status_line());
                println!("file: {} ({})", shown.file.display(), shown.file.exists());
            }
            println!("ticked: {:?}", cfg.favourites);
            println!("keeps running: {}", service.keeps_running());
            if let Some(app) = app {
                app.quit();
            }
        });
    }
}
