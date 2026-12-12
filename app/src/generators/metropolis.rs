//! Metropolis: the controls for `gloaming_core::metropolis`.

use super::widgets::{Listeners, SEED_PICKS, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::metropolis::{District, GLOW, HEIGHT, LIGHTS, Palette};
use gloaming_scenes::generators::metropolis::{KIND, Settings, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    district: adw::ComboRow,
    palette: adw::ComboRow,
    height: gtk::Scale,
    lights: gtk::Scale,
    glow: gtk::Scale,
    traffic: adw::SwitchRow,
    flying: adw::SwitchRow,
    hyperloop: adw::SwitchRow,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            district: District::ALL
                .get(self.district.selected() as usize)
                .copied()
                .unwrap_or_default()
                .name()
                .to_owned(),
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| Palette::ALL.get(n))
                .map_or_default(|p| p.name().to_owned()),
            height: self.height.value(),
            lights: self.lights.value(),
            glow: self.glow.value(),
            traffic: self.traffic.is_active(),
            flying: self.flying.is_active(),
            hyperloop: self.hyperloop.is_active(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = Palette::ALL
            .iter()
            .position(|p| p.name() == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        let district = District::ALL
            .iter()
            .position(|p| *p == s.district())
            .unwrap_or(0);
        self.district.set_selected(district as u32);
        self.height.set_value(s.height);
        self.lights.set_value(s.lights);
        self.glow.set_value(s.glow);
        self.traffic.set_active(s.traffic);
        self.flying.set_active(s.flying);
        self.hyperloop.set_active(s.hyperloop);
    }
}

pub(crate) struct Metropolis {
    inner: Rc<Inner>,
}

impl Metropolis {
    pub(crate) fn new() -> Metropolis {
        let districts: Vec<&str> = District::ALL.iter().map(|p| p.name()).collect();
        let district = choice_row("District", None, &districts);
        district.set_subtitle("The kind of city");
        let palettes: Vec<&str> = Palette::ALL.iter().map(|p| p.name()).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let (height_row, height) = scale_row("Height", HEIGHT.0, HEIGHT.1, 0.05, 0.25);
        height_row.set_subtitle("How tall the towers are");
        let (lights_row, lights) = scale_row("Lights", LIGHTS.0, LIGHTS.1, 0.05, 0.25);
        lights_row.set_subtitle("How many windows are lit");
        let (glow_row, glow) = scale_row("Glow", GLOW.0, GLOW.1, 0.05, 0.25);
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&district);
        scene.add(&palette);
        scene.add(&height_row);
        scene.add(&lights_row);
        scene.add(&glow_row);
        let traffic = adw::SwitchRow::builder()
            .title("Traffic")
            .subtitle("Cars in the streets, boats on the water")
            .build();
        scene.add(&traffic);
        let flying = adw::SwitchRow::builder()
            .title("Flying Cars")
            .subtitle("Cars, helicopters and airships in the air")
            .build();
        scene.add(&flying);
        let hyperloop = adw::SwitchRow::builder()
            .title("Hyperloop")
            .subtitle("Trains in a tube over some avenues")
            .build();
        scene.add(&hyperloop);

        let inner = Rc::new(Inner {
            groups: vec![scene],
            district,
            palette,
            height,
            lights,
            glow,
            traffic,
            flying,
            hyperloop,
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
        for row in [&inner.district, &inner.palette] {
            let f = notify(&inner);
            row.connect_selected_notify(move |_| f());
        }
        for scale in [&inner.height, &inner.lights, &inner.glow] {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
        }
        for switch in [&inner.traffic, &inner.flying, &inner.hyperloop] {
            let f = notify(&inner);
            switch.connect_active_notify(move |_| f());
        }
        Metropolis { inner }
    }
}

impl Generator for Metropolis {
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
