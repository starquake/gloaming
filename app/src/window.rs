//! The main window: generators on the left, the preview in the middle, the
//! settings on the right.
//!
//! The window owns the common controls (seed, size, presets, variations) and
//! the rendering. Everything specific to a generator comes through the
//! [`Generator`] trait.

use crate::background_page::{self, Page};
use crate::cache::Cache;
use crate::config::Scene;
use crate::dev::{self, Dev};
use crate::generators::{self, Generator};
use crate::presets::{Preset, Store};
use crate::preview::Preview;
use crate::render::{self, Deliver, Event, Job, Picture, Pool, Task};
use crate::service::Service;
use crate::size::{self, Choice, Screens};
use crate::state::State;
use adw::prelude::*;
use gloaming_core::{cycle, save};
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Pause between the last change to a control and the start of a render.
const DEBOUNCE: Duration = Duration::from_millis(150);
/// The same before a change goes to the wallpaper, which is a full-size
/// render: wait until the hand is off the slider.
const WALLPAPER_DEBOUNCE: Duration = Duration::from_millis(1500);
/// Thumbnails in the variations grid, and how many go on a line.
const VARIATIONS: i64 = 12;
const VARIATION_COLUMNS: i32 = 3;
/// Width of a thumbnail's draft render in pixels.
const THUMB_WIDTH: u32 = 768;
/// Preview drafts are rendered in steps of this many pixels wide, so a
/// slightly resized window still finds its pictures in the cache.
const DRAFT_STEP: u32 = 480;
const MAX_SEED: i64 = 999_999_999;

/// The picture in the preview, and how to render it at full size.
struct Shown {
    /// File name without extension.
    stem: String,
    job: Job,
    width: u32,
    height: u32,
    seed: i64,
    /// Names the full-size picture in the cache.
    key: String,
}

/// A day cycle being built.
struct Building {
    dialog: adw::AlertDialog,
    bar: gtk::ProgressBar,
}

/// One cell of the variations grid.
struct Thumb {
    seed: i64,
    picture: gtk::Picture,
    spinner: adw::Spinner,
    texture: RefCell<Option<gdk::Texture>>,
}

pub struct Window {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    title: adw::WindowTitle,
    stack: gtk::Stack,
    preview: Preview,
    busy: gtk::Box,
    busy_label: gtk::Label,
    variations_button: gtk::ToggleButton,
    dividers_button: gtk::ToggleButton,
    zoom_button: gtk::ToggleButton,
    grid: gtk::Grid,
    grid_scroll: gtk::ScrolledWindow,
    sidebar: adw::Sidebar,
    /// The picture (preview and settings) or the Background page.
    main_stack: gtk::Stack,
    page: Rc<Page>,
    range: gtk::Label,
    seed: adw::SpinRow,
    size: adw::ComboRow,
    /// What the entries of the size list stand for.
    choices: RefCell<Vec<Choice>>,
    custom_width: adw::SpinRow,
    custom_height: adw::SpinRow,
    generator_box: gtk::Box,
    presets_button: gtk::MenuButton,
    presets_box: gtk::Box,
    save_action: gio::SimpleAction,
    wallpaper_action: gio::SimpleAction,

    generators: Vec<Rc<dyn Generator>>,
    current: Cell<usize>,
    store: RefCell<Store>,
    screens: RefCell<Option<Screens>>,
    folder: RefCell<Option<gio::File>>,
    dev: RefCell<Dev>,

    events: async_channel::Sender<Event>,
    preview_pool: Pool,
    variations_pool: Pool,
    debounce: RefCell<Option<glib::SourceId>>,
    next_id: Cell<u64>,
    /// The preview render that is wanted, and what it was asked for.
    preview_id: Cell<u64>,
    preview_key: RefCell<Option<String>>,
    pending: RefCell<Option<Shown>>,
    /// A full-size render for saving or the wallpaper is running.
    exporting: Cell<bool>,
    service: Rc<Service>,
    wallpaper_debounce: RefCell<Option<glib::SourceId>>,
    /// "Set as Wallpaper" was pressed while this was showing (key and time
    /// made); a toast says so when the new one is there.
    awaiting: RefCell<Option<Option<(String, i64)>>>,
    cycle_button: gtk::Button,
    /// The day cycle being built: its progress dialog and its stop flag.
    building: RefCell<Option<Building>>,
    cache: Arc<Cache>,
    shown: RefCell<Option<Shown>>,
    /// The same for the variations grid.
    batch_id: Cell<u64>,
    batch_key: RefCell<Option<String>>,
    thumbs: RefCell<Vec<Thumb>>,
}

/// Build the window and show it.
pub fn open(app: &adw::Application, service: Rc<Service>) {
    let (events, inbox) = async_channel::unbounded();
    let cache = Arc::new(Cache::new());
    app.connect_shutdown(glib::clone!(
        #[strong]
        cache,
        move |_| cache.clear()
    ));
    let this = Rc::new(Window::build(app, events, cache, service));
    this.connect();
    this.rebuild_sizes();
    this.select_generator(0);
    this.restore();
    this.apply_dev_state();
    this.window.present();

    // This task owns the window's state for as long as the application runs.
    glib::spawn_future_local(async move {
        while let Ok(event) = inbox.recv().await {
            this.on_event(event);
        }
    });
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build()
}

fn icon_toggle(icon: &str, tooltip: &str) -> gtk::ToggleButton {
    gtk::ToggleButton::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .build()
}

/// A flat picture of the right shape, shown until a thumbnail is rendered.
fn placeholder(width: u32, height: u32) -> gdk::Texture {
    let w = 64;
    let h = (u64::from(height) * 64 / u64::from(width.max(1))).clamp(1, 256) as i32;
    let pixels: Vec<u8> = [0x1d, 0x16, 0x2b].repeat((w * h) as usize);
    gdk::MemoryTexture::new(
        w,
        h,
        gdk::MemoryFormat::R8g8b8,
        &glib::Bytes::from_owned(pixels),
        w as usize * 3,
    )
    .into()
}

impl Window {
    fn build(
        app: &adw::Application,
        events: async_channel::Sender<Event>,
        cache: Arc<Cache>,
        service: Rc<Service>,
    ) -> Window {
        let generators = generators::all();

        // --- Left: the generators ---------------------------------------------
        let sidebar = adw::Sidebar::new();
        let section = adw::SidebarSection::new();
        for generator in &generators {
            section.append(
                adw::SidebarItem::builder()
                    .title(generator.title())
                    .icon_name(generator.icon_name())
                    .build(),
            );
        }
        sidebar.append(section);
        let more = adw::SidebarSection::new();
        more.append(
            adw::SidebarItem::builder()
                .title("Background")
                .icon_name("preferences-desktop-wallpaper-symbolic")
                .build(),
        );
        sidebar.append(more);
        let menu = gio::Menu::new();
        menu.append(Some("_Keyboard Shortcuts"), Some("win.shortcuts"));
        menu.append(Some("_About Gloaming"), Some("win.about"));
        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .primary(true)
            .menu_model(&menu)
            .build();
        let sidebar_header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("Gloaming", ""))
            .build();
        sidebar_header.pack_end(&menu_button);
        let sidebar_view = adw::ToolbarView::builder().content(&sidebar).build();
        sidebar_view.add_top_bar(&sidebar_header);

