"""The gallery, driven as a person would: real pointer clicks and key
presses (through Mutter's remote-desktop interface), widgets found through
the accessibility tree, results read from the tree and from Gloaming's own
settings file. Each test gets a fresh session and empty settings.

Tiles used, all in the first row or two of the gallery at 1920x1080:
Ridges 2, City 7, Drive 7 (row one, after Surprise Me) and Road 13
(row two), all Synthwave built-ins.
"""

import os

from harness import OFFSET, Failure, expected_failure, settle, stays, wait_until

SHOTS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "out", "e2e", "topo")


def key(name, generator="synth"):
    """A built-in tile's key, as background.json has it."""
    return f"{generator}/builtin/{name}"


# An empty spot in the gallery's pane, below its last group: a click there
# does nothing but close a menu.
EMPTY = (1730, 1000)


# --- Reading the gallery -----------------------------------------------------------


def tile(s, name):
    return s.find("table cell", name, within=s.find("table", "Wallpapers"))


def picture(s, name):
    """A tile's thumbnail (the first image in it; Surprise Me's icon is
    the second)."""
    return wait_until(lambda: tile(s, name).find(role="image"), 5, f"{name}'s picture")


def tick_box(s, name):
    return s.find("check box", f"Take Turns: {name}")


def ticked(s):
    """The names of the tiles whose tick box is ticked, as the
    accessibility tree says; those scrolled out of the window too."""
    names, way = set(), None
    for cell in cells(s):
        # The tiles are built alike, and there are hundreds of them: from
        # one the way to the box is known for the next.
        box = cell.follow(way) if way else None
        if not (box and is_tick_box(box)):
            way = cell.way_to(is_tick_box)
            box = cell.follow(way) if way else None
        if box and box.checked:
            names.add(box.name.removeprefix("Take Turns: "))
    return names


def is_tick_box(node):
    return node.is_a("check box", None, True, lambda n: n.name.startswith("Take Turns: "))


def favourites(s):
    return set(s.background().get("favourites", []))


def showing(s):
    """The tile on the desktop, from background.json (`None` when
    Gloaming does not make the wallpaper)."""
    cfg = s.background()
    pick = cfg.get("pick")
    return pick["favourite"] if cfg.get("managing") and pick else None


def status(s):
    """The title of the On Your Desktop row: what is showing."""
    group = s.find("grouping", "On Your Desktop")
    row = wait_until(lambda: group.find(role="list item"), 5, "the status row")
    return row.name


def caption(s, name):
    """The second label of a tile: its generator, or what Surprise Me does."""
    labels = tile(s, name).find_all(role="label")
    return labels[1].text if len(labels) > 1 else None


def header_title(s):
    """The title in the content's header bar."""
    label = s.root().find(
        role="label", pred=lambda n: n.extents()[1] < 40 and n.extents()[0] > 400
    )
    return label.text if label else None


def cells(s):
    """Every tile of the gallery. Not `find_all`, which would look through
    the widgets of each: there are hundreds of tiles."""
    return [
        c
        for c in s.find("table", "Wallpapers").children()
        if c.is_a("table cell", None, True, None)
    ]


def visible_tiles(s):
    return [c.name for c in cells(s)]


def button_showing(s, name):
    return s.root().find(role="button", name=name) is not None


# --- The tests -----------------------------------------------------------------------


def test_ticking_several_keeps_the_ticks(s):
    """The regression test: a click on a tick box used to also activate
    its tile, which made that tile the wallpaper and the only one ticked."""
    s.start_app()
    a, b, c = "City 7", "Drive 7", "Road 13"
    s.click(picture(s, a))
    settle(lambda: (showing(s), favourites(s)), (key(a), {key(a)}), f"{a} shown, only it ticked")
    settle(lambda: ticked(s), {a}, f"{a}'s tick box ticked")

    for name in (b, c):
        s.click(tick_box(s, name))
        settle(lambda: name in ticked(s), True, f"{name}'s tick box to be ticked")

    stays(lambda: ticked(s), {a, b, c}, "the tick boxes of all three are ticked")
    stays(
        lambda: (favourites(s), showing(s)),
        ({key(a), key(b), key(c)}, key(a)),
        f"background.json ticks all three and {a} is still showing",
    )
    s.find("label", "3 wallpapers take turns")
    settle(
        lambda: status(s).startswith(f"Synthwave {a},"),
        True,
        f"the pane to say {a} is on the desktop",
        timeout=90,
    )
    assert showing(s) == key(a)


