//! The editor: one generator's scene, with the preview in the middle and
//! the settings on the right. It is opened from the gallery (New, or Edit on
//! a tile) and gives a scene back to it ("Use as Wallpaper", "Save to
//! Gallery"), or exports it as a picture or a day cycle at any size.
//!
//! The preview always shows the wallpaper at the size the background
//! service renders it for the screens. Everything specific to a generator
//! comes through the [`Generator`] trait.

use crate::cache::Cache;
use crate::config::{self, Scene};
use crate::generators::{self, Generator};
use crate::presets::{Preset, Store};
use crate::preview::Preview;
use crate::render::{self, Deliver, Event, Job, Picture, Pool, Task};
use crate::saving::{self, Answer, Plan};
use crate::service::Service;
use crate::size::{self, Choice};
use crate::state::State;
use adw::prelude::*;
use gloaming_core::{cycle, save};
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Pause between the last change to a control and the start of a render.
const DEBOUNCE: Duration = Duration::from_millis(150);
/// Thumbnails in the variations grid, and how many go on a line.
const VARIATIONS: i64 = 12;
const VARIATION_COLUMNS: i32 = 3;
/// Width of a thumbnail's draft render in pixels.
const THUMB_WIDTH: u32 = 768;
/// Preview drafts are rendered in steps of this many pixels wide, so a
/// slightly resized window still finds its pictures in the cache.
const DRAFT_STEP: u32 = 480;
const MAX_SEED: i64 = 999_999_999;

/// What an action of the editor does.
type Handler = fn(&Rc<Editor>);
/// The preview's size when the screens are not known.
const FALLBACK_SIZE: (u32, u32) = (7680, 2160);

pub(crate) use crate::saving::Origin;

/// The picture in the preview, and how to render it at full size.
struct Shown {
    /// File name without extension.
    stem: String,
    job: Job,
    seed: i64,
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

/// The size pictures and day cycles are exported at, by name (as
/// [`Choice::name`]) and the custom size.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ExportSize {
    pub(crate) name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Default for ExportSize {
    fn default() -> Self {
        ExportSize {
            name: "screens".into(),
            width: 7680,
            height: 2160,
        }
    }
}

/// The rows that choose an export size: the list of sizes, and a width and
/// height for a size of your own.
struct SizeRows {
    list: adw::ComboRow,
    width: adw::SpinRow,
    height: adw::SpinRow,
    choices: Vec<Choice>,
    screens: Option<size::Screens>,
}

impl SizeRows {
    fn new(remembered: &ExportSize) -> Rc<SizeRows> {
        let screens = size::screens();
        let choices = size::choices(screens.as_ref());
        let labels: Vec<String> = choices.iter().map(|c| c.label(screens.as_ref())).collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        let list = adw::ComboRow::builder()
            .title("Size")
            .model(&gtk::StringList::new(&labels))
            .build();
        let custom = |title: &str, value: u32| {
            let row = adw::SpinRow::with_range(f64::from(size::MIN), f64::from(size::MAX), 1.0);
            row.set_title(title);
            row.set_numeric(true);
            row.set_value(f64::from(value.clamp(size::MIN, size::MAX)));
            row
        };
        let rows = Rc::new(SizeRows {
            list,
            width: custom("Width", remembered.width),
            height: custom("Height", remembered.height),
            choices,
            screens,
        });
        if let Some(index) = size::find(&rows.choices, &remembered.name) {
            rows.list.set_selected(index as u32);
        }
        rows.show_custom();
        let weak = Rc::downgrade(&rows);
        rows.list.connect_selected_notify(move |_| {
            if let Some(rows) = weak.upgrade() {
                rows.show_custom();
            }
        });
        rows
    }

    fn choice(&self) -> Choice {
        self.choices
            .get(self.list.selected() as usize)
            .cloned()
            .unwrap_or(Choice::Screens)
    }

    fn show_custom(&self) {
        let custom = self.choice() == Choice::Custom;
        self.width.set_visible(custom);
        self.height.set_visible(custom);
    }

    fn add_to(&self, list: &gtk::ListBox) {
        list.append(&self.list);
        list.append(&self.width);
        list.append(&self.height);
    }

    fn size(&self) -> (u32, u32) {
        match self.choice() {
            Choice::Screens => self
                .screens
                .as_ref()
                .map_or(FALLBACK_SIZE, |s| (s.width, s.height)),
            Choice::Screen(w, h) | Choice::Fixed(w, h, _) => (w, h),
            Choice::Custom => (
                self.width.value().round() as u32,
                self.height.value().round() as u32,
            ),
        }
    }

    fn remembered(&self) -> ExportSize {
        ExportSize {
            name: self.choice().name(),
            width: self.width.value().round() as u32,
            height: self.height.value().round() as u32,
        }
    }
}

fn boxed_list() -> gtk::ListBox {
    gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build()
}

pub(crate) struct Editor {
    pub(crate) page: adw::NavigationPage,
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
    /// The view buttons in the header, and the bar that has them instead
    /// in a narrow window.
    view_buttons: gtk::Box,
    settings_toggle: gtk::ToggleButton,
    /// The icon and label of "Use as Wallpaper"; only the icon when narrow.
    wallpaper_label: adw::ButtonContent,
    content_view: adw::ToolbarView,
    split: adw::OverlaySplitView,
    grid: gtk::Grid,
    grid_scroll: gtk::ScrolledWindow,
    range: gtk::Label,
    seed: adw::SpinRow,
    generator_box: gtk::Box,
    /// The window's actions that belong to the editor, by name.
    actions: Vec<gio::SimpleAction>,

