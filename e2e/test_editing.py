"""Editing and saving: one of your own wallpapers is never replaced without
asking, leaving the editor with changes asks first, and Duplicate on a
tile's menu.

Your own wallpaper is put in `presets.json` before the app starts
("Evening Drive", a Synthwave Drive at seed 7), and the Synthwave category
is chosen so its tile is on screen. A change is the seed's + button.
"""

import os

from harness import OFFSET, settle, stays, wait_until

BTN_SIDE = 0x113  # the back mouse button
from test_gallery import header_title, picture, showing, ticked

OWN = "Evening Drive"
SETTINGS = {"theme": "drive", "palette": "synthwave", "car": True}
PRESETS = {"synth": [{"name": OWN, "seed": 7, "settings": SETTINGS}]}
PRESETS_BY_NAME = {p["name"]: p for p in PRESETS["synth"]}
SHOTS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "out", "e2e", "dialogs")


def own_key(name):
    return f"synth/own/{name}"


def presets(s):
    """Your own Synthwave wallpapers in presets.json, by name."""
    return {p["name"]: p for p in s.read_config("presets.json").get("synth", [])}


def start_with_own(s, **env):
    s.write_config("presets.json", PRESETS)
    s.start_app(**env)
    s.click(s.find("label", "Synthwave", within=s.find("list", "Categories")))
    settle(lambda: header_title(s), "Synthwave", "the Synthwave category")


def open_own(s):
    s.click(s.find("button", f"Edit {OWN}"))
    in_editor(s)
    settle(lambda: subtitle(s), f"{OWN} · 1920 × 1080 · Seed 7", "the editor on it")


def in_editor(s):
    s.find("button", "Use as Wallpaper")


def in_gallery(s):
    s.find("table", "Wallpapers")
    s.gone("button", "Use as Wallpaper")


def bump_seed(s):
    """The seed's + button: seed 7 becomes 8. The Seed row's own widgets
    are not in the accessibility tree, so the button is found by its place:
    the last one at the end of the row, inside the row's padding."""
    rows = s.find("list", within=s.find("grouping", "Picture"))
    x, y, w, h = rows.extents()
    s.click((x + w - 12 - 17, y + h / 2))
    settle(lambda: subtitle(s).endswith("Seed 8"), True, "the seed to be 8")


def subtitle(s):
    """The editor's subtitle ("Evening Drive · 1920 × 1080 · Seed 8")."""
    label = s.root().find(role="label", pred=lambda n: "1920 × 1080" in (n.name or ""))
    return label.name if label else None


def use_as_wallpaper(s):
    s.click(s.find("button", "Use as Wallpaper"), at=OFFSET)


def shot(s, name):
    """A picture of the session for the report (best effort)."""
    os.makedirs(SHOTS, exist_ok=True)
    try:
        s.screenshot(os.path.join(SHOTS, name))
    except Exception as e:  # noqa: BLE001
        print(f"screenshot {name}: {e}")


def dialog_is_open(s, heading):
    return s.root().find(role="label", name=heading) is not None


# --- The tests -----------------------------------------------------------------------


def test_changed_own_save_as_new(s):
    start_with_own(s)
    open_own(s)
    bump_seed(s)
    use_as_wallpaper(s)
    s.find("label", "Save Changes?")
    s.find("label", f"“{OWN}” was changed. Save the changes as a new wallpaper, or replace the original?")
    shot(s, "save-changes.png")
    s.click(s.find("button", "Save as New"))
    in_gallery(s)
    saved = presets(s)
    assert set(saved) == {OWN, f"{OWN} 2"}, saved
    assert saved[OWN]["seed"] == 7 and saved[OWN]["settings"] == SETTINGS, saved[OWN]
    assert saved[f"{OWN} 2"]["seed"] == 8, saved[f"{OWN} 2"]
    settle(lambda: showing(s), own_key(f"{OWN} 2"), "the new one on the desktop")


def test_changed_own_replace(s):
    start_with_own(s)
    open_own(s)
    bump_seed(s)
    use_as_wallpaper(s)
    s.find("label", "Save Changes?")
    s.click(s.find("button", "Replace"))
    in_gallery(s)
    saved = presets(s)
    assert set(saved) == {OWN}, saved
    assert saved[OWN]["seed"] == 8, saved[OWN]
    settle(lambda: showing(s), own_key(OWN), "the replaced one on the desktop")


def test_changed_own_cancel(s):
    start_with_own(s)
    open_own(s)
    bump_seed(s)
    use_as_wallpaper(s)
    s.find("label", "Save Changes?")
    s.click(s.find("button", "Cancel"))
    s.gone("label", "Save Changes?")
    in_editor(s)
    stays(lambda: presets(s), PRESETS_BY_NAME, "presets.json unchanged")
    assert showing(s) is None, showing(s)
    assert subtitle(s) == f"{OWN} · 1920 × 1080 · Seed 8", subtitle(s)


