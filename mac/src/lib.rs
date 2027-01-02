//! Gloaming for macOS, as far as it is written in Rust: what the Swift
//! application (`mac/Sources`) calls through a small C interface
//! (`mac/Sources/CGloaming/include/gloaming.h`).
//!
//! - [`gloaming_call`]: quick questions and commands by name, JSON in and
//!   out (`api.rs`).
//! - [`gloaming_render`]: a picture as RGB bytes. It blocks; the Swift side
//!   calls it off the main thread, with a cancel flag. The gallery's
//!   thumbnails are saved, and read back instead of rendered.
//! - [`gloaming_export`] and [`gloaming_export_cycle`]: a picture or a day
//!   cycle written to files, at full size.
//! - [`gloaming_service_start`]: the background service (`service.rs`),
//!   which reports through a callback.
//!
//! The interface, the windows and everything that touches the desktop are
//! Swift; the scenes, the rules and the rendering are the same Rust the
//! GNOME application uses.

pub mod api;
pub mod controls;
pub mod screens;
pub mod service;

use gloaming_core::cycle::{self, Cycle};
use gloaming_core::{Cancel, pil, save};
use gloaming_scenes::config::Scene;
use gloaming_scenes::render::{Stop, variation_threads};
use gloaming_scenes::{generators, thumbs};
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

static SERVICE: OnceLock<service::Handle> = OnceLock::new();

/// The text at `pointer`, with invalid UTF-8 replaced; empty for null.
///
/// # Safety
///
/// `pointer` is null or points to a NUL-terminated string that stays valid
/// and unchanged during the call.
unsafe fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: not null, and by this function's contract a NUL-terminated
    // string that is valid for the call.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

fn give(value: &Value) -> *mut c_char {
    // JSON has no NUL bytes outside escapes.
    CString::new(value.to_string())
        .unwrap_or_default()
        .into_raw()
}

fn answer(result: Result<Value, String>) -> *mut c_char {
    give(&match result {
        Ok(value) => json!({ "ok": value }),
        Err(message) => json!({ "error": message }),
    })
}

/// The JSON at `pointer`; `null` for a null pointer or empty text.
///
/// # Safety
///
/// As [`text`].
unsafe fn arguments(pointer: *const c_char) -> Result<Value, String> {
    // SAFETY: passed on from this function's contract.
    let text = unsafe { text(pointer) };
    if text.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| format!("arguments: {e}"))
}

/// Answer the call `method` with JSON `args`: `{"ok": …}` or
/// `{"error": "…"}`. Free the answer with [`gloaming_free_string`].
///
/// # Safety
/// `method` and `args` are NUL-terminated strings, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_call(method: *const c_char, args: *const c_char) -> *mut c_char {
    // SAFETY: both are null or NUL-terminated strings, as the caller promises.
    let (method, args) = unsafe { (text(method), arguments(args)) };
    answer(args.and_then(|args| api::call(SERVICE.get(), &method, &args)))
}

/// Free a string this library returned.
///
/// # Safety
/// `text` came from this library and is freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_free_string(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: by the caller's promise, made by `CString::into_raw` (in
        // `give` or `GloamingImage::none`) and not freed before.
        drop(unsafe { CString::from_raw(text) });
    }
}

// --- Cancelling ----------------------------------------------------------------

/// A flag that stops a render or an export between its stages.
#[derive(Debug)]
pub struct GloamingCancel(AtomicBool);

/// A new flag, not set. Free it with [`gloaming_cancel_free`].
#[unsafe(no_mangle)]
pub extern "C" fn gloaming_cancel_new() -> *const GloamingCancel {
    Arc::into_raw(Arc::new(GloamingCancel(AtomicBool::new(false))))
}

/// Set the flag: the renders and exports given it stop at their next stage.
///
/// # Safety
/// `cancel` came from [`gloaming_cancel_new`] and is not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_cancel_set(cancel: *const GloamingCancel) {
    // SAFETY: null, or by the caller's promise a live pointer from
    // `gloaming_cancel_new`, whose `Arc` keeps the flag alive.
    if let Some(cancel) = unsafe { cancel.as_ref() } {
        cancel.0.store(true, Ordering::Relaxed);
    }
}

