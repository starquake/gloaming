//! Trip: the controls for `gloaming_core::trip`.

use super::Generator;
use super::widgets::{Listeners, SEED_PICKS, choice_row};
use crate::presets::Preset;
use crate::render::Job;
use adw::prelude::*;
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::trip::{self, Colours, Look, Mirror, Palette, Params, Style};
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use std::sync::Arc;

/// What the controls hold; also the format of a preset. An empty name
/// means the seed picks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    style: String,
    palette: String,
    look: String,
    mirror: String,
}

impl Settings {
    fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        Params {
            width,
            height,
            seed,
            style: Style::from_name(&self.style),
            colours: Colours::from_name(&self.palette),
            look: Look::from_name(&self.look),
            mirror: Mirror::from_name(&self.mirror),
            grain: Grain::Random,
        }
    }
}

/// Rows the pattern is worked out at for any picture at least that high
/// (`FIELD_HEIGHT` in the core module).
const FIELD_HEIGHT: u32 = 540;

/// The size to render a draft at. The pattern is the same for every
/// picture of at least 540 rows, so a draft is rendered at that height (or
/// larger, when more pixels are asked for) and not below it.
fn draft_size(width: u32, height: u32, draft: u32) -> (u32, u32) {
    let wanted = f64::from(draft) / f64::from(width);
    let floor = f64::from(FIELD_HEIGHT.min(height)) / f64::from(height);
    let k = wanted.max(floor).min(1.0);
    // Even sizes, so mirrored halves meet as they do in the full picture.
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
    (even(f64::from(width) * k), even(f64::from(height) * k))
}

struct Inner {
    group: adw::PreferencesGroup,
    style: adw::ComboRow,
    palette: adw::ComboRow,
    look: adw::ComboRow,
    mirror: adw::ComboRow,
    names: [Vec<&'static str>; 4],
    listeners: Listeners,
}

impl Inner {
    fn rows(&self) -> [&adw::ComboRow; 4] {
        [&self.style, &self.palette, &self.look, &self.mirror]
    }

    fn read(&self) -> Settings {
        // Entry 0 of every list is "the seed picks".
        let name = |i: usize| {
            let selected = self.rows()[i].selected() as usize;
            selected
                .checked_sub(1)
                .and_then(|n| self.names[i].get(n))
                .map(|n| (*n).to_owned())
                .unwrap_or_default()
        };
        Settings {
            style: name(0),
            palette: name(1),
            look: name(2),
            mirror: name(3),
        }
    }

    fn write(&self, s: &Settings) {
        for (i, value) in [&s.style, &s.palette, &s.look, &s.mirror]
            .into_iter()
            .enumerate()
        {
            let index = self.names[i]
                .iter()
                .position(|n| n == value)
                .map_or(0, |n| n + 1);
            self.rows()[i].set_selected(index as u32);
        }
    }
}

pub struct Trip {
    inner: Rc<Inner>,
}

impl Trip {
    pub fn new() -> Trip {
        let styles: Vec<&str> = Style::ALL.iter().map(|v| v.name()).collect();
        let mut palettes: Vec<&str> = Palette::ALL.iter().map(|v| v.name()).collect();
        palettes.push(Colours::Random.name());
        let looks: Vec<&str> = Look::ALL.iter().map(|v| v.name()).collect();
        let mirrors: Vec<&str> = Mirror::ALL.iter().map(|v| v.name()).collect();

        let style = choice_row("Style", Some(SEED_PICKS), &styles);
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        palette.set_subtitle("“Random” makes new colours from the seed");
        let look = choice_row("Look", Some(SEED_PICKS), &looks);
        let mirror = choice_row("Mirror", Some(SEED_PICKS), &mirrors);
        mirror.set_subtitle("X: the right screen mirrors the left");
        let group = adw::PreferencesGroup::builder().title("Pattern").build();
        for row in [&style, &palette, &look, &mirror] {
            group.add(row);
        }
        let inner = Rc::new(Inner {
            group,
            style,
            palette,
            look,
            mirror,
            names: [styles, palettes, looks, mirrors],
            listeners: Listeners::default(),
        });
        for row in inner.rows() {
            let weak = Rc::downgrade(&inner);
            row.connect_selected_notify(move |_| {
                if let Some(inner) = weak.upgrade() {
                    inner.listeners.emit();
                }
            });
        }
        Trip { inner }
    }
}

impl Generator for Trip {
    fn id(&self) -> &'static str {
        "trip"
    }

    fn title(&self) -> &'static str {
        "Trip"
    }

    fn icon_name(&self) -> &'static str {
        "color-select-symbolic"
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        vec![self.inner.group.clone()]
    }

    fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.inner.listeners.add(f);
    }

    fn job(&self) -> Job {
        let settings = self.inner.read();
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

    fn settings(&self) -> serde_json::Value {
        serde_json::to_value(self.inner.read()).expect("settings to JSON")
    }

    fn apply_settings(&self, settings: &serde_json::Value) {
        let settings = serde_json::from_value(settings.clone()).unwrap_or_default();
        self.inner.write(&settings);
    }

    fn favourites(&self) -> Vec<Preset> {
        Vec::new()
    }

    fn file_stem(&self, seed: i64) -> String {
        format!("trip-{seed}")
    }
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
}
