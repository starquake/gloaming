//! Planet: the controls for `gloaming_core::planet`.

use super::widgets::{Clock, Listeners, SEED_PICKS, TimeOfDay, choice_row, scale_row};
use super::{Allowed, Generator, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use adw::prelude::*;
use gloaming_core::pil::Grain;
use gloaming_core::planet::{self, Params, View, World};
use gloaming_core::{background, cycle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::rc::Rc;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Empty: the seed picks.
    world: String,
    /// Empty: the seed picks.
    view: String,
    clouds: f64,
    moon: bool,
    city_lights: bool,
    /// Rings round a gas giant: "yes", "no", or empty: the seed decides.
    rings: String,
    /// Off is the late-afternoon light of the first picture, not any hour.
    #[serde(flatten)]
    clock: Clock,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            world: String::new(),
            view: String::new(),
            clouds: p.clouds,
            moon: p.moon,
            city_lights: p.city_lights,
            rings: String::new(),
            clock: Clock::default(),
        }
    }
}

impl Settings {
    fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        Params {
            width,
            height,
            seed,
            world: World::from_name(&self.world),
            view: View::from_name(&self.view),
            hour: self.clock.hour(),
            daylight: self.clock.daylight(),
            clouds: self.clouds.clamp(0.0, 1.0),
            moon: self.moon,
            city_lights: self.city_lights,
            rings: match self.rings.as_str() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            },
            grain: Grain::Random,
        }
    }

    /// The world this picture has, set or picked by the seed.
    fn world(&self, seed: i64) -> World {
        planet::resolve(&self.params(64, 64, seed)).world
    }
}

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    world: adw::ComboRow,
    view: adw::ComboRow,
    clouds: gtk::Scale,
    moon: adw::SwitchRow,
    city_lights: adw::SwitchRow,
    rings: adw::ComboRow,
    time: TimeOfDay,
    listeners: Listeners,
}

/// The name at a choice row's position, after "The Seed Picks".
fn picked<T: Copy>(row: &adw::ComboRow, all: &[T], name: fn(T) -> &'static str) -> String {
    (row.selected() as usize)
        .checked_sub(1)
        .and_then(|n| all.get(n))
        .map(|&v| name(v).to_owned())
        .unwrap_or_default()
}

/// A choice row's position for `name` (0: the seed picks).
fn position<T: Copy>(all: &[T], name: fn(T) -> &'static str, wanted: &str) -> u32 {
    all.iter()
        .position(|&v| name(v) == wanted)
        .map_or(0, |n| n as u32 + 1)
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            world: picked(&self.world, &World::ALL, World::name),
            view: picked(&self.view, &View::ALL, View::name),
            clouds: self.clouds.value(),
            moon: self.moon.is_active(),
            city_lights: self.city_lights.is_active(),
            rings: match self.rings.selected() {
                1 => "yes".into(),
                2 => "no".into(),
                _ => String::new(),
            },
            clock: self.time.read(),
        }
    }

    fn write(&self, s: &Settings) {
        self.world
            .set_selected(position(&World::ALL, World::name, &s.world));
        self.view
            .set_selected(position(&View::ALL, View::name, &s.view));
        self.clouds.set_value(s.clouds);
        self.moon.set_active(s.moon);
        self.city_lights.set_active(s.city_lights);
        self.rings.set_selected(match s.rings.as_str() {
            "yes" => 1,
            "no" => 2,
            _ => 0,
        });
        self.time.write(&s.clock);
    }

    fn changed(&self) {
        self.time.sync();
        self.listeners.emit();
    }
}

pub struct Planet {
    inner: Rc<Inner>,
}

fn world_description(world: World) -> &'static str {
    match world {
        World::Earth => "Blue seas, green and brown land, snow on the peaks",
        World::Desert => "Rust and ochre under a thin sky, dry seabeds",
        World::Ice => "White-blue land and frozen seas",
        World::Ocean => "Almost all water, small islands, heavy cloud",
        World::Neon => "Violet seas, magenta and teal land, cyan cities",
        World::Lava => "Black rock, glowing cracks and seas of magma",
        World::Gas => "Bands and storms; the seed picks its colours",
        World::Sun => "A star with spots, corona and prominences",
        World::Moon => "Airless cratered rock in relief",
    }
}

