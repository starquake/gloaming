//! Synthwave: the controls for `gloaming_core::synth`.

use super::widgets::{scale_row, title_case};
use super::{Allowed, Generator, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use adw::prelude::*;
use gloaming_core::pil::Grain;
use gloaming_core::synth::{self, Fx, FxSet, Palette, Params, Theme};
use gloaming_core::{background, cycle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    theme: String,
    palette: String,
    sun_x: f64,
    car: bool,
    fx: Vec<String>,
    /// Off is the classic evening look, which is not any hour.
    time_of_day: bool,
    hour: f64,
    /// Off uses synthgen's own sun times (about 06:45 and 19:30).
    custom_sun_times: bool,
    /// Minutes after midnight.
    sunrise: u32,
    sunset: u32,
}

/// The shortest day in the Netherlands, as in `make-favorites.sh`.
const SHORTEST_DAY: (u32, u32) = (8 * 60 + 45, 16 * 60 + 29);

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            theme: p.theme.name().into(),
            palette: p.palette.name().into(),
            sun_x: p.sun_x,
            car: false,
            fx: Vec::new(),
            time_of_day: false,
            hour: 16.5,
            custom_sun_times: false,
            sunrise: SHORTEST_DAY.0,
            sunset: SHORTEST_DAY.1,
        }
    }
}

impl Settings {
    fn theme(&self) -> Theme {
        Theme::from_name(&self.theme).unwrap_or(Theme::Ridges)
    }

    fn palette(&self) -> Palette {
        Palette::from_name(&self.palette).unwrap_or(Palette::Synthwave)
    }

    fn fx(&self) -> FxSet {
        self.fx
            .iter()
            .filter_map(|name| Fx::from_name(name))
            .fold(FxSet::NONE, FxSet::with)
    }

    fn has_road(&self) -> bool {
        matches!(self.theme(), Theme::Road | Theme::Drive)
    }

    fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        let hour = self.time_of_day.then_some(self.hour);
        // Hours plus minutes over sixty, the way `--daylight 08:45-16:29` is
        // read, so the picture matches the command line to the last bit.
        let hours = |minutes: u32| f64::from(minutes / 60) + f64::from(minutes % 60) / 60.0;
        let daylight = (self.time_of_day && self.custom_sun_times)
            .then(|| (hours(self.sunrise), hours(self.sunset)));
        Params {
            width,
            height,
            seed,
            sun_x: self.sun_x,
            theme: self.theme(),
            palette: self.palette(),
            hour,
            daylight,
            car: self.car && self.has_road(),
            fx: self.fx(),
            grain: Grain::Random,
        }
    }
}

fn fx_description(fx: Fx) -> &'static str {
    match fx {
        Fx::Wet => "Glossy road with reflections",
        Fx::Haze => "The far skyline fades into mist",
        Fx::Sky => "Warm bands and streaky clouds",
        Fx::Palms => "Palm silhouettes along the road",
        Fx::City => "Neon signs and streetlights",
        Fx::Stars => "Bright stars and a shooting star",
        Fx::Mountain => "Wireframe range behind the city",
        Fx::Retro => "Scanlines, dark corners, colour fringe",
        Fx::Teal => "Teal shadows against the magenta",
    }
}

fn clock(minutes: f64) -> String {
    let m = minutes.round() as i64;
    format!("{:02}:{:02}", m.div_euclid(60), m.rem_euclid(60))
}

