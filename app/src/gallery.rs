//! The gallery, where the window opens: a tile for every wallpaper
//! (Surprise Me, the built-in favourites, your own, and one to make a new
//! one), and beside it a utility pane with what is on the desktop now and
//! how the wallpaper follows the clock and the days.
//!
//! A click on a tile makes it the wallpaper; the tick boxes say which tiles
//! take turns. Everything here only reads and changes the background
//! service's settings; the service does the rest.

use crate::cache::Cache;
use crate::config::{self, Config, RANDOM, Scene, Time};
use crate::generators;
use crate::render::{self, Deliver, Event, Pool, Task};
use crate::service::{Service, Status};
use crate::size;
use crate::thumb::{self, Thumb};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The size the thumbnails are made for when the screens are not known.
const FALLBACK_SIZE: (u32, u32) = (3840, 2160);

const TIMES: [(Time, &str); 3] = [
    (Time::Fixed, "Fixed"),
    (Time::Live, "Live"),
    (Time::Cycle, "Day Cycle"),
];

/// One wallpaper in the grid.
struct Tile {
    key: String,
    /// What its thumbnail shows. For Surprise Me, the scene it made last
    /// while that is on the desktop; until then an icon.
    scene: RefCell<Option<Scene>>,
    thumb: Thumb,
    spinner: adw::Spinner,
    icon: Option<gtk::Image>,
    caption: gtk::Label,
    check: gtk::CheckButton,
    toggled: glib::SignalHandlerId,
    /// The picture the thumbnail shows, by its cache key.
    rendered: RefCell<Option<String>>,
}

pub struct Gallery {
    pub page: adw::NavigationPage,
    /// The tiles, with the pane beside them.
    pub split: adw::OverlaySplitView,
    service: Rc<Service>,
    /// Set while the controls are filled in from the settings, so that
    /// does not count as the user changing them.
    filling: Cell<bool>,

    now: adw::ActionRow,
    next: gtk::Button,
    stop: gtk::Button,
    resume: gtk::Button,
    build: adw::ActionRow,
    bar: gtk::ProgressBar,

    flow: gtk::FlowBox,
    /// The tiles' scrolled window.
    grid_scroll: gtk::ScrolledWindow,
    tiles: RefCell<Vec<Tile>>,

    /// The "New Wallpaper" tile's menu button.
    new_tile: gtk::MenuButton,
    time: Vec<(Time, adw::ActionRow, gtk::CheckButton)>,
    change_group: adw::PreferencesGroup,
    manual: (adw::ActionRow, gtk::CheckButton),
    daily: (adw::ActionRow, gtk::CheckButton),

