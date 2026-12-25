"""The two editors keep feature parity: for the same scene the GNOME editor
shows the controls the macOS editor shows.

The macOS editor is built from a description of its controls
(`mac/src/controls.rs`), which `cargo build -p gloaming-mac --example
controls` makes available here. Each scene below is opened in the real GNOME
editor, and what the accessibility tree says is compared with that
description, in order: the groups with their explanations, and every
control's title, explanation, kind, range, value and whether it can be used.

Two things the accessibility tree does not have. A row for a number or a
time of day (AdwSpinRow) is not in it at all: such rows are counted, by the
room they take in their list. And of a choice only the chosen entry is seen;
the entries themselves come from the scenes crate for both.
"""

import json
import os
import re
import subprocess

from harness import OFFSET, Failure, settle

NAME = "Parity"
CLOCK = {"time_of_day": True, "hour": 16.5}
SUN = {"custom_sun_times": True, "sunrise": 400, "sunset": 1100}
EVERY_EFFECT = {f"finish_{f}": 0.5 for f in ("bloom", "bokeh", "lens", "haze", "retro")}
SCENES = {
    "synth": [
        {},
        {"theme": "ridges", "palette": "miami", "sun_x": 0.3, **CLOCK},
        {"theme": "drive", "car": True, "fx": ["wet", "palms", "retro"], **SUN, **EVERY_EFFECT},
    ],
    "planet": [
        {},
        {"world": "sun"},
        {"world": "gas", "rings": "yes", "finish_bloom": 1.25},
        {"world": "earth", "clouds": 0.8, "city_lights": False, **CLOCK, **SUN},
    ],
    "metropolis": [
        {},
        {"style": "cyberpunk", "palette": "neon"},
        {"district": "harbour", "fx": ["rain=0.50", "lens", "chromatic-aberration=1.50"], **CLOCK, **EVERY_EFFECT},
    ],
    "neon": [{}, {"palette": "ice", "shapes": ["cube", "ball"], **EVERY_EFFECT}],
    "trip": [{}, {"style": "lava", **EVERY_EFFECT}],
    "flow": [{}],
    "topo": [{}],
    "relief": [{"style": "hex", **EVERY_EFFECT}],
    "tangle": [{"style": "curls", "glow": 0.7, **EVERY_EFFECT}],
    # Those of the studio: another style and palette than the usual, and
    # the sliders away from their middle.
    "dunes": [{}, {"style": "monolith", "palette": "mars", "sun": 0.5, "haze": 1.7, **EVERY_EFFECT}],
    "karst": [{"style": "floating", "palette": "viridis", "mist": 1.5}],
    "reliquary": [{"style": "cubes", "palette": "bone", "heat": 1.4, "person": False}],
    "bismuth": [{"style": "pyrite", "palette": "gold", "steps": 0.8}],
    "medusa": [{"style": "comb", "palette": "neon", "swarm": 1.6}],
    "lanterns": [{"style": "fireflies", "palette": "reeds", "moon": 0.4}],
    "vault": [{"style": "reactor", "palette": "phosphor", "wet": 1.8, "person": False}],
    "habitat": [{"style": "night", "palette": "bronze", "towns": 1.3}],
    "paradox": [{"style": "stone", "palette": "olive", "shadow": 0.6}],
    "orrery": [{"style": "engine", "palette": "midnight", "age": 1.9}],
    "koi": [{"style": "moon", "palette": "tea", "ripples": 1.6}],
    "silk": [{"style": "foil", "palette": "emerald", "folds": 1.4}],
    "storm": [{"style": "lightning", "palette": "slate", "bolts": 2.2}],
    "meadow": [{"style": "wheat", "palette": "alpine", "wind": 1.8}],
    "ice": [{"style": "frost", "palette": "dawn", "snow": 0.7}],
    "canyon": [{"style": "flooded", "palette": "bone", "gap": 1.3}],
    "poster": [{"style": "hills", "palette": "viridis", "dots": 1.6}],
    "atoll": [{"style": "floes", "palette": "arctic", "clouds": 0.4}],
    "blossom": [{"style": "maple", "palette": "peach", "bloom": 0.6}],
    "circuit": [{"style": "powered", "palette": "labblue", "lights": 1.5}],
    "cats": [{"style": "porcelain", "palette": "plum", "cats": 1.4}],
    "lasers": [{"style": "table", "palette": "ruby", "smoke": 0.5}],
    "cosmos": [{"style": "comet", "palette": "oxygen", "reach": 1.2}],
    "outpost": [{"style": "rover", "palette": "sulphur", "craters": 1.5, "astronaut": False}],
    "arcade": [{"style": "pinball", "palette": "boardwalk", "neon": 1.7}],
    "voxels": [{"style": "highway", "palette": "handheld", "blocks": 1.3}],
    "prompt": [{"style": "setup", "palette": "dracula", "curve": 0.4}],
    "terminal": [{"style": "rain", "palette": "tideshell", "depth": 1.6}],
    "micro": [{"style": "wall", "palette": "bakelite", "wear": 1.9, "cat": False}],
    "vacuum": [{"style": "lost", "palette": "penthouse", "dust": 0.6, "cat": False}],
}


