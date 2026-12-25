//! The generators' settings as the macOS application shows them: a
//! description of every control (what it is, what it is called, what it may
//! be set to), from which the Swift side builds its forms. A control's `key`
//! is the field of the generator's settings it reads and writes.
//!
//! The description is made anew for the settings as they are, so what
//! depends on other settings (a car needs a road, rings a gas giant) is
//! decided here, by the same rules as in the GNOME application.

use gloaming_core::planet::{self as core_planet, View, World};
use gloaming_core::synth::{Fx, Theme};
use gloaming_core::{
    flow as core_flow, metropolis as core_metropolis, neon as core_neon, relief as core_relief,
    studio as core_studio, tangle as core_tangle, topo as core_topo, trip as core_trip,
};
use gloaming_scenes::generators::common::{SEED_PICKS, TIME_HINT, palette_title, title_case};
use gloaming_scenes::generators::{
    self, Kind, finish_key, flow, metropolis, neon, planet, relief, studio, synth, tangle, topo,
    trip,
};
use serde_json::{Value, json};

fn option(value: &str, title: &str) -> Value {
    json!({ "value": value, "title": title })
}

/// The names with a capital; `seed_picks` adds "The Seed Picks" (an empty
/// name) before them.
fn options(names: &[&str], seed_picks: bool) -> Vec<Value> {
    let first = seed_picks.then(|| option("", SEED_PICKS));
    first
        .into_iter()
        .chain(names.iter().map(|n| option(n, &title_case(n))))
        .collect()
}

fn choice(key: &str, title: &str, subtitle: &str, options: Vec<Value>) -> Value {
    json!({
        "type": "choice", "key": key, "title": title, "subtitle": subtitle,
        "options": Value::Array(options), "enabled": true,
    })
}

fn slider(key: &str, title: &str, subtitle: &str, (min, max, step): (f64, f64, f64)) -> Value {
    json!({
        "type": "slider", "key": key, "title": title, "subtitle": subtitle,
        "min": min, "max": max, "step": step, "format": "number", "enabled": true,
    })
}

fn toggle(key: &str, title: &str, subtitle: &str) -> Value {
    json!({
        "type": "toggle", "key": key, "title": title, "subtitle": subtitle, "enabled": true,
    })
}

fn group(title: &str, description: &str, controls: Vec<Value>) -> Value {
    json!({
        "title": title, "description": description, "enabled": true,
        "controls": Value::Array(controls),
    })
}

fn disabled(mut control: Value) -> Value {
    control["enabled"] = json!(false);
    control
}

/// The Time of Day group: Set the Hour (with the hour), Own Sun Times,
/// Sunrise and Sunset. `what`: what the hour changes. `unavailable`: why
/// the scene has no time of day, when it has none.
fn time_of_day(settings: &Value, what: &str, unavailable: Option<&str>) -> Value {
    let on = settings["time_of_day"].as_bool().unwrap_or(false);
    let custom = settings["custom_sun_times"].as_bool().unwrap_or(false);
    let sunrise = settings["sunrise"].as_u64().unwrap_or(525);
    let sunset = settings["sunset"].as_u64().unwrap_or(989);
    let mut controls = vec![toggle("time_of_day", "Set the Hour", what)];
    if on {
        let mut hour = slider("hour", "Hour", "", (0.0, 24.0, 0.25));
        hour["format"] = json!("clock");
        controls.push(hour);
    }
    controls.push(toggle(
        "custom_sun_times",
        "Own Sun Times",
        "Otherwise sunrise 06:45, sunset 19:30. Also for a wallpaper that follows the clock.",
    ));
    if custom {
        // The generators want sunrise and sunset between 03:30 and 23:00,
        // and sunrise before sunset.
        let minutes = |key: &str, title: &str, min: u64, max: u64| {
            json!({
                "type": "minutes", "key": key, "title": title, "subtitle": "",
                "min": min, "max": max, "step": 5, "enabled": true,
            })
        };
        controls.push(minutes(
            "sunrise",
            "Sunrise",
            215,
            sunset.saturating_sub(5).max(215),
        ));
        controls.push(minutes("sunset", "Sunset", (sunrise + 5).min(1375), 1375));
    }
    let mut group = group("Time of Day", unavailable.unwrap_or(TIME_HINT), controls);
    group["enabled"] = json!(unavailable.is_none());
    group
}

