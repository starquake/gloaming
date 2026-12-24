# End-to-end tests

The tests in `e2e/` drive the real app the way a person does: with pointer
clicks and key presses that come from the compositor, in a GNOME session of
their own that runs headless in the dev container. They find widgets through
the accessibility tree and check what happened there and in Gloaming's
settings file.

## Running them

```sh
tools/e2e                 # every test
tools/e2e ticking enter   # the tests whose names contain "ticking" or "enter"
tools/e2e --list          # the names
tools/e2e -v              # with each test's output
```

`tools/e2e` builds the app (`cargo build -p gloaming-app`) and the list of the
macOS editor's controls (below; nothing when they are up to date) and runs `e2e/run.py` in the container. It prints a line per
test and a table at the end, and exits with 0 when everything passed. A
test that fails leaves in `out/e2e/<test>/` a screenshot of the session, the
app's log (with `GLOAMING_LOG=1`), Mutter's and PipeWire's logs,
`background.json` and `presets.json`, and the accessibility tree as text.
The whole set takes a few minutes.

### On a Mac

`tools/dev` wants podman and the host's Wayland socket, which a Mac has
not. With Docker Desktop the same image runs the build and the tests, with
a build folder of its own so that it does not mix with the Mac's:

```sh
docker build -t gloaming-dev -f .devcontainer/Dockerfile .
docker run --rm -v "$PWD":/work -v gloaming-target:/target \
    -e CARGO_TARGET_DIR=/target -w /work gloaming-dev bash -c \
    'sudo chown vscode: /target && cargo build -p gloaming-app &&
     cargo build -p gloaming-mac --example controls &&
     python3 e2e/run.py --app /target/debug/gloaming-app'
```

The session is headless there too; a test's screenshots show the window.

## Feature parity of the two editors

The GNOME and the macOS editor offer the same settings. `e2e/test_parity.py`
sees to it: it opens the same scenes in the real GNOME editor and compares
every group and control (title, explanation, kind, range, value, whether it
can be used) with what the macOS editor shows, which is built from the
description in `mac/src/controls.rs`. A setting added to one editor only
fails there, by name. A new generator needs a scene in `SCENES`.

It does not cover the rest of the two applications (the gallery, menus and
dialogs), nor the Swift views themselves.

## How a test is kept apart

Every test gets a fresh folder in the container's `/tmp` with its own
`XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME`,
and an environment with nothing of the host's display in it
(`WAYLAND_DISPLAY` and `DISPLAY` are not passed on). Under
`dbus-run-session` it starts PipeWire, WirePlumber and
`mutter --headless --virtual-monitor 1920x1080` with a Wayland socket in that
folder, and then the app with `GLOAMING_SCREENS=1920x1080` and
`GSETTINGS_BACKEND=keyfile` (the wallpaper settings land in a file in the
scratch folder). The accessibility bus is started by the private session
bus when the app asks for it.

Before a test can click, the harness checks that Mutter's remote-desktop
service on the bus is the Mutter it started, that the app's window covers
the virtual monitor, and (with `ss`) that the app's Wayland connection goes
to the private socket and nothing it has open is under the host's runtime
folder. At the end everything in the test's process group is killed; nothing
else is touched.

## Input and coordinates

Pointer and key events go through Mutter's `org.gnome.Mutter.RemoteDesktop`
D-Bus interface (`NotifyPointerMotionAbsolute`, `NotifyPointerButton`,
`NotifyKeyboardKeysym`), with a screen-cast stream of the monitor for the
absolute positions; the same stream gives the screenshots. For the app these
are ordinary pointer and keyboard events, so a click goes through GTK's
picking and gestures as a mouse click does. (Clicking through AT-SPI's
actions would not: the bug where a click on a tick box also activated its
tile would not have shown.)

AT-SPI on Wayland only knows positions inside a window. The window is
maximised (the test writes a `state.json` that says so), so window
positions are monitor positions. GTK reports widgets in a header bar and in
popovers a few pixels too far up and left; tests click those at
`harness.OFFSET` (65 % across, 70 % down) instead of the centre, which lies
inside both boxes. Everything else is exact.

## Writing a test

A test is a function `test_…(s)` in `e2e/test_gallery.py`, `e2e/test_search.py`,
`e2e/test_editing.py`, `e2e/test_updates.py`, `e2e/test_dimming.py` (or another module listed in
`run.py`); `s` is the `harness.Session`, already running.

```python
def test_something(s):
    s.start_app()                               # GLOAMING_… variables as keywords
    s.click(picture(s, "City 7"))               # a real click on the thumbnail
    settle(lambda: showing(s), key("City 7"), "City 7 shown")
    s.click(tick_box(s, "Drive 7"))
    stays(lambda: ticked(s), {"City 7", "Drive 7"}, "both ticked")
```

- `s.find(role, name)` waits for a showing widget; `s.gone(…)` for one to
  go. Roles are AT-SPI's names: `button`, `toggle button`, `check box`,
  `radio button`, `table cell` (a tile), `menu item`, `label`.
- `s.click(node_or_xy, at=…)`, `s.right_click(…)`, `s.key("Return")`,
  `s.key("Control_L", "f")` (held together), `s.type("drive")`.
- `settle(read, expected, what)` waits until a value is right; `stays(…)`
  checks that it stays right for a second. Use them instead of sleeps.
- `s.attach(pid)` follows another instance of the app, one that took over
  from the first (after an update, `test_updates.py`): it waits for its
  window and gallery as `start_app` does, and the session stops it at the
  end.
- `s.background()` is `background.json` as Gloaming last wrote it;
  `s.write_config(name, data)` puts a file in its configuration folder
  before `start_app`.
- `@expected_failure("why")` marks a test that shows a known bug in the
  app: the run still passes, and reports "XPASS" (a failure) once the bug is
  fixed, so the mark comes off.

Only tiles that are on screen can be clicked (there is no scrolling yet);
choose a category in the sidebar to bring others up.

## Known limits

- Escape does not always reach a popover that has just opened in the
  headless session; tests close menus with a click beside them.
- Widgets in header bars and popovers are clicked at an offset (above).
- The session's first key event does not reach the app; `s.key` sends a
  Shift before the first key of a test.
- Some widgets are not in the accessibility tree (the editor's Seed row,
  for one); `test_editing.py` clicks its + button by its place in the row.
- No scrolling helper yet, and one monitor size (1920x1080, scale 1).
- Screenshots are taken from the screen-cast stream; they do not show the
  pointer.
- It runs only in the dev container's image. CI (the `linux / e2e` job)
  runs it there without a GPU: Mutter and GTK then render with Mesa's
  software renderer, and the set takes about three minutes.
