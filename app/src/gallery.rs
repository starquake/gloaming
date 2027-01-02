//! The gallery, where the window opens: a tile for every wallpaper
//! (Surprise Me, the built-in favourites, your own, and one to make a new
//! one), and beside it a utility pane with what is on the desktop now and
//! how the wallpaper follows the clock and the days.
//!
//! On the left a sidebar of categories: all wallpapers, or one generator's.
//! Above them a search bar (the button in the sidebar's header, Ctrl+F, or
//! just typing in the gallery): while it has text, the tiles of every
//! category whose name or generator has it in them, in place of the
//! category's.
//!
//! A click on a tile makes it the wallpaper; the tick boxes say which tiles
//! take turns. Everything here only reads and changes the background
//! service's settings; the service does the rest.
//!
//! The tiles are not activated by the flow box's own click handling: a
//! click on a tick box would also activate its tile (a check button does
//! not claim the click the way a button does), which made it the wallpaper
//! and undid the other ticks. A click on the thumbnail or the names shows
//! the tile, through a gesture of their own that the tick box (a sibling
//! laid over the thumbnail) never sees; the keyboard (Enter or Space on a
//! tile) goes through the flow box's key signals.

use crate::cache::Cache;
use crate::config::{self, Config, RANDOM, Scene, Time};
use crate::generators;
use crate::render::{self, Deliver, Event, Pool, Task};
use crate::service::{Service, Status};
use crate::size;
use crate::thumb::{self, Thumb};
use adw::prelude::*;
use gloaming_scenes::thumbs;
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
    /// The generator of a preset, for the categories; `None` for Surprise
    /// Me, which is only in All.
    kind: Option<&'static str>,
    child: gtk::FlowBoxChild,
    name: String,
    /// Its right-click menu.
    menu: gio::Menu,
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
    /// The thumbnail shows a picture that came with the application: a
    /// whole 16:10 screen, not a part of the screens here.
    whole: Cell<bool>,
}

pub(crate) struct Gallery {
    pub(crate) page: adw::NavigationPage,
    /// The tiles, with the pane beside them.
    pub(crate) split: adw::OverlaySplitView,
    /// The tiles and the pane under their header bar.
    view: adw::ToolbarView,
    /// The categories beside all that.
    categories_split: adw::OverlaySplitView,
    categories: gtk::ListBox,
    /// The generator whose tiles are shown; `None` for all of them. Kept
    /// while a search shows tiles of every generator.
    category: Cell<Option<&'static str>>,
    search_bar: gtk::SearchBar,
    search_entry: gtk::SearchEntry,
    /// What is searched for, in lower case; empty when not searching.
    query: RefCell<String>,
    /// Set while the categories' selection is changed for a search, so
    /// that does not count as choosing one.
    quiet: Cell<bool>,
    /// The tiles, or the page that says nothing was found.
    results: gtk::Stack,
    title: adw::WindowTitle,
    /// "New" in the header: a menu of generators in All, the category's
    /// generator at once otherwise.
    new_menu_button: gtk::MenuButton,
    new_button: gtk::Button,
    service: Rc<Service>,
    /// Set while the controls are filled in from the settings, so that
    /// does not count as the user changing them.
    filling: Cell<bool>,

    desktop_group: adw::PreferencesGroup,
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
    /// The presets the tiles were made from, kept for questions asked on
    /// every update (reading them again means reading a file).
    presets: RefCell<Vec<config::Favourite>>,

    /// The "New Wallpaper" tile's buttons, as in the header, and its
    /// caption.
    new_tile_menu: gtk::MenuButton,
    new_tile_button: gtk::Button,
    new_caption: gtk::Label,
    time: Vec<(Time, adw::ActionRow, gtk::CheckButton)>,
    manual: (adw::ActionRow, gtk::CheckButton),
    daily: (adw::ActionRow, gtk::CheckButton),

