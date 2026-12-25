"""The end-to-end harness: a private GNOME session for one test, the app in
it, and ways to find widgets, click them and wait for what follows.

One test runs in one process, started by `run.py` under `dbus-run-session`
with a scrubbed environment (see `run.py`). Here, inside that process:

- PipeWire with WirePlumber, and a headless Mutter (one virtual 1920x1080
  monitor, Wayland only, socket `gloaming-e2e` in the private
  `XDG_RUNTIME_DIR`).
- A remote-desktop session on that Mutter (`org.gnome.Mutter.RemoteDesktop`)
  with a screen-cast stream of the monitor. Pointer and keyboard events go
  through it, so the app gets real input events from the compositor, the
  same as from a mouse and a keyboard. The stream also gives the
  screenshot taken when a test fails.
- The app, found through the accessibility bus (AT-SPI, `Atspi` from
  GObject introspection).

Coordinates: AT-SPI on Wayland only knows positions inside a window. The
app's window is maximised (a `state.json` in the scratch configuration
says so), so it starts at the monitor's top-left corner and window
coordinates are the monitor's; the remote-desktop stream takes positions
in the monitor's own coordinates (logical pixels, scale 1). `start_app`
checks that the window really covers the monitor before a test can click.
"""

import json
import os
import shutil
import signal
import struct
import subprocess
import time
import zlib

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib  # noqa: E402

WIDTH, HEIGHT = 1920, 1080
DISPLAY = "gloaming-e2e"
APP_ID = "io.github.starquake.Gloaming"
RD = "org.gnome.Mutter.RemoteDesktop"
SC = "org.gnome.Mutter.ScreenCast"

# Linux input event codes and X keysyms.
BTN_LEFT, BTN_RIGHT = 0x110, 0x111
KEYS = {
    "Return": 0xFF0D,
    "Escape": 0xFF1B,
    "Tab": 0xFF09,
    "space": 0x20,
    "Left": 0xFF51,
    "Up": 0xFF52,
    "Right": 0xFF53,
    "Down": 0xFF54,
    "Home": 0xFF50,
    "F9": 0xFFC6,
    "BackSpace": 0xFF08,
    "Control_L": 0xFFE3,
    "Alt_L": 0xFFE9,
    "Shift_L": 0xFFE1,
}


# Where to click a widget in a header bar or a popover. GTK reports their
# positions a few pixels too far up and left (about 6 in a header bar, 12 in
# a popover: the padding of the bar and the popover's margins are not
# counted), so their centre is not the safest point; this one lies inside
# both the reported and the real box. Widgets elsewhere are exact.
OFFSET = (0.65, 0.7)


class Failure(AssertionError):
    pass


def expected_failure(reason):
    """Mark a test that shows a known bug in the app: its failure is
    reported as "xfail" and does not fail the run; passing is reported as
    "XPASS" and does, so the mark is removed once the bug is fixed."""

    def mark(test):
        test.expected_failure = reason
        return test

    return mark


def settle(read, expected, what, timeout=10.0):
    """Wait until `read()` equals `expected`; fail with the last value."""
    seen = []

    def check():
        seen[:] = [read()]
        return seen[0] == expected

    try:
        wait_until(check, timeout, what)
    except Failure as e:
        last = repr(seen[0]) if seen else "-"
        raise Failure(f"{e}\n  expected: {expected!r}\n  last seen: {last}") from None


def stays(read, expected, what, seconds=1.0):
    """`read()` equals `expected` now and for `seconds` after."""
    end = time.monotonic() + seconds
    while True:
        pump()
        value = read()
        if value != expected:
            raise Failure(f"{what}\n  expected: {expected!r}\n  but got: {value!r}")
        if time.monotonic() > end:
            return
        time.sleep(0.1)


def wait_until(check, timeout=10.0, what="the condition", interval=0.05):
    """Call `check` until it returns something true, and return that. Fails
    after `timeout` seconds with `what` in the message."""
    end = time.monotonic() + timeout
    last_error = None
    while True:
        pump()
        try:
            value = check()
            if value:
                return value
        except (GLib.Error, AttributeError, IndexError) as e:
            # The tree changes under our feet while the app works.
            last_error = e
        if time.monotonic() > end:
            extra = f" (last error: {last_error})" if last_error else ""
            raise Failure(f"timed out after {timeout:g} s waiting for {what}{extra}")
        time.sleep(interval)