    generators: Vec<Rc<dyn Generator>>,
    current: Cell<usize>,
    origin: RefCell<Origin>,
    /// The scene as it was opened or last saved: anything else is a change
    /// that has not been saved.
    saved: RefCell<Option<Scene>>,
    /// The editor is the page on screen.
    open: Cell<bool>,
    /// The wallpaper size for the screens, and where they meet.
    native: Cell<(u32, u32)>,
    dividers: RefCell<Vec<f64>>,
    folder: RefCell<Option<gio::File>>,
    export_size: RefCell<ExportSize>,

    events: async_channel::Sender<Event>,
    preview_pool: Pool,
    variations_pool: Pool,
    debounce: RefCell<Option<glib::SourceId>>,
    next_id: Cell<u64>,
    /// The preview render that is wanted, and what it was asked for.
    preview_id: Cell<u64>,
    preview_key: RefCell<Option<String>>,
    pending: RefCell<Option<Shown>>,
    /// A full-size render for export is running.
    exporting: Cell<bool>,
    service: Rc<Service>,
    /// The day cycle being built: its progress dialog and its stop flag.
    building: RefCell<Option<Building>>,
    cache: Arc<Cache>,
    shown: RefCell<Option<Shown>>,
    /// The same for the variations grid.
    batch_id: Cell<u64>,
    batch_key: RefCell<Option<String>>,
    thumbs: RefCell<Vec<Thumb>>,