    pool: Pool,
    /// The thumbnails kept from one start to the next.
    saved: thumbs::Saved,
    batch: Cell<u64>,
    /// The tiles whose thumbnails are being rendered, by their place.
    asked: RefCell<Vec<usize>>,
    /// Set while a look at which tiles are in view is due.
    looking: Cell<bool>,
    /// Set while the editor is open.
    paused: Cell<bool>,
    /// The wallpaper size the thumbnails are made for, and the part of its
    /// width they show (one screen's).
    size: Cell<(u32, u32)>,
    crop: Cell<(f64, f64)>,
    /// Called once when every thumbnail in view is there and the service is
    /// idle.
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
        let date = then.format("%-e %B").map_or_default(String::from);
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

/// Enter or Space on a tile with the focus does `act`. (The flow box's own
/// activation is not used: it also comes from a double click, which would
/// include one on a tick box.)
fn on_enter(child: &gtk::FlowBoxChild, act: impl Fn() + 'static) {
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, state| {
        let plain = (state & gtk::accelerator_get_default_mod_mask()).is_empty();
        if plain && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space) {
            act();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    child.add_controller(keys);
}

fn button(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .build()
}

pub(crate) fn build(service: &Rc<Service>, cache: &Arc<Cache>) -> Rc<Gallery> {
    // --- Header ------------------------------------------------------------------
    let new_menu = gio::Menu::new();
    for kind in generators::kinds() {
        let item = gio::MenuItem::new(Some(kind.title), None);
        item.set_action_and_target_value(Some("win.new"), Some(&kind.id.to_variant()));
        new_menu.append_item(&item);
    }
    let new_content = || {
        adw::ButtonContent::builder()
            .icon_name("list-add-symbolic")
            .label("_New")
            .use_underline(true)
            .build()
    };
    let new_menu_button = gtk::MenuButton::builder()
        .child(&new_content())
        .tooltip_text("New wallpaper")
        .menu_model(&new_menu)
        .build();
    let new_button = gtk::Button::builder()
        .child(&new_content())
        .action_name("win.new")
        .action_target(&generators::kinds()[0].id.to_variant())
        .visible(false)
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
    let categories_toggle = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text("Categories")
        .visible(false)
        .build();
    let title = adw::WindowTitle::new("All Wallpapers", "");
    let header = adw::HeaderBar::builder().title_widget(&title).build();
    header.pack_start(&categories_toggle);
    let search_button = gtk::ToggleButton::builder()
        .icon_name("system-search-symbolic")
        .tooltip_text("Search")
        .css_classes(["flat"])
        .build();
    search_button.update_property(&[gtk::accessible::Property::Label("Search")]);
    let search_entry = gtk::SearchEntry::builder()
        .placeholder_text("Search wallpapers")
        .hexpand(true)
        .build();
    search_entry.update_property(&[gtk::accessible::Property::Label("Search wallpapers")]);
    let search_bar = gtk::SearchBar::builder().child(&search_entry).build();
    search_bar.connect_entry(&search_entry);
    search_bar
        .bind_property("search-mode-enabled", &search_button, "active")
        .bidirectional()
        .sync_create()
        .build();
    header.pack_start(&new_menu_button);
    header.pack_start(&new_button);
    header.pack_end(&pane_toggle);

    // --- The wallpapers ----------------------------------------------------------------
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(6)
        .column_spacing(12)
        .row_spacing(18)
        // Clicks are handled by the tiles themselves (see the top).
        .activate_on_single_click(false)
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
    let change_group = adw::PreferencesGroup::builder()
        .title("Change")
        .description("Tick the wallpapers that take turns")
        .build();
    let manual = radio_row("Only When I Say", None);
    manual.0.set_subtitle("It changes when you click Next");
    let daily = radio_row("Every Day", Some(&manual.1));
    change_group.add(&manual.0);
    change_group.add(&daily.0);

    let pane = adw::PreferencesPage::new();
    pane.add(&desktop_group);
    pane.add(&time_group);
    pane.add(&change_group);

    let nothing = adw::StatusPage::builder()
        .icon_name("edit-find-symbolic")
        .title("No Wallpapers Found")
        .description("Try a different search")
        .vexpand(true)
        .build();
    let results = gtk::Stack::new();
    results.add_named(&grid_scroll, Some("tiles"));
    results.add_named(&nothing, Some("nothing"));
    let split = adw::OverlaySplitView::builder()
        .sidebar_position(gtk::PackType::End)
        .content(&results)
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

    // --- The categories ------------------------------------------------------------
    let categories = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["navigation-sidebar"])
        .build();
    categories.update_property(&[gtk::accessible::Property::Label("Categories")]);
    let titles = std::iter::once("All").chain(generators::kinds().map(|k| k.title));
    for title in titles {
        let label = gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        categories.append(&label);
    }
    let categories_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&categories)
        .build();
    let menu_header = adw::HeaderBar::builder()
        .title_widget(&adw::WindowTitle::new("Gloaming", ""))
        .build();
    menu_header.pack_start(&search_button);
    menu_header.pack_end(&menu_button);
    let categories_view = adw::ToolbarView::builder()
        .content(&categories_scroll)
        .build();
    categories_view.add_top_bar(&menu_header);
    categories_view.add_top_bar(&search_bar);
    let categories_split = adw::OverlaySplitView::builder()
        .sidebar_position(gtk::PackType::Start)
        .sidebar(&categories_view)
        .content(&view)
        .min_sidebar_width(180.0)
        .max_sidebar_width(240.0)
        .sidebar_width_fraction(0.2)
        .build();
    categories_split
        .bind_property("show-sidebar", &categories_toggle, "active")
        .bidirectional()
        .sync_create()
        .build();
    categories_split
        .bind_property("collapsed", &categories_toggle, "visible")
        .sync_create()
        .build();

