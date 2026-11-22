//! Rendered pictures, kept on disk while the application runs so the same
//! picture with the same settings is rendered once.
//!
//! The files are raw RGB in `~/.cache/gloaming/renders`. The folder is
//! emptied when the application starts (in case it crashed last time) and
//! removed when it closes.

use crate::render::Picture;
use gtk::glib;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

struct Entry {
    file: PathBuf,
    width: u32,
    height: u32,
}

pub struct Cache {
    dir: PathBuf,
    entries: Mutex<HashMap<String, Entry>>,
}

impl Cache {
    pub fn new() -> Cache {
        let dir = glib::user_cache_dir().join("gloaming").join("renders");
        let _ = std::fs::remove_dir_all(&dir);
        Cache {
            dir,
            entries: Mutex::default(),
        }
    }

    /// The picture stored under `key`, if it is there and still readable.
    pub fn get(&self, key: &str) -> Option<Picture> {
        let (file, width, height) = {
            let entries = self.entries.lock().unwrap();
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
    pub fn put(&self, key: &str, picture: &Picture) {
        let mut entries = self.entries.lock().unwrap();
        if entries.contains_key(key) {
            return;
        }
        let file = self.dir.join(format!("{}.rgb", entries.len()));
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
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
