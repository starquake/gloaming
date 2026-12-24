//! Tangle: settings, presets and rendering for `gloaming_core::tangle`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::tangle::{self, DENSITY, GLOW, Palette, Params, Style, THICKNESS};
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
    /// A [`Style`] name; an unknown or empty one is the worms.
    pub style: String,
    /// The width of the tubes, as a share of the usual, 0.5-2.
    pub thickness: f64,
    /// How many tubes, as a share of the usual, 0.4-2.
    pub density: f64,
    /// Brightness of the tubes in front and their glow, 0-1.5.
    pub glow: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            style: p.style.name().to_owned(),
            thickness: p.thickness,
            density: p.density,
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
            thickness: self.thickness.clamp(THICKNESS.0, THICKNESS.1),
            density: self.density.clamp(DENSITY.0, DENSITY.1),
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
    id: "tangle",
    title: "Tangle",
    render: job,
    finishes: &[Finish::Bloom, Finish::Bokeh, Finish::Retro],
    file_stem,
    label,
    cycle_scene: None,
    at_hour: None,
    timed: |_, _| false,
    favourites,
    options,
    random,
};

/// "tangle-5"; with another style than the worms "tangle-curls-5".
pub fn file_stem(settings: &Value, seed: i64) -> String {
    match read(settings).style() {
        Style::Worms => format!("tangle-{seed}"),
        style => format!("tangle-{}-{seed}", style.name()),
    }
}

/// "Tangle 5"; with another style than the worms "Tangle Curls 5".
pub fn label(settings: &Value, seed: i64) -> String {
    match read(settings).style() {
        Style::Worms => format!("Tangle {seed}"),
        style => format!("Tangle {} {seed}", title_case(style.name())),
    }
}

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => tangle::render_draft(&params, draft, cancel)?,
            None => tangle::render(&params, cancel)?,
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
    ("worms", "neon", 7),
    ("worms", "ember", 3),
    ("worms", "aurora", 5),
    ("worms", "mono", 2),
    ("ribbons", "ocean", 7),
    ("ribbons", "candy", 4),
    ("ribbons", "neon", 9),
    ("ribbons", "ember", 6),
    ("curls", "candy", 7),
    ("curls", "aurora", 3),
    ("curls", "ocean", 8),
    ("curls", "neon", 5),
    // In shared palettes (docs/palettes.md).
    ("worms", "viridis", 7),
    ("worms", "dracula", 4),
    ("ribbons", "sunrise", 1),
    ("curls", "lagoon", 6),
];

/// "Worms Neon 7", "Curls Candy 7": the style, the palette and the seed.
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
        let s = read(&serde_json::json!({"thickness": 9.0, "density": 0.0, "glow": -1.0}));
        let p = s.params(1920, 540, 1);
        assert_eq!(
            (p.thickness, p.density, p.glow),
            (THICKNESS.1, DENSITY.0, GLOW.0)
        );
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
        allowed.insert("palette".into(), vec!["aurora".into()]);
        allowed.insert("style".into(), vec!["ribbons".into(), "curls".into()]);
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(first.palette, "aurora");
        assert_eq!(
            (first.style.as_str(), last.style.as_str()),
            ("ribbons", "curls")
        );
        // Nothing ticked: any palette, own or shared; the style stays.
        let base = serde_json::json!({ "style": "curls", "palette": "candy" });
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!((s.palette.as_str(), s.style.as_str()), ("neon", "curls"));
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        // Ticked shared palettes.
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["aurora".into(), "lava".into()]);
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
        let own = p("ocean");
        assert_eq!(
            (own.palette.map(Palette::name), own.shared),
            (Some("ocean"), None)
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
    fn the_style_is_the_worms_unless_another_is_named() {
        assert_eq!(Settings::default().style, "worms");
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "style": name }));
            assert_eq!(s.params(64, 18, 1).style, Style::Worms, "{name:?}");
        }
        let s = read(&serde_json::json!({ "style": "curls" }));
        assert_eq!(s.params(64, 18, 1).style, Style::Curls);
    }

    #[test]
    fn the_settings_are_kept() {
        for style in Style::ALL {
            let s = Settings {
                style: style.name().to_owned(),
                palette: "ocean".into(),
                thickness: 1.5,
                ..Settings::default()
            };
            assert_eq!(read(&write(&s)), s);
        }
    }

    #[test]
    fn another_style_shows_in_the_name() {
        let worms = write(&Settings::default());
        assert_eq!(
            (file_stem(&worms, 5), label(&worms, 5)),
            ("tangle-5".into(), "Tangle 5".into())
        );
        let curls = serde_json::json!({ "style": "curls" });
        assert_eq!(
            (file_stem(&curls, 5), label(&curls, 5)),
            ("tangle-curls-5".into(), "Tangle Curls 5".into())
        );
    }
}