def pump():
    """Let GLib deliver what has arrived (D-Bus signals, AT-SPI events)."""
    ctx = GLib.MainContext.default()
    while ctx.iteration(False):
        pass


# --- Widgets -------------------------------------------------------------------


class Node:
    """A widget as AT-SPI shows it. Every property is read fresh."""

    def __init__(self, acc):
        self.acc = acc

    def __repr__(self):
        try:
            return f"<{self.role} {self.name!r}>"
        except GLib.Error:
            return "<gone>"

    @property
    def role(self):
        return self.acc.get_role_name()

    @property
    def name(self):
        return self.acc.get_name()

    @property
    def description(self):
        return self.acc.get_description()

    @property
    def text(self):
        """A label's text (its name, for GTK)."""
        return self.name

    def children(self):
        n = self.acc.get_child_count()
        # A widget that went away since the count (the gallery makes its
        # tiles anew) is None here.
        found = (self.acc.get_child_at_index(i) for i in range(n))
        return [Node(acc) for acc in found if acc is not None]

    def parent(self):
        p = self.acc.get_parent()
        return Node(p) if p else None

    def state(self, name):
        return self.acc.get_state_set().contains(getattr(Atspi.StateType, name.upper()))

    @property
    def checked(self):
        return self.state("checked")

    @property
    def showing(self):
        return self.state("showing") and self.state("visible")

    def extents(self):
        """(x, y, width, height) in the window, which is the monitor."""
        e = self.acc.get_extents(Atspi.CoordType.WINDOW)
        return (e.x, e.y, e.width, e.height)

    def center(self, fx=0.5, fy=0.5):
        x, y, w, h = self.extents()
        return (x + w * fx, y + h * fy)

    def walk(self, depth=0, max_depth=60):
        yield self
        if depth >= max_depth:
            return
        for child in self.children():
            yield from child.walk(depth + 1, max_depth)

    def walk_seen(self, max_depth=60):
        """As `walk`, but only what can be seen: not what is on a hidden
        page, and of a table no further than the first cell below the
        window. The gallery has hundreds of tiles, and every widget is
        several calls to the app."""
        yield self
        if max_depth <= 0:
            return
        table = self.role == "table"
        for i in range(self.acc.get_child_count()):
            acc = self.acc.get_child_at_index(i)
            if acc is None:
                continue
            child = Node(acc)
            if not child.showing:
                continue
            if table and child.extents()[1] >= HEIGHT:
                return
            yield from child.walk_seen(max_depth - 1)

    def way_to(self, wanted, max_depth=60):
        """The way down to the first widget that is `wanted`: which child,
        which child of that, and so on. `None` when there is none."""
        if wanted(self):
            return []
        for i in range(self.acc.get_child_count() if max_depth > 0 else 0):
            acc = self.acc.get_child_at_index(i)
            way = Node(acc).way_to(wanted, max_depth - 1) if acc else None
            if way is not None:
                return [i, *way]
        return None

    def follow(self, way):
        """The widget at the end of `way` (see `way_to`), or `None`."""
        acc = self.acc
        for i in way:
            acc = acc.get_child_at_index(i) if i < acc.get_child_count() else None
            if acc is None:
                return None
        return Node(acc)

    def is_a(self, role, name, showing, pred):
        try:
            return (
                (role is None or self.role == role)
                and (name is None or self.name == name)
                and (not showing or self.showing)
                and (pred is None or bool(pred(self)))
            )
        except GLib.Error:
            return False

    def find_all(self, role=None, name=None, showing=True, pred=None):
        """Every widget like this, those scrolled out of the window too."""
        return [n for n in self.walk() if n.is_a(role, name, showing, pred)]

    def find(self, role=None, name=None, showing=True, pred=None):
        """The first widget like this, looking no further than it. When a
        widget goes away while we look, the window has changed: look again."""
        for again in (True, True, True, True, False):
            nodes = self.walk_seen() if showing else self.walk()
            try:
                return next((n for n in nodes if n.is_a(role, name, showing, pred)), None)
            except (GLib.Error, AttributeError):
                if not again:
                    raise
                time.sleep(0.1)

    def dump(self, depth=0):
        """The tree below, as text, for failure reports."""
        lines = []
        try:
            flags = [
                s
                for s in ("showing", "checked", "focused", "selected", "sensitive")
                if self.state(s)
            ]
            try:
                where = self.extents()
            except GLib.Error:
                where = ""
            lines.append(f"{'  ' * depth}{self.role} {self.name!r} {where} {' '.join(flags)}")
            for child in self.children():
                lines.extend(child.dump(depth + 1))
        except GLib.Error as e:
            lines.append(f"{'  ' * depth}<error {e}>")
        return lines


