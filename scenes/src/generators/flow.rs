//! Flow: settings, presets and rendering for `gloaming_core::flow`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::flow::{self, GLOW, LINES, Palette, Params, Pattern, SWIRL};
use gloaming_core::pil::Grain;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// One of the generator's own palettes or a shared one, by name; empty
    /// or unknown: the seed picks.
    pub palette: String,
    /// A [`Pattern`] name; an unknown or empty one is currents.
    pub pattern: String,
    /// How many lines, as a share of the usual number, 0.25-2.
    pub lines: f64,
    /// How much the currents turn, 0.3-2.
    pub swirl: f64,
    /// Strength of the glow, 0-1.5.
    pub glow: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            pattern: p.pattern.name().to_owned(),
            lines: p.lines,
            swirl: p.swirl,
            glow: p.glow,
        }
    }
}

impl Settings {
    /// The pattern set.
    pub fn pattern(&self) -> Pattern {
        Pattern::from_name(&self.pattern).unwrap_or_default()
    }

    /// The generator's parameters for a picture of this size and seed.
    /// Values out of range are brought within it.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        Params {
            width,
            height,
            seed,
            palette: Palette::from_name(&self.palette),
            shared: shared_palette(&self.palette, Palette::from_name(&self.palette).is_some()),
            pattern: self.pattern(),
            lines: self.lines.clamp(LINES.0, LINES.1),
            swirl: self.swirl.clamp(SWIRL.0, SWIRL.1),
            glow: self.glow.clamp(GLOW.0, GLOW.1),
            grain: Grain::Random,
        }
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
/// strings and numbers, so it cannot happen.
pub fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("plain settings always convert to JSON")
}

/// The generator, for the gallery, the editor and the background service.
pub static KIND: Kind = Kind {
    id: "flow",
    title: "Flow",
    render: job,
    finishes: &[Finish::Bloom, Finish::Retro],
    file_stem,
    label,
    cycle_scene: None,
    at_hour: None,
    timed: |_, _| false,
    favourites,
    options,
    random,
};

/// "flow-5"; with another pattern than currents "flow-vortex-5".
pub fn file_stem(settings: &Value, seed: i64) -> String {
    match read(settings).pattern() {
        Pattern::Currents => format!("flow-{seed}"),
        pattern => format!("flow-{}-{seed}", pattern.name()),
    }
}

/// "Flow 5"; with another pattern than currents "Flow Vortex 5".
pub fn label(settings: &Value, seed: i64) -> String {
    match read(settings).pattern() {
        Pattern::Currents => format!("Flow {seed}"),
        pattern => format!("Flow {} {seed}", title_case(pattern.name())),
    }
}

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => flow::render_draft(&params, draft, cancel)?,
            None => flow::render(&params, cancel)?,
        };
        Ok(img)
    })
}

fn options() -> Vec<Options> {
    vec![
        Options {
            key: "palette",
            title: "Palettes",
            names: palette_names(),
            titles: Vec::new(),
        },
        Options {
            key: "pattern",
            title: "Patterns",
            names: Pattern::ALL.iter().map(|p| p.name()).collect(),
            titles: Vec::new(),
        },
    ]
}

/// The palettes, own and shared, by name.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(Palette::ALL.iter().map(|p| p.name()))
}

/// A palette and a pattern from the ticked ones. With no palette ticked
/// any palette, own or shared; with no pattern ticked the pattern stays as
/// it is set, like the rest.
pub fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    for group in options() {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        if group.key == "palette" {
            s.palette = background::choose(&group.names, list, roll)
                .unwrap_or_default()
                .into();
        } else if let Some(name) = (!list.is_empty())
            .then(|| background::choose(&group.names, list, roll))
            .flatten()
        {
            s.pattern = name.into();
        }
    }
    write(&s)
}

/// Picks from a contact sheet: plain seeds, everything else at the
/// defaults, as `gloaming flow --seed N`. Named after the palette the seed
/// picks ("Ember 2"), which depends on the seed alone.
pub const FAVOURITE_SEEDS: [i64; 8] = [2, 5, 11, 13, 14, 18, 20, 23];

/// Two picks for each pattern but currents, from a contact sheet: pattern,
/// palette and seed, the rest at the defaults.
pub const FAVOURITE_PATTERNS: [(&str, &str, i64); 8] = [
    ("marble", "gold", 9),
    ("marble", "aurora", 7),
    ("vortex", "orchid", 5),
    ("vortex", "gold", 12),
    ("streams", "ember", 2),
    ("streams", "frost", 4),
    ("magnet", "aurora", 7),
    ("magnet", "orchid", 5),
];

/// Four in shared palettes (docs/palettes.md), from their contact sheets:
/// pattern, palette and seed, named like the others.
pub const SHARED_FAVOURITES: [(&str, &str, i64); 4] = [
    ("currents", "lagoon", 2),
    ("currents", "fusion", 13),
    ("marble", "nebula", 7),
    ("vortex", "sunrise", 5),
];

