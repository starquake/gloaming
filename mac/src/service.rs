//! The background service on macOS: Gloaming makes the wallpaper itself, at
//! the size of the screens as they are connected at that moment.
//!
//! It follows the same rules as the GNOME application's service
//! (`docs/background.md`): the ticked tiles of the gallery take turns, a
//! scene with a time of day follows the clock with live pictures or a day
//! cycle made in advance, and a new picture is rendered when the screens,
//! the settings, the hour or the day ask for one. What differs is the
//! desktop:
//!
//! - macOS has a wallpaper per screen. The service makes one picture for
//!   all screens and reports its file; the Swift side gives every screen
//!   its part of it.
//! - macOS plays no slideshow of files. The frames of a day cycle are put
//!   on the desktop by the service, each at its time.
//!
//! The service runs on a thread of its own and is told things through
//! [`Handle::send`]: what the user did, and what the Swift side saw (the
//! screens, the power mode, another wallpaper on the desktop). It reports
//! through one callback: a new [`snapshot`](Handle::snapshot) of the
//! settings and what it is doing, or a file to put on the desktop.
//! Rendering happens on one more thread at low priority, one render at a
//! time; a newer request cancels the one in progress.

use crate::screens::{self, Screen};
use gloaming_core::cycle::{self, Cycle};
use gloaming_core::{Cancel, background, cycle_cache, save};
use gloaming_scenes::config::{self, Config, Favourite, RANDOM, RandomChoices, Scene, Shown, Time};
use gloaming_scenes::generators::{self, Kind};
use gloaming_scenes::paths;
use gloaming_scenes::presets::Store;
use gloaming_scenes::render::{Job, Stop};
use gloaming_scenes::wanted::{self, Timing, resolve, timing};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Time between looks at the clock and the screens.
const TICK: Duration = Duration::from_secs(30);
/// Docking changes the screens several times in a row; wait for it to end.
const SETTLE: Duration = Duration::from_secs(1);
/// Day cycles kept for the screens and picks of the last while.
const KEEP_CYCLES: usize = 3;
/// Old pictures are removed this long after a new one is set.
const CLEAN_UP: Duration = Duration::from_secs(15);
/// A picture this young may be one that is about to be set.
const YOUNG: Duration = Duration::from_secs(10);

fn data_dir() -> PathBuf {
    paths::data_dir().join("background")
}

/// Where pre-rendered day cycles are kept: one folder per cycle.
pub fn cycles_dir() -> PathBuf {
    data_dir().join("cycles")
}

/// Where the current still wallpaper is kept. macOS remembers pictures by
/// file name, so every render gets a new name.
pub fn pictures_dir() -> PathBuf {
    data_dir().join("pictures")
}

// --- The worker thread -------------------------------------------------------

