//! The gallery's thumbnails, saved so a start shows them at once and only
//! renders those that are missing or out of date.
//!
//! They are PNG files in the cache folder (`thumbnails` in
//! [`crate::paths::cache_dir`]), named after everything that decides the
//! picture:
//!
//! ```text
//! <build>-<scene>-<width>x<height>-<draft>.png
//! ```
//!
//! `build` changes with the version and with the program itself, so a new
//! renderer never shows an old picture; `scene` is the generator, its
//! settings and the seed; the rest is the size of the wallpaper and the
//! width of the draft. A thumbnail is found by its name alone, and tidying
//! up ([`Saved::prune`]) reads only the names.
//!
//! The built-in presets do not need that: their thumbnails are rendered
//! when the application is built ([`render_bundled`], the command line's
//! `gloaming thumbnails`) and come with it ([`bundled`]). Those are
//! pictures of the scene on one 16:10 screen, the shape of a tile, since
//! the screens of whoever runs the application are not known then. The
//! saved ones are for everything else: the user's own presets, and the
//! built-in ones where the application was built without the pictures.
//!
//! Nothing here is needed: a file that is missing, damaged or cannot be
//! written only means the thumbnail is rendered.

use crate::config::{self, Scene};
use crate::generators;
use gloaming_core::{Cancel, pil};
use serde_json::Value;
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

/// The wallpaper a bundled thumbnail is a picture of: one screen of the
/// shape of a tile.
pub const BUNDLED_SIZE: (u32, u32) = (2880, 1800);
/// The width of a bundled thumbnail: a tile on a screen with two pixels to
/// the point.
pub const BUNDLED_DRAFT: u32 = 600;
/// Names the folder of bundled thumbnails, instead of the one beside the
/// program.
pub const BUNDLED_ENV: &str = "GLOAMING_THUMBNAILS";
/// How good the bundled JPEG files are: small tiles, and a few hundred of
/// them in every copy of the application.
const BUNDLED_QUALITY: u8 = 82;
/// What a folder of bundled thumbnails was made by and of.
const STAMP_FILE: &str = "made-by";

/// A half-written file older than this was left by a crash.
const ABANDONED: Duration = Duration::from_secs(3600);

/// A thumbnail as it was rendered: `width * height * 3` bytes of RGB.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels, row by row.
    pub rgb: Vec<u8>,
}

/// FNV-1a, 64 bits: the same number for the same bytes in every build,
/// which the standard library's hasher does not promise.
struct Hash(u64);

impl Hash {
    fn new() -> Hash {
        Hash(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    /// A piece whose end is known, so two pieces never run together.
    fn piece(&mut self, tag: u8, bytes: &[u8]) {
        self.bytes(&[tag]);
        self.bytes(&(bytes.len() as u64).to_le_bytes());
        self.bytes(bytes);
    }

    /// Settings, by what they say and not how they are written: `1` and
    /// `1.0` are the same number (the macOS application's settings pass
    /// through Swift, which writes numbers its own way), and the order of
    /// an object's keys does not count.
    fn value(&mut self, value: &Value) {
        match value {
            Value::Null => self.bytes(b"n"),
            Value::Bool(true) => self.bytes(b"t"),
            Value::Bool(false) => self.bytes(b"f"),
            Value::Number(number) => {
                let whole = number.as_i64().or_else(|| {
                    let float = number.as_f64()?;
                    // Exactly representable both ways, so nothing is lost.
                    (float.fract() == 0.0 && float.abs() < 9.0e15).then_some(float as i64)
                });
                match (whole, number.as_f64()) {
                    (Some(whole), _) => self.piece(b'i', &whole.to_le_bytes()),
                    (None, Some(float)) => self.piece(b'd', &float.to_bits().to_le_bytes()),
                    (None, None) => self.piece(b'u', number.to_string().as_bytes()),
                }
            }
            Value::String(text) => self.piece(b's', text.as_bytes()),
            Value::Array(items) => {
                self.piece(b'[', &(items.len() as u64).to_le_bytes());
                for item in items {
                    self.value(item);
                }
            }
            Value::Object(map) => {
                let mut entries: Vec<_> = map.iter().collect();
                entries.sort_by(|a, b| a.0.cmp(b.0));
                self.piece(b'{', &(entries.len() as u64).to_le_bytes());
                for (key, item) in entries {
                    self.piece(b'k', key.as_bytes());
                    self.value(item);
                }
            }
        }
    }
}

fn text_hash(text: &str) -> u64 {
    let mut hash = Hash::new();
    hash.bytes(text.as_bytes());
    hash.0
}

fn scene_hash(scene: &Scene) -> u64 {
    let mut hash = Hash::new();
    hash.piece(b'g', scene.generator.as_bytes());
    hash.piece(b'e', &scene.seed.to_le_bytes());
    hash.value(&scene.settings);
    hash.0
}

/// What changes when the pictures may: the version, and the program itself
/// (its size and when it was written), so a build made while developing
/// does not show the pictures of the one before. Where the program cannot
/// be looked at, the version alone.
pub fn build_stamp() -> String {
    let program = std::env::current_exe()
        .and_then(std::fs::metadata)
        .ok()
        .map_or_default(|meta| {
            let written = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_nanos());
            format!("{} {written}", meta.len())
        });
    format!("{} {program}", env!("CARGO_PKG_VERSION"))
}

/// The folder of saved thumbnails, for one build of the renderer.
#[derive(Clone, Debug)]
pub struct Saved {
    dir: PathBuf,
    build: u64,
}

impl Saved {
    /// The thumbnails of this program, in the platform's cache folder.
    pub fn open() -> Saved {
        Saved::at(crate::paths::cache_dir().join("thumbnails"), &build_stamp())
    }