fn synth_groups(settings: &Value) -> Vec<Value> {
    let s = synth::read(settings);
    let mut sun = slider("sun_x", "Sun Position", "Left to right", (0.0, 1.0, 0.01));
    sun["mark"] = json!(0.5);
    let car = if s.has_road() {
        toggle("car", "Car", "")
    } else {
        disabled(toggle("car", "Car", "Only on the Road and Drive themes"))
    };
    let scene = group(
        "Scene",
        "",
        vec![
            choice(
                "theme",
                "Theme",
                "",
                options(&Theme::ALL.map(Theme::name), false),
            ),
            choice(
                "palette",
                "Palette",
                "",
                options(&synth::palette_names(), false),
            ),
            sun,
            car,
        ],
    );
    // An extra that changes nothing on this theme says why and cannot be
    // switched; it keeps its tick for the themes it belongs to.
    let extras: Vec<Value> = Fx::ALL
        .into_iter()
        .map(|fx| {
            let unavailable = synth::fx_unavailable(s.theme(), fx);
            json!({
                "value": fx.name(), "title": title_case(fx.name()),
                "subtitle": unavailable.unwrap_or(synth::fx_description(fx)),
                "enabled": unavailable.is_none(),
            })
        })
        .collect();
    let extras = group(
        "Extras",
        "",
        vec![json!({
            "type": "set", "key": "fx", "title": "Extras", "subtitle": "",
            "options": extras, "empty_means_all": false, "enabled": true,
        })],
    );
    let time = time_of_day(
        settings,
        "Sky, sun, stars and city lights for one hour of the day; off is the classic evening",
        None,
    );
    vec![scene, extras, time]
}

fn trip_groups() -> Vec<Value> {
    let names = |all: Vec<&'static str>| options(&all, true);
    vec![group(
        "Pattern",
        "",
        vec![
            choice(
                "style",
                "Style",
                "",
                names(core_trip::Style::ALL.iter().map(|v| v.name()).collect()),
            ),
            choice(
                "palette",
                "Palette",
                "“Random” makes new colours from the seed",
                names(trip::palette_names()),
            ),
            choice(
                "look",
                "Look",
                "",
                names(core_trip::Look::ALL.iter().map(|v| v.name()).collect()),
            ),
            choice(
                "mirror",
                "Mirror",
                "X: the right screen mirrors the left",
                names(core_trip::Mirror::ALL.iter().map(|v| v.name()).collect()),
            ),
        ],
    )]
}

fn neon_groups() -> Vec<Value> {
    let palettes = neon::palette_names();
    let scene = group(
        "Scene",
        "",
        vec![
            choice("palette", "Palette", "", options(&palettes, true)),
            json!({
                "type": "number", "key": "objects", "title": "Objects", "subtitle": "",
                "min": 1, "max": 200, "enabled": true,
            }),
            slider("echo", "Echo", "Rings of smaller copies", (0.0, 1.0, 0.01)),
        ],
    );
    let shapes: Vec<Value> = core_neon::Shape::ALL
        .iter()
        .map(|s| json!({ "value": s.name(), "title": title_case(s.name()), "subtitle": "" }))
        .collect();
    let shapes = group(
        "Shapes",
        "",
        vec![json!({
            "type": "set", "key": "shapes", "title": "Shapes", "subtitle": "",
            // No shape named means all of them.
            "options": shapes, "empty_means_all": true, "enabled": true,
        })],
    );
    vec![scene, shapes]
}

