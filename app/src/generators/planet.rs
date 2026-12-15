//! Planet: the controls for `gloaming_core::planet`.

use super::widgets::{Listeners, SEED_PICKS, TimeOfDay, choice_row, scale_row};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::planet::{self, View, World};
use gloaming_scenes::generators::planet::{
    KIND, Settings, palette_names, palette_titles, read, world_description, write,
};
use serde_json::Value;
use std::rc::Rc;

struct Inner {
    groups: Vec<adw::PreferencesGroup>,
    world: adw::ComboRow,
    view: adw::ComboRow,
    clouds: gtk::Scale,
    clouds_row: adw::ActionRow,
    moon: adw::SwitchRow,
    city_lights: adw::SwitchRow,
    rings: adw::ComboRow,
    palette: adw::ComboRow,
    time: TimeOfDay,
    listeners: Listeners,
}

/// The name at a choice row's position, after "The Seed Picks".
fn picked<T: Copy>(row: &adw::ComboRow, all: &[T], name: fn(T) -> &'static str) -> String {
    (row.selected() as usize)
        .checked_sub(1)
        .and_then(|n| all.get(n))
        .map_or_default(|&v| name(v).to_owned())
}

/// A choice row's position for `name` (0: the seed picks).
fn position<T: Copy>(all: &[T], name: fn(T) -> &'static str, wanted: &str) -> u32 {
    all.iter()
        .position(|&v| name(v) == wanted)
        .map_or(0, |n| n as u32 + 1)
}

impl Inner {
    fn read(&self) -> Settings {
        Settings {
            world: picked(&self.world, &World::ALL, World::name),
            view: picked(&self.view, &View::ALL, View::name),
            clouds: self.clouds.value(),
            moon: self.moon.is_active(),
            city_lights: self.city_lights.is_active(),
            rings: match self.rings.selected() {
                1 => "yes".into(),
                2 => "no".into(),
                _ => String::new(),
            },
            palette: (self.palette.selected() as usize)
                .checked_sub(1)
                .and_then(|n| palette_names().get(n).copied())
                .map_or_default(str::to_owned),
            clock: self.time.read(),
        }
    }

    fn write(&self, s: &Settings) {
        self.world
            .set_selected(position(&World::ALL, World::name, &s.world));
        self.view
            .set_selected(position(&View::ALL, View::name, &s.view));
        self.clouds.set_value(s.clouds);
        self.moon.set_active(s.moon);
        self.city_lights.set_active(s.city_lights);
        self.rings.set_selected(match s.rings.as_str() {
            "yes" => 1,
            "no" => 2,
            _ => 0,
        });
        let palette = palette_names()
            .iter()
            .position(|p| *p == s.palette)
            .map_or(0, |n| n + 1);
        self.palette.set_selected(palette as u32);
        self.time.write(&s.clock);
    }

    fn changed(&self) {
        self.time.sync();
        self.listeners.emit();
    }
}

pub(crate) struct Planet {
    inner: Rc<Inner>,
}

