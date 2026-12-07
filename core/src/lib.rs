//! Gloaming rendering library.
//!
//! Each generator is a function from a parameter struct to an RGB image. It
//! takes a [`Cancel`] and stops between stages when it is set.

pub mod background;
pub mod cycle;
pub mod cycle_cache;
pub mod git;
pub mod neon;
pub mod pil;
pub mod planet;
pub mod pymath;
pub mod pyrandom;
pub mod save;
pub mod screens;
pub mod synth;
pub mod trip;

use std::sync::atomic::{AtomicBool, Ordering};

/// A render was cancelled before it finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("render cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// Cancellation flag checked between rendering stages.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cancel<'a>(Option<&'a AtomicBool>);

impl<'a> Cancel<'a> {
    /// Never cancels.
    pub const NEVER: Cancel<'static> = Cancel(None);

    /// Cancels once `flag` is set.
    pub fn new(flag: &'a AtomicBool) -> Self {
        Cancel(Some(flag))
    }

    pub fn check(&self) -> Result<(), Cancelled> {
        match self.0 {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(Cancelled),
            _ => Ok(()),
        }
    }
}
