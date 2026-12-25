//! The studio: the controls for `gloaming_core::studio`, whose generators
//! all have a style, a palette and four sliders, and some a switch.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::studio::{SETS, Set};
use gloaming_scenes::generators::studio::{
    KINDS, Settings, palette_names, read, style_names, write,
};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    set: &'static Set,
    group: adw::PreferencesGroup,
    style: adw::ComboRow,
    palette: adw::ComboRow,
    sliders: Vec<gtk::Scale>,
    switch: Option<adw::SwitchRow>,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        let mut s = Settings::usual(self.set);
        if let Some(style) = self.set.styles.get(self.style.selected() as usize) {
            style.name.clone_into(&mut s.style);
        }
        s.palette = (self.palette.selected() as usize)
            .checked_sub(1)
            .and_then(|n| palette_names(self.set).get(n).copied())
            .map_or_default(str::to_owned);
        for (value, scale) in s.sliders.iter_mut().zip(&self.sliders) {
            *value = scale.value();
        }
        if let Some(switch) = &self.switch {
            s.switch = switch.is_active();
        }
        s
    }

    fn write(&self, s: &Settings) {
        let palette = palette_names(self.set)
            .iter()
            .position(|p| *p == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        self.style.set_selected(s.style() as u32);
        for (value, scale) in s.sliders.iter().zip(&self.sliders) {
            scale.set_value(*value);
        }
        if let Some(switch) = &self.switch {
            switch.set_active(s.switch);
        }
    }
}

pub(crate) struct Studio {
    kind: &'static Kind,
    inner: Rc<Inner>,
}

impl Studio {
    /// The controls of every generator of the studio, in the gallery's order.
    pub(crate) fn all() -> impl Iterator<Item = Studio> {
        KINDS
            .iter()
            .zip(SETS)
            .map(|(kind, set)| Studio::new(kind, set))
    }

    fn new(kind: &'static Kind, set: &'static Set) -> Studio {
        let style = choice_row("Style", None, &style_names(set));
        style.set_subtitle(set.style_hint);
        let palette = choice_row("Palette", Some(SEED_PICKS), &palette_names(set));
        let group = adw::PreferencesGroup::builder().title("Scene").build();
        group.add(&style);
        group.add(&palette);
        let sliders = set
            .sliders
            .iter()
            .map(|s| {
                let (row, scale) = scale_row(s.title, s.min, s.max, 0.05, 0.25);
                row.set_subtitle(s.hint);
                group.add(&row);
                scale
            })
            .collect();
        let switch = set.switch.map(|s| {
            let row = adw::SwitchRow::builder()
                .title(s.title)
                .subtitle(s.hint)
                .build();
            group.add(&row);
            row
        });
        let inner = Rc::new(Inner {
            set,
            group,
            style,
            palette,
            sliders,
            switch,
            listeners: Listeners::default(),
        });
        inner.write(&Settings::usual(set));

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
        for scale in &inner.sliders {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        if let Some(switch) = &inner.switch {
            let f = notify(&inner);
            switch.connect_active_notify(move |_| f());
        }
        Studio { kind, inner }
    }
}

impl Generator for Studio {
    fn kind(&self) -> &'static Kind {
        self.kind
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
        self.inner.write(&read(self.inner.set, settings));
    }
}