fn parse_clock(text: &str) -> Option<f64> {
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

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    theme: adw::ComboRow,
    palette: adw::ComboRow,
    sun_x: gtk::Scale,
    car: adw::SwitchRow,
    fx: Vec<(Fx, adw::SwitchRow)>,
    time: adw::ExpanderRow,
    hour: gtk::Scale,
    custom_sun: adw::SwitchRow,
    sunrise: adw::SpinRow,
    sunset: adw::SpinRow,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            theme: Theme::ALL[self.theme.selected() as usize % Theme::ALL.len()]
                .name()
                .into(),
            palette: Palette::ALL[self.palette.selected() as usize % Palette::ALL.len()]
                .name()
                .into(),
            sun_x: self.sun_x.value(),
            car: self.car.is_active(),
            fx: self
                .fx
                .iter()
                .filter(|(_, row)| row.is_active())
                .map(|(fx, _)| fx.name().to_owned())
                .collect(),
            time_of_day: self.time.enables_expansion(),
            hour: self.hour.value(),
            custom_sun_times: self.custom_sun.is_active(),
            sunrise: self.sunrise.value().round() as u32,
            sunset: self.sunset.value().round() as u32,
        }
    }

    fn write(&self, s: &Settings) {
        let index = |all: &[&str], name: &str| all.iter().position(|n| *n == name).unwrap_or(0);
        let themes = Theme::ALL.map(Theme::name);
        let palettes = Palette::ALL.map(Palette::name);
        self.theme.set_selected(index(&themes, &s.theme) as u32);
        self.palette
            .set_selected(index(&palettes, &s.palette) as u32);
        self.sun_x.set_value(s.sun_x);
        self.car.set_active(s.car);
        let fx = s.fx();
        for (f, row) in &self.fx {
            row.set_active(fx.contains(*f));
        }
        self.time.set_enable_expansion(s.time_of_day);
        self.hour.set_value(s.hour);
        self.custom_sun.set_active(s.custom_sun_times);
        // Widen the limits first so either order of the two values fits.
        self.sunrise.adjustment().set_upper(1375.0);
        self.sunset.adjustment().set_lower(215.0);
        self.sunrise.set_value(f64::from(s.sunrise));
        self.sunset.set_value(f64::from(s.sunset));
        self.sync();
    }

    /// Keep dependent controls in step: the car needs a road, sunrise comes
    /// before sunset, and the sun times only show when they are used.
    fn sync(&self) {
        let has_road = self.read().has_road();
        self.car.set_sensitive(has_road);
        self.car.set_subtitle(if has_road {
            ""
        } else {
            "Only on the Road and Drive themes"
        });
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

    fn changed(&self) {
        self.sync();
        let listeners = self.listeners.borrow().clone();
        for f in listeners {
            f();
        }
    }
}

pub struct Synth {
    inner: Rc<Inner>,
}

impl Synth {
    pub fn new() -> Synth {
        let defaults = Settings::default();

        // --- Scene ---------------------------------------------------------
        let names = |all: &[&str]| {
            let titles: Vec<String> = all.iter().map(|n| title_case(n)).collect();
            let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
            gtk::StringList::new(&titles)
        };
        let theme = adw::ComboRow::builder()
            .title("Theme")
            .model(&names(&Theme::ALL.map(Theme::name)))
            .build();
        let palette = adw::ComboRow::builder()
            .title("Palette")
            .model(&names(&Palette::ALL.map(Palette::name)))
            .build();
        let (sun_row, sun_x) = scale_row("Sun Position", 0.0, 1.0, 0.01, 0.1);
        sun_row.set_subtitle("Left to right");
        sun_x.add_mark(0.5, gtk::PositionType::Bottom, None);
        let car = adw::SwitchRow::builder().title("Car").build();
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&theme);
        scene.add(&palette);
        scene.add(&sun_row);
        scene.add(&car);

        // --- Extras --------------------------------------------------------
        let extras = adw::PreferencesGroup::builder().title("Extras").build();
        let all = gtk::Button::builder().label("All").build();
        let none = gtk::Button::builder().label("None").build();
        all.add_css_class("flat");
        none.add_css_class("flat");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        buttons.append(&all);
        buttons.append(&none);
        extras.set_header_suffix(Some(&buttons));
        let fx: Vec<(Fx, adw::SwitchRow)> = Fx::ALL
            .into_iter()
            .map(|f| {
                let row = adw::SwitchRow::builder()
                    .title(title_case(f.name()))
                    .subtitle(fx_description(f))
                    .build();
                extras.add(&row);
                (f, row)
            })
            .collect();

        // --- Time of day ---------------------------------------------------
        let time = adw::ExpanderRow::builder()
            .title("Set the Hour")
            .subtitle("Sky, sun, stars and city lights for one hour of the day; off is the classic evening")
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
        let time_group = adw::PreferencesGroup::builder()
            .title("Time of Day")
            .description("With Live or Day Cycle chosen in the gallery, the wallpaper’s hour comes from the clock")
            .build();
        time_group.add(&time);
        time_group.add(&custom_sun);
        time_group.add(&sunrise);
        time_group.add(&sunset);

