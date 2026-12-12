//! Relief: the controls for `gloaming_core::relief`.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::relief::{DEPTH, GLOW, Palette, SCALE, Style};
use gloaming_scenes::generators::relief::{KIND, Settings, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    style: adw::ComboRow,
    palette: adw::ComboRow,
    depth: gtk::Scale,
    scale: gtk::Scale,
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
                .and_then(|n| Palette::ALL.get(n))
                .map_or_default(|p| p.name().to_owned()),
            depth: self.depth.value(),
            scale: self.scale.value(),
            glow: self.glow.value(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = Palette::ALL
            .iter()
            .position(|p| p.name() == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        let style = Style::ALL.iter().position(|p| *p == s.style()).unwrap_or(0);
        self.style.set_selected(style as u32);
        self.depth.set_value(s.depth);
        self.scale.set_value(s.scale);
        self.glow.set_value(s.glow);
    }
}

pub(crate) struct Relief {
    inner: Rc<Inner>,
}

impl Relief {
    pub(crate) fn new() -> Relief {
        let styles: Vec<&str> = Style::ALL.iter().map(|p| p.name()).collect();
        let style = choice_row("Style", None, &styles);
        style.set_subtitle("The kind of surface");
        let palettes: Vec<&str> = Palette::ALL.iter().map(|p| p.name()).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let (depth_row, depth) = scale_row("Depth", DEPTH.0, DEPTH.1, 0.05, 0.25);
        depth_row.set_subtitle("How far the pieces rise and sink");
        let (size_row, scale) = scale_row("Scale", SCALE.0, SCALE.1, 0.05, 0.25);
        size_row.set_subtitle("The size of the pieces");
        let (glow_row, glow) = scale_row("Glow", GLOW.0, GLOW.1, 0.05, 0.25);
        glow_row.set_subtitle("Strength of the coloured light");
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&style);
        scene.add(&palette);
        scene.add(&depth_row);
        scene.add(&size_row);
        scene.add(&glow_row);

        let inner = Rc::new(Inner {
            groups: vec![scene],
            style,
            palette,
            depth,
            scale,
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
        for scale in [&inner.depth, &inner.scale, &inner.glow] {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        Relief { inner }
    }
}

impl Generator for Relief {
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