fn flow_groups() -> Vec<Value> {
    let palettes = flow::palette_names();
    let patterns: Vec<&str> = core_flow::Pattern::ALL.iter().map(|p| p.name()).collect();
    let range = |(min, max): (f64, f64)| (min, max, 0.05);
    vec![group(
        "Scene",
        "",
        vec![
            choice(
                "pattern",
                "Pattern",
                "The shape the lines follow",
                options(&patterns, false),
            ),
            choice("palette", "Palette", "", options(&palettes, true)),
            slider("lines", "Lines", "How many lines", range(core_flow::LINES)),
            slider(
                "swirl",
                "Swirl",
                "Long streams or tight eddies",
                range(core_flow::SWIRL),
            ),
            slider("glow", "Glow", "", range(core_flow::GLOW)),
        ],
    )]
}

fn topo_groups() -> Vec<Value> {
    let palettes = topo::palette_names();
    let terrains: Vec<&str> = core_topo::Terrain::ALL.iter().map(|t| t.name()).collect();
    let range = |(min, max): (f64, f64)| (min, max, 0.05);
    vec![group(
        "Scene",
        "",
        vec![
            choice(
                "terrain",
                "Terrain",
                "The kind of land",
                options(&terrains, false),
            ),
            choice("palette", "Palette", "", options(&palettes, true)),
            slider(
                "lines",
                "Lines",
                "How many contour lines",
                range(core_topo::LINES),
            ),
            slider(
                "relief",
                "Relief",
                "Smooth hills or a maze of ridges",
                range(core_topo::RELIEF),
            ),
            slider("glow", "Glow", "", range(core_topo::GLOW)),
            toggle("sheet", "Map Sheet", "Grid, summit heights and scale bar"),
        ],
    )]
}

/// What the amounts of the effects mean, under the title of their group.
const EFFECTS_HINT: &str = "0 is off, 1 the usual amount";

/// A slider for the amount of every shared effect that suits a generator.
fn finish_sliders(kind: &Kind) -> Vec<Value> {
    kind.finishes
        .iter()
        .map(|&f| {
            slider(
                &finish_key(f),
                &title_case(f.name()),
                f.description(),
                (0.0, gloaming_core::finish::MOST, 0.05),
            )
        })
        .collect()
}

fn metropolis_groups(settings: &Value) -> Vec<Value> {
    let palettes = metropolis::palette_names();
    let styles: Vec<&str> = core_metropolis::Style::ALL
        .iter()
        .map(|s| s.name())
        .collect();
    let districts: Vec<&str> = core_metropolis::District::ALL
        .iter()
        .map(|d| d.name())
        .collect();
    let range = |(min, max): (f64, f64)| (min, max, 0.05);
    let scene = group(
        "Scene",
        "",
        vec![
            choice(
                "style",
                "Style",
                metropolis::STYLE_HINT,
                options(&styles, false),
            ),
            choice(
                "district",
                "District",
                "The kind of city",
                options(&districts, false),
            ),
            choice("palette", "Palette", "", options(&palettes, true)),
            slider(
                "height",
                "Height",
                "How tall the towers are",
                range(core_metropolis::HEIGHT),
            ),
            slider(
                "lights",
                "Lights",
                "How many windows are lit",
                range(core_metropolis::LIGHTS),
            ),
            slider("glow", "Glow", "", range(core_metropolis::GLOW)),
            toggle(
                "traffic",
                "Traffic",
                "Cars on the ground and in the air, boats, helicopters, airships",
            ),
            toggle(
                "hyperloop",
                "Hyperloop",
                "Trains in a tube over some avenues",
            ),
        ],
    );
    // One slider for each: none of it at 0, the usual amount at 1. The
    // shared effects that suit a city are with its own.
    let mut extras: Vec<Value> = core_metropolis::Fx::ALL
        .into_iter()
        .map(|fx| {
            slider(
                &metropolis::fx_key(fx),
                &metropolis::fx_title(fx),
                metropolis::fx_description(fx),
                (0.0, core_metropolis::FX_MOST, 0.05),
            )
        })
        .collect();
    extras.extend(finish_sliders(&metropolis::KIND));
    let extras = group("Extras", EFFECTS_HINT, extras);
    let time = time_of_day(
        settings,
        "Daylight, dusk, the lit evening and the dark small hours; off is the classic night",
        None,
    );
    vec![scene, extras, time]
}

