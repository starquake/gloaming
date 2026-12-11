//! Flow: the controls for `gloaming_core::flow`.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::flow::{GLOW, LINES, Palette, Pattern, SWIRL};
use gloaming_scenes::generators::flow::{KIND, Settings, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    pattern: adw::ComboRow,
    palette: adw::ComboRow,
    lines: gtk::Scale,
    swirl: gtk::Scale,
    glow: gtk::Scale,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            pattern: Pattern::ALL
                .get(self.pattern.selected() as usize)
                .copied()
                .unwrap_or_default()
                .name()
                .to_owned(),
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| Palette::ALL.get(n))
                .map_or_default(|p| p.name().to_owned()),
            lines: self.lines.value(),
            swirl: self.swirl.value(),
            glow: self.glow.value(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = Palette::ALL
            .iter()
            .position(|p| p.name() == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        let pattern = Pattern::ALL
            .iter()
            .position(|p| *p == s.pattern())
            .unwrap_or(0);
        self.pattern.set_selected(pattern as u32);
        self.lines.set_value(s.lines);
        self.swirl.set_value(s.swirl);
        self.glow.set_value(s.glow);
    }
}

pub(crate) struct Flow {
    inner: Rc<Inner>,
}

impl Flow {
    pub(crate) fn new() -> Flow {
        let patterns: Vec<&str> = Pattern::ALL.iter().map(|p| p.name()).collect();
        let pattern = choice_row("Pattern", None, &patterns);
        pattern.set_subtitle("The shape the lines follow");
        let palettes: Vec<&str> = Palette::ALL.iter().map(|p| p.name()).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let (lines_row, lines) = scale_row("Lines", LINES.0, LINES.1, 0.05, 0.25);
        lines_row.set_subtitle("How many lines");
        let (swirl_row, swirl) = scale_row("Swirl", SWIRL.0, SWIRL.1, 0.05, 0.25);
        swirl_row.set_subtitle("Long streams or tight eddies");
        let (glow_row, glow) = scale_row("Glow", GLOW.0, GLOW.1, 0.05, 0.25);
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&pattern);
        scene.add(&palette);
        scene.add(&lines_row);
        scene.add(&swirl_row);
        scene.add(&glow_row);

        let inner = Rc::new(Inner {
            groups: vec![scene],
            pattern,
            palette,
            lines,
            swirl,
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
        for row in [&inner.pattern, &inner.palette] {
            let f = notify(&inner);
            row.connect_selected_notify(move |_| f());
        }
        for scale in [&inner.lines, &inner.swirl, &inner.glow] {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        Flow { inner }
    }
}

impl Generator for Flow {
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
