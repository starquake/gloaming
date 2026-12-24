//! Neon: settings, presets and rendering for `gloaming_core::neon`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::neon::{self, Palette, Params, Shape};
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
    /// How many shapes to try to fit.
    pub objects: u32,
    /// Share of the shapes that get echoes, 0-1.
    pub echo: f64,
    /// The shapes to use; empty means all of them.
    pub shapes: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            objects: p.objects,
            echo: p.echo,
            shapes: Vec::new(),
        }
    }
}

impl Settings {
    /// The generator's parameters for a picture of this size and seed.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        // In the script's order whatever order they were saved in, as
        // `--shapes` keeps it; none or all of them is "no restriction".
        let shapes: Vec<Shape> = Shape::ALL
            .iter()
            .copied()
            .filter(|s| self.shapes.iter().any(|n| n == s.name()))
            .collect();
        Params {
            width,
            height,
            seed,
            palette: Palette::from_name(&self.palette),
            shared: shared_palette(&self.palette, Palette::from_name(&self.palette).is_some()),
            objects: self.objects,
            shapes: (!shapes.is_empty() && shapes.len() < Shape::ALL.len()).then_some(shapes),
            echo: self.echo,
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
/// strings, numbers and flags, so it cannot happen.
pub fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("plain settings always convert to JSON")
}

/// The generator, for the gallery, the editor and the background service.
pub static KIND: Kind = Kind {
    id: "neon",
    title: "Neon",
    render: job,
    finishes: &[Finish::Bloom, Finish::Bokeh, Finish::Lens, Finish::Retro],
    file_stem: |_, seed| format!("neon-{seed}"),
    label: |_, seed| format!("Neon {seed}"),
    cycle_scene: None,
    at_hour: None,
    timed: |_, _| false,
    favourites,
    options,
    random,
};

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => neon::render_draft(&params, draft, cancel)?,
            None => neon::render(&params, cancel)?,
        };
        Ok(img)
    })
}

fn options() -> Vec<Options> {
    vec![Options {
        key: "palette",
        title: "Palettes",
        names: palette_names(),
        titles: Vec::new(),
    }]
}

/// The palettes, own and shared, by name.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(Palette::ALL.iter().map(|p| p.name()))
}

/// A palette from the ticked ones; with none ticked any palette, own or
/// shared. The rest stays as it is set.
pub fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    let group = &options()[0];
    let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
    background::choose(&group.names, list, roll)
        .unwrap_or_default()
        .clone_into(&mut s.palette);
    write(&s)
}

/// The owner's picks from a contact sheet: plain seeds, everything else at
/// the defaults, as `gloaming neon --seed N`. Named after the palette the
/// seed picks ("Acid 8"), which depends on the seed alone.
pub const FAVOURITE_SEEDS: [i64; 8] = [5, 8, 9, 16, 19, 24, 27, 30];

/// Four in shared palettes (docs/palettes.md), from their contact sheets:
/// palette and seed.
pub const SHARED_FAVOURITES: [(&str, i64); 4] =
    [("citrus", 8), ("nebula", 9), ("cyber", 16), ("lava", 24)];

/// "Acid 5": the palette and the seed; first those whose seed picks the
/// palette, then those in shared palettes.
fn favourites() -> Vec<Preset> {
    let own = FAVOURITE_SEEDS.into_iter().map(|seed| Preset {
        name: format!("{} {seed}", title_case(neon::seed_palette(seed).name())),
        seed,
        settings: write(&Settings::default()),
    });
    let shared = SHARED_FAVOURITES.into_iter().map(|(palette, seed)| Preset {
        name: format!("{} {seed}", title_case(palette)),
        seed,
        settings: write(&Settings {
            palette: palette.to_owned(),
            ..Settings::default()
        }),
    });
    own.chain(shared).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_or_no_shapes_is_no_restriction() {
        let mut s = Settings::default();
        assert_eq!(s.params(1920, 540, 1).shapes, None);
        s.shapes = Shape::ALL.iter().map(|s| s.name().to_owned()).collect();
        assert_eq!(s.params(1920, 540, 1).shapes, None);
        s.shapes = vec!["ball".into(), "cube".into()];
        assert_eq!(
            s.params(1920, 540, 1).shapes,
            Some(vec![Shape::Cube, Shape::Ball]),
            "in the script's order"
        );
    }

    #[test]
    fn a_random_pick_keeps_to_the_ticked_palettes() {
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["acid".into(), "opal".into()]);
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(
            (first.palette.as_str(), last.palette.as_str()),
            ("acid", "opal")
        );
        // Nothing ticked: any palette, own or shared.
        let s = read(&random(&Value::Null, &Allowed::new(), &mut |_| 0));
        assert_eq!(s.palette, "neon");
        let s = read(&random(&Value::Null, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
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
        assert_eq!((own.palette, own.shared), (Some(Palette::Ice), None));
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!((s.palette, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + gloaming_core::palettes::SHARED.len()
        );
    }
}
