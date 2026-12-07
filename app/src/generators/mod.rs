//! The generators the application offers.
//!
//! Adding one takes a new module here with a [`Kind`] (rendering from stored
//! settings) and a [`Generator`] (its controls), and a line in [`kinds`] and
//! in [`all`]. The gallery and the editor build their tiles, menus, settings
//! panel and rendering from that list; they know nothing else about a
//! generator. The seed is a common control and belongs to the editor.

mod neon;
mod planet;
mod synth;
mod trip;
pub mod widgets;

use crate::presets::Preset;
use crate::render::Job;
use serde_json::Value;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A list of names a random pick chooses from: the themes, the palettes.
pub struct Options {
    /// The field of the generator's settings it fills.
    pub key: &'static str,
    pub title: &'static str,
    pub names: Vec<&'static str>,
    /// What to call them, in the same order; empty: the names with a
    /// capital.
    pub titles: Vec<&'static str>,
}

impl Options {
    /// "Gas Giant" for "gas", "Ridges" for "ridges".
    pub fn title_of(&self, name: &str) -> String {
        self.names
            .iter()
            .position(|n| *n == name)
            .and_then(|i| self.titles.get(i))
            .map_or_else(|| widgets::title_case(name), |t| (*t).to_owned())
    }
}

/// Which names a random pick may use, per [`Options::key`]. A missing or
/// empty list allows all of them.
pub type Allowed = BTreeMap<String, Vec<String>>;

/// Settings, width, height and seed to the scene of a day cycle.
pub type CycleScene = fn(&Value, u32, u32, i64) -> gloaming_core::cycle::Scene;

/// A generator without its controls: everything that works from stored
/// settings alone. The background service renders through this, with no
/// window open; the controls use the same functions, so both make the same
/// picture from the same settings.
pub struct Kind {
    /// Stable name, used in file names and to store presets.
    pub id: &'static str,
    /// Name in the gallery's menu and the editor's title.
    pub title: &'static str,
    /// The render function for these settings. It runs on a worker thread.
    /// Asked for a draft, it gives the same scene quickly at about that
    /// width.
    pub job: fn(&Value) -> Job,
    /// File name (without extension) for a picture.
    pub file_stem: fn(&Value, i64) -> String,
    /// What to call a picture: "Synthwave City 7".
    pub label: fn(&Value, i64) -> String,
    /// The scene for a day cycle, for generators that have a time of day.
    pub cycle_scene: Option<CycleScene>,
    /// The same settings at another hour of the day, for generators that
    /// have a time of day. A generator with this but no `cycle_scene` follows
    /// the clock with live pictures only.
    pub at_hour: Option<fn(&Value, f64) -> Value>,
    /// Whether the scene with these settings and seed has a time of day: a
    /// generator may have one while some of its scenes do not (a sun).
    pub timed: fn(&Value, i64) -> bool,
    /// Built-in presets.
    pub favourites: fn() -> Vec<Preset>,
    /// What a random pick chooses between.
    pub options: fn() -> Vec<Options>,
    /// Settings for a random pick: `base` with a choice from every list of
    /// options, within what is allowed. `roll(n)` gives a number below `n`.
    pub random: fn(&Value, &Allowed, &mut dyn FnMut(usize) -> usize) -> Value,
}

impl Kind {
    /// Whether this scene changes with the hour, so following the clock
    /// (live pictures or a day cycle) makes sense for it.
    pub fn has_time_of_day(&self, settings: &Value, seed: i64) -> bool {
        self.at_hour.is_some() && (self.timed)(settings, seed)
    }
}

/// Every generator, in the gallery's order.
pub fn kinds() -> [&'static Kind; 4] {
    [&synth::KIND, &trip::KIND, &neon::KIND, &planet::KIND]
}