fn relief_groups() -> Vec<Value> {
    let palettes = relief::palette_names();
    let styles: Vec<&str> = core_relief::Style::ALL.iter().map(|s| s.name()).collect();
    let range = |(min, max): (f64, f64)| (min, max, 0.05);
    vec![group(
        "Scene",
        "",
        vec![
            choice(
                "style",
                "Style",
                "The kind of surface",
                options(&styles, false),
            ),
            choice("palette", "Palette", "", options(&palettes, true)),
            slider(
                "depth",
                "Depth",
                "How far the pieces rise and sink",
                range(core_relief::DEPTH),
            ),
            slider(
                "scale",
                "Scale",
                "The size of the pieces",
                range(core_relief::SCALE),
            ),
            slider(
                "glow",
                "Glow",
                "Strength of the coloured light",
                range(core_relief::GLOW),
            ),
        ],
    )]
}

fn tangle_groups() -> Vec<Value> {
    let palettes = tangle::palette_names();
    let styles: Vec<&str> = core_tangle::Style::ALL.iter().map(|s| s.name()).collect();
    let range = |(min, max): (f64, f64)| (min, max, 0.05);
    vec![group(
        "Scene",
        "",
        vec![
            choice(
                "style",
                "Style",
                "How the tubes run",
                options(&styles, false),
            ),
            choice("palette", "Palette", "", options(&palettes, true)),
            slider(
                "thickness",
                "Thickness",
                "The width of the tubes",
                range(core_tangle::THICKNESS),
            ),
            slider(
                "density",
                "Density",
                "How many tubes, and how much dark ground shows",
                range(core_tangle::DENSITY),
            ),
            slider(
                "glow",
                "Glow",
                "Brightness of the tubes in front, and their glow",
                range(core_tangle::GLOW),
            ),
        ],
    )]
}

/// The controls of a generator of the studio: a style, a palette, its
/// sliders and its switch, if it has one.
fn studio_groups(set: &'static core_studio::Set) -> Vec<Value> {
    let mut controls = vec![
        choice(
            "style",
            "Style",
            set.style_hint,
            options(&studio::style_names(set), false),
        ),
        choice(
            "palette",
            "Palette",
            "",
            options(&studio::palette_names(set), true),
        ),
    ];
    controls.extend(
        set.sliders
            .iter()
            .map(|s| slider(s.key, s.title, s.hint, (s.min, s.max, 0.05))),
    );
    controls.extend(set.switch.iter().map(|s| toggle(s.key, s.title, s.hint)));
    vec![group("Scene", "", controls)]
}

