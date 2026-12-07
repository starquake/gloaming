//! Rendering off the main thread.
//!
//! Pictures are rendered by worker threads and delivered to the main loop
//! as [`Event`]s over a channel. Three pools exist: one thread for the
//! editor's preview, and a few each for its variations grid and for the
//! gallery's thumbnails. Giving a pool new work cancels what it
//! was doing (a [`gloaming_core::Cancel`] flag the generators check between
//! stages), and a pool never runs more renders than it has threads, so
//! dragging a slider cannot pile up renders in memory.
//!
//! What is on screen is rendered as a draft at about the size it is shown
//! (see `gloaming_core::synth::render_draft`); the full size is rendered
//! only when a picture is saved or set as the wallpaper. Every result goes
//! into the [`Cache`].

use crate::cache::Cache;
use gloaming_core::pil::{self, Image};
use gloaming_core::{Cancel, Cancelled};
use gtk::{gdk, glib};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// A generator with its settings filled in: size, seed and draft width in,
/// picture out. With a draft width the result is the same scene, about that
/// many pixels wide; without, the picture at full size.
pub type Job =
    Arc<dyn Fn(u32, u32, i64, Option<u32>, &Cancel) -> Result<Image, Stop> + Send + Sync>;

/// Why a job gave no picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// It was cancelled; nobody wants the picture any more.
    Cancelled,
    /// It could not be made, with a sentence for the user. No generator
    /// in the app can fail yet; one that reads files or data would.
    #[allow(dead_code)]
    Failed(String),
}

impl From<Cancelled> for Stop {
    fn from(_: Cancelled) -> Stop {
        Stop::Cancelled
    }
}

/// A finished RGB picture that can cross threads and become a texture
/// without another copy.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: glib::Bytes,
}

impl Picture {
    pub fn from_image(img: &Image) -> Picture {
        let (width, height) = pil::size(img);
        Picture {
            width,
            height,
            rgb: glib::Bytes::from_owned(pil::bytes(img)),
        }
    }

    pub fn to_image(&self) -> Image {
        pil::from_bytes("RGB", self.width, self.height, &self.rgb)
    }

    pub fn texture(&self) -> gdk::Texture {
        gdk::MemoryTexture::new(
            self.width as i32,
            self.height as i32,
            gdk::MemoryFormat::R8g8b8,
            &self.rgb,
            self.width as usize * 3,
        )
        .into()
    }
}

/// What a worker reports to the main loop.
pub enum Event {
    /// The preview render `id` finished.
    Preview { id: u64, picture: Picture },
    /// The preview render `id` could not be made.
    Failed { id: u64, message: String },
    /// Thumbnail `index` of batch `batch` (variations, or the gallery's
    /// tiles) finished.
    Thumb {
        batch: u64,
        index: usize,
        picture: Picture,
    },
    /// A picture was written to a file ("Save").
    Saved(Result<std::path::PathBuf, String>),
    /// A day cycle got further.
    CycleProgress { done: usize, total: usize },
    /// A day cycle is built (`None`: it was cancelled).
    CycleDone(Result<Option<gloaming_core::cycle::Built>, String>),
}

/// What to do with a finished render.
pub enum Deliver {
    Preview { id: u64 },
    Thumb { batch: u64, index: usize },
}

pub struct Task {
    pub job: Job,
    pub width: u32,
    pub height: u32,
    pub seed: i64,
    /// Draft width, or `None` for the full size.
    pub draft: Option<u32>,
    /// Names this exact picture in the cache.
    pub key: String,
    pub deliver: Deliver,
}

struct Queue {
    tasks: VecDeque<Task>,
    /// Cancels every task taken from the queue since the last `replace`.
    cancel: Arc<AtomicBool>,
}

/// Worker threads that always work on the latest request only.
pub struct Pool {
    shared: Arc<(Mutex<Queue>, Condvar)>,
}

impl Pool {
    pub fn new(threads: usize, events: async_channel::Sender<Event>, cache: &Arc<Cache>) -> Pool {
        let shared = Arc::new((
            Mutex::new(Queue {
                tasks: VecDeque::new(),
                cancel: Arc::new(AtomicBool::new(false)),
            }),
            Condvar::new(),
        ));
        for n in 0..threads.max(1) {
            let shared = shared.clone();
            let events = events.clone();
            let cache = cache.clone();
            std::thread::Builder::new()
                .name(format!("render-{n}"))
                .spawn(move || worker(&shared, &events, &cache))
                .expect("spawn render thread");
        }
        Pool { shared }
    }

    /// Cancel the renders in progress and drop the ones not started.
    pub fn cancel(&self) {
        self.replace(Vec::new());
    }

    /// Cancel everything and start on `tasks` instead.
    pub fn replace(&self, tasks: Vec<Task>) {
        let (queue, wake) = &*self.shared;
        let mut queue = queue.lock().unwrap();
        queue.cancel.store(true, Ordering::Relaxed);
        queue.cancel = Arc::new(AtomicBool::new(false));
        queue.tasks = tasks.into();
        wake.notify_all();
    }
}

fn worker(shared: &(Mutex<Queue>, Condvar), events: &async_channel::Sender<Event>, cache: &Cache) {
    let (queue, wake) = shared;
    loop {
        let (task, cancel) = {
            let mut queue = queue.lock().unwrap();
            loop {
                if let Some(task) = queue.tasks.pop_front() {
                    break (task, queue.cancel.clone());
                }
                queue = wake.wait(queue).unwrap();
            }
        };
        let cancel = Cancel::new(&cancel);
        let picture = match cache.get(&task.key) {
            Some(picture) => picture,
            None => {
                let render = (task.job)(task.width, task.height, task.seed, task.draft, &cancel);
                let img = match render {
                    Ok(img) => img,
                    Err(Stop::Cancelled) => continue,
                    Err(Stop::Failed(message)) => {
                        if let Deliver::Preview { id } = task.deliver {
                            let _ = events.send_blocking(Event::Failed { id, message });
                        }
                        continue;
                    }
                };
                let picture = Picture::from_image(&img);
                cache.put(&task.key, &picture);
                picture
            }
        };
        let event = match task.deliver {
            Deliver::Preview { id } => Event::Preview { id, picture },
            Deliver::Thumb { batch, index } => Event::Thumb {
                batch,
                index,
                picture,
            },
        };
        if cancel.check().is_err() {
            continue;
        }
        if events.send_blocking(event).is_err() {
            return; // the application is gone
        }
    }
}

/// The name of one picture in the [`Cache`]: what it shows, how large, and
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
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    (cores / 2).clamp(1, 4)
}
