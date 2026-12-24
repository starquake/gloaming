//! Trip: settings, presets and rendering for `gloaming_core::trip`.

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::trip::{self, Colours, Look, Mirror, Palette, Params, Style};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// What the controls hold; also the format of a preset. An empty name
/// means the seed picks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// A [`Style`] name.
    pub style: String,
    /// A palette name, own or shared, or `random` for new colours from the
    /// seed.
    pub palette: String,
    /// A [`Look`] name.
    pub look: String,
    /// A [`Mirror`] name.
    pub mirror: String,
}

impl Settings {
    /// The generator's parameters for a picture of this size and seed.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        Params {
            width,
            height,
            seed,
            style: Style::from_name(&self.style),
            colours: Colours::from_name(&self.palette),
            shared: shared_palette(&self.palette, Colours::from_name(&self.palette).is_some()),
            look: Look::from_name(&self.look),
            mirror: Mirror::from_name(&self.mirror),
            grain: Grain::Random,
        }
    }
}

/// Rows the pattern is worked out at for any picture at least that high
/// (`FIELD_HEIGHT` in the core module).
pub const FIELD_HEIGHT: u32 = 540;

/// The size to render a draft at. The pattern is the same for every
/// picture of at least 540 rows, so a draft is rendered at that height (or
/// larger, when more pixels are asked for) and not below it.
pub fn draft_size(width: u32, height: u32, draft: u32) -> (u32, u32) {
    let wanted = f64::from(draft) / f64::from(width);
    let floor = f64::from(FIELD_HEIGHT.min(height)) / f64::from(height);
    let k = wanted.max(floor).min(1.0);
    // Even sizes, so mirrored halves meet as they do in the full picture.
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
    (even(f64::from(width) * k), even(f64::from(height) * k))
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
    id: "trip",
    title: "Trip",
    render: job,
    // Flat, bright colour: a bloom would wash it out.
    finishes: &[Finish::Retro],
    file_stem: |_, seed| format!("trip-{seed}"),
    label: |_, seed| format!("Trip {seed}"),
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
        let Some(draft) = draft else {
            let (img, _) = trip::render(&settings.params(width, height, seed), cancel)?;
            return Ok(img);
        };
        let (w, h) = draft_size(width, height, draft);
        let (img, _) = trip::render(&settings.params(w, h, seed), cancel)?;
        if w <= draft {
            return Ok(img);
        }
        let small_h = (u64::from(h) * u64::from(draft) / u64::from(w)).max(1) as u32;
        Ok(pil::resize(&img, draft, small_h, Resample::Bilinear))
    })
}

/// What the palette list offers: the fixed palettes, `random`, then the
/// shared palettes.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(
        Palette::ALL
            .iter()
            .map(|v| v.name())
            .chain([Colours::Random.name()]),
    )
}

fn options() -> Vec<Options> {
    vec![
        Options {
            key: "style",
            title: "Styles",
            names: Style::ALL.iter().map(|v| v.name()).collect(),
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

/// A style and a palette from the ticked ones. With no style ticked the
/// seed picks it, as it does in the window; with no palette ticked any
/// palette, own (`random` among them) or shared. Look and mirror stay as
/// they are set.
pub fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    for group in options() {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        match group.key {
            "style" => {
                s.style = if list.is_empty() {
                    String::new()
                } else {
                    background::choose(&group.names, list, roll)
                        .unwrap_or_default()
                        .into()
                };
            }
            _ => {
                s.palette = background::choose(&group.names, list, roll)
                    .unwrap_or_default()
                    .into();
            }
        }
    }
    write(&s)
}

/// The owner's picks from a contact sheet: plain seeds, everything else
/// left to the seed, as `gloaming trip --seed N`. Named after the style the
/// seed picks ("Liquid 7"), which depends on the seed alone.
pub const FAVOURITE_SEEDS: [i64; 8] = [7, 8, 9, 16, 19, 22, 23, 27];

/// Four in shared palettes (docs/palettes.md), from their contact sheets:
/// palette and seed, the style as the seed picks it.
pub const SHARED_FAVOURITES: [(&str, i64); 4] =
    [("dusk", 8), ("peacock", 16), ("berry", 22), ("opal", 27)];

/// "Liquid 7": the style the seed picks and the seed; then those in shared
/// palettes, "Liquid Dusk 8".
fn favourites() -> Vec<Preset> {
    let style = |seed| {
        trip::resolve(&Params {
            seed,
            ..Params::default()
        })
        .style
        .name()
    };
    let own = FAVOURITE_SEEDS.into_iter().map(|seed| Preset {
        name: format!("{} {seed}", title_case(style(seed))),
        seed,
        settings: write(&Settings::default()),
    });
    let shared = SHARED_FAVOURITES.into_iter().map(|(palette, seed)| Preset {
        name: format!("{} {} {seed}", title_case(style(seed)), title_case(palette)),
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
    fn drafts_keep_the_pattern_height() {
        assert_eq!(draft_size(7680, 2160, 1920), (1920, 540));
        // A thumbnail still renders 540 rows and is scaled down afterwards.
        assert_eq!(draft_size(7680, 2160, 768), (1920, 540));
        assert_eq!(draft_size(7680, 2160, 2880), (2880, 810));
        // Never larger than the picture.
        assert_eq!(draft_size(1280, 360, 1920), (1280, 360));
    }

    #[test]
    fn empty_names_let_the_seed_pick() {
        let p = Settings::default().params(1920, 540, 3);
        assert_eq!(
            (p.style, p.colours, p.look, p.mirror),
            (None, None, None, None)
        );
        let s = Settings {
            palette: "random".into(),
            mirror: "xy".into(),
            ..Settings::default()
        };
        let p = s.params(1920, 540, 3);
        assert_eq!(p.colours, Some(Colours::Random));
        assert_eq!(p.mirror, Some(Mirror::Xy));
    }

    #[test]
    fn a_shared_palette_is_used_by_name() {
        let p = |name: &str| read(&serde_json::json!({ "palette": name })).params(64, 18, 1);
        let lagoon = p("lagoon");
        assert_eq!(
            (lagoon.colours, lagoon.shared.map(|s| s.name)),
            (None, Some("lagoon"))
        );
        let own = p("fire");
        assert_eq!(
            (own.colours, own.shared),
            (Some(Colours::Fixed(Palette::Fire)), None)
        );
        for unknown in ["", "auto", "nope"] {
            let s = p(unknown);
            assert_eq!((s.colours, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(palette_names()[Palette::ALL.len()], "random");
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + 1 + gloaming_core::palettes::SHARED.len()
        );
    }

    #[test]
    fn random_picks_use_the_ticked_names_or_leave_it_to_the_seed() {
        let base = write(&Settings {
            mirror: "x".into(),
            ..Settings::default()
        });
        // Nothing ticked: the seed picks the style; any palette, own or
        // shared.
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!((s.style.as_str(), s.palette.as_str()), ("", "rainbow"));
        assert_eq!(s.mirror, "x");
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["fire".into(), "opal".into()]);
        let s = read(&random(&base, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, "opal");
        let style = Style::ALL[1].name();
        let mut allowed = Allowed::new();
        allowed.insert("style".into(), vec![style.to_owned()]);
        let s = read(&random(&base, &allowed, &mut |_| 0));
        assert_eq!(s.style, style);
    }
}