    /// A preset was saved: the gallery lists them again.
    on_saved: RefCell<Option<Rc<dyn Fn()>>>,
    /// Back to the gallery ("Use as Wallpaper" is done, or Back).
    on_done: RefCell<Option<Rc<dyn Fn()>>>,
    /// Called once when the picture on screen is rendered.
    settled: RefCell<Option<Box<dyn FnOnce()>>>,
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

/// Build the editor for `window`; it is shown by pushing [`Editor::page`].
pub(crate) fn build(
    window: &adw::ApplicationWindow,
    toasts: &adw::ToastOverlay,
    service: &Rc<Service>,
    cache: &Arc<Cache>,
) -> Rc<Editor> {
    let (events, inbox) = async_channel::unbounded();
    let this = Rc::new(Editor::new(window, toasts, service, cache, events));
    this.connect();
    this.update_size();
    this.select_generator(0);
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

impl Editor {
    fn new(
        window: &adw::ApplicationWindow,
        toasts: &adw::ToastOverlay,
        service: &Rc<Service>,
        cache: &Arc<Cache>,
        events: async_channel::Sender<Event>,
    ) -> Editor {
        // --- The preview and the variations -----------------------------------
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
        let previous = icon_button("go-previous-symbolic", "Previous seeds");
        previous.set_action_name(Some("win.previous-variations"));
        let next = icon_button("go-next-symbolic", "Next seeds");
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
        let grid_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&grid)
            .build();
        let variations_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        variations_page.append(&pager);
        variations_page.append(&grid_scroll);

        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        stack.add_named(&preview_page, Some("preview"));
        stack.add_named(&variations_page, Some("variations"));

        // --- The header -------------------------------------------------------------
        let title = adw::WindowTitle::new("", "");
        let variations_button = gtk::ToggleButton::builder()
            .child(
                &adw::ButtonContent::builder()
                    .icon_name("view-grid-symbolic")
                    .label("_Variations")
                    .use_underline(true)
                    .build(),
            )
            .tooltip_text("Show a run of seeds")
            .build();
        let dividers_button = icon_toggle("view-dual-symbolic", "Show where the screens meet");
        dividers_button.set_active(true);
        let zoom_button = icon_toggle("zoom-original-symbolic", "Actual size");
        let view_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        view_buttons.append(&variations_button);
        view_buttons.append(&dividers_button);
        view_buttons.append(&zoom_button);
        // The same buttons for the bar at the bottom of a narrow window.
        let bottom = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(6)
            .halign(gtk::Align::Center)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        for (button, icon) in [
            (&variations_button, "view-grid-symbolic"),
            (&dividers_button, "view-dual-symbolic"),
            (&zoom_button, "zoom-original-symbolic"),
        ] {
            let twin = gtk::ToggleButton::builder()
                .icon_name(icon)
                .tooltip_text(button.tooltip_text().unwrap_or_default())
                .build();
            twin.bind_property("active", button, "active")
                .bidirectional()
                .sync_create()
                .build();
            bottom.append(&twin);
        }
        let settings_toggle = icon_toggle("sidebar-show-right-symbolic", "Settings");
        let settings_twin = icon_toggle("sidebar-show-right-symbolic", "Settings");
        settings_twin
            .bind_property("active", &settings_toggle, "active")
            .bidirectional()
            .sync_create()
            .build();
        bottom.append(&settings_twin);
        let menu = gio::Menu::new();
        menu.append(Some("_Save to Gallery…"), Some("win.save-to-gallery"));
        menu.append(Some("_Export Picture…"), Some("win.export"));
        menu.append(Some("Export _Day Cycle…"), Some("win.export-cycle"));
        let own = gio::Menu::new();
        own.append(
            Some("De_lete from Gallery"),
            Some("win.delete-from-gallery"),
        );
        menu.append_section(None, &own);
        let menu_button = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text("Save and export")
            .menu_model(&menu)
            .build();
        let wallpaper_label = adw::ButtonContent::builder()
            .icon_name("preferences-desktop-wallpaper-symbolic")
            .label("_Use as Wallpaper")
            .use_underline(true)
            .build();
        let wallpaper_button = gtk::Button::builder()
            .child(&wallpaper_label)
            .tooltip_text("Save to the gallery and put it on the desktop")
            .action_name("win.use-wallpaper")
            .build();
        // A back button of its own: the header bar's goes while there are
        // changes (the page cannot be popped then), and this one asks.
        let back = icon_button("go-previous-symbolic", "Back");
        back.set_action_name(Some("win.leave-editor"));
        back.update_property(&[gtk::accessible::Property::Label("Back")]);
        let content_header = adw::HeaderBar::builder()
            .title_widget(&title)
            .show_back_button(false)
            .build();
        content_header.pack_start(&back);
        content_header.pack_start(&view_buttons);
        content_header.pack_end(&settings_toggle);
        content_header.pack_end(&menu_button);
        content_header.pack_end(&wallpaper_button);
        let content_view = adw::ToolbarView::builder()
            .content(&stack)
            .reveal_bottom_bars(false)
            .build();
        content_view.add_top_bar(&content_header);
        content_view.add_bottom_bar(&bottom);

        // --- The settings -----------------------------------------------------------
        let seed = adw::SpinRow::with_range(0.0, MAX_SEED as f64, 1.0);
        seed.set_title("Seed");
        seed.set_numeric(true);
        let random = icon_button("media-playlist-shuffle-symbolic", "Random seed");
        random.set_valign(gtk::Align::Center);
        random.add_css_class("flat");
        random.set_action_name(Some("win.random-seed"));
        seed.add_prefix(&random);
        let picture_group = adw::PreferencesGroup::builder().title("Picture").build();
        picture_group.add(&seed);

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
        let settings_header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("Settings", ""))
            .show_back_button(false)
            .build();
        let settings_view = adw::ToolbarView::builder()
            .content(&settings_scroll)
            .build();
        settings_view.add_top_bar(&settings_header);

        let split = adw::OverlaySplitView::builder()
            .sidebar_position(gtk::PackType::End)
            .sidebar(&settings_view)
            .content(&content_view)
            .min_sidebar_width(340.0)
            .max_sidebar_width(400.0)
            .sidebar_width_fraction(0.3)
            .build();
        split
            .bind_property("show-sidebar", &settings_toggle, "active")
            .bidirectional()
            .sync_create()
            .build();
        let page = adw::NavigationPage::builder()
            .tag("editor")
            .title("Editor")
            .child(&split)
            .build();

        let actions = [
            "random-seed",
            "zoom",
            "variations",
            "previous-variations",
            "next-variations",
            "use-wallpaper",
            "save-to-gallery",
            "export",
            "export-cycle",
            "delete-from-gallery",
            "leave-editor",
        ]
        .map(|name| {
            let action = gio::SimpleAction::new(name, None);
            action.set_enabled(false);
            window.add_action(&action);
            action
        })
        .to_vec();

        Editor {
            page,
            window: window.clone(),
            toasts: toasts.clone(),
            title,
            stack,
            preview,
            busy,
            busy_label,
            variations_button,
            dividers_button,
            zoom_button,
            view_buttons,
            settings_toggle,
            wallpaper_label,
            content_view,
            split,
            grid,
            grid_scroll,
            range,
            seed,
            generator_box,
            actions,
            generators: generators::all(),
            current: Cell::new(0),
            origin: RefCell::new(Origin::New),
            saved: RefCell::default(),
            open: Cell::new(false),
            native: Cell::new(FALLBACK_SIZE),
            dividers: RefCell::default(),
            folder: RefCell::default(),
            export_size: RefCell::default(),
            preview_pool: Pool::new(1, &events, cache),
            variations_pool: Pool::new(render::variation_threads(), &events, cache),
            events,
            debounce: RefCell::default(),
            next_id: Cell::new(1),
            preview_id: Cell::new(0),
            preview_key: RefCell::default(),
            pending: RefCell::default(),
            exporting: Cell::new(false),
            service: service.clone(),
            building: RefCell::default(),
            cache: cache.clone(),
            shown: RefCell::default(),
            batch_id: Cell::new(0),
            batch_key: RefCell::default(),
            thumbs: RefCell::default(),
            on_saved: RefCell::default(),
            on_done: RefCell::default(),
            settled: RefCell::default(),
        }
    }

