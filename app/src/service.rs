//! The background service: Gloaming makes the wallpaper itself, at the
//! native size of the screens as they are connected at that moment
//! (`docs/background.md`).
//!
//! One [`Service`] exists per application, with or without a window. It
//! looks at the settings ([`Config`]: the ticked tiles of the gallery and
//! how they follow the clock), the screens and the clock, works out what the
//! wallpaper should be now, and renders it when that differs from what is
//! showing. It looks again when the screens change, when the settings
//! change, when the power profile changes, and every half minute (which also
//! covers waking from suspend and midnight).
//!
//! Rendering happens on one low-priority thread, one render at a time; a
//! newer request cancels the one in progress.

use crate::config::{self, Config, Favourite, RANDOM, RandomChoices, Resolve, Scene, Shown, Time};
use crate::dev;
use crate::generators::{self, Kind};
use crate::presets::Store;
use crate::render::{Job, Stop};
use crate::size;
use crate::state::State;
use crate::wallpaper;
use adw::prelude::*;
use gloaming_core::cycle::{self, Cycle};
use gloaming_core::{Cancel, background, cycle_cache, save};
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Seconds between looks at the clock and the screens.
const TICK: u32 = 30;
/// Docking changes the screens several times in a row; wait for it to end.
const SETTLE: Duration = Duration::from_secs(1);
/// Day cycles kept for the screens and picks of the last while.
const KEEP_CYCLES: usize = 3;
/// Extra frames every this many minutes around sunrise and sunset.
const DENSE: u32 = 10;
/// Old pictures are removed this long after a new one is set.
const CLEAN_UP: Duration = Duration::from_secs(15);
/// A picture this young may be one that is about to be set.
const YOUNG: Duration = Duration::from_secs(10);
const MAX_SEED: i64 = 1_000_000;

// --- The worker thread -------------------------------------------------------

type Task = Box<dyn FnOnce(&Cancel) + Send>;

struct Queue {
    tasks: VecDeque<Task>,
    /// Cancels every task taken from the queue since the last `replace`.
    cancel: Arc<AtomicBool>,
}

/// One thread at low priority that works through the latest request only.
struct Worker {
    shared: Arc<(Mutex<Queue>, Condvar)>,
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
                // Nice 10: the wallpaper can wait for whatever else the
                // computer is doing. On Linux this is per thread, and the
                // threads a day cycle starts inherit it.
                // SAFETY: a plain system call on the calling thread.
                unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
                let (queue, wake) = &*theirs;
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
                    task(&Cancel::new(&cancel));
                    // A full-size render takes several hundred MB at its
                    // peak; give that back instead of keeping it for later.
                    // SAFETY: asks the allocator to release free memory.
                    #[cfg(target_env = "gnu")]
                    unsafe {
                        libc::malloc_trim(0);
                    }
                }
            })
            .expect("spawn background thread");
        Worker { shared }
    }

    /// Cancel what is running, drop what is waiting, and do `tasks` instead.
    fn replace(&self, tasks: Vec<Task>) {
        let (queue, wake) = &*self.shared;
        let mut queue = queue.lock().unwrap();
        queue.cancel.store(true, Ordering::Relaxed);
        queue.cancel = Arc::new(AtomicBool::new(false));
        queue.tasks = tasks.into();
        wake.notify_all();
    }

    fn cancel(&self) {
        self.replace(Vec::new());
    }
}

/// What the worker reports. `job` names the request it belongs to.
enum Msg {
    /// A picture is written. `last`: the request is done with it.
    Still {
        job: String,
        shown: Shown,
        last: bool,
    },
    Progress {
        job: String,
        done: usize,
        total: usize,
    },
    /// A day cycle is built.
    Cycle {
        job: String,
        shown: Shown,
    },
    Failed {
        job: String,
        message: String,
    },
}

