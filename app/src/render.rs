//! Rendering off the main thread.
//!
//! Pictures are rendered by worker threads and delivered to the main loop
//! as [`Event`]s over a channel. Two pools exist: one thread for the preview
//! and a few for the variations grid. Giving a pool new work cancels what it
//! was doing (a [`gloaming_core::Cancel`] flag the generators check between
//! stages), and a pool never runs more renders than it has threads, so
//! dragging a slider cannot pile up 7680x2160 renders in memory.

use gloaming_core::pil::{self, Image, Resample};
use gloaming_core::{Cancel, Cancelled};
use gtk::{gdk, glib};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// A generator with its settings filled in: size and seed in, picture out.
pub type Job = Arc<dyn Fn(u32, u32, i64, &Cancel) -> Result<Image, Cancelled> + Send + Sync>;

/// A finished RGB picture that can cross threads and become a texture
/// without another copy.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: glib::Bytes,
}

impl Picture {
    fn from_image(img: &Image) -> Picture {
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
    /// Thumbnail `index` of variations batch `batch` finished.
    Thumb {
        batch: u64,
        index: usize,
        picture: Picture,
    },
    /// A picture was written to a file ("Save").
    Saved(Result<std::path::PathBuf, String>),
    /// A picture was written for the wallpaper portal.
    WallpaperFile(Result<std::path::PathBuf, String>),
}

/// What to do with a finished render.
pub enum Deliver {
    /// Send the picture at full size.
    Preview { id: u64 },
    /// Send it scaled down to `width` pixels wide. The render itself is
    /// always full size: the size is part of the picture (BRIEF.md section 6).
    Thumb {
        batch: u64,
        index: usize,
        width: u32,
    },
}

pub struct Task {
    pub job: Job,
    pub width: u32,
    pub height: u32,
    pub seed: i64,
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
    pub fn new(threads: usize, events: async_channel::Sender<Event>) -> Pool {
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
            std::thread::Builder::new()
                .name(format!("render-{n}"))
                .spawn(move || worker(&shared, &events))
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

fn worker(shared: &(Mutex<Queue>, Condvar), events: &async_channel::Sender<Event>) {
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
        let Ok(img) = (task.job)(task.width, task.height, task.seed, &cancel) else {
            continue;
        };
        let event = match task.deliver {
            Deliver::Preview { id } => Event::Preview {
                id,
                picture: Picture::from_image(&img),
            },
            Deliver::Thumb {
                batch,
                index,
                width,
            } => {
                let width = width.min(task.width);
                let height = (u64::from(task.height) * u64::from(width) / u64::from(task.width))
                    .max(1) as u32;
                let small = pil::resize(&img, width, height, Resample::Bilinear);
                Event::Thumb {
                    batch,
                    index,
                    picture: Picture::from_image(&small),
                }
            }
        };
        if cancel.check().is_err() {
            continue;
        }
        if events.send_blocking(event).is_err() {
            return; // the application is gone
        }
    }
}

/// How many variations to render at once. A full-size render needs several
/// hundred megabytes while it runs, so this stays small.
pub fn variation_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    (cores / 2).clamp(1, 4)
}
