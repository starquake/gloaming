//! The Background page: when Gloaming renders the wallpaper, what it
//! renders, and what is on the desktop now. Everything here only reads and
//! changes the background service's settings; the service does the rest.

use crate::config::{self, Config, Mode, RandomChoice};
use crate::generators::{self, widgets::title_case};
use crate::service::Service;
use crate::size;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How the wallpaper goes with the clock, in the order of the list.
const TIMES: [&str; 3] = ["Fixed", "Live", "Day Cycle"];

const MODES: [(Mode, &str); 3] = [
    (Mode::Scene, "One Scene"),
    (Mode::Random, "Random from My Choices"),
    (Mode::Favourites, "Rotate Favourites"),
];

/// A tick box for one name of a list of options.
struct Tick {
    generator: &'static str,
    key: &'static str,
    name: &'static str,
    button: gtk::CheckButton,
}

/// One list of options (a generator's themes, say) in the random choices.
struct OptionRow {
    generator: &'static str,
    key: &'static str,
    count: usize,
    row: adw::ActionRow,
}

pub struct Page {
    /// The whole page, with its own header bar.
    pub root: adw::ToolbarView,
    /// Put in the header by the window: shows the generators again when the
    /// sidebar is folded away.
    pub header: adw::HeaderBar,
    service: Rc<Service>,
    /// Set while the controls are filled in from the settings, so that
    /// does not count as the user changing them.
    filling: Cell<bool>,

    managing: adw::SwitchRow,
    current: adw::ActionRow,
    new_pick: gtk::Button,
    build: adw::ActionRow,
    bar: gtk::ProgressBar,

    on_screens: adw::SwitchRow,
    /// Fixed, live, or a day cycle: the one place that says how the
    /// wallpaper goes with the clock.
    time: adw::ComboRow,
    daily: adw::SwitchRow,
    on_change: adw::SwitchRow,

