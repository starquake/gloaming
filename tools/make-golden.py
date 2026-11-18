#!/usr/bin/env python3
"""Render the reference pictures in ../golden with the Python generators.

Pillow's film grain (Image.effect_noise) is different on every run, so the
real scripts never produce the same file twice. Here the grain is replaced by
flat grey (128): the overlay/blend step still runs, but the result is
repeatable. The Rust port needs the same switch ("flat grain") for its tests.

For synthgen the two cairo layers are also saved before Pillow touches them
(<name>.base.png and <name>.glow.png), so the vector stage and the bloom stage
can be checked separately.

    ./make-golden.py            # all cases (each in its own process)
    ./make-golden.py --missing  # only the cases that have no picture yet
    ./make-golden.py --list
"""
import datetime
import importlib.util
import pathlib
import random
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
REF = HERE.parent / "reference"
OUT = HERE.parent / "golden"
SMALL, FULL = "1920x540", "7680x2160"
DAY = ["--daylight", "08:45-16:29"]

CASES = [  # name, script, arguments
    ("synth-ridges-2", "synthgen", ["--theme", "ridges", "--seed", "2", "--size", SMALL]),
    ("synth-city-7", "synthgen", ["--theme", "city", "--seed", "7", "--size", SMALL]),
    ("synth-drive-7", "synthgen", ["--theme", "drive", "--seed", "7", "--size", SMALL]),
    ("synth-road-13", "synthgen", ["--theme", "road", "--seed", "13", "--size", SMALL]),
    ("synth-drive-7-ember", "synthgen", ["--theme", "drive", "--seed", "7", "--palette", "ember", "--size", SMALL]),
    ("synth-drive-7-ice", "synthgen", ["--theme", "drive", "--seed", "7", "--palette", "ice", "--size", SMALL]),
    ("synth-drive-13-miami", "synthgen", ["--theme", "drive", "--seed", "13", "--palette", "miami", "--size", SMALL]),
    ("synth-road-21-vapor", "synthgen", ["--theme", "road", "--seed", "21", "--palette", "vapor", "--size", SMALL]),
    ("synth-city-7-sunleft", "synthgen", ["--theme", "city", "--seed", "7", "--sun-x", "0.28", "--size", SMALL]),
    ("synth-drive-7-car", "synthgen", ["--theme", "drive", "--seed", "7", "--car", "--size", SMALL]),
    ("synth-city-7-fx", "synthgen", ["--theme", "city", "--seed", "7", "--fx", "all", "--size", SMALL]),
    ("synth-drive-7-car-fx", "synthgen", ["--theme", "drive", "--seed", "7", "--car", "--fx", "all", "--size", SMALL]),
    ("synth-road-13-car-fx", "synthgen", ["--theme", "road", "--seed", "13", "--car", "--fx", "all", "--size", SMALL]),
    *[(f"synth-drive-7-fx-{n}", "synthgen",
       ["--theme", "drive", "--seed", "7", "--fx", n, "--size", SMALL])
      for n in ("wet", "haze", "sky", "palms", "city", "stars", "mountain", "retro", "teal")],
    *[(f"synth-city-7-fx-h{h:05.2f}", "synthgen",
       ["--theme", "city", "--seed", "7", "--fx", "all", "--hour", str(h), *DAY, "--size", SMALL])
      for h in (0, 3, 7.5, 8.75, 9.5, 12.5, 15.5, 16.5, 17.25, 19, 22)],
    *[(f"synth-drive-7-car-fx-h{h:05.2f}", "synthgen",
       ["--theme", "drive", "--seed", "7", "--car", "--fx", "all", "--hour", str(h), *DAY, "--size", SMALL])
      for h in (3, 8.75, 12.5, 16.5, 21)],
    ("synth-ridges-2-h12-default-day", "synthgen", ["--theme", "ridges", "--seed", "2", "--hour", "12", "--size", SMALL]),
    ("synth-ridges-2-h23-default-day", "synthgen", ["--theme", "ridges", "--seed", "2", "--hour", "23", "--size", SMALL]),
    # Time of day without extras (added for the Rust port's phase 3): the moon on
    # either screen, the --daylight keyframes, dawn with a half-visible sun.
    ("synth-city-7-h22-day", "synthgen", ["--theme", "city", "--seed", "7", "--hour", "22", *DAY, "--size", SMALL]),
    ("synth-drive-13-h03", "synthgen", ["--theme", "drive", "--seed", "13", "--hour", "3", "--size", SMALL]),
    ("synth-road-21-vapor-h08.40-day", "synthgen",
     ["--theme", "road", "--seed", "21", "--palette", "vapor", "--hour", "8.4", *DAY, "--size", SMALL]),
    ("synth-city-7-sunleft-h01", "synthgen", ["--theme", "city", "--seed", "7", "--sun-x", "0.28", "--hour", "1", "--size", SMALL]),
    ("synth-city-7-odd-size", "synthgen", ["--theme", "city", "--seed", "7", "--size", "1366x768"]),
    ("synth-city-7-fx-h16.50-full", "synthgen",
     ["--theme", "city", "--seed", "7", "--fx", "all", "--hour", "16.5", *DAY, "--size", FULL]),
    ("synth-drive-7-car-fx-full", "synthgen", ["--theme", "drive", "--seed", "7", "--car", "--fx", "all", "--size", FULL]),
    ("synth-ridges-2-full", "synthgen", ["--theme", "ridges", "--seed", "2", "--size", FULL]),
    ("synth-city-7-full", "synthgen", ["--theme", "city", "--seed", "7", "--size", FULL]),
    ("synth-city-7-fx-full", "synthgen", ["--theme", "city", "--seed", "7", "--fx", "all", "--size", FULL]),

    *[(f"trip-{n}", "tripgen", ["--seed", str(n), "--size", SMALL]) for n in range(101, 113)],
    *[(f"trip-7-{st}", "tripgen", ["--seed", "7", "--style", st, "--size", SMALL])
      for st in ("liquid", "plasma", "mandala", "lava", "ripple", "tunnel")],
    *[(f"trip-7-liquid-{lk}", "tripgen", ["--seed", "7", "--style", "liquid", "--look", lk, "--mirror", "none", "--size", SMALL])
      for lk in ("bands", "tubes", "lines", "smooth")],
    ("trip-9-random-palette-xy", "tripgen", ["--seed", "9", "--palette", "random", "--mirror", "xy", "--size", SMALL]),
    ("trip-9-odd-size-x", "tripgen", ["--seed", "9", "--mirror", "x", "--size", "1367x769"]),
    ("trip-105-full", "tripgen", ["--seed", "105", "--size", FULL]),

    *[(f"neon-{n}", "neongen", ["--seed", str(n), "--size", SMALL]) for n in range(201, 207)],
    ("neon-203-ice-cubes", "neongen", ["--seed", "203", "--palette", "ice", "--shapes", "cube,ball,ring", "--objects", "10", "--echo", "1", "--size", SMALL]),
    ("neon-203-full", "neongen", ["--seed", "203", "--size", FULL]),

    ("gitscape-fixture", "gitscape", ["fixture", SMALL, "legend"]),
    ("gitscape-fixture-nolegend", "gitscape", ["fixture", SMALL, "nolegend"]),
    ("gitscape-fixture-full", "gitscape", ["fixture", FULL, "legend"]),
]