    /// Thumbnails in `dir`, made by the build `stamp` names.
    pub fn at(dir: PathBuf, stamp: &str) -> Saved {
        Saved {
            dir,
            build: text_hash(stamp),
        }
    }

    /// The file of one thumbnail: `scene` as a wallpaper of `size`,
    /// rendered as a draft `draft` pixels wide (`None`: at full size).
    pub fn file(&self, scene: &Scene, (width, height): (u32, u32), draft: Option<u32>) -> PathBuf {
        let draft = draft.map_or_else(|| "full".to_owned(), |draft| draft.to_string());
        self.dir.join(format!(
            "{:016x}-{:016x}-{width}x{height}-{draft}.png",
            self.build,
            scene_hash(scene),
        ))
    }

    /// Delete what is of no use any more: thumbnails another build made,
    /// those of scenes not among `scenes` (a preset that was deleted or
    /// changed), and anything else that got into the folder. Files being
    /// written are left alone.
    pub fn prune<'a>(&self, scenes: impl IntoIterator<Item = &'a Scene>) {
        let wanted: HashSet<String> = scenes
            .into_iter()
            .map(|scene| format!("{:016x}-{:016x}-", self.build, scene_hash(scene)))
            .collect();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let keep = if name.ends_with(".part") {
                entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .ok()
                    .and_then(|written| written.elapsed().ok())
                    .is_some_and(|age| age < ABANDONED)
            } else {
                // The two hashes and their hyphens.
                name.ends_with(".png") && name.get(..34).is_some_and(|start| wanted.contains(start))
            };
            if !keep {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Tidy up the saved thumbnails on a thread of its own: keep those of the
/// presets there are now (built in and the user's own), delete the rest.
pub fn tidy_in_background() {
    let _ = std::thread::Builder::new()
        .name("thumbnails".into())
        .spawn(|| {
            let presets = config::presets();
            Saved::open().prune(presets.iter().map(|preset| &preset.scene));
        });
}

// --- Bundled with the application -------------------------------------------------

/// The file name of a scene's bundled thumbnail. The folder belongs to one
/// build, so the name follows the scene alone.
pub fn bundled_name(scene: &Scene) -> String {
    format!("{:016x}.jpg", scene_hash(scene))
}

/// Where the thumbnails that came with the application are, if it knows:
/// `Resources/thumbnails` of the macOS application,
/// `share/gloaming/thumbnails` beside `bin` elsewhere.
fn bundled_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Some(dir) = std::env::var_os(BUNDLED_ENV) {
            return Some(PathBuf::from(dir));
        }
        let program = std::env::current_exe().ok()?;
        let beside = program.parent()?.parent()?;
        Some(if cfg!(target_os = "macos") {
            beside.join("Resources/thumbnails")
        } else {
            beside.join("share/gloaming/thumbnails")
        })
    })
    .as_deref()
}

