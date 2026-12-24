//! Metropolis: the controls for `gloaming_core::metropolis`.

use super::effects::EFFECTS_HINT;
use super::widgets::{Listeners, SEED_PICKS, TimeOfDay, amount_row, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::metropolis::{District, FX_MOST, Fx, GLOW, HEIGHT, LIGHTS, Style};
use gloaming_scenes::generators::metropolis::{
    KIND, STYLE_HINT, Settings, fx_description, fx_entries, fx_title, palette_names, read, write,
};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    style: adw::ComboRow,
    district: adw::ComboRow,
    palette: adw::ComboRow,
    height: gtk::Scale,
    lights: gtk::Scale,
    glow: gtk::Scale,
    traffic: adw::SwitchRow,
    hyperloop: adw::SwitchRow,
    extras: adw::PreferencesGroup,
    fx: Vec<(Fx, gtk::Scale)>,
    time: TimeOfDay,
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
            fx: {
                let mut amounts = [0.0; Fx::ALL.len()];
                for (fx, scale) in &self.fx {
                    amounts[*fx as usize] = scale.value();
                }
                fx_entries(amounts)
            },
            clock: self.time.read(),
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
        let amounts = s.fx_amounts();
        for (fx, scale) in &self.fx {
            scale.set_value(amounts[*fx as usize]);
        }
        self.time.write(&s.clock);
    }
}

pub(crate) struct Metropolis {
    inner: Rc<Inner>,
}

impl Metropolis {
    pub(crate) fn new() -> Metropolis {
        let styles: Vec<&str> = Style::ALL.iter().map(|p| p.name()).collect();
        let style = choice_row("Style", None, &styles);
        style.set_subtitle(STYLE_HINT);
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
        scene.add(&style);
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

        let extras = adw::PreferencesGroup::builder()
            .title("Extras")
            .description(EFFECTS_HINT)
            .build();
        let fx: Vec<(Fx, gtk::Scale)> = Fx::ALL
            .into_iter()
            .map(|f| {
                let (row, scale) = amount_row(&fx_title(f), fx_description(f), FX_MOST);
                extras.add(&row);
                (f, scale)
            })
            .collect();

        let time = TimeOfDay::new(
            "Daylight, dusk, the lit evening and the dark small hours; off is the classic night",
        );
        let inner = Rc::new(Inner {
            groups: vec![scene, extras.clone(), time.group.clone()],
            extras,
            style,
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
        for row in [&inner.style, &inner.district, &inner.palette] {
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
        for (_, scale) in &inner.fx {
            let f = notify(&inner);
            scale.connect_value_changed(move |_| f());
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

    fn extras(&self) -> Option<adw::PreferencesGroup> {
        Some(self.inner.extras.clone())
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