def test_save_to_gallery_enter_saves_as_new(s):
    """Save to Gallery… on a changed own wallpaper asks the same; Enter
    picks Save as New. The editor then has the new one, unchanged, so
    Save to Gallery… is off."""
    start_with_own(s)
    open_own(s)
    bump_seed(s)
    s.click(s.find("toggle button", "Save and export"), at=OFFSET)
    s.click(s.find("menu item", "Save to Gallery…"), at=OFFSET)
    s.find("label", "Save Changes?")
    default = s.find("button", "Save as New")
    wait_until(lambda: default.state("focused"), 5, "Save as New to have the focus")
    s.key("Return")
    s.gone("label", "Save Changes?")
    settle(lambda: set(presets(s)), {OWN, f"{OWN} 2"}, "both in presets.json")
    in_editor(s)
    settle(lambda: subtitle(s), f"{OWN} 2 · 1920 × 1080 · Seed 8", "the editor on the new one")
    assert presets(s)[OWN]["seed"] == 7
    s.click(s.find("toggle button", "Save and export"), at=OFFSET)
    item = s.find("menu item", "Save to Gallery…")
    assert not item.state("sensitive"), "Save to Gallery… is on without changes"
    # Closed by opening another dialog (Escape is unreliable in a fresh
    # popover), once the picture is rendered and Export Picture… is on.
    export = s.find("menu item", "Export Picture…")
    wait_until(lambda: export.state("sensitive"), 30, "Export Picture… to be on")
    s.click(export, at=OFFSET)
    s.click(s.find("button", "Cancel"))
    s.gone("button", "Choose File…")
    # Unchanged now: Back asks nothing.
    s.click(s.find("button", "Back"), at=OFFSET)
    in_gallery(s)


def test_unchanged_own_use_as_wallpaper(s):
    start_with_own(s)
    open_own(s)
    use_as_wallpaper(s)
    in_gallery(s)
    assert not dialog_is_open(s, "Save Changes?")
    settle(lambda: showing(s), own_key(OWN), "it on the desktop")
    assert presets(s) == PRESETS_BY_NAME, presets(s)


def test_back_with_changes_asks(s):
    start_with_own(s)
    # Without changes Back just goes.
    open_own(s)
    s.click(s.find("button", "Back"), at=OFFSET)
    in_gallery(s)
    assert not dialog_is_open(s, "Discard Changes?")

    open_own(s)
    bump_seed(s)
    s.click(s.find("button", "Back"), at=OFFSET)
    s.find("label", "Discard Changes?")
    s.find("label", f"Your changes to “{OWN}” will be lost.")
    shot(s, "discard-changes.png")
    s.click(s.find("button", "Cancel"))
    s.gone("label", "Discard Changes?")
    in_editor(s)

    # Escape asks too; Enter takes the default, Cancel.
    s.key("Escape")
    cancel = s.find("button", "Cancel")
    wait_until(lambda: cancel.state("focused"), 5, "Cancel to have the focus")
    s.key("Return")
    s.gone("label", "Discard Changes?")
    in_editor(s)

    # The back mouse button asks as well.
    s.click(s.find("button", "Use as Wallpaper").parent().parent(), button=BTN_SIDE)
    s.find("label", "Discard Changes?")
    s.click(s.find("button", "Cancel"))
    s.gone("label", "Discard Changes?")
    in_editor(s)

    # And Alt+Left; Discard goes back without saving.
    s.key("Alt_L", "Left")
    s.find("label", "Discard Changes?")
    s.click(s.find("button", "Discard"))
    in_gallery(s)
    assert presets(s) == PRESETS_BY_NAME, presets(s)
    assert showing(s) is None, showing(s)


def test_closing_with_changes_asks(s):
    start_with_own(s)
    open_own(s)
    bump_seed(s)
    s.click(s.find("button", "Close"), at=OFFSET)
    s.find("label", "Discard Changes?")
    s.click(s.find("button", "Cancel"))
    s.gone("label", "Discard Changes?")
    in_editor(s)
    s.click(s.find("button", "Close"), at=OFFSET)
    s.find("label", "Discard Changes?")
    s.click(s.find("button", "Discard"))
    # Gloaming does not make the wallpaper, so it quits with the window.
    wait_until(lambda: s.app_proc.poll() is not None, 10, "the app to quit")
    assert presets(s) == PRESETS_BY_NAME, presets(s)


def test_duplicate(s):
    start_with_own(s)
    for name in ("City 7", OWN):
        s.right_click(picture(s, name))
        s.find("menu item", "Edit")
        s.click(s.find("menu item", "Duplicate"), at=OFFSET)
        s.gone("menu item", "Duplicate")
    copy = "Synthwave City 7"
    settle(lambda: set(presets(s)), {OWN, copy, f"{OWN} 2"}, "the copies in presets.json")
    saved = presets(s)
    assert saved[copy]["seed"] == 7 and saved[copy]["settings"]["theme"] == "city", saved[copy]
    assert saved[f"{OWN} 2"]["seed"] == 7, saved[f"{OWN} 2"]
    assert saved[OWN] == PRESETS_BY_NAME[OWN], saved[OWN]
    # The original's settings as written, and the copy's as read back: the
    # same scene.
    for key, value in SETTINGS.items():
        assert saved[f"{OWN} 2"]["settings"][key] == value, saved[f"{OWN} 2"]
    # Both tiles show in the category, nothing is ticked or shown.
    s.find("table cell", copy)
    s.find("table cell", f"{OWN} 2")
    assert header_title(s) == "Synthwave"
    stays(lambda: (ticked(s), s.background().get("favourites", [])), (set(), []), "nothing ticked")
    assert showing(s) is None


def test_editing_a_builtin_saves_a_copy(s):
    s.start_app()
    s.click(s.find("button", "Edit City 7"))
    in_editor(s)
    bump_seed(s)
    use_as_wallpaper(s)
    in_gallery(s)
    assert not dialog_is_open(s, "Save Changes?")
    copy = "Synthwave City 8"
    settle(lambda: set(presets(s)), {copy}, "the copy in presets.json")
    assert presets(s)[copy]["seed"] == 8
    settle(lambda: showing(s), own_key(copy), "the copy on the desktop")


