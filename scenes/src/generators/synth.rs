//! Synthwave: settings, presets and rendering for `gloaming_core::synth`.

use super::common::{Clock, shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::synth::{self, Fx, FxSet, Palette, Params, Theme};
use gloaming_core::{background, cycle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// A [`Theme`] name; an unknown one is ridges.
    pub theme: String,
    /// A [`Palette`] name or that of a shared palette; an unknown one is
    /// synthwave.
    pub palette: String,
    /// Sun position as a fraction of the width.
    pub sun_x: f64,
    /// The car on the road (themes with a road only).
    pub car: bool,
    /// [`Fx`] names; unknown ones are left out.
    pub fx: Vec<String>,
    /// Off is the classic evening look, which is not any hour; without own
    /// sun times, synthgen's (about 06:45 and 19:30).
    #[serde(flatten)]
    pub clock: Clock,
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
    /// The theme set.
    pub fn theme(&self) -> Theme {
        Theme::from_name(&self.theme).unwrap_or(Theme::Ridges)
    }

    /// The palette set.
    pub fn palette(&self) -> Palette {
        Palette::from_name(&self.palette).unwrap_or(Palette::Synthwave)
    }

    /// The extras set.
    pub fn fx(&self) -> FxSet {
        self.fx
            .iter()
            .filter_map(|name| Fx::from_name(name))
            .fold(FxSet::NONE, FxSet::with)
    }

    /// Whether the theme has a road, so the car can be on it.
    pub fn has_road(&self) -> bool {
        matches!(self.theme(), Theme::Road | Theme::Drive)
    }

    /// The generator's parameters for a picture of this size and seed.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        let hour = self.clock.hour();
        let daylight = self.clock.daylight();
        Params {
            width,
            height,
            seed,
            sun_x: self.sun_x,
            theme: self.theme(),
            palette: self.palette(),
            shared: shared_palette(&self.palette, Palette::from_name(&self.palette).is_some()),
            hour,
            daylight,
            car: self.car && self.has_road(),
            fx: self.fx(),
            grain: Grain::Random,
        }
    }
}

/// One line about an extra, under its name in a list.
pub fn fx_description(fx: Fx) -> &'static str {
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

/// Why an extra changes nothing on a theme; `None` when it does change
/// the picture. The controls show it instead of the description and are
/// not to be used then.
pub fn fx_unavailable(theme: Theme, fx: Fx) -> Option<&'static str> {
    let road = matches!(theme, Theme::Road | Theme::Drive);
    let city = matches!(theme, Theme::City | Theme::Drive);
    match fx {
        Fx::Wet | Fx::Palms if !road => Some("Only on the Road and Drive themes"),
        Fx::Mountain if !city => Some("Only on the City and Drive themes"),
        Fx::City | Fx::Haze if !road && !city => Some("Not on the Ridges theme"),
        _ => None,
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
    id: "synth",
    title: "Synthwave",
    render: job,
    // Its extras have a haze and the retro screen already.
    finishes: &[Finish::Bloom],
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
pub fn file_stem(settings: &Value, seed: i64) -> String {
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
pub fn label(settings: &Value, seed: i64) -> String {
    let s = read(settings);
    let mut label = format!("Synthwave {} {seed}", title_case(s.theme().name()));
    let palette = s.params(16, 16, seed).palette_name();
    if palette != Palette::Synthwave.name() {
        label = format!("{label} {}", title_case(palette));
    }
    label
}

/// The scene as set, whatever the hour: every frame sets its own. The sun
/// times are the ones under Time of Day, also when the clock is off.
pub fn cycle_scene(settings: &Value, width: u32, height: u32, seed: i64) -> cycle::Scene {
    let s = read(settings);
    cycle::Scene::Synth(Params {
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
        // In shared palettes (docs/palettes.md).
        ("drive", 7, "dusk"),
        ("city", 7, "cobalt"),
        ("road", 13, "lagoon"),
        ("ridges", 2, "sunrise"),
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
            names: palette_names(),
            titles: Vec::new(),
        },
    ]
}

/// The palettes, own and shared, by name.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(Palette::ALL.map(Palette::name))
}

/// The extras, the car and the sun as they are set; a theme and a palette
/// from the allowed ones.
pub fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A small picture of the theme with these extras.
    fn picture(theme: Theme, fx: &[Fx]) -> Vec<u8> {
        let settings = Settings {
            theme: theme.name().to_owned(),
            fx: fx.iter().map(|f| f.name().to_owned()).collect(),
            ..Settings::default()
        };
        let params = Params {
            grain: Grain::Flat,
            ..settings.params(480, 135, 7)
        };
        let img =
            synth::render(&params, &gloaming_core::Cancel::NEVER).expect("a small picture renders");
        gloaming_core::pil::bytes(&img)
    }

    #[test]
    fn an_extra_is_unavailable_exactly_where_it_changes_nothing() {
        let mut wrong = Vec::new();
        for theme in Theme::ALL {
            let plain = picture(theme, &[]);
            for fx in Fx::ALL {
                let changes = picture(theme, &[fx]) != plain;
                if fx_unavailable(theme, fx).is_none() != changes {
                    wrong.push(format!(
                        "{} on {}: changes {changes}",
                        fx.name(),
                        theme.name()
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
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
            assert!(palette_names().contains(&s.palette.as_str()));
            assert_eq!(s.sun_x, 0.3, "the rest stays as it was set");
        }
        // Nothing ticked: any palette, own or shared.
        let s = read(&random(&base, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        allowed.insert("palette".into(), vec!["miami".into(), "dusk".into()]);
        let s = read(&random(&base, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, "dusk");
    }

    #[test]
    fn a_shared_palette_is_used_by_name() {
        let p = |name: &str| read(&serde_json::json!({ "palette": name })).params(64, 18, 1);
        let dusk = p("dusk");
        assert_eq!(dusk.shared.map(|s| s.name), Some("dusk"));
        assert_eq!(dusk.palette_name(), "dusk");
        let own = p("miami");
        assert_eq!((own.palette, own.shared), (Palette::Miami, None));
        // Synthwave has no seed's pick: an unknown name is synthwave.
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!(
                (s.palette, s.shared),
                (Palette::Synthwave, None),
                "{unknown:?}"
            );
        }
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + gloaming_core::palettes::SHARED.len()
        );
    }
}