/// "Synthwave or Planet": the titles of `kinds`, joined for a sentence.
pub fn titles(kinds: &[&Kind]) -> String {
    let titles: Vec<&str> = kinds.iter().map(|k| k.title).collect();
    match titles.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// The generators that have a time of day.
pub fn timed() -> Vec<&'static Kind> {
    kinds()
        .into_iter()
        .filter(|k| k.at_hour.is_some())
        .collect()
}

pub fn kind(id: &str) -> Option<&'static Kind> {
    kinds().into_iter().find(|k| k.id == id)
}

/// A generator's controls in the window.
pub trait Generator {
    fn kind(&self) -> &'static Kind;
    fn id(&self) -> &'static str {
        self.kind().id
    }
    fn title(&self) -> &'static str {
        self.kind().title
    }
    /// Whether the picture depends on the seed. Without one there is no
    /// seed control and no variations.
    fn uses_seed(&self) -> bool {
        true
    }
    /// Whether the job has a quicker way to make a smaller copy. Without
    /// one the preview is rendered at full size.
    fn has_draft(&self) -> bool {
        true
    }
    /// The scene for a day cycle, for generators that have a time of day.
    fn cycle_scene(
        &self,
        width: u32,
        height: u32,
        seed: i64,
    ) -> Option<gloaming_core::cycle::Scene> {
        let scene = self.kind().cycle_scene?;
        let settings = self.settings();
        self.kind()
            .has_time_of_day(&settings, seed)
            .then(|| scene(&settings, width, height, seed))
    }
    /// The generator's own controls, for the settings panel.
    fn groups(&self) -> Vec<adw::PreferencesGroup>;
    /// Call `f` whenever a control changes.
    fn connect_changed(&self, f: Rc<dyn Fn()>);
    /// The render function for the settings as they are now.
    fn job(&self) -> Job {
        (self.kind().job)(&self.settings())
    }
    /// The settings as they are now, for presets and the background.
    fn settings(&self) -> Value;
    /// Set the controls from saved settings; unknown or missing fields keep
    /// their defaults.
    fn apply_settings(&self, settings: &Value);
    /// File name (without extension) for a picture with the current settings.
    fn file_stem(&self, seed: i64) -> String {
        (self.kind().file_stem)(&self.settings(), seed)
    }
}

/// The controls of every generator, in the gallery's order.
pub fn all() -> Vec<Rc<dyn Generator>> {
    vec![
        Rc::new(synth::Synth::new()),
        Rc::new(trip::Trip::new()),
        Rc::new(neon::Neon::new()),
        Rc::new(planet::Planet::new()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_read_as_a_sentence() {
        assert_eq!(titles(&[]), "");
        assert_eq!(titles(&[&synth::KIND]), "Synthwave");
        assert_eq!(
            titles(&[&synth::KIND, &planet::KIND]),
            "Synthwave or Planet"
        );
        assert_eq!(titles(&kinds()), "Synthwave, Trip, Neon or Planet");
        assert_eq!(titles(&timed()), "Synthwave or Planet");
    }

    #[test]
    fn a_day_cycle_comes_with_a_time_of_day() {
        for kind in kinds() {
            // A time of day for live pictures is needed for a day cycle.
            assert!(
                kind.cycle_scene.is_none() || kind.at_hour.is_some(),
                "{}",
                kind.id
            );
        }
    }

    #[test]
    fn built_in_favourites_have_unique_names_and_render_from_their_settings() {
        for kind in kinds() {
            let favourites = (kind.favourites)();
            let mut names: Vec<&str> = favourites.iter().map(|p| p.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), favourites.len(), "{}: names repeat", kind.id);
            for preset in &favourites {
                let image = (kind.job)(&preset.settings)(
                    96,
                    54,
                    preset.seed,
                    None,
                    &gloaming_core::Cancel::NEVER,
                )
                .unwrap_or_else(|_| panic!("{} {}", kind.id, preset.name));
                assert_eq!(gloaming_core::pil::size(&image), (96, 54));
            }
        }
    }
}