fn planet_groups(settings: &Value) -> Vec<Value> {
    let s = planet::read(settings);
    let world = World::from_name(&s.world);
    let view = View::from_name(&s.view);
    let worlds: Vec<Value> = std::iter::once(option("", SEED_PICKS))
        .chain(World::ALL.iter().map(|w| option(w.name(), w.title())))
        .collect();
    let views: Vec<&str> = View::ALL.iter().map(|v| v.name()).collect();
    let mut clouds = slider(
        "clouds",
        "Clouds",
        "How much of the sky; each world has more or less",
        (0.0, 1.0, 0.01),
    );
    clouds["mark"] = json!(core_planet::DEFAULT_CLOUDS);
    // What the chosen world has no use for stays where it is, switched
    // off, with the reason; with the seed picking, anything may apply.
    if world.is_some_and(|w| !w.has_clouds()) {
        clouds = disabled(clouds);
        clouds["subtitle"] = json!("A sun and a moon have no sky");
    }
    let moon = if world.is_none_or(World::has_moon) {
        toggle("moon", "Moon", "")
    } else {
        disabled(toggle("moon", "Moon", "Not beside a sun"))
    };
    let city_lights = if world.is_none_or(World::has_cities) {
        toggle("city_lights", "City Lights", "On the night side")
    } else {
        disabled(toggle(
            "city_lights",
            "City Lights",
            "Only on worlds with land to live on",
        ))
    };
    // Rings only round a gas giant (which the seed may pick).
    let ringed = world.is_none_or(|w| w == World::Gas);
    let rings_options = vec![
        option("", SEED_PICKS),
        option("yes", "Yes"),
        option("no", "No"),
    ];
    let rings = if ringed {
        choice("rings", "Rings", "Round a gas giant", rings_options)
    } else {
        disabled(choice(
            "rings",
            "Rings",
            "Only round a gas giant",
            rings_options,
        ))
    };
    // Gas giants, suns and moons have palettes; a moon only its own.
    let palettes: Vec<Value> = std::iter::once(option("", SEED_PICKS))
        .chain(
            planet::palette_names()
                .into_iter()
                .map(|n| option(n, &palette_title(n))),
        )
        .collect();
    let palette = if world.is_none_or(|w| matches!(w, World::Gas | World::Sun | World::Moon)) {
        choice(
            "palette",
            "Palette",
            "Of a gas giant or a sun; a moon takes its own only",
            palettes,
        )
    } else {
        disabled(choice(
            "palette",
            "Palette",
            "Only for a gas giant, a sun or a moon",
            palettes,
        ))
    };
    let scene = group(
        "Scene",
        "",
        vec![
            choice(
                "world",
                "World",
                world.map_or("A planet, a moon or a sun", planet::world_description),
                worlds,
            ),
            choice(
                "view",
                "View",
                match view {
                    None => "Horizon or globe",
                    Some(View::Horizon) => "The edge of a huge planet",
                    Some(View::Globe) => "All of it, on one screen",
                },
                options(&views, true),
            ),
            clouds,
            moon,
            city_lights,
            rings,
            palette,
        ],
    );
    // A sun has no time of day; with the seed picking, it may or may not.
    let time = time_of_day(
        settings,
        "Where the sun stands for one hour of the day; off is the late-afternoon light",
        (world == Some(World::Sun)).then_some("A sun shines the same at every hour"),
    );
    vec![scene, time]
}

/// The settings with every field there: what was stored, and the defaults
/// for what was not.
pub fn normalized(generator: &str, settings: &Value) -> Value {
    let own = match generator {
        "synth" => synth::write(&synth::read(settings)),
        "trip" => trip::write(&trip::read(settings)),
        "neon" => neon::write(&neon::read(settings)),
        "planet" => planet::write(&planet::read(settings)),
        "flow" => flow::write(&flow::read(settings)),
        "topo" => topo::write(&topo::read(settings)),
        "metropolis" => {
            // The editor's sliders need every amount to be there.
            let s = metropolis::read(settings);
            let mut all = metropolis::write(&s);
            if let Some(map) = all.as_object_mut() {
                for (fx, amount) in core_metropolis::Fx::ALL.into_iter().zip(s.fx_amounts()) {
                    map.insert(metropolis::fx_key(fx), json!(amount));
                }
            }
            all
        }
        "relief" => relief::write(&relief::read(settings)),
        "tangle" => tangle::write(&tangle::read(settings)),
        _ => match core_studio::set(generator) {
            Some(set) => studio::write(&studio::read(set, settings)),
            None => settings.clone(),
        },
    };
    // The editor's sliders need every amount to be there, also when none;
    // an effect without a slider must not stay on unseen.
    let Some(kind) = generators::kind(generator) else {
        return own;
    };
    let mut all = kind.with_finishes(own, &kind.finishes_of(settings));
    if let Some(map) = all.as_object_mut() {
        for &finish in kind.finishes {
            map.entry(finish_key(finish)).or_insert_with(|| json!(0.0));
        }
    }
    all
}

/// The groups of controls for a generator with these settings.
pub fn groups(generator: &str, settings: &Value) -> Vec<Value> {
    let settings = normalized(generator, settings);
    let mut groups = own_groups(generator, &settings);
    // Metropolis has them among its own extras.
    if let Some(kind) = generators::kind(generator).filter(|k| k.id != metropolis::KIND.id) {
        groups.push(group("Effects", EFFECTS_HINT, finish_sliders(kind)));
    }
    groups
}