/// Free a flag.
///
/// # Safety
/// `cancel` came from [`gloaming_cancel_new`] and is freed once, after the
/// calls that use it have returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_cancel_free(cancel: *const GloamingCancel) {
    if !cancel.is_null() {
        // SAFETY: by the caller's promise, made by `Arc::into_raw` in
        // `gloaming_cancel_new`, freed once and no longer in use.
        drop(unsafe { Arc::from_raw(cancel) });
    }
}

/// The flag behind `cancel` as a [`Cancel`]; never cancels for null.
///
/// # Safety
///
/// `cancel` is null or a live pointer from [`gloaming_cancel_new`] that is
/// not freed while the result (of any lifetime `'a`) is in use.
unsafe fn flag<'a>(cancel: *const GloamingCancel) -> Cancel<'a> {
    // SAFETY: null, or a live pointer that outlives `'a`, by this function's
    // contract.
    match unsafe { cancel.as_ref() } {
        Some(cancel) => Cancel::new(&cancel.0),
        None => Cancel::NEVER,
    }
}

// --- Rendering -----------------------------------------------------------------

/// A rendered picture: `width * height * 3` bytes of RGB, or an error (and
/// no data). A cancelled render has neither.
#[repr(C)]
#[derive(Debug)]
pub struct GloamingImage {
    /// The RGB bytes, row by row; null without a picture. Free them with
    /// [`gloaming_image_free`].
    pub data: *mut u8,
    /// Number of bytes at `data`.
    pub len: usize,
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels.
    pub height: u32,
    /// What went wrong, for the user; null when nothing did. Free it with
    /// [`gloaming_free_string`].
    pub error: *mut c_char,
}

impl GloamingImage {
    fn none(error: Option<String>) -> GloamingImage {
        GloamingImage {
            data: std::ptr::null_mut(),
            len: 0,
            width: 0,
            height: 0,
            error: error.map_or(std::ptr::null_mut(), |e| {
                CString::new(e).unwrap_or_default().into_raw()
            }),
        }
    }
}

/// What to render: a scene at a size, as a draft about `draft` pixels wide
/// or at full size.
#[derive(serde::Deserialize)]
struct Request {
    generator: String,
    #[serde(default)]
    settings: Value,
    seed: i64,
    width: u32,
    height: u32,
    #[serde(default)]
    draft: Option<u32>,
    /// One of the gallery's thumbnails: taken from the saved ones when it
    /// is there, and saved when it had to be rendered.
    #[serde(default)]
    saved: bool,
}

/// The request in the JSON at `pointer`.
///
/// # Safety
///
/// As [`text`].
unsafe fn read_request(pointer: *const c_char) -> Result<Request, String> {
    // SAFETY: passed on from this function's contract.
    let args = unsafe { arguments(pointer) }?;
    serde_json::from_value(args).map_err(|e| format!("request: {e}"))
}

impl Request {
    fn render(&self, cancel: Cancel<'_>) -> Result<pil::Image, Stop> {
        let kind = generators::kind(&self.generator)
            .ok_or_else(|| Stop::Failed(format!("no generator called {}", self.generator)))?;
        kind.job(&self.settings)(self.width, self.height, self.seed, self.draft, &cancel)
    }

    /// Where the picture is saved, for one that is (see `saved`).
    fn saved_file(&self) -> Option<PathBuf> {
        static SAVED: OnceLock<thumbs::Saved> = OnceLock::new();
        self.saved.then(|| {
            let scene = Scene {
                generator: self.generator.clone(),
                settings: self.settings.clone(),
                seed: self.seed,
            };
            SAVED.get_or_init(thumbs::Saved::open).file(
                &scene,
                (self.width, self.height),
                self.draft,
            )
        })
    }
}