type Task = Box<dyn FnOnce(&Cancel<'_>) + Send>;

struct Queue {
    tasks: VecDeque<Task>,
    /// Cancels every task taken from the queue since the last `replace`.
    cancel: Arc<AtomicBool>,
}

/// One thread at low priority that works through the latest request only.
struct Worker {
    shared: Arc<(Mutex<Queue>, Condvar)>,
}

/// The wallpaper can wait for whatever else the computer is doing.
fn lower_priority() {
    #[cfg(target_os = "macos")]
    // SAFETY: sets the quality of service of the calling thread only; no
    // pointers are involved.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
    #[cfg(not(target_os = "macos"))]
    // SAFETY: sets the nice value of the calling thread (on Linux, per
    // thread); no pointers are involved.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

impl Worker {
    fn new() -> Worker {
        let shared = Arc::new((
            Mutex::new(Queue {
                tasks: VecDeque::new(),
                cancel: Arc::new(AtomicBool::new(false)),
            }),
            Condvar::new(),
        ));
        let theirs = shared.clone();
        std::thread::Builder::new()
            .name("background".into())
            .spawn(move || {
                lower_priority();
                let (queue, wake) = &*theirs;
                loop {
                    let (task, cancel) = {
                        // Nothing panics while the queue is held, so it is
                        // whole even if a thread panicked.
                        let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
                        loop {
                            if let Some(task) = queue.tasks.pop_front() {
                                break (task, queue.cancel.clone());
                            }
                            queue = wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
                        }
                    };
                    // A task reports its own panic; this keeps the thread
                    // whatever happens.
                    let _ = gloaming_scenes::render::catching(|| task(&Cancel::new(&cancel)));
                }
            })
            .expect("the system lets the service start its background thread");
        Worker { shared }
    }

    /// Cancel what is running, drop what is waiting, and do `tasks` instead.
    fn replace(&self, tasks: Vec<Task>) {
        let (queue, wake) = &*self.shared;
        let mut queue = queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.cancel.store(true, Ordering::Relaxed);
        queue.cancel = Arc::new(AtomicBool::new(false));
        queue.tasks = tasks.into();
        wake.notify_all();
    }

    fn cancel(&self) {
        self.replace(Vec::new());
    }
}

/// What the worker reports. `job` names the request it belongs to: the
/// key of the wallpaper it renders.
#[derive(Debug)]
pub enum Msg {
    /// A picture is written. `last`: the request is done with it.
    Still {
        /// The request.
        job: String,
        /// The picture, to be put on the desktop.
        shown: Shown,
        /// Whether it is the request's last picture.
        last: bool,
    },
    /// Frames of a day cycle are done.
    Progress {
        /// The request.
        job: String,
        /// Frames finished so far.
        done: usize,
        /// Frames in the cycle.
        total: usize,
    },
    /// A day cycle is built.
    Cycle {
        /// The request.
        job: String,
        /// The slideshow, to be put on the desktop.
        shown: Shown,
    },
    /// The request could not be done.
    Failed {
        /// The request.
        job: String,
        /// Why, for the user.
        message: String,
    },
}

type Sender = mpsc::Sender<Cmd>;

fn still_task(job: Job, seed: i64, name: String, shown: Shown, last: bool, events: Sender) -> Task {
    Box::new(move |cancel| {
        let fail = |message: String| {
            let _ = events.send(Cmd::Worker(Msg::Failed {
                job: name.clone(),
                message,
            }));
        };
        let render = || job(shown.width, shown.height, seed, None, cancel);
        let image = match gloaming_scenes::render::catching(render) {
            Ok(Ok(image)) => image,
            Ok(Err(Stop::Cancelled)) => return,
            Ok(Err(Stop::Failed(message))) | Err(message) => return fail(message),
        };
        let written = shown
            .file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| save::save(&image, &shown.file));
        if let Err(e) = written {
            return fail(format!("{}: {e}", shown.file.display()));
        }
        if cancel.check().is_err() {
            let _ = std::fs::remove_file(&shown.file);
            return;
        }
        let _ = events.send(Cmd::Worker(Msg::Still {
            job: name,
            shown,
            last,
        }));
    })
}

fn cycle_task(c: Cycle, name: String, shown: Shown, events: Sender) -> Task {
    Box::new(move |cancel| {
        let progress = {
            // A sender cannot be shared between the threads of a build.
            let (events, name) = (Mutex::new(events.clone()), name.clone());
            move |p: cycle::Progress| {
                let events = events.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = events.send(Cmd::Worker(Msg::Progress {
                    job: name.clone(),
                    done: p.done,
                    total: p.total,
                }));
            }
        };
        let build = || cycle::build(&c, cancel, &progress);
        let msg = match gloaming_scenes::render::catching(build) {
            Ok(Ok(built)) => Msg::Cycle {
                job: name,
                shown: Shown {
                    file: built.xml,
                    ..shown
                },
            },
            Ok(Err(cycle::Error::Cancelled)) => return,
            Ok(Err(e)) => Msg::Failed {
                job: name,
                message: e.to_string(),
            },
            Err(message) => Msg::Failed { job: name, message },
        };
        let _ = events.send(Cmd::Worker(msg));
    })
}

// --- The moment --------------------------------------------------------------

/// The moment, as the rules need it.
struct Now {
    /// `2026-12-07`.
    day: String,
    tomorrow: String,
    /// Minutes after midnight.
    minutes: u32,
    unix: i64,
}

/// The local date and the minutes after midnight at `unix`.
fn local(unix: i64) -> (String, u32) {
    // SAFETY: `localtime_r` fills the structure it is given.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        #[allow(
            trivial_numeric_casts,
            reason = "time_t is i64 on 64-bit macOS and Linux, not on every target"
        )]
        let t = unix as libc::time_t;
        libc::localtime_r(&raw const t, &raw mut tm);
        tm
    };
    let day = format!(
        "{:04}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday
    );
    (day, (tm.tm_hour * 60 + tm.tm_min).max(0) as u32)
}