        let inner = Rc::new(Inner {
            groups: vec![scene, extras, time_group],
            theme,
            palette,
            sun_x,
            car,
            fx,
            time,
            hour,
            custom_sun,
            sunrise,
            sunset,
            listeners: RefCell::default(),
        });
        inner.write(&defaults);

        // --- Changes -------------------------------------------------------
        let notify = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.changed();
                }
            }
        };
        let f = notify(&inner);
        inner.theme.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.palette.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.sun_x.connect_value_changed(move |_| f());
        let f = notify(&inner);
        inner.car.connect_active_notify(move |_| f());
        for (_, row) in &inner.fx {
            let f = notify(&inner);
            row.connect_active_notify(move |_| f());
        }
        let f = notify(&inner);
        inner.time.connect_enable_expansion_notify(move |_| f());
        let f = notify(&inner);
        inner.hour.connect_value_changed(move |_| f());
        let f = notify(&inner);
        inner.custom_sun.connect_active_notify(move |_| f());
        let f = notify(&inner);
        inner.sunrise.connect_value_notify(move |_| f());
        let f = notify(&inner);
        inner.sunset.connect_value_notify(move |_| f());
        for (button, on) in [(all, true), (none, false)] {
            let weak = Rc::downgrade(&inner);
            button.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    for (_, row) in &inner.fx {
                        row.set_active(on);
                    }
                }
            });
        }
        Synth { inner }
    }
}

fn read(settings: &Value) -> Settings {
    serde_json::from_value(settings.clone()).unwrap_or_default()
}

fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("settings to JSON")
}

pub static KIND: Kind = Kind {
    id: "synth",
    title: "Synthwave",
    job,
    file_stem,
    label,
    cycle_scene: Some(cycle_scene),
    at_hour: Some(at_hour),
    favourites,
    options,
    random,
};

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        Ok(match draft {
            Some(draft) => synth::render_draft(&params, draft, cancel)?,
            None => synth::render(&params, cancel)?,
        })
    })
}

/// The name synthgen.py would choose, without the extension.
fn file_stem(settings: &Value, seed: i64) -> String {
    let s = read(settings);
    let palette = if s.palette == "synthwave" {
        String::new()
    } else {
        format!("-{}", s.palette)
    };
    let car = if s.car && s.has_road() { "-car" } else { "" };
    let fx = if s.fx.is_empty() { "" } else { "-fx" };
    let hour = if s.time_of_day {
        format!("-h{:05.2}", s.hour).replace(".00", "")
    } else {
        String::new()
    };
    format!("synthwave-{}{palette}{car}{fx}-{seed}{hour}", s.theme)
}

/// "Synthwave City 7", "Synthwave Drive 13 Miami".
fn label(settings: &Value, seed: i64) -> String {
    let s = read(settings);
    let mut label = format!("Synthwave {} {seed}", title_case(s.theme().name()));
    if s.palette() != Palette::Synthwave {
        label = format!("{label} {}", title_case(s.palette().name()));
    }
    label
}

/// The scene as set, whatever the hour: every frame sets its own. The sun
/// times are the ones under Time of Day, also when the clock is off.
fn cycle_scene(settings: &Value, width: u32, height: u32, seed: i64) -> cycle::Scene {
    let settings = Settings {
        time_of_day: true,
        ..read(settings)
    };
    cycle::Scene::Synth(Params {
        hour: None,
        ..settings.params(width, height, seed)
    })
}

fn at_hour(settings: &Value, hour: f64) -> Value {
    write(&Settings {
        time_of_day: true,
        hour,
        ..read(settings)
    })
}

/// The eight favourites of `reference/make-favorites.sh`: car on the themes
/// with a road, every extra except on ridges, and the shortest day's sun
/// times for when the clock is switched on.
fn favourites() -> Vec<Preset> {
    [
        ("ridges", 2, "synthwave"),
        ("city", 7, "synthwave"),
        ("drive", 7, "synthwave"),
        ("drive", 7, "ember"),
        ("drive", 7, "ice"),
        ("drive", 13, "miami"),
        ("road", 13, "synthwave"),
        ("road", 21, "vapor"),
    ]
    .into_iter()
    .map(|(theme, seed, palette)| {
        let mut name = format!("{} {seed}", title_case(theme));
        if palette != "synthwave" {
            name = format!("{name} {}", title_case(palette));
        }
        let settings = Settings {
            theme: theme.into(),
            palette: palette.into(),
            car: matches!(theme, "road" | "drive"),
            fx: if theme == "ridges" {
                Vec::new()
            } else {
                Fx::ALL.iter().map(|f| f.name().to_owned()).collect()
            },
            custom_sun_times: true,
            ..Settings::default()
        };
        Preset {
            name,
            seed,
            settings: write(&settings),
        }
    })
    .collect()
}