impl GloamingImage {
    /// Hand a picture's bytes to the Swift side.
    fn of(width: u32, height: u32, rgb: Vec<u8>) -> GloamingImage {
        let mut bytes = rgb.into_boxed_slice();
        let (data, len) = (bytes.as_mut_ptr(), bytes.len());
        std::mem::forget(bytes);
        GloamingImage {
            data,
            len,
            width,
            height,
            error: std::ptr::null_mut(),
        }
    }
}

/// Render the picture `request` describes (JSON: `generator`, `settings`,
/// `seed`, `width`, `height`, `draft`, and `saved` for a thumbnail of the
/// gallery, which is read from the saved ones instead when it is there).
/// Blocks until it is done or cancelled. Free the result with
/// [`gloaming_image_free`].
///
/// # Safety
/// `request` is a NUL-terminated string; `cancel` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_render(
    request: *const c_char,
    cancel: *const GloamingCancel,
) -> GloamingImage {
    // SAFETY: `request` is a NUL-terminated string, as the caller promises.
    let request = match unsafe { read_request(request) } {
        Ok(request) => request,
        Err(e) => return GloamingImage::none(Some(e)),
    };
    let file = request.saved_file();
    if let Some(picture) = file.as_deref().and_then(thumbs::read) {
        return GloamingImage::of(picture.width, picture.height, picture.rgb);
    }
    // SAFETY: `cancel` is null or live for this call, as the caller
    // promises, and the render ends before the call does.
    match request.render(unsafe { flag(cancel) }) {
        Ok(image) => {
            let (width, height) = pil::size(&image);
            let rgb = pil::bytes(&image);
            if let Some(file) = file {
                // Not saved: rendered again next time.
                let _ = thumbs::write(&file, width, height, &rgb);
            }
            GloamingImage::of(width, height, rgb)
        }
        Err(Stop::Cancelled) => GloamingImage::none(None),
        Err(Stop::Failed(message)) => GloamingImage::none(Some(message)),
    }
}

/// Free a picture's bytes (the Swift side keeps them as long as it shows
/// the picture).
///
/// # Safety
/// `data` and `len` are those of a [`GloamingImage`], freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_image_free(data: *mut u8, len: usize) {
    if !data.is_null() {
        // SAFETY: by the caller's promise, the boxed slice of `len` bytes
        // that `gloaming_render` forgot, not freed before.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, len)) });
    }
}

// --- Exporting -----------------------------------------------------------------

/// Render the picture `request` describes at full size and write it to its
/// `path` (PNG, or JPEG by the extension). Blocks. Answers `{"ok": path}`,
/// `{"ok": null}` when cancelled, or `{"error": …}`.
///
/// # Safety
/// `request` is a NUL-terminated string; `cancel` is null or live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_export(
    request: *const c_char,
    cancel: *const GloamingCancel,
) -> *mut c_char {
    let export = || -> Result<Value, String> {
        // SAFETY: `request` is a NUL-terminated string, as the caller
        // promises.
        let args = unsafe { arguments(request) }?;
        let path = PathBuf::from(args["path"].as_str().ok_or("path: missing")?);
        let request: Request = serde_json::from_value(args).map_err(|e| format!("request: {e}"))?;
        // SAFETY: `cancel` is null or live for this call, as the caller
        // promises, and the render ends before the call does.
        let image = match request.render(unsafe { flag(cancel) }) {
            Ok(image) => image,
            Err(Stop::Cancelled) => return Ok(Value::Null),
            Err(Stop::Failed(message)) => return Err(message),
        };
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| save::save(&image, &path))
            .map_err(|e| e.to_string())?;
        Ok(json!(path))
    };
    answer(export())
}

/// Called as a day cycle gets further: frames done, and frames in all.
pub type GloamingProgress = extern "C" fn(done: usize, total: usize, context: *mut c_void);

/// A pointer the Swift side wants back in its callbacks.
#[derive(Clone, Copy)]
struct Context(*mut c_void);
// SAFETY: the pointer is only handed back to the Swift side's callbacks,
// never dereferenced here, and the Swift side promises those may run on any
// thread with it.
unsafe impl Send for Context {}
// SAFETY: as for `Send`: shared use only copies the pointer.
unsafe impl Sync for Context {}