        // --- Middle: preview and variations ---------------------------------
        let preview = Preview::default();
        preview.set_margin_top(18);
        preview.set_margin_bottom(18);
        preview.set_margin_start(18);
        preview.set_margin_end(18);
        let busy = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            .margin_bottom(30)
            .css_classes(["osd", "busy-pill"])
            .build();
        busy.append(&adw::Spinner::new());
        let busy_label = gtk::Label::new(Some("Rendering…"));
        busy.append(&busy_label);
        let preview_page = gtk::Overlay::builder().child(&preview).build();
        preview_page.add_overlay(&busy);

        let grid = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(12)
            .row_spacing(12)
            .valign(gtk::Align::Start)
            .margin_start(18)
            .margin_end(18)
            .margin_bottom(18)
            .build();
        let previous = icon_button("go-previous-symbolic", "Previous Seeds");
        previous.set_action_name(Some("win.previous-variations"));
        let next = icon_button("go-next-symbolic", "Next Seeds");
        next.set_action_name(Some("win.next-variations"));
        let range = gtk::Label::builder()
            .css_classes(["heading", "numeric"])
            .width_chars(18)
            .build();
        let pager = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .halign(gtk::Align::Center)
            .margin_top(12)
            .margin_bottom(12)
            .build();
        pager.append(&previous);
        pager.append(&range);
        pager.append(&next);
        let flow_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&grid)
            .build();
        let variations_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        variations_page.append(&pager);
        variations_page.append(&flow_scroll);

        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        stack.add_named(&preview_page, Some("preview"));
        stack.add_named(&variations_page, Some("variations"));

        let title = adw::WindowTitle::new("", "");
        let sidebar_toggle = icon_toggle("sidebar-show-symbolic", "Generators");
        let settings_toggle = icon_toggle("sidebar-show-right-symbolic", "Settings");
        let variations_button = gtk::ToggleButton::builder()
            .child(
                &adw::ButtonContent::builder()
                    .icon_name("view-grid-symbolic")
                    .label("Variations")
                    .build(),
            )
            .tooltip_text("Show a Run of Seeds")
            .build();
        let dividers_button = icon_toggle("view-dual-symbolic", "Show Where the Screens Meet");
        dividers_button.set_active(true);
        let zoom_button = icon_toggle("zoom-original-symbolic", "Actual Size");
        let save_button = gtk::Button::builder()
            .label("Save…")
            .tooltip_text("Save as PNG or JPEG")
            .action_name("win.save")
            .build();
        let wallpaper_button = gtk::Button::builder()
            .label("Set as Wallpaper")
            .action_name("win.set-wallpaper")
            .build();
        let content_header = adw::HeaderBar::builder().title_widget(&title).build();
        content_header.pack_start(&sidebar_toggle);
        content_header.pack_start(&variations_button);
        content_header.pack_start(&dividers_button);
        content_header.pack_start(&zoom_button);
        content_header.pack_end(&settings_toggle);
        content_header.pack_end(&save_button);
        content_header.pack_end(&wallpaper_button);
        let cycle_button = gtk::Button::builder()
            .label("Day Cycle…")
            .tooltip_text("Save the Frames and Slideshow of a Day")
            .action_name("win.day-cycle")
            .build();
        content_header.pack_end(&cycle_button);
        let content_view = adw::ToolbarView::builder().content(&stack).build();
        content_view.add_top_bar(&content_header);

        // --- Right: settings ----------------------------------------------------
        let seed = adw::SpinRow::with_range(0.0, MAX_SEED as f64, 1.0);
        seed.set_title("Seed");
        seed.set_numeric(true);
        let random = icon_button("media-playlist-shuffle-symbolic", "Random Seed");
        random.set_valign(gtk::Align::Center);
        random.add_css_class("flat");
        random.set_action_name(Some("win.random-seed"));
        seed.add_prefix(&random);

        let screens = size::screens();
        // Filled by `rebuild_sizes`, which follows the connected screens.
        let size_row = adw::ComboRow::builder().title("Size").build();
        let custom = |title: &str, value: u32| {
            let row = adw::SpinRow::with_range(f64::from(size::MIN), f64::from(size::MAX), 1.0);
            row.set_title(title);
            row.set_numeric(true);
            row.set_value(f64::from(value));
            row.set_visible(false);
            row
        };
        let custom_width = custom("Width", 7680);
        let custom_height = custom("Height", 2160);
        let picture_group = adw::PreferencesGroup::builder().title("Picture").build();
        picture_group.add(&seed);
        picture_group.add(&size_row);
        picture_group.add(&custom_width);
        picture_group.add(&custom_height);

        let generator_box = gtk::Box::new(gtk::Orientation::Vertical, 24);
        let settings_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(24)
            .margin_top(12)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        settings_box.append(&picture_group);
        settings_box.append(&generator_box);
        let settings_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&settings_box)
            .build();

        let presets_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .width_request(240)
            .build();
        let presets_button = gtk::MenuButton::builder()
            .label("Presets")
            .tooltip_text("Favourites and Your Own Presets")
            .popover(&gtk::Popover::builder().child(&presets_box).build())
            .build();
        let settings_header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("Settings", ""))
            .build();
        settings_header.pack_start(&presets_button);
        let settings_view = adw::ToolbarView::builder()
            .content(&settings_scroll)
            .build();
        settings_view.add_top_bar(&settings_header);

        // --- The window -----------------------------------------------------------
        let inner = adw::OverlaySplitView::builder()
            .sidebar_position(gtk::PackType::End)
            .sidebar(&settings_view)
            .content(&content_view)
            .min_sidebar_width(340.0)
            .max_sidebar_width(400.0)
            .sidebar_width_fraction(0.3)
            .build();
        let page = background_page::build(&service);
        let page_toggle = icon_toggle("sidebar-show-symbolic", "Generators");
        page.header.pack_start(&page_toggle);
        let main_stack = gtk::Stack::new();
        main_stack.add_named(&inner, Some("picture"));
        main_stack.add_named(&page.root, Some("background"));
        let outer = adw::OverlaySplitView::builder()
            .sidebar(&sidebar_view)
            .content(&main_stack)
            .min_sidebar_width(190.0)
            .max_sidebar_width(240.0)
            .sidebar_width_fraction(0.16)
            .build();
        for (toggle, split) in [
            (&sidebar_toggle, &outer),
            (&page_toggle, &outer),
            (&settings_toggle, &inner),
        ] {
            split
                .bind_property("show-sidebar", toggle, "active")
                .bidirectional()
                .sync_create()
                .build();
        }
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&outer));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Gloaming")
            .default_width(1600)
            .default_height(780)
            .width_request(360)
            .height_request(360)
            .content(&toasts)
            .build();
        // Narrow windows: the side panels slide over the preview instead.
        for (width, splits) in [(1150.0, vec![&outer]), (800.0, vec![&outer, &inner])] {
            let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
                adw::BreakpointConditionLengthType::MaxWidth,
                width,
                adw::LengthUnit::Sp,
            ));
            for split in splits {
                breakpoint.add_setter(split, "collapsed", Some(&true.to_value()));
            }
            window.add_breakpoint(breakpoint);
        }

        let save_action = gio::SimpleAction::new("save", None);
        let wallpaper_action = gio::SimpleAction::new("set-wallpaper", None);
        save_action.set_enabled(false);
        wallpaper_action.set_enabled(false);
        window.add_action(&save_action);
        window.add_action(&wallpaper_action);

        Window {
            window,
            toasts,
            title,
            stack,
            preview,
            busy,
            busy_label,
            variations_button,
            dividers_button,
            zoom_button,
            grid,
            grid_scroll: flow_scroll,
            sidebar,
            main_stack,
            page,
            range,
            seed,
            size: size_row,
            choices: RefCell::default(),
            custom_width,
            custom_height,
            generator_box,
            presets_button,
            presets_box,
            save_action,
            wallpaper_action,
            generators,
            current: Cell::new(0),
            store: RefCell::new(Store::load()),
            screens: RefCell::new(screens),
            folder: RefCell::default(),
            dev: RefCell::new(Dev::from_env()),
            preview_pool: Pool::new(1, events.clone(), &cache),
            variations_pool: Pool::new(render::variation_threads(), events.clone(), &cache),
            events,
            debounce: RefCell::default(),
            next_id: Cell::new(1),
            preview_id: Cell::new(0),
            preview_key: RefCell::default(),
            pending: RefCell::default(),
            exporting: Cell::new(false),
            service,
            wallpaper_debounce: RefCell::default(),
            awaiting: RefCell::default(),
            cycle_button,
            building: RefCell::default(),
            cache,
            shown: RefCell::default(),
            batch_id: Cell::new(0),
            batch_key: RefCell::default(),
            thumbs: RefCell::default(),
        }
    }

    /// Wire the controls to the window's state.
    fn connect(self: &Rc<Self>) {
        let this = self;

        // Common controls
        this.seed.connect_value_notify(glib::clone!(
            #[weak]
            this,
            move |_| this.changed()
        ));
        this.size.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |_| this.size_changed()
        ));
        for row in [&this.custom_width, &this.custom_height] {
            row.connect_value_notify(glib::clone!(
                #[weak]
                this,
                move |_| this.size_changed()
            ));
        }
        if let Some(display) = gdk::Display::default() {
            display.monitors().connect_items_changed(glib::clone!(
                #[weak]
                this,
                move |_, _, _, _| {
                    this.screens.replace(size::screens());
                    this.rebuild_sizes();
                }
            ));
        }
        for generator in &this.generators {
            let weak = Rc::downgrade(this);
            generator.connect_changed(Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.changed();
                }
            }));
        }

        this.window.connect_close_request(glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |window| {
                this.remember();
                if this.service.keeps_running() {
                    // Gloaming makes the wallpaper: stay, without a window,
                    // for when the screens or the hour change.
                    window.set_visible(false);
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            }
        ));

        // Quitting (Ctrl+Q, or GNOME's Background Apps button) closes no
        // window, so the settings are written down here as well.
        if let Some(app) = this.window.application() {
            app.connect_shutdown(glib::clone!(
                #[weak]
                this,
                move |_| this.remember()
            ));
        }

        // Views
        this.variations_button.connect_toggled(glib::clone!(
            #[weak]
            this,
            move |_| this.mode_changed()
        ));
        // The zoom is switched by the button or by a click on the picture.
        this.zoom_button.connect_toggled(glib::clone!(
            #[weak]
            this,
            move |button| {
                this.preview.set_zoom(button.is_active());
                this.changed();
            }
        ));
        this.preview.connect_zoom_changed(glib::clone!(
            #[weak]
            this,
            move |zoom| this.zoom_button.set_active(zoom)
        ));
        this.dividers_button.connect_toggled(glib::clone!(
            #[weak]
            this,
            move |button| this.preview.set_show_dividers(button.is_active())
        ));
        this.preview.set_show_dividers(true);
        this.grid_scroll
            .hadjustment()
            .connect_page_size_notify(glib::clone!(
                #[weak]
                this,
                move |_| this.size_grid()
            ));
        this.sidebar.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |sidebar| {
                let index = sidebar.selected() as usize;
                if index >= this.generators.len() {
                    this.main_stack.set_visible_child_name("background");
                    return;
                }
                this.main_stack.set_visible_child_name("picture");
                if index != this.current.get() {
                    this.select_generator(index);
                }
            }
        ));

        let weak = Rc::downgrade(this);
        let fallback = this.scene();
        this.service.set_window_scene(Rc::new(move || {
            weak.upgrade()
                .map_or_else(|| fallback.clone(), |this| this.scene())
        }));
        this.service.connect_changed(Rc::new(glib::clone!(
            #[weak]
            this,
            move || this.wallpaper_changed()
        )));

        // Actions
        let action = |name: &str, f: fn(&Rc<Window>)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak]
                this,
                move |_, _| f(&this)
            ));
            this.window.add_action(&action);
        };
        action("random-seed", |this| {
            this.seed
                .set_value(f64::from(rand::random_range(0..1_000_000)));
        });
        action("zoom", |this| {
            this.zoom_button.set_active(!this.zoom_button.is_active());
        });
        action("variations", |this| {
            this.variations_button
                .set_active(!this.variations_button.is_active());
        });
        action("previous-variations", |this| this.step_seed(-VARIATIONS));
        action("next-variations", |this| this.step_seed(VARIATIONS));
        action("save-preset", |this| this.ask_preset_name());
        action("day-cycle", |this| this.ask_day_cycle());
        action("about", |this| this.about());
        action("shortcuts", |this| this.shortcuts());
        this.save_action.connect_activate(glib::clone!(
            #[weak]
            this,
            move |_, _| this.save()
        ));
        this.wallpaper_action.connect_activate(glib::clone!(
            #[weak]
            this,
            move |_, _| this.set_wallpaper()
        ));
    }

    // --- State -------------------------------------------------------------------

    fn generator(&self) -> &Rc<dyn Generator> {
        &self.generators[self.current.get()]
    }

    /// What the controls describe, apart from the size.
    fn scene(&self) -> Scene {
        let generator = self.generator();
        Scene {
            generator: generator.id().to_owned(),
            settings: generator.settings(),
            seed: self.seed_value(),
        }
    }

    fn seed_value(&self) -> i64 {
        self.seed.value().round() as i64
    }

    fn step_seed(&self, by: i64) {
        let seed = (self.seed_value() + by).clamp(0, MAX_SEED);
        self.seed.set_value(seed as f64);
    }

    /// The picture size the controls ask for, and where its screens meet.
    fn picture_size(&self) -> (u32, u32, Vec<f64>) {
        let (w, h) = match self.choice() {
            Choice::Screens => {
                return match &*self.screens.borrow() {
                    Some(s) => (s.width, s.height, s.dividers.clone()),
                    None => (7680, 2160, vec![0.5]),
                };
            }
            Choice::Screen(w, h) | Choice::Fixed(w, h, _) => (w, h),
            Choice::Custom => (
                self.custom_width.value().round() as u32,
                self.custom_height.value().round() as u32,
            ),
        };
        (w, h, size::dividers_for(w, h))
    }

    /// The selected entry of the size list.
    fn choice(&self) -> Choice {
        self.choices
            .borrow()
            .get(self.size.selected() as usize)
            .cloned()
            .unwrap_or(Choice::Screens)
    }

    fn select_size(&self, name: &str) {
        let index = size::find(&self.choices.borrow(), name);
        if let Some(index) = index {
            self.size.set_selected(index as u32);
        }
    }

    /// Fill the size list for the connected screens, keeping the selection.
    fn rebuild_sizes(self: &Rc<Self>) {
        let selected = self.choice().name();
        let screens = self.screens.borrow().clone();
        let choices = size::choices(screens.as_ref());
        let labels: Vec<String> = choices.iter().map(|c| c.label(screens.as_ref())).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.choices.replace(choices);
        self.size.set_model(Some(&gtk::StringList::new(&labels)));
        self.select_size(&selected);
        self.size_changed();
    }

    /// Everything that decides the pictures except the seed.
    fn scene_key(&self) -> String {
        let (w, h, _) = self.picture_size();
        let generator = self.generator();
        format!("{}|{}|{w}x{h}", generator.id(), generator.settings())
    }

    /// Everything that decides the picture, as one comparable value.
    fn key(&self) -> String {
        format!("{}|{}", self.scene_key(), self.seed_value())
    }

    /// What the current view should be showing: the picture, and for the
    /// preview whether it is wanted at full size.
    fn wanted_key(&self) -> String {
        if !self.in_variations() && self.preview.is_zoomed() {
            format!("{}|full", self.key())
        } else {
            self.key()
        }
    }

    fn in_variations(&self) -> bool {
        self.variations_button.is_active()
    }

    fn select_generator(self: &Rc<Self>, index: usize) {
        self.current.set(index);
        while let Some(child) = self.generator_box.first_child() {
            self.generator_box.remove(&child);
        }
        for group in self.generator().groups() {
            self.generator_box.append(&group);
        }
        let (w, h, _) = self.picture_size();
        self.cycle_button
            .set_visible(self.generator().cycle_scene(w, h, 0).is_some());
        let seeded = self.generator().uses_seed();
        self.seed.set_visible(seeded);
        self.variations_button.set_sensitive(seeded);
        if !seeded {
            self.variations_button.set_active(false);
        }
        self.rebuild_presets();
        self.size_changed();
    }

    fn size_changed(self: &Rc<Self>) {
        let custom = self.choice() == Choice::Custom;
        self.custom_width.set_visible(custom);
        self.custom_height.set_visible(custom);
        self.changed();
    }

    fn mode_changed(self: &Rc<Self>) {
        let variations = self.in_variations();
        self.stack
            .set_visible_child_name(if variations { "variations" } else { "preview" });
        if !variations {
            // Nobody is looking at the grid any more.
            self.variations_pool.cancel();
            self.batch_key.replace(None);
        }
        self.changed();
    }

    // --- Rendering -----------------------------------------------------------------

    /// A control changed: cancel the render in progress and start a new one
    /// after a short pause, unless the picture asked for is the one already
    /// rendering or shown.
    fn changed(self: &Rc<Self>) {
        let (w, h, _) = self.picture_size();
        let seed = self.seed_value();
        self.title.set_title(self.generator().title());
        self.title.set_subtitle(&if self.generator().uses_seed() {
            format!("{} · Seed {seed}", size::label(w, h))
        } else {
            size::label(w, h)
        });
        self.range.set_label(&format!(
            "Seeds {seed} – {}",
            (seed + VARIATIONS - 1).min(MAX_SEED)
        ));

        self.scene_to_wallpaper_soon();

        let key = self.wanted_key();
        let wanted = if self.in_variations() {
            &self.batch_key
        } else {
            &self.preview_key
        };
        if wanted.borrow().as_deref() == Some(key.as_str()) {
            return;
        }
        wanted.replace(None);
        if self.in_variations() {
            self.variations_pool.cancel();
            self.batch_id.set(0);
        } else {
            self.preview_pool.cancel();
            self.preview_id.set(0);
            self.shown.replace(None);
            self.update_actions();
        }
        if let Some(timer) = self.debounce.take() {
            timer.remove();
        }
        let timer = glib::timeout_add_local_once(
            DEBOUNCE,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    this.debounce.take();
                    this.start();
                }
            ),
        );
        self.debounce.replace(Some(timer));
    }

    fn take_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    /// Start rendering what the controls ask for now.
    fn start(self: &Rc<Self>) {
        let (width, height, _) = self.picture_size();
        let seed = self.seed_value();
        let job = self.generator().job();
        let id = self.take_id();
        let key = self.wanted_key();
        // The cache name of one picture: what it shows, and how large.
        let name = |seed: i64, draft: Option<u32>| match draft {
            Some(draft) => format!("{}|{seed}|draft {draft}", self.scene_key()),
            None => format!("{}|{seed}|full", self.scene_key()),
        };
        if self.in_variations() {
            self.batch_id.set(id);
            self.batch_key.replace(Some(key));
            let seeds: Vec<i64> = (seed..=MAX_SEED).take(VARIATIONS as usize).collect();
            self.build_grid(&seeds, width, height);
            let draft = Some(THUMB_WIDTH).filter(|&d| d < width);
            let tasks = seeds
                .iter()
                .enumerate()
                .map(|(index, &seed)| Task {
                    job: job.clone(),
                    width,
                    height,
                    seed,
                    draft,
                    key: name(seed, draft),
                    deliver: Deliver::Thumb { batch: id, index },
                })
                .collect();
            self.variations_pool.replace(tasks);
        } else {
            // At actual size every pixel shows, so that needs the real thing.
            let draft = if self.preview.is_zoomed() || !self.generator().has_draft() {
                None
            } else {
                self.draft_width(width)
            };
            self.preview_id.set(id);
            self.preview_key.replace(Some(key));
            self.pending.replace(Some(Shown {
                stem: self.generator().file_stem(seed),
                job: job.clone(),
                width,
                height,
                seed,
                key: name(seed, None),
            }));
            self.preview_pool.replace(vec![Task {
                job,
                width,
                height,
                seed,
                draft,
                key: name(seed, draft),
                deliver: Deliver::Preview { id },
            }]);
        }
    }

    /// How wide to render the preview: about as many pixels as it covers on
    /// the screen. `None` when that is the whole picture.
    fn draft_width(&self, width: u32) -> Option<u32> {
        let shown = self.preview.width().max(0) as u32 * self.preview.scale_factor().max(1) as u32;
        // Before the window has a size, assume a common one.
        let shown = if shown == 0 { 1920 } else { shown };
        let draft = shown.div_ceil(DRAFT_STEP) * DRAFT_STEP;
        Some(draft.max(2 * DRAFT_STEP)).filter(|&d| d < width)
    }

    fn update_actions(&self) {
        let ready = self.shown.borrow().is_some();
        let exporting = self.exporting.get();
        self.busy.set_visible(!ready || exporting);
        self.busy_label.set_label(if exporting {
            "Rendering at full size…"
        } else {
            "Rendering…"
        });
        self.save_action.set_enabled(ready && !exporting);
        self.wallpaper_action.set_enabled(ready && !exporting);
    }

    fn on_event(self: &Rc<Self>, event: Event) {
        match event {
            Event::Preview { id, picture } => {
                if id != self.preview_id.get() {
                    return; // an older render that finished anyway
                }
                let (_, _, dividers) = self.picture_size();
                self.preview.set_dividers(dividers);
                self.shown.replace(self.pending.take());
                if let Some(shown) = self.shown.borrow().as_ref() {
                    self.preview
                        .set_picture(picture.texture(), shown.width, shown.height);
                }
                self.update_actions();
                if !self.in_variations() {
                    self.settled();
                }
            }
            Event::Failed { id, message } => {
                if id != self.preview_id.get() {
                    return;
                }
                self.pending.replace(None);
                self.busy.set_visible(false);
                self.toast(&message);
            }
            Event::CycleProgress { done, total } => {
                if let Some(building) = self.building.borrow().as_ref() {
                    building.bar.set_fraction(done as f64 / total.max(1) as f64);
                    building
                        .bar
                        .set_text(Some(&format!("{done} of {total} frames")));
                }
            }
            Event::CycleDone(result) => {
                if let Some(building) = self.building.take() {
                    building.dialog.force_close();
                }
                match result {
                    Ok(Some(built)) => self.use_day_cycle(built),
                    Ok(None) => (),
                    Err(e) => self.toast(&format!("Could not build the day cycle: {e}")),
                }
            }
            Event::Thumb {
                batch,
                index,
                picture,
            } => {
                if batch != self.batch_id.get() {
                    return;
                }
                let thumbs = self.thumbs.borrow();
                let Some(thumb) = thumbs.get(index) else {
                    return;
                };
                let texture = picture.texture();
                thumb.picture.set_paintable(Some(&texture));
                thumb.spinner.set_visible(false);
                thumb.texture.replace(Some(texture));
                if thumbs.iter().all(|t| t.texture.borrow().is_some()) {
                    self.settled();
                }
            }
            Event::Saved(Ok(path)) => {
                self.exporting.set(false);
                self.update_actions();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let toast = adw::Toast::builder()
                    .title(format!("Saved as “{name}”"))
                    .button_label("Show in Files")
                    .build();
                let window = self.window.clone();
                toast.connect_button_clicked(move |_| {
                    gtk::FileLauncher::new(Some(&gio::File::for_path(&path)))
                        .open_containing_folder(Some(&window), gio::Cancellable::NONE, |_| ());
                });
                self.toasts.add_toast(toast);
            }
            Event::Saved(Err(e)) => {
                self.exporting.set(false);
                self.update_actions();
                self.toast(&format!("Could not save the picture: {e}"));
            }
        }
    }

    fn toast(&self, text: &str) {
        self.toasts.add_toast(adw::Toast::new(text));
    }

    // --- Variations ------------------------------------------------------------------

    fn build_grid(self: &Rc<Self>, seeds: &[i64], width: u32, height: u32) {
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        let blank = placeholder(width, height);
        let thumbs = seeds
            .iter()
            .enumerate()
            .map(|(index, &seed)| {
                let picture = gtk::Picture::builder()
                    .paintable(&blank)
                    .can_shrink(true)
                    .hexpand(true)
                    .content_fit(gtk::ContentFit::Cover)
                    .overflow(gtk::Overflow::Hidden)
                    .css_classes(["thumb"])
                    .build();
                let spinner = adw::Spinner::builder()
                    .halign(gtk::Align::Center)
                    .valign(gtk::Align::Center)
                    .width_request(24)
                    .height_request(24)
                    .build();
                let tag = gtk::Label::builder()
                    .label(seed.to_string())
                    .halign(gtk::Align::Start)
                    .valign(gtk::Align::End)
                    .css_classes(["osd", "seed-tag", "caption-heading"])
                    .build();
                let cell = gtk::Overlay::builder().child(&picture).build();
                cell.add_overlay(&spinner);
                cell.add_overlay(&tag);
                let button = gtk::Button::builder()
                    .child(&cell)
                    .tooltip_text(format!("Open Seed {seed}"))
                    .css_classes(["flat", "thumb-button"])
                    .build();
                button.connect_clicked(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |_| this.open_variation(index)
                ));
                let column = index as i32 % VARIATION_COLUMNS;
                let row = index as i32 / VARIATION_COLUMNS;
                self.grid.attach(&button, column, row, 1, 1);
                Thumb {
                    seed,
                    picture,
                    spinner,
                    texture: RefCell::default(),
                }
            })
            .collect();
        self.thumbs.replace(thumbs);
        self.size_grid();
    }

    /// Give the thumbnails the picture's shape. A grid does not ask a
    /// picture how high it wants to be for the width it gets, so the height
    /// is set from the width of the grid.
    fn size_grid(&self) {
        let (width, height, _) = self.picture_size();
        let columns = f64::from(VARIATION_COLUMNS);
        // Margins of the grid, the spacing between columns, button padding.
        let used = 36.0 + 12.0 * (columns - 1.0) + 8.0 * columns;
        let cell = ((self.grid_scroll.hadjustment().page_size() - used) / columns).max(48.0);
        let cell_height = (cell * f64::from(height) / f64::from(width)).round() as i32;
        for thumb in self.thumbs.borrow().iter() {
            thumb.picture.set_height_request(cell_height);
        }
    }

    /// A thumbnail was clicked: show that seed in the preview.
    fn open_variation(self: &Rc<Self>, index: usize) {
        let (seed, texture) = {
            let thumbs = self.thumbs.borrow();
            let Some(thumb) = thumbs.get(index) else {
                return;
            };
            (thumb.seed, thumb.texture.borrow().clone())
        };
        if seed != self.seed_value() || !self.preview.has_picture() {
            // Show the small picture right away; the real one replaces it.
            if let Some(texture) = texture {
                let (width, height, dividers) = self.picture_size();
                self.preview.set_dividers(dividers);
                self.preview.set_picture(texture, width, height);
            }
            self.preview_key.replace(None);
        }
        self.variations_button.set_active(false);
        self.seed.set_value(seed as f64);
    }

    // --- Presets ---------------------------------------------------------------------

    fn rebuild_presets(self: &Rc<Self>) {
        while let Some(child) = self.presets_box.first_child() {
            self.presets_box.remove(&child);
        }
        let generator = self.generator().clone();
        let heading = |text: &str| {
            gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .margin_start(6)
                .margin_top(6)
                .css_classes(["caption-heading", "dim-label"])
                .build()
        };
        let row = |preset: &Preset, own: bool| {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let label = gtk::Label::builder()
                .label(&preset.name)
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let apply = gtk::Button::builder()
                .child(&label)
                .hexpand(true)
                .css_classes(["flat"])
                .build();
            let preset_to_apply = preset.clone();
            apply.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.apply_preset(&preset_to_apply)
            ));
            line.append(&apply);
            if own {
                let delete = icon_button("user-trash-symbolic", "Delete Preset");
                delete.add_css_class("flat");
                let name = preset.name.clone();
                delete.connect_clicked(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |_| {
                        let id = this.generator().id();
                        let result = this.store.borrow_mut().remove(id, &name);
                        if let Err(e) = result {
                            this.toast(&format!("Could not save the presets: {e}"));
                        }
                        this.rebuild_presets();
                        this.page.rebuild_favourites();
                    }
                ));
                line.append(&delete);
            }
            line
        };
        let favourites = generator.favourites();
        if !favourites.is_empty() {
            self.presets_box.append(&heading("Favourites"));
        }
        for preset in favourites {
            self.presets_box.append(&row(&preset, false));
        }
        let store = self.store.borrow();
        let own = store.for_generator(generator.id());
        if !own.is_empty() {
            self.presets_box.append(&heading("Your Presets"));
            for preset in own {
                self.presets_box.append(&row(preset, true));
            }
        }
        self.presets_box
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let save = gtk::Button::builder()
            .child(
                &gtk::Label::builder()
                    .label("Save Current Settings…")
                    .xalign(0.0)
                    .build(),
            )
            .action_name("win.save-preset")
            .css_classes(["flat"])
            .build();
        save.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.presets_button.popdown()
        ));
        self.presets_box.append(&save);
    }

    fn apply_preset(self: &Rc<Self>, preset: &Preset) {
        self.presets_button.popdown();
        self.generator().apply_settings(&preset.settings);
        self.seed.set_value(preset.seed as f64);
    }

    fn ask_preset_name(self: &Rc<Self>) {
        let entry = gtk::Entry::builder()
            .text(format!(
                "{} {}",
                self.generator().title(),
                self.seed_value()
            ))
            .activates_default(true)
            .build();
        let dialog = adw::AlertDialog::builder()
            .heading("Save Preset")
            .body("The seed and the generator's settings are saved. A preset with the same name is replaced.")
            .extra_child(&entry)
            .close_response("cancel")
            .default_response("save")
            .build();
        dialog.add_responses(&[("cancel", "_Cancel"), ("save", "_Save")]);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.connect_response(
            Some("save"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    let name = entry.text().trim().to_owned();
                    if name.is_empty() {
                        return;
                    }
                    let generator = this.generator();
                    let preset = Preset {
                        name,
                        seed: this.seed_value(),
                        settings: generator.settings(),
                    };
                    let result = this.store.borrow_mut().add(generator.id(), preset);
                    if let Err(e) = result {
                        this.toast(&format!("Could not save the presets: {e}"));
                    }
                    this.rebuild_presets();
                    this.page.rebuild_favourites();
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    // --- Saving and the wallpaper ----------------------------------------------------

    fn save(self: &Rc<Self>) {
        let Some(stem) = self.shown.borrow().as_ref().map(|s| s.stem.clone()) else {
            return;
        };
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        for (name, patterns) in [
            ("PNG picture", &["*.png"][..]),
            ("JPEG picture", &["*.jpg", "*.jpeg"]),
        ] {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(name));
            for pattern in patterns {
                filter.add_pattern(pattern);
            }
            filters.append(&filter);
        }
        let folder = self.folder.borrow().clone().or_else(|| {
            glib::user_special_dir(glib::UserDirectory::Pictures).map(gio::File::for_path)
        });
        let dialog = gtk::FileDialog::builder()
            .title("Save Picture")
            .initial_name(format!("{stem}.png"))
            .filters(&filters)
            .modal(true)
            .build();
        dialog.set_initial_folder(folder.as_ref());
        dialog.save(
            Some(&self.window),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |result| {
                    // An error here means the dialog was closed.
                    let Some(mut path) = result.ok().and_then(|file| file.path()) else {
                        return;
                    };
                    if path.extension().is_none() {
                        path.set_extension("png");
                    }
                    this.folder.replace(path.parent().map(gio::File::for_path));
                    this.write_picture(path, Event::Saved);
                }
            ),
        );
    }

    /// Render the shown picture at full size (or take it from the cache) and
    /// write it to `path`, on another thread; report with `done`.
    fn write_picture(&self, path: PathBuf, done: fn(Result<PathBuf, String>) -> Event) {
        let shown = self.shown.borrow();
        let Some(shown) = shown.as_ref() else {
            return;
        };
        let (job, key) = (shown.job.clone(), shown.key.clone());
        let (width, height, seed) = (shown.width, shown.height, shown.seed);
        let (events, cache) = (self.events.clone(), self.cache.clone());
        self.exporting.set(true);
        self.update_actions();
        std::thread::spawn(move || {
            let image = match cache.get(&key) {
                Some(picture) => picture.to_image(),
                None => match job(width, height, seed, None, &gloaming_core::Cancel::NEVER) {
                    Ok(image) => {
                        cache.put(&key, &Picture::from_image(&image));
                        image
                    }
                    Err(stop) => {
                        let message = match stop {
                            render::Stop::Failed(message) => message,
                            render::Stop::Cancelled => "the render was cancelled".into(),
                        };
                        let _ = events.send_blocking(done(Err(message)));
                        return;
                    }
                },
            };
            let result = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| save::save(&image, &path))
                .map(|()| path)
                .map_err(|e| e.to_string());
            let _ = events.send_blocking(done(result));
        });
    }

    /// Make the scene in the window the wallpaper. The background service
    /// renders it at the size of the screens, whatever size the preview has,
    /// and keeps it right from then on.
    fn set_wallpaper(self: &Rc<Self>) {
        let before = self.service.config().shown.map(|s| (s.key, s.made));
        self.service.use_scene(self.scene());
        let status = self.service.status();
        if status.rendering {
            self.awaiting.replace(Some(before));
            if let Some((w, h)) = status.native {
                self.toast(&format!(
                    "Rendering the wallpaper at {}…",
                    size::label(w, h)
                ));
            }
        } else if self.service.config().shown.is_some() {
            // It was there already (the same scene, or a day cycle made
            // before).
            self.toast("Wallpaper set");
            self.dev_report_wallpaper();
        }
    }

    /// The background service did something.
    fn wallpaper_changed(self: &Rc<Self>) {
        let Some(before) = self.awaiting.borrow().clone() else {
            return;
        };
        let status = self.service.status();
        let shown = self.service.config().shown;
        if let Some(error) = status.error {
            self.awaiting.replace(None);
            self.toast(&format!("Could not set the wallpaper: {error}"));
        } else if !status.rendering {
            self.awaiting.replace(None);
            if let Some(shown) = shown {
                self.toast(&format!("Wallpaper set: {}", shown.status_line()));
            }
            self.dev_report_wallpaper();
        } else if shown.as_ref().map(|s| (s.key.clone(), s.made)) != before
            && status.building.is_some()
        {
            // The picture for this moment is up; the day cycle follows.
            self.awaiting.replace(Some(shown.map(|s| (s.key, s.made))));
            self.toast("Wallpaper set; the day cycle is being built");
        }
    }

    /// With "When I Change the Scene" on, the wallpaper follows the
    /// controls, a little later than the preview does.
    fn scene_to_wallpaper_soon(self: &Rc<Self>) {
        if let Some(timer) = self.wallpaper_debounce.take() {
            timer.remove();
        }
        let cfg = self.service.config();
        if !(cfg.managing && cfg.on_change) {
            return;
        }
        let timer = glib::timeout_add_local_once(
            WALLPAPER_DEBOUNCE,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    this.wallpaper_debounce.take();
                    this.service.scene_changed(this.scene());
                }
            ),
        );
        self.wallpaper_debounce.replace(Some(timer));
    }

    // --- Day cycles ------------------------------------------------------------------

    /// Ask how to build a day cycle of the scene in the preview.
    fn ask_day_cycle(self: &Rc<Self>) {
        let (width, height, _) = self.picture_size();
        let Some(scene) = self
            .generator()
            .cycle_scene(width, height, self.seed_value())
        else {
            return;
        };
        if self.building.borrow().is_some() {
            return;
        }
        let dense = adw::SpinRow::with_range(0.0, 60.0, 5.0);
        dense.set_title("Extra Frames Every");
        dense.set_subtitle("Minutes, around sunrise and sunset; 0 for hourly only");
        dense.set_value(10.0);
        let format = adw::ComboRow::builder()
            .title("Format")
            .model(&gtk::StringList::new(&[
                "JPEG (about 2.5 MB a frame)",
                "PNG (about 16 MB a frame)",
            ]))
            .build();
        let (rise, set) = scene.daylight.unwrap_or(cycle::DEFAULT_DAYLIGHT);
        let clock = |hours: f64| cycle::clock((hours * 60.0).round() as u32);
        let sun = adw::ActionRow::builder()
            .title("Sun Times")
            .subtitle("Change them under Time of Day")
            .build();
        sun.add_suffix(&gtk::Label::new(Some(&format!(
            "{} – {}",
            clock(rise),
            clock(set)
        ))));
        let frames = adw::ActionRow::builder().title("Frames").build();
        let count = gtk::Label::new(None);
        frames.add_suffix(&count);
        let daylight = scene.daylight;
        let show_count = glib::clone!(
            #[weak]
            dense,
            #[weak]
            count,
            move || {
                let n = cycle::frame_times(daylight, dense.value().round() as u32).len();
                count.set_label(&n.to_string());
            }
        );
        show_count();
        dense.connect_value_notify(move |_| show_count());
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        for row in [
            dense.upcast_ref::<gtk::Widget>(),
            format.upcast_ref(),
            sun.upcast_ref(),
            frames.upcast_ref(),
        ] {
            list.append(row);
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Day Cycle")
            .body("Saves this scene for every hour of the day, at the size chosen under Picture, with a slideshow file GNOME can play. For a wallpaper that follows the clock by itself, use Background in the sidebar.")
            .extra_child(&list)
            .prefer_wide_layout(true)
            .close_response("cancel")
            .default_response("build")
            .build();
        dialog.add_responses(&[
            ("cancel", "_Cancel"),
            ("build", "_Choose Folder and Build…"),
        ]);
        dialog.set_response_appearance("build", adw::ResponseAppearance::Suggested);
        dialog.connect_response(
            Some("build"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    let format = if format.selected() == 0 {
                        save::FileFormat::Jpeg
                    } else {
                        save::FileFormat::Png
                    };
                    this.choose_cycle_folder(scene.clone(), dense.value().round() as u32, format);
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    /// Ask where the day cycle goes; it gets a folder of its own in there.
    fn choose_cycle_folder(
        self: &Rc<Self>,
        scene: gloaming_core::synth::Params,
        dense: u32,
        format: save::FileFormat,
    ) {
        let folder = self.folder.borrow().clone().or_else(|| {
            glib::user_special_dir(glib::UserDirectory::Pictures).map(gio::File::for_path)
        });
        let dialog = gtk::FileDialog::builder()
            .title("Folder for the Day Cycle")
            .accept_label("Build Here")
            .modal(true)
            .build();
        dialog.set_initial_folder(folder.as_ref());
        dialog.select_folder(
            Some(&self.window),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |result| {
                    // An error here means the dialog was closed.
                    let Some(folder) = result.ok().and_then(|file| file.path()) else {
                        return;
                    };
                    this.build_day_cycle(scene, dense, format, folder);
                }
            ),
        );
    }

    /// Build the day cycle on another thread, with a dialog that shows how
    /// far it is and can stop it.
    fn build_day_cycle(
        self: &Rc<Self>,
        scene: gloaming_core::synth::Params,
        dense: u32,
        format: save::FileFormat,
        folder: PathBuf,
    ) {
        if self.building.borrow().is_some() {
            return;
        }
        let name = format!(
            "{}-{}x{}",
            cycle::Cycle::default_name(&scene),
            scene.width,
            scene.height
        );
        let job = cycle::Cycle {
            dir: folder.join(&name),
            name,
            scene,
            dense,
            // The owner's usual cross-fade (`make-favorites.sh`).
            fade: cycle::Cycle::fade_from_minutes(1.0),
            window: None,
            format,
            right_half: true,
            jobs: render::variation_threads(),
            force: false,
        };

        let bar = gtk::ProgressBar::builder()
            .show_text(true)
            .text("Starting…")
            .build();
        let dialog = adw::AlertDialog::builder()
            .heading("Building Day Cycle")
            .body("Frames that are finished are kept if you stop.")
            .extra_child(&bar)
            .close_response("stop")
            .build();
        dialog.add_responses(&[("stop", "_Stop")]);
        let cancel = Arc::new(AtomicBool::new(false));
        dialog.connect_response(
            None,
            glib::clone!(
                #[strong]
                cancel,
                move |_, _| cancel.store(true, Ordering::Relaxed)
            ),
        );
        dialog.present(Some(&self.window));
        self.building.replace(Some(Building { dialog, bar }));

        // The renders for the screen would only compete with the frames.
        self.preview_pool.cancel();
        self.variations_pool.cancel();
        self.preview_key.replace(None);
        self.batch_key.replace(None);

        let events = self.events.clone();
        std::thread::spawn(move || {
            let progress = events.clone();
            let report = move |p: cycle::Progress| {
                let _ = progress.send_blocking(Event::CycleProgress {
                    done: p.done,
                    total: p.total,
                });
            };
            let cancel = gloaming_core::Cancel::new(&cancel);
            let result = match cycle::build(&job, &cancel, &report) {
                Ok(built) => Ok(Some(built)),
                Err(cycle::Error::Cancelled) => Ok(None),
                Err(e) => Err(e.to_string()),
            };
            let _ = events.send_blocking(Event::CycleDone(result));
        });
    }

    /// A day cycle is written: say where.
    fn use_day_cycle(self: &Rc<Self>, built: cycle::Built) {
        // Rendering for the screen was put aside while the frames were made.
        self.changed();
        let toast = adw::Toast::builder()
            .title(format!("{} saved, {} frames", built.title, built.frames))
            .button_label("Show in Files")
            .build();
        let window = self.window.clone();
        toast.connect_button_clicked(move |_| {
            gtk::FileLauncher::new(Some(&gio::File::for_path(&built.xml))).open_containing_folder(
                Some(&window),
                gio::Cancellable::NONE,
                |_| (),
            );
        });
        self.toasts.add_toast(toast);
    }

    // --- Dialogs ---------------------------------------------------------------------

    fn about(&self) {
        adw::AboutDialog::builder()
            .application_name("Gloaming")
            .application_icon(crate::APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .comments("Seeded wallpapers for wide desktops")
            .developer_name("Jan Visser")
            .license_type(gtk::License::Gpl30)
            .build()
            .present(Some(&self.window));
    }

    fn shortcuts(&self) {
        let dialog = adw::ShortcutsDialog::new();
        let section = adw::ShortcutsSection::new(None);
        for (title, accelerator) in [
            ("Save the picture", "<Control>s"),
            ("Random seed", "<Control>r"),
            ("Show variations", "<Control>g"),
            ("Actual size", "<Control>1"),
            ("Quit", "<Control>q"),
        ] {
            section.add(adw::ShortcutsItem::new(title, accelerator));
        }
        dialog.add(section);
        dialog.present(Some(&self.window));
    }

    // --- Remembering the last settings --------------------------------------------------

    /// Set the controls as they were when the window was last closed.
    fn restore(self: &Rc<Self>) {
        let Some(state) = State::load() else {
            return;
        };
        for generator in &self.generators {
            if let Some(settings) = state.settings.get(generator.id()) {
                generator.apply_settings(settings);
            }
        }
        if let Some(index) = self
            .generators
            .iter()
            .position(|g| g.id() == state.generator)
        {
            self.sidebar.set_selected(index as u32);
        }
        let limit = |v: u32| f64::from(v.clamp(size::MIN, size::MAX));
        self.custom_width.set_value(limit(state.custom_width));
        self.custom_height.set_value(limit(state.custom_height));
        if state.size_name.is_empty() {
            // Written before the list followed the screens: a position.
            let old = ["screens", "7680x2160", "3840x2160", "5120x1440", "custom"];
            self.select_size(old[(state.size as usize).min(old.len() - 1)]);
        } else {
            self.select_size(&state.size_name);
        }
        self.seed.set_value(state.seed.clamp(0, MAX_SEED) as f64);
        self.dividers_button.set_active(state.show_dividers);
        self.folder
            .replace(state.folder.as_deref().map(gio::File::for_path));
        if state.window_width > 0 && state.window_height > 0 {
            self.window
                .set_default_size(state.window_width, state.window_height);
        }
        if state.maximized {
            self.window.maximize();
        }
    }

    /// Write the controls down for the next start.
    fn remember(&self) {
        let (window_width, window_height) = self.window.default_size();
        let state = State {
            generator: self.generator().id().to_owned(),
            seed: self.seed_value(),
            size: 0,
            size_name: self.choice().name(),
            custom_width: self.custom_width.value().round() as u32,
            custom_height: self.custom_height.value().round() as u32,
            show_dividers: self.dividers_button.is_active(),
            settings: self
                .generators
                .iter()
                .map(|g| (g.id().to_owned(), g.settings()))
                .collect(),
            window_width,
            window_height,
            maximized: self.window.is_maximized(),
            folder: self.folder.borrow().as_ref().and_then(|f| f.path()),
        };
        if let Err(e) = state.save() {
            eprintln!("gloaming: could not remember the settings: {e}");
        }
    }

    // --- Development aids --------------------------------------------------------------

    fn apply_dev_state(self: &Rc<Self>) {
        let (preset, variations) = {
            let dev = self.dev.borrow();
            (dev.preset.clone(), dev.variations)
        };
        let generator = self.dev.borrow().generator.clone();
        let show_background = generator.as_deref() == Some("background");
        if let Some(index) =
            generator.and_then(|id| self.generators.iter().position(|g| g.id() == id))
        {
            self.sidebar.set_selected(index as u32);
        }
        if let Some(name) = preset {
            match self
                .generator()
                .favourites()
                .into_iter()
                .find(|p| p.name == name)
            {
                Some(preset) => self.apply_preset(&preset),
                None => eprintln!("GLOAMING_PRESET: no favourite called {name:?}"),
            }
        }
        if let Some(size) = self.dev.borrow().size.clone() {
            self.select_size(&size);
        }
        if self.dev.borrow().zoom {
            self.zoom_button.set_active(true);
        }
        if variations {
            self.variations_button.set_active(true);
        }
        if show_background {
            self.sidebar.set_selected(self.generators.len() as u32);
        }
    }

    /// After a scripted wallpaper test: print what the settings say now, and
    /// quit.
    fn dev_report_wallpaper(&self) {
        if !self.dev.borrow().report {
            return;
        }
        let app = self.window.application();
        let service = self.service.clone();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let settings = gio::Settings::new("org.gnome.desktop.background");
            for key in ["picture-uri", "picture-uri-dark", "picture-options"] {
                println!("{key}: {}", settings.string(key));
            }
            if let Some(shown) = service.config().shown {
                println!("shown: {}", shown.status_line());
                println!("file: {} ({})", shown.file.display(), shown.file.exists());
            }
            println!("keeps running: {}", service.keeps_running());
            if let Some(app) = app {
                app.quit();
            }
        });
    }

    /// Everything on screen is rendered: take the screenshot that was asked
    /// for, if any.
    fn settled(self: &Rc<Self>) {
        let test = self.dev.borrow_mut().test.take();
        if let Some(test) = test {
            // Scripted wallpaper tests must never reach the real desktop.
            if !dev::test_allowed() {
                eprintln!(
                    "GLOAMING_TEST needs GSETTINGS_BACKEND=memory or keyfile (or GLOAMING_LIVE=yes)"
                );
                self.window.application().inspect(|app| app.quit());
                return;
            }
            self.dev.borrow_mut().report = true;
            match test.as_str() {
                "wallpaper" => self.set_wallpaper(),
                "cycle" => {
                    self.service.update(|cfg| {
                        cfg.time_of_day = true;
                        cfg.prerendered = true;
                    });
                    self.set_wallpaper();
                }
                // The service runs by itself; the window is only open.
                "background" => self.dev.borrow_mut().report = false,
                other => eprintln!("GLOAMING_TEST: unknown test {other:?}"),
            }
            return;
        }
        let Some(path) = self.dev.borrow_mut().screenshot.take() else {
            return;
        };
        // Give the new picture a moment to reach the screen.
        glib::timeout_add_local_once(
            Duration::from_millis(600),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move || {
                    match dev::screenshot(this.window.upcast_ref(), &path) {
                        Ok(()) => println!("screenshot: {}", path.display()),
                        Err(e) => eprintln!("screenshot: {e}"),
                    }
                    if let Some(app) = this.window.application() {
                        app.quit();
                    }
                }
            ),
        );
    }
}