def test_click_with_a_set_ticked_keeps_the_ticks(s):
    s.start_app()
    a, b, c = "Drive 7", "City 7", "Road 13"
    s.click(picture(s, a))
    settle(lambda: showing(s), key(a), f"{a} shown")
    s.click(tick_box(s, b))
    settle(lambda: favourites(s), {key(a), key(b)}, f"{a} and {b} ticked")

    s.click(picture(s, c))
    settle(lambda: showing(s), key(c), f"{c} shown after a click on its picture")
    stays(lambda: favourites(s), {key(a), key(b)}, "the ticks in background.json stay")
    stays(lambda: ticked(s), {a, b}, "the tick boxes stay, and the clicked tile is not ticked")

    # Next goes on with the ticked ones from the first in the gallery's
    # order: City 7 comes before Drive 7.
    s.click(s.find("button", "Next"))
    settle(lambda: showing(s), key(b), f"Next to show {b}, the first ticked tile")
    stays(lambda: favourites(s), {key(a), key(b)}, "the ticks stay after Next")


def test_unticking_the_last_one_stops(s):
    s.start_app()
    a = "City 7"
    s.click(picture(s, a))
    settle(lambda: showing(s), key(a), f"{a} shown")
    settle(lambda: button_showing(s, "Stop"), True, "the Stop button")
    assert not button_showing(s, "Resume"), "Resume shows while Gloaming makes the wallpaper"

    s.click(tick_box(s, a))
    settle(
        lambda: (s.background().get("managing"), favourites(s), s.background().get("pick")),
        (False, set(), None),
        "Gloaming to stop, with nothing ticked",
    )
    settle(lambda: ticked(s), set(), "no tick box ticked")
    settle(lambda: status(s), "Click a wallpaper to put it on your desktop", "the pane's text")
    for name in ("Stop", "Next", "Resume"):
        assert not button_showing(s, name), f"{name} still shows after the last untick"


def test_categories(s):
    s.start_app()
    categories = s.find("list", "Categories")
    s.click(s.find("label", "Planet", within=categories))
    settle(lambda: header_title(s), "Planet", "the header to say Planet")
    names = visible_tiles(s)
    assert "Surprise Me" not in names, names
    assert names[-1] == "New Wallpaper", names
    planets = names[:-1]
    assert planets, "no Planet tiles"
    for name in planets:
        assert caption(s, name).startswith("Planet"), (name, caption(s, name))

    s.click(s.find("label", "All", within=categories))
    settle(lambda: header_title(s), "All Wallpapers", "the header to say All Wallpapers")
    names = visible_tiles(s)
    assert names[0] == "Surprise Me" and len(names) > len(planets) + 2, names


def test_topo_has_its_category_and_controls(s):
    """The newest generator, end to end: its category, its tiles, and an
    editor with its own controls set as the tile's preset says."""
    s.start_app()
    s.click(s.find("label", "Topo", within=s.find("list", "Categories")))
    settle(lambda: header_title(s), "Topo", "the header to say Topo")
    names = visible_tiles(s)
    assert "Islands Forest 12" in names and "Neon 14" in names, names

    s.click(s.find("button", "Edit Islands Forest 12"))
    s.find("button", "Use as Wallpaper")
    s.find("label", "1920 × 1080 · Seed 12")
    terrain = s.find("combo box", "Terrain")
    assert terrain.find(role="label", name="Islands"), "the Terrain is not Islands"
    palette = s.find("combo box", "Palette")
    assert palette.find(role="label", name="Forest"), "the Palette is not Forest"
    sheet = s.find("switch", "Map Sheet")
    assert sheet.checked, "the map sheet is off"
    # The picture itself: the editor says while it is still drawing.
    s.gone("label", "Rendering…", timeout=90)
    try:
        os.makedirs(SHOTS, exist_ok=True)
        s.screenshot(os.path.join(SHOTS, "topo-editor.png"))
    except Exception as e:  # noqa: BLE001
        print(f"screenshot: {e}")


