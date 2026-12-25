"""The shared effects in the editor: every generator offers the ones that
suit it, and the amounts of a wallpaper of your own are shown and kept."""

import os

from harness import OFFSET, settle
from test_gallery import header_title

SHOTS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "out", "e2e", "effects")

ALL = ["Bloom", "Bokeh", "Lens", "Haze", "Retro"]
# Synthwave and Metropolis are not here: some of their own extras have the
# same names.
SUIT = {
    "Trip": ("Mandala 7", {"Retro"}),
    "Neon": ("Candy 5", {"Bloom", "Bokeh", "Lens", "Retro"}),
    "Planet": ("Earth 2", {"Bloom"}),
    "Relief": ("Blocks Ember 3", {"Bloom", "Bokeh", "Haze"}),
}
PRESETS = {
    "neon": [{"name": "Drizzly Ice", "seed": 9, "settings": {"palette": "ice", "finish_bokeh": 0.5}}],
    "metropolis": [
        {"name": "Drizzly Harbour", "seed": 3, "settings": {"fx": ["rain=0.50", "chromatic-aberration=1.25"], "finish_bloom": 1.5}}
    ],
}


def shot(s, name):
    """A picture of the session for the report (best effort)."""
    os.makedirs(SHOTS, exist_ok=True)
    try:
        s.screenshot(os.path.join(SHOTS, name))
    except Exception as e:  # noqa: BLE001
        print(f"screenshot {name}: {e}")


def edit(s, category, wallpaper):
    s.click(s.find("label", category, within=s.find("list", "Categories")))
    settle(lambda: header_title(s), category, f"the {category} category")
    s.click(s.find("button", f"Edit {wallpaper}"))
    s.find("button", "Use as Wallpaper")


def back(s):
    s.click(s.find("button", "Back"), at=OFFSET)
    s.find("table", "Wallpapers")
    s.gone("button", "Use as Wallpaper")


def amount(s, name):
    """The amount the slider of the effect called `name` is at."""
    row = s.find("list item", name)
    return round(s.find("slider", within=row).acc.get_current_value(), 2)


def test_every_generator_offers_the_effects_that_suit_it(s):
    s.start_app()
    for category, (wallpaper, suit) in SUIT.items():
        edit(s, category, wallpaper)
        s.find(name="Effects")
        settle(
            lambda: {name for name in ALL if s.root().find(role="list item", name=name)},
            suit,
            f"the effects of {category}",
        )
        shot(s, f"{category.lower()}.png")
        back(s)


def test_the_amounts_of_a_wallpaper_are_shown_and_kept(s):
    s.write_config("presets.json", PRESETS)
    # Only these two in the gallery, so both are on screen.
    s.start_app(GLOAMING_SEARCH="Drizzly")
    s.click(s.find("button", "Edit Drizzly Ice"))
    settle(lambda: amount(s, "Bokeh"), 0.5, "the bokeh of Drizzly Ice")
    assert amount(s, "Bloom") == 0.0
    # Back asks nothing: showing the settings did not change them.
    back(s)
    s.click(s.find("button", "Edit Drizzly Harbour"))
    settle(lambda: amount(s, "Rain"), 0.5, "the rain of Drizzly Harbour")
    assert amount(s, "Bloom") == 1.5
    assert amount(s, "Chromatic Aberration") == 1.25
    assert amount(s, "Lens") == 0.0
    assert amount(s, "Haze") == 0.0
    shot(s, "metropolis-extras.png")
    back(s)