fn still_task(
    job: Job,
    seed: i64,
    name: String,
    shown: Shown,
    last: bool,
    events: async_channel::Sender<Msg>,
) -> Task {
    Box::new(move |cancel| {
        let fail = |message: String| {
            let _ = events.send_blocking(Msg::Failed {
                job: name.clone(),
                message,
            });
        };
        let image = match job(shown.width, shown.height, seed, None, cancel) {
            Ok(image) => image,
            Err(Stop::Cancelled) => return,
            Err(Stop::Failed(message)) => return fail(message),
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
        let _ = events.send_blocking(Msg::Still {
            job: name,
            shown,
            last,
        });
    })
}

fn cycle_task(c: Cycle, name: String, shown: Shown, events: async_channel::Sender<Msg>) -> Task {
    Box::new(move |cancel| {
        let progress = {
            let (events, name) = (events.clone(), name.clone());
            move |p: cycle::Progress| {
                let _ = events.send_blocking(Msg::Progress {
                    job: name.clone(),
                    done: p.done,
                    total: p.total,
                });
            }
        };
        let msg = match cycle::build(&c, cancel, &progress) {
            Ok(built) => Msg::Cycle {
                job: name,
                shown: Shown {
                    file: built.xml,
                    ..shown
                },
            },
            Err(cycle::Error::Cancelled) => return,
            Err(e) => Msg::Failed {
                job: name,
                message: e.to_string(),
            },
        };
        let _ = events.send_blocking(msg);
    })
}

// --- What is wanted ------------------------------------------------------------

/// The moment, as the rules need it.
struct Now {
    /// `2026-12-07`.
    day: String,
    tomorrow: String,
    /// Minutes after midnight.
    minutes: u32,
    unix: i64,
}

impl Now {
    fn read() -> Now {
        let now = dev::now();
        let day = |t: &glib::DateTime| t.format("%Y-%m-%d").map(String::from).unwrap_or_default();
        Now {
            day: day(&now),
            tomorrow: now.add_days(1).map(|t| day(&t)).unwrap_or_default(),
            minutes: (now.hour() * 60 + now.minute()) as u32,
            unix: now.to_unix(),
        }
    }
}

/// How a scene follows the clock.
#[derive(Clone, Copy, PartialEq)]
enum Timing {
    /// It does not: one picture.
    Still,
    /// A picture for this minute of the day.
    Live(u32),
    /// A pre-rendered day cycle.
    Cycle,
}

/// What the wallpaper should be: a scene at a size, and how it follows the
/// clock. The key says all of that in one comparable line.
fn key(scene: &Scene, (width, height): (u32, u32), timing: Timing) -> String {
    let timing = match timing {
        Timing::Still => "still".to_owned(),
        Timing::Live(minutes) => format!("live {}", cycle::clock(minutes)),
        Timing::Cycle => "cycle".to_owned(),
    };
    format!(
        "{}|{}|{}|{width}x{height}|{timing}",
        scene.generator, scene.settings, scene.seed
    )
}

/// How a scene follows the clock with these settings. A scene without a
/// time of day (another generator, or a sun) stays still; one without a day
/// cycle of its own follows the clock with live pictures, also when Day
/// Cycle is chosen.
fn timing(kind: &Kind, scene: &Scene, time_of_day: bool, prerendered: bool, slot: u32) -> Timing {
    let timed = kind.has_time_of_day(&scene.settings, scene.seed);
    match (time_of_day && timed, prerendered) {
        (false, _) => Timing::Still,
        (true, true) if kind.cycle_scene.is_some() => Timing::Cycle,
        (true, _) => Timing::Live(slot),
    }
}

/// A day cycle of this scene for the background, in its own folder of the
/// cycle cache. `None` for a scene without a time of day.
fn cycle_for(kind: &Kind, scene: &Scene, (width, height): (u32, u32)) -> Option<Cycle> {
    if !kind.has_time_of_day(&scene.settings, scene.seed) {
        return None;
    }
    let params = (kind.cycle_scene?)(&scene.settings, width, height, scene.seed);
    let mut c = Cycle {
        name: Cycle::default_name(&params),
        scene: params,
        dir: PathBuf::new(),
        dense: DENSE,
        fade: Cycle::fade_from_minutes(1.0),
        window: None,
        format: save::FileFormat::Jpeg,
        // One picture over all screens; nothing is cut.
        right_half: false,
        // One render at a time.
        jobs: 1,
        force: false,
    };
    c.dir = cycle_cache::folder(&wallpaper::cycles_dir(), &c);
    Some(c)
}

/// A file for a new picture: a new name every time, because GNOME
/// remembers pictures by name.
fn picture_file(kind: &Kind, scene: &Scene, (width, height): (u32, u32)) -> PathBuf {
    let stem = (kind.file_stem)(&scene.settings, scene.seed);
    let tag = rand::random_range(0..0x100_0000);
    wallpaper::pictures_dir().join(format!("{stem}-{width}x{height}-{tag:06x}.png"))
}

/// A scene made by chance, within the Surprise Me choices.
fn random_scene(random: &RandomChoices) -> Scene {
    let mut roll = |n: usize| rand::random_range(0..n.max(1));
    let kinds = config::random_generators(random);
    let kind = kinds[roll(kinds.len())];
    // The rest of the settings as they were last set in the editor.
    let base = State::load()
        .and_then(|state| state.settings.get(kind.id).cloned())
        .unwrap_or(serde_json::Value::Null);
    let none = generators::Allowed::new();
    let allowed = random.get(kind.id).map_or(&none, |c| &c.allowed);
    Scene {
        generator: kind.id.to_owned(),
        settings: (kind.random)(&base, allowed, &mut roll),
        seed: rand::random_range(0..MAX_SEED),
    }
}

/// The scene for a tile: the preset's, or a new random one.
fn resolve(random: &RandomChoices, presets: &[Favourite], key: &str) -> Option<Scene> {
    if key == RANDOM {
        return Some(random_scene(random));
    }
    presets
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.scene.clone())
}

