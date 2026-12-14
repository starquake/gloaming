//! Synthwave: the controls for `gloaming_core::synth`.

use super::widgets::{TimeOfDay, scale_row, title_case};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::synth::{Fx, Theme};
use gloaming_scenes::generators::synth::{
    KIND, Settings, fx_description, fx_unavailable, palette_names, read, write,
};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    theme: adw::ComboRow,
    palette: adw::ComboRow,
    sun_x: gtk::Scale,
    car: adw::SwitchRow,
    fx: Vec<(Fx, adw::SwitchRow)>,
    time: TimeOfDay,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            theme: Theme::ALL[self.theme.selected() as usize % Theme::ALL.len()]
                .name()
                .into(),
            palette: {
                let palettes = palette_names();
                palettes[self.palette.selected() as usize % palettes.len()].into()
            },
            sun_x: self.sun_x.value(),
            car: self.car.is_active(),
            fx: self
                .fx
                .iter()
                .filter(|(_, row)| row.is_active())
                .map(|(fx, _)| fx.name().to_owned())
                .collect(),
            clock: self.time.read(),
        }
    }

    fn write(&self, s: &Settings) {
        let index = |all: &[&str], name: &str| all.iter().position(|n| *n == name).unwrap_or(0);
        let themes = Theme::ALL.map(Theme::name);
        let palettes = palette_names();
        self.theme.set_selected(index(&themes, &s.theme) as u32);
        self.palette
            .set_selected(index(&palettes, &s.palette) as u32);
        self.sun_x.set_value(s.sun_x);
        self.car.set_active(s.car);
        let fx = s.fx();
        for (f, row) in &self.fx {
            row.set_active(fx.contains(*f));
        }
        self.time.write(&s.clock);
        self.sync();
    }

    /// Keep dependent controls in step: the car needs a road, sunrise comes
    /// before sunset, and the sun times only show when they are used.
    fn sync(&self) {
        let has_road = self.read().has_road();
        self.car.set_sensitive(has_road);
        self.car.set_subtitle(if has_road {
            ""
        } else {
            "Only on the Road and Drive themes"
        });
        // An extra that changes nothing on this theme says why and
        // cannot be switched; it keeps its tick for the other themes.
        let theme = self.read().theme();
        for (fx, row) in &self.fx {
            let unavailable = fx_unavailable(theme, *fx);
            row.set_sensitive(unavailable.is_none());
            row.set_subtitle(unavailable.unwrap_or(fx_description(*fx)));
        }
        self.time.sync();
    }

    fn changed(&self) {
        self.sync();
        let listeners = self.listeners.borrow().clone();
        for f in listeners {
            f();
        }
    }
}

pub(crate) struct Synth {
    inner: Rc<Inner>,
}

impl Synth {
    pub(crate) fn new() -> Synth {
        let defaults = Settings::default();

        // --- Scene ---------------------------------------------------------
        let names = |all: &[&str]| {
            let titles: Vec<String> = all.iter().map(|n| title_case(n)).collect();
            let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
            gtk::StringList::new(&titles)
        };
        let theme = adw::ComboRow::builder()
            .title("Theme")
            .model(&names(&Theme::ALL.map(Theme::name)))
            .build();
        let palette = adw::ComboRow::builder()
            .title("Palette")
            .model(&names(&palette_names()))
            .build();
        let (sun_row, sun_x) = scale_row("Sun Position", 0.0, 1.0, 0.01, 0.1);
        sun_row.set_subtitle("Left to right");
        sun_x.add_mark(0.5, gtk::PositionType::Bottom, None);
        let car = adw::SwitchRow::builder().title("Car").build();
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&theme);
        scene.add(&palette);
        scene.add(&sun_row);
        scene.add(&car);

        // --- Extras --------------------------------------------------------
        let extras = adw::PreferencesGroup::builder().title("Extras").build();
        let all = gtk::Button::builder().label("All").build();
        let none = gtk::Button::builder().label("None").build();
        all.add_css_class("flat");
        none.add_css_class("flat");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        buttons.append(&all);
        buttons.append(&none);
        extras.set_header_suffix(Some(&buttons));
        let fx: Vec<(Fx, adw::SwitchRow)> = Fx::ALL
            .into_iter()
            .map(|f| {
                let row = adw::SwitchRow::builder()
                    .title(title_case(f.name()))
                    .subtitle(fx_description(f))
                    .build();
                extras.add(&row);
                (f, row)
            })
            .collect();

        // --- Time of day ---------------------------------------------------
        let time = TimeOfDay::new(
            "Sky, sun, stars and city lights for one hour of the day; off is the classic evening",
        );
        let time_group = time.group.clone();

        let inner = Rc::new(Inner {
            groups: vec![scene, extras, time_group],
            theme,
            palette,
            sun_x,
            car,
            fx,
            time,
            listeners: RefCell::default(),
        });
        inner.write(&defaults);

        // --- Changes -------------------------------------------------------
        let notify = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.changed();
                }
            }
        };
        let f = notify(&inner);
        inner.theme.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.palette.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.sun_x.connect_value_changed(move |_| f());
        let f = notify(&inner);
        inner.car.connect_active_notify(move |_| f());
        for (_, row) in &inner.fx {
            let f = notify(&inner);
            row.connect_active_notify(move |_| f());
        }
        inner.time.connect_changed(notify(&inner));
        for (button, on) in [(all, true), (none, false)] {
            let weak = Rc::downgrade(&inner);
            button.connect_clicked(move |_| {
                if let Some(inner) = weak.upgrade() {
                    for (_, row) in &inner.fx {
                        row.set_active(on);
                    }
                }
            });
        }
        Synth { inner }
    }
}

impl Generator for Synth {
    fn kind(&self) -> &'static Kind {
        &KIND
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        self.inner.groups.clone()
    }

    fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.inner.listeners.borrow_mut().push(f);
    }

    fn settings(&self) -> Value {
        write(&self.inner.read())
    }

    fn apply_settings(&self, settings: &Value) {
        self.inner.write(&read(settings));
    }
}
