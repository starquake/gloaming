"""After an update: Gloaming restarts into the new version. The update is
played with `GLOAMING_UPDATED_FILE`, a file in the scratch folder that
stands for Flatpak's `/app/.updated`; outside a Flatpak the "new version"
is the same program started again, with `--gapplication-replace`. It takes
the application's name on the private session bus, and the old instance
quits.
"""

import os

from gi.repository import Atspi

from harness import APP_ID, OFFSET, settle, stays, wait_until
from test_editing import bump_seed, in_editor, open_own, start_with_own, subtitle
from test_gallery import key, picture, showing

BANNER = "Gloaming was updated"


def updated_file(s):
    return os.path.join(s.scratch, "updated")


def play_update(s):
    """Install the "update": the file appears, the banner follows. Returns
    the banner's Restart button."""
    with open(updated_file(s), "w"):
        pass
    s.find("label", BANNER, timeout=15)
    return s.find("button", "Restart")


def taken_over(s, old):
    """Wait for another process to own the application's name and for the
    old one to have quit; return the new one's process id."""
    new = wait_until(
        lambda: (pid := s.name_owner_pid(APP_ID)) and pid != old and pid,
        30,
        "a new instance to own the application's name",
    )
    wait_until(lambda: not s.app_alive(old), 15, "the old instance to quit")
    assert s.app_proc.returncode == 0, f"the old instance exited with {s.app_proc.returncode}"
    assert s.app_alive(new), "the new instance is gone"
    # The session follows it from now on, also to stop it at the end.
    s.app_pid = new
    return new


def windows(pid):
    """The showing windows of process `pid`, as the accessibility bus has
    them."""
    desktop = Atspi.get_desktop(0)
    found = []
    for i in range(desktop.get_child_count()):
        app = desktop.get_child_at_index(i)
        if not app or app.get_process_id() != pid:
            continue
        for j in range(app.get_child_count()):
            child = app.get_child_at_index(j)
            states = child.get_state_set()
            if states.contains(Atspi.StateType.SHOWING) and states.contains(Atspi.StateType.VISIBLE):
                found.append(child.get_name())
    return found


def test_restart_from_the_banner(s):
    s.start_app(GLOAMING_UPDATED_FILE=updated_file(s))
    old = s.app_proc.pid
    assert s.name_owner_pid(APP_ID) == old
    assert s.root().find(role="label", name=BANNER) is None, "a banner before the update"

    s.click(play_update(s))
    new = taken_over(s, old)
    # The new instance has the window, without the banner: its "sandbox"
    # has no update file.
    s.attach(new)
    assert not os.path.exists(updated_file(s))
    stays(lambda: s.root().find(role="label", name=BANNER), None, "no banner after the restart")


def test_restart_asks_about_changes(s):
    start_with_own(s, GLOAMING_UPDATED_FILE=updated_file(s))
    old = s.app_proc.pid
    open_own(s)
    bump_seed(s)
    restart = play_update(s)

    # Cancel keeps the changes and this instance.
    s.click(restart)
    s.find("label", "Discard Changes?")
    s.click(s.find("button", "Cancel"))
    s.gone("label", "Discard Changes?")
    in_editor(s)
    assert subtitle(s).endswith("Seed 8"), subtitle(s)
    stays(lambda: s.name_owner_pid(APP_ID), old, "the same instance after Cancel")

    s.click(s.find("button", "Restart"))
    s.find("label", "Discard Changes?")
    s.click(s.find("button", "Discard"))
    s.attach(taken_over(s, old))


def test_closing_the_window_restarts_in_the_background(s):
    s.start_app(GLOAMING_UPDATED_FILE=updated_file(s))
    old = s.app_proc.pid
    # Gloaming makes the wallpaper, so it keeps running without a window.
    s.click(picture(s, "City 7"))
    settle(lambda: showing(s), key("City 7"), "City 7 shown")
    wait_until(lambda: s.background().get("shown"), 30, "the wallpaper to be set")
    play_update(s)

    s.click(s.find("button", "Close"), at=OFFSET)
    new = taken_over(s, old)
    # In the background: alive, and no window.
    stays(lambda: (s.app_alive(new), windows(new)), (True, []), "the new instance, windowless", 3)
    assert s.name_owner_pid(APP_ID) == new
    assert showing(s) == key("City 7"), showing(s)
