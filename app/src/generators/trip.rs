//! Trip: the controls for `gloaming_core::trip`.

use super::widgets::{Listeners, SEED_PICKS, choice_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::trip::{Look, Mirror, Style};
use gloaming_scenes::generators::trip::{KIND, Settings, palette_names, read, write};
use serde_json::Value;
use std::rc::Rc;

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
        let palettes = palette_names();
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
    fn kind(&self) -> &'static Kind {
        &KIND
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        vec![self.inner.group.clone()]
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
