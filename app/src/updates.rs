//! Noticing that Gloaming was updated while it runs, and handing over to
//! the new version. What to do when is decided in [`crate::restart`].
//!
//! Flatpak puts a file `/app/.updated` in the sandbox of a running app once
//! a new version is installed (or the app is removed). It is watched with a
//! file monitor, and looked for at the service's ticks and when the window
//! closes as well, as a monitor across Flatpak's bind mounts is not
//! something to count on alone.
//!
//! The new instance is started with `--gapplication-replace`: it takes the
//! application's name on the bus, and this one hears that it lost the name
//! and quits (GApplication's default for `name-lost`), also when it is held
//! without a window. In a Flatpak it is started through the Flatpak portal,
//! which can start the latest version installed; outside one (only with
//! `GLOAMING_UPDATED_FILE`) it is this program started again.

use crate::dev;
use crate::restart::{self, Event, Situation, Step};
use crate::service::Service;
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// How long the new instance has to take over before Gloaming carries on
/// as it was.
const TAKEOVER: Duration = Duration::from_secs(20);

pub(crate) struct Updates {
    app: adw::Application,
    service: Rc<Service>,
    /// The file that says Gloaming was updated; `None` when it cannot be
    /// (not in a Flatpak, and no `GLOAMING_UPDATED_FILE`).
    file: Option<PathBuf>,
    flatpak: bool,
    found: Cell<bool>,
    /// The new instance was started and has not taken over yet.
    restarting: Cell<bool>,
    /// Starting the new instance failed: it is not tried again.
    failed: Cell<bool>,
    monitor: RefCell<Option<gio::FileMonitor>>,
    listeners: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Updates {
    pub(crate) fn new(app: &adw::Application, service: &Rc<Service>) -> Rc<Updates> {
        let flatpak = Path::new("/.flatpak-info").exists();
        let file = dev::updated_file().or_else(|| flatpak.then(|| "/app/.updated".into()));
        let updates = Rc::new(Updates {
            app: app.clone(),
            service: service.clone(),
            file,
            flatpak,
            found: Cell::new(false),
            restarting: Cell::new(false),
            failed: Cell::new(false),
            monitor: RefCell::default(),
            listeners: RefCell::default(),
        });
        let Some(file) = &updates.file else {
            return updates;
        };
        match gio::File::for_path(file)
            .monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        {
            Ok(monitor) => {
                monitor.connect_changed(glib::clone!(
                    #[weak]
                    updates,
                    move |_, _, _, _| updates.check()
                ));
                updates.monitor.replace(Some(monitor));
            }
            Err(e) => dev::log(&format!("cannot watch {} for updates: {e}", file.display())),
        }
        let weak = Rc::downgrade(&updates);
        service.connect_tick(Rc::new(move || {
            if let Some(updates) = weak.upgrade() {
                updates.check();
            }
        }));
        updates
    }

    /// Call `f` when the update is found, or the restart starts or fails.
    pub(crate) fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.listeners.borrow_mut().push(f);
    }

    /// An update is installed and the new version can still be started.
    pub(crate) fn pending(&self) -> bool {
        self.found.get() && !self.failed.get()
    }

    /// The new instance was started and has not taken over yet.
    pub(crate) fn restarting(&self) -> bool {
        self.restarting.get()
    }

    /// The application as it is now, for [`restart::step`].
    pub(crate) fn situation(&self, dirty: bool) -> Situation {
        Situation {
            pending: self.pending(),
            window: self.app.windows().iter().any(WidgetExt::is_visible),
            dirty,
            keeps_running: self.service.keeps_running(),
        }
    }

    /// Look for the file; without a window, restart at once when it is
    /// there.
    pub(crate) fn check(self: &Rc<Self>) {
        let Some(file) = &self.file else {
            return;
        };
        if !self.found.get() {
            if !file.exists() {
                return;
            }
            dev::log("Gloaming was updated");
            self.found.set(true);
            self.notify();
        }
        if self.restarting.get() {
            return;
        }
        if let Step::Restart { window } = restart::step(Event::Found, self.situation(false)) {
            self.restart(window);
        }
    }

    /// Start the new version, with a window or without one. When that
    /// fails, Gloaming carries on as it is and does not try again.
    pub(crate) fn restart(self: &Rc<Self>, window: bool) {
        if !self.pending() || self.restarting.replace(true) {
            return;
        }
        self.notify();
        let args = restart::arguments(window);
        dev::log(&format!("starting the new version ({})", args.join(" ")));
        if !self.flatpak {
            // The stand-in for `/app/.updated`: the new instance's sandbox
            // would not have it.
            if let Some(file) = &self.file {
                let _ = std::fs::remove_file(file);
            }
            let result = program()
                .and_then(|program| std::process::Command::new(program).args(&args).spawn())
                .map(drop)
                .map_err(|e| e.to_string());
            self.started(result);
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[strong(rename_to = updates)]
            self,
            async move {
                let result = spawn_latest(&args).await;
                updates.started(result);
            }
        ));
    }

    /// The new instance was started, or could not be. Once started it
    /// takes over by itself; if it has not after a while, carry on.
    fn started(self: &Rc<Self>, result: Result<(), String>) {
        if let Err(e) = result {
            dev::log(&format!("could not start the new version: {e}"));
            self.give_up();
            return;
        }
        glib::timeout_add_local_once(
            TAKEOVER,
            glib::clone!(
                #[weak(rename_to = updates)]
                self,
                move || {
                    dev::log("the new version did not take over");
                    updates.give_up();
                }
            ),
        );
    }

    fn give_up(&self) {
        self.restarting.set(false);
        self.failed.set(true);
        self.notify();
    }

    fn notify(&self) {
        let listeners = self.listeners.borrow().clone();
        for f in listeners {
            f();
        }
    }
}

/// The running program, also when a newer build has replaced its file.
fn program() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let text = exe.to_string_lossy();
    Ok(match text.strip_suffix(" (deleted)") {
        Some(path) => PathBuf::from(path),
        None => exe,
    })
}

/// Start the latest installed version of the app through the Flatpak
/// portal (`org.freedesktop.portal.Flatpak.Spawn`).
async fn spawn_latest(args: &[&str]) -> Result<(), String> {
    use ashpd::flatpak::{Flatpak, SpawnFlags, SpawnOptions};
    use std::collections::HashMap;
    use std::os::fd::OwnedFd;
    let mut argv = vec!["gloaming-app"];
    argv.extend_from_slice(args);
    let portal = Flatpak::new().await.map_err(|e| e.to_string())?;
    portal
        .spawn(
            "/",
            &argv,
            HashMap::<u32, OwnedFd>::new(),
            HashMap::new(),
            SpawnFlags::LATEST_VERSION,
            SpawnOptions::default(),
        )
        .await
        .map(drop)
        .map_err(|e| e.to_string())
}
