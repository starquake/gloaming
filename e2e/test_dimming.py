"""Options that change nothing are dimmed: Synthwave's extras that belong to
other themes, and Time of Day while no wallpaper in use has one."""

import os

from harness import OFFSET, settle
from test_gallery import key, picture, showing

SHOTS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "out", "e2e", "dimming")


def shot(s, name):
    """A picture of the session for the report (best effort)."""
    os.makedirs(SHOTS, exist_ok=True)
    try:
        s.screenshot(os.path.join(SHOTS, name))
    except Exception as e:  # noqa: BLE001
        print(f"screenshot {name}: {e}")


def usable(s, name):
    """Whether the row called `name` can be used, as the accessibility
    tree says. The row itself comes before the widgets inside it, which
    stay sensitive on their own."""
    return s.find(name=name).state("sensitive")


def usable_rows(s, names):
    return {name for name in names if usable(s, name)}


EXTRAS = ["Wet", "Haze", "Sky", "Palms", "City", "Stars", "Mountain", "Retro", "Teal"]
TIMES = ["Fixed", "Live", "Day Cycle"]


def test_extras_of_other_themes_are_dimmed(s):
    s.start_app()
    s.click(s.find("button", "Edit Ridges 2"))
    s.find("button", "Use as Wallpaper")
    settle(lambda: usable_rows(s, EXTRAS), {"Sky", "Stars", "Retro", "Teal"}, "the extras of Ridges")
    assert not usable(s, "Car"), "the car can be chosen without a road"
    shot(s, "ridges-extras.png")
    s.click(s.find("button", "Back"), at=OFFSET)

    # A drive has a road and a city: everything applies.
    s.click(s.find("button", "Edit Drive 7"))
    s.find("button", "Use as Wallpaper")
    settle(lambda: usable_rows(s, EXTRAS), set(EXTRAS), "the extras of Drive")
    assert usable(s, "Car"), "the car cannot be chosen on a road"


def test_time_of_day_is_dimmed_without_a_timed_wallpaper(s):
    s.start_app()
    # Nothing chosen yet: it may still come to matter.
    settle(lambda: usable_rows(s, TIMES), set(TIMES), "Time of Day before a wallpaper is chosen")

    s.click(picture(s, "Mandala 7"))
    settle(lambda: showing(s), key("Mandala 7", "trip"), "Mandala 7 on the desktop")
    settle(lambda: usable_rows(s, TIMES), set(), "Time of Day with a Trip wallpaper")
    shot(s, "trip-time-of-day.png")

    s.click(picture(s, "City 7"))
    settle(lambda: showing(s), key("City 7"), "City 7 on the desktop")
    settle(lambda: usable_rows(s, TIMES), set(TIMES), "Time of Day with a Synthwave wallpaper")
