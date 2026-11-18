#!/usr/bin/env python3
"""tripgen - random psychedelic abstract wallpapers (default 7680x2160, 2x 4K).

Every seed gives a different picture. A smooth "landscape" of numbers is
worked out at low resolution, scaled up, and coloured in repeating bands, so
its contour lines become the swirling stripes of a 60s concert poster.

    ./tripgen.py                       # one random picture
    ./tripgen.py --count 12            # twelve of them
    ./tripgen.py --style mandala --palette acid --seed 7
    ./tripgen.py --size 3840x2160      # one 4K screen

Styles:
  liquid    marbled swirls, like oil on water or a liquid light show
  plasma    soft rolling waves crossing each other
  mandala   flower-shaped rings around a centre (one per screen when mirrored)
  lava      blobs that melt into each other, like a lava lamp
  ripple    rings from several points running through each other
  tunnel    a twisting tunnel towards a vanishing point

Palettes: rainbow, acid, sunset, ocean, candy, neon, fire, or random (new
colours from the seed). Looks: bands (flat poster colours), tubes (shaded, 3D),
lines (black outlines), smooth (soft gradients).

--mirror x makes the right screen the mirror image of the left; xy also mirrors
top and bottom, which gives kaleidoscope-like figures.
"""

import argparse
import colorsys
import math
import random

from PIL import Image, ImageChops, ImageFilter, ImageMath

STYLES = ("liquid", "plasma", "mandala", "lava", "ripple", "tunnel")
LOOKS = ("bands", "tubes", "lines", "smooth")
MIRRORS = ("none", "x", "xy")
PALETTES = {
    "rainbow": ["#ff0040", "#ff8a00", "#ffe600", "#3dff00", "#00e5ff", "#2a4bff", "#b000ff"],
    "acid": ["#ff00a8", "#ffe600", "#00f0ff", "#7cff00", "#7a00ff", "#ff5a00"],
    "sunset": ["#2b0a5c", "#8a1fb0", "#ff2a8a", "#ff7a1a", "#ffd23a", "#ff4d6d"],
    "ocean": ["#06123f", "#1247c4", "#00c2c7", "#7dffb0", "#3a1fa8", "#00e0ff"],
    "candy": ["#ff7ac8", "#7ad7ff", "#9dffb8", "#fff37a", "#c79dff", "#ff9d7a"],
    "neon": ["#000000", "#ff00d4", "#000000", "#00f5ff", "#000000", "#b6ff00", "#000000", "#ff6a00"],
    "fire": ["#1a0010", "#7a0030", "#ff1e00", "#ff9a00", "#fff07a", "#ff3aa0"],
}
FIELD_HEIGHT = 540    # rows the pattern is worked out at, before scaling up


def hexc(h):
    return tuple(int(h[i:i + 2], 16) / 255 for i in (1, 3, 5))