// --- The service -----------------------------------------------------------------

/// A day cycle being built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    pub done: usize,
    pub total: usize,
    /// It is tomorrow's, built ahead in the evening.
    pub ahead: bool,
}

/// What the service is doing, for the gallery.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// The wallpaper goes through the portal: the same picture on every
    /// screen, and no way to see when another wallpaper is chosen.
    pub portal: bool,
    pub rendering: bool,
    pub building: Option<Build>,
    pub error: Option<String>,
    /// The size a wallpaper is rendered at for the screens as they are.
    pub native: Option<(u32, u32)>,
    pub power_saver: bool,
}

pub struct Service {
    app: adw::Application,
    /// `None`: the portal route.
    settings: Option<gio::Settings>,
    power: gio::PowerProfileMonitor,
    config: RefCell<Config>,
    worker: Worker,
    events: async_channel::Sender<Msg>,
    /// Keeps the application alive without a window.
    hold: RefCell<Option<gio::ApplicationHoldGuard>>,
    settle: RefCell<Option<glib::SourceId>>,
    /// The key of the wallpaper being rendered.
    rendering: RefCell<Option<String>>,
    /// The key of tomorrow's day cycle being built ahead.
    ahead: RefCell<Option<String>>,
    progress: Cell<Option<(usize, usize)>>,
    /// The key that could not be rendered; not tried again by itself.
    failed: RefCell<Option<String>>,
    error: RefCell<Option<String>>,
    /// The day whose cycle the user stopped building ahead.
    skip_ahead: RefCell<Option<String>>,
    /// What this process last wrote to the settings.
    last_uri: RefCell<String>,
    status_line: RefCell<String>,
    asked_background: Cell<bool>,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
    /// Called at every look at the clock.
    ticks: RefCell<Vec<Rc<dyn Fn()>>>,
    /// Gloaming was asked to make the wallpaper again: set it, also when
    /// what it would make is already there, since another may be showing.
    reassert: Cell<bool>,
    /// The screens whose size and scale are being watched.
    watched: RefCell<Vec<gdk::Monitor>>,
}

