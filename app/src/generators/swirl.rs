//! Swirl: the controls for `gloaming_core::swirl`.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::swirl::{DETAIL, GLOW, Style, TURBULENCE};
use gloaming_scenes::generators::swirl::{KIND, Settings, palette_names, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    style: adw::ComboRow,
    palette: adw::ComboRow,
    turbulence: gtk::Scale,
    detail: gtk::Scale,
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
            turbulence: self.turbulence.value(),
            detail: self.detail.value(),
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
        self.turbulence.set_value(s.turbulence);
        self.detail.set_value(s.detail);
        self.glow.set_value(s.glow);
    }
}

pub(crate) struct Swirl {
    inner: Rc<Inner>,
}

impl Swirl {
    pub(crate) fn new() -> Swirl {
        let styles: Vec<&str> = Style::ALL.iter().map(|p| p.name()).collect();
        let style = choice_row("Style", None, &styles);
        style.set_subtitle("How the paint flows");
        let palettes = palette_names();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let (turbulence_row, turbulence) =
            scale_row("Turbulence", TURBULENCE.0, TURBULENCE.1, 0.05, 0.25);
        turbulence_row.set_subtitle("How much the paint folds and winds");
        let (detail_row, detail) = scale_row("Detail", DETAIL.0, DETAIL.1, 0.05, 0.25);
        detail_row.set_subtitle("How strong and fine the brush streaks are");
        let (glow_row, glow) = scale_row("Glow", GLOW.0, GLOW.1, 0.05, 0.25);
        glow_row.set_subtitle("How vivid and bright the paint is");
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&style);
        scene.add(&palette);
        scene.add(&turbulence_row);
        scene.add(&detail_row);
        scene.add(&glow_row);

        let inner = Rc::new(Inner {
            groups: vec![scene],
            style,
            palette,
            turbulence,
            detail,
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
        for scale in [&inner.turbulence, &inner.detail, &inner.glow] {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        Swirl { inner }
    }
}

impl Generator for Swirl {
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