impl Planet {
    pub fn new() -> Planet {
        let worlds: Vec<&str> = World::ALL.iter().map(|w| w.title()).collect();
        let world = choice_row("World", Some(SEED_PICKS), &worlds);
        let views: Vec<&str> = View::ALL.iter().map(|v| v.name()).collect();
        let view = choice_row("View", Some(SEED_PICKS), &views);
        let (clouds_row, clouds) = scale_row("Clouds", 0.0, 1.0, 0.01, 0.1);
        clouds_row.set_subtitle("How much of the sky; each world has more or less");
        clouds.add_mark(planet::DEFAULT_CLOUDS, gtk::PositionType::Bottom, None);
        let moon = adw::SwitchRow::builder().title("Moon").build();
        let city_lights = adw::SwitchRow::builder()
            .title("City Lights")
            .subtitle("On the night side")
            .build();
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&world);
        scene.add(&view);
        scene.add(&clouds_row);
        scene.add(&moon);
        scene.add(&city_lights);
        let rings = choice_row("Rings", Some(SEED_PICKS), &["yes", "no"]);
        scene.add(&rings);

        let time = TimeOfDay::new(
            "Where the sun stands for one hour of the day; off is the late-afternoon light",
        );
        let inner = Rc::new(Inner {
            groups: vec![scene, time.group.clone()],
            world,
            view,
            clouds,
            moon,
            city_lights,
            rings,
            time,
            listeners: Listeners::default(),
        });
        inner.write(&Settings::default());
        inner.sync_subtitles();

        let notify = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.sync_subtitles();
                    inner.changed();
                }
            }
        };
        let f = notify(&inner);
        inner.world.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.view.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.clouds.connect_value_changed(move |_| f());
        let f = notify(&inner);
        inner.moon.connect_active_notify(move |_| f());
        let f = notify(&inner);
        inner.rings.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.city_lights.connect_active_notify(move |_| f());
        inner.time.connect_changed(notify(&inner));
        Planet { inner }
    }
}

impl Inner {
    /// Say what the chosen world and view look like.
    fn sync_subtitles(&self) {
        let world = World::from_name(&picked(&self.world, &World::ALL, World::name));
        self.world
            .set_subtitle(world.map_or("A planet, a moon or a sun", world_description));
        // Rings only round a gas giant (which the seed may pick).
        let ringed = world.is_none_or(|w| w == World::Gas);
        self.rings.set_sensitive(ringed);
        self.rings.set_subtitle(if ringed {
            "Round a gas giant"
        } else {
            "Only round a gas giant"
        });
        // A sun has no time of day; with the seed picking, it may or may not.
        self.time.set_available(
            world != Some(World::Sun),
            "A sun shines the same at every hour",
        );
        let view = View::from_name(&picked(&self.view, &View::ALL, View::name));
        self.view.set_subtitle(match view {
            None => "Horizon or globe",
            Some(View::Horizon) => "The edge of a huge planet",
            Some(View::Globe) => "All of it, on one screen",
        });
    }
}

fn read(settings: &Value) -> Settings {
    serde_json::from_value(settings.clone()).unwrap_or_default()
}

fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("settings to JSON")
}

pub static KIND: Kind = Kind {
    id: "planet",
    title: "Planet",
    job,
    file_stem,
    label,
    cycle_scene: Some(cycle_scene),
    at_hour: Some(at_hour),
    timed,
    favourites,
    options,
    random,
};

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => planet::render_draft(&params, draft, cancel)?,
            None => planet::render(&params, cancel)?,
        };
        Ok(img)
    })
}

/// `planet-earth-7`, with `-h16.50` when an hour is set.
fn file_stem(settings: &Value, seed: i64) -> String {
    let s = read(settings);
    let world = s.world(seed);
    // A sun is the same at every hour: no hour in its name.
    let hour = match s.clock.hour().filter(|_| world.has_time_of_day()) {
        Some(hour) => format!("-h{hour:05.2}").replace(".00", ""),
        None => String::new(),
    };
    format!("planet-{}-{seed}{hour}", world.name())
}