    pool: Pool,
    batch: Cell<u64>,
    /// The wallpaper size the thumbnails are made for, and the part of its
    /// width they show (one screen's).
    size: Cell<(u32, u32)>,
    crop: Cell<(f64, f64)>,
    /// Called once when every thumbnail is there and the service is idle.
    settled: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// "today 16:31", "yesterday 23:10", "5 December 09:00".
fn made_text(unix: i64) -> String {
    let (Ok(then), now) = (glib::DateTime::from_unix_local(unix), crate::dev::now()) else {
        return String::new();
    };
    let day = |t: &glib::DateTime| (t.year(), t.day_of_year());
    let clock = format!("{:02}:{:02}", then.hour(), then.minute());
    if day(&then) == day(&now) {
        format!("today {clock}")
    } else if now.add_days(-1).is_ok_and(|y| day(&y) == day(&then)) {
        format!("yesterday {clock}")
    } else {
        let date = then.format("%-e %B").map(String::from).unwrap_or_default();
        format!("{date} {clock}")
    }
}

/// A row chosen with a radio button at its start, in `group` (the first
/// one's button, or `None` for the first).
fn radio_row(title: &str, group: Option<&gtk::CheckButton>) -> (adw::ActionRow, gtk::CheckButton) {
    let check = gtk::CheckButton::builder()
        .valign(gtk::Align::Center)
        .build();
    check.set_group(group);
    let row = adw::ActionRow::builder().title(title).build();
    row.add_prefix(&check);
    row.set_activatable_widget(Some(&check));
    (row, check)
}

fn button(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .build()
}

pub fn build(service: &Rc<Service>, cache: &Arc<Cache>) -> Rc<Gallery> {
    // --- Header ------------------------------------------------------------------
    let new_menu = gio::Menu::new();
    for kind in generators::kinds() {
        let item = gio::MenuItem::new(Some(kind.title), None);
        item.set_action_and_target_value(Some("win.new"), Some(&kind.id.to_variant()));
        new_menu.append_item(&item);
    }
    let new_button = gtk::MenuButton::builder()
        .child(
            &adw::ButtonContent::builder()
                .icon_name("list-add-symbolic")
                .label("_New")
                .use_underline(true)
                .build(),
        )
        .tooltip_text("New wallpaper")
        .menu_model(&new_menu)
        .build();
    let menu = gio::Menu::new();
    menu.append(Some("_Keyboard Shortcuts"), Some("win.shortcuts"));
    menu.append(Some("_About Gloaming"), Some("win.about"));
    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Main menu")
        .primary(true)
        .menu_model(&menu)
        .build();
    let pane_toggle = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-right-symbolic")
        .tooltip_text("Desktop and timing")
        .build();
    let header = adw::HeaderBar::new();
    header.pack_start(&new_button);
    header.pack_end(&menu_button);
    header.pack_end(&pane_toggle);

    // --- The wallpapers ----------------------------------------------------------------
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(6)
        .column_spacing(12)
        .row_spacing(18)
        .activate_on_single_click(true)
        .valign(gtk::Align::Start)
        .build();
    flow.update_property(&[gtk::accessible::Property::Label("Wallpapers")]);
    let grid_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(12)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    grid_box.append(&flow);
    let clamp = adw::Clamp::builder()
        .maximum_size(1400)
        .tightening_threshold(900)
        .child(&grid_box)
        .build();
    let grid_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();

    // --- The pane: what is on the desktop ------------------------------------------------
    let now = adw::ActionRow::builder().use_markup(false).build();
    let next = button("Next");
    next.set_tooltip_text(Some("Show the next ticked wallpaper now"));
    let stop = button("Stop");
    stop.set_tooltip_text(Some("Gloaming stops making the wallpaper"));
    let resume = button("Resume");
    resume.add_css_class("suggested-action");
    resume.set_tooltip_text(Some("Gloaming makes the wallpaper again"));
    // Buttons next to each other have the same width.
    let buttons = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .homogeneous(true)
        .margin_top(12)
        .build();
    for b in [&next, &stop, &resume] {
        buttons.append(b);
    }
    let bar = gtk::ProgressBar::builder()
        .valign(gtk::Align::Center)
        .width_request(60)
        .build();
    let stop_build = button("Stop");
    stop_build.set_tooltip_text(Some("Stop building the day cycle"));
    let build = adw::ActionRow::builder()
        .title("Building Day Cycle")
        .build();
    build.add_suffix(&bar);
    build.add_suffix(&stop_build);
    let desktop_group = adw::PreferencesGroup::builder()
        .title("On Your Desktop")
        .build();
    desktop_group.add(&now);
    desktop_group.add(&build);
    desktop_group.add(&buttons);

    // --- The pane: how it changes --------------------------------------------------------
    let time_group = adw::PreferencesGroup::builder()
        .title("Time of Day")
        .description(format!(
            "For {} scenes; the other generators have no time of day",
            generators::titles(&generators::timed())
        ))
        .build();
    let mut time = Vec::new();
    let mut first: Option<gtk::CheckButton> = None;
    for (t, title) in TIMES {
        let (row, check) = radio_row(title, first.as_ref());
        time_group.add(&row);
        first.get_or_insert_with(|| check.clone());
        time.push((t, row, check));
    }
    let change_group = adw::PreferencesGroup::builder().title("Change").build();
    let manual = radio_row("Only When I Say", None);
    manual.0.set_subtitle("It changes when you click Next");
    let daily = radio_row("Every Day", Some(&manual.1));
    change_group.add(&manual.0);
    change_group.add(&daily.0);

    let pane = adw::PreferencesPage::new();
    pane.add(&desktop_group);
    pane.add(&time_group);
    pane.add(&change_group);

    let split = adw::OverlaySplitView::builder()
        .sidebar_position(gtk::PackType::End)
        .content(&grid_scroll)
        .sidebar(&pane)
        .min_sidebar_width(300.0)
        .max_sidebar_width(380.0)
        .sidebar_width_fraction(0.3)
        .build();
    split
        .bind_property("show-sidebar", &pane_toggle, "active")
        .bidirectional()
        .sync_create()
        .build();
    let view = adw::ToolbarView::builder().content(&split).build();
    view.add_top_bar(&header);
    let page = adw::NavigationPage::builder()
        .title("Gloaming")
        .tag("gallery")
        .child(&view)
        .build();
    let new_tile = gtk::MenuButton::builder()
        .menu_model(&new_menu)
        .tooltip_text("New wallpaper")
        .css_classes(["flat", "new-tile-button"])
        .build();

    let (events, inbox) = async_channel::unbounded();
    let this = Rc::new(Gallery {
        page,
        split,
        service: service.clone(),
        filling: Cell::new(false),
        now,
        next,
        stop,
        resume,
        build,
        bar,
        flow,
        grid_scroll: grid_scroll.clone(),
        tiles: RefCell::default(),
        new_tile,
        time,
        change_group,
        manual,
        daily,
        pool: Pool::new(render::variation_threads(), events, cache),
        batch: Cell::new(0),
        size: Cell::new(service.status().native.unwrap_or(FALLBACK_SIZE)),
        crop: Cell::new((0.0, 1.0)),
        settled: RefCell::default(),
    });
    this.connect(&stop_build);
    this.rebuild();
    service.connect_changed(Rc::new(glib::clone!(
        #[weak]
        this,
        move || this.fill()
    )));
    glib::spawn_future_local(glib::clone!(
        #[weak]
        this,
        async move {
            while let Ok(event) = inbox.recv().await {
                this.on_event(event);
            }
        }
    ));
    this
}

impl Gallery {
    /// Scroll the tiles to their end (`GLOAMING_SCROLL=end`).
    pub fn dev_scroll_to_end(&self) {
        let adj = self.grid_scroll.vadjustment();
        adj.set_value(adj.upper() - adj.page_size());
    }

