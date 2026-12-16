//! Swirl: settings, presets and rendering for `gloaming_core::swirl`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::pil::Grain;
use gloaming_core::swirl::{self, DETAIL, GLOW, Palette, Params, Style, TURBULENCE};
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
    /// A [`Style`] name; an unknown or empty one is paint.
    pub style: String,
    /// How much the flow folds and winds, as a share of the usual, 0.4-2.
    pub turbulence: f64,
    /// How strong and fine the streaks are, as a share of the usual, 0-2.
    pub detail: f64,
    /// How vivid and bright the paint is, 0-1.5.
    pub glow: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            style: p.style.name().to_owned(),
            turbulence: p.turbulence,
            detail: p.detail,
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
            turbulence: self.turbulence.clamp(TURBULENCE.0, TURBULENCE.1),
            detail: self.detail.clamp(DETAIL.0, DETAIL.1),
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
    id: "swirl",
    title: "Swirl",
    job,
    file_stem,
    label,
    cycle_scene: None,
    at_hour: None,
    timed: |_, _| false,
    favourites,
    options,
    random,
};

/// "swirl-5"; with another style than paint "swirl-ink-5".
pub fn file_stem(settings: &Value, seed: i64) -> String {
    match read(settings).style() {
        Style::Paint => format!("swirl-{seed}"),
        style => format!("swirl-{}-{seed}", style.name()),
    }
}

/// "Swirl 5"; with another style than paint "Swirl Ink 5".
pub fn label(settings: &Value, seed: i64) -> String {
    match read(settings).style() {
        Style::Paint => format!("Swirl {seed}"),
        style => format!("Swirl {} {seed}", title_case(style.name())),
    }
}

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => swirl::render_draft(&params, draft, cancel)?,
            None => swirl::render(&params, cancel)?,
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
    ("paint", "neon", 7),
    ("paint", "tropic", 3),
    ("paint", "ember", 5),
    ("silk", "ocean", 7),
    ("silk", "orchid", 4),
    ("silk", "tropic", 9),
    ("ink", "acid", 7),
    ("ink", "neon", 2),
    ("ink", "orchid", 6),
    ("storm", "ember", 7),
    ("storm", "ocean", 3),
    ("storm", "neon", 8),
    // In shared palettes (docs/palettes.md).
    ("paint", "viridis", 7),
    ("paint", "lagoon", 4),
    ("storm", "dracula", 5),
    ("silk", "sunrise", 1),
];

/// "Paint Neon 7", "Ink Acid 7": the style, the palette and the seed.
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
        let s = read(&serde_json::json!({"turbulence": 9.0, "detail": -1.0, "glow": -1.0}));
        let p = s.params(1920, 540, 1);
        assert_eq!(
            (p.turbulence, p.detail, p.glow),
            (TURBULENCE.1, DETAIL.0, GLOW.0)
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
        allowed.insert("palette".into(), vec!["orchid".into()]);
        allowed.insert("style".into(), vec!["silk".into(), "storm".into()]);
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(first.palette, "orchid");
        assert_eq!(
            (first.style.as_str(), last.style.as_str()),
            ("silk", "storm")
        );
        // Nothing ticked: any palette, own or shared; the style stays.
        let base = serde_json::json!({ "style": "ink", "palette": "acid" });
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!((s.palette.as_str(), s.style.as_str()), ("neon", "ink"));
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        // Ticked shared palettes.
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["orchid".into(), "lava".into()]);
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
    fn the_style_is_paint_unless_another_is_named() {
        assert_eq!(Settings::default().style, "paint");
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "style": name }));
            assert_eq!(s.params(64, 18, 1).style, Style::Paint, "{name:?}");
        }
        let s = read(&serde_json::json!({ "style": "storm" }));
        assert_eq!(s.params(64, 18, 1).style, Style::Storm);
    }

    #[test]
    fn the_settings_are_kept() {
        for style in Style::ALL {
            let s = Settings {
                style: style.name().to_owned(),
                palette: "ocean".into(),
                turbulence: 1.5,
                ..Settings::default()
            };
            assert_eq!(read(&write(&s)), s);
        }
    }

    #[test]
    fn another_style_shows_in_the_name() {
        let paint = write(&Settings::default());
        assert_eq!(
            (file_stem(&paint, 5), label(&paint, 5)),
            ("swirl-5".into(), "Swirl 5".into())
        );
        let ink = serde_json::json!({ "style": "ink" });
        assert_eq!(
            (file_stem(&ink, 5), label(&ink, 5)),
            ("swirl-ink-5".into(), "Swirl Ink 5".into())
        );
    }
}