def smoothstep(a, b, x):
    t = min(1.0, max(0.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


# ---------------------------------------------------------------------------
# Patterns: each returns f(u, v) for v from -1 (top) to 1 (bottom) and u the
# same scale sideways, plus how strongly the colours should repeat.
# ---------------------------------------------------------------------------

def liquid(rng, centres):
    k = rng.uniform(1.0, 1.9)
    steps = [(rng.uniform(0.45, 0.85) / (i ** 0.7), k * i * rng.uniform(0.8, 1.25),
              rng.uniform(0, 6.28), rng.uniform(0, 6.28)) for i in range(1, rng.randint(4, 6))]
    a, b = rng.uniform(0.7, 1.4), rng.uniform(0.7, 1.4)

    def f(u, v):
        for amp, freq, p, q in steps:
            u, v = u + amp * math.sin(freq * v + p), v + amp * math.cos(freq * u + q)
        return 0.5 * (math.sin(a * u) + math.sin(b * v))
    return f, rng.uniform(1.6, 3.2)


def plasma(rng, centres):
    waves = []
    for _ in range(rng.randint(4, 6)):
        ang, freq = rng.uniform(0, math.pi), rng.uniform(0.8, 3.2)
        waves.append((freq * math.cos(ang), freq * math.sin(ang), rng.uniform(0, 6.28),
                      rng.uniform(0.5, 1.0)))
    cx, cy = rng.choice(centres)
    rf, rp = rng.uniform(2.0, 5.0), rng.uniform(0, 6.28)
    bend = rng.uniform(0.2, 0.6)

    def f(u, v):
        u2 = u + bend * math.sin(1.7 * v + rp)
        v2 = v + bend * math.sin(1.3 * u - rp)
        s = sum(a * math.sin(fx * u2 + fy * v2 + p) for fx, fy, p, a in waves)
        return 0.3 * (s + math.sin(rf * math.hypot(u - cx, v - cy) + rp))
    return f, rng.uniform(1.4, 2.8)


def mandala(rng, centres):
    cx, cy = rng.choice(centres)
    petals = [(rng.choice((3, 4, 5, 6, 8, 10, 12)), rng.uniform(0.10, 0.34), rng.uniform(0, 6.28),
               rng.uniform(-2.5, 2.5)) for _ in range(rng.randint(2, 3))]
    ring_f, ring_a = rng.uniform(3.0, 8.0), rng.uniform(0.0, 0.25)
    soft = 0.012

    def f(u, v):
        dx, dy = u - cx, v - cy
        lr = 0.5 * math.log(dx * dx + dy * dy + soft)
        th = math.atan2(dy, dx)
        return (lr + sum(a * math.sin(n * th + twist * lr + p) for n, a, p, twist in petals)
                + ring_a * math.sin(ring_f * lr))
    return f, rng.uniform(1.6, 3.0)


def lava(rng, centres):
    blobs = [(rng.uniform(-3.6, 3.6), rng.uniform(-1.0, 1.0), rng.uniform(0.6, 1.5))
             for _ in range(rng.randint(7, 10))]
    sharp = rng.uniform(1.6, 2.6)
    bend, p, q = rng.uniform(0.15, 0.4), rng.uniform(0, 6.28), rng.uniform(0, 6.28)

    def f(u, v):
        u, v = u + bend * math.sin(2.1 * v + p), v + bend * math.sin(1.6 * u + q)
        s = sum(math.exp(-sharp * math.hypot(u - bx, v - by) / size) for bx, by, size in blobs)
        return -math.log(s + 1e-9) / sharp
    return f, rng.uniform(2.2, 4.0)


def ripple(rng, centres):
    points = [(rng.uniform(-3.6, 3.6), rng.uniform(-1.3, 1.3), rng.uniform(2.5, 7.0),
               rng.uniform(0, 6.28)) for _ in range(rng.randint(3, 5))]
    if rng.random() < 0.6:
        points[0] = (*rng.choice(centres), points[0][2], points[0][3])

    def f(u, v):
        return sum(math.sin(freq * math.hypot(u - px, v - py) + p)
                   for px, py, freq, p in points) / len(points)
    return f, rng.uniform(1.5, 2.6)


def tunnel(rng, centres):
    cx, cy = rng.choice(centres)
    sides = rng.choice((0, 0, 3, 4, 6, 8))          # 0 = a round tunnel
    twist, arms = rng.uniform(-1.6, 1.6), rng.choice((2, 3, 4, 5, 6))
    wob, wf, wp = rng.uniform(0.05, 0.22), rng.uniform(1.5, 4.0), rng.uniform(0, 6.28)
    soft = 0.006

    def f(u, v):
        dx, dy = u - cx, v - cy
        r = math.sqrt(dx * dx + dy * dy + soft)
        th = math.atan2(dy, dx)
        if sides:           # straight walls: distance to a polygon instead of a circle
            seg = math.pi / sides
            r *= math.cos(((th + wp) % (2 * seg)) - seg) / math.cos(seg)
        depth = 1.0 / (r + 0.12)
        return 0.45 * depth + wob * math.sin(arms * th + twist * depth + wp) \
            + 0.08 * math.sin(wf * depth + wp)
    return f, rng.uniform(1.6, 2.8)


PATTERNS = dict(liquid=liquid, plasma=plasma, mandala=mandala, lava=lava, ripple=ripple,
                tunnel=tunnel)


# ---------------------------------------------------------------------------
# Colours
# ---------------------------------------------------------------------------

def random_palette(rng):
    """A fresh set of strong colours: hues stepping around the colour wheel."""
    n = rng.randint(4, 7)
    hue, step = rng.random(), rng.choice((0.11, 0.17, 0.23, 0.31, 0.38))
    cols = []
    for i in range(n):
        dark = rng.random() < 0.2
        cols.append(colorsys.hsv_to_rgb((hue + i * step + rng.uniform(-0.03, 0.03)) % 1,
                                        rng.uniform(0.75, 1.0), 0.18 if dark else rng.uniform(0.85, 1.0)))
    return cols


def colour_tables(cols, look, rng):
    """Three 256-entry tables (red, green, blue) for one trip around the palette."""
    n = len(cols)
    edge = 0.10                       # part of each band used to blend into the next
    shade_from = rng.choice((0.25, 0.4, 0.55))
    tables = ([], [], [])
    for i in range(256):
        p = i / 256 * n
        k, fr = int(p) % n, p % 1
        a, b = cols[k], cols[(k + 1) % n]
        if look == "smooth":
            t, bright = smoothstep(0, 1, fr), 1.0
        else:
            t = smoothstep(1 - edge, 1, fr)
            bright = 1.0
            if look == "tubes":       # each band lit like a round tube
                bright = shade_from + (1 - shade_from) * math.sin(math.pi * fr) ** 0.8
            elif look == "lines":     # a black line where two bands meet
                bright = smoothstep(0.0, 0.07, fr) * smoothstep(1.0, 0.93, fr)
        for ch in range(3):
            tables[ch].append(round(255 * bright * (a[ch] + (b[ch] - a[ch]) * t)))
    return tables


# ---------------------------------------------------------------------------
# Rendering
# ---------------------------------------------------------------------------

def render(width, height, seed, style, palette, look, mirror):
    rng = random.Random(seed)
    # Choices are drawn in a fixed order, so a seed with one option set by hand
    # still gives the same picture for everything else.
    r_style, r_pal, r_look = rng.choice(STYLES), rng.choice([*PALETTES, "random", "random"]), \
        rng.choices(LOOKS, weights=(4, 4, 3, 2))[0]
    r_mirror = rng.choices(MIRRORS, weights=(3, 5, 2))[0]
    style = r_style if style == "random" else style
    palette = r_pal if palette == "auto" else palette
    look = r_look if look == "random" else look
    mirror = r_mirror if mirror == "random" else mirror

    aspect = width / height
    # The part that is actually worked out; mirroring fills in the rest
    pw = width // 2 if mirror in ("x", "xy") else width
    ph = height // 2 if mirror == "xy" else height
    # Centres worth using: the middle of this part (so: of each screen, when mirrored)
    u0, u1 = -aspect, (0.0 if mirror in ("x", "xy") else aspect)
    v0, v1 = -1.0, (0.0 if mirror == "xy" else 1.0)
    centres = [((u0 + u1) / 2, (v0 + v1) / 2)]
    if mirror == "none":
        centres += [(-aspect / 2, 0.0), (aspect / 2, 0.0)]
    if mirror == "xy":
        centres += [(0.0, 0.0), (-aspect / 2, 0.0)]

    f, repeat = PATTERNS[style](random.Random(rng.random()), centres)
    cols = random_palette(random.Random(rng.random())) if palette == "random" \
        else [hexc(c) for c in PALETTES[palette]]
    prng = random.Random(rng.random())
    if palette != "random" and palette != "neon" and prng.random() < 0.5:
        prng.shuffle(cols)
    tables = colour_tables(cols, look, prng)
    repeat *= prng.uniform(0.8, 1.25) * (0.75 if look == "smooth" else 1.0)

    # 1. The pattern, small
    fh = max(24, min(ph, round(FIELD_HEIGHT * ph / height)))
    fw = max(24, round(fh * pw / ph))
    du, dv = (u1 - u0) / fw, (v1 - v0) / fh
    values = [f(u0 + (i + 0.5) * du, v0 + (j + 0.5) * dv) for j in range(fh) for i in range(fw)]
    lo, hi = min(values), max(values)
    span = (hi - lo) or 1.0
    field = Image.new("F", (fw, fh))
    field.putdata([(x - lo) / span for x in values])

    # 2. Scaled up, then turned into a position in the colour cycle (0-255, repeating)
    field = field.resize((pw, ph), Image.BICUBIC)
    cycles = repeat * (2.2 if style in ("mandala", "tunnel", "lava") else 1.0)
    phase = prng.random()
    where = ImageMath.lambda_eval(lambda a: (a["f"] * cycles + phase + 8) % 1 * 255.999, f=field)
    index = ImageMath.lambda_eval(lambda a: a["convert"](a["int"](a["x"]), "L"), x=where)
    part = ImageMath.lambda_eval(lambda a: a["x"] - a["float"](a["i"]), x=where, i=index)
    del field, where

    # 3. Colour: blend between neighbouring table entries, so wide bands shade
    #    smoothly instead of in 256 visible steps
    def channel(table):
        c0, c1 = index.point(table), index.point(table[1:] + table[:1])
        return ImageMath.lambda_eval(
            lambda a: a["convert"](a["c0"] + (a["c1"] - a["c0"]) * a["t"] + 0.5, "L"),
            c0=c0, c1=c1, t=part)
    img = Image.merge("RGB", [channel(t) for t in tables])
    if look != "smooth":      # take the stair-steps off the band edges
        img = img.filter(ImageFilter.GaussianBlur(0.6 * height / 2160))

    # 4. Mirror
    if mirror in ("x", "xy"):
        full = Image.new("RGB", (pw * 2, ph))
        full.paste(img, (0, 0))
        full.paste(img.transpose(Image.FLIP_LEFT_RIGHT), (pw, 0))
        img = full
    if mirror == "xy":
        full = Image.new("RGB", (img.width, ph * 2))
        full.paste(img, (0, 0))
        full.paste(img.transpose(Image.FLIP_TOP_BOTTOM), (0, ph))
        img = full
    if img.size != (width, height):       # odd sizes: mirrored halves are a pixel short
        img = img.resize((width, height), Image.BICUBIC)

    # 5. Glow and a little grain
    small = img.resize((width // 8, height // 8), Image.BILINEAR)
    glow = small.filter(ImageFilter.GaussianBlur(6 * height / 2160)).resize((width, height), Image.BICUBIC)
    img = ImageChops.screen(img, glow.point(lambda v: int(v * 0.22)))
    noise = Image.effect_noise((width, height), 8).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), 0.3)
    return img, f"{style}, {palette}, {look}, mirror {mirror}"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("--size", default="7680x2160", help="WxH (default 7680x2160)")
    ap.add_argument("--seed", type=int, default=None, help="random seed (default: random)")
    ap.add_argument("--count", type=int, default=1, help="how many pictures (seeds count up)")
    ap.add_argument("--style", default="random", choices=(*STYLES, "random"))
    ap.add_argument("--palette", default="auto", choices=(*PALETTES, "random", "auto"),
                    help="random = new colours from the seed; auto (default) = the seed picks")
    ap.add_argument("--look", default="random", choices=(*LOOKS, "random"))
    ap.add_argument("--mirror", default="random", choices=(*MIRRORS, "random"))
    ap.add_argument("-o", "--output",
                    help="output file (default trip-<seed>.png; with --count, {seed} in the "
                         "name is replaced)")
    args = ap.parse_args()

    width, height = (int(v) for v in args.size.lower().split("x"))
    first = args.seed if args.seed is not None else random.randrange(1_000_000)
    for seed in range(first, first + max(1, args.count)):
        img, what = render(width, height, seed, args.style, args.palette, args.look, args.mirror)
        out = args.output or "trip-{seed}.png"
        if args.count > 1 and "{seed}" not in out:
            stem, dot, ext = out.rpartition(".")
            out = f"{stem}-{{seed}}{dot}{ext}" if dot else f"{out}-{{seed}}"
        out = out.replace("{seed}", str(seed))
        if out.lower().endswith((".jpg", ".jpeg")):
            img.save(out, quality=92, subsampling=0)
        else:
            img.save(out)
        print(f"{out} ({width}x{height}, seed {seed}: {what})")


if __name__ == "__main__":
    main()
