#!/usr/bin/env python3
"""wallpaper-screens - spanned wallpaper on two screens, its right half otherwise.

GNOME cannot do this itself: with one screen it shows the middle of a
double-wide wallpaper, and with three it stretches it over all of them. This
helper watches the screens and the wallpaper setting, and swaps between the
two versions gnome-dynamic.py makes:

    <name>.xml          the whole picture, spanned over exactly two screens
    <name>-right.xml    its right half, on every screen: with one screen, or
                        with three or more (e.g. the laptop's own screen too)

Wallpapers without a "-right" version are left alone.

    ./wallpaper-screens.py              # keep watching (what the service runs)
    ./wallpaper-screens.py --once       # set it right for the screens now, then stop
    ./wallpaper-screens.py --install    # start it now and at every login
    ./wallpaper-screens.py --uninstall  # stop it and go back to the spanned wallpaper
    ./wallpaper-screens.py --once --monitors 1   # pretend there is one screen (to test)
"""

import argparse
import pathlib
import subprocess
import sys

from gi.repository import Gio, GLib

SUFFIX = "-right.xml"
KEYS = ("picture-uri", "picture-uri-dark")
SERVICE = "wallpaper-screens.service"
UNIT = pathlib.Path.home() / ".config/systemd/user" / SERVICE
MUTTER = ("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig",
          "org.gnome.Mutter.DisplayConfig")


def count_screens(bus):
    """Number of screens in use (mirrored screens count as one)."""
    state = bus.call_sync(*MUTTER, "GetCurrentState", None, None,
                          Gio.DBusCallFlags.NONE, 5000, None).unpack()
    return len(state[2])


def wanted(uri, screens):
    """The URI this wallpaper should have with this many screens, or None to
    leave it alone."""
    file = Gio.File.new_for_uri(uri)
    path = file.get_path()
    if not path or not path.endswith(".xml"):
        return None
    if path.endswith(SUFFIX):
        whole = pathlib.Path(path[:-len(SUFFIX)] + ".xml")
        if screens == 2 and whole.exists():
            return whole.as_uri()
        return uri
    right = pathlib.Path(path[:-len(".xml")] + SUFFIX)
    if not right.exists():
        return None
    return uri if screens == 2 else right.as_uri()


def apply(settings, screens):
    ours = False
    for key in KEYS:
        uri = settings.get_string(key)
        new = wanted(uri, screens)
        if new is None:
            continue
        ours = True
        if new != uri:
            settings.set_string(key, new)
            print(f"{screens} screen(s): {key} -> {pathlib.PurePath(new).name}", flush=True)
    # Only touch the placement when the wallpaper is one of ours
    if ours:
        options = "spanned" if screens == 2 else "zoom"
        if settings.get_string("picture-options") != options:
            settings.set_string("picture-options", options)
    Gio.Settings.sync()


def watch(settings, bus, fixed):
    pending = [0]

    def run():
        pending[0] = 0
        try:
            apply(settings, fixed or count_screens(bus))
        except GLib.Error as e:
            print(f"could not read the screens: {e.message}", file=sys.stderr, flush=True)
        return GLib.SOURCE_REMOVE

    def soon(*_):
        # Docking changes the screens several times in a row: wait until it settles
        if pending[0]:
            GLib.source_remove(pending[0])
        pending[0] = GLib.timeout_add(1000, run)

    bus.signal_subscribe(MUTTER[0], MUTTER[2], "MonitorsChanged", MUTTER[1], None,
                         Gio.DBusSignalFlags.NONE, soon)
    for key in KEYS:
        settings.connect(f"changed::{key}", soon)   # another wallpaper picked in Settings
    apply(settings, fixed or count_screens(bus))
    GLib.MainLoop().run()


def systemctl(*args, check=True):
    subprocess.run(["systemctl", "--user", *args], check=check)


def install():
    UNIT.parent.mkdir(parents=True, exist_ok=True)
    UNIT.write_text(f"""[Unit]
Description=Spanned wallpaper on two screens, its right half otherwise
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart={sys.executable} {pathlib.Path(__file__).resolve()}
Restart=on-failure
RestartSec=5

[Install]
WantedBy=graphical-session.target
""")
    systemctl("daemon-reload")
    systemctl("enable", "--now", SERVICE)
    print(f"Installed and started ({UNIT}).")


def uninstall(settings):
    systemctl("disable", "--now", SERVICE, check=False)
    UNIT.unlink(missing_ok=True)
    systemctl("daemon-reload")
    apply(settings, 2)     # back to the whole picture
    print("Removed; the wallpaper is spanned again.")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("--once", action="store_true", help="apply once and stop")
    ap.add_argument("--monitors", type=int, metavar="N",
                    help="act as if N screens are connected (for testing)")
    ap.add_argument("--install", action="store_true", help="run at every login (systemd user service)")
    ap.add_argument("--uninstall", action="store_true", help="remove the service again")
    args = ap.parse_args()

    settings = Gio.Settings.new("org.gnome.desktop.background")
    if args.install:
        return install()
    if args.uninstall:
        return uninstall(settings)
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    if args.once:
        return apply(settings, args.monitors or count_screens(bus))
    watch(settings, bus, args.monitors)


if __name__ == "__main__":
    main()