    fn connect(self: &Rc<Self>, stop_build: &gtk::Button) {
        let this = self;
        this.flow.connect_child_activated(glib::clone!(
            #[weak]
            this,
            move |_, child| {
                let key = this
                    .tiles
                    .borrow()
                    .get(child.index().max(0) as usize)
                    .map(|t| t.key.clone());
                match key {
                    Some(key) => this.service.show(&key),
                    // The last tile makes a new one.
                    None => this.new_tile.popup(),
                }
            }
        ));
        let service = this.service.clone();
        this.next.connect_clicked(move |_| service.next());
        let service = this.service.clone();
        this.stop.connect_clicked(move |_| service.stop());
        let service = this.service.clone();
        this.resume.connect_clicked(move |_| service.resume());
        let service = this.service.clone();
        stop_build.connect_clicked(move |_| service.stop_build());
        for (time, _, check) in &this.time {
            let time = *time;
            check.connect_toggled(glib::clone!(
                #[weak]
                this,
                move |check| {
                    if check.is_active() && !this.filling.get() {
                        this.service.set_time(time);
                    }
                }
            ));
        }
        for (check, daily) in [(&this.daily.1, true), (&this.manual.1, false)] {
            check.connect_toggled(glib::clone!(
                #[weak]
                this,
                move |check| {
                    if check.is_active() && !this.filling.get() {
                        this.service.set_daily(daily);
                    }
                }
            ));
        }
    }

    /// Open the New Wallpaper tile's choice of generators.
    pub fn popup_new(&self) {
        self.new_tile.popup();
    }

    /// Call `f` once, when every thumbnail is there and the wallpaper is
    /// not being rendered.
    pub fn connect_settled(self: &Rc<Self>, f: impl FnOnce() + 'static) {
        self.settled.replace(Some(Box::new(f)));
        self.check_settled();
    }

    /// The editor is open: its renders go first.
    pub fn pause(&self) {
        self.pool.cancel();
        self.batch.set(self.batch.get() + 1);
    }

    /// Back in the gallery: finish the thumbnails.
    pub fn resume(self: &Rc<Self>) {
        self.render();
    }