fn options() -> Vec<Options> {
    vec![
        Options {
            key: "theme",
            title: "Themes",
            names: Theme::ALL.map(Theme::name).to_vec(),
        },
        Options {
            key: "palette",
            title: "Palettes",
            names: Palette::ALL.map(Palette::name).to_vec(),
        },
    ]
}

/// The extras, the car and the sun as they are set; a theme and a palette
/// from the allowed ones.
fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    for group in options() {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        let Some(name) = background::choose(&group.names, list, roll) else {
            continue;
        };
        match group.key {
            "theme" => s.theme = name.into(),
            _ => s.palette = name.into(),
        }
    }
    write(&s)
}

impl Generator for Synth {
    fn kind(&self) -> &'static Kind {
        &KIND
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        self.inner.groups.clone()
    }

    fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.inner.listeners.borrow_mut().push(f);
    }

    fn settings(&self) -> Value {
        write(&self.inner.read())
    }

    fn apply_settings(&self, settings: &Value) {
        self.inner.write(&read(settings));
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
    fn settings_become_params() {
        let mut s = Settings {
            theme: "city".into(),
            car: true,
            fx: vec!["wet".into(), "teal".into(), "bogus".into()],
            ..Settings::default()
        };
        let p = s.params(7680, 2160, 7);
        assert_eq!(
            (p.theme, p.seed, p.hour, p.daylight),
            (Theme::City, 7, None, None)
        );
        assert!(!p.car, "no car without a road");
        assert_eq!(p.fx, FxSet::NONE.with(Fx::Wet).with(Fx::Teal));

        s.time_of_day = true;
        s.custom_sun_times = true;
        let p = s.params(7680, 2160, 7);
        assert_eq!(p.hour, Some(16.5));
        assert_eq!(p.daylight, Some((8.75, 16.0 + 29.0 / 60.0)));
    }

    #[test]
    fn presets_survive_unknown_and_missing_fields() {
        let v = serde_json::json!({"theme": "drive", "later": 1});
        let s: Settings = serde_json::from_value(v).unwrap();
        assert_eq!(s.theme, "drive");
        assert_eq!(s.sun_x, 0.72);
    }

    #[test]
    fn stored_settings_render_without_controls() {
        let city = favourites()
            .into_iter()
            .find(|p| p.name == "City 7")
            .unwrap();
        assert_eq!(label(&city.settings, 7), "Synthwave City 7");
        assert_eq!(file_stem(&city.settings, 7), "synthwave-city-fx-7");
        let cycle::Scene::Synth(scene) = cycle_scene(&city.settings, 640, 180, 7) else {
            panic!("a synthwave cycle");
        };
        assert_eq!((scene.hour, scene.daylight.is_some()), (None, true));
        let later = at_hour(&city.settings, 21.5);
        let s = read(&later);
        assert_eq!(
            (s.time_of_day, s.hour, s.theme.as_str()),
            (true, 21.5, "city")
        );
        let img = job(&later)(320, 90, 7, None, &gloaming_core::Cancel::NEVER).unwrap();
        assert_eq!(gloaming_core::pil::size(&img), (320, 90));
    }

    #[test]
    fn random_picks_stay_within_the_ticked_names() {
        let base = write(&Settings {
            sun_x: 0.3,
            ..Settings::default()
        });
        let mut allowed = Allowed::new();
        allowed.insert("theme".into(), vec!["city".into(), "drive".into()]);
        for i in 0..8 {
            let s = read(&random(&base, &allowed, &mut |n| i % n));
            assert!(s.theme == "city" || s.theme == "drive", "{}", s.theme);
            assert!(Palette::from_name(&s.palette).is_some());
            assert_eq!(s.sun_x, 0.3, "the rest stays as it was set");
        }
    }
}