    let page = adw::NavigationPage::builder()
        .title("Gloaming")
        .tag("gallery")
        .child(&categories_split)
        .build();
    let new_tile_menu = gtk::MenuButton::builder()
        .menu_model(&new_menu)
        .tooltip_text("New wallpaper")
        .css_classes(["flat", "new-tile-button"])
        .build();
    let new_tile_button = gtk::Button::builder()
        .tooltip_text("New wallpaper")
        .css_classes(["flat", "new-tile-button"])
        .visible(false)
        .build();
    // Every generator by name: a list that grows. It asks for no more room
    // than a short caption, or it would make every tile as wide as itself
    // and cost the gallery a column.
    let new_caption = gtk::Label::builder()
        .label(generators::titles(&generators::kinds()))
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(30)
        .css_classes(["caption", "dim-label"])
        .build();

    let (events, inbox) = async_channel::unbounded();
    let this = Rc::new(Gallery {
        page,
        split,
        view,
        categories_split,
        categories,
        category: Cell::new(None),
        search_bar,
        search_entry,
        query: RefCell::default(),
        quiet: Cell::new(false),
        results,
        title,
        new_menu_button,
        new_button,
        service: service.clone(),
        filling: Cell::new(false),
        desktop_group,
        now,
        next,
        stop,
        resume,
        build,
        bar,
        flow,
        grid_scroll: grid_scroll.clone(),
        tiles: RefCell::default(),
        presets: RefCell::default(),
        new_tile_menu,
        new_tile_button,
        new_caption,
        time,
        manual,
        daily,
        pool: Pool::new(render::variation_threads(), &events, cache),
        saved: thumbs::Saved::open(),
        batch: Cell::new(0),
        asked: RefCell::default(),
        looking: Cell::new(false),
        paused: Cell::new(false),
        size: Cell::new(service.status().native.unwrap_or(FALLBACK_SIZE)),
        crop: Cell::new((0.0, 1.0)),
        settled: RefCell::default(),
    });
    this.connect(&stop_build);
    this.rebuild();
    if let Some(all) = this.categories.row_at_index(0) {
        this.categories.select_row(Some(&all));
    }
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
    /// Open the right-click menu of the first tile shown that is one of
    /// your own, else of the first preset shown (`GLOAMING_DIALOG=tile-menu`).
    pub(crate) fn dev_tile_menu(&self) {
        let tiles = self.tiles.borrow();
        let shown = || {
            tiles
                .iter()
                .filter(|t| self.shows(&t.child) && t.key != RANDOM)
        };
        let tile = shown()
            .find(|t| config::own_preset(&t.key).is_some())
            .or_else(|| shown().next());
        if let Some(tile) = tile {
            popup_menu(&tile.child, &tile.menu, None);
        }
    }