    /// Make the tiles again, for the presets as they are now.
    pub fn rebuild(self: &Rc<Self>) {
        self.flow.remove_all();
        let mut tiles =
            vec![self.tile(RANDOM, "Surprise Me", "A new scene each time", None, false)];
        for preset in config::presets() {
            let title = generators::kind(&preset.scene.generator).map_or("", |k| k.title);
            let caption = if preset.own {
                format!("{title} · Yours")
            } else {
                title.to_owned()
            };
            tiles.push(self.tile(
                &preset.key,
                &preset.name,
                &caption,
                Some(preset.scene),
                preset.own,
            ));
        }
        self.tiles.replace(tiles);
        self.flow.append(&self.new_tile_child());
        self.fill();
        self.render();
    }

    /// The last tile, which makes a new wallpaper: a dashed outline with a
    /// plus, and the choice of generators. It takes no turns on the desktop.
    fn new_tile_child(&self) -> gtk::FlowBoxChild {
        // The frame gives the tile its shape (a button would not pass on
        // the height for its width); the menu button lies over it.
        let frame = Thumb::default();
        frame.add_css_class("new-tile");
        let overlay = gtk::Overlay::builder().child(&frame).build();
        if let Some(parent) = self.new_tile.parent() {
            // From the last time the tiles were made.
            if let Some(old) = parent.downcast_ref::<gtk::Overlay>() {
                old.remove_overlay(&self.new_tile);
            }
        }
        self.new_tile.set_child(Some(
            &gtk::Image::builder()
                .icon_name("list-add-symbolic")
                .pixel_size(48)
                .css_classes(["dim-label"])
                .build(),
        ));
        overlay.add_overlay(&self.new_tile);
        let title = gtk::Label::builder()
            .label("New Wallpaper")
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        let caption = gtk::Label::builder()
            .label(generators::titles(&generators::kinds()))
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["caption", "dim-label"])
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        // Laid out as the other tiles' names, which sit beside a button.
        let labels = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .height_request(34)
            .build();
        labels.append(&title);
        labels.append(&caption);
        content.append(&overlay);
        content.append(&labels);
        let child = gtk::FlowBoxChild::builder()
            .child(&content)
            .css_classes(["tile"])
            .build();
        child.update_property(&[gtk::accessible::Property::Label("New Wallpaper")]);
        child
    }

    fn tile(
        self: &Rc<Self>,
        key: &str,
        name: &str,
        caption: &str,
        scene: Option<Scene>,
        own: bool,
    ) -> Tile {
        let thumb = Thumb::default();
        let spinner = adw::Spinner::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .width_request(24)
            .height_request(24)
            .visible(false)
            .build();
        let check = gtk::CheckButton::builder()
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(6)
            .margin_end(6)
            .tooltip_text("Take turns on the desktop")
            .css_classes(["selection-mode"])
            .build();
        check.update_property(&[gtk::accessible::Property::Label(&format!(
            "Take Turns: {name}"
        ))]);
        let overlay = gtk::Overlay::builder().child(&thumb).build();
        let icon = (key == RANDOM).then(|| {
            let icon = gtk::Image::builder()
                .icon_name("media-playlist-shuffle-symbolic")
                .pixel_size(48)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .css_classes(["dim-label"])
                .build();
            overlay.add_overlay(&icon);
            icon
        });
        overlay.add_overlay(&spinner);
        overlay.add_overlay(&check);

        let title = gtk::Label::builder()
            .label(name)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        let caption = gtk::Label::builder()
            .label(caption)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["caption", "dim-label"])
            .build();
        let labels = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .build();
        labels.append(&title);
        labels.append(&caption);