impl Now {
    fn read() -> Now {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let (day, minutes) = local(unix);
        // From noon, so a day of 23 or 25 hours still ends up in tomorrow.
        let noon = unix - i64::from(minutes) * 60 + 12 * 3600;
        let (tomorrow, _) = local(noon + 24 * 3600);
        Now {
            day,
            tomorrow,
            minutes,
            unix,
        }
    }
}

/// The frame of a day cycle that shows at `minutes` after midnight: the
/// last one at or before that time, or the last of the day (the night's)
/// before the first.
fn frame_at(frames: &BTreeMap<u32, PathBuf>, minutes: u32) -> Option<&PathBuf> {
    frames
        .range(..=minutes)
        .next_back()
        .or_else(|| frames.iter().next_back())
        .map(|(_, file)| file)
}

// --- The service -----------------------------------------------------------------

/// What the service is told.
#[derive(Debug)]
pub enum Cmd {
    /// A click on a tile: it is the wallpaper now.
    Show(String),
    /// A tile's tick box.
    Toggle(String),
    /// The next ticked tile, or a new surprise, now.
    Next,
    /// Stop making the wallpaper; nothing is ticked any more.
    Stop,
    /// Make the wallpaper again, with the tiles that were ticked.
    Resume,
    /// How the wallpaper goes with the clock.
    SetTime(Time),
    /// Whether the next ticked tile comes after midnight.
    SetDaily(bool),
    /// What Surprise Me may choose from. The scene showing stays.
    SetRandom(RandomChoices),
    /// A preset was saved again.
    PresetChanged(String),
    /// Delete one of the user's own presets, by its tile's key.
    DeletePreset(String),
    /// Stop the day cycle being built.
    StopBuild,
    /// The screens as they are now.
    Screens(Vec<Screen>),
    /// Whether Low Power Mode is on.
    PowerSaver(bool),
    /// Another wallpaper was chosen in System Settings.
    Foreign,
    /// What the worker thread reports.
    Worker(Msg),
}

/// A day cycle being built.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Build {
    done: usize,
    total: usize,
    /// It is tomorrow's, built ahead in the evening.
    ahead: bool,
}

type Emit = Arc<dyn Fn(Value) + Send + Sync>;

/// The way in to the running service.
#[derive(Debug)]
pub struct Handle {
    commands: Mutex<Sender>,
    snapshot: Arc<Mutex<Value>>,
}

impl Handle {
    /// Tell the service; it acts on its own thread. Lost if the service has
    /// stopped.
    pub fn send(&self, cmd: Cmd) {
        // A sender and a JSON value are whole even if a thread panicked
        // while it held them.
        let commands = self.commands.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = commands.send(cmd);
    }

