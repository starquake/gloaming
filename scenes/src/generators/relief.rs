//! Relief: settings, presets and rendering for `gloaming_core::relief`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::relief::{self, DEPTH, GLOW, Palette, Params, SCALE, Style};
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
    /// A [`Style`] name; an unknown or empty one is the blocks.
    pub style: String,
    /// How far the pieces rise and sink, as a share of the usual, 0.4-2.
    pub depth: f64,
    /// The size of the pieces, as a share of the usual, 0.5-2.
    pub scale: f64,
    /// Strength of the coloured light, 0-1.5.
    pub glow: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            style: p.style.name().to_owned(),
            depth: p.depth,
            scale: p.scale,
            glow: p.glow,
        }
    }
}

impl Settings {
    /// The style set.
    pub fn style(&self) -> Style {
        Style::from_name(&self.style).unwrap_or_default()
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
            style: self.style(),
            depth: self.depth.clamp(DEPTH.0, DEPTH.1),
            scale: self.scale.clamp(SCALE.0, SCALE.1),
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
    id: "relief",
    title: "Relief",
    render: job,
    finishes: &[Finish::Bloom, Finish::Bokeh, Finish::Haze],
    file_stem,
    label,
    cycle_scene: None,
    at_hour: None,
    timed: |_, _| false,
    favourites,
    options,
    random,
};

/// "relief-5"; with another style than the blocks "relief-paper-5".
pub fn file_stem(settings: &Value, seed: i64) -> String {
    match read(settings).style() {
        Style::Blocks => format!("relief-{seed}"),
        style => format!("relief-{}-{seed}", style.name()),
    }
}

/// "Relief 5"; with another style than the blocks "Relief Paper 5".
pub fn label(settings: &Value, seed: i64) -> String {
    match read(settings).style() {
        Style::Blocks => format!("Relief {seed}"),
        style => format!("Relief {} {seed}", title_case(style.name())),
    }
}

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => relief::render_draft(&params, draft, cancel)?,
            None => relief::render(&params, cancel)?,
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
            key: "style",
            title: "Styles",
            names: Style::ALL.iter().map(|s| s.name()).collect(),
            titles: Vec::new(),
        },
    ]
}

/// The palettes, own and shared, by name.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(Palette::ALL.iter().map(|p| p.name()))
}

/// A palette and a style from the ticked ones. With no palette ticked
/// any palette, own or shared; with no style ticked the style stays as it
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
            s.style = name.into();
        }
    }
    write(&s)
}

/// Picks from a contact sheet: style, palette and seed, the rest at the
/// defaults.
pub const FAVOURITES: [(&str, &str, i64); 16] = [
    ("blocks", "ember", 3),
    ("blocks", "ice", 11),
    ("blocks", "gold", 9),
    ("paper", "ice", 3),
    ("paper", "neon", 6),
    ("paper", "jade", 14),
    ("facets", "mono", 5),
    ("facets", "ice", 2),
    ("stone", "gold", 8),
    ("stone", "jade", 2),
    ("hex", "neon", 6),
    ("hex", "ember", 6),
    // In shared palettes (docs/palettes.md).
    ("blocks", "copper", 3),
    ("paper", "opal", 3),
    ("hex", "lagoon", 6),
    ("paper", "sunrise", 6),
];

/// "Blocks Ember 3", "Paper Ice 3": the style, the palette and the seed.
fn favourites() -> Vec<Preset> {
    FAVOURITES
        .into_iter()
        .map(|(style, palette, seed)| Preset {
            name: format!("{} {} {seed}", title_case(style), title_case(palette)),
            seed,
            settings: write(&Settings {
                style: style.to_owned(),
                palette: palette.to_owned(),
                ..Settings::default()
            }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_out_of_range_are_brought_within_it() {
        let s = read(&serde_json::json!({"depth": 9.0, "scale": 0.0, "glow": -1.0}));
        let p = s.params(1920, 540, 1);
        assert_eq!((p.depth, p.scale, p.glow), (DEPTH.1, SCALE.0, GLOW.0));
    }

    #[test]
    fn the_favourites_show_every_palette_and_style() {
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
        for style in Style::ALL {
            assert!(
                list.iter().any(|f| read(&f.settings).style() == *style),
                "{}",
                style.name()
            );
        }
        let mut names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), list.len(), "two favourites share a name");
    }

    #[test]
    fn a_random_pick_keeps_to_what_is_ticked() {
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["jade".into()]);
        allowed.insert("style".into(), vec!["paper".into(), "hex".into()]);
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(first.palette, "jade");
        assert_eq!(
            (first.style.as_str(), last.style.as_str()),
            ("paper", "hex")
        );
        // Nothing ticked: any palette, own or shared; the style stays.
        let base = serde_json::json!({ "style": "stone", "palette": "ember" });
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!((s.palette.as_str(), s.style.as_str()), ("ember", "stone"));
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        // Ticked shared palettes.
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["jade".into(), "lava".into()]);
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
        let own = p("ice");
        assert_eq!(
            (own.palette.map(Palette::name), own.shared),
            (Some("ice"), None)
        );
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!((s.palette, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(palette_names()[0], "ember");
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + gloaming_core::palettes::SHARED.len()
        );
    }

    #[test]
    fn the_style_is_the_blocks_unless_another_is_named() {
        assert_eq!(Settings::default().style, "blocks");
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "style": name }));
            assert_eq!(s.params(64, 18, 1).style, Style::Blocks, "{name:?}");
        }
        let s = read(&serde_json::json!({ "style": "paper" }));
        assert_eq!(s.params(64, 18, 1).style, Style::Paper);
    }

    #[test]
    fn the_settings_are_kept() {
        for style in Style::ALL {
            let s = Settings {
                style: style.name().to_owned(),
                palette: "ice".into(),
                depth: 1.5,
                ..Settings::default()
            };
            assert_eq!(read(&write(&s)), s);
        }
    }

    #[test]
    fn another_style_shows_in_the_name() {
        let blocks = write(&Settings::default());
        assert_eq!(
            (file_stem(&blocks, 5), label(&blocks, 5)),
            ("relief-5".into(), "Relief 5".into())
        );
        let paper = serde_json::json!({ "style": "paper" });
        assert_eq!(
            (file_stem(&paper, 5), label(&paper, 5)),
            ("relief-paper-5".into(), "Relief Paper 5".into())
        );
    }
}
