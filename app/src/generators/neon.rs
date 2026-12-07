//! Neon: the controls for `gloaming_core::neon`.

use super::widgets::{
    Listeners, SEED_PICKS, choice_row, number_row, scale_row, switch_group, title_case,
};
use super::{Allowed, Generator, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use adw::prelude::*;
use gloaming_core::background;
use gloaming_core::neon::{self, Palette, Params, Shape};
use gloaming_core::pil::Grain;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::rc::Rc;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Empty: the seed picks.
    palette: String,
    objects: u32,
    echo: f64,
    /// The shapes to use; empty means all of them.
    shapes: Vec<String>,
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
    fn params(&self, width: u32, height: u32, seed: i64) -> Params {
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
            objects: self.objects,
            shapes: (!shapes.is_empty() && shapes.len() < Shape::ALL.len()).then_some(shapes),
            echo: self.echo,
            grain: Grain::Random,
        }
    }
}

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    palette: adw::ComboRow,
    objects: adw::SpinRow,
    echo: gtk::Scale,
    shapes: Vec<adw::SwitchRow>,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| Palette::ALL.get(n))
                .map(|p| p.name().to_owned())
                .unwrap_or_default(),
            objects: self.objects.value().round() as u32,
            echo: self.echo.value(),
            shapes: Shape::ALL
                .iter()
                .zip(&self.shapes)
                .filter(|(_, row)| row.is_active())
                .map(|(shape, _)| shape.name().to_owned())
                .collect(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = Palette::ALL
            .iter()
            .position(|p| p.name() == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        self.objects.set_value(f64::from(s.objects));
        self.echo.set_value(s.echo);
        for (shape, row) in Shape::ALL.iter().zip(&self.shapes) {
            row.set_active(s.shapes.is_empty() || s.shapes.iter().any(|n| n == shape.name()));
        }
    }
}

pub struct Neon {
    inner: Rc<Inner>,
}

impl Neon {
    pub fn new() -> Neon {
        let palettes: Vec<&str> = Palette::ALL.iter().map(|p| p.name()).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let objects = number_row("Objects", 1, 200, 22);
        let (echo_row, echo) = scale_row("Echo", 0.0, 1.0, 0.01, 0.1);
        echo_row.set_subtitle("Rings of smaller copies");
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&palette);
        scene.add(&objects);
        scene.add(&echo_row);

        let items: Vec<(String, &str)> = Shape::ALL
            .iter()
            .map(|s| (title_case(s.name()), ""))
            .collect();
        let (shapes_group, shapes) = switch_group("Shapes", &items);

        let inner = Rc::new(Inner {
            groups: vec![scene, shapes_group],
            palette,
            objects,
            echo,
            shapes,
            listeners: Listeners::default(),
        });
        inner.write(&Settings::default());

        let notify = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.listeners.emit();
                }
            }
        };
        let f = notify(&inner);
        inner.palette.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.objects.connect_value_notify(move |_| f());
        let f = notify(&inner);
        inner.echo.connect_value_changed(move |_| f());
        for row in &inner.shapes {
            let f = notify(&inner);
            row.connect_active_notify(move |_| f());
        }
        Neon { inner }
    }
}

fn read(settings: &Value) -> Settings {
    serde_json::from_value(settings.clone()).unwrap_or_default()
}

fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("settings to JSON")
}

pub static KIND: Kind = Kind {
    id: "neon",
    title: "Neon",
    job,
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
        names: Palette::ALL.iter().map(|p| p.name()).collect(),
        titles: Vec::new(),
    }]
}

/// A palette from the ticked ones; with none ticked the seed picks. The
/// rest stays as it is set.
fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    let group = &options()[0];
    let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
    s.palette = if list.is_empty() {
        String::new()
    } else {
        background::choose(&group.names, list, roll)
            .unwrap_or("")
            .to_owned()
    };
    write(&s)
}

impl Generator for Neon {
    fn kind(&self) -> &'static Kind {
        &KIND
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        self.inner.groups.clone()
    }

    fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.inner.listeners.add(f);
    }

    fn settings(&self) -> Value {
        write(&self.inner.read())
    }

    fn apply_settings(&self, settings: &Value) {
        self.inner.write(&read(settings));
    }
}

/// The owner's picks from a contact sheet: plain seeds, everything else at
/// the defaults, as `gloaming neon --seed N`. Named after the palette the
/// seed picks ("Acid 8"), which depends on the seed alone.
const FAVOURITE_SEEDS: [i64; 8] = [5, 8, 9, 16, 19, 24, 27, 30];

fn favourites() -> Vec<Preset> {
    FAVOURITE_SEEDS
        .into_iter()
        .map(|seed| Preset {
            name: format!("{} {seed}", title_case(neon::seed_palette(seed).name())),
            seed,
            settings: write(&Settings::default()),
        })
        .collect()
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
}