fn own_groups(generator: &str, settings: &Value) -> Vec<Value> {
    match generator {
        "synth" => synth_groups(settings),
        "trip" => trip_groups(),
        "neon" => neon_groups(),
        "planet" => planet_groups(settings),
        "flow" => flow_groups(),
        "topo" => topo_groups(),
        "metropolis" => metropolis_groups(settings),
        "relief" => relief_groups(),
        "tangle" => tangle_groups(),
        _ => core_studio::set(generator).map_or_else(Vec::new, studio_groups),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control<'a>(groups: &'a [Value], key: &str) -> Option<&'a Value> {
        groups
            .iter()
            .flat_map(|g| g["controls"].as_array().into_iter().flatten())
            .find(|c| c["key"] == key)
    }

    #[test]
    fn every_control_names_a_field_of_the_settings() {
        for kind in generators::kinds() {
            // With everything switched on, so every control is listed.
            let mut settings = normalized(kind.id, &Value::Null);
            for key in ["time_of_day", "custom_sun_times"] {
                if settings.get(key).is_some() {
                    settings[key] = json!(true);
                }
            }
            let groups = groups(kind.id, &settings);
            assert!(!groups.is_empty(), "{}", kind.id);
            for group in &groups {
                for control in group["controls"].as_array().unwrap() {
                    let key = control["key"].as_str().unwrap();
                    assert!(settings.get(key).is_some(), "{}: {key}", kind.id);
                }
            }
        }
    }

    #[test]
    fn a_generator_offers_the_effects_that_suit_it() {
        for kind in generators::kinds() {
            // Settings that ask for every effect, as an older one might.
            let mut asked = json!({});
            for f in gloaming_core::finish::Finish::ALL {
                asked[finish_key(f)] = json!(0.5);
            }
            let settings = normalized(kind.id, &asked);
            let groups = groups(kind.id, &settings);
            for f in gloaming_core::finish::Finish::ALL {
                let (key, suits) = (finish_key(f), kind.finishes.contains(&f));
                assert_eq!(
                    control(&groups, &key).is_some(),
                    suits,
                    "{}: {key}",
                    kind.id
                );
                assert_eq!(settings.get(&key).is_some(), suits, "{}: {key}", kind.id);
            }
        }
    }

    #[test]
    fn a_car_needs_a_road() {
        let ridges = groups("synth", &json!({"theme": "ridges"}));
        assert_eq!(control(&ridges, "car").unwrap()["enabled"], false);
        let drive = groups("synth", &json!({"theme": "drive"}));
        assert_eq!(control(&drive, "car").unwrap()["enabled"], true);
    }

    #[test]
    fn the_hour_and_the_sun_times_show_when_they_are_used() {
        let off = groups("synth", &Value::Null);
        assert!(control(&off, "hour").is_none());
        assert!(control(&off, "sunrise").is_none());
        let on = groups(
            "synth",
            &json!({"time_of_day": true, "custom_sun_times": true, "sunrise": 400, "sunset": 1000}),
        );
        assert_eq!(control(&on, "hour").unwrap()["format"], "clock");
        // Sunrise comes before sunset.
        assert_eq!(control(&on, "sunrise").unwrap()["max"], 995);
        assert_eq!(control(&on, "sunset").unwrap()["min"], 405);
    }

    #[test]
    fn a_sun_has_no_time_of_day_and_only_a_gas_giant_has_rings() {
        let sun = groups("planet", &json!({"world": "sun"}));
        assert_eq!(sun[1]["enabled"], false);
        assert_eq!(control(&sun, "rings").unwrap()["enabled"], false);
        let gas = groups("planet", &json!({"world": "gas"}));
        assert_eq!(gas[1]["enabled"], true);
        assert_eq!(control(&gas, "rings").unwrap()["enabled"], true);
        // The seed picks: it may be either.
        let any = groups("planet", &Value::Null);
        assert_eq!(control(&any, "rings").unwrap()["enabled"], true);
        assert_eq!(control(&any, "world").unwrap()["options"][0]["value"], "");
    }
}
