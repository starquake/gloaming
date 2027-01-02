//! What a render is, for every application: a [`Job`] from a generator's
//! settings, why it may give no picture, and the name of a picture in a
//! cache. The worker threads that run the jobs belong to the applications.

use gloaming_core::pil::Image;
use gloaming_core::{Cancel, Cancelled, RenderError};
use std::sync::Arc;

/// A generator with its settings filled in: size, seed and draft width in,
/// picture out. With a draft width the result is the same scene, about that
/// many pixels wide; without, the picture at full size.
pub type Job =
    Arc<dyn Fn(u32, u32, i64, Option<u32>, &Cancel<'_>) -> Result<Image, Stop> + Send + Sync>;

/// Why a job gave no picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// It was cancelled; nobody wants the picture any more.
    Cancelled,
    /// It could not be made, with a sentence for the user.
    Failed(String),
}

/// What `work` gives, or the reason it panicked, as a sentence for the
/// user. A render runs on a thread of its own that takes one job after
/// another: a job that panics must not take the thread, and every later
/// wallpaper, with it.
///
/// # Errors
///
/// The panic's message, when `work` panicked.
pub fn catching<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|panic| {
        let reason = panic
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "no reason given".to_owned());
        format!("the renderer stopped unexpectedly: {reason}")
    })
}

impl From<Cancelled> for Stop {
    fn from(_: Cancelled) -> Stop {
        Stop::Cancelled
    }
}

impl From<RenderError> for Stop {
    fn from(e: RenderError) -> Stop {
        match e {
            RenderError::Cancelled => Stop::Cancelled,
            e => Stop::Failed(e.to_string()),
        }
    }
}

/// The name of one picture in the application's cache: what it shows, how large, and
/// the width of the draft (`None`: the full size).
pub fn cache_key(
    generator: &str,
    settings: &serde_json::Value,
    (width, height): (u32, u32),
    seed: i64,
    draft: Option<u32>,
) -> String {
    let scale = match draft {
        Some(draft) => format!("draft {draft}"),
        None => "full".to_owned(),
    };
    format!("{generator}|{settings}|{width}x{height}|{seed}|{scale}")
}

/// How many variations to render at once.
pub fn variation_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
    (cores / 2).clamp(1, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_a_reason() {
        assert_eq!(catching(|| 3), Ok(3));
        let text = catching(|| -> u8 { panic!("index {} out of range", 9) }).unwrap_err();
        assert_eq!(
            text,
            "the renderer stopped unexpectedly: index 9 out of range"
        );
        let fixed = catching(|| -> u8 { panic!("no cairo") }).unwrap_err();
        assert_eq!(fixed, "the renderer stopped unexpectedly: no cairo");
    }
}
