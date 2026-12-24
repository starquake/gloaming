//! Metropolis: the controls for `gloaming_core::metropolis`.

use super::widgets::{Listeners, SEED_PICKS, TimeOfDay, choice_row, scale_row, title_case};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::metropolis::{District, Fx, GLOW, HEIGHT, LIGHTS};
use gloaming_scenes::generators::metropolis::{
    KIND, Settings, fx_description, palette_names, read, write,
};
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
    hyperloop: adw::SwitchRow,
    fx: Vec<(Fx, adw::SwitchRow)>,
    time: TimeOfDay,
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
                .and_then(|n| palette_names().get(n).copied())
                .map_or_default(str::to_owned),
            height: self.height.value(),
            lights: self.lights.value(),
            glow: self.glow.value(),
            traffic: self.traffic.is_active(),
            hyperloop: self.hyperloop.is_active(),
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
        let palette = palette_names()
            .iter()
            .position(|p| *p == s.palette)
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
        self.hyperloop.set_active(s.hyperloop);
        let fx = s.fx();
        for (f, row) in &self.fx {
            row.set_active(fx.contains(*f));
        }
        self.time.write(&s.clock);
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
        let palettes = palette_names();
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
            .subtitle("Cars on the ground and in the air, boats, helicopters, airships")
            .build();
        scene.add(&traffic);
        let hyperloop = adw::SwitchRow::builder()
            .title("Hyperloop")
            .subtitle("Trains in a tube over some avenues")
            .build();
        scene.add(&hyperloop);

        let extras = adw::PreferencesGroup::builder().title("Extras").build();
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

        let time = TimeOfDay::new(
            "Daylight, dusk, the lit evening and the dark small hours; off is the classic night",
        );
        let inner = Rc::new(Inner {
            groups: vec![scene, extras, time.group.clone()],
            district,
            palette,
            height,
            lights,
            glow,
            traffic,
            hyperloop,
            fx,
            time,
            listeners: Listeners::default(),
        });
        inner.write(&Settings::default());

        let notify = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.time.sync();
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
        for switch in [&inner.traffic, &inner.hyperloop] {
            let f = notify(&inner);
            switch.connect_active_notify(move |_| f());
        }
        for (_, row) in &inner.fx {
            let f = notify(&inner);
            row.connect_active_notify(move |_| f());
        }
        inner.time.connect_changed(notify(&inner));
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