/// The thumbnail of `scene` that came with the application (a JPEG file,
/// the whole picture of [`BUNDLED_SIZE`]); `None` for a scene that is not
/// a built-in preset, and where the application has no such pictures.
pub fn bundled(scene: &Scene) -> Option<PathBuf> {
    let file = bundled_dir()?.join(bundled_name(scene));
    file.is_file().then_some(file)
}

/// The scenes of the built-in presets, in the gallery's order.
pub fn built_in() -> Vec<Scene> {
    generators::kinds()
        .into_iter()
        .flat_map(|kind| {
            (kind.favourites)().into_iter().map(|preset| Scene {
                generator: kind.id.to_owned(),
                settings: preset.settings,
                seed: preset.seed,
            })
        })
        .collect()
}

/// Render the thumbnails of the built-in presets into `dir`, for the
/// application to take along. `progress` hears how many are done, of how
/// many. Answers how many were rendered: none when the folder already has
/// them all, made by this very program.
///
/// # Errors
///
/// A sentence saying which scene could not be rendered, or what could not
/// be written.
pub fn render_bundled(
    dir: &Path,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<usize, String> {
    render_into(dir, &built_in(), &build_stamp(), progress)
}

/// Write a bundled thumbnail: beside its place first, so a build that is
/// stopped leaves no half picture under the name.
fn write_bundled(image: &pil::Image, file: &Path) -> std::io::Result<()> {
    use std::io::Error;
    let (width, height) = pil::size(image);
    let size = |side: u32| u16::try_from(side).map_err(|_| Error::other("too large for JPEG"));
    let mut encoded = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut encoded, BUNDLED_QUALITY);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
    encoder.set_optimized_huffman_tables(true);
    encoder
        .encode(
            &pil::bytes(image),
            size(width)?,
            size(height)?,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(Error::other)?;
    let part = file.with_extension("part");
    let result = std::fs::write(&part, encoded).and_then(|()| std::fs::rename(&part, file));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn render_into(
    dir: &Path,
    scenes: &[Scene],
    stamp: &str,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<usize, String> {
    let names: Vec<String> = scenes.iter().map(bundled_name).collect();
    // Everything that decides the pictures: the program, the size, the scenes.
    let made_by = format!(
        "{stamp}\n{}x{} {BUNDLED_DRAFT} {BUNDLED_QUALITY}\n{}\n",
        BUNDLED_SIZE.0,
        BUNDLED_SIZE.1,
        names.join("\n")
    );
    let stamp_file = dir.join(STAMP_FILE);
    let complete = std::fs::read_to_string(&stamp_file).is_ok_and(|text| text == made_by)
        && names.iter().all(|name| dir.join(name).is_file());
    if complete {
        return Ok(0);
    }
    let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(failed)?;
    // Until the stamp is written again the folder counts as unfinished.
    let _ = std::fs::remove_file(&stamp_file);

    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let threads = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
    let work = || -> Result<(), String> {
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let (Some(scene), Some(name)) = (scenes.get(index), names.get(index)) else {
                return Ok(());
            };
            let what = || format!("{} (seed {})", scene.generator, scene.seed);
            let kind = generators::kind(&scene.generator)
                .ok_or_else(|| format!("no generator called {}", scene.generator))?;
            let (width, height) = BUNDLED_SIZE;
            let job = kind.job(&scene.settings);
            let image = job(
                width,
                height,
                scene.seed,
                Some(BUNDLED_DRAFT),
                &Cancel::NEVER,
            )
            .map_err(|stop| format!("{}: {stop:?}", what()))?;
            write_bundled(&image, &dir.join(name)).map_err(|e| format!("{}: {e}", what()))?;
            progress(done.fetch_add(1, Ordering::Relaxed) + 1, scenes.len());
        }
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.min(scenes.len()).max(1))
            .map(|_| scope.spawn(work))
            .collect();
        workers.into_iter().try_for_each(|worker| {
            worker
                .join()
                .unwrap_or_else(|_| Err("a render stopped unexpectedly".to_owned()))
        })
    })?;

    // Pictures of presets there were before.
    for entry in std::fs::read_dir(dir).map_err(failed)?.flatten() {
        let name = entry.file_name();
        if !names.iter().any(|wanted| name.to_str() == Some(wanted)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    std::fs::write(&stamp_file, made_by).map_err(failed)?;
    Ok(scenes.len())
}

// --- The files of the saved ones --------------------------------------------------

/// The thumbnail in `file`; `None` when there is none or it cannot be
/// read as an RGB picture, and it is to be rendered.
pub fn read(file: &Path) -> Option<Picture> {
    let data = std::fs::read(file).ok()?;
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().ok()?;
    let mut rgb = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut rgb).ok()?;
    let plain = frame.color_type == png::ColorType::Rgb && frame.bit_depth == png::BitDepth::Eight;
    rgb.truncate(frame.buffer_size());
    let pixels = (frame.width as usize).checked_mul(frame.height as usize)?;
    (plain && pixels > 0 && rgb.len() == pixels.checked_mul(3)?).then_some(Picture {
        width: frame.width,
        height: frame.height,
        rgb,
    })
}

/// Save a thumbnail (`width * height * 3` bytes of RGB) as `file`. It is
/// written beside it first and moved into place, so a reader never finds
/// half a picture.
///
/// # Errors
///
/// If `rgb` is not a picture of that size, or the folder or the file
/// cannot be written. Nothing depends on it: the thumbnail is rendered
/// again next time.
pub fn write(file: &Path, width: u32, height: u32, rgb: &[u8]) -> std::io::Result<()> {
    use std::io::Error;
    if rgb.len() != width as usize * height as usize * 3 || rgb.is_empty() {
        return Err(Error::other("not an RGB picture of this size"));
    }
    let name = file
        .file_name()
        .ok_or_else(|| Error::other("no file name"))?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(Error::other)?;
    writer.write_image_data(rgb).map_err(Error::other)?;
    writer.finish().map_err(Error::other)?;
    // Two renders of one thumbnail (two processes, say) each write their own.
    let part = file.with_file_name(format!(
        ".{}.{}.part",
        name.to_string_lossy(),
        std::process::id()
    ));
    let result = std::fs::write(&part, encoded).and_then(|()| std::fs::rename(&part, file));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A folder of its own for one test, removed when the test is done.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir =
                std::env::temp_dir().join(format!("gloaming-thumbs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Scratch(dir)
        }

        fn saved(&self, stamp: &str) -> Saved {
            Saved::at(self.0.clone(), stamp)
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scene(settings: Value, seed: i64) -> Scene {
        Scene {
            generator: "synth".into(),
            settings,
            seed,
        }
    }

    fn picture() -> Picture {
        Picture {
            width: 4,
            height: 2,
            rgb: (0..24).collect(),
        }
    }

    const SIZE: (u32, u32) = (3840, 2160);

    #[test]
    fn the_name_follows_everything_that_decides_the_picture() {
        let saved = Saved::at(PathBuf::from("/t"), "0.6.0");
        let base = scene(json!({ "mood": "city", "stars": 0.5 }), 7);
        let name = saved.file(&base, SIZE, Some(720));
        assert_eq!(name, saved.file(&base.clone(), SIZE, Some(720)));
        assert_eq!(name.parent(), Some(Path::new("/t")));
        let text = name.file_name().unwrap().to_string_lossy().into_owned();
        assert!(text.ends_with("-3840x2160-720.png"), "{text}");

        let mut others = vec![
            saved.file(
                &scene(json!({ "mood": "city", "stars": 0.5 }), 8),
                SIZE,
                Some(720),
            ),
            saved.file(
                &scene(json!({ "mood": "city", "stars": 0.6 }), 7),
                SIZE,
                Some(720),
            ),
            saved.file(
                &scene(json!({ "mood": "road", "stars": 0.5 }), 7),
                SIZE,
                Some(720),
            ),
            saved.file(&scene(json!({ "mood": "city" }), 7), SIZE, Some(720)),
            saved.file(&base, (2880, 1800), Some(720)),
            saved.file(&base, SIZE, Some(960)),
            saved.file(&base, SIZE, None),
            Saved::at(PathBuf::from("/t"), "0.6.1").file(&base, SIZE, Some(720)),
        ];
        let other_generator = Scene {
            generator: "neon".into(),
            ..base.clone()
        };
        others.push(saved.file(&other_generator, SIZE, Some(720)));
        others.push(name);
        let distinct: HashSet<_> = others.iter().collect();
        assert_eq!(distinct.len(), others.len(), "{others:?}");
    }

    #[test]
    fn the_name_does_not_follow_how_the_settings_are_written() {
        let saved = Saved::at(PathBuf::from("/t"), "0.6.0");
        let a: Value = serde_json::from_str(r#"{"a": 1, "b": [2.0, 0.5], "c": "x"}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"c": "x", "b": [2, 5e-1], "a": 1.0}"#).unwrap();
        assert_eq!(
            saved.file(&scene(a, 7), SIZE, Some(720)),
            saved.file(&scene(b, 7), SIZE, Some(720))
        );
        // What only looks alike is not the same.
        let text = saved.file(&scene(json!({ "a": "1" }), 7), SIZE, None);
        let number = saved.file(&scene(json!({ "a": 1 }), 7), SIZE, None);
        assert_ne!(text, number);
        let nested = saved.file(&scene(json!([[1], 2]), 7), SIZE, None);
        let flat = saved.file(&scene(json!([1, [2]]), 7), SIZE, None);
        assert_ne!(nested, flat);
    }

    #[test]
    fn the_build_follows_the_version() {
        assert!(build_stamp().starts_with(env!("CARGO_PKG_VERSION")));
        assert_eq!(build_stamp(), build_stamp());
    }

    #[test]
    fn a_saved_thumbnail_comes_back_as_it_was() {
        let scratch = Scratch::new("round");
        let saved = scratch.saved("a");
        let file = saved.file(&scene(Value::Null, 7), SIZE, Some(720));
        assert_eq!(read(&file), None);
        let picture = picture();
        // The folder is made when it is needed.
        write(&file, picture.width, picture.height, &picture.rgb).unwrap();
        assert_eq!(read(&file), Some(picture));
        // Only the picture is left, no half-written file.
        assert_eq!(scratch.names().len(), 1);
        // Another build does not find it.
        let other = scratch
            .saved("b")
            .file(&scene(Value::Null, 7), SIZE, Some(720));
        assert_eq!(read(&other), None);
    }

    #[test]
    fn a_damaged_file_means_rendering_again() {
        let scratch = Scratch::new("damaged");
        let saved = scratch.saved("a");
        let file = saved.file(&scene(Value::Null, 7), SIZE, Some(720));
        let picture = picture();
        write(&file, picture.width, picture.height, &picture.rgb).unwrap();
        let whole = std::fs::read(&file).unwrap();

        // Cut short, empty, and not a picture at all.
        std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
        assert_eq!(read(&file), None);
        std::fs::write(&file, b"").unwrap();
        assert_eq!(read(&file), None);
        std::fs::write(&file, b"not a picture").unwrap();
        assert_eq!(read(&file), None);
        // A picture, but not the RGB a thumbnail is.
        let mut grey = Vec::new();
        let mut encoder = png::Encoder::new(&mut grey, 2, 2);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[1, 2, 3, 4]).unwrap();
        writer.finish().unwrap();
        std::fs::write(&file, grey).unwrap();
        assert_eq!(read(&file), None);

        // Saving it again mends it.
        write(&file, picture.width, picture.height, &picture.rgb).unwrap();
        assert_eq!(read(&file), Some(picture));
    }

    #[test]
    fn the_built_in_presets_each_have_a_bundled_name() {
        let scenes = built_in();
        assert!(scenes.len() > 100, "{}", scenes.len());
        // Two presets showing the very same scene share a picture; any
        // other two must not.
        let mut by_name = std::collections::HashMap::new();
        for scene in &scenes {
            let name = bundled_name(scene);
            assert_eq!(Path::new(&name).extension(), Some("jpg".as_ref()));
            if let Some(other) = by_name.insert(name, scene) {
                assert_eq!(other, scene);
            }
        }
        // Not a built-in preset: no picture, wherever the folder is.
        assert_eq!(bundled(&scene(json!({ "no": "such" }), -1)), None);
    }

    #[test]
    fn bundled_thumbnails_are_rendered_once_per_build() {
        let scratch = Scratch::new("bundled");
        let scenes: Vec<Scene> = built_in().into_iter().take(2).collect();
        let quiet = |_: usize, _: usize| {};
        let count = AtomicUsize::new(0);
        let counted = |_: usize, total: usize| {
            assert_eq!(total, 2);
            count.fetch_add(1, Ordering::Relaxed);
        };
        assert_eq!(render_into(&scratch.0, &scenes, "a", &counted), Ok(2));
        assert_eq!(count.load(Ordering::Relaxed), 2);
        let mut names: Vec<String> = scenes.iter().map(bundled_name).collect();
        names.push(STAMP_FILE.to_owned());
        names.sort();
        assert_eq!(scratch.names(), names);
        let first = scratch.0.join(bundled_name(&scenes[0]));
        assert!(std::fs::metadata(&first).unwrap().len() > 1000);

        // Made by this build, all there: nothing to do.
        assert_eq!(render_into(&scratch.0, &scenes, "a", &quiet), Ok(0));
        // One is gone, the program changed, a preset went: made again, and
        // what is left over is deleted.
        std::fs::remove_file(&first).unwrap();
        assert_eq!(render_into(&scratch.0, &scenes, "a", &quiet), Ok(2));
        assert_eq!(render_into(&scratch.0, &scenes, "b", &quiet), Ok(2));
        assert_eq!(render_into(&scratch.0, &scenes[1..], "b", &quiet), Ok(1));
        assert!(!first.exists());
        assert_eq!(scratch.names().len(), 2);

        // A scene that cannot be rendered says so, and leaves no stamp.
        let broken = [Scene {
            generator: "nothing".into(),
            settings: Value::Null,
            seed: 1,
        }];
        let error = render_into(&scratch.0, &broken, "b", &quiet).unwrap_err();
        assert!(error.contains("nothing"), "{error}");
        assert!(!scratch.0.join(STAMP_FILE).exists());
    }

    #[test]
    fn only_a_whole_picture_is_saved() {
        let scratch = Scratch::new("whole");
        let file = scratch.0.join("x.png");
        assert!(write(&file, 4, 2, &[0; 23]).is_err());
        assert!(write(&file, 0, 0, &[]).is_err());
        assert!(!file.exists());
    }

    #[test]
    fn pruning_keeps_the_thumbnails_of_the_scenes_there_are() {
        let scratch = Scratch::new("prune");
        let saved = scratch.saved("new");
        let (kept, changed, deleted) = (
            scene(json!({ "mood": "city" }), 7),
            scene(json!({ "mood": "road" }), 7),
            scene(json!({ "mood": "city" }), 8),
        );
        let picture = picture();
        let save = |file: &Path| write(file, picture.width, picture.height, &picture.rgb).unwrap();
        // Two sizes of a scene that stays, one of each that goes, one by
        // an older build, and what does not belong.
        let small = saved.file(&kept, (2880, 1800), Some(480));
        let large = saved.file(&kept, SIZE, Some(720));
        save(&small);
        save(&large);
        save(&saved.file(&changed, SIZE, Some(720)));
        save(&saved.file(&deleted, SIZE, Some(720)));
        save(&scratch.saved("old").file(&kept, SIZE, Some(720)));
        std::fs::write(scratch.0.join("notes.txt"), b"x").unwrap();
        std::fs::write(scratch.0.join("short.png"), b"x").unwrap();
        // One being written right now.
        std::fs::write(scratch.0.join(".x.png.1.part"), b"x").unwrap();
        std::fs::create_dir(scratch.0.join("folder")).unwrap();
        assert_eq!(scratch.names().len(), 9);

        let changed_now = scene(json!({ "mood": "dusk" }), 7);
        saved.prune([&kept, &changed_now]);
        let mut left = vec![
            ".x.png.1.part".to_owned(),
            "folder".to_owned(),
            small.file_name().unwrap().to_string_lossy().into_owned(),
            large.file_name().unwrap().to_string_lossy().into_owned(),
        ];
        left.sort();
        assert_eq!(scratch.names(), left);
        assert!(read(&large).is_some());

        // No folder: nothing to do.
        Saved::at(scratch.0.join("missing"), "new").prune([&kept]);
    }
}
