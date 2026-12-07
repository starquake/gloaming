//! Small pieces the generators' settings share.

use adw::prelude::*;

/// "ridges" -> "Ridges".
pub fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a list shows for "let the seed choose".
pub const SEED_PICKS: &str = "The Seed Picks";

/// A row with a slider on the right.
pub fn scale_row(
    title: &str,
    min: f64,
    max: f64,
    step: f64,
    page: f64,
) -> (adw::ActionRow, gtk::Scale) {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
    scale.set_increments(step, page);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk::PositionType::Left);
    scale.set_digits(2);
    scale.set_hexpand(true);
    scale.set_width_request(190);
    scale.set_valign(gtk::Align::Center);
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&scale);
    row.set_activatable_widget(Some(&scale));
    (row, scale)
}

/// A row to choose one of `names`, shown with a capital. `first` is an
/// extra entry before them (such as [`SEED_PICKS`]).
pub fn choice_row(title: &str, first: Option<&str>, names: &[&str]) -> adw::ComboRow {
    let mut titles: Vec<String> = first.iter().map(|s| (*s).to_owned()).collect();
    titles.extend(names.iter().map(|n| title_case(n)));
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(&titles))
        .build()
}

/// A row for a whole number.
pub fn number_row(title: &str, min: u32, max: u32, value: u32) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(f64::from(min), f64::from(max), 1.0);
    row.set_title(title);
    row.set_numeric(true);
    row.set_value(f64::from(value));
    row
}

/// A group of switches with "All" and "None" in its header. `items` are
/// titles with an optional explanation.
pub fn switch_group(
    title: &str,
    items: &[(String, &str)],
) -> (adw::PreferencesGroup, Vec<adw::SwitchRow>) {
    let group = adw::PreferencesGroup::builder().title(title).build();
    let rows: Vec<adw::SwitchRow> = items
        .iter()
        .map(|(title, subtitle)| {
            let row = adw::SwitchRow::builder()
                .title(title)
                .subtitle(*subtitle)
                .build();
            group.add(&row);
            row
        })
        .collect();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for (label, on) in [("All", true), ("None", false)] {
        let button = gtk::Button::builder()
            .label(label)
            .css_classes(["flat"])
            .build();
        let rows = rows.clone();
        button.connect_clicked(move |_| {
            for row in &rows {
                row.set_active(on);
            }
        });
        buttons.append(&button);
    }
    group.set_header_suffix(Some(&buttons));
    (group, rows)
}

/// Calls every listener; what a generator's controls report changes to.
#[derive(Default)]
pub struct Listeners(std::cell::RefCell<Vec<std::rc::Rc<dyn Fn()>>>);

impl Listeners {
    pub fn add(&self, f: std::rc::Rc<dyn Fn()>) {
        self.0.borrow_mut().push(f);
    }

    pub fn emit(&self) {
        let listeners = self.0.borrow().clone();
        for f in listeners {
            f();
        }
    }
}

// --- Time of day ------------------------------------------------------------------

/// The shortest day in the Netherlands, as in `make-favorites.sh`.
const SHORTEST_DAY: (u32, u32) = (8 * 60 + 45, 16 * 60 + 29);

/// The time-of-day settings of a generator that has one. Stored flattened
/// into the generator's settings: `time_of_day`, `hour`, `custom_sun_times`,
/// `sunrise`, `sunset`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Clock {
    /// Off is the generator's classic light, which is not any hour.
    pub time_of_day: bool,
    pub hour: f64,
    /// Off uses the default sun times (about 06:45 and 19:30).
    pub custom_sun_times: bool,
    /// Minutes after midnight.
    pub sunrise: u32,
    pub sunset: u32,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            time_of_day: false,
            hour: 16.5,
            custom_sun_times: false,
            sunrise: SHORTEST_DAY.0,
            sunset: SHORTEST_DAY.1,
        }
    }
}

impl Clock {
    /// The hour, if one is set.
    pub fn hour(&self) -> Option<f64> {
        self.time_of_day.then_some(self.hour)
    }

    /// The own sun times, whether or not an hour is set: a wallpaper that
    /// follows the clock uses them too.
    pub fn sun_times(&self) -> Option<(f64, f64)> {
        // Hours plus minutes over sixty, the way `--daylight 08:45-16:29` is
        // read, so the picture matches the command line to the last bit.
        let hours = |minutes: u32| f64::from(minutes / 60) + f64::from(minutes % 60) / 60.0;
        self.custom_sun_times
            .then(|| (hours(self.sunrise), hours(self.sunset)))
    }

    /// The sun times for a picture at the hour set (none without one).
    pub fn daylight(&self) -> Option<(f64, f64)> {
        self.sun_times().filter(|_| self.time_of_day)
    }

    /// The same at another hour.
    pub fn at(&self, hour: f64) -> Clock {
        Clock {
            time_of_day: true,
            hour,
            ..self.clone()
        }
    }
}

pub fn clock(minutes: f64) -> String {
    let m = minutes.round() as i64;
    format!("{:02}:{:02}", m.div_euclid(60), m.rem_euclid(60))
}

pub fn parse_clock(text: &str) -> Option<f64> {
    let (h, m) = text.trim().split_once(':').unwrap_or((text.trim(), "0"));
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then(|| f64::from(h * 60 + m))
}

