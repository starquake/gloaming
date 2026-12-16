//! Tangle: the controls for `gloaming_core::tangle`.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::tangle::{DENSITY, GLOW, Style, THICKNESS};
use gloaming_scenes::generators::tangle::{KIND, Settings, palette_names, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    style: adw::ComboRow,
    palette: adw::ComboRow,
    thickness: gtk::Scale,
    density: gtk::Scale,
    glow: gtk::Scale,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            style: Style::ALL
                .get(self.style.selected() as usize)
                .copied()
                .unwrap_or_default()
                .name()
                .to_owned(),
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| palette_names().get(n).copied())
                .map_or_default(str::to_owned),
            thickness: self.thickness.value(),
            density: self.density.value(),
            glow: self.glow.value(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = palette_names()
            .iter()
            .position(|p| *p == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        let style = Style::ALL.iter().position(|p| *p == s.style()).unwrap_or(0);
        self.style.set_selected(style as u32);
        self.thickness.set_value(s.thickness);
        self.density.set_value(s.density);
        self.glow.set_value(s.glow);
    }
}

pub(crate) struct Tangle {
    inner: Rc<Inner>,
}

impl Tangle {
    pub(crate) fn new() -> Tangle {
        let styles: Vec<&str> = Style::ALL.iter().map(|p| p.name()).collect();
        let style = choice_row("Style", None, &styles);
        style.set_subtitle("How the tubes run");
        let palettes = palette_names();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let (thickness_row, thickness) =
            scale_row("Thickness", THICKNESS.0, THICKNESS.1, 0.05, 0.25);
        thickness_row.set_subtitle("The width of the tubes");
        let (density_row, density) = scale_row("Density", DENSITY.0, DENSITY.1, 0.05, 0.25);
        density_row.set_subtitle("How many tubes, and how much dark ground shows");
        let (glow_row, glow) = scale_row("Glow", GLOW.0, GLOW.1, 0.05, 0.25);
        glow_row.set_subtitle("Brightness of the tubes in front, and their glow");
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&style);
        scene.add(&palette);
        scene.add(&thickness_row);
        scene.add(&density_row);
        scene.add(&glow_row);

        let inner = Rc::new(Inner {
            groups: vec![scene],
            style,
            palette,
            thickness,
            density,
            glow,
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
        for row in [&inner.style, &inner.palette] {
            let f = notify(&inner);
            row.connect_selected_notify(move |_| f());
        }
        for scale in [&inner.thickness, &inner.density, &inner.glow] {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        Tangle { inner }
    }
}

impl Generator for Tangle {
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
