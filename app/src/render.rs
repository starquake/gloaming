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
//! into the [`Cache`], and the gallery's thumbnails are saved for the next
//! start as well (see `gloaming_scenes::thumbs`).

use crate::cache::Cache;
use gloaming_core::Cancel;
use gloaming_core::pil::{self, Image};
pub(crate) use gloaming_scenes::render::{Job, Stop, cache_key, variation_threads};
use gloaming_scenes::thumbs;
use gtk::{gdk, glib};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// A finished RGB picture that can cross threads and become a texture
/// without another copy.
#[derive(Clone, Debug)]
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgb: glib::Bytes,
}

impl Picture {
    pub(crate) fn from_image(img: &Image) -> Picture {
        let (width, height) = pil::size(img);
        Picture {
            width,
            height,
            rgb: glib::Bytes::from_owned(pil::bytes(img)),
        }
    }

    pub(crate) fn to_image(&self) -> Image {
        pil::from_bytes("RGB", self.width, self.height, &self.rgb)
    }

    pub(crate) fn texture(&self) -> gdk::Texture {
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
pub(crate) enum Event {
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
    Saved(Result<PathBuf, String>),
    /// A day cycle got further.
    CycleProgress { done: usize, total: usize },
    /// A day cycle is built (`None`: it was cancelled).
    CycleDone(Result<Option<gloaming_core::cycle::Built>, String>),
}

/// What to do with a finished render.
pub(crate) enum Deliver {
    Preview { id: u64 },
    Thumb { batch: u64, index: usize },
}

pub(crate) struct Task {
    pub(crate) job: Job,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) seed: i64,
    /// Draft width, or `None` for the full size.
    pub(crate) draft: Option<u32>,
    /// Names this exact picture in the cache.
    pub(crate) key: String,
    /// Where the picture is saved for the next start (a thumbnail of the
    /// gallery): read from there when it is there, else written there.
    pub(crate) saved: Option<PathBuf>,
    pub(crate) deliver: Deliver,
}

struct Queue {
    tasks: VecDeque<Task>,
    /// Cancels every task taken from the queue since the last `replace`.
    cancel: Arc<AtomicBool>,
}

/// Worker threads that always work on the latest request only.
pub(crate) struct Pool {
    shared: Arc<(Mutex<Queue>, Condvar)>,
}

impl Pool {
    pub(crate) fn new(
        threads: usize,
        events: &async_channel::Sender<Event>,
        cache: &Arc<Cache>,
    ) -> Pool {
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
                .expect("the system lets the application start its render threads");
        }
        Pool { shared }
    }

    /// Cancel the renders in progress and drop the ones not started.
    pub(crate) fn cancel(&self) {
        self.replace(Vec::new());
    }

    /// Cancel everything and start on `tasks` instead.
    pub(crate) fn replace(&self, tasks: Vec<Task>) {
        let (queue, wake) = &*self.shared;
        // Nothing panics while the queue is held, so it is whole even if
        // a thread panicked.
        let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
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
            let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if let Some(task) = queue.tasks.pop_front() {
                    break (task, queue.cancel.clone());
                }
                queue = wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let cancel = Cancel::new(&cancel);
        let saved = || {
            let picture = thumbs::read(task.saved.as_deref()?)?;
            Some(Picture {
                width: picture.width,
                height: picture.height,
                rgb: glib::Bytes::from_owned(picture.rgb),
            })
        };
        let picture = if let Some(picture) = cache.get(&task.key).or_else(saved) {
            picture
        } else {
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
            if let Some(file) = &task.saved {
                // Not saved: rendered again next time.
                let _ = thumbs::write(file, picture.width, picture.height, &picture.rgb);
            }
            picture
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