    /// Wire the controls to the editor's state.
    fn connect(self: &Rc<Self>) {
        let this = self;
        this.seed.connect_value_notify(glib::clone!(
            #[weak]
            this,
            move |_| this.changed()
        ));
        for generator in &this.generators {
            let weak = Rc::downgrade(this);
            generator.connect_changed(Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.changed();
                }
            }));
        }
        // New screens: the preview follows the size the wallpaper is made at.
        this.service.connect_changed(Rc::new(glib::clone!(
            #[weak]
            this,
            move || this.update_size()
        )));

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

        let handlers: [(&str, Handler); 11] = [
            ("random-seed", |this| {
                this.seed
                    .set_value(f64::from(rand::random_range(0..1_000_000)));
            }),
            ("zoom", |this| {
                this.zoom_button.set_active(!this.zoom_button.is_active());
            }),
            ("variations", |this| {
                this.variations_button
                    .set_active(!this.variations_button.is_active());
            }),
            ("previous-variations", |this| this.step_seed(-VARIATIONS)),
            ("next-variations", |this| this.step_seed(VARIATIONS)),
            ("use-wallpaper", |this| this.use_as_wallpaper()),
            ("save-to-gallery", |this| this.save_to_gallery()),
            ("export", |this| this.ask_export()),
            ("export-cycle", |this| this.ask_day_cycle()),
            ("delete-from-gallery", |this| this.delete_from_gallery()),
            ("leave-editor", |this| this.leave_editor()),
        ];
        for (name, f) in handlers {
            if let Some(action) = this.action(name) {
                action.connect_activate(glib::clone!(
                    #[weak]
                    this,
                    move |_, _| f(&this)
                ));
            }
        }

        // Escape, Alt+Left and the back mouse button go back as on any
        // page. While there are changes the page cannot be popped, so the
        // navigation view leaves them alone; they ask here instead. The
        // window sees them first, so only those meant for the editor
        // itself count, not those in a menu or a dialog over it.
        let ask = glib::clone!(
            #[weak]
            this,
            #[upgrade_or]
            false,
            move || {
                if this.is_dirty() && this.has_input() {
                    this.leave_editor();
                    true
                } else {
                    false
                }
            }
        );
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.set_propagation_phase(gtk::PropagationPhase::Capture);
        let key_ask = ask.clone();
        let action = gtk::CallbackAction::new(move |_, _| {
            if key_ask() {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        for trigger in ["Escape", "<Alt>Left"] {
            shortcuts.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(trigger),
                Some(action.clone()),
            ));
        }
        this.window.add_controller(shortcuts);
        let back_button = gtk::GestureClick::builder()
            .button(8)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        back_button.connect_pressed(move |gesture, _, _, _| {
            if ask() {
                gesture.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        this.window.add_controller(back_button);
    }

    /// The keyboard is the editor's: it is on screen, and the focus is in
    /// it, not in a menu or a dialog.
    fn has_input(&self) -> bool {
        if !self.open.get() || !self.page.is_mapped() {
            return false;
        }
        match RootExt::focus(&self.window) {
            Some(focus) => {
                focus.is_ancestor(&self.page)
                    && focus.native().as_ref() == Some(self.window.upcast_ref::<gtk::Native>())
            }
            None => self.window.visible_dialog().is_none(),
        }
    }

    fn action(&self, name: &str) -> Option<&gio::SimpleAction> {
        self.actions.iter().find(|a| a.name() == name)
    }

    /// Put a bar (a banner) under the header bar of the picture.
    pub(crate) fn add_top_bar(&self, bar: &impl IsA<gtk::Widget>) {
        self.content_view.add_top_bar(bar);
    }

    /// In a narrower window the settings slide over the preview.
    pub(crate) fn collapse_on(&self, breakpoint: &adw::Breakpoint) {
        breakpoint.add_setter(&self.split, "collapsed", Some(&true.to_value()));
    }

    /// In a very narrow one the view buttons and the settings button move
    /// to a bar at the bottom, and "Use as Wallpaper" is its icon (with its
    /// tooltip).
    pub(crate) fn narrow_on(&self, breakpoint: &adw::Breakpoint) {
        breakpoint.add_setter(&self.wallpaper_label, "label", Some(&"".to_value()));
        breakpoint.add_setter(&self.view_buttons, "visible", Some(&false.to_value()));
        breakpoint.add_setter(&self.settings_toggle, "visible", Some(&false.to_value()));
        breakpoint.add_setter(
            &self.content_view,
            "reveal-bottom-bars",
            Some(&true.to_value()),
        );
    }

    /// Show or hide the settings (F9).
    pub(crate) fn toggle_pane(&self) {
        self.split.set_show_sidebar(!self.split.shows_sidebar());
    }

    /// When a preset is saved, so the gallery can list it.
    pub(crate) fn connect_saved(&self, f: Rc<dyn Fn()>) {
        self.on_saved.replace(Some(f));
    }

    /// When "Use as Wallpaper" is done.
    pub(crate) fn connect_done(&self, f: Rc<dyn Fn()>) {
        self.on_done.replace(Some(f));
    }

    /// Call `f` once, when the picture on screen is rendered.
    pub(crate) fn connect_settled(&self, f: impl FnOnce() + 'static) {
        self.settled.replace(Some(Box::new(f)));
    }

    // --- Opening and leaving --------------------------------------------------------

    /// Show a generator, with a preset's settings and seed or as it was
    /// left. The page is pushed by the window.
    pub(crate) fn open(self: &Rc<Self>, generator: &str, preset: Option<&Preset>, origin: Origin) {
        let Some(index) = self.generators.iter().position(|g| g.id() == generator) else {
            return;
        };
        self.select_generator(index);
        if let Some(preset) = preset {
            self.generator().apply_settings(&preset.settings);
            self.seed.set_value(preset.seed.clamp(0, MAX_SEED) as f64);
        }
        self.origin.replace(origin);
        self.saved.replace(Some(self.scene()));
        self.open.set(true);
        self.update_actions();
        self.changed();
    }

    /// The scene differs from the one opened or last saved.
    pub(crate) fn is_dirty(&self) -> bool {
        self.open.get() && self.saved.borrow().as_ref() != Some(&self.scene())
    }

    /// Forget the changes: the scene as it is counts as saved.
    fn forget_changes(&self) {
        self.saved.replace(Some(self.scene()));
        self.update_dirty();
    }

    /// While there are changes the page cannot be popped by a gesture or a
    /// shortcut (Back asks first), and an unchanged wallpaper of your own
    /// has nothing to save to the gallery.
    fn update_dirty(&self) {
        let dirty = self.is_dirty();
        self.page.set_can_pop(!dirty);
        if let Some(action) = self.action("save-to-gallery") {
            let own = self.origin.borrow().own().is_some();
            action.set_enabled(self.open.get() && (dirty || !own));
        }
    }

    /// Back to the gallery; with changes that are not saved, ask first.
    pub(crate) fn leave_editor(self: &Rc<Self>) {
        let back = glib::clone!(
            #[weak(rename_to = this)]
            self,
            move || this.done()
        );
        self.confirm_discard(back);
    }

    /// Call `then` when there is nothing to lose, or once "Discard Changes?"
    /// is answered with Discard.
    pub(crate) fn confirm_discard(self: &Rc<Self>, then: impl Fn() + 'static) {
        if !self.is_dirty() {
            then();
            return;
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Discard Changes?")
            .body(saving::discard_body(&self.origin.borrow()))
            .close_response("cancel")
            .default_response("cancel")
            .build();
        dialog.add_responses(&[("cancel", "_Cancel"), ("discard", "_Discard")]);
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.connect_response(
            Some("discard"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    this.forget_changes();
                    then();
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    fn done(&self) {
        if let Some(f) = self.on_done.borrow().clone() {
            f();
        }
    }

    /// The editor is no longer on screen: stop rendering for it.
    pub(crate) fn leave(&self) {
        self.open.set(false);
        if let Some(timer) = self.debounce.take() {
            timer.remove();
        }
        self.preview_pool.cancel();
        self.variations_pool.cancel();
        self.preview_key.replace(None);
        self.batch_key.replace(None);
        self.update_actions();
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

    /// Follow the size the background service renders the wallpaper at.
    fn update_size(self: &Rc<Self>) {
        let native = self.service.status().native.unwrap_or(FALLBACK_SIZE);
        // Lines where screens meet, when one picture covers all of them.
        let dividers = match size::screens() {
            Some(s) if (s.width, s.height) == native => s.dividers,
            _ => Vec::new(),
        };
        let changed = native != self.native.get() || dividers != *self.dividers.borrow();
        self.native.set(native);
        self.dividers.replace(dividers);
        if changed && self.open.get() {
            self.changed();
        }
    }

    /// Everything that decides the pictures except the seed.
    fn scene_key(&self) -> String {
        let (w, h) = self.native.get();
        let generator = self.generator();
        format!("{}|{}|{w}x{h}", generator.id(), generator.settings())
    }

    /// What the current view should be showing: the picture, and for the
    /// preview whether it is wanted at full size.
    fn wanted_key(&self) -> String {
        let key = format!("{}|{}", self.scene_key(), self.seed_value());
        if !self.in_variations() && self.preview.is_zoomed() {
            format!("{key}|full")
        } else {
            key
        }
    }

    fn in_variations(&self) -> bool {
        self.variations_button.is_active()
    }

    fn select_generator(self: &Rc<Self>, index: usize) {
        if index == self.current.get() && self.generator_box.first_child().is_some() {
            return;
        }
        self.current.set(index);
        while let Some(child) = self.generator_box.first_child() {
            self.generator_box.remove(&child);
        }
        for group in self.generator().groups() {
            self.generator_box.append(&group);
        }
        self.page.set_title(self.generator().title());
        let seeded = self.generator().uses_seed();
        self.seed.set_visible(seeded);
        self.variations_button.set_sensitive(seeded);
        if !seeded {
            self.variations_button.set_active(false);
        }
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
        if !self.open.get() {
            return;
        }
        self.update_dirty();
        let (w, h) = self.native.get();
        let seed = self.seed_value();
        self.title.set_title(self.generator().title());
        let mut subtitle = Vec::new();
        if let Origin::Own(name) = &*self.origin.borrow() {
            subtitle.push(name.clone());
        }
        subtitle.push(size::label(w, h));
        if self.generator().uses_seed() {
            subtitle.push(format!("Seed {seed}"));
        }
        self.title.set_subtitle(&subtitle.join(" · "));
        self.range.set_label(&format!(
            "Seeds {seed} – {}",
            (seed + VARIATIONS - 1).min(MAX_SEED)
        ));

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
        let (width, height) = self.native.get();
        let seed = self.seed_value();
        let generator = self.generator().clone();
        let job = generator.job();
        let settings = generator.settings();
        let id = self.take_id();
        let key = self.wanted_key();
        let name = |seed: i64, draft: Option<u32>| {
            render::cache_key(generator.id(), &settings, (width, height), seed, draft)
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
                    saved: None,
                    deliver: Deliver::Thumb { batch: id, index },
                })
                .collect();
            self.variations_pool.replace(tasks);
        } else {
            // At actual size every pixel shows, so that needs the real thing.
            let draft = if self.preview.is_zoomed() || !generator.has_draft() {
                None
            } else {
                self.draft_width(width)
            };
            self.preview_id.set(id);
            self.preview_key.replace(Some(key));
            self.pending.replace(Some(Shown {
                stem: generator.file_stem(seed),
                job: job.clone(),
                seed,
            }));
            self.preview_pool.replace(vec![Task {
                job,
                width,
                height,
                seed,
                draft,
                key: name(seed, draft),
                saved: None,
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

    /// Enable the editor's actions for what it can do now.
    fn update_actions(&self) {
        let ready = self.shown.borrow().is_some();
        let exporting = self.exporting.get();
        self.busy.set_visible(!ready || exporting);
        self.busy_label.set_label(if exporting {
            "Rendering at full size…"
        } else {
            "Rendering…"
        });
        let open = self.open.get();
        let seeded = self.generator().uses_seed();
        let (w, h) = self.native.get();
        let cycles = self
            .generator()
            .cycle_scene(w, h, self.seed_value())
            .is_some();
        for action in &self.actions {
            let enabled = open
                && match action.name().as_str() {
                    "random-seed" | "variations" | "previous-variations" | "next-variations" => {
                        seeded
                    }
                    "export" => ready && !exporting,
                    "export-cycle" => cycles,
                    "delete-from-gallery" => self.origin.borrow().own().is_some(),
                    _ => true,
                };
            action.set_enabled(enabled);
        }
        self.update_dirty();
    }

    fn on_event(self: &Rc<Self>, event: Event) {
        match event {
            Event::Preview { id, picture } => {
                if id != self.preview_id.get() {
                    return; // an older render that finished anyway
                }
                self.preview.set_dividers(self.dividers.borrow().clone());
                self.shown.replace(self.pending.take());
                let (w, h) = self.native.get();
                self.preview.set_picture(picture.texture(), w, h);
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
                    Ok(Some(built)) => self.day_cycle_saved(built),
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
                    .map_or_default(|n| n.to_string_lossy().into_owned());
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

    fn settled(&self) {
        if let Some(f) = self.settled.take() {
            f();
        }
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
                    .tooltip_text(format!("Open seed {seed}"))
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
        let (width, height) = self.native.get();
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
                let (width, height) = self.native.get();
                self.preview.set_dividers(self.dividers.borrow().clone());
                self.preview.set_picture(texture, width, height);
            }
            self.preview_key.replace(None);
        }
        self.variations_button.set_active(false);
        self.seed.set_value(seed as f64);
    }

    // --- The gallery -----------------------------------------------------------------

    /// The name a new wallpaper gets without asking: from the scene
    /// ("Synthwave City 7", or "… 2").
    fn new_name(&self, store: &Store) -> String {
        store.free_name(self.generator().id(), &self.scene().label())
    }

    /// Save the scene as one of the user's presets, under `name` (replacing
    /// one of that name). Its key, or `None` when it could not be saved.
    fn save_preset(&self, name: &str) -> Option<String> {
        let generator = self.generator();
        let preset = Preset {
            name: name.to_owned(),
            seed: self.seed_value(),
            settings: generator.settings(),
        };
        if let Err(e) = Store::load().add(generator.id(), preset) {
            self.toast(&format!("Could not save the presets: {e}"));
            return None;
        }
        self.origin.replace(Origin::Own(name.to_owned()));
        self.saved.replace(Some(self.scene()));
        self.update_actions();
        if let Some(f) = self.on_saved.borrow().clone() {
            f();
        }
        Some(config::preset_key(generator.id(), true, name))
    }

    /// Save the scene to the gallery and make it the wallpaper now, as a
    /// click on its tile would; then back to the gallery. One of your own
    /// that was changed is replaced or saved as a new one, as you choose;
    /// unchanged, it is only shown.
    fn use_as_wallpaper(self: &Rc<Self>) {
        let show = |this: &Rc<Self>, key: &str| {
            this.service.show(key);
            this.done();
        };
        // The plan first: the origin is not borrowed while saving.
        let plan = saving::plan(&self.origin.borrow(), self.is_dirty());
        match plan {
            Plan::Keep(name) => show(
                self,
                &config::preset_key(self.generator().id(), true, &name),
            ),
            Plan::SaveNew => {
                if let Some(key) = self.save_preset(&self.new_name(&Store::load())) {
                    show(self, &key);
                }
            }
            Plan::Ask(name) => self.ask_save_changes(&name, move |this, key, _| show(this, key)),
        }
    }

    /// "Save to Gallery": a new wallpaper or a built-in one's copy asks for
    /// a name; one of your own that was changed is replaced or saved as a
    /// new one, as you choose. (Unchanged, the action is off.)
    fn save_to_gallery(self: &Rc<Self>) {
        // The plan first: the origin is not borrowed while saving.
        let plan = saving::plan(&self.origin.borrow(), self.is_dirty());
        match plan {
            Plan::Keep(_) => (),
            Plan::SaveNew => self.ask_name(),
            Plan::Ask(name) => self.ask_save_changes(&name, |this, _, answer| {
                let name = this.origin.borrow().own().unwrap_or_default().to_owned();
                this.changed();
                this.toast(&match answer {
                    Answer::Replace => format!("Saved the changes to “{name}”"),
                    Answer::SaveAsNew => format!("Saved to the gallery as “{name}”"),
                });
            }),
        }
    }

    /// "Save Changes?" for your own wallpaper `name`: Save as New (the
    /// default) keeps it and saves the scene under the next free name,
    /// Replace saves over it, Cancel saves nothing. After a save, `then`
    /// gets the key of the wallpaper saved and the answer.
    fn ask_save_changes(
        self: &Rc<Self>,
        name: &str,
        then: impl Fn(&Rc<Self>, &str, Answer) + 'static,
    ) {
        let dialog = adw::AlertDialog::builder()
            .heading("Save Changes?")
            .body(saving::save_changes_body(name))
            .close_response("cancel")
            .default_response("new")
            .build();
        dialog.add_responses(&[
            ("cancel", "_Cancel"),
            ("replace", "_Replace"),
            ("new", "Save as _New"),
        ]);
        dialog.set_response_appearance("replace", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("new", adw::ResponseAppearance::Suggested);
        let name = name.to_owned();
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    let answer = match response {
                        "replace" => Answer::Replace,
                        "new" => Answer::SaveAsNew,
                        _ => return,
                    };
                    let id = this.generator().id();
                    let store = Store::load();
                    let old_label = this.saved.borrow().as_ref().map(Scene::label);
                    let new_label = this.scene().label();
                    let target = saving::target(
                        answer,
                        &store.names(id),
                        &name,
                        old_label.as_deref().unwrap_or(&new_label),
                        &new_label,
                    );
                    let Some(key) = this.save_preset(&target) else {
                        return;
                    };
                    if answer == Answer::Replace {
                        this.service.preset_changed(&key);
                    }
                    then(&this, &key, answer);
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    /// "Delete from Gallery", for one of your own presets: the same as
    /// Delete on its tile (which asks first, and goes back to the gallery).
    fn delete_from_gallery(&self) {
        let Some(name) = self.origin.borrow().own().map(str::to_owned) else {
            return;
        };
        let key = config::preset_key(self.generator().id(), true, &name);
        let _ =
            WidgetExt::activate_action(&self.window, "win.delete-tile", Some(&key.to_variant()));
    }

    /// "Save to Gallery" for a new wallpaper or a built-in one's copy: ask
    /// for a name, and save the scene as a preset.
    fn ask_name(self: &Rc<Self>) {
        let entry = gtk::Entry::builder()
            .text(self.new_name(&Store::load()))
            .activates_default(true)
            .build();
        let dialog = adw::AlertDialog::builder()
            .heading("Save to Gallery")
            .body("The seed and the generator’s settings are saved as one of your own wallpapers. One with the same name is replaced.")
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
                    if let Some(key) = this.save_preset(&name) {
                        this.service.preset_changed(&key);
                        this.changed();
                        this.toast(&format!("Saved to the gallery as “{name}”"));
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    // --- Exporting ---------------------------------------------------------------------

    fn initial_folder(&self) -> Option<gio::File> {
        self.folder.borrow().clone().or_else(|| {
            glib::user_special_dir(glib::UserDirectory::Pictures).map(gio::File::for_path)
        })
    }

    /// "Export Picture": the size, then the file.
    fn ask_export(self: &Rc<Self>) {
        if self.shown.borrow().is_none() {
            return;
        }
        let rows = SizeRows::new(&self.export_size.borrow());
        let list = boxed_list();
        rows.add_to(&list);
        let dialog = adw::AlertDialog::builder()
            .heading("Export Picture")
            .body("The scene in the editor as a PNG or JPEG file, at any size.")
            .extra_child(&list)
            .close_response("cancel")
            .default_response("choose")
            .build();
        dialog.add_responses(&[("cancel", "_Cancel"), ("choose", "_Choose File…")]);
        dialog.set_response_appearance("choose", adw::ResponseAppearance::Suggested);
        dialog.connect_response(
            Some("choose"),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, _| {
                    this.export_size.replace(rows.remembered());
                    this.choose_file(rows.size());
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    fn choose_file(self: &Rc<Self>, size: (u32, u32)) {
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
        let dialog = gtk::FileDialog::builder()
            .title("Export Picture")
            .initial_name(format!("{stem}-{}x{}.png", size.0, size.1))
            .filters(&filters)
            .modal(true)
            .build();
        dialog.set_initial_folder(self.initial_folder().as_ref());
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
                    this.write_picture(path, size);
                }
            ),
        );
    }

    /// Render the scene in the preview at `size` (or take it from the
    /// cache) and write it to `path`, on another thread.
    fn write_picture(&self, path: PathBuf, (width, height): (u32, u32)) {
        let shown = self.shown.borrow();
        let Some(shown) = shown.as_ref() else {
            return;
        };
        let generator = self.generator();
        let key = render::cache_key(
            generator.id(),
            &generator.settings(),
            (width, height),
            shown.seed,
            None,
        );
        let (job, seed) = (shown.job.clone(), shown.seed);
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
                        let _ = events.send_blocking(Event::Saved(Err(message)));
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
            let _ = events.send_blocking(Event::Saved(result));
        });
    }

    /// Ask how to build a day cycle of the scene in the editor.
    fn ask_day_cycle(self: &Rc<Self>) {
        if self.building.borrow().is_some() {
            return;
        }
        let Some(scene) = self.generator().cycle_scene(1, 1, self.seed_value()) else {
            return;
        };
        let rows = SizeRows::new(&self.export_size.borrow());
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
        let (rise, set) = scene.daylight().unwrap_or(cycle::DEFAULT_DAYLIGHT);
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
        let daylight = scene.daylight();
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
        let list = boxed_list();
        rows.add_to(&list);
        for row in [
            dense.upcast_ref::<gtk::Widget>(),
            format.upcast_ref(),
            sun.upcast_ref(),
            frames.upcast_ref(),
        ] {
            list.append(row);
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Export Day Cycle")
            .body("Saves this scene for every hour of the day, with a slideshow file GNOME can play. For a wallpaper that follows the clock by itself, choose Day Cycle in the gallery instead.")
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
                    this.export_size.replace(rows.remembered());
                    let (width, height) = rows.size();
                    let seed = this.seed_value();
                    if let Some(scene) = this.generator().cycle_scene(width, height, seed) {
                        this.choose_cycle_folder(scene, dense.value().round() as u32, format);
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    /// Ask where the day cycle goes; it gets a folder of its own in there.
    fn choose_cycle_folder(
        self: &Rc<Self>,
        scene: cycle::Scene,
        dense: u32,
        format: save::FileFormat,
    ) {
        let dialog = gtk::FileDialog::builder()
            .title("Folder for the Day Cycle")
            .accept_label("Build Here")
            .modal(true)
            .build();
        dialog.set_initial_folder(self.initial_folder().as_ref());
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
                    this.folder.replace(Some(gio::File::for_path(&folder)));
                    this.build_day_cycle(scene, dense, format, &folder);
                }
            ),
        );
    }

    /// Build the day cycle on another thread, with a dialog that shows how
    /// far it is and can stop it.
    fn build_day_cycle(
        self: &Rc<Self>,
        scene: cycle::Scene,
        dense: u32,
        format: save::FileFormat,
        folder: &Path,
    ) {
        if self.building.borrow().is_some() {
            return;
        }
        let (width, height) = scene.size();
        let name = format!("{}-{width}x{height}", cycle::Cycle::default_name(&scene));
        // The dialogs before this were modal: the controls are as they were.
        let generator = self.generator();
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
            finish: generator.kind().finishes_of(&generator.settings()),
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
    fn day_cycle_saved(self: &Rc<Self>, built: cycle::Built) {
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

    // --- Remembering the last settings --------------------------------------------------

    /// Set the controls as they were when the window was last closed.
    pub(crate) fn restore(self: &Rc<Self>, state: &State) {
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
            self.select_generator(index);
        }
        if !state.size_name.is_empty() {
            self.export_size.replace(ExportSize {
                name: state.size_name.clone(),
                width: state.custom_width,
                height: state.custom_height,
            });
        }
        self.seed.set_value(state.seed.clamp(0, MAX_SEED) as f64);
        self.dividers_button.set_active(state.show_dividers);
        self.folder
            .replace(state.folder.as_deref().map(gio::File::for_path));
    }

    /// Write the controls down for the next start.
    pub(crate) fn remember(&self, state: &mut State) {
        let export = self.export_size.borrow();
        self.generator().id().clone_into(&mut state.generator);
        state.seed = self.seed_value();
        state.size_name.clone_from(&export.name);
        state.custom_width = export.width;
        state.custom_height = export.height;
        state.show_dividers = self.dividers_button.is_active();
        state.settings = self
            .generators
            .iter()
            .map(|g| (g.id().to_owned(), g.settings()))
            .collect();
        state.folder = self.folder.borrow().as_ref().and_then(FileExt::path);
    }

    // --- Development aids --------------------------------------------------------------

    /// Start at actual size, or in the variations grid.
    pub(crate) fn dev_view(&self, zoom: bool, variations: bool) {
        if zoom {
            self.zoom_button.set_active(true);
        }
        if variations {
            self.variations_button.set_active(true);
        }
    }

    /// "Use as Wallpaper", for a scripted test.
    pub(crate) fn dev_use_as_wallpaper(self: &Rc<Self>) {
        self.use_as_wallpaper();
    }

    /// Open one of the export dialogs, for a screenshot.
    pub(crate) fn dev_dialog(self: &Rc<Self>, which: &str) {
        match which {
            "export" => self.ask_export(),
            "cycle" => self.ask_day_cycle(),
            "save" => self.ask_name(),
            "delete" => self.delete_from_gallery(),
            _ => eprintln!("GLOAMING_DIALOG: no editor dialog called {which:?}"),
        }
    }
}
