//! The generators the application offers.
//!
//! Adding one takes a new module here that implements [`Generator`] and one
//! line in [`all`]. The window builds the sidebar, the settings panel, the
//! presets and the rendering from that list; it knows nothing else about a
//! generator. Seed and size are common controls and belong to the window.

mod neon;
mod synth;
mod trip;
mod widgets;

use crate::presets::Preset;
use crate::render::Job;
use std::rc::Rc;

pub trait Generator {
    /// Stable name, used in file names and to store presets.
    fn id(&self) -> &'static str;
    /// Name in the sidebar.
    fn title(&self) -> &'static str;
    fn icon_name(&self) -> &'static str;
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
        _width: u32,
        _height: u32,
        _seed: i64,
    ) -> Option<gloaming_core::synth::Params> {
        None
    }
    /// The generator's own controls, for the settings panel.
    fn groups(&self) -> Vec<adw::PreferencesGroup>;
    /// Call `f` whenever a control changes.
    fn connect_changed(&self, f: Rc<dyn Fn()>);
    /// The render function for the settings as they are now. It runs on a
    /// worker thread, so it must not touch widgets. Asked for a draft, it
    /// should give the same scene quickly at about that width; a generator
    /// without a quicker way may return the full picture.
    fn job(&self) -> Job;
    /// The settings as they are now, for presets.
    fn settings(&self) -> serde_json::Value;
    /// Set the controls from saved settings; unknown or missing fields keep
    /// their defaults.
    fn apply_settings(&self, settings: &serde_json::Value);
    /// Built-in presets.
    fn favourites(&self) -> Vec<Preset>;
    /// File name (without extension) for a picture with the current settings.
    fn file_stem(&self, seed: i64) -> String;
}

/// Every generator, in sidebar order.
pub fn all() -> Vec<Rc<dyn Generator>> {
    vec![
        Rc::new(synth::Synth::new()),
        Rc::new(trip::Trip::new()),
        Rc::new(neon::Neon::new()),
    ]
}