# --- The macOS editor ---------------------------------------------------------------


def mac_editor(s, scenes):
    """What the macOS editor shows for each (generator, settings)."""
    program = os.path.join(os.path.dirname(s.app_path), "examples", "controls")
    if not os.path.exists(program):
        raise Failure(f"no {program}; cargo build -p gloaming-mac --example controls")
    asked = json.dumps([{"generator": g, "settings": v} for g, v in scenes])
    out = subprocess.run([program], input=asked, capture_output=True, text=True, check=True)
    return [
        [mac_group(group, scene["settings"]) for group in scene["groups"]]
        for scene in json.loads(out.stdout)
    ]


def mac_group(group, settings):
    controls, numbers = [], 0
    for c in group["controls"]:
        value = settings[c["key"]]
        if c["type"] in ("number", "minutes"):
            numbers += 1
        elif c["type"] == "set":
            # A switch for each: the GNOME editor has no other way.
            every = c.get("empty_means_all") and not value
            for o in c["options"]:
                controls.append(
                    control(
                        o["title"], o.get("subtitle", ""), "toggle",
                        every or o["value"] in value, o.get("enabled", True),
                    )
                )
        elif c["type"] == "choice":
            chosen = next(o["title"] for o in c["options"] if o["value"] == value)
            controls.append(control(c["title"], c["subtitle"], "choice", chosen, c["enabled"]))
        elif c["type"] == "slider":
            shown = {"value": round(value, 2), "min": c["min"], "max": c["max"]}
            controls.append(control(c["title"], c["subtitle"], "slider", shown, c["enabled"]))
        else:
            controls.append(control(c["title"], c["subtitle"], c["type"], value, c["enabled"]))
    return {
        "group": group["title"],
        "about": group["description"],
        "enabled": group["enabled"],
        "controls": controls,
        "numbers": numbers,
    }


def control(title, about, kind, value, enabled):
    return {"title": title, "about": about, "kind": kind, "value": value, "enabled": enabled}


# --- The GNOME editor ---------------------------------------------------------------


def gnome_editor(s):
    """What the GNOME editor shows for the generator: the groups after
    Picture (seed and size), which every generator has."""
    groups = s.root().find_all(role="grouping", pred=lambda n: n.name)
    names = [g.name for g in groups]
    if "Picture" not in names:
        return []
    return [gnome_group(g) for g in groups[names.index("Picture") + 1 :]]


def gnome_group(group):
    rows, rest = [], []
    collect(group, rows, rest)
    header = [n.name for n in rest if n.role == "label" and n.name != group.name]
    # The header's buttons (All, None) are for the switches below them.
    header = [text for text in header if text not in ("All", "None")]
    return {
        "group": group.name,
        "about": " ".join(header),
        "enabled": group.state("sensitive"),
        "controls": [gnome_control(row) for row in rows],
        "numbers": unseen_rows(group, rows),
    }


def collect(node, rows, rest):
    """The rows with a title below `node`, and what is outside of them."""
    for child in node.children():
        if not child.showing:
            continue
        if child.name and child.role in ("list item", "combo box", "switch"):
            rows.append(child)
        else:
            rest.append(child)
            collect(child, rows, rest)


def gnome_control(row):
    inside = [n for n in row.walk() if n.showing]
    labels = [n.name for n in inside if n.role == "label"]
    slider = next((n for n in inside if n.role == "slider"), None)
    # The title comes first; an explanation, if any, is right under it.
    texts = labels[1:]
    if slider:
        kind = "slider"
        acc = slider.acc
        value = {
            "value": round(acc.get_current_value(), 2),
            "min": acc.get_minimum_value(),
            "max": acc.get_maximum_value(),
        }
        texts = texts[:-1]  # the value, drawn beside the slider
    elif row.role == "combo box":
        kind, value, texts = "choice", texts[-1], texts[:-1]
    else:
        kind = "toggle"
        value = [n for n in inside if n.role == "switch"][-1].checked
    return control(row.name, " ".join(texts), kind, value, row.state("sensitive"))