/// A row for a time of day, in steps of five minutes.
fn clock_row(title: &str, minutes: u32) -> adw::SpinRow {
    // synthgen wants sunrise and sunset between 03:30 and 23:00.
    let row = adw::SpinRow::with_range(215.0, 1375.0, 1.0);
    row.set_title(title);
    row.adjustment().set_page_increment(60.0);
    row.adjustment().set_step_increment(5.0);
    row.set_numeric(false);
    row.set_width_chars(5);
    row.connect_output(|row| {
        row.set_text(&clock(row.value()));
        true
    });
    row.connect_input(|row| Some(parse_clock(&row.text()).ok_or(())));
    row.set_value(f64::from(minutes));
    row
}

const TIME_HINT: &str =
    "With Live or Day Cycle chosen in the gallery, the wallpaper’s hour comes from the clock";

/// The Time of Day group: Set the Hour (with the hour), Own Sun Times,
/// Sunrise and Sunset.
pub struct TimeOfDay {
    pub group: adw::PreferencesGroup,
    time: adw::ExpanderRow,
    hour: gtk::Scale,
    custom_sun: adw::SwitchRow,
    sunrise: adw::SpinRow,
    sunset: adw::SpinRow,
}

impl TimeOfDay {
    /// `what`: what the hour changes, for the Set the Hour row.
    pub fn new(what: &str) -> TimeOfDay {
        let defaults = Clock::default();
        let time = adw::ExpanderRow::builder()
            .title("Set the Hour")
            .subtitle(what)
            .show_enable_switch(true)
            .enable_expansion(false)
            .build();
        let (hour_row, hour) = scale_row("Hour", 0.0, 24.0, 0.25, 1.0);
        hour.set_format_value_func(|_, v| clock(v * 60.0));
        for h in [0.0, 6.0, 12.0, 18.0, 24.0] {
            hour.add_mark(h, gtk::PositionType::Bottom, None);
        }
        let custom_sun = adw::SwitchRow::builder()
            .title("Own Sun Times")
            .subtitle("Otherwise sunrise 06:45, sunset 19:30. Also for a wallpaper that follows the clock.")
            .build();
        let sunrise = clock_row("Sunrise", defaults.sunrise);
        let sunset = clock_row("Sunset", defaults.sunset);
        time.add_row(&hour_row);
        // The sun times are not part of the hour: a wallpaper that follows
        // the clock (Live or Day Cycle in the gallery) uses them whatever
        // hour is set here.
        let group = adw::PreferencesGroup::builder()
            .title("Time of Day")
            .description(TIME_HINT)
            .build();
        group.add(&time);
        group.add(&custom_sun);
        group.add(&sunrise);
        group.add(&sunset);
        let this = TimeOfDay {
            group,
            time,
            hour,
            custom_sun,
            sunrise,
            sunset,
        };
        this.write(&defaults);
        this
    }

    pub fn read(&self) -> Clock {
        Clock {
            time_of_day: self.time.enables_expansion(),
            hour: self.hour.value(),
            custom_sun_times: self.custom_sun.is_active(),
            sunrise: self.sunrise.value().round() as u32,
            sunset: self.sunset.value().round() as u32,
        }
    }

    pub fn write(&self, c: &Clock) {
        self.time.set_enable_expansion(c.time_of_day);
        self.hour.set_value(c.hour);
        self.custom_sun.set_active(c.custom_sun_times);
        // Widen the limits first so either order of the two values fits.
        self.sunrise.adjustment().set_upper(1375.0);
        self.sunset.adjustment().set_lower(215.0);
        self.sunrise.set_value(f64::from(c.sunrise));
        self.sunset.set_value(f64::from(c.sunset));
        self.sync();
    }

    /// Whether the scene has a time of day; without one the controls are
    /// greyed out and `why` says so.
    pub fn set_available(&self, yes: bool, why: &str) {
        self.group.set_sensitive(yes);
        self.group
            .set_description(Some(if yes { TIME_HINT } else { why }));
    }

    /// Sunrise comes before sunset, and the sun times only show when they
    /// are used.
    pub fn sync(&self) {
        self.sunrise
            .adjustment()
            .set_upper(self.sunset.value() - 5.0);
        self.sunset
            .adjustment()
            .set_lower(self.sunrise.value() + 5.0);
        let custom = self.custom_sun.is_active();
        self.sunrise.set_visible(custom);
        self.sunset.set_visible(custom);
    }

    /// Call `f` whenever one of the controls changes.
    pub fn connect_changed(&self, f: impl Fn() + Clone + 'static) {
        let g = f.clone();
        self.time.connect_enable_expansion_notify(move |_| g());
        let g = f.clone();
        self.hour.connect_value_changed(move |_| g());
        let g = f.clone();
        self.custom_sun.connect_active_notify(move |_| g());
        let g = f.clone();
        self.sunrise.connect_value_notify(move |_| g());
        self.sunset.connect_value_notify(move |_| f());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text() {
        assert_eq!(clock(525.0), "08:45");
        assert_eq!(parse_clock("16:29"), Some(989.0));
        assert_eq!(parse_clock(" 7 "), Some(420.0));
        assert_eq!(parse_clock("25:00"), None);
        assert_eq!(parse_clock("soon"), None);
    }

    #[test]
    fn sun_times_follow_the_switches() {
        let mut c = Clock {
            custom_sun_times: true,
            ..Clock::default()
        };
        assert_eq!(c.hour(), None);
        assert_eq!(c.daylight(), None, "no hour, no sun times for the picture");
        assert_eq!(c.sun_times(), Some((8.75, 16.0 + 29.0 / 60.0)));
        c = c.at(21.5);
        assert_eq!((c.hour(), c.daylight().is_some()), (Some(21.5), true));
    }
}