    mode: adw::ComboRow,
    scene: adw::ActionRow,
    random_group: adw::PreferencesGroup,
    generators: Vec<(&'static str, adw::ExpanderRow)>,
    options: Vec<OptionRow>,
    ticks: Vec<Tick>,
    favourites_group: adw::PreferencesGroup,
    favourites: RefCell<Vec<(String, adw::ActionRow, gtk::CheckButton)>>,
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

/// "All", or the ticked names.
fn ticked_text(ticked: &[String], count: usize) -> String {
    if ticked.is_empty() || ticked.len() >= count {
        "All".to_owned()
    } else {
        let names: Vec<String> = ticked.iter().map(|n| title_case(n)).collect();
        names.join(", ")
    }
}

pub fn build(service: &Rc<Service>) -> Rc<Page> {
    // --- The wallpaper now ------------------------------------------------------
    let managing = adw::SwitchRow::builder()
        .title("Gloaming Makes the Wallpaper")
        .build();
    let current = adw::ActionRow::builder().title("Now Showing").build();
    current.add_css_class("property");
    let new_pick = gtk::Button::builder()
        .label("New Picture")
        .valign(gtk::Align::Center)
        .build();
    current.add_suffix(&new_pick);
    let bar = gtk::ProgressBar::builder()
        .valign(gtk::Align::Center)
        .width_request(160)
        .build();
    let stop = gtk::Button::builder()
        .label("Stop")
        .valign(gtk::Align::Center)
        .build();
    let build = adw::ActionRow::builder()
        .title("Building Day Cycle")
        .build();
    build.add_suffix(&bar);
    build.add_suffix(&stop);
    let now_group = adw::PreferencesGroup::builder().title("Wallpaper").build();
    now_group.add(&managing);
    now_group.add(&current);
    now_group.add(&build);

    // --- When ---------------------------------------------------------------------
    let switch = |title: &str, subtitle: &str| {
        adw::SwitchRow::builder()
            .title(title)
            .subtitle(subtitle)
            .build()
    };
    let on_screens = switch(
        "When Screens Change",
        "A new picture at the size of the screens that are connected",
    );
    let time = adw::ComboRow::builder()
        .title("Time of Day")
        .model(&gtk::StringList::new(&TIMES))
        .build();
    let daily = switch("Every Day", "A new pick after midnight");
    let on_change = switch(
        "When I Change the Scene",
        "Changes in the window go straight to the wallpaper",
    );
    let when_group = adw::PreferencesGroup::builder()
        .title("When to Render a New One")
        .description("Set as Wallpaper always does")
        .build();
    when_group.add(&on_screens);
    when_group.add(&daily);
    when_group.add(&on_change);

    // --- What ---------------------------------------------------------------------
    let titles: Vec<&str> = MODES.iter().map(|(_, title)| *title).collect();
    let mode = adw::ComboRow::builder()
        .title("Show")
        .model(&gtk::StringList::new(&titles))
        .build();
    let scene = adw::ActionRow::builder()
        .title("Scene")
        .subtitle_lines(2)
        .build();
    scene.add_css_class("property");
    let what_group = adw::PreferencesGroup::builder()
        .title("What to Render")
        .build();
    what_group.add(&mode);
    what_group.add(&scene);
    what_group.add(&time);

    let random_group = adw::PreferencesGroup::builder()
        .title("Choices")
        .description("Each new picture picks a generator and a seed by itself. The other settings are the ones last used in the window.")
        .build();
    let mut generator_rows = Vec::new();
    let mut options = Vec::new();
    let mut ticks = Vec::new();
    for kind in generators::kinds() {
        let expander = adw::ExpanderRow::builder()
            .title(kind.title)
            .show_enable_switch(true)
            .build();
        for group in (kind.options)() {
            let list = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(6)
                .margin_end(6)
                .build();
            for name in &group.names {
                let button = gtk::CheckButton::with_label(&title_case(name));
                list.append(&button);
                ticks.push(Tick {
                    generator: kind.id,
                    key: group.key,
                    name,
                    button,
                });
            }
            let choose = gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .tooltip_text(format!("Choose {}", group.title))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .popover(&gtk::Popover::builder().child(&list).build())
                .build();
            let row = adw::ActionRow::builder().title(group.title).build();
            row.add_css_class("property");
            row.add_suffix(&choose);
            row.set_activatable_widget(Some(&choose));
            expander.add_row(&row);
            options.push(OptionRow {
                generator: kind.id,
                key: group.key,
                count: group.names.len(),
                row,
            });
        }
        random_group.add(&expander);
        generator_rows.push((kind.id, expander));
    }

    let favourites_group = adw::PreferencesGroup::builder()
        .title("Favourites")
        .description("The ticked ones take turns, in this order. With none ticked, all of them do.")
        .build();

    let page = adw::PreferencesPage::new();
    for group in [
        &now_group,
        &what_group,
        &when_group,
        &random_group,
        &favourites_group,
    ] {
        page.add(group);
    }
    let header = adw::HeaderBar::builder()
        .title_widget(&adw::WindowTitle::new("Background", ""))
        .build();
    let root = adw::ToolbarView::builder().content(&page).build();
    root.add_top_bar(&header);

    let this = Rc::new(Page {
        root,
        header,
        service: service.clone(),
        filling: Cell::new(false),
        managing,
        current,
        new_pick,
        build,
        bar,
        on_screens,
        time,
        daily,
        on_change,
        mode,
        scene,
        random_group,
        generators: generator_rows,
        options,
        ticks,
        favourites_group,
        favourites: RefCell::default(),
    });
    this.rebuild_favourites();
    this.connect(&stop);
    this.fill();
    service.connect_changed(Rc::new(glib::clone!(
        #[weak]
        this,
        move || this.fill()
    )));
    this
}

impl Page {
    fn connect(self: &Rc<Self>, stop: &gtk::Button) {
        let this = self;
        // A switch that sets one field of the settings.
        let field = |row: &adw::SwitchRow, set: fn(&mut Config, bool)| {
            row.connect_active_notify(glib::clone!(
                #[weak]
                this,
                move |row| {
                    let on = row.is_active();
                    this.change(|cfg| set(cfg, on));
                }
            ));
        };
        field(&this.on_screens, |cfg, on| cfg.on_screens = on);
        field(&this.daily, |cfg, on| cfg.daily = on);
        field(&this.on_change, |cfg, on| cfg.on_change = on);
        this.managing.connect_active_notify(glib::clone!(
            #[weak]
            this,
            move |row| {
                if !this.filling.get() {
                    this.service.set_managing(row.is_active());
                }
            }
        ));
        this.time.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |row| {
                let selected = row.selected();
                this.change(|cfg| {
                    cfg.time_of_day = selected > 0;
                    cfg.prerendered = selected == 2;
                });
            }
        ));
        this.mode.connect_selected_notify(glib::clone!(
            #[weak]
            this,
            move |row| {
                let mode = MODES[(row.selected() as usize).min(MODES.len() - 1)].0;
                this.change(|cfg| cfg.mode = mode);
            }
        ));
        this.new_pick.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.service.new_pick()
        ));
        stop.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| this.service.stop_build()
        ));
        for (id, expander) in &this.generators {
            let id = *id;
            expander.connect_enable_expansion_notify(glib::clone!(
                #[weak]
                this,
                move |row| {
                    let enabled = row.enables_expansion();
                    this.change(|cfg| {
                        cfg.random.entry(id.to_owned()).or_default().enabled = enabled
                    });
                }
            ));
        }
        for tick in &this.ticks {
            let (generator, key) = (tick.generator, tick.key);
            tick.button.connect_toggled(glib::clone!(
                #[weak]
                this,
                move |_| {
                    let ticked = this.ticked(generator, key);
                    this.change(|cfg| {
                        let choice: &mut RandomChoice =
                            cfg.random.entry(generator.to_owned()).or_default();
                        choice.allowed.insert(key.to_owned(), ticked);
                    });
                }
            ));
        }
    }

    /// The ticked names of one list of options.
    fn ticked(&self, generator: &str, key: &str) -> Vec<String> {
        self.ticks
            .iter()
            .filter(|t| t.generator == generator && t.key == key && t.button.is_active())
            .map(|t| t.name.to_owned())
            .collect()
    }

    /// The user changed a control.
    fn change(self: &Rc<Self>, change: impl FnOnce(&mut Config)) {
        if !self.filling.get() {
            self.service.update(change);
        }
    }

    /// List the presets again: the built-in ones and the user's own.
    pub fn rebuild_favourites(self: &Rc<Self>) {
        for (_, row, _) in self.favourites.take() {
            self.favourites_group.remove(&row);
        }
        let rows = config::favourites()
            .into_iter()
            .map(|favourite| {
                let check = gtk::CheckButton::builder()
                    .valign(gtk::Align::Center)
                    .build();
                let row = adw::ActionRow::builder()
                    .title(&favourite.name)
                    .subtitle(&favourite.origin)
                    .build();
                row.add_prefix(&check);
                row.set_activatable_widget(Some(&check));
                check.connect_toggled(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |_| {
                        let ticked: Vec<String> = this
                            .favourites
                            .borrow()
                            .iter()
                            .filter(|(_, _, check)| check.is_active())
                            .map(|(key, _, _)| key.clone())
                            .collect();
                        this.change(|cfg| cfg.favourites = ticked);
                    }
                ));
                self.favourites_group.add(&row);
                (favourite.key, row, check)
            })
            .collect();
        self.favourites.replace(rows);
        self.fill();
    }

    /// Show the settings and what the service is doing.
    fn fill(&self) {
        self.filling.set(true);
        let cfg = self.service.config();
        let status = self.service.status();

        // The wallpaper now
        self.managing.set_active(cfg.managing);
        self.managing.set_subtitle(&match status.native {
            Some((w, h)) if status.portal => format!(
                "At {}, the largest screen; the desktop shows it on every screen",
                size::label(w, h)
            ),
            Some((w, h)) => format!("At {}, the size of your screens", size::label(w, h)),
            None => String::new(),
        });
        let subtitle = match (&cfg.shown, cfg.managing) {
            (_, false) if cfg.shown.is_some() => {
                "Another wallpaper was chosen. Switch on above, or use Set as Wallpaper.".to_owned()
            }
            (_, false) => "Use Set as Wallpaper in the window to start".to_owned(),
            (Some(shown), true) => {
                let mut text = format!("{} · made {}", shown.status_line(), made_text(shown.made));
                if status.rendering && status.building.is_none() {
                    text += " · rendering a new one…";
                }
                text
            }
            (None, true) if status.rendering => "Rendering…".to_owned(),
            (None, true) if cfg.mode == Mode::Scene && cfg.scene.is_none() => {
                "Use Set as Wallpaper in the window to choose the scene".to_owned()
            }
            (None, true) => "Nothing yet".to_owned(),
        };
        self.current
            .set_subtitle(&match (&status.error, cfg.managing) {
                (Some(error), true) => format!("{subtitle}\nCould not finish: {error}"),
                _ => subtitle,
            });
        self.new_pick
            .set_visible(cfg.managing && cfg.mode != Mode::Scene);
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

        // When
        self.on_screens.set_active(cfg.on_screens);
        self.time
            .set_selected(match (cfg.time_of_day, cfg.prerendered) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            });
        self.time
            .set_subtitle(match (cfg.time_of_day, cfg.prerendered) {
                (false, _) => "The picture as the scene has it; it does not change with the clock",
                (true, false) if status.power_saver => {
                    "Synthwave follows the clock: a new picture every hour while the computer saves power"
                }
                (true, false) => {
                    "Synthwave follows the clock: a new picture every 10 minutes while Gloaming runs"
                }
                (true, true) => {
                    "Synthwave follows the clock: a whole day made in advance (a few minutes), played by GNOME with cross-fades"
                }
            });
        self.daily.set_active(cfg.daily);
        self.daily.set_sensitive(cfg.mode != Mode::Scene);
        self.daily.set_subtitle(match cfg.mode {
            Mode::Scene => "One scene stays the same; choose random or favourites below",
            Mode::Random => "A new random picture after midnight",
            Mode::Favourites => "The next favourite after midnight",
        });
        self.on_change.set_active(cfg.on_change);
        self.on_change.set_sensitive(cfg.mode == Mode::Scene);

        // What
        let selected = MODES.iter().position(|(m, _)| *m == cfg.mode).unwrap_or(0);
        self.mode.set_selected(selected as u32);
        self.scene.set_visible(cfg.mode == Mode::Scene);
        self.scene.set_subtitle(&match &cfg.scene {
            Some(scene) => format!(
                "{}\nSet as Wallpaper in the window chooses another",
                scene.label()
            ),
            None => "Set as Wallpaper in the window chooses it".to_owned(),
        });
        self.random_group.set_visible(cfg.mode == Mode::Random);
        for (id, expander) in &self.generators {
            let enabled = cfg.random.get(*id).is_none_or(|c| c.enabled);
            expander.set_enable_expansion(enabled);
        }
        let none = Vec::new();
        let allowed = |generator: &str, key: &str| {
            cfg.random
                .get(generator)
                .and_then(|c| c.allowed.get(key))
                .unwrap_or(&none)
        };
        for tick in &self.ticks {
            let list = allowed(tick.generator, tick.key);
            tick.button.set_active(list.iter().any(|n| n == tick.name));
        }
        for option in &self.options {
            let list = allowed(option.generator, option.key);
            option.row.set_subtitle(&ticked_text(list, option.count));
        }
        self.favourites_group
            .set_visible(cfg.mode == Mode::Favourites);
        for (key, _, check) in self.favourites.borrow().iter() {
            check.set_active(cfg.favourites.contains(key));
        }
        self.filling.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticked_names_read_as_a_list_or_all() {
        let names =
            |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };
        assert_eq!(ticked_text(&[], 4), "All");
        assert_eq!(ticked_text(&names(&["city", "drive"]), 4), "City, Drive");
        assert_eq!(ticked_text(&names(&["a", "b"]), 2), "All");
    }
}