def unseen_rows(group, rows):
    """How many rows the group has that are not in the accessibility tree:
    the room in its list that no row takes, in rows."""
    lists = [n for n in group.walk() if n.role == "list" and n.showing]
    if not lists:
        return 0
    _, _, _, height = lists[0].extents()
    taken = sum(row.extents()[3] for row in rows)
    return max(0, round((height - taken) / 55))


# --- The comparison -----------------------------------------------------------------


def differences(gnome, mac):
    found = []
    g_titles, m_titles = [g["group"] for g in gnome], [m["group"] for m in mac]
    if g_titles != m_titles:
        found.append(f"groups: GNOME {g_titles}, macOS {m_titles}")
    by_title = {m["group"]: m for m in mac}
    for g in gnome:
        m = by_title.get(g["group"])
        if m is None:
            continue
        for what in ("about", "enabled", "numbers"):
            if g[what] != m[what]:
                found.append(f"{g['group']}, {what}: GNOME {g[what]!r}, macOS {m[what]!r}")
        names = [c["title"] for c in g["controls"]], [c["title"] for c in m["controls"]]
        if names[0] != names[1]:
            found.append(f"{g['group']}: GNOME {names[0]}, macOS {names[1]}")
        theirs = {c["title"]: c for c in m["controls"]}
        for c in g["controls"]:
            other = theirs.get(c["title"], c)
            for what in ("about", "kind", "value", "enabled"):
                if c[what] != other[what]:
                    found.append(
                        f"{g['group']} > {c['title']}, {what}: "
                        f"GNOME {c[what]!r}, macOS {other[what]!r}"
                    )
    return found


def compare(s, generators):
    scenes = [(g, settings) for g in generators for settings in SCENES[g]]
    mac = mac_editor(s, scenes)
    presets = {}
    for n, (generator, settings) in enumerate(scenes):
        # Settings of its own for each: the same scene twice is one tile.
        presets.setdefault(generator, []).append(
            {"name": f"{NAME} {n}", "seed": 7, "settings": settings}
        )
    s.write_config("presets.json", presets)
    s.start_app(GLOAMING_SEARCH=NAME)
    wrong = []
    for n, (generator, settings) in enumerate(scenes):
        s.click(s.find("button", f"Edit {NAME} {n}"))
        s.find("button", "Use as Wallpaper")
        try:
            # The controls take the settings at once; a moment for the tree.
            settle(lambda: differences(gnome_editor(s), mac[n]), [], "", timeout=2)
        except Failure:
            for line in differences(gnome_editor(s), mac[n]):
                wrong.append(f"{generator} {json.dumps(settings)}: {line}")
        s.click(s.find("button", "Back"), at=OFFSET)
        s.find("table", "Wallpapers")
    if wrong:
        raise Failure("the editors differ:\n  " + "\n  ".join(wrong))


# In parts, each short enough for one test.
def test_parity_synthwave_and_metropolis(s):
    compare(s, ["synth", "metropolis"])


def test_parity_planet_and_neon(s):
    compare(s, ["planet", "neon"])


def test_parity_abstract_scenes(s):
    compare(s, ["trip", "flow", "topo", "relief", "tangle"])


def test_parity_studio_landscapes(s):
    compare(s, ["dunes", "karst", "medusa", "lanterns", "habitat"])


def test_parity_studio_objects(s):
    compare(s, ["reliquary", "bismuth", "vault", "paradox", "orrery"])


def test_parity_studio_outdoors(s):
    compare(s, ["storm", "meadow", "ice", "canyon", "atoll"])


def test_parity_studio_close_up(s):
    compare(s, ["koi", "silk", "poster", "blossom", "circuit"])


def test_parity_studio_night(s):
    compare(s, ["cats", "lasers", "cosmos", "outpost", "vacuum"])


def test_parity_studio_retro(s):
    compare(s, ["arcade", "voxels", "prompt", "terminal", "micro"])


def test_parity_covers_every_generator(s):
    """A new generator needs a scene here."""
    source = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    with open(os.path.join(source, "scenes", "src", "generators", "mod.rs")) as f:
        kinds = f.read().split("pub fn kinds()")[1].split("\n}")[0]
    ids = set(re.findall(r"&(\w+)::KIND\b", kinds))
    # The studio's describe themselves.
    studio = os.path.join(source, "core", "src", "studio")
    for name in os.listdir(studio):
        with open(os.path.join(studio, name)) as f:
            ids.update(re.findall(r'static SET: Set = Set \{\s+id: "(\w+)"', f.read()))
    if ids != set(SCENES):
        raise Failure(f"the generators are {sorted(ids)}, the scenes here {sorted(SCENES)}")