impl Planet {
    pub(crate) fn new() -> Planet {
        let worlds: Vec<&str> = World::ALL.iter().map(|w| w.title()).collect();
        let world = choice_row("World", Some(SEED_PICKS), &worlds);
        let views: Vec<&str> = View::ALL.iter().map(|v| v.name()).collect();
        let view = choice_row("View", Some(SEED_PICKS), &views);
        let (clouds_row, clouds) = scale_row("Clouds", 0.0, 1.0, 0.01, 0.1);
        clouds_row.set_subtitle("How much of the sky; each world has more or less");
        clouds.add_mark(planet::DEFAULT_CLOUDS, gtk::PositionType::Bottom, None);
        let moon = adw::SwitchRow::builder().title("Moon").build();
        let city_lights = adw::SwitchRow::builder()
            .title("City Lights")
            .subtitle("On the night side")
            .build();
        let scene = adw::PreferencesGroup::builder().title("Scene").build();
        scene.add(&world);
        scene.add(&view);
        scene.add(&clouds_row);
        scene.add(&moon);
        scene.add(&city_lights);
        let rings = choice_row("Rings", Some(SEED_PICKS), &["yes", "no"]);
        scene.add(&rings);
        let titles = palette_titles();
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let palette = choice_row("Palette", Some(SEED_PICKS), &titles);
        scene.add(&palette);

        let time = TimeOfDay::new(
            "Where the sun stands for one hour of the day; off is the late-afternoon light",
        );
        let inner = Rc::new(Inner {
            groups: vec![scene, time.group.clone()],
            world,
            view,
            clouds,
            clouds_row,
            moon,
            city_lights,
            rings,
            palette,
            time,
            listeners: Listeners::default(),
        });
        inner.write(&Settings::default());
        inner.sync_subtitles();

        let notify = |inner: &Rc<Inner>| {
            let weak = Rc::downgrade(inner);
            move || {
                if let Some(inner) = weak.upgrade() {
                    inner.sync_subtitles();
                    inner.changed();
                }
            }
        };
        let f = notify(&inner);
        inner.world.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.view.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.clouds.connect_value_changed(move |_| f());
        let f = notify(&inner);
        inner.moon.connect_active_notify(move |_| f());
        let f = notify(&inner);
        inner.rings.connect_selected_notify(move |_| f());
        let f = notify(&inner);
        inner.city_lights.connect_active_notify(move |_| f());
        let f = notify(&inner);
        inner.palette.connect_selected_notify(move |_| f());
        inner.time.connect_changed(notify(&inner));
        Planet { inner }
    }
}

impl Inner {
    /// Say what the chosen world and view look like.
    fn sync_subtitles(&self) {
        let world = World::from_name(&picked(&self.world, &World::ALL, World::name));
        self.world
            .set_subtitle(world.map_or("A planet, a moon or a sun", world_description));
        // Rings only round a gas giant (which the seed may pick).
        let ringed = world.is_none_or(|w| w == World::Gas);
        self.rings.set_sensitive(ringed);
        self.rings.set_subtitle(if ringed {
            "Round a gas giant"
        } else {
            "Only round a gas giant"
        });
        // What the chosen world has no use for cannot be set, and says why;
        // with the seed picking, anything may apply.
        let clouds = world.is_none_or(World::has_clouds);
        self.clouds_row.set_sensitive(clouds);
        self.clouds_row.set_subtitle(if clouds {
            "How much of the sky; each world has more or less"
        } else {
            "A sun and a moon have no sky"
        });
        let moon = world.is_none_or(World::has_moon);
        self.moon.set_sensitive(moon);
        self.moon
            .set_subtitle(if moon { "" } else { "Not beside a sun" });
        let cities = world.is_none_or(World::has_cities);
        self.city_lights.set_sensitive(cities);
        self.city_lights.set_subtitle(if cities {
            "On the night side"
        } else {
            "Only on worlds with land to live on"
        });
        // A sun has no time of day; with the seed picking, it may or may not.
        self.time.set_available(
            world != Some(World::Sun),
            "A sun shines the same at every hour",
        );
        // Gas giants, suns and moons have palettes; a moon only its own.
        let coloured = world.is_none_or(|w| matches!(w, World::Gas | World::Sun | World::Moon));
        self.palette.set_sensitive(coloured);
        self.palette.set_subtitle(if coloured {
            "Of a gas giant or a sun; a moon takes its own only"
        } else {
            "Only for a gas giant, a sun or a moon"
        });
        let view = View::from_name(&picked(&self.view, &View::ALL, View::name));
        self.view.set_subtitle(match view {
            None => "Horizon or globe",
            Some(View::Horizon) => "The edge of a huge planet",
            Some(View::Globe) => "All of it, on one screen",
        });
    }
}

impl Generator for Planet {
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