/// Build a day cycle of the scene `request` describes (with `folder`,
/// `dense` and `format`: "jpg" or "png") in a folder of its own inside
/// `folder`. Blocks; frames that are finished are kept when it is
/// cancelled. Answers `{"ok": {…}}` with the folder, the frames by minute
/// of the day and the title, `{"ok": null}` when cancelled, or
/// `{"error": …}`.
///
/// # Safety
/// `request` is a NUL-terminated string; `cancel` is null or live;
/// `progress` may be called from any thread until this returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_export_cycle(
    request: *const c_char,
    cancel: *const GloamingCancel,
    progress: GloamingProgress,
    context: *mut c_void,
) -> *mut c_char {
    let context = Context(context);
    let export = || -> Result<Value, String> {
        // SAFETY: `request` is a NUL-terminated string, as the caller
        // promises.
        let args = unsafe { arguments(request) }?;
        let folder = PathBuf::from(args["folder"].as_str().ok_or("folder: missing")?);
        let dense = args["dense"].as_u64().unwrap_or(10) as u32;
        let format = match args["format"].as_str() {
            Some("png") => save::FileFormat::Png,
            _ => save::FileFormat::Jpeg,
        };
        let request: Request = serde_json::from_value(args).map_err(|e| format!("request: {e}"))?;
        let kind = generators::kind(&request.generator)
            .ok_or_else(|| format!("no generator called {}", request.generator))?;
        let make = kind
            .cycle_scene
            .filter(|_| kind.has_time_of_day(&request.settings, request.seed))
            .ok_or("this scene has no time of day")?;
        let scene = make(
            &request.settings,
            request.width,
            request.height,
            request.seed,
        );
        let name = format!(
            "{}-{}x{}",
            Cycle::default_name(&scene),
            request.width,
            request.height
        );
        let job = Cycle {
            dir: folder.join(&name),
            name,
            scene,
            dense,
            fade: Cycle::fade_from_minutes(1.0),
            window: None,
            format,
            // macOS gives every screen its own picture; no halves are cut.
            right_half: false,
            jobs: variation_threads(),
            force: false,
            finish: kind.finishes_of(&request.settings),
        };
        let report = move |p: cycle::Progress| {
            let context = context;
            progress(p.done, p.total, context.0);
        };
        // SAFETY: `cancel` is null or live for this call, as the caller
        // promises, and the build ends before the call does.
        match cycle::build(&job, &unsafe { flag(cancel) }, &report) {
            Ok(built) => {
                let frames: Vec<Value> = job
                    .frame_files()
                    .into_iter()
                    .map(|(minutes, file)| json!({ "minutes": minutes, "file": file }))
                    .collect();
                Ok(json!({
                    "folder": job.dir,
                    "name": built.name,
                    "title": built.title,
                    "frames": frames,
                }))
            }
            Err(cycle::Error::Cancelled) => Ok(Value::Null),
            Err(e) => Err(e.to_string()),
        }
    };
    answer(export())
}

// --- The background service ------------------------------------------------------

/// Called with what the service reports, as JSON: `{"type": "changed",
/// "snapshot": …}`, `{"type": "wallpaper", "file": …, "frames": …}`, `{"type":
/// "presets"}` or `{"type": "error", "message": …}`. The text is only
/// valid during the call.
pub type GloamingEvent = extern "C" fn(event: *const c_char, context: *mut c_void);

/// Start the background service; once per process. `event` is called from
/// the service's own thread.
///
/// # Safety
/// `event` may be called from another thread for as long as the process
/// lives, with `context`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gloaming_service_start(event: GloamingEvent, context: *mut c_void) {
    let context = Context(context);
    SERVICE.get_or_init(|| {
        // The application has just started: a good moment to tidy up.
        thumbs::tidy_in_background();
        service::start(Arc::new(move |value: Value| {
            let context = context;
            if let Ok(text) = CString::new(value.to_string()) {
                event(text.as_ptr(), context.0);
            }
        }))
    });
}
