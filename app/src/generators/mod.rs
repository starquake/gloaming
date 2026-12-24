//! The generators' controls.
//!
//! What a generator is without its controls (its [`Kind`]: settings,
//! presets, rendering) lives in `gloaming_scenes::generators`, shared with
//! the other applications. Adding one takes a [`Kind`] there, and here a
//! module with a [`Generator`] (its controls) and a line in [`all`]. The
//! seed is a common control and belongs to the editor.

mod effects;
mod flow;
mod metropolis;
mod neon;
mod planet;
mod relief;
mod studio;
mod synth;
mod tangle;
mod topo;
mod trip;
pub(crate) mod widgets;

use crate::render::Job;
pub(crate) use gloaming_scenes::generators::{Kind, kind, kinds, timed, titles};
use serde_json::Value;
use std::rc::Rc;

/// A generator's controls in the window.
pub(crate) trait Generator {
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
    /// The group among them for the shared effects; without one they get a
    /// group of their own.
    fn extras(&self) -> Option<adw::PreferencesGroup> {
        None
    }
    /// Call `f` whenever a control changes.
    fn connect_changed(&self, f: Rc<dyn Fn()>);
    /// The render function for the settings as they are now.
    fn job(&self) -> Job {
        self.kind().job(&self.settings())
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
pub(crate) fn all() -> Vec<Rc<dyn Generator>> {
    let own: [Rc<dyn Generator>; 9] = [
        Rc::new(synth::Synth::new()),
        Rc::new(trip::Trip::new()),
        Rc::new(neon::Neon::new()),
        Rc::new(planet::Planet::new()),
        Rc::new(flow::Flow::new()),
        Rc::new(topo::Topo::new()),
        Rc::new(metropolis::Metropolis::new()),
        Rc::new(relief::Relief::new()),
        Rc::new(tangle::Tangle::new()),
    ];
    let studio = studio::Studio::all().map(|g| Rc::new(g) as Rc<dyn Generator>);
    own.into_iter()
        .chain(studio)
        .map(|g| Rc::new(effects::WithEffects::new(g)) as Rc<dyn Generator>)
        .collect()
}
