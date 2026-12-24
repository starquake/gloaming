//! Planet: settings, presets and rendering for `gloaming_core::planet`.

use super::common::{Clock, palette_title, shared_palette, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::planet::{self, Params, View, World};
use gloaming_core::{background, cycle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Empty: the seed picks.
    pub world: String,
    /// Empty: the seed picks.
    pub view: String,
    /// How much of the sky is cloud, 0-1 (the world makes it more or less).
    pub clouds: f64,
    /// A moon in the sky.
    pub moon: bool,
    /// Lit cities on the night side.
    pub city_lights: bool,
    /// Rings round a gas giant: "yes", "no", or empty: the seed decides.
    pub rings: String,
    /// The colours of a gas giant, a sun or a moon: one of their own
    /// palettes ([`planet::own_palette_names`]) or a shared one (gas giants
    /// and suns only), by name. Empty, unknown or not the world's: the seed
    /// picks.
    pub palette: String,
    /// Off is the late-afternoon light of the first picture, not any hour.
    #[serde(flatten)]
    pub clock: Clock,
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
            palette: String::new(),
            clock: Clock::default(),
        }
    }
}

impl Settings {
    /// The generator's parameters for a picture of this size and seed.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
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
            palette: planet::own_palette_names()
                .into_iter()
                .find(|n| *n == self.palette),
            shared: shared_palette(
                &self.palette,
                planet::own_palette_names().contains(&self.palette.as_str()),
            ),
            grain: Grain::Random,
        }
    }

    /// The world this picture has, set or picked by the seed.
    pub fn world(&self, seed: i64) -> World {
        planet::resolve(&self.params(64, 64, seed)).world
    }
}

/// One line about a world, under its name in a list.
pub fn world_description(world: World) -> &'static str {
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

/// The settings stored in `settings`; the defaults for what is missing,
/// and for all of it if it cannot be read.
pub fn read(settings: &Value) -> Settings {
    serde_json::from_value(settings.clone()).unwrap_or_default()
}

/// The settings as JSON, for a preset or `background.json`.
///
/// # Panics
///
/// Only if `serde_json` could not represent the settings; they are plain
/// strings, numbers and flags, so it cannot happen.
pub fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("plain settings always convert to JSON")
}

/// The generator, for the gallery, the editor and the background service.
pub static KIND: Kind = Kind {
    id: "planet",
    title: "Planet",
    render: job,
    finishes: &[Finish::Bloom],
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
pub fn file_stem(settings: &Value, seed: i64) -> String {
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
pub fn label(settings: &Value, seed: i64) -> String {
    let world = read(settings).world(seed);
    if world.is_planet() {
        format!("Planet {} {seed}", world.title())
    } else {
        format!("{} {seed}", world.title())
    }
}

/// Every world but a sun changes with the hour.
pub fn timed(settings: &Value, seed: i64) -> bool {
    read(settings).world(seed).has_time_of_day()
}

/// The scene as set, whatever the hour: every frame sets its own. The sun
/// times are the ones under Time of Day, also when the hour is off.
pub fn cycle_scene(settings: &Value, width: u32, height: u32, seed: i64) -> cycle::Scene {
    let s = read(settings);
    cycle::Scene::Planet(Params {
        hour: None,
        daylight: s.clock.sun_times(),
        ..s.params(width, height, seed)
    })
}

fn at_hour(settings: &Value, hour: f64) -> Value {
    let s = read(settings);
    super::keep_finishes(
        settings,
        write(&Settings {
            clock: s.clock.at(hour),
            ..s
        }),
    )
}

/// The owner's picks from a contact sheet: plain seeds, everything else at
/// the defaults, so the seed picks the world, view, colours and rings.
/// Named after the world the seed picks ("Earth 2", "Gas Giant 99").
pub const FAVOURITE_SEEDS: [i64; 10] = [2, 10, 14, 20, 23, 7, 99, 38, 11, 29];

/// Four in shared palettes (docs/palettes.md), from their contact sheets:
/// world, palette and seed.
pub const SHARED_FAVOURITES: [(World, &str, i64); 4] = [
    (World::Gas, "lagoon", 12),
    (World::Gas, "twilight", 7),
    (World::Sun, "lava", 4),
    (World::Sun, "cobalt", 11),
];

/// "Earth 2": the world the seed picks and the seed; then those in shared
/// palettes, "Gas Giant Lagoon 12".
fn favourites() -> Vec<Preset> {
    let own = FAVOURITE_SEEDS.into_iter().map(|seed| {
        let settings = Settings::default();
        Preset {
            name: format!("{} {seed}", settings.world(seed).title()),
            seed,
            settings: write(&settings),
        }
    });
    let shared = SHARED_FAVOURITES
        .into_iter()
        .map(|(world, palette, seed)| Preset {
            name: format!("{} {} {seed}", world.title(), palette_title(palette)),
            seed,
            settings: write(&Settings {
                world: world.name().to_owned(),
                palette: palette.to_owned(),
                ..Settings::default()
            }),
        });
    own.chain(shared).collect()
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
        Options {
            key: "palette",
            title: "Palettes",
            names: palette_names(),
            titles: Vec::new(),
        },
    ]
}

/// The palettes, by name: those of gas giants, suns and moons, then the
/// shared ones, which gas giants and suns take.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(planet::own_palette_names())
}