# --- The session ------------------------------------------------------------------


class Session:
    """The private session of one test. `run.py` makes it and tears it down;
    a test gets it as its argument and calls `start_app` first."""

    def __init__(self, scratch, app_path):
        self.scratch = scratch
        self.app_path = app_path
        self.runtime = os.environ["XDG_RUNTIME_DIR"]
        self.config_dir = os.path.join(os.environ["XDG_CONFIG_HOME"], "gloaming")
        os.makedirs(self.config_dir, exist_ok=True)
        self.procs = []
        self.app_proc = None
        self.app_pid = None
        self.app_root = None
        self.bus = None
        self.rd_session = None
        self.stream = None
        self.node_id = None
        self.keyboard_ready = False
        self.check_isolation()

    # The host's Wayland socket and session bus must never be reached.
    def check_isolation(self):
        env = os.environ
        if not self.runtime.startswith(self.scratch):
            raise Failure(f"XDG_RUNTIME_DIR {self.runtime} is not private")
        for var in ("WAYLAND_DISPLAY", "DISPLAY", "WAYLAND_SOCKET"):
            if var in env:
                raise Failure(f"{var} is set; the session must not see the host")
        if "DBUS_SESSION_BUS_ADDRESS" not in env:
            raise Failure("no private session bus (run under dbus-run-session)")

    def log(self, name):
        return open(os.path.join(self.scratch, name), "w")

    def start(self):
        pw = subprocess.Popen(["pipewire"], stdout=self.log("pipewire.log"), stderr=subprocess.STDOUT)
        self.procs.append(pw)
        wait_until(lambda: os.path.exists(os.path.join(self.runtime, "pipewire-0")), 10, "PipeWire")
        # The session manager links the screenshot's reader to the stream.
        wp = subprocess.Popen(["wireplumber"], stdout=self.log("wireplumber.log"), stderr=subprocess.STDOUT)
        self.procs.append(wp)
        mutter = subprocess.Popen(
            [
                "mutter",
                "--headless",
                "--wayland",
                "--no-x11",
                "--wayland-display",
                DISPLAY,
                "--virtual-monitor",
                f"{WIDTH}x{HEIGHT}",
            ],
            stdout=self.log("mutter.log"),
            stderr=subprocess.STDOUT,
        )
        self.procs.append(mutter)
        self.mutter = mutter
        socket = os.path.join(self.runtime, DISPLAY)
        wait_until(lambda: os.path.exists(socket), 15, "Mutter's Wayland socket")
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        wait_until(lambda: self.name_owner_pid(RD), 15, "Mutter's remote desktop on the bus")
        # Input goes only to the Mutter started here.
        if self.name_owner_pid(RD) != mutter.pid:
            raise Failure("org.gnome.Mutter.RemoteDesktop is not our Mutter")
        self.start_remote_desktop()

    def name_owner_pid(self, name):
        try:
            return self.bus.call_sync(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "GetConnectionUnixProcessID",
                GLib.Variant("(s)", (name,)),
                GLib.VariantType("(u)"),
                0,
                2000,
                None,
            ).unpack()[0]
        except GLib.Error:
            return None

    def call(self, dest, path, iface, method, args=None, rtype=None):
        return self.bus.call_sync(
            dest,
            path,
            iface,
            method,
            args,
            GLib.VariantType(rtype) if rtype else None,
            0,
            5000,
            None,
        )

    def start_remote_desktop(self):
        self.rd_session = self.call(
            RD, "/org/gnome/Mutter/RemoteDesktop", RD, "CreateSession", None, "(o)"
        ).unpack()[0]
        session_id = self.call(
            RD,
            self.rd_session,
            "org.freedesktop.DBus.Properties",
            "Get",
            GLib.Variant("(ss)", (RD + ".Session", "SessionId")),
            "(v)",
        ).unpack()[0]
        sc_session = self.call(
            SC,
            "/org/gnome/Mutter/ScreenCast",
            SC,
            "CreateSession",
            GLib.Variant("(a{sv})", ({"remote-desktop-session-id": GLib.Variant("s", session_id)},)),
            "(o)",
        ).unpack()[0]
        # The monitor, by an empty connector name: the only one there is.
        self.stream = self.call(
            SC,
            sc_session,
            SC + ".Session",
            "RecordMonitor",
            GLib.Variant("(sa{sv})", ("", {})),
            "(o)",
        ).unpack()[0]

        def added(_conn, _sender, _path, _iface, _signal, params):
            self.node_id = params.unpack()[0]

        self.bus.signal_subscribe(
            SC, SC + ".Stream", "PipeWireStreamAdded", self.stream, None, 0, added
        )
        self.call(RD, self.rd_session, RD + ".Session", "Start")
        wait_until(lambda: self.node_id is not None, 10, "the screen-cast stream")

    def stop(self):
        # An instance that took over from the one started here.
        if self.app_proc is not None and self.app_pid != self.app_proc.pid:
            if self.app_alive():
                os.kill(self.app_pid, signal.SIGTERM)
        for proc in [self.app_proc, *reversed(self.procs)]:
            if proc and proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()

    # --- The app ---------------------------------------------------------------

    def write_config(self, name, data):
        """A file in Gloaming's configuration folder, before `start_app`."""
        with open(os.path.join(self.config_dir, name), "w") as f:
            json.dump(data, f, indent=2)

    def read_config(self, name="background.json"):
        path = os.path.join(self.config_dir, name)
        if not os.path.exists(path):
            return {}
        for _ in range(20):
            try:
                with open(path) as f:
                    return json.load(f)
            except json.JSONDecodeError:
                # Caught while the app writes it.
                time.sleep(0.02)
        raise Failure(f"{path} is not JSON")

    def background(self):
        """Gloaming's settings as it last wrote them."""
        return self.read_config("background.json")

    def start_app(self, **env):
        """Start Gloaming with fake 1920x1080 screens and the GSettings key
        file backend (in the scratch folder), plus `env`; wait for its
        gallery. Returns the application's accessible root."""
        state = os.path.join(self.config_dir, "state.json")
        if not os.path.exists(state):
            self.write_config("state.json", {"maximized": True})
        app_env = dict(os.environ)
        app_env.update(
            WAYLAND_DISPLAY=DISPLAY,
            GDK_BACKEND="wayland",
            GSETTINGS_BACKEND="keyfile",
            GLOAMING_SCREENS=f"{WIDTH}x{HEIGHT}",
            GLOAMING_LOG="1",
            GTK_A11Y="atspi",
        )
        for key in ("GLOAMING_LIVE", "GLOAMING_ROUTE"):
            app_env.pop(key, None)
        app_env.update({k: str(v) for k, v in env.items()})
        if "GLOAMING_LIVE" in app_env or "GLOAMING_ROUTE" in app_env:
            raise Failure("GLOAMING_LIVE and GLOAMING_ROUTE are never set in tests")
        self.app_proc = subprocess.Popen(
            [self.app_path],
            env=app_env,
            stdout=self.log("app.log"),
            stderr=subprocess.STDOUT,
        )
        return self.attach(self.app_proc.pid)

    def attach(self, pid):
        """Follow the app in process `pid` (the one `start_app` started, or
        the instance that took over from it): wait for its window to cover
        the monitor and for its gallery. Returns its accessible root."""
        self.app_pid = pid

        def root():
            if not self.app_alive():
                raise Failure(f"the app (process {pid}) exited")
            desktop = Atspi.get_desktop(0)
            for i in range(desktop.get_child_count()):
                acc = desktop.get_child_at_index(i)
                if acc and acc.get_process_id() == pid:
                    return Node(acc)
            return None

        self.app_root = wait_until(root, 30, "the app on the accessibility bus")
        frame = wait_until(
            lambda: self.app_root.find(role="frame"), 30, "the app's window"
        )
        wait_until(
            lambda: frame.extents() == (0, 0, WIDTH, HEIGHT),
            15,
            f"the window to cover the {WIDTH}x{HEIGHT} monitor (maximised)",
        )
        self.check_app_display()
        gallery = wait_until(
            lambda: self.app_root.find(role="table", name="Wallpapers"), 30, "the gallery"
        )
        self.still(gallery)
        # The pointer's first movement over a new window can be lost, and
        # with it the first click: this one is for nothing, on the header.
        self.move(WIDTH / 2, 8)
        time.sleep(0.3)
        return self.app_root

    def app_alive(self, pid=None):
        """Whether the app's process (or process `pid`) is still running."""
        pid = pid or self.app_pid
        if self.app_proc is not None and pid == self.app_proc.pid:
            return self.app_proc.poll() is None
        try:
            with open(f"/proc/{pid}/stat") as f:
                # A zombie has exited; its parent has not looked yet.
                return f.read().rsplit(")", 1)[1].split()[0] != "Z"
        except FileNotFoundError:
            return False

    def check_app_display(self):
        """The app's Wayland connection goes to our Mutter, and nothing it
        has open is a socket under the host's runtime folder."""
        if shutil.which("ss") is None:
            raise Failure("ss (iproute) is needed for the isolation check")
        out = subprocess.run(["ss", "-xpn"], capture_output=True, text=True).stdout
        paths = {}
        app_peers = []
        for line in out.splitlines()[1:]:
            f = line.split()
            if len(f) < 8:
                continue
            local, local_inode, peer_inode = f[4], f[5], f[7]
            if local != "*":
                paths[local_inode] = local
            if f"pid={self.app_pid}," in line:
                app_peers.append(peer_inode)
        reached = {paths.get(p, "?") for p in app_peers}
        ours = os.path.join(self.runtime, DISPLAY)
        if ours not in reached:
            raise Failure(f"the app is not connected to {ours}: {sorted(reached)}")
        host = [p for p in reached if p.startswith("/tmp/runtime-")]
        if host:
            raise Failure(f"the app reached a host socket: {host}")

    def root(self):
        self.app_root.acc.clear_cache()
        return self.app_root

    def find(self, role=None, name=None, timeout=10, pred=None, within=None):
        """Wait for a showing widget with this role and name."""
        what = f"{role or 'a widget'} {name!r}" if name else (role or "a widget")

        def look():
            base = within or self.root()
            return base.find(role=role, name=name, pred=pred)

        return wait_until(look, timeout, what)

    def gone(self, role=None, name=None, timeout=10, pred=None):
        wait_until(
            lambda: self.root().find(role=role, name=name, pred=pred) is None,
            timeout,
            f"{role} {name!r} to go",
        )

    # --- Input -------------------------------------------------------------------

    def _rd(self, method, signature, *args):
        self.call(RD, self.rd_session, RD + ".Session", method, GLib.Variant(signature, args))

    def move(self, x, y):
        if not (0 <= x < WIDTH and 0 <= y < HEIGHT):
            raise Failure(f"({x:.0f}, {y:.0f}) is off the monitor; scroll first")
        # Two steps: the first after a while without input can be lost.
        self._rd("NotifyPointerMotionAbsolute", "(sdd)", self.stream, x - 1, y)
        time.sleep(0.05)
        self._rd("NotifyPointerMotionAbsolute", "(sdd)", self.stream, x, y)
        time.sleep(0.1)

    def still(self, node, timeout=5):
        """Wait until the widget has its place: a window that just opened
        or a page that slides in still moves it."""
        seen = [None, 0]

        def check():
            now = node.extents()
            seen[1] = seen[1] + 1 if now == seen[0] and now[2] > 0 else 0
            seen[0] = now
            return seen[1] >= 2

        wait_until(check, timeout, f"{node} to hold still")

    def click(self, target, button=BTN_LEFT, at=(0.5, 0.5)):
        """A real click of the mouse button on `target` (a Node, or an
        (x, y) position), at the fraction `at` of its size."""
        if isinstance(target, Node):
            self.still(target)
            target = target.center(*at)
        self.move(*target)
        self._rd("NotifyPointerButton", "(ib)", button, True)
        time.sleep(0.08)
        self._rd("NotifyPointerButton", "(ib)", button, False)
        time.sleep(0.15)

    def scroll_to(self, target, within):
        """Turn the mouse wheel over `within` until `target` is inside it;
        gives `target`."""
        for _ in range(60):
            top, bottom = within.center(0.5, 0.0)[1], within.center(0.5, 1.0)[1]
            y = target.center()[1]
            if max(top, 0) <= y < min(bottom, HEIGHT) - 10:
                return target
            self.move(within.center()[0], HEIGHT / 2)
            # 0: the vertical wheel, one notch.
            self._rd("NotifyPointerAxisDiscrete", "(ui)", 0, 1 if y >= HEIGHT / 2 else -1)
            time.sleep(0.25)
        raise Failure(f"{target} does not scroll into view")

    def right_click(self, target, at=(0.5, 0.5)):
        self.click(target, BTN_RIGHT, at)

    def key(self, *names):
        """A real key press and release; several keys are held together
        (`s.key("Control_L", "f")`) and let go in the other order."""
        syms = [KEYS.get(name) or ord(name) for name in names]
        if not self.keyboard_ready:
            # The session's first key event does not reach the app (the
            # virtual keyboard is set up with it): a Shift goes first.
            self.keyboard_ready = True
            self.key("Shift_L")
            time.sleep(0.2)
        for sym in syms:
            self._rd("NotifyKeyboardKeysym", "(ub)", sym, True)
            time.sleep(0.05)
        for sym in reversed(syms):
            self._rd("NotifyKeyboardKeysym", "(ub)", sym, False)
            time.sleep(0.05)
        time.sleep(0.05)

    def type(self, text):
        """Type `text` (lower-case letters, digits and spaces) key by key."""
        for ch in text:
            self.key("space" if ch == " " else ch)

    # --- On failure ----------------------------------------------------------------

    def screenshot(self, path):
        """The monitor as it is, from the screen-cast stream, as a PNG."""
        raw = os.path.join(self.scratch, "frame.rgb")
        subprocess.run(
            [
                "gst-launch-1.0",
                "-q",
                "pipewiresrc",
                f"path={self.node_id}",
                "num-buffers=1",
                "!",
                "videoconvert",
                "!",
                f"video/x-raw,format=RGB,width={WIDTH},height={HEIGHT}",
                "!",
                "filesink",
                f"location={raw}",
            ],
            timeout=20,
            check=True,
            capture_output=True,
        )
        with open(raw, "rb") as f:
            data = f.read()
        write_png(path, WIDTH, HEIGHT, data)

    def save_evidence(self, folder):
        """Screenshot, logs, settings and the accessibility tree."""
        os.makedirs(folder, exist_ok=True)
        notes = []
        try:
            self.screenshot(os.path.join(folder, "screenshot.png"))
        except Exception as e:  # noqa: BLE001 - evidence is best effort
            notes.append(f"screenshot: {e}")
        try:
            if self.app_root is not None:
                with open(os.path.join(folder, "a11y-tree.txt"), "w") as f:
                    f.write("\n".join(self.root().dump()) + "\n")
        except Exception as e:  # noqa: BLE001
            notes.append(f"tree: {e}")
        for name in ("app.log", "mutter.log", "pipewire.log", "wireplumber.log"):
            src = os.path.join(self.scratch, name)
            if os.path.exists(src):
                shutil.copy(src, folder)
        for name in ("background.json", "presets.json"):
            src = os.path.join(self.config_dir, name)
            if os.path.exists(src):
                shutil.copy(src, folder)
        return notes


def write_png(path, width, height, rgb):
    rows = b"".join(
        b"\x00" + rgb[y * width * 3 : (y + 1) * width * 3] for y in range(height)
    )

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", header))
        f.write(chunk(b"IDAT", zlib.compress(rows, 6)))
        f.write(chunk(b"IEND", b""))
