//! Synthwave: the controls for `gloaming_core::synth`.

use super::widgets::{Clock, TimeOfDay, scale_row, title_case};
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
    /// Off is the classic evening look, which is not any hour; without own
    /// sun times, synthgen's (about 06:45 and 19:30).
    #[serde(flatten)]
    clock: Clock,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            theme: p.theme.name().into(),
            palette: p.palette.name().into(),
            sun_x: p.sun_x,
            car: false,
            fx: Vec::new(),
            clock: Clock::default(),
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
        let hour = self.clock.hour();
        let daylight = self.clock.daylight();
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

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    theme: adw::ComboRow,
    palette: adw::ComboRow,
    sun_x: gtk::Scale,
    car: adw::SwitchRow,
    fx: Vec<(Fx, adw::SwitchRow)>,
    time: TimeOfDay,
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
            clock: self.time.read(),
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
        self.time.write(&s.clock);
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
        self.time.sync();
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
        let time = TimeOfDay::new(
            "Sky, sun, stars and city lights for one hour of the day; off is the classic evening",
        );
        let time_group = time.group.clone();

        let inner = Rc::new(Inner {
            groups: vec![scene, extras, time_group],
            theme,
            palette,
            sun_x,
            car,
            fx,
            time,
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
        inner.time.connect_changed(notify(&inner));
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
    timed: |_, _| true,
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
    let hour = if s.clock.time_of_day {
        format!("-h{:05.2}", s.clock.hour).replace(".00", "")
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
    let s = read(settings);
    cycle::Scene::Synth(Params {
        hour: None,
        daylight: s.clock.sun_times(),
        ..s.params(width, height, seed)
    })
}

fn at_hour(settings: &Value, hour: f64) -> Value {
    let s = read(settings);
    write(&Settings {
        clock: s.clock.at(hour),
        ..s
    })
}

/// The eight favourites (first made by a shell script around the Python
/// generator): car on the themes with a road, every extra except on
/// ridges, and the shortest day's sun times for when the clock is switched
/// on.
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
            clock: Clock {
                custom_sun_times: true,
                ..Clock::default()
            },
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
            titles: Vec::new(),
        },
        Options {
            key: "palette",
            title: "Palettes",
            names: Palette::ALL.map(Palette::name).to_vec(),
            titles: Vec::new(),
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

        s.clock.time_of_day = true;
        s.clock.custom_sun_times = true;
        let p = s.params(7680, 2160, 7);
        assert_eq!(p.hour, Some(16.5));
        assert_eq!(p.daylight, Some((8.75, 16.0 + 29.0 / 60.0)));
    }

    #[test]
    fn the_time_of_day_is_stored_as_before() {
        let v = write(&Settings::default());
        for key in [
            "time_of_day",
            "hour",
            "custom_sun_times",
            "sunrise",
            "sunset",
        ] {
            assert!(v.get(key).is_some(), "{key} in {v}");
        }
        assert!(v.get("clock").is_none());
        let old = serde_json::json!({"theme": "city", "time_of_day": true, "hour": 7.25,
            "custom_sun_times": true, "sunrise": 400, "sunset": 1100});
        let s: Settings = serde_json::from_value(old).unwrap();
        assert_eq!((s.clock.hour(), s.clock.sunrise), (Some(7.25), 400));
        let missing: Settings =
            serde_json::from_value(serde_json::json!({"theme": "city"})).unwrap();
        assert_eq!(missing.clock, Clock::default());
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
            (s.clock.time_of_day, s.clock.hour, s.theme.as_str()),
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
