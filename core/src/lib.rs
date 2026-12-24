//! Gloaming rendering library.
//!
//! Each generator is a function from a parameter struct to an RGB image. It
//! takes a [`Cancel`] and stops between stages when it is set.

#![forbid(unsafe_code)]

pub mod background;
pub mod cycle;
pub mod cycle_cache;
pub mod finish;
pub mod flow;
pub mod git;
pub mod metropolis;
pub mod neon;
pub mod palettes;
pub mod pil;
pub mod planet;
pub mod pymath;
pub mod pyrandom;
pub mod relief;
pub mod save;
pub mod screens;
pub mod studio;
pub mod synth;
pub mod tangle;
pub mod topo;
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

/// Why a generator gave no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The render was cancelled before it finished.
    Cancelled,
    /// The picture asked for is smaller than the generator can draw.
    TooSmall {
        /// Width asked for, in pixels.
        width: u32,
        /// Height asked for, in pixels.
        height: u32,
    },
    /// cairo could not make a surface to draw on: the size is beyond what it
    /// supports (32767 pixels a side), or there was not enough memory.
    Cairo(cairo::Error),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::Cancelled => Cancelled.fmt(f),
            RenderError::TooSmall { width, height } => {
                write!(f, "picture too small: {width}x{height}")
            }
            RenderError::Cairo(e) => write!(f, "cairo: {e}"),
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RenderError::Cairo(e) => Some(e),
            RenderError::Cancelled | RenderError::TooSmall { .. } => None,
        }
    }
}

impl From<Cancelled> for RenderError {
    fn from(_: Cancelled) -> RenderError {
        RenderError::Cancelled
    }
}

impl From<cairo::Error> for RenderError {
    fn from(e: cairo::Error) -> RenderError {
        RenderError::Cairo(e)
    }
}

/// [`RenderError::TooSmall`] unless the picture is at least 4 pixels a side.
fn check_size(width: u32, height: u32) -> Result<(), RenderError> {
    if width >= 4 && height >= 4 {
        Ok(())
    } else {
        Err(RenderError::TooSmall { width, height })
    }
}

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

    /// Whether to go on.
    ///
    /// # Errors
    ///
    /// [`Cancelled`] once the flag is set.
    pub fn check(&self) -> Result<(), Cancelled> {
        match self.0 {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(Cancelled),
            _ => Ok(()),
        }
    }
}