/// "Planet Earth 7"; "Sun 5" and "Moon 12".
fn label(settings: &Value, seed: i64) -> String {
    let world = read(settings).world(seed);
    if world.is_planet() {
        format!("Planet {} {seed}", world.title())
    } else {
        format!("{} {seed}", world.title())
    }
}

/// Every world but a sun changes with the hour.
fn timed(settings: &Value, seed: i64) -> bool {
    read(settings).world(seed).has_time_of_day()
}

/// The scene as set, whatever the hour: every frame sets its own. The sun
/// times are the ones under Time of Day, also when the hour is off.
fn cycle_scene(settings: &Value, width: u32, height: u32, seed: i64) -> cycle::Scene {
    let s = read(settings);
    cycle::Scene::Planet(Params {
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

/// The owner's picks from a contact sheet: plain seeds, everything else at
/// the defaults, so the seed picks the world, view, colours and rings.
/// Named after the world the seed picks ("Earth 2", "Gas Giant 99").
const FAVOURITE_SEEDS: [i64; 10] = [2, 10, 14, 20, 23, 7, 99, 38, 11, 29];

fn favourites() -> Vec<Preset> {
    FAVOURITE_SEEDS
        .into_iter()
        .map(|seed| {
            let settings = Settings::default();
            Preset {
                name: format!("{} {seed}", settings.world(seed).title()),
                seed,
                settings: write(&settings),
            }
        })
        .collect()
}

fn options() -> Vec<Options> {
    vec![
        Options {
            key: "world",
            title: "Worlds",
            names: World::ALL.iter().map(|w| w.name()).collect(),
            titles: World::ALL.iter().map(|w| w.title()).collect(),
        },
        Options {
            key: "view",
            title: "Views",
            names: View::ALL.iter().map(|v| v.name()).collect(),
            titles: Vec::new(),
        },
    ]
}

/// A world and a view from the ticked ones (none ticked: the seed picks);
/// the rest as it is set.
fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    for group in options() {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        let name = if list.is_empty() {
            String::new()
        } else {
            background::choose(&group.names, list, roll)
                .unwrap_or("")
                .to_owned()
        };
        match group.key {
            "world" => s.world = name,
            _ => s.view = name,
        }
    }
    write(&s)
}

impl Generator for Planet {
    fn kind(&self) -> &'static Kind {
        &KIND
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        self.inner.groups.clone()
    }

    fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.inner.listeners.add(f);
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
    fn names_follow_the_world_the_seed_picks() {
        let plain = write(&Settings::default());
        let world = planet::resolve(&Params {
            seed: 7,
            ..Params::default()
        })
        .world;
        assert_eq!(label(&plain, 7), format!("Planet {} 7", world.title()));
        assert_eq!(file_stem(&plain, 7), format!("planet-{}-7", world.name()));
        let set = write(&Settings {
            world: "ice".into(),
            ..Settings::default()
        });
        assert_eq!(label(&set, 7), "Planet Ice 7");
        assert_eq!(file_stem(&at_hour(&set, 16.5), 7), "planet-ice-7-h16.50");
        assert_eq!(file_stem(&at_hour(&set, 9.0), 7), "planet-ice-7-h09");
        let gas = write(&Settings {
            world: "gas".into(),
            ..Settings::default()
        });
        assert_eq!(label(&gas, 7), "Planet Gas Giant 7");
        assert_eq!(file_stem(&gas, 7), "planet-gas-7");
        let lava = write(&Settings {
            world: "lava".into(),
            ..Settings::default()
        });
        assert_eq!(label(&lava, 3), "Planet Lava 3");
        let sun = write(&Settings {
            world: "sun".into(),
            ..Settings::default()
        });
        assert_eq!(label(&sun, 5), "Sun 5");
        assert_eq!(
            file_stem(&at_hour(&sun, 9.0), 5),
            "planet-sun-5",
            "no hour for a sun"
        );
        assert!(!timed(&sun, 5));
        assert!(KIND.has_time_of_day(&lava, 3));
        let moon = write(&Settings {
            world: "moon".into(),
            ..Settings::default()
        });
        assert_eq!(label(&moon, 12), "Moon 12");
        assert_eq!(file_stem(&moon, 12), "planet-moon-12");
        assert!(timed(&moon, 12));
        let worlds = &options()[0];
        assert_eq!(
            worlds.names.len(),
            World::ALL.len(),
            "every world can be picked"
        );
        assert_eq!(worlds.title_of("gas"), "Gas Giant");
        assert_eq!(options()[1].title_of("globe"), "Globe");
    }

    #[test]
    fn settings_become_params_and_a_cycle() {
        let s = Settings {
            world: "neon".into(),
            view: "globe".into(),
            clouds: 0.5,
            moon: false,
            clock: Clock {
                custom_sun_times: true,
                ..Clock::default()
            },
            ..Settings::default()
        };
        let p = s.params(640, 180, 3);
        assert_eq!(
            (p.world, p.view, p.hour, p.daylight, p.moon, p.clouds),
            (Some(World::Neon), Some(View::Globe), None, None, false, 0.5)
        );
        let cycle::Scene::Planet(c) = cycle_scene(&write(&s), 640, 180, 3) else {
            panic!("a planet cycle");
        };
        assert_eq!(
            (c.hour, c.daylight),
            (None, Some((8.75, 16.0 + 29.0 / 60.0)))
        );
        let later = read(&at_hour(&write(&s), 21.0));
        assert_eq!(later.params(64, 18, 3).hour, Some(21.0));
        let img = job(&at_hour(&write(&s), 21.0))(160, 45, 3, None, &gloaming_core::Cancel::NEVER)
            .unwrap();
        assert_eq!(gloaming_core::pil::size(&img), (160, 45));
    }

    #[test]
    fn the_owners_favourites() {
        let names: Vec<String> = favourites().into_iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            [
                "Earth 2",
                "Earth 10",
                "Desert 14",
                "Ice 20",
                "Neon 23",
                "Lava 7",
                "Gas Giant 99",
                "Gas Giant 38",
                "Sun 11",
                "Moon 29"
            ]
        );
        // What the seeds pick, as on the owner's sheet.
        let picked: Vec<String> = favourites()
            .iter()
            .map(|p| {
                format!(
                    "{}",
                    planet::resolve(&read(&p.settings).params(64, 18, p.seed))
                )
            })
            .collect();
        assert_eq!(
            picked,
            [
                "earth, horizon",
                "earth, globe",
                "desert, horizon",
                "ice, globe",
                "neon, horizon",
                "lava, horizon",
                "gas (jovian, rings), globe",
                "gas (neon, rings), globe",
                "sun (yellow), globe",
                "moon (tan), horizon"
            ]
        );
        // The sun has no time of day; the others do.
        for p in favourites() {
            assert_eq!(
                KIND.has_time_of_day(&p.settings, p.seed),
                p.name != "Sun 11",
                "{}",
                p.name
            );
        }
    }

    #[test]
    fn stored_settings_are_flat_and_survive_missing_fields() {
        let v = write(&Settings::default());
        assert!(v.get("hour").is_some() && v.get("clock").is_none());
        let s: Settings =
            serde_json::from_value(serde_json::json!({"world": "desert", "later": 1})).unwrap();
        assert_eq!((s.world.as_str(), s.moon), ("desert", true));
        assert_eq!(s.clouds, planet::DEFAULT_CLOUDS);
        assert_eq!(s.rings, "", "old settings: the seed decides");
        let ringed = Settings {
            world: "gas".into(),
            rings: "yes".into(),
            ..Settings::default()
        };
        assert_eq!(ringed.params(64, 18, 1).rings, Some(true));
        let bare = Settings {
            rings: "no".into(),
            ..ringed
        };
        assert_eq!(bare.params(64, 18, 1).rings, Some(false));
    }

    #[test]
    fn random_picks_stay_within_the_ticked_names() {
        let base = write(&Settings {
            clouds: 0.7,
            ..Settings::default()
        });
        let mut allowed = Allowed::new();
        allowed.insert("world".into(), vec!["ice".into(), "neon".into()]);
        for i in 0..8 {
            let s = read(&random(&base, &allowed, &mut |n| i % n));
            assert!(s.world == "ice" || s.world == "neon", "{}", s.world);
            assert_eq!(s.view, "", "no view ticked: the seed picks");
            assert_eq!(s.clouds, 0.7, "the rest stays as it was set");
        }
    }
}