    /// The settings and what the service is doing, as it last reported.
    pub fn snapshot(&self) -> Value {
        self.snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct Service {
    config: Config,
    screens: Vec<Screen>,
    power_saver: bool,
    worker: Worker,
    events: Sender,
    emit: Emit,
    snapshot: Arc<Mutex<Value>>,
    /// The key of the wallpaper being rendered.
    rendering: Option<String>,
    /// The key of tomorrow's day cycle being built ahead.
    ahead: Option<String>,
    progress: Option<(usize, usize)>,
    /// The key that could not be rendered; not tried again by itself.
    failed: Option<String>,
    error: Option<String>,
    /// The day whose cycle the user stopped building ahead.
    skip_ahead: Option<String>,
    /// Gloaming was asked to make the wallpaper again: set it, also when
    /// what it would make is already there, since another may be showing.
    reassert: bool,
    /// Nothing was handed over yet and the user did nothing yet: the next
    /// picture is the one Gloaming starts with. The application then looks
    /// first whether another wallpaper was chosen while Gloaming was away.
    starting: bool,
    /// The frames of the day cycle on the desktop, by minutes after
    /// midnight.
    playing: Option<BTreeMap<u32, PathBuf>>,
    /// The file last handed to the desktop.
    on_desktop: Option<PathBuf>,
    settle_at: Option<Instant>,
    clean_at: Option<Instant>,
}

/// Start the service. `emit` is called from the service's thread.
///
/// # Panics
///
/// If the system does not let it start its threads.
pub fn start(emit: Emit) -> Handle {
    let (events, inbox) = mpsc::channel();
    let snapshot = Arc::new(Mutex::new(Value::Null));
    let mut service = Service {
        config: Config::load(),
        screens: Vec::new(),
        power_saver: false,
        worker: Worker::new(),
        events: events.clone(),
        emit,
        snapshot: snapshot.clone(),
        rendering: None,
        ahead: None,
        progress: None,
        failed: None,
        error: None,
        skip_ahead: None,
        // The picture that is showing is handed over once at the start:
        // the application has to know it to give it to a Space that comes
        // up, and the desktop may have been given another picture while
        // Gloaming was not running.
        reassert: true,
        starting: true,
        playing: None,
        on_desktop: None,
        settle_at: None,
        clean_at: Some(Instant::now() + CLEAN_UP),
    };
    service.publish();
    std::thread::Builder::new()
        .name("service".into())
        .spawn(move || service.run(&inbox))
        .expect("the system lets the service start its thread");
    Handle {
        commands: Mutex::new(events),
        snapshot,
    }
}

impl Service {
    fn run(&mut self, inbox: &mpsc::Receiver<Cmd>) {
        let mut next_tick = Instant::now() + TICK;
        loop {
            let wake = [Some(next_tick), self.settle_at, self.clean_at]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(next_tick);
            match inbox.recv_timeout(wake.saturating_duration_since(Instant::now())) {
                Ok(cmd) => self.on_cmd(cmd),
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            if self.settle_at.is_some_and(|at| at <= now) {
                self.settle_at = None;
                self.refresh();
            }
            if self.clean_at.is_some_and(|at| at <= now) {
                self.clean_at = None;
                self.clean_up();
            }
            if next_tick <= now {
                next_tick = now + TICK;
                self.refresh();
            }
        }
    }

    fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Show(key) => self.act(|cfg, gallery, day, resolve| {
                if let Some(scene) = resolve(&key) {
                    cfg.show(&key, scene, day, gallery);
                }
            }),
            Cmd::Toggle(key) => {
                self.act(|cfg, gallery, day, resolve| cfg.toggle(&key, gallery, day, resolve));
            }
            Cmd::Next => self.act(|cfg, gallery, day, resolve| cfg.next(gallery, day, resolve)),
            Cmd::Stop => self.act(|cfg, _, _, _| cfg.stop()),
            Cmd::Resume => {
                self.act(|cfg, _, _, _| cfg.managing = !cfg.favourites.is_empty());
            }
            Cmd::SetTime(time) => self.act(|cfg, _, _, _| cfg.set_time(time)),
            Cmd::SetDaily(daily) => self.act(|cfg, _, _, _| cfg.daily = daily),
            Cmd::SetRandom(random) => self.act(|cfg, _, _, _| {
                cfg.random = random;
                // Tomorrow's surprise follows the new choices.
                cfg.next = None;
            }),
            Cmd::PresetChanged(key) => self.act(|cfg, _, _, _| {
                if cfg.next.as_ref().is_some_and(|n| n.favourite == key) {
                    cfg.next = None;
                }
            }),
            Cmd::DeletePreset(key) => self.delete_preset(&key),
            Cmd::StopBuild => self.stop_build(),
            Cmd::Screens(screens) => {
                if screens != self.screens {
                    let first = self.screens.is_empty();
                    self.screens = screens;
                    self.publish();
                    if first {
                        self.refresh();
                    } else {
                        self.settle_at = Some(Instant::now() + SETTLE);
                    }
                }
            }
            Cmd::PowerSaver(on) => {
                if on != self.power_saver {
                    self.power_saver = on;
                    self.refresh();
                    self.publish();
                }
            }
            Cmd::Foreign => self.foreign(),
            Cmd::Worker(msg) => self.on_msg(msg),
        }
    }

    // --- What the user does ----------------------------------------------------------

    /// Change the settings with the gallery's rules; the wallpaper follows.
    fn act(&mut self, f: impl FnOnce(&mut Config, &[String], &str, &mut config::Resolve<'_>)) {
        let presets = config::presets();
        let gallery = config::gallery(&presets);
        let day = Now::read().day;
        let random = self.config.random.clone();
        let was_managing = self.config.managing;
        f(&mut self.config, &gallery, &day, &mut |key| {
            resolve(&random, &presets, key)
        });
        if !was_managing && self.config.managing {
            self.reassert = true;
        }
        // What comes now is what the user asked for.
        self.starting = false;
        self.failed = None;
        self.save();
        self.refresh();
        self.publish();
    }

    /// Delete one of the user's own presets. It leaves the rotation first,
    /// moving on to the next tile if it is showing.
    fn delete_preset(&mut self, key: &str) {
        let Some((generator, name)) = config::own_preset(key) else {
            return;
        };
        if self.config.is_ticked(key) {
            self.act(|cfg, gallery, day, resolve| cfg.toggle(key, gallery, day, resolve));
        }
        if let Err(e) = Store::load().remove(generator, name) {
            (self.emit)(json!({
                "type": "error",
                "message": format!("Could not save the presets: {e}"),
            }));
        }
        self.refresh();
        (self.emit)(json!({ "type": "presets" }));
        self.publish();
    }

    /// Stop the day cycle being built. Tomorrow's is simply left for the
    /// day itself; for today's, the time of day goes back to live pictures
    /// (or the build would start again at once).
    fn stop_build(&mut self) {
        if self.ahead.take().is_some() {
            self.skip_ahead = Some(Now::read().tomorrow);
        } else if self.progress.is_some() {
            self.config.prerendered = false;
            self.rendering = None;
            self.save();
        } else {
            return;
        }
        self.worker.cancel();
        self.progress = None;
        self.refresh();
        self.publish();
    }

    /// Another wallpaper was chosen in System Settings: Gloaming stops
    /// making the wallpaper until it is asked again (Resume).
    fn foreign(&mut self) {
        if !self.config.managing || self.config.shown.is_none() {
            return;
        }
        self.config.managing = false;
        self.on_desktop = None;
        self.save();
        self.refresh();
        self.publish();
    }

    // --- Inside ------------------------------------------------------------------------

    fn save(&self) {
        if let Err(e) = self.config.save() {
            eprintln!("gloaming: could not save the background settings: {e}");
        }
    }

    /// The size a wallpaper is rendered at for the screens as they are.
    fn native_size(&self) -> Option<(u32, u32)> {
        screens::measure(&self.screens).map(|s| (s.width, s.height))
    }

    /// Tell the Swift side what the settings are and what is going on.
    fn publish(&self) {
        let presets = config::presets();
        let gallery = config::gallery(&presets);
        let cfg = &self.config;
        let measured = screens::measure(&self.screens);
        let dividers = measured.as_ref().map_or(&[][..], |s| &s.dividers);
        let crop = screens::screen_crop(dividers);
        let ahead = self.ahead.is_some();
        let snapshot = json!({
            "config": cfg,
            "ticked": cfg.ticked(&gallery),
            "showing": cfg.showing(),
            "rotates": cfg.rotates(&gallery),
            "time_applies": cfg.time_applies(&presets),
            "time": match cfg.time() {
                Time::Fixed => "fixed",
                Time::Live => "live",
                Time::Cycle => "cycle",
            },
            "status_line": cfg.shown.as_ref().map(Shown::status_line),
            "rendering": self.rendering.is_some(),
            "building": self.progress.map(|(done, total)| {
                let b = Build { done, total, ahead };
                json!({ "done": b.done, "total": b.total, "ahead": b.ahead })
            }),
            "error": self.error,
            "native": self.native_size(),
            "screens": self.screens.len(),
            "dividers": dividers,
            "crop": [crop.0, crop.1],
            "power_saver": self.power_saver,
        });
        self.snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(&snapshot);
        (self.emit)(json!({ "type": "changed", "snapshot": snapshot }));
    }

    /// What the wallpaper should be, in one comparable line: the scene, the
    /// size, how it follows the clock, and how the screens are arranged.
    fn key(&self, scene: &Scene, size: (u32, u32), timing: Timing) -> String {
        let key = wanted::key(scene, size, timing);
        match screens::layout(&self.screens).as_str() {
            "" => key,
            layout => format!("{key}|{layout}"),
        }
    }

    /// Work out what the wallpaper should be now, and start on it if that is
    /// not what is showing or being rendered.
    fn refresh(&mut self) {
        let mut cfg = self.config.clone();
        if !cfg.managing {
            self.playing = None;
            self.stop_work();
            return;
        }
        let Some(size) = self.native_size() else {
            return;
        };
        let now = Now::read();
        let presets = config::presets();
        let gallery = config::gallery(&presets);
        let random = cfg.random.clone();
        let pick = cfg.ensure_pick(&gallery, &now.day, &mut |key| {
            resolve(&random, &presets, key)
        });
        if pick.is_none() {
            // Nothing ticked (or nothing left of it): nothing to make.
            cfg.stop();
        }
        cfg.size = Some(size);
        if cfg != self.config {
            self.config = cfg.clone();
            self.save();
            self.publish();
        }
        let Some(pick) = pick else {
            self.playing = None;
            self.stop_work();
            return;
        };
        let Some(kind) = generators::kind(&pick.scene.generator) else {
            return;
        };

        let timing = timing(
            kind,
            &pick.scene,
            cfg.time_of_day,
            cfg.prerendered,
            background::live_slot(now.minutes, self.power_saver),
        );
        let wanted = self.key(&pick.scene, size, timing);
        let showing = |key: &str| {
            cfg.shown
                .as_ref()
                .is_some_and(|s| s.key == key && s.file.exists())
        };
        if showing(&wanted) {
            if self.rendering.take().is_some() {
                // Back to what is already showing.
                self.worker.cancel();
                self.progress = None;
                self.publish();
            }
            if let Some(shown) = cfg.shown.clone() {
                if shown.cycle {
                    // The frame for this moment, if it is not there yet.
                    if self.reassert {
                        self.on_desktop = None;
                    }
                    self.reassert = false;
                    self.playing = cycle_for(kind, &pick.scene, size).map(|c| c.frame_files());
                    self.play(&shown, now.minutes);
                } else if self.reassert {
                    self.put_on_desktop(&shown);
                }
            }
            self.build_ahead(&cfg, &now, size, &gallery, &presets);
            return;
        }
        if self.rendering.as_deref() == Some(wanted.as_str())
            || self.failed.as_deref() == Some(wanted.as_str())
        {
            return;
        }

        let shown = |file: PathBuf, key: String, minutes: Option<u32>| Shown {
            file,
            key,
            label: pick.scene.label(),
            width: size.0,
            height: size.1,
            minutes,
            cycle: false,
            made: 0,
        };
        let events = self.events.clone();
        // The scene at a minute of the day, as a picture to render.
        let at = |minutes: u32, key: String, last: bool| {
            let hour = cycle::frame_hour(minutes);
            let scene = Scene {
                settings: kind.at_hour.map_or_else(
                    || pick.scene.settings.clone(),
                    |at_hour| at_hour(&pick.scene.settings, hour),
                ),
                ..pick.scene.clone()
            };
            still_task(
                kind.job(&scene.settings),
                scene.seed,
                wanted.clone(),
                shown(picture_file(kind, &scene, size), key, Some(minutes)),
                last,
                events.clone(),
            )
        };
        let tasks = match timing {
            Timing::Still => vec![still_task(
                kind.job(&pick.scene.settings),
                pick.scene.seed,
                wanted.clone(),
                shown(picture_file(kind, &pick.scene, size), wanted.clone(), None),
                true,
                events.clone(),
            )],
            Timing::Live(minutes) => vec![at(minutes, wanted.clone(), true)],
            Timing::Cycle => {
                let Some(c) = cycle_for(kind, &pick.scene, size) else {
                    return;
                };
                let cycle_shown = Shown {
                    cycle: true,
                    ..shown(PathBuf::new(), wanted.clone(), None)
                };
                if let Some(xml) = c.built() {
                    // Made before, for these screens: use it straight away.
                    self.stop_work();
                    self.apply(Shown {
                        file: xml,
                        ..cycle_shown
                    });
                    return;
                }
                // The frame for this moment first, so the wallpaper is
                // right while the cycle is built.
                let first = format!("{wanted}|first");
                let mut tasks = Vec::new();
                if !showing(&first) {
                    let minutes = background::live_slot(now.minutes, false);
                    tasks.push(at(minutes, first, false));
                }
                tasks.push(cycle_task(c, wanted.clone(), cycle_shown, events.clone()));
                tasks
            }
        };
        self.worker.replace(tasks);
        self.rendering = Some(wanted);
        self.ahead = None;
        self.progress = None;
        self.publish();
    }

    /// Nothing is wanted: stop what the worker is doing.
    fn stop_work(&mut self) {
        let rendering = self.rendering.take().is_some();
        let ahead = self.ahead.take().is_some();
        if rendering || ahead {
            self.worker.cancel();
            self.progress = None;
            self.publish();
        }
    }

    /// In the evening, with daily picks and pre-rendered cycles: make
    /// tomorrow's pick and build its day cycle, so it is ready at midnight.
    fn build_ahead(
        &mut self,
        cfg: &Config,
        now: &Now,
        size: (u32, u32),
        gallery: &[String],
        presets: &[Favourite],
    ) {
        let wanted =
            background::build_ahead(now.minutes, cfg.daily, cfg.time_of_day && cfg.prerendered);
        if !wanted
            || !cfg.rotates(gallery)
            || self.ahead.is_some()
            || self.skip_ahead.as_deref() == Some(now.tomorrow.as_str())
        {
            return;
        }
        let mut next = cfg.next.clone().filter(|next| next.day == now.tomorrow);
        if next.is_none() {
            next = cfg.pick_ahead(gallery, &now.tomorrow, &mut |key| {
                resolve(&cfg.random, presets, key)
            });
            self.config.next.clone_from(&next);
            self.save();
        }
        let Some(next) = next else {
            return;
        };
        let Some(c) = generators::kind(&next.scene.generator)
            .and_then(|kind| cycle_for(kind, &next.scene, size))
        else {
            return;
        };
        let name = self.key(&next.scene, size, Timing::Cycle);
        if c.built().is_some() || self.failed.as_deref() == Some(name.as_str()) {
            return;
        }
        let shown = Shown {
            file: PathBuf::new(),
            key: name.clone(),
            label: next.scene.label(),
            width: size.0,
            height: size.1,
            minutes: None,
            cycle: true,
            made: 0,
        };
        self.worker.replace(vec![cycle_task(
            c,
            name.clone(),
            shown,
            self.events.clone(),
        )]);
        self.ahead = Some(name);
        self.progress = None;
        self.publish();
    }

    fn on_msg(&mut self, msg: Msg) {
        let is = |wanted: &Option<String>, job: &str| wanted.as_deref() == Some(job);
        match msg {
            Msg::Still { job, shown, last } => {
                if !is(&self.rendering, &job) {
                    // Nobody wants it any more.
                    let _ = std::fs::remove_file(&shown.file);
                    return;
                }
                if last {
                    self.rendering = None;
                }
                self.apply(shown);
            }
            Msg::Progress { job, done, total } => {
                if is(&self.rendering, &job) || is(&self.ahead, &job) {
                    self.progress = Some((done, total));
                    self.publish();
                }
            }
            Msg::Cycle { job, shown } => {
                if is(&self.ahead, &job) {
                    // Ready for midnight; today's wallpaper stays.
                    self.ahead = None;
                    self.progress = None;
                    self.keep_cycle(&shown.file);
                    self.publish();
                } else if is(&self.rendering, &job) {
                    self.rendering = None;
                    self.progress = None;
                    self.apply(shown);
                }
            }
            Msg::Failed { job, message } => {
                if !is(&self.rendering, &job) && !is(&self.ahead, &job) {
                    return;
                }
                eprintln!("gloaming: could not render the wallpaper: {message}");
                self.rendering = None;
                self.ahead = None;
                self.progress = None;
                self.failed = Some(job);
                self.error = Some(message);
                self.publish();
            }
        }
    }

    /// Note that a day cycle is in use, and let go of the ones used longest
    /// ago.
    fn keep_cycle(&self, xml: &Path) {
        let Some(dir) = xml.parent() else {
            return;
        };
        let mut protect = vec![dir.to_path_buf()];
        // The cycle on the desktop stays, also while another is built ahead.
        if let Some(shown) = self.config.shown.as_ref().filter(|s| s.cycle)
            && let Some(showing) = shown.file.parent()
            && showing != dir
        {
            protect.push(showing.to_path_buf());
        }
        let result = cycle_cache::mark_used(dir, Now::read().unix.max(0) as u64)
            .and_then(|()| cycle_cache::prune(&cycles_dir(), KEEP_CYCLES, &protect));
        if let Err(e) = result {
            eprintln!("gloaming: could not tidy the day cycles: {e}");
        }
    }

    /// Make a finished file the wallpaper.
    fn apply(&mut self, mut shown: Shown) {
        shown.made = Now::read().unix;
        self.put_on_desktop(&shown);
    }

    /// Make a file the wallpaper, and write down that it is. Of a day
    /// cycle, the frame for this moment; the others follow at their times.
    fn put_on_desktop(&mut self, shown: &Shown) {
        self.reassert = false;
        self.error = None;
        self.config.shown = Some(shown.clone());
        self.save();
        if shown.cycle {
            self.keep_cycle(&shown.file);
            self.playing = self.frames_of(shown);
            self.on_desktop = None;
            self.play(shown, Now::read().minutes);
        } else {
            self.playing = None;
            self.hand_over(&shown.file, shown, None);
        }
        self.clean_at = Some(Instant::now() + CLEAN_UP);
        self.publish();
    }

    /// The frames of the day cycle that is the wallpaper: the pick's, for
    /// the screens as they are.
    fn frames_of(&self, shown: &Shown) -> Option<BTreeMap<u32, PathBuf>> {
        let pick = self.config.pick.as_ref()?;
        let kind = generators::kind(&pick.scene.generator)?;
        let c = cycle_for(kind, &pick.scene, (shown.width, shown.height))?;
        Some(c.frame_files())
    }

    /// Put the day cycle's frame for this moment on the desktop, unless it
    /// is there.
    fn play(&mut self, shown: &Shown, minutes: u32) {
        let Some(file) = self
            .playing
            .as_ref()
            .and_then(|frames| frame_at(frames, minutes))
            .cloned()
        else {
            return;
        };
        if self.on_desktop.as_ref() != Some(&file) && file.exists() {
            // With every frame there, the application can give macOS the
            // whole day as one picture that macOS plays by itself.
            let frames = self
                .playing
                .clone()
                .filter(|frames| frames.values().all(|frame| frame.exists()));
            self.hand_over(&file, shown, frames.as_ref());
        }
    }

    /// Give a picture to the Swift side, which puts it on every screen.
    /// `frames`: the picture is a frame of this day cycle, by minutes
    /// after midnight.
    fn hand_over(&mut self, file: &Path, shown: &Shown, frames: Option<&BTreeMap<u32, PathBuf>>) {
        self.on_desktop = Some(file.to_path_buf());
        let frames: Option<Vec<Value>> = frames.map(|frames| {
            frames
                .iter()
                .map(|(minutes, file)| json!({ "minutes": minutes, "file": file }))
                .collect()
        });
        (self.emit)(json!({
            "type": "wallpaper",
            "file": file,
            "frames": frames,
            "at_start": std::mem::take(&mut self.starting),
            "width": shown.width,
            "height": shown.height,
        }));
    }

    /// Delete the pictures that are no longer the wallpaper, a little
    /// after a new one was set: the desktop may still be fading away from
    /// the previous one.
    fn clean_up(&self) {
        let current = self.config.shown.as_ref().map(|s| s.file.clone());
        let Ok(entries) = std::fs::read_dir(pictures_dir()) else {
            return;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            // A picture just written may be on its way to becoming the
            // wallpaper.
            let young = path
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_none_or(|age| age < YOUNG);
            if Some(&path) != current.as_ref() && !young {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// A day cycle of this scene for the background, in its own folder of the
/// cycle cache. `None` for a scene without a time of day.
fn cycle_for(kind: &Kind, scene: &Scene, size: (u32, u32)) -> Option<Cycle> {
    wanted::cycle_for(kind, scene, size, &cycles_dir())
}

fn picture_file(kind: &Kind, scene: &Scene, size: (u32, u32)) -> PathBuf {
    wanted::picture_file(&pictures_dir(), kind, scene, size)
}

/// The key of the Surprise Me tile, for the Swift side.
pub const SURPRISE: &str = RANDOM;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_cycle_shows_the_last_frame_before_now() {
        let frames: BTreeMap<u32, PathBuf> = [(60, "a"), (600, "b"), (1200, "c")]
            .into_iter()
            .map(|(t, f)| (t, PathBuf::from(f)))
            .collect();
        let at = |m| frame_at(&frames, m).unwrap().to_str().unwrap();
        assert_eq!(at(60), "a");
        assert_eq!(at(599), "a");
        assert_eq!(at(600), "b");
        assert_eq!(at(1439), "c");
        // Before the first frame of the day it is still last night's.
        assert_eq!(at(0), "c");
        assert_eq!(frame_at(&BTreeMap::new(), 0), None);
    }

    #[test]
    fn the_day_and_the_minutes_come_from_the_local_clock() {
        let now = Now::read();
        assert_eq!(now.day.len(), 10);
        assert_ne!(now.day, now.tomorrow);
        assert!(now.minutes < 24 * 60);
        let (day, _) = local(now.unix);
        assert_eq!(day, now.day);
    }
}