/// What the palette list calls them: "Ice Giant", "Lagoon".
pub fn palette_titles() -> Vec<String> {
    palette_names().into_iter().map(palette_title).collect()
}

/// A world and a view from the ticked ones (none ticked: the seed picks),
/// and a palette from the ticked ones (none ticked: any palette, own or
/// shared, which shows on the worlds that take it); the rest as it is set.
pub fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    for group in options() {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        let name = if list.is_empty() && group.key != "palette" {
            String::new()
        } else {
            background::choose(&group.names, list, roll)
                .unwrap_or("")
                .to_owned()
        };
        match group.key {
            "world" => s.world = name,
            "view" => s.view = name,
            _ => s.palette = name,
        }
    }
    write(&s)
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
                "Moon 29",
                "Gas Giant Lagoon 12",
                "Gas Giant Twilight 7",
                "Sun Lava 4",
                "Sun Cobalt 11"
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
                "moon (tan), horizon",
                "gas (lagoon, rings), globe",
                "gas (twilight), horizon",
                "sun (lava), globe",
                "sun (cobalt), globe"
            ]
        );
        // The sun has no time of day; the others do.
        for p in favourites() {
            assert_eq!(
                KIND.has_time_of_day(&p.settings, p.seed),
                !p.name.starts_with("Sun "),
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
            assert!(palette_names().contains(&s.palette.as_str()));
        }
        // Nothing ticked: any palette, own or shared.
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!(s.palette, "jovian");
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        allowed.insert("palette".into(), vec!["tan".into(), "lava".into()]);
        let s = read(&random(&base, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, "lava");
    }

    #[test]
    fn a_palette_is_used_by_name() {
        let p = |name: &str| read(&serde_json::json!({ "palette": name })).params(64, 18, 1);
        let lagoon = p("lagoon");
        assert_eq!(
            (lagoon.palette, lagoon.shared.map(|s| s.name)),
            (None, Some("lagoon"))
        );
        let own = p("ice-giant");
        assert_eq!((own.palette, own.shared), (Some("ice-giant"), None));
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!((s.palette, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(palette_titles()[1], "Ice Giant");
        // On a gas giant the palette shows; on earth it does not.
        let gas = |name: &str| {
            let s = read(&serde_json::json!({ "world": "gas", "palette": name }));
            planet::resolve(&s.params(64, 18, 3)).palette
        };
        assert_eq!(gas("lagoon"), Some("lagoon"));
        assert_eq!(gas("neon"), Some("neon"));
        let earth = read(&serde_json::json!({ "world": "earth", "palette": "lagoon" }));
        assert_eq!(planet::resolve(&earth.params(64, 18, 3)).palette, None);
    }
}
