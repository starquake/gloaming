//! Topo: settings, presets and rendering for `gloaming_core::topo`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::topo::{self, GLOW, LINES, Palette, Params, RELIEF, Terrain};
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
    /// A [`Terrain`] name; an unknown or empty one is the range.
    pub terrain: String,
    /// How many contour lines, as a share of the usual number, 0.5-2.
    pub lines: f64,
    /// How rough the land is, 0.4-2.
    pub relief: f64,
    /// Strength of the glow, 0-1.5.
    pub glow: f64,
    /// The grid, the summits with their heights and the scale bar.
    pub sheet: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            terrain: p.terrain.name().to_owned(),
            lines: p.lines,
            relief: p.relief,
            glow: p.glow,
            sheet: p.sheet,
        }
    }
}

impl Settings {
    /// The terrain set.
    pub fn terrain(&self) -> Terrain {
        Terrain::from_name(&self.terrain).unwrap_or_default()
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
            terrain: self.terrain(),
            lines: self.lines.clamp(LINES.0, LINES.1),
            relief: self.relief.clamp(RELIEF.0, RELIEF.1),
            glow: self.glow.clamp(GLOW.0, GLOW.1),
            sheet: self.sheet,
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
/// strings, numbers and a switch, so it cannot happen.
pub fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("plain settings always convert to JSON")
}

/// The generator, for the gallery, the editor and the background service.
pub static KIND: Kind = Kind {
    id: "topo",
    title: "Topo",
    render: job,
    // No bokeh: it would blur the heights written on the map.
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

/// "topo-5"; with another terrain than the range "topo-islands-5".
pub fn file_stem(settings: &Value, seed: i64) -> String {
    match read(settings).terrain() {
        Terrain::Range => format!("topo-{seed}"),
        terrain => format!("topo-{}-{seed}", terrain.name()),
    }
}

/// "Topo 5"; with another terrain than the range "Topo Islands 5".
pub fn label(settings: &Value, seed: i64) -> String {
    match read(settings).terrain() {
        Terrain::Range => format!("Topo {seed}"),
        terrain => format!("Topo {} {seed}", title_case(terrain.name())),
    }
}

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => topo::render_draft(&params, draft, cancel)?,
            None => topo::render(&params, cancel)?,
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
            key: "terrain",
            title: "Terrains",
            names: Terrain::ALL.iter().map(|t| t.name()).collect(),
            titles: Vec::new(),
        },
    ]
}

/// The palettes, own and shared, by name.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(Palette::ALL.iter().map(|p| p.name()))
}

/// A palette and a terrain from the ticked ones. With no palette ticked
/// any palette, own or shared; with no terrain ticked the terrain stays as it
/// is set, like the rest.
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
            s.terrain = name.into();
        }
    }
    write(&s)
}

/// Picks from a contact sheet: terrain, palette and seed, the rest at the
/// defaults.
pub const FAVOURITES: [(&str, &str, i64); 16] = [
    ("range", "neon", 14),
    ("range", "glacier", 7),
    ("range", "ember", 3),
    ("range", "orchid", 10),
    ("range", "forest", 9),
    ("range", "blueprint", 20),
    ("islands", "forest", 12),
    ("islands", "neon", 14),
    ("islands", "orchid", 5),
    ("highlands", "neon", 2),
    ("highlands", "glacier", 13),
    ("highlands", "ember", 4),
    // In shared palettes (docs/palettes.md).
    ("range", "abyss", 14),
    ("range", "peacock", 9),
    ("islands", "lagoon", 12),
    ("highlands", "nebula", 13),
];

/// The ranges first ("Neon 14"), then the other terrains ("Islands Forest
/// 12").
fn favourites() -> Vec<Preset> {
    FAVOURITES
        .into_iter()
        .map(|(terrain, palette, seed)| {
            let name = if terrain == Terrain::Range.name() {
                format!("{} {seed}", title_case(palette))
            } else {
                format!("{} {} {seed}", title_case(terrain), title_case(palette))
            };
            Preset {
                name,
                seed,
                settings: write(&Settings {
                    terrain: terrain.to_owned(),
                    palette: palette.to_owned(),
                    ..Settings::default()
                }),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_out_of_range_are_brought_within_it() {
        let s = read(&serde_json::json!({"lines": 9.0, "relief": 0.0, "glow": -1.0}));
        let p = s.params(1920, 540, 1);
        assert_eq!((p.lines, p.relief, p.glow), (LINES.1, RELIEF.0, GLOW.0));
    }

    #[test]
    fn the_favourites_show_every_palette_and_terrain() {
        let list = favourites();
        assert_eq!(list.len(), 16);
        for palette in Palette::ALL {
            assert!(
                list.iter()
                    .any(|f| read(&f.settings).palette == palette.name()),
                "{}",
                palette.name()
            );
        }
        for terrain in Terrain::ALL {
            let n = list
                .iter()
                .filter(|f| read(&f.settings).terrain() == *terrain)
                .count();
            // With the four in shared palettes: two ranges, an island, a
            // highland.
            let want = if *terrain == Terrain::Range { 8 } else { 4 };
            assert_eq!(n, want, "{}", terrain.name());
        }
        let mut names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), list.len(), "two favourites share a name");
    }

    #[test]
    fn a_random_pick_keeps_to_what_is_ticked() {
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["forest".into()]);
        allowed.insert("terrain".into(), vec!["islands".into(), "highlands".into()]);
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(first.palette, "forest");
        assert_eq!(
            (first.terrain.as_str(), last.terrain.as_str()),
            ("islands", "highlands")
        );
        // Nothing ticked: any palette, own or shared; the terrain stays.
        let base = serde_json::json!({ "terrain": "islands", "palette": "ember" });
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!(
            (s.palette.as_str(), s.terrain.as_str()),
            ("neon", "islands")
        );
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        // Ticked shared palettes.
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["forest".into(), "lava".into()]);
        let s = read(&random(&base, &allowed, &mut |n| n - 1));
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
        let own = p("glacier");
        assert_eq!(
            (own.palette.map(Palette::name), own.shared),
            (Some("glacier"), None)
        );
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!((s.palette, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(palette_names()[0], "neon");
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + gloaming_core::palettes::SHARED.len()
        );
    }

    #[test]
    fn the_terrain_is_the_range_unless_another_is_named() {
        assert_eq!(Settings::default().terrain, "range");
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "terrain": name }));
            assert_eq!(s.params(64, 18, 1).terrain, Terrain::Range, "{name:?}");
        }
        let s = read(&serde_json::json!({ "terrain": "islands" }));
        assert_eq!(s.params(64, 18, 1).terrain, Terrain::Islands);
    }

    #[test]
    fn the_settings_are_kept() {
        for terrain in Terrain::ALL {
            let s = Settings {
                terrain: terrain.name().to_owned(),
                palette: "glacier".into(),
                sheet: false,
                ..Settings::default()
            };
            assert_eq!(read(&write(&s)), s);
        }
        assert!(read(&serde_json::json!({ "palette": "neon" })).sheet);
    }

    #[test]
    fn another_terrain_shows_in_the_name() {
        let range = write(&Settings::default());
        assert_eq!(
            (file_stem(&range, 5), label(&range, 5)),
            ("topo-5".into(), "Topo 5".into())
        );
        let islands = serde_json::json!({ "terrain": "islands" });
        assert_eq!(
            (file_stem(&islands, 5), label(&islands, 5)),
            ("topo-islands-5".into(), "Topo Islands 5".into())
        );
    }
}
