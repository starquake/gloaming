//! Topo: the controls for `gloaming_core::topo`.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::topo::{GLOW, LINES, Palette, RELIEF, Terrain};
use gloaming_scenes::generators::topo::{KIND, Settings, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    terrain: adw::ComboRow,
    palette: adw::ComboRow,
    lines: gtk::Scale,
    relief: gtk::Scale,
    glow: gtk::Scale,
    sheet: adw::SwitchRow,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            terrain: Terrain::ALL
                .get(self.terrain.selected() as usize)
                .copied()
                .unwrap_or_default()
                .name()
                .to_owned(),
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| Palette::ALL.get(n))
                .map_or_default(|p| p.name().to_owned()),
            lines: self.lines.value(),
            relief: self.relief.value(),
            glow: self.glow.value(),
            sheet: self.sheet.is_active(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = Palette::ALL
            .iter()
            .position(|p| p.name() == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        let terrain = Terrain::ALL
            .iter()
            .position(|p| *p == s.terrain())
            .unwrap_or(0);
        self.terrain.set_selected(terrain as u32);
        self.lines.set_value(s.lines);
        self.relief.set_value(s.relief);
        self.glow.set_value(s.glow);
        self.sheet.set_active(s.sheet);
    }
}

pub(crate) struct Topo {
    inner: Rc<Inner>,
}

impl Topo {
    pub(crate) fn new() -> Topo {
        let terrains: Vec<&str> = Terrain::ALL.iter().map(|p| p.name()).collect();
        let terrain = choice_row("Terrain", None, &terrains);
        terrain.set_subtitle("The kind of land");
        let palettes: Vec<&str> = Palette::ALL.iter().map(|p| p.name()).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let (lines_row, lines) = scale_row("Lines", LINES.0, LINES.1, 0.05, 0.25);
        lines_row.set_subtitle("How many contour lines");
        let (relief_row, relief) = scale_row("Relief", RELIEF.0, RELIEF.1, 0.05, 0.25);
        relief_row.set_subtitle("Smooth hills or a maze of ridges");
        let (glow_row, glow) = scale_row("Glow", GLOW.0, GLOW.1, 0.05, 0.25);
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&terrain);
        scene.add(&palette);
        scene.add(&lines_row);
        scene.add(&relief_row);
        scene.add(&glow_row);
        let sheet = adw::SwitchRow::builder()
            .title("Map Sheet")
            .subtitle("Grid, summit heights and scale bar")
            .build();
        scene.add(&sheet);

        let inner = Rc::new(Inner {
            groups: vec![scene],
            terrain,
            palette,
            lines,
            relief,
            glow,
            sheet,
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
        for row in [&inner.terrain, &inner.palette] {
            let f = notify(&inner);
            row.connect_selected_notify(move |_| f());
        }
        for scale in [&inner.lines, &inner.relief, &inner.glow] {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        let f = notify(&inner);
        inner.sheet.connect_active_notify(move |_| f());
        Topo { inner }
    }
}

impl Generator for Topo {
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