FIXTURE_TODAY = datetime.date(2026, 11, 30)
FIXTURE_SPAN = 365


def fixture_days():
    """Made-up commit history: {date: [repo name per commit]} (also written to
    gitscape-fixture.json so the Rust tests can load exactly the same input)."""
    r = random.Random(20261130)
    repos = ["alpha", "beta-service", "gamma", "delta-tools", "epsilon", "zeta", "eta-lib"]
    days = {}
    for i in range(FIXTURE_SPAN):
        day = FIXTURE_TODAY - datetime.timedelta(days=i)
        if day.weekday() >= 5 and r.random() < 0.85:
            continue
        if r.random() < 0.25:
            continue
        n = r.choice([1, 1, 2, 2, 3, 3, 4, 5, 6, 8, 11, 15, 22])
        days[day] = [r.choices(repos, weights=(30, 12, 8, 5, 3, 2, 1))[0] for _ in range(n)]
    return dict(sorted(days.items()))     # oldest first, as in gitscape-fixture.json


def load(name):
    spec = importlib.util.spec_from_file_location(name, REF / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def one(name, script, args):
    from PIL import Image
    Image.effect_noise = lambda size, sigma: Image.new("L", size, 128)      # flat grain
    out = OUT / f"{name}.png"
    mod = load(script)
    if script == "synthgen":
        real, n = mod.surface_to_pil, [0]

        def dump(surface):
            img = real(surface)
            img.save(OUT / f"{name}.{('base', 'glow')[n[0]]}.png")
            n[0] += 1
            return img
        mod.surface_to_pil = dump
    if script == "gitscape":
        _, size, legend = args
        w, h = (int(v) for v in size.split("x"))
        mod.render(w, h, fixture_days(), FIXTURE_TODAY, FIXTURE_SPAN, legend == "legend").save(out)
        return
    sys.argv = [f"{script}.py", *args, "-o", str(out)]
    mod.main()


def main():
    if sys.argv[1:2] == ["--one"]:
        name = sys.argv[2]
        return one(*next(c for c in CASES if c[0] == name))
    if sys.argv[1:2] == ["--list"]:
        for name, script, args in CASES:
            print(f"{name}: {script}.py {' '.join(args)}")
        return
    import json
    OUT.mkdir(exist_ok=True)
    (OUT / "gitscape-fixture.json").write_text(json.dumps(
        {"today": FIXTURE_TODAY.isoformat(), "span": FIXTURE_SPAN,
         "days": {d.isoformat(): v for d, v in sorted(fixture_days().items())}}, indent=1))
    lines = []
    for name, script, args in CASES:
        if "--missing" not in sys.argv or not (OUT / f"{name}.png").exists():
            subprocess.run([sys.executable, __file__, "--one", name], check=True,
                           stdout=subprocess.DEVNULL)
        lines.append(f"{name}.png\t{script}.py {' '.join(args)}")
        print(lines[-1], flush=True)
    (OUT / "MANIFEST.tsv").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
