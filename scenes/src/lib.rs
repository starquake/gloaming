//! What the Gloaming applications share, whatever toolkit draws them: the
//! generators as the gallery and the editor know them (settings, presets,
//! labels, rendering from stored settings), the gallery's rules for what is
//! on the desktop, saving, sizes and the remembered state.
//!
//! The GNOME application (`app`) and the macOS one (`mac`) both build on
//! this, so a scene, a preset or a rule is the same in both.

#![forbid(unsafe_code)]

pub mod config;
pub mod generators;
pub mod paths;
pub mod presets;
pub mod render;
pub mod saving;
pub mod size;
pub mod state;
pub mod wanted;