        let menu = gio::Menu::new();
        let item = |label: &str, action: &str| {
            let item = gio::MenuItem::new(Some(label), None);
            item.set_action_and_target_value(Some(action), Some(&key.to_variant()));
            menu.append_item(&item);
        };
        if key == RANDOM {
            // Its choices, in a dialog of settings that apply at once.
            menu.append(Some("_Edit"), Some("win.surprise-choices"));
        } else {
            item("_Edit", "win.edit-tile");
            if own {
                item("_Delete", "win.delete-tile");
            }
        }
        let menu_button = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text("More options")
            .valign(gtk::Align::Center)
            .menu_model(&menu)
            .css_classes(["flat"])
            .build();
        let line = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .build();
        line.append(&labels);
        line.append(&menu_button);
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .build();
        content.append(&overlay);
        content.append(&line);
        let child = gtk::FlowBoxChild::builder()
            .child(&content)
            .tooltip_text(name)
            .css_classes(["tile"])
            .build();
        child.update_property(&[gtk::accessible::Property::Label(name)]);
        // A right click opens the tile's menu.
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        click.connect_pressed(move |gesture, _, _, _| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            menu_button.popup();
        });
        child.add_controller(click);

        let owned = key.to_owned();
        let toggled = check.connect_toggled(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                if !this.filling.get() {
                    this.service.toggle(&owned);
                }
            }
        ));
        self.flow.append(&child);
        Tile {
            key: key.to_owned(),
            scene: RefCell::new(scene),
            thumb,
            spinner,
            icon,
            caption,
            check,
            toggled,
            rendered: RefCell::default(),
        }
    }

    // --- Thumbnails --------------------------------------------------------------------

    /// The cache key of the picture a tile should show.
    fn wanted(&self, tile: &Tile) -> Option<String> {
        let scene = tile.scene.borrow();
        let scene = scene.as_ref()?;
        let (w, h) = self.size.get();
        let draft = thumb::draft_width(w, h, self.crop.get(), self.flow.scale_factor());
        Some(render::cache_key(
            &scene.generator,
            &scene.settings,
            (w, h),
            scene.seed,
            draft,
        ))
    }

    /// Render the thumbnails that are missing or out of date, at the shape
    /// of the screens. The pool works through them a few at a time; asking
    /// again cancels what is left of the last request.
    fn render(self: &Rc<Self>) {
        let (w, h) = self.size.get();
        let draft = thumb::draft_width(w, h, self.crop.get(), self.flow.scale_factor());
        let batch = self.batch.get() + 1;
        self.batch.set(batch);
        let mut tasks = Vec::new();
        for (index, tile) in self.tiles.borrow().iter().enumerate() {
            let wanted = self.wanted(tile);
            let scene = tile.scene.borrow().clone();
            let (Some(wanted), Some(scene)) = (wanted, scene) else {
                tile.spinner.set_visible(false);
                continue;
            };
            let Some(kind) = generators::kind(&scene.generator) else {
                continue;
            };
            let done = tile.rendered.borrow().as_deref() == Some(wanted.as_str());
            tile.spinner.set_visible(!done);
            if !done {
                tasks.push(Task {
                    job: (kind.job)(&scene.settings),
                    width: w,
                    height: h,
                    seed: scene.seed,
                    draft,
                    key: wanted,
                    deliver: Deliver::Thumb { batch, index },
                });
            }
        }
        self.pool.replace(tasks);
        self.check_settled();
    }

    fn on_event(self: &Rc<Self>, event: Event) {
        let Event::Thumb {
            batch,
            index,
            picture,
        } = event
        else {
            return;
        };
        if batch != self.batch.get() {
            return;
        }
        if let Some(tile) = self.tiles.borrow().get(index) {
            tile.thumb.set_texture(Some(picture.texture()));
            tile.spinner.set_visible(false);
            if let Some(icon) = &tile.icon {
                icon.set_visible(false);
            }
            tile.rendered.replace(self.wanted(tile));
        }
        self.check_settled();
    }

    fn check_settled(&self) {
        if self.settled.borrow().is_none() || self.service.status().rendering {
            return;
        }
        let done = self.tiles.borrow().iter().all(|tile| {
            let wanted = self.wanted(tile);
            wanted.is_none() || *tile.rendered.borrow() == wanted
        });
        if done && let Some(f) = self.settled.take() {
            f();
        }
    }

    // --- The settings ------------------------------------------------------------------

    /// Show the settings and what the service is doing.
    fn fill(self: &Rc<Self>) {
        let cfg = self.service.config();
        let status = self.service.status();
        let gallery: Vec<String> = self.tiles.borrow().iter().map(|t| t.key.clone()).collect();
        let rotates = cfg.rotates(&gallery);
        self.filling.set(true);

        let mut again = false;
        let surprise = cfg.pick.as_ref().filter(|p| p.favourite == RANDOM);
        for tile in self.tiles.borrow().iter() {
            tile.check.block_signal(&tile.toggled);
            tile.check.set_active(cfg.is_ticked(&tile.key));
            tile.check.unblock_signal(&tile.toggled);
            if cfg.showing() == Some(tile.key.as_str()) {
                tile.thumb.add_css_class("showing");
            } else {
                tile.thumb.remove_css_class("showing");
            }
            if tile.key == RANDOM
                && let Some(pick) = surprise
                && tile.scene.borrow().as_ref() != Some(&pick.scene)
            {
                tile.scene.replace(Some(pick.scene.clone()));
                tile.caption
                    .set_label(&format!("Last: {}", pick.scene.label()));
                again = true;
            }
        }
        let size = status.native.unwrap_or(FALLBACK_SIZE);
        // One picture over all screens: a tile shows the rightmost one.
        let crop = match size::screens() {
            Some(s) if (s.width, s.height) == size => thumb::screen_crop(&s.dividers),
            _ => (0.0, 1.0),
        };
        if size != self.size.get() || crop != self.crop.get() {
            self.size.set(size);
            self.crop.set(crop);
            again = true;
        }
        for tile in self.tiles.borrow().iter() {
            tile.thumb.set_crop(crop);
        }

        self.fill_status(&cfg, &status, rotates);
        let time = cfg.time();
        for (t, row, check) in &self.time {
            check.set_active(*t == time);
            row.set_subtitle(match (t, status.power_saver) {
                (Time::Fixed, _) => "The hour set in the editor",
                (Time::Live, true) => {
                    "Follows the clock: a new picture every hour while the computer saves power"
                }
                (Time::Live, false) => {
                    "Follows the clock: a new picture every 10 minutes while Gloaming runs"
                }
                (Time::Cycle, _) => {
                    "Follows the clock: a whole day made in advance (a few minutes), played by GNOME with cross-fades"
                }
            });
        }
        self.daily.1.set_active(cfg.daily);
        self.manual.1.set_active(!cfg.daily);
        let only_surprise = cfg.ticked(&gallery) == [RANDOM];
        self.daily.0.set_subtitle(if only_surprise {
            "A new surprise after midnight"
        } else {
            "The next ticked wallpaper after midnight"
        });
        for row in [&self.manual.0, &self.daily.0] {
            row.set_sensitive(rotates);
        }
        self.change_group
            .set_description((!rotates).then_some("Tick more wallpapers to rotate"));
        self.filling.set(false);
        if again {
            self.render();
        } else {
            self.check_settled();
        }
    }

    fn fill_status(&self, cfg: &Config, status: &Status, rotates: bool) {
        let size = match status.native {
            Some((w, h)) if status.portal => format!(
                "At {}, the largest screen; the desktop shows it on every screen",
                size::label(w, h)
            ),
            Some((w, h)) => format!("At {}, the size of your screens", size::label(w, h)),
            None => String::new(),
        };
        let mut notes = Vec::new();
        let title = if cfg.managing {
            if status.rendering && status.building.is_none() && cfg.shown.is_some() {
                notes.push("Rendering a new one…".to_owned());
            }
            match &cfg.shown {
                Some(shown) => format!("{} · made {}", shown.status_line(), made_text(shown.made)),
                None => "Rendering…".to_owned(),
            }
        } else {
            if !cfg.favourites.is_empty() {
                notes.push(
                    "Another wallpaper was chosen in GNOME Settings. Resume puts Gloaming’s back."
                        .to_owned(),
                );
            }
            "Click a wallpaper to put it on your desktop".to_owned()
        };
        notes.push(size);
        if let (Some(error), true) = (&status.error, cfg.managing) {
            notes.push(format!("Could not finish: {error}"));
        }
        notes.retain(|n| !n.is_empty());
        self.now.set_title(&title);
        self.now.set_subtitle(&notes.join("\n"));
        self.next.set_visible(cfg.managing && rotates);
        self.stop.set_visible(cfg.managing);
        self.resume
            .set_visible(!cfg.managing && !cfg.favourites.is_empty());

        self.build.set_visible(status.building.is_some());
        if let Some(build) = status.building {
            self.build.set_title(if build.ahead {
                "Building Tomorrow’s Day Cycle"
            } else {
                "Building Day Cycle"
            });
            self.build
                .set_subtitle(&format!("{} of {} frames", build.done, build.total));
            self.bar
                .set_fraction(build.done as f64 / build.total.max(1) as f64);
        }
    }
}