    /// Scroll the tiles to their end (`GLOAMING_SCROLL=end`).
    pub(crate) fn dev_scroll_to_end(&self) {
        let adj = self.grid_scroll.vadjustment();
        adj.set_value(adj.upper() - adj.page_size());
    }

    fn connect(self: &Rc<Self>, stop_build: &gtk::Button) {
        let this = self;
        // Shown, scrolled or laid out anew: other tiles may be in view.
        this.flow.connect_map(glib::clone!(
            #[weak]
            this,
            move |_| this.look_soon()
        ));
        let adj = this.grid_scroll.vadjustment();
        adj.connect_value_changed(glib::clone!(
            #[weak]
            this,
            move |_| this.look_soon()
        ));
        adj.connect_changed(glib::clone!(
            #[weak]
            this,
            move |_| this.look_soon()
        ));
        this.flow.set_filter_func(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            true,
            move |child| this.shows(child)
        ));
        this.categories.connect_row_selected(glib::clone!(
            #[weak]
            this,
            move |_, row| {
                if this.quiet.get() {
                    return;
                }
                let Some(index) = row.and_then(|r| usize::try_from(r.index()).ok()) else {
                    return;
                };
                let category = index
                    .checked_sub(1)
                    .and_then(|i| generators::kinds().get(i).map(|k| k.id));
                // A category chosen while searching ends the search.
                let searching = !this.query.take().is_empty();
                if searching {
                    this.search_bar.set_search_mode(false);
                }
                this.set_category(category);
            }
        ));
        this.search_entry.connect_search_changed(glib::clone!(
            #[weak]
            this,
            move |entry| this.set_query(&entry.text())
        ));
        // Typing in the gallery starts a search. The entry is told about
        // the keys rather than the bar, which only listens while it is on
        // screen: in a narrow window the categories, and the bar with them,
        // are hidden until this shows them.
        this.search_entry
            .set_key_capture_widget(Some(&this.categories_split));
        this.search_entry.connect_search_started(glib::clone!(
            #[weak]
            this,
            move |_| this.start_search()
        ));
        // Escape ends a search also when the tiles have the focus.
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key == gdk::Key::Escape && this.search_bar.is_search_mode() {
                    this.search_bar.set_search_mode(false);
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        this.categories_split.add_controller(keys);
        this.new_tile_button.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.new_wallpaper()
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
    pub(crate) fn popup_new(&self) {
        self.new_tile_menu.popup();
    }

    /// "New Wallpaper": the category's generator at once, or in All the
    /// choice of generators.
    fn new_wallpaper(&self) {
        match self.category.get() {
            Some(id) => {
                let _ = self.flow.activate_action("win.new", Some(&id.to_variant()));
            }
            None => self.new_tile_menu.popup(),
        }
    }

    // --- Categories ------------------------------------------------------------------

    /// Put a bar (a banner) under the header bar of the tiles.
    pub(crate) fn add_top_bar(&self, bar: &impl IsA<gtk::Widget>) {
        self.view.add_top_bar(bar);
    }

    /// In a narrower window the categories slide over the content, with a
    /// button to show them.
    pub(crate) fn collapse_categories_on(&self, breakpoint: &adw::Breakpoint) {
        breakpoint.add_setter(&self.categories_split, "collapsed", Some(&true.to_value()));
    }

    /// Show one generator's tiles, by its id (`GLOAMING_CATEGORY`), or all.
    pub(crate) fn select_category(&self, id: Option<&str>) {
        let index = match id {
            None => Some(0),
            Some(id) => generators::kinds()
                .iter()
                .position(|k| k.id == id)
                .map(|i| i + 1),
        };
        let row = index.and_then(|i| self.categories.row_at_index(i as i32));
        match row {
            Some(row) => self.categories.select_row(Some(&row)),
            None => eprintln!("GLOAMING_CATEGORY: no generator {id:?}"),
        }
    }

    fn set_category(self: &Rc<Self>, category: Option<&'static str>) {
        let kind = category.and_then(generators::kind);
        self.category.set(category);
        self.show_results();
        self.new_menu_button.set_visible(kind.is_none());
        self.new_button.set_visible(kind.is_some());
        self.new_tile_menu.set_visible(kind.is_none());
        self.new_tile_button.set_visible(kind.is_some());
        if let Some(kind) = kind {
            let target = kind.id.to_variant();
            self.new_button.set_action_target_value(Some(&target));
            let tooltip = format!("New {} wallpaper", kind.title);
            self.new_button.set_tooltip_text(Some(&tooltip));
            self.new_tile_button.set_tooltip_text(Some(&tooltip));
            self.new_caption.set_label(kind.title);
        } else {
            self.new_caption
                .set_label(&generators::titles(&generators::kinds()));
        }
        if self.categories_split.is_collapsed() {
            self.categories_split.set_show_sidebar(false);
        }
    }

    // --- Search ----------------------------------------------------------------------

    /// Open the search bar and put the focus in it (Ctrl+F, or typing in
    /// the gallery). In a narrow window the categories slide in with it.
    pub(crate) fn start_search(&self) {
        if self.categories_split.is_collapsed() {
            self.categories_split.set_show_sidebar(true);
        }
        self.search_bar.set_search_mode(true);
        self.search_entry.grab_focus();
    }

    /// Search for `text` (`GLOAMING_SEARCH`).
    pub(crate) fn dev_search(self: &Rc<Self>, text: &str) {
        self.start_search();
        self.search_entry.set_text(text);
        self.set_query(text);
    }

    /// The search's text changed: the tiles found, or the category again
    /// when it is empty. While searching, no category is selected.
    fn set_query(self: &Rc<Self>, text: &str) {
        let query = text.trim().to_lowercase();
        let was = self.query.replace(query.clone());
        if was.is_empty() != query.is_empty() {
            self.quiet.set(true);
            if query.is_empty() {
                let index = self.category.get().map_or(0, |id| {
                    generators::kinds()
                        .iter()
                        .position(|k| k.id == id)
                        .map_or(0, |i| i + 1)
                });
                let row = self.categories.row_at_index(index as i32);
                self.categories.select_row(row.as_ref());
            } else {
                self.categories.unselect_all();
            }
            self.quiet.set(false);
        }
        self.show_results();
    }

    /// The header's title, and the tiles or the page that says nothing was
    /// found, for the category or the search.
    fn show_results(self: &Rc<Self>) {
        let searching = !self.query.borrow().is_empty();
        let title = if searching {
            "Search Results"
        } else {
            self.category
                .get()
                .and_then(generators::kind)
                .map_or("All Wallpapers", |k| k.title)
        };
        self.title.set_title(title);
        self.flow.invalidate_filter();
        let found = !searching || {
            let tiles = self.tiles.borrow();
            tiles.iter().any(|t| self.found(t))
        };
        self.results
            .set_visible_child_name(if found { "tiles" } else { "nothing" });
        self.look_soon();
    }

    /// Whether the search has a tile: its name or its generator's has the
    /// text in it, in any case. Surprise Me is never found.
    fn found(&self, tile: &Tile) -> bool {
        let query = self.query.borrow();
        let Some(kind) = tile.kind.and_then(generators::kind) else {
            return false;
        };
        tile.name.to_lowercase().contains(query.as_str())
            || kind.title.to_lowercase().contains(query.as_str())
    }

    /// Whether a tile is in the category shown, or found by the search.
    /// Surprise Me is only in All; the New Wallpaper tile is in every
    /// category, and not in the search's results.
    fn shows(&self, child: &gtk::FlowBoxChild) -> bool {
        let searching = !self.query.borrow().is_empty();
        let Ok(tiles) = self.tiles.try_borrow() else {
            return true;
        };
        let tile = usize::try_from(child.index())
            .ok()
            .and_then(|i| tiles.get(i));
        match (tile, searching) {
            (Some(tile), true) => self.found(tile),
            (None, true) => false,
            (Some(tile), false) => self
                .category
                .get()
                .is_none_or(|category| tile.kind == Some(category)),
            (None, false) => true,
        }
    }

    /// Call `f` once, when every thumbnail in view is there and the wallpaper is
    /// not being rendered.
    pub(crate) fn connect_settled(self: &Rc<Self>, f: impl FnOnce() + 'static) {
        self.settled.replace(Some(Box::new(f)));
        self.check_settled();
    }

    /// The editor is open: its renders go first.
    pub(crate) fn pause(&self) {
        self.paused.set(true);
        self.pool.cancel();
        self.asked.take();
        self.batch.set(self.batch.get() + 1);
    }

    /// Back in the gallery: finish the thumbnails.
    pub(crate) fn resume(self: &Rc<Self>) {
        self.paused.set(false);
        self.render();
    }

    /// Make the tiles again, for the presets as they are now.
    pub(crate) fn rebuild(self: &Rc<Self>) {
        self.flow.remove_all();
        let mut tiles = vec![self.tile(RANDOM, "Surprise Me", "", None, false)];
        let presets = config::presets();
        for preset in &presets {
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
                Some(preset.scene.clone()),
                preset.own,
            ));
        }
        self.tiles.replace(tiles);
        self.presets.replace(presets);
        self.flow.append(&self.new_tile_child());
        // The filter ran while the old tiles were still listed.
        self.show_results();
        self.fill();
        self.render();
    }

    /// Bring the tile with this key into view and give it the focus (after
    /// "Duplicate"). The category or the search stays as it is.
    pub(crate) fn reveal(&self, key: &str) {
        let child = {
            let tiles = self.tiles.borrow();
            tiles.iter().find(|t| t.key == key).map(|t| t.child.clone())
        };
        let Some(child) = child else {
            return;
        };
        // Once the new tiles have their size.
        glib::idle_add_local_once(move || {
            child.grab_focus();
        });
    }

    /// The last tile, which makes a new wallpaper: a dashed outline with a
    /// plus, and the choice of generators. It takes no turns on the desktop.
    fn new_tile_child(self: &Rc<Self>) -> gtk::FlowBoxChild {
        // The frame gives the tile its shape (a button would not pass on
        // the height for its width); the buttons lie over it: the menu of
        // generators in All, the category's generator otherwise.
        let frame = Thumb::default();
        frame.add_css_class("new-tile");
        let overlay = gtk::Overlay::builder().child(&frame).build();
        let plus = || {
            gtk::Image::builder()
                .icon_name("list-add-symbolic")
                .pixel_size(48)
                .css_classes(["dim-label"])
                .build()
        };
        self.new_tile_menu.set_child(Some(&plus()));
        self.new_tile_button.set_child(Some(&plus()));
        for button in [
            self.new_tile_menu.upcast_ref::<gtk::Widget>(),
            self.new_tile_button.upcast_ref(),
        ] {
            // From the last time the tiles were made.
            if let Some(old) = button.parent().and_downcast::<gtk::Overlay>() {
                old.remove_overlay(button);
            }
            overlay.add_overlay(button);
        }
        let title = gtk::Label::builder()
            .label("New Wallpaper")
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        if let Some(old) = self.new_caption.parent().and_downcast::<gtk::Box>() {
            old.remove(&self.new_caption);
        }
        let caption = &self.new_caption;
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
        labels.append(caption);
        content.append(&overlay);
        content.append(&labels);
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        click.connect_released(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, n_press, _, _| {
                if n_press == 1 {
                    this.new_wallpaper();
                }
            }
        ));
        labels.add_controller(click);
        let child = gtk::FlowBoxChild::builder()
            .child(&content)
            .css_classes(["tile"])
            .build();
        child.update_property(&[gtk::accessible::Property::Label("New Wallpaper")]);
        on_enter(
            &child,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || this.new_wallpaper()
            ),
        );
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
        // The spinner and the icon let clicks through to the thumbnail.
        spinner.set_can_target(false);
        let icon = (key == RANDOM).then(|| {
            let icon = gtk::Image::builder()
                .icon_name("media-playlist-shuffle-symbolic")
                .pixel_size(48)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .can_target(false)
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
        let edit = gtk::Button::builder()
            .icon_name("document-edit-symbolic")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        if key == RANDOM {
            // Its choices, in a dialog of settings that apply at once.
            menu.append(Some("_Edit"), Some("win.surprise-choices"));
            edit.set_action_name(Some("win.surprise-choices"));
            edit.set_tooltip_text(Some("Choose What Surprise Me Picks"));
        } else {
            item("_Edit", "win.edit-tile");
            item("D_uplicate", "win.duplicate-tile");
            if own {
                item("_Delete", "win.delete-tile");
            }
            edit.set_action_name(Some("win.edit-tile"));
            edit.set_action_target_value(Some(&key.to_variant()));
            edit.set_tooltip_text(Some("Edit"));
        }
        edit.update_property(&[gtk::accessible::Property::Label(&format!("Edit {name}"))]);
        let line = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .build();
        line.append(&labels);
        line.append(&edit);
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
        let owned = key.to_owned();
        on_enter(
            &child,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || this.service.show(&owned)
            ),
        );
        // A right click opens the tile's menu, where it was clicked.
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        click.connect_pressed(glib::clone!(
            #[weak]
            child,
            #[strong]
            menu,
            move |gesture, _, x, y| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                popup_menu(&child, &menu, Some((x, y)));
            }
        ));
        child.add_controller(click);
        // A click on the thumbnail or the names shows the tile (see the
        // top); the tick box and the Edit button are not inside these.
        for widget in [thumb.upcast_ref::<gtk::Widget>(), labels.upcast_ref()] {
            let click = gtk::GestureClick::builder()
                .button(gdk::BUTTON_PRIMARY)
                .build();
            let key = key.to_owned();
            click.connect_released(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, n_press, _, _| {
                    // The second click of a double click is no new click
                    // (Surprise Me would make another scene).
                    if n_press == 1 {
                        this.service.show(&key);
                    }
                }
            ));
            widget.add_controller(click);
        }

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
            kind: scene
                .as_ref()
                .and_then(|s| generators::kind(&s.generator))
                .map(|k| k.id),
            child,
            name: name.to_owned(),
            menu,
            scene: RefCell::new(scene),
            thumb,
            spinner,
            icon,
            caption,
            check,
            toggled,
            rendered: RefCell::default(),
            whole: Cell::new(false),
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

    /// How far a tile is from what is in view, in pages: 0 for one that is
    /// in view, `None` for one that is not shown at all or not laid out yet.
    fn away(&self, tile: &Tile) -> Option<f64> {
        let page = self.grid_scroll.vadjustment().page_size();
        if !tile.child.is_child_visible() || page <= 0.0 {
            return None;
        }
        let at = tile.child.compute_bounds(&self.grid_scroll)?;
        if at.height() <= 0.0 {
            return None;
        }
        let (top, end) = (f64::from(at.y()), f64::from(at.y() + at.height()));
        Some((-end).max(top - page).max(0.0) / page)
    }

    /// Whether the tiles have their places; before that none is in view.
    fn laid_out(&self) -> bool {
        self.results.visible_child_name().as_deref() == Some("nothing")
            || self
                .tiles
                .borrow()
                .iter()
                .any(|tile| self.away(tile).is_some())
    }

    /// The tiles whose thumbnails are wanted now and not there: those in
    /// view first, then those within a page of it.
    fn missing(&self) -> Vec<usize> {
        let tiles = self.tiles.borrow();
        let mut near: Vec<(f64, usize)> = Vec::new();
        for (index, tile) in tiles.iter().enumerate() {
            let Some(away) = self.away(tile).filter(|away| *away < 1.0) else {
                continue;
            };
            let wanted = self.wanted(tile);
            if wanted.is_some() && *tile.rendered.borrow() != wanted {
                near.push((away, index));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().map(|(_, index)| index).collect()
    }

    /// Look shortly at which tiles are in view, and render what they miss
    /// unless that is being done.
    fn look_soon(self: &Rc<Self>) {
        if self.looking.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            let Some(this) = this.upgrade() else { return };
            this.looking.set(false);
            if this.paused.get() {
                return;
            }
            if !this.laid_out() {
                // New tiles without a place yet; when the gallery is shown
                // again it looks anew.
                if this.flow.is_mapped() {
                    this.look_soon();
                }
                return;
            }
            let missing = this.missing();
            let asked = this.asked.borrow().clone();
            if missing.iter().any(|index| !asked.contains(index)) {
                this.render();
            } else {
                this.check_settled();
            }
        });
    }

    /// Render the thumbnails that are missing or out of date for the tiles
    /// in view and near it, at the shape of the screens. The pool works
    /// through them a few at a time; asking again cancels what is left of
    /// the last request.
    fn render(self: &Rc<Self>) {
        let (w, h) = self.size.get();
        let draft = thumb::draft_width(w, h, self.crop.get(), self.flow.scale_factor());
        let batch = self.batch.get() + 1;
        self.batch.set(batch);
        let missing = self.missing();
        let mut tasks = Vec::new();
        {
            let tiles = self.tiles.borrow();
            for tile in tiles.iter() {
                let wanted = self.wanted(tile);
                let done = wanted.is_none() || *tile.rendered.borrow() == wanted;
                tile.spinner.set_visible(!done);
            }
            for &index in &missing {
                let tile = &tiles[index];
                let scene = tile.scene.borrow().clone();
                let (Some(key), Some(scene)) = (self.wanted(tile), scene) else {
                    continue;
                };
                // A built-in wallpaper's picture came with the application.
                let bundled =
                    thumbs::bundled(&scene).and_then(|file| gdk::Texture::from_filename(file).ok());
                if let Some(texture) = bundled {
                    tile.whole.set(true);
                    tile.thumb.set_crop((0.0, 1.0));
                    tile.thumb.set_texture(Some(texture));
                    tile.spinner.set_visible(false);
                    if let Some(icon) = &tile.icon {
                        icon.set_visible(false);
                    }
                    tile.rendered.replace(Some(key));
                    continue;
                }
                let Some(kind) = generators::kind(&scene.generator) else {
                    continue;
                };
                tasks.push(Task {
                    job: kind.job(&scene.settings),
                    width: w,
                    height: h,
                    seed: scene.seed,
                    draft,
                    key,
                    saved: Some(self.saved.file(&scene, (w, h), draft)),
                    deliver: Deliver::Thumb { batch, index },
                });
            }
        }
        self.asked.replace(missing);
        self.pool.replace(tasks);
        if !self.laid_out() {
            self.look_soon();
        }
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
            tile.whole.set(false);
            tile.thumb.set_crop(self.crop.get());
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
        let done = self.laid_out() && !self.looking.get() && self.missing().is_empty();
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
            if tile.key != RANDOM {
                continue;
            }
            // When Surprise Me makes a new scene; the last one in its
            // tooltip.
            tile.caption.set_label(if cfg.daily {
                "A new scene every day"
            } else {
                "A new scene when you click Next"
            });
            if let Some(pick) = surprise
                && tile.scene.borrow().as_ref() != Some(&pick.scene)
            {
                tile.scene.replace(Some(pick.scene.clone()));
                tile.child.set_tooltip_text(Some(&format!(
                    "{}\nLast: {}",
                    tile.name,
                    pick.scene.label()
                )));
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
            if !tile.whole.get() {
                tile.thumb.set_crop(crop);
            }
        }

        self.fill_status(&cfg, &status, rotates);
        let time = cfg.time();
        // Not to be chosen while no wallpaper in use has a time of day.
        let applies = cfg.time_applies(&self.presets.borrow());
        for (t, row, check) in &self.time {
            row.set_sensitive(applies);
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
        let turns = cfg.ticked(&gallery).len();
        self.desktop_group.set_description(
            (cfg.managing && turns > 1)
                .then(|| format!("{turns} wallpapers take turns"))
                .as_deref(),
        );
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

/// Open a tile's menu on it, where it was clicked (or on the whole tile).
/// The menu is made for this once and goes when it closes.
fn popup_menu(child: &gtk::FlowBoxChild, menu: &gio::Menu, at: Option<(f64, f64)>) {
    let popover = gtk::PopoverMenu::from_model(Some(menu));
    popover.set_parent(child);
    if let Some((x, y)) = at {
        popover.set_has_arrow(false);
        popover.set_halign(gtk::Align::Start);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    popover.connect_closed(|popover| {
        // After a chosen item has done its action.
        let popover = popover.clone();
        glib::idle_add_local_once(move || popover.unparent());
    });
    popover.popup();
}