def test_metropolis_has_its_category_and_controls(s):
    """The isometric city, end to end: its category, its tiles, and an
    editor with its own controls set as the tile's preset says."""
    s.start_app()
    s.click(s.find("label", "Metropolis", within=s.find("list", "Categories")))
    settle(lambda: header_title(s), "Metropolis", "the header to say Metropolis")
    names = visible_tiles(s)
    assert "Harbour Ice 5" in names and "Downtown Neon 4" in names, names

    s.click(s.find("button", "Edit Harbour Ice 5"))
    s.find("button", "Use as Wallpaper")
    s.find("label", "1920 × 1080 · Seed 5")
    district = s.find("combo box", "District")
    assert district.find(role="label", name="Harbour"), "the District is not Harbour"
    palette = s.find("combo box", "Palette")
    assert palette.find(role="label", name="Ice"), "the Palette is not Ice"
    style = s.find("combo box", "Style")
    assert style.find(role="label", name="Classic"), "the Style is not Classic"
    traffic = s.find("switch", "Traffic")
    assert traffic.checked, "the traffic is off"
    assert s.find("switch", "Hyperloop").checked, "the hyperloop is off"
    # The picture itself: the editor says while it is still drawing.
    s.gone("label", "Rendering…", timeout=90)
    try:
        os.makedirs(SHOTS, exist_ok=True)
        s.screenshot(os.path.join(SHOTS, "metropolis-editor.png"))
    except Exception as e:  # noqa: BLE001
        print(f"screenshot: {e}")


def test_relief_has_its_category_and_controls(s):
    """Relief, end to end: its category, its tiles, and an editor whose
    controls are set as the tile's preset says."""
    s.start_app()
    s.click(s.find("label", "Relief", within=s.find("list", "Categories")))
    settle(lambda: header_title(s), "Relief", "the header to say Relief")
    names = visible_tiles(s)
    assert "Blocks Ember 3" in names and "Hex Neon 6" in names, names

    s.click(s.find("button", "Edit Hex Neon 6"))
    s.find("button", "Use as Wallpaper")
    s.find("label", "1920 × 1080 · Seed 6")
    style = s.find("combo box", "Style")
    assert style.find(role="label", name="Hex"), "the Style is not Hex"
    palette = s.find("combo box", "Palette")
    assert palette.find(role="label", name="Neon"), "the Palette is not Neon"
    s.gone("label", "Rendering…", timeout=90)


def test_tangle_has_its_category_and_controls(s):
    """Tangle, end to end: its category, its tiles, and an editor whose
    controls are set as the tile's preset says."""
    s.start_app()
    s.click(s.find("label", "Tangle", within=s.find("list", "Categories")))
    settle(lambda: header_title(s), "Tangle", "the header to say Tangle")
    names = visible_tiles(s)
    assert "Worms Neon 7" in names and "Curls Candy 7" in names, names

    s.click(s.find("button", "Edit Curls Candy 7"))
    s.find("button", "Use as Wallpaper")
    s.find("label", "1920 × 1080 · Seed 7")
    style = s.find("combo box", "Style")
    assert style.find(role="label", name="Curls"), "the Style is not Curls"
    palette = s.find("combo box", "Palette")
    assert palette.find(role="label", name="Candy"), "the Palette is not Candy"
    s.gone("label", "Rendering…", timeout=90)


def test_studio_generators_have_their_categories_and_controls(s):
    """The studio's generators, by a few of them, the first and
    the last too: their categories, their tiles, and an editor set as the tile's preset says."""
    s.start_app()
    for title, tile, style in (
        ("Dunes", "Star Moon 7", "Star"),
        ("Orrery", "Movement Brass 3", "Movement"),
        ("Circuit", "Gold Blackgold 6", "Gold"),
        ("Vacuum", "Boards Nursery 7", "Boards"),
    ):
        # There are more of them than fit on the screen.
        categories = s.find("list", "Categories")
        s.click(s.scroll_to(s.find("label", title, within=categories), categories))
        settle(lambda: header_title(s), title, f"the header to say {title}")
        s.click(s.find("button", f"Edit {tile}"))
        s.find("button", "Use as Wallpaper")
        row = s.find("combo box", "Style")
        assert row.find(role="label", name=style), f"the Style is not {style}"
        s.gone("label", "Rendering…", timeout=90)
        s.click(s.find("button", "Back"), at=OFFSET)
        s.find("table", "Wallpapers")


