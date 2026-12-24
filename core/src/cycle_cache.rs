//! Day cycles the background service has built, kept for a while.
//!
//! A cycle takes minutes to render, so the last few are kept: going back to
//! a known set of screens (docking and undocking a laptop) switches straight
//! to the cycle already made. Each cycle has a folder of its own, named after
//! the scene, the size and the settings; a small file in it says when it was
//! last used. [`prune`] removes the folders used longest ago.

use crate::cycle::Cycle;
use std::io;
use std::path::{Path, PathBuf};

const STAMP: &str = ".last-used";

/// The folder for this cycle under `root`:
/// `synthwave-city-7-7680x2160-0a1b2c`. Another size or other settings give
/// another folder, and with it another file name for GNOME to load.
pub fn folder(root: &Path, c: &Cycle) -> PathBuf {
    let (width, height) = c.scene.size();
    root.join(format!("{}-{width}x{height}-{}", c.name, c.tag()))
}

/// Note that the cycle in `dir` was used at `now` (seconds, any clock that
/// only goes forward).
///
/// # Errors
///
/// If the folder or the note in it cannot be written.
pub fn mark_used(dir: &Path, now: u64) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(STAMP), now.to_string())
}

/// When the cycle in `dir` was last used; `None` if it is not one of ours.
pub fn last_used(dir: &Path) -> Option<u64> {
    std::fs::read_to_string(dir.join(STAMP))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Keep the `keep` most recently used cycles under `root` and delete the
/// others. The folders in `protect` always stay and count towards `keep`.
/// Folders without a last-used note are not ours and are left alone.
/// Returns what was deleted.
///
/// # Errors
///
/// If `root` cannot be read (a missing `root` is not an error: nothing is
/// deleted) or a folder cannot be deleted (those deleted before are gone).
pub fn prune(root: &Path, keep: usize, protect: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut ours: Vec<(u64, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && !protect.contains(path))
        .filter_map(|path| last_used(&path).map(|used| (used, path)))
        .collect();
    // Newest first; the name settles ties so the result does not depend on
    // the order the folders are listed in.
    ours.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let room = keep.saturating_sub(protect.len());
    let mut removed = Vec::new();
    for (_, path) in ours.into_iter().skip(room) {
        std::fs::remove_dir_all(&path)?;
        removed.push(path);
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cycle::Scene;
    use crate::save::FileFormat;
    use crate::{planet, synth};

    /// A folder of its own for one test, removed when the test is done.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!(
                "gloaming-cycle-cache-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(mut paths: Vec<PathBuf>) -> Vec<String> {
        paths.sort();
        paths
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    fn cycle(width: u32, height: u32, seed: i64) -> Cycle {
        let scene = Scene::Synth(synth::Params {
            width,
            height,
            seed,
            ..synth::Params::default()
        });
        Cycle {
            name: Cycle::default_name(&scene),
            scene,
            dir: PathBuf::new(),
            dense: 0,
            fade: 60.0,
            window: None,
            format: FileFormat::Jpeg,
            right_half: false,
            jobs: 1,
            force: false,
            finish: Vec::new(),
        }
    }

    #[test]
    fn a_folder_per_scene_size_and_settings() {
        let root = Path::new("/c");
        let a = folder(root, &cycle(7680, 2160, 7));
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("synthwave-ridges-7-7680x2160-"), "{name}");
        assert_ne!(a, folder(root, &cycle(3840, 2160, 7)));
        assert_ne!(a, folder(root, &cycle(7680, 2160, 8)));
        let mut other = cycle(7680, 2160, 7);
        if let Scene::Synth(s) = &mut other.scene {
            s.sun_x = 0.3;
        }
        assert_ne!(a, folder(root, &other), "other settings, other folder");
        assert_eq!(a, folder(root, &cycle(7680, 2160, 7)));
    }

    #[test]
    fn planets_have_folders_of_their_own() {
        let root = Path::new("/c");
        let planet = |seed, clouds| {
            let scene = Scene::Planet(planet::Params {
                width: 7680,
                height: 2160,
                seed,
                world: Some(planet::World::Earth),
                clouds,
                ..planet::Params::default()
            });
            Cycle {
                name: Cycle::default_name(&scene),
                scene,
                ..cycle(7680, 2160, seed)
            }
        };
        let a = folder(root, &planet(7, 0.36));
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("planet-earth-7-7680x2160-"), "{name}");
        assert_ne!(a, folder(root, &planet(8, 0.36)));
        assert_ne!(
            a,
            folder(root, &planet(7, 0.5)),
            "other settings, other folder"
        );
        assert_ne!(a, folder(root, &cycle(7680, 2160, 7)));
        let mut smaller = planet(7, 0.36);
        if let Scene::Planet(p) = &mut smaller.scene {
            (p.width, p.height) = (3840, 2160);
        }
        assert_ne!(a, folder(root, &smaller));
    }

    #[test]
    fn the_cycles_used_longest_ago_go() {
        let scratch = Scratch::new("prune");
        let root = &scratch.0;
        for (name, used) in [("a", 10), ("b", 40), ("c", 20), ("d", 30)] {
            mark_used(&root.join(name), used).unwrap();
        }
        // Not ours: no note. And a loose file.
        std::fs::create_dir_all(root.join("someone-elses")).unwrap();
        std::fs::write(root.join("notes.txt"), "x").unwrap();

        let removed = prune(root, 2, &[]).unwrap();
        assert_eq!(names(removed), ["a", "c"]);
        assert!(root.join("b").is_dir() && root.join("d").is_dir());
        assert!(root.join("someone-elses").is_dir());
        assert!(root.join("notes.txt").is_file());

        // Using one again moves it to the front.
        mark_used(&root.join("d"), 50).unwrap();
        mark_used(&root.join("e"), 45).unwrap();
        assert_eq!(names(prune(root, 2, &[]).unwrap()), ["b"]);
    }

    #[test]
    fn protected_cycles_stay_and_count() {
        let scratch = Scratch::new("protect");
        let root = &scratch.0;
        for (name, used) in [("old", 1), ("mid", 2), ("new", 3)] {
            mark_used(&root.join(name), used).unwrap();
        }
        // Room for two; the oldest is in use, so only the newest other stays.
        let removed = prune(root, 2, &[root.join("old")]).unwrap();
        assert_eq!(names(removed), ["mid"]);
        // More protected than there is room for: nothing else stays.
        let protect = [root.join("old"), root.join("new")];
        mark_used(&root.join("x"), 9).unwrap();
        assert_eq!(names(prune(root, 1, &protect).unwrap()), ["x"]);
        assert!(root.join("old").is_dir() && root.join("new").is_dir());
    }

    #[test]
    fn nothing_to_prune_without_a_folder() {
        let removed = prune(Path::new("/nonexistent/gloaming"), 3, &[]).unwrap();
        assert_eq!(removed, Vec::<PathBuf>::new());
        assert_eq!(last_used(Path::new("/nonexistent/gloaming")), None);
    }

    #[test]
    fn built_only_when_every_frame_is_there() {
        let scratch = Scratch::new("built");
        let mut c = cycle(64, 36, 3);
        c.dir = folder(&scratch.0, &c);
        assert_eq!(c.built(), None);
        let built = crate::cycle::build(&c, &crate::Cancel::NEVER, &|_| ()).unwrap();
        assert_eq!(built.frames, 24);
        assert_eq!(c.built(), Some(built.xml.clone()));
        // A frame went missing.
        let frame = std::fs::read_dir(&c.dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "jpg"))
            .unwrap();
        std::fs::remove_file(frame).unwrap();
        assert_eq!(c.built(), None);
        // Other settings in the same folder are not this cycle.
        let again = crate::cycle::build(&c, &crate::Cancel::NEVER, &|_| ()).unwrap();
        assert_eq!(again.rendered, 1);
        let mut other = c.clone();
        if let Scene::Synth(s) = &mut other.scene {
            s.sun_x = 0.2;
        }
        assert_eq!(other.built(), None);
    }
}
