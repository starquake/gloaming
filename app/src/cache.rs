//! Rendered pictures, kept on disk while the application runs so the same
//! picture with the same settings is rendered once.
//!
//! The files are raw RGB in `~/.cache/gloaming/renders`. The folder is
//! emptied when the application starts (in case it crashed last time).
//! When it closes it deletes its own files, named after its process, and
//! the folder once it is empty: after an update the new instance starts
//! before the old one has quit, and has its files there already.

use crate::render::Picture;
use gtk::glib;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Entry {
    file: PathBuf,
    width: u32,
    height: u32,
}

pub(crate) struct Cache {
    dir: PathBuf,
    entries: Mutex<HashMap<String, Entry>>,
}

impl Cache {
    pub(crate) fn new() -> Cache {
        let dir = glib::user_cache_dir().join("gloaming").join("renders");
        let _ = std::fs::remove_dir_all(&dir);
        Cache {
            dir,
            entries: Mutex::default(),
        }
    }

    /// The entries. A thread that panicked holding them cannot have left
    /// them half changed (an insert or a drain), so they are used anyway.
    fn entries(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The picture stored under `key`, if it is there and still readable.
    pub(crate) fn get(&self, key: &str) -> Option<Picture> {
        let (file, width, height) = {
            let entries = self.entries();
            let e = entries.get(key)?;
            (e.file.clone(), e.width, e.height)
        };
        let data = std::fs::read(file).ok()?;
        (data.len() == width as usize * height as usize * 3).then(|| Picture {
            width,
            height,
            rgb: glib::Bytes::from_owned(data),
        })
    }

    /// Store a picture. Failing to write only means it is rendered again.
    pub(crate) fn put(&self, key: &str, picture: &Picture) {
        let mut entries = self.entries();
        if entries.contains_key(key) {
            return;
        }
        let file = self
            .dir
            .join(format!("{}-{}.rgb", std::process::id(), entries.len()));
        if std::fs::create_dir_all(&self.dir).is_ok() && std::fs::write(&file, &picture.rgb).is_ok()
        {
            entries.insert(
                key.to_owned(),
                Entry {
                    file,
                    width: picture.width,
                    height: picture.height,
                },
            );
        }
    }

    /// Forget everything and delete the files.
    pub(crate) fn clear(&self) {
        for (_, entry) in self.entries().drain() {
            let _ = std::fs::remove_file(entry.file);
        }
        // Only when it is empty.
        let _ = std::fs::remove_dir(&self.dir);
    }
}