/// The currents first ("Ember 2"), then the other patterns ("Vortex
/// Orchid 5"), then those in shared palettes ("Lagoon 2", "Marble Nebula
/// 7").
fn favourites() -> Vec<Preset> {
    let currents = FAVOURITE_SEEDS.into_iter().map(|seed| Preset {
        name: format!("{} {seed}", title_case(flow::seed_palette(seed).name())),
        seed,
        settings: write(&Settings::default()),
    });
    let patterns = FAVOURITE_PATTERNS
        .into_iter()
        .map(|(pattern, palette, seed)| Preset {
            name: format!("{} {} {seed}", title_case(pattern), title_case(palette)),
            seed,
            settings: write(&Settings {
                pattern: pattern.to_owned(),
                palette: palette.to_owned(),
                ..Settings::default()
            }),
        });
    let shared = SHARED_FAVOURITES
        .into_iter()
        .map(|(pattern, palette, seed)| Preset {
            name: if pattern == "currents" {
                format!("{} {seed}", title_case(palette))
            } else {
                format!("{} {} {seed}", title_case(pattern), title_case(palette))
            },
            seed,
            settings: write(&Settings {
                pattern: pattern.to_owned(),
                palette: palette.to_owned(),
                ..Settings::default()
            }),
        });
    currents.chain(patterns).chain(shared).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_out_of_range_are_brought_within_it() {
        let s = read(&serde_json::json!({"lines": 9.0, "swirl": 0.0, "glow": -1.0}));
        let p = s.params(1920, 540, 1);
        assert_eq!((p.lines, p.swirl, p.glow), (LINES.1, SWIRL.0, GLOW.0));
    }

    #[test]
    fn the_favourites_show_every_palette() {
        let mut seen: Vec<Palette> = FAVOURITE_SEEDS
            .iter()
            .map(|&s| flow::seed_palette(s))
            .collect();
        seen.sort_by_key(|p| p.name());
        seen.dedup();
        assert_eq!(seen.len(), Palette::ALL.len());
    }

    #[test]
    fn a_random_pick_keeps_to_the_ticked_palettes() {
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["gold".into()]);
        let s = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, "gold");
        // Nothing ticked: any palette, own or shared, by name.
        let s = read(&random(&Value::Null, &Allowed::new(), &mut |_| 0));
        assert_eq!(s.palette, "ember");
        let s = read(&random(&Value::Null, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        allowed.insert("palette".into(), vec!["frost".into(), "lava".into()]);
        let s = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, "lava");
    }

    #[test]
    fn a_shared_palette_is_used_by_name() {
        let p = |name: &str| read(&serde_json::json!({ "palette": name })).params(64, 18, 1);
        let lagoon = p("lagoon");
        assert_eq!(
            (lagoon.palette, lagoon.shared.map(|s| s.name)),
            (None, Some("lagoon"))
        );
        let own = p("frost");
        assert_eq!((own.palette, own.shared), (Some(Palette::Frost), None));
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!((s.palette, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(palette_names()[..2], ["ember", "frost"]);
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + gloaming_core::palettes::SHARED.len()
        );
    }

    #[test]
    fn the_pattern_is_currents_unless_another_is_named() {
        assert_eq!(Settings::default().pattern, "currents");
        assert_eq!(
            Settings::default().params(64, 18, 1).pattern,
            Pattern::Currents
        );
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "pattern": name }));
            assert_eq!(s.params(64, 18, 1).pattern, Pattern::Currents, "{name:?}");
        }
        let s = read(&serde_json::json!({ "pattern": "vortex" }));
        assert_eq!(s.params(64, 18, 1).pattern, Pattern::Vortex);
    }

    #[test]
    fn the_pattern_is_kept_in_the_settings() {
        for pattern in Pattern::ALL {
            let s = Settings {
                pattern: pattern.name().to_owned(),
                palette: "frost".into(),
                ..Settings::default()
            };
            assert_eq!(read(&write(&s)), s);
        }
    }

    #[test]
    fn settings_saved_before_patterns_still_load() {
        let s =
            read(&serde_json::json!({"palette": "gold", "lines": 1.5, "swirl": 0.5, "glow": 1.0}));
        assert_eq!((s.palette.as_str(), s.lines), ("gold", 1.5));
        assert_eq!(s.pattern, "currents");
    }

    #[test]
    fn another_pattern_shows_in_the_name() {
        let currents = write(&Settings::default());
        assert_eq!(
            (file_stem(&currents, 5), label(&currents, 5)),
            ("flow-5".into(), "Flow 5".into())
        );
        let vortex = serde_json::json!({ "pattern": "vortex" });
        assert_eq!(
            (file_stem(&vortex, 5), label(&vortex, 5)),
            ("flow-vortex-5".into(), "Flow Vortex 5".into())
        );
    }

    #[test]
    fn a_random_pick_keeps_to_the_ticked_patterns() {
        let mut allowed = Allowed::new();
        allowed.insert("pattern".into(), vec!["marble".into(), "magnet".into()]);
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        assert_eq!(
            (first.pattern.as_str(), last.pattern.as_str()),
            ("marble", "magnet")
        );
        // None ticked: the pattern as it is set.
        let base = serde_json::json!({ "pattern": "streams" });
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!(s.pattern, "streams");
    }

    #[test]
    fn the_favourites_show_every_pattern_twice() {
        let all = favourites();
        assert_eq!(all.len(), 20);
        // The last four are in shared palettes.
        let list = &all[..16];
        for pattern in Pattern::ALL {
            let n = list
                .iter()
                .filter(|f| read(&f.settings).pattern() == *pattern)
                .count();
            let want = if *pattern == Pattern::Currents { 8 } else { 2 };
            assert_eq!(n, want, "{}", pattern.name());
        }
        assert!(list.iter().any(|f| f.name == "Vortex Orchid 5"));
        assert!(list.iter().any(|f| f.name == "Ember 2"));
        let shared: Vec<&str> = all[16..].iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            shared,
            [
                "Lagoon 2",
                "Fusion 13",
                "Marble Nebula 7",
                "Vortex Sunrise 5"
            ]
        );
    }
}