impl Service {
    pub fn new(app: &adw::Application) -> Rc<Service> {
        let (events, inbox) = async_channel::unbounded();
        let service = Rc::new(Service {
            app: app.clone(),
            settings: wallpaper::desktop_settings(),
            power: gio::PowerProfileMonitor::get_default(),
            config: RefCell::new(Config::load()),
            worker: Worker::new(),
            events,
            hold: RefCell::default(),
            settle: RefCell::default(),
            rendering: RefCell::default(),
            ahead: RefCell::default(),
            progress: Cell::default(),
            failed: RefCell::default(),
            error: RefCell::default(),
            skip_ahead: RefCell::default(),
            last_uri: RefCell::default(),
            status_line: RefCell::default(),
            asked_background: Cell::new(false),
            listeners: RefCell::default(),
            ticks: RefCell::default(),
            reassert: Cell::new(false),
            watched: RefCell::default(),
        });

        // Another wallpaper may have been chosen while Gloaming was not
        // running.
        if !dev::trust_config() {
            service.check_ours();
        }
        if let Some(settings) = &service.settings {
            settings.connect_changed(
                Some("picture-uri"),
                glib::clone!(
                    #[weak]
                    service,
                    move |_, _| {
                        service.check_ours();
                        service.refresh();
                    }
                ),
            );
        }
        if let Some(display) = gdk::Display::default() {
            display.monitors().connect_items_changed(glib::clone!(
                #[weak]
                service,
                move |_, _, _, _| {
                    service.watch_monitors();
                    service.refresh_soon();
                }
            ));
            service.watch_monitors();
        }
        service
            .power
            .connect_power_saver_enabled_notify(glib::clone!(
                #[weak]
                service,
                move |_| service.refresh()
            ));
        glib::timeout_add_seconds_local(
            dev::tick().unwrap_or(TICK),
            glib::clone!(
                #[weak]
                service,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    service.refresh();
                    let ticks = service.ticks.borrow().clone();
                    for f in ticks {
                        f();
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
        glib::spawn_future_local(glib::clone!(
            #[weak]
            service,
            async move {
                while let Ok(msg) = inbox.recv().await {
                    service.on_msg(msg);
                }
            }
        ));
        service.clean_up_soon();
        // Started at login, the wallpaper is usually still the right one and
        // nothing is rendered: say what it is all the same.
        let showing = service
            .config
            .borrow()
            .shown
            .as_ref()
            .map(|s| s.status_line());
        if let Some(status) = showing {
            service.tell_status(status);
        }
        service.refresh();
        service
    }

    // --- For the window ------------------------------------------------------------

    pub fn config(&self) -> Config {
        self.config.borrow().clone()
    }

    pub fn status(&self) -> Status {
        let ahead = self.ahead.borrow().is_some();
        Status {
            portal: self.settings.is_none(),
            rendering: self.rendering.borrow().is_some(),
            building: self
                .progress
                .get()
                .map(|(done, total)| Build { done, total, ahead }),
            error: self.error.borrow().clone(),
            native: self.native_size(),
            power_saver: self.power.is_power_saver_enabled(),
        }
    }

    /// Call `f` whenever the settings or what the service is doing change.
    pub fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.listeners.borrow_mut().push(f);
    }

    /// Call `f` at every look at the clock (every half minute), for other
    /// cheap checks that need no timer of their own.
    pub fn connect_tick(&self, f: Rc<dyn Fn()>) {
        self.ticks.borrow_mut().push(f);
    }

    /// Change the settings with the gallery's rules; the wallpaper follows.
    fn act(self: &Rc<Self>, f: impl FnOnce(&mut Config, &[String], &str, &mut Resolve)) {
        let presets = config::presets();
        let gallery = config::gallery(&presets);
        let day = Now::read().day;
        let was_managing = {
            let mut cfg = self.config.borrow_mut();
            let random = cfg.random.clone();
            let was = cfg.managing;
            f(&mut cfg, &gallery, &day, &mut |key| {
                resolve(&random, &presets, key)
            });
            was
        };
        if !was_managing && self.config.borrow().managing {
            self.reassert.set(true);
        }
        self.failed.replace(None);
        self.save();
        self.refresh();
        self.notify();
    }

    /// A click on a tile: it is the wallpaper now; the ticks follow the
    /// rule of [`Config::show`].
    pub fn show(self: &Rc<Self>, key: &str) {
        self.act(|cfg, gallery, day, resolve| {
            if let Some(scene) = resolve(key) {
                cfg.show(key, scene, day, gallery);
            }
        });
    }

    /// A tile's tick box (see [`Config::toggle`]).
    pub fn toggle(self: &Rc<Self>, key: &str) {
        self.act(|cfg, gallery, day, resolve| cfg.toggle(key, gallery, day, resolve));
    }

    /// The next ticked tile, or a new surprise, now.
    pub fn next(self: &Rc<Self>) {
        self.act(|cfg, gallery, day, resolve| cfg.next(gallery, day, resolve));
    }

    /// Stop making the wallpaper; nothing is ticked any more.
    pub fn stop(self: &Rc<Self>) {
        self.act(|cfg, _, _, _| cfg.stop());
    }

    /// Make the wallpaper again after another one was chosen in GNOME's
    /// settings, with the tiles that were ticked.
    pub fn resume(self: &Rc<Self>) {
        self.act(|cfg, _, _, _| cfg.managing = !cfg.favourites.is_empty());
    }

    pub fn set_time(self: &Rc<Self>, time: Time) {
        self.act(|cfg, _, _, _| cfg.set_time(time));
    }

    pub fn set_daily(self: &Rc<Self>, daily: bool) {
        self.act(|cfg, _, _, _| cfg.daily = daily);
    }

    /// What Surprise Me may choose from. The scene showing stays.
    pub fn set_random_choices(self: &Rc<Self>, random: RandomChoices) {
        self.act(|cfg, _, _, _| {
            cfg.random = random;
            // Tomorrow's surprise follows the new choices.
            cfg.next = None;
        });
    }

    /// A preset was saved again: if its tile is on the desktop, the
    /// wallpaper shows the new settings.
    pub fn preset_changed(self: &Rc<Self>, key: &str) {
        self.act(|cfg, _, _, _| {
            if cfg.next.as_ref().is_some_and(|n| n.favourite == key) {
                cfg.next = None;
            }
        });
    }

    /// Delete one of the user's own presets. It leaves the rotation first,
    /// moving on to the next tile if it is showing.
    pub fn delete_preset(self: &Rc<Self>, key: &str) -> std::io::Result<()> {
        let Some((generator, name)) = config::own_preset(key) else {
            return Ok(());
        };
        if self.config.borrow().is_ticked(key) {
            self.act(|cfg, gallery, day, resolve| cfg.toggle(key, gallery, day, resolve));
        }
        let result = Store::load().remove(generator, name);
        self.refresh();
        self.notify();
        result
    }

    /// Stop the day cycle being built. Tomorrow's is simply left for the
    /// day itself; for today's, the time of day goes back to live pictures
    /// (or the build would start again at once).
    pub fn stop_build(self: &Rc<Self>) {
        if self.ahead.take().is_some() {
            self.skip_ahead.replace(Some(Now::read().tomorrow));
        } else if self.progress.get().is_some() {
            self.config.borrow_mut().prerendered = false;
            self.rendering.replace(None);
            self.save();
        } else {
            return;
        }
        self.worker.cancel();
        self.progress.set(None);
        self.refresh();
        self.notify();
    }

    /// Whether the application should stay when its window closes, and
    /// start at login: it makes the wallpaper, so screens that change, the
    /// hour or a new day may ask for a new one while no window is open.
    pub fn keeps_running(&self) -> bool {
        self.config.borrow().managing
    }

    // --- Inside ------------------------------------------------------------------------

    fn notify(&self) {
        let listeners = self.listeners.borrow().clone();
        for f in listeners {
            f();
        }
    }

    fn save(&self) {
        if let Err(e) = self.config.borrow().save() {
            eprintln!("gloaming: could not save the background settings: {e}");
        }
    }

    fn native_size(&self) -> Option<(u32, u32)> {
        let screens = size::screens()?;
        Some(background::native_size(
            (screens.width, screens.height),
            &screens.each,
            self.settings.is_some(),
        ))
    }

    /// Whether the wallpaper in GNOME's settings is the one Gloaming set.
    /// When another is chosen there, Gloaming stops making the wallpaper
    /// until it is asked again; choosing Gloaming's own again also counts.
    fn check_ours(&self) {
        let Some(settings) = &self.settings else {
            return;
        };
        let uri = wallpaper::current_uri(settings);
        let changed = {
            let mut cfg = self.config.borrow_mut();
            let Some(shown) = &cfg.shown else {
                return;
            };
            // After "Stop" the picture stays on the desktop, but with nothing
            // ticked it is no longer Gloaming's to look after.
            let ours = !cfg.favourites.is_empty()
                && (uri == *self.last_uri.borrow()
                    || uri == cycle::file_uri(&shown.file)
                    // Black while a new size renders; also ours after a
                    // restart in the middle of that.
                    || uri == cycle::file_uri(&wallpaper::black_path()));
            let changed = cfg.managing != ours;
            cfg.managing = ours;
            changed
        };
        if changed {
            dev::log(&format!("the wallpaper is now {uri}"));
            self.save();
            self.notify();
        }
    }

    /// Keep the application alive while there is something to wait for; when
    /// that ends and no window is open, there is nothing left to do.
    fn update_hold(&self) {
        let keep = self.keeps_running();
        let holding = self.hold.borrow().is_some();
        if keep && !holding {
            self.hold.replace(Some(self.app.hold()));
        } else if !keep && holding {
            self.hold.take();
            if !self.app.windows().iter().any(|w| w.is_visible()) {
                self.app.quit();
            }
        }
    }

    /// A screen that stays connected can still change its resolution or
    /// scale: hear about that too, and not only about screens that come and go.
    fn watch_monitors(self: &Rc<Self>) {
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let mut watched = self.watched.borrow_mut();
        let now: Vec<gdk::Monitor> = display
            .monitors()
            .iter::<gdk::Monitor>()
            .flatten()
            .collect();
        watched.retain(|m| now.contains(m));
        for monitor in now {
            if watched.contains(&monitor) {
                continue;
            }
            monitor.connect_geometry_notify(glib::clone!(
                #[weak(rename_to = service)]
                self,
                move |_| service.refresh_soon()
            ));
            monitor.connect_scale_notify(glib::clone!(
                #[weak(rename_to = service)]
                self,
                move |_| service.refresh_soon()
            ));
            watched.push(monitor);
        }
    }

    fn refresh_soon(self: &Rc<Self>) {
        if let Some(timer) = self.settle.take() {
            timer.remove();
        }
        // Black at once, not after the wait: the picture on the desktop is
        // stretched from the moment the screens change.
        let resized = {
            let cfg = self.config.borrow();
            let native = self.native_size();
            cfg.managing
                && native.is_some()
                && cfg.shown.as_ref().map(|s| (s.width, s.height)) != native
                && cfg.shown.is_some()
        };
        if resized && !self.is_black() {
            self.go_black();
        }
        let timer = glib::timeout_add_local_once(
            SETTLE,
            glib::clone!(
                #[weak(rename_to = service)]
                self,
                move || {
                    service.settle.take();
                    service.refresh();
                }
            ),
        );
        self.settle.replace(Some(timer));
    }

    /// Work out what the wallpaper should be now, and start on it if that is
    /// not what is showing or being rendered.
    fn refresh(self: &Rc<Self>) {
        let mut cfg = self.config();
        if !cfg.managing {
            self.update_hold();
            self.stop_work();
            return;
        }
        let Some(size) = self.native_size() else {
            self.update_hold();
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
        if cfg != *self.config.borrow() {
            self.config.replace(cfg.clone());
            self.save();
            self.notify();
        }
        self.update_hold();
        let Some(pick) = pick else {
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
            background::live_slot(now.minutes, self.power.is_power_saver_enabled()),
        );
        let wanted = key(&pick.scene, size, timing);
        let showing = |key: &str| {
            cfg.shown
                .as_ref()
                .is_some_and(|s| s.key == key && s.file.exists())
        };
        if showing(&wanted) {
            if self.rendering.take().is_some() {
                // Back to what is already showing.
                self.worker.cancel();
                self.progress.set(None);
                self.notify();
            }
            // Also when the screens went back to the old size while black
            // was up for a new one.
            if (self.reassert.get() || self.is_black())
                && let Some(shown) = cfg.shown.clone()
            {
                self.put_on_desktop(shown);
            }
            self.build_ahead(&cfg, &now, size, &gallery, &presets);
            return;
        }
        if self.rendering.borrow().as_deref() == Some(wanted.as_str())
            || self.failed.borrow().as_deref() == Some(wanted.as_str())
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
                (kind.job)(&scene.settings),
                scene.seed,
                wanted.clone(),
                shown(picture_file(kind, &scene, size), key, Some(minutes)),
                last,
                self.events.clone(),
            )
        };
        let tasks = match timing {
            Timing::Still => vec![still_task(
                (kind.job)(&pick.scene.settings),
                pick.scene.seed,
                wanted.clone(),
                shown(picture_file(kind, &pick.scene, size), wanted.clone(), None),
                true,
                self.events.clone(),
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
                tasks.push(cycle_task(
                    c,
                    wanted.clone(),
                    cycle_shown,
                    self.events.clone(),
                ));
                tasks
            }
        };
        dev::log(&format!("rendering {wanted}"));
        self.worker.replace(tasks);
        self.rendering.replace(Some(wanted));
        self.ahead.replace(None);
        self.progress.set(None);
        // The picture on the desktop was made for other screens, and GNOME
        // stretches it over these: black until the new one is there. (After
        // `rendering` is set: writing the setting makes it report a change,
        // which looks at all this again.)
        if cfg
            .shown
            .as_ref()
            .is_some_and(|s| (s.width, s.height) != size)
        {
            self.go_black();
        }
        self.notify();
    }

    /// Show black on the desktop (the settings route only: through the
    /// portal GNOME crops a picture to each screen and nothing is stretched).
    fn go_black(&self) {
        let Some(settings) = &self.settings else {
            return;
        };
        match wallpaper::black_picture() {
            Ok(path) => {
                let uri = cycle::file_uri(&path);
                dev::log("black while the new size is rendered");
                self.last_uri.replace(uri.clone());
                wallpaper::write(settings, &uri);
            }
            Err(e) => eprintln!("gloaming: could not make the black picture: {e}"),
        }
    }

    fn is_black(&self) -> bool {
        self.settings.as_ref().is_some_and(|settings| {
            wallpaper::current_uri(settings) == cycle::file_uri(&wallpaper::black_path())
        })
    }

    /// Nothing is wanted: stop what the worker is doing.
    fn stop_work(&self) {
        let rendering = self.rendering.take().is_some();
        let ahead = self.ahead.take().is_some();
        if rendering || ahead {
            self.worker.cancel();
            self.progress.set(None);
            self.notify();
        }
    }

    /// In the evening, with daily picks and pre-rendered cycles: make
    /// tomorrow's pick and build its day cycle, so it is ready at midnight.
    fn build_ahead(
        self: &Rc<Self>,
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
            || self.ahead.borrow().is_some()
            || self.skip_ahead.borrow().as_deref() == Some(now.tomorrow.as_str())
        {
            return;
        }
        let mut next = cfg.next.clone().filter(|next| next.day == now.tomorrow);
        if next.is_none() {
            next = cfg.pick_ahead(gallery, &now.tomorrow, &mut |key| {
                resolve(&cfg.random, presets, key)
            });
            self.config.borrow_mut().next = next.clone();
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
        let name = key(&next.scene, size, Timing::Cycle);
        if c.built().is_some() || self.failed.borrow().as_deref() == Some(name.as_str()) {
            return;
        }
        dev::log(&format!("building ahead {name}"));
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
        self.ahead.replace(Some(name));
        self.progress.set(None);
        self.notify();
    }

    fn on_msg(self: &Rc<Self>, msg: Msg) {
        let is = |cell: &RefCell<Option<String>>, job: &str| cell.borrow().as_deref() == Some(job);
        match msg {
            Msg::Still { job, shown, last } => {
                if !is(&self.rendering, &job) {
                    // Nobody wants it any more.
                    let _ = std::fs::remove_file(&shown.file);
                    return;
                }
                if last {
                    self.rendering.replace(None);
                }
                self.apply(shown);
            }
            Msg::Progress { job, done, total } => {
                if is(&self.rendering, &job) || is(&self.ahead, &job) {
                    self.progress.set(Some((done, total)));
                    self.notify();
                }
            }
            Msg::Cycle { job, shown } => {
                if is(&self.ahead, &job) {
                    // Ready for midnight; today's wallpaper stays.
                    self.ahead.replace(None);
                    self.progress.set(None);
                    self.keep_cycle(&shown.file);
                    dev::log(&format!("built ahead {}", shown.file.display()));
                    self.notify();
                } else if is(&self.rendering, &job) {
                    self.rendering.replace(None);
                    self.progress.set(None);
                    self.apply(shown);
                }
            }
            Msg::Failed { job, message } => {
                if !is(&self.rendering, &job) && !is(&self.ahead, &job) {
                    return;
                }
                eprintln!("gloaming: could not render the wallpaper: {message}");
                // Better the old picture stretched than black for good.
                let old = self.config.borrow().shown.clone();
                if self.is_black()
                    && let Some(old) = old
                {
                    self.put_on_desktop(old);
                }
                self.rendering.replace(None);
                self.ahead.replace(None);
                self.progress.set(None);
                self.failed.replace(Some(job));
                self.error.replace(Some(message));
                self.notify();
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
        if let Some(shown) = self.config.borrow().shown.as_ref().filter(|s| s.cycle)
            && let Some(showing) = shown.file.parent()
            && showing != dir
        {
            protect.push(showing.to_path_buf());
        }
        let result = cycle_cache::mark_used(dir, Now::read().unix.max(0) as u64)
            .and_then(|()| cycle_cache::prune(&wallpaper::cycles_dir(), KEEP_CYCLES, &protect));
        match result {
            Ok(removed) => {
                for dir in removed {
                    dev::log(&format!("removed the day cycle {}", dir.display()));
                }
            }
            Err(e) => eprintln!("gloaming: could not tidy the day cycles: {e}"),
        }
    }

    /// Make a finished file the wallpaper.
    fn apply(self: &Rc<Self>, mut shown: Shown) {
        shown.made = Now::read().unix;
        self.put_on_desktop(shown);
    }

    /// Make a file the wallpaper, and write down that it is.
    fn put_on_desktop(self: &Rc<Self>, shown: Shown) {
        self.reassert.set(false);
        let uri = cycle::file_uri(&shown.file);
        if shown.cycle {
            self.keep_cycle(&shown.file);
        }
        dev::log(&format!("wallpaper: {} -> {uri}", shown.status_line()));
        self.error.replace(None);
        // Written down first: setting the wallpaper makes the settings
        // report a change, and by then this must be known as ours.
        let status = shown.status_line();
        let file = shown.file.clone();
        self.config.borrow_mut().shown = Some(shown);
        self.save();
        match &self.settings {
            Some(settings) => {
                self.last_uri.replace(uri.clone());
                wallpaper::write(settings, &uri);
            }
            None => {
                let path = file;
                glib::spawn_future_local(glib::clone!(
                    #[weak(rename_to = service)]
                    self,
                    async move {
                        let error = match wallpaper::set_through_portal(&path).await {
                            Ok(true) => return,
                            Ok(false) => {
                                "The desktop did not let Gloaming set the wallpaper".into()
                            }
                            Err(e) => e,
                        };
                        eprintln!("gloaming: could not set the wallpaper: {error}");
                        service.error.replace(Some(error));
                        service.notify();
                    }
                ));
            }
        }
        self.tell_status(status);
        self.clean_up_soon();
        self.notify();
    }

    /// Say in GNOME's Background Apps list what is on the desktop, when
    /// that changed and Gloaming keeps running for it.
    fn tell_status(&self, status: String) {
        if self.keeps_running() && *self.status_line.borrow() != status {
            wallpaper::tell_background(&status, !self.asked_background.replace(true));
            self.status_line.replace(status);
        }
    }

    /// Delete the pictures that are no longer the wallpaper, a little
    /// later: GNOME may still be fading away from the previous one.
    fn clean_up_soon(self: &Rc<Self>) {
        glib::timeout_add_local_once(
            CLEAN_UP,
            glib::clone!(
                #[weak(rename_to = service)]
                self,
                move || {
                    let current = service
                        .config
                        .borrow()
                        .shown
                        .as_ref()
                        .map(|s| s.file.clone());
                    let Ok(entries) = std::fs::read_dir(wallpaper::pictures_dir()) else {
                        return;
                    };
                    for path in entries.flatten().map(|entry| entry.path()) {
                        // A picture just written may be on its way to
                        // becoming the wallpaper.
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
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(generator: &str, seed: i64) -> Scene {
        Scene {
            generator: generator.into(),
            settings: serde_json::json!({}),
            seed,
        }
    }

    #[test]
    fn the_key_changes_with_everything_that_decides_the_wallpaper() {
        let a = key(&scene("synth", 7), (7680, 2160), Timing::Still);
        assert_ne!(a, key(&scene("synth", 8), (7680, 2160), Timing::Still));
        assert_ne!(a, key(&scene("neon", 7), (7680, 2160), Timing::Still));
        assert_ne!(a, key(&scene("synth", 7), (2880, 1920), Timing::Still));
        assert_ne!(a, key(&scene("synth", 7), (7680, 2160), Timing::Cycle));
        let live = |m| key(&scene("synth", 7), (7680, 2160), Timing::Live(m));
        assert_ne!(live(990), live(1000));
        assert!(live(990).ends_with("|live 16:30"));
    }

    #[test]
    fn day_cycle_falls_back_to_live_pictures() {
        let kind = |id| generators::kind(id).unwrap();
        let earth = Scene {
            settings: serde_json::json!({"world": "earth"}),
            ..scene("planet", 7)
        };
        let t = |k: &Kind, s: &Scene, on, pre| timing(k, s, on, pre, 990);
        assert!(matches!(
            t(kind("planet"), &earth, true, true),
            Timing::Cycle
        ));
        assert!(matches!(
            t(kind("planet"), &earth, true, false),
            Timing::Live(990)
        ));
        assert!(matches!(
            t(kind("neon"), &scene("neon", 7), true, true),
            Timing::Still
        ));
        assert!(matches!(
            t(kind("synth"), &scene("synth", 7), false, true),
            Timing::Still
        ));
        // A time of day without a day cycle of its own: live pictures.
        let live_only = Kind {
            cycle_scene: None,
            ..*kind("planet")
        };
        assert!(matches!(
            t(&live_only, &earth, true, true),
            Timing::Live(990)
        ));
    }

    #[test]
    fn a_sun_stays_still_whatever_the_clock() {
        let planet = generators::kind("planet").unwrap();
        let sun = Scene {
            settings: serde_json::json!({"world": "sun", "time_of_day": true, "hour": 9.0}),
            ..scene("planet", 5)
        };
        for pre in [false, true] {
            assert!(matches!(
                timing(planet, &sun, true, pre, 990),
                Timing::Still
            ));
        }
        assert!(
            cycle_for(planet, &sun, (960, 540)).is_none(),
            "no day cycle for a sun"
        );
        // When the seed picks the world, the rule follows what it picks.
        let picked = (0..200)
            .map(|seed| Scene {
                settings: serde_json::json!({}),
                ..scene("planet", seed)
            })
            .find(|s| {
                let p = gloaming_core::planet::Params {
                    seed: s.seed,
                    ..Default::default()
                };
                gloaming_core::planet::resolve(&p).world == gloaming_core::planet::World::Sun
            })
            .expect("some seed picks a sun");
        assert!(matches!(
            timing(planet, &picked, true, true, 990),
            Timing::Still
        ));
    }

    #[test]
    fn random_scenes_respect_the_choices() {
        let mut random = RandomChoices::new();
        for id in ["trip", "neon", "planet"] {
            random.insert(
                id.into(),
                config::RandomChoice {
                    enabled: false,
                    ..Default::default()
                },
            );
        }
        let mut allowed = generators::Allowed::new();
        allowed.insert("theme".into(), vec!["drive".into()]);
        random.insert(
            "synth".into(),
            config::RandomChoice {
                enabled: true,
                allowed,
            },
        );
        for _ in 0..10 {
            let scene = random_scene(&random);
            assert_eq!(scene.generator, "synth");
            assert_eq!(scene.settings["theme"], "drive");
            assert!((0..MAX_SEED).contains(&scene.seed));
        }
    }

    #[test]
    fn tiles_resolve_to_their_scene() {
        let presets = config::presets();
        let city = resolve(&RandomChoices::new(), &presets, "synth/builtin/City 7").unwrap();
        assert_eq!(city.label(), "Synthwave City 7");
        assert!(resolve(&RandomChoices::new(), &presets, "synth/own/not there").is_none());
        let surprise = resolve(&RandomChoices::new(), &presets, RANDOM).unwrap();
        assert!(generators::kind(&surprise.generator).is_some());
    }

    #[test]
    fn a_day_cycle_has_a_folder_for_its_size() {
        let kind = generators::kind("synth").unwrap();
        let a = cycle_for(kind, &scene("synth", 7), (7680, 2160)).unwrap();
        let b = cycle_for(kind, &scene("synth", 7), (2880, 1920)).unwrap();
        assert_ne!(a.dir, b.dir);
        assert!(a.dir.starts_with(wallpaper::cycles_dir()));
        assert!(!a.right_half && a.jobs == 1);
        let p = cycle_for(
            generators::kind("planet").unwrap(),
            &scene("planet", 7),
            (7680, 2160),
        )
        .unwrap();
        assert!(p.dir.starts_with(wallpaper::cycles_dir()));
        assert!(matches!(p.scene, cycle::Scene::Planet(_)));
        assert_ne!(p.dir, a.dir);
        assert!(
            cycle_for(
                generators::kind("neon").unwrap(),
                &scene("neon", 1),
                (64, 64)
            )
            .is_none()
        );
    }
}
