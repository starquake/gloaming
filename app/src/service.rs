//! The background service: Gloaming makes the wallpaper itself, at the
//! native size of the screens as they are connected at that moment
//! (`docs/background.md`).
//!
//! One [`Service`] exists per application, with or without a window. It
//! looks at the settings ([`Config`]), the screens and the clock, works out
//! what the wallpaper should be now, and renders it when that differs from
//! what is showing. It looks again when the screens change, when the
//! settings change, when the power profile changes, and every half minute
//! (which also covers waking from suspend and midnight).
//!
//! Rendering happens on one low-priority thread, one render at a time; a
//! newer request cancels the one in progress.

use crate::config::{self, Config, Mode, Pick, Scene, Shown};
use crate::dev;
use crate::generators::{self, Kind};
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

/// A day cycle of this scene for the background, in its own folder of the
/// cycle cache. `None` for a generator without a time of day.
fn cycle_for(kind: &Kind, scene: &Scene, (width, height): (u32, u32)) -> Option<Cycle> {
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

/// A new pick for `day`: by chance, or the favourite after `last`.
fn make_pick(cfg: &Config, day: &str, last: Option<&str>) -> Option<Pick> {
    match cfg.mode {
        Mode::Scene => None,
        Mode::Random => {
            let mut roll = |n: usize| rand::random_range(0..n.max(1));
            let kinds = cfg.random_generators();
            let kind = kinds[roll(kinds.len())];
            // The rest of the settings as they were last set in the window.
            let base = State::load()
                .and_then(|state| state.settings.get(kind.id).cloned())
                .unwrap_or(serde_json::Value::Null);
            let none = generators::Allowed::new();
            let allowed = cfg.random.get(kind.id).map_or(&none, |c| &c.allowed);
            Some(Pick {
                scene: Scene {
                    generator: kind.id.to_owned(),
                    settings: (kind.random)(&base, allowed, &mut roll),
                    seed: rand::random_range(0..MAX_SEED),
                },
                day: day.to_owned(),
                mode: Mode::Random,
                favourite: None,
            })
        }
        Mode::Favourites => {
            let all = config::favourites();
            // In the order of the list; none ticked means all of them.
            let mut ticked: Vec<String> = all
                .iter()
                .filter(|f| cfg.favourites.contains(&f.key))
                .map(|f| f.key.clone())
                .collect();
            if ticked.is_empty() {
                ticked = all.iter().map(|f| f.key.clone()).collect();
            }
            let key = background::next_favourite(&ticked, last)?;
            let favourite = all.iter().find(|f| f.key == key)?;
            Some(Pick {
                scene: favourite.scene.clone(),
                day: day.to_owned(),
                mode: Mode::Favourites,
                favourite: Some(key.to_owned()),
            })
        }
    }
}

/// The scene to show on `day`, making a new pick when one is due. The pick
/// is written into `cfg`.
fn ensure_pick(cfg: &mut Config, day: &str) -> Option<Pick> {
    if cfg.mode == Mode::Scene {
        // Nothing to pick: the scene set up in the window.
        return cfg.scene.clone().map(|scene| Pick {
            scene,
            day: day.to_owned(),
            mode: Mode::Scene,
            favourite: None,
        });
    }
    let current = cfg.pick.as_ref().filter(|p| p.mode == cfg.mode);
    if !background::pick_is_due(current.map(|p| p.day.as_str()), day, cfg.daily) {
        return cfg.pick.clone();
    }
    // Tomorrow's pick was made in the evening, with its day cycle.
    let ahead = cfg
        .next
        .take()
        .filter(|next| next.day == day && next.mode == cfg.mode);
    let last = current.and_then(|p| p.favourite.clone());
    let pick = ahead.or_else(|| make_pick(cfg, day, last.as_deref()));
    if pick.is_some() {
        cfg.pick = pick;
    }
    cfg.pick.clone()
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

/// What the service is doing, for the Background page.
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
    /// The scene in the window, while there is one.
    window_scene: RefCell<Option<Rc<dyn Fn() -> Scene>>>,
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
            window_scene: RefCell::default(),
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
                        service.refresh(false);
                    }
                ),
            );
        }
        if let Some(display) = gdk::Display::default() {
            display.monitors().connect_items_changed(glib::clone!(
                #[weak]
                service,
                move |_, _, _, _| service.refresh_soon()
            ));
        }
        service
            .power
            .connect_power_saver_enabled_notify(glib::clone!(
                #[weak]
                service,
                move |_| service.refresh(false)
            ));
        glib::timeout_add_seconds_local(
            dev::tick().unwrap_or(TICK),
            glib::clone!(
                #[weak]
                service,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    service.refresh(false);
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
        service.refresh(false);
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

    /// Change the settings; the wallpaper follows.
    pub fn update(self: &Rc<Self>, change: impl FnOnce(&mut Config)) {
        change(&mut self.config.borrow_mut());
        self.failed.replace(None);
        self.save();
        self.refresh(false);
        self.notify();
    }

    /// "Set as Wallpaper": Gloaming makes the wallpaper from now on, and
    /// this scene is the one to show.
    pub fn use_scene(self: &Rc<Self>, scene: Scene) {
        let day = Now::read().day;
        {
            let mut cfg = self.config.borrow_mut();
            cfg.managing = true;
            if cfg.mode != Mode::Scene {
                // Today's pick; tomorrow the rotation goes on from where
                // it was.
                cfg.pick = Some(Pick {
                    scene: scene.clone(),
                    day,
                    mode: cfg.mode,
                    favourite: cfg.pick.as_ref().and_then(|p| p.favourite.clone()),
                });
            }
            cfg.scene = Some(scene);
        }
        self.failed.replace(None);
        self.save();
        self.refresh(true);
        self.notify();
    }

    /// The scene in the window changed.
    pub fn scene_changed(self: &Rc<Self>, scene: Scene) {
        {
            let mut cfg = self.config.borrow_mut();
            let follows = cfg.managing && cfg.on_change && cfg.mode == Mode::Scene;
            if !follows || cfg.scene.as_ref() == Some(&scene) {
                return;
            }
            cfg.scene = Some(scene);
        }
        self.failed.replace(None);
        self.save();
        self.refresh(false);
        self.notify();
    }

    /// How to ask the window for the scene its controls describe.
    pub fn set_window_scene(&self, scene: Rc<dyn Fn() -> Scene>) {
        self.window_scene.replace(Some(scene));
    }

    /// Start or stop making the wallpaper. Starting without a scene chosen
    /// before takes the one in the window, as Set as Wallpaper would.
    pub fn set_managing(self: &Rc<Self>, managing: bool) {
        let from_window = self.window_scene.borrow().clone();
        if managing
            && self.config.borrow().scene.is_none()
            && let Some(scene) = from_window
        {
            self.config.borrow_mut().scene = Some(scene());
        }
        self.config.borrow_mut().managing = managing;
        self.failed.replace(None);
        self.save();
        self.refresh(managing);
        self.notify();
    }

    /// Another random picture, or the next favourite, now.
    pub fn new_pick(self: &Rc<Self>) {
        {
            let mut cfg = self.config.borrow_mut();
            let last = cfg.pick.as_ref().and_then(|p| p.favourite.clone());
            let day = Now::read().day;
            if let Some(pick) = make_pick(&cfg, &day, last.as_deref()) {
                cfg.pick = Some(pick);
            }
        }
        self.failed.replace(None);
        self.save();
        self.refresh(true);
        self.notify();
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
        self.refresh(false);
        self.notify();
    }

    /// Whether the application should stay when its window closes, and
    /// start at login: it makes the wallpaper, and something may ask for a
    /// new one while no window is open.
    pub fn keeps_running(&self) -> bool {
        let cfg = self.config.borrow();
        cfg.managing && cfg.has_trigger()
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
            let ours = uri == *self.last_uri.borrow() || uri == cycle::file_uri(&shown.file);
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

    fn refresh_soon(self: &Rc<Self>) {
        if let Some(timer) = self.settle.take() {
            timer.remove();
        }
        let timer = glib::timeout_add_local_once(
            SETTLE,
            glib::clone!(
                #[weak(rename_to = service)]
                self,
                move || {
                    service.settle.take();
                    service.refresh(false);
                }
            ),
        );
        self.settle.replace(Some(timer));
    }

    /// Work out what the wallpaper should be now, and start on it if that is
    /// not what is showing or being rendered. `asked`: someone asked for a
    /// wallpaper in so many words, so the size follows the screens even when
    /// that trigger is off.
    fn refresh(self: &Rc<Self>, asked: bool) {
        self.update_hold();
        let mut cfg = self.config();
        if !cfg.managing {
            self.stop_work();
            return;
        }
        let Some(native) = self.native_size() else {
            return;
        };
        let size = match cfg.size {
            Some(size) if !cfg.on_screens && !asked => size,
            _ => native,
        };
        let now = Now::read();
        let pick = ensure_pick(&mut cfg, &now.day);
        cfg.size = Some(size);
        if cfg != *self.config.borrow() {
            self.config.replace(cfg.clone());
            self.save();
            self.notify();
        }
        let Some(pick) = pick else {
            self.stop_work();
            return;
        };
        let Some(kind) = generators::kind(&pick.scene.generator) else {
            return;
        };

        let timed = cfg.time_of_day && kind.at_hour.is_some();
        let slot = background::live_slot(now.minutes, self.power.is_power_saver_enabled());
        let timing = match (timed, cfg.prerendered) {
            (false, _) => Timing::Still,
            (true, false) => Timing::Live(slot),
            (true, true) => Timing::Cycle,
        };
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
            self.build_ahead(&cfg, &now, size);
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
        self.notify();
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
    fn build_ahead(self: &Rc<Self>, cfg: &Config, now: &Now, size: (u32, u32)) {
        let wanted =
            background::build_ahead(now.minutes, cfg.daily, cfg.time_of_day && cfg.prerendered);
        if !wanted
            || cfg.mode == Mode::Scene
            || self.ahead.borrow().is_some()
            || self.skip_ahead.borrow().as_deref() == Some(now.tomorrow.as_str())
        {
            return;
        }
        let mut next = cfg
            .next
            .clone()
            .filter(|next| next.day == now.tomorrow && next.mode == cfg.mode);
        if next.is_none() {
            let last = cfg.pick.as_ref().and_then(|p| p.favourite.clone());
            next = make_pick(cfg, &now.tomorrow, last.as_deref());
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
        if self.keeps_running() && *self.status_line.borrow() != status {
            wallpaper::tell_background(&status, !self.asked_background.replace(true));
            self.status_line.replace(status);
        }
        self.clean_up_soon();
        self.notify();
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
    fn one_scene_is_what_the_window_set() {
        let mut cfg = Config::default();
        assert_eq!(ensure_pick(&mut cfg, "2026-12-07"), None);
        cfg.scene = Some(scene("synth", 7));
        cfg.daily = true;
        let pick = ensure_pick(&mut cfg, "2026-12-07").unwrap();
        assert_eq!(pick.scene, scene("synth", 7));
        // Another day changes nothing: there is nothing to pick.
        assert_eq!(
            ensure_pick(&mut cfg, "2026-12-08").unwrap().scene,
            pick.scene
        );
    }

    #[test]
    fn favourites_move_on_each_day_when_daily() {
        let mut cfg = Config {
            mode: Mode::Favourites,
            favourites: vec![
                "synth/builtin/City 7".into(),
                "synth/builtin/Road 13".into(),
            ],
            ..Config::default()
        };
        let first = ensure_pick(&mut cfg, "2026-12-07").unwrap();
        assert_eq!(first.favourite.as_deref(), Some("synth/builtin/City 7"));
        // Not daily: the pick stays, whatever the day.
        assert_eq!(ensure_pick(&mut cfg, "2026-12-08"), Some(first.clone()));
        cfg.daily = true;
        assert_eq!(ensure_pick(&mut cfg, "2026-12-07"), Some(first));
        let second = ensure_pick(&mut cfg, "2026-12-08").unwrap();
        assert_eq!(second.favourite.as_deref(), Some("synth/builtin/Road 13"));
        assert_eq!(second.scene.seed, 13);
        let third = ensure_pick(&mut cfg, "2026-12-09").unwrap();
        assert_eq!(third.favourite.as_deref(), Some("synth/builtin/City 7"));
    }

    #[test]
    fn the_pick_made_ahead_is_used_at_midnight() {
        let mut cfg = Config {
            mode: Mode::Random,
            daily: true,
            ..Config::default()
        };
        let today = ensure_pick(&mut cfg, "2026-12-07").unwrap();
        assert_eq!(today.day, "2026-12-07");
        assert!(generators::kind(&today.scene.generator).is_some());
        let ahead = Pick {
            scene: scene("synth", 424_242),
            day: "2026-12-08".into(),
            mode: Mode::Random,
            favourite: None,
        };
        cfg.next = Some(ahead.clone());
        // Still today: nothing changes.
        assert_eq!(ensure_pick(&mut cfg, "2026-12-07"), Some(today));
        assert_eq!(ensure_pick(&mut cfg, "2026-12-08"), Some(ahead));
        assert_eq!(cfg.next, None);
    }

    #[test]
    fn switching_the_mode_makes_a_new_pick() {
        let mut cfg = Config {
            mode: Mode::Favourites,
            ..Config::default()
        };
        // None ticked: all of them, starting with the first.
        let pick = ensure_pick(&mut cfg, "2026-12-07").unwrap();
        assert_eq!(pick.favourite.as_deref(), Some("synth/builtin/Ridges 2"));
        cfg.mode = Mode::Random;
        let pick = ensure_pick(&mut cfg, "2026-12-07").unwrap();
        assert_eq!((pick.mode, pick.favourite), (Mode::Random, None));
    }

    #[test]
    fn random_picks_respect_the_choices() {
        let mut cfg = Config {
            mode: Mode::Random,
            ..Config::default()
        };
        for id in ["trip", "neon"] {
            cfg.random.insert(
                id.into(),
                config::RandomChoice {
                    enabled: false,
                    ..Default::default()
                },
            );
        }
        let mut allowed = generators::Allowed::new();
        allowed.insert("theme".into(), vec!["drive".into()]);
        cfg.random.insert(
            "synth".into(),
            config::RandomChoice {
                enabled: true,
                allowed,
            },
        );
        for _ in 0..10 {
            let pick = make_pick(&cfg, "2026-12-07", None).unwrap();
            assert_eq!(pick.scene.generator, "synth");
            assert_eq!(pick.scene.settings["theme"], "drive");
            assert!((0..MAX_SEED).contains(&pick.scene.seed));
        }
    }

    #[test]
    fn a_day_cycle_has_a_folder_for_its_size() {
        let kind = generators::kind("synth").unwrap();
        let a = cycle_for(kind, &scene("synth", 7), (7680, 2160)).unwrap();
        let b = cycle_for(kind, &scene("synth", 7), (2880, 1920)).unwrap();
        assert_ne!(a.dir, b.dir);
        assert!(a.dir.starts_with(wallpaper::cycles_dir()));
        assert!(!a.right_half && a.jobs == 1);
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
