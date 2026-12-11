//! Neon: the controls for `gloaming_core::neon`.

use super::widgets::{
    Listeners, SEED_PICKS, choice_row, number_row, scale_row, switch_group, title_case,
};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::neon::{Palette, Shape};
use gloaming_scenes::generators::neon::{KIND, Settings, read, write};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    palette: adw::ComboRow,
    objects: adw::SpinRow,
    echo: gtk::Scale,
    shapes: Vec<adw::SwitchRow>,
    listeners: Listeners,
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| Palette::ALL.get(n))
                .map(|p| p.name().to_owned())
                .unwrap_or_default(),
            objects: self.objects.value().round() as u32,
            echo: self.echo.value(),
            shapes: Shape::ALL
                .iter()
                .zip(&self.shapes)
                .filter(|(_, row)| row.is_active())
                .map(|(shape, _)| shape.name().to_owned())
                .collect(),
        }
    }

    fn write(&self, s: &Settings) {
        let palette = Palette::ALL
            .iter()
            .position(|p| p.name() == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        self.objects.set_value(f64::from(s.objects));
        self.echo.set_value(s.echo);
        for (shape, row) in Shape::ALL.iter().zip(&self.shapes) {
            row.set_active(s.shapes.is_empty() || s.shapes.iter().any(|n| n == shape.name()));
        }
    }
}

pub struct Neon {
    inner: Rc<Inner>,
}

impl Neon {
    pub fn new() -> Neon {
        let palettes: Vec<&str> = Palette::ALL.iter().map(|p| p.name()).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &palettes);
        let objects = number_row("Objects", 1, 200, 22);
        let (echo_row, echo) = scale_row("Echo", 0.0, 1.0, 0.01, 0.1);
        echo_row.set_subtitle("Rings of smaller copies");
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&palette);
        scene.add(&objects);
        scene.add(&echo_row);

        let items: Vec<(String, &str)> = Shape::ALL
            .iter()
            .map(|s| (title_case(s.name()), ""))
            .collect();
        let (shapes_group, shapes) = switch_group("Shapes", &items);

        let inner = Rc::new(Inner {
            groups: vec![scene, shapes_group],
            palette,
            objects,
            echo,
            shapes,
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
        let f = notify(&inner);
        inner.palette.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.objects.connect_value_notify(move |_| f());
        let f = notify(&inner);
        inner.echo.connect_value_changed(move |_| f());
        for row in &inner.shapes {
            let f = notify(&inner);
            row.connect_active_notify(move |_| f());
        }
        Neon { inner }
    }
}

impl Generator for Neon {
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