def test_edit_button_opens_the_editor(s):
    s.start_app()
    s.click(s.find("button", "Edit City 7"))
    s.find("button", "Use as Wallpaper")
    s.find("label", "1920 × 1080 · Seed 7")
    settle(lambda: header_title(s), "Synthwave", "the editor's title")
    theme = s.find("combo box", "Theme")
    assert theme.find(role="label", name="City"), "the Theme is not City"

    s.click(s.find("button", "Back"), at=OFFSET)
    s.find("button", "Edit City 7")
    s.gone("button", "Use as Wallpaper")


def test_own_preset_edit_and_delete(s):
    """Made through the UI: New, Neon, Save to Gallery."""
    s.start_app()
    s.click(s.find("button", "New"), at=OFFSET)
    s.click(s.find("menu item", "Neon"), at=OFFSET)
    s.find("button", "Use as Wallpaper")
    settle(lambda: header_title(s), "Neon", "the editor for Neon")

    s.click(s.find("toggle button", "Save and export"), at=OFFSET)
    s.click(s.find("menu item", "Save to Gallery…"), at=OFFSET)
    s.find("label", "Save to Gallery")
    s.click(s.find("button", "Save"))
    saved = wait_until(
        lambda: s.read_config("presets.json").get("neon"), 10, "the preset in presets.json"
    )
    name = saved[0]["name"]
    s.click(s.find("button", "Back"), at=OFFSET)

    # Only Neon's tiles, so the new one is on screen.
    s.click(s.find("label", "Neon", within=s.find("list", "Categories")))
    settle(lambda: header_title(s), "Neon", "the Neon category")
    assert caption(s, name) == "Neon · Yours", caption(s, name)

    # A built-in tile's menu has Edit only.
    builtin = next(n for n in visible_tiles(s) if n not in (name, "New Wallpaper"))
    s.right_click(picture(s, builtin))
    s.find("menu item", "Edit")
    assert s.root().find(role="menu item", name="Delete") is None, "Delete on a built-in tile"
    # Closed with a click beside it (Escape reaches a fresh popover only
    # some of the time in the headless session).
    s.click(EMPTY)
    s.gone("menu item", "Edit")

    s.right_click(picture(s, name))
    s.find("menu item", "Edit")
    s.click(s.find("menu item", "Delete"), at=OFFSET)
    s.find("label", f"Delete “{name}”?")
    s.click(s.find("button", "Delete"))
    s.gone("table cell", name)
    assert not s.read_config("presets.json").get("neon"), s.read_config("presets.json")


def test_change_setting_sets_the_surprise_caption(s):
    s.start_app()
    # The Change rows need something to change to: tick Surprise Me.
    s.click(tick_box(s, "Surprise Me"))
    settle(lambda: showing(s), "random", "Surprise Me on the desktop")
    settle(lambda: caption(s, "Surprise Me"), "A new scene when you click Next", "the caption")

    s.click(s.find("radio button", "Every Day"))
    settle(lambda: s.background().get("daily"), True, "daily in background.json")
    settle(lambda: caption(s, "Surprise Me"), "A new scene every day", "the caption")

    s.click(s.find("radio button", "Only When I Say"))
    settle(lambda: s.background().get("daily"), False, "daily off in background.json")
    settle(lambda: caption(s, "Surprise Me"), "A new scene when you click Next", "the caption")


def test_enter_on_a_tile_shows_it(s):
    s.start_app()
    target = "City 7"
    for _ in range(20):
        focused = s.root().find(pred=lambda n: n.state("focused"))
        if focused is not None and focused.role == "table cell" and focused.name == target:
            break
        s.key("Tab")
    else:
        raise Failure(f"Tab never reached the {target} tile")
    s.key("Return")
    settle(lambda: showing(s), key(target), f"{target} shown after Enter")
    settle(lambda: ticked(s), {target}, f"{target} ticked")




