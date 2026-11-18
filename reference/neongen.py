#!/usr/bin/env python3
"""neongen - floating neon wireframe shapes over a shiny floor (default 7680x2160).

Every seed gives a different scene: basic 3D shapes (cubes, pyramids, balls,
rings, crystals ...) hang in the air as glowing wireframes of dark glass, and
mirror in a glossy floor that runs to the horizon.

    ./neongen.py                        # one random scene
    ./neongen.py --count 12             # twelve of them
    ./neongen.py --seed 7 --palette acid --objects 30
    ./neongen.py --shapes cube,ball,ring
    ./neongen.py --size 3840x2160       # one 4K screen

Shapes: tetra, cube, octa, dodeca, icosa, pyramid, prism, crystal, cone,
cylinder, ball, ring.
Palettes: neon, acid, sunset, ice, candy, rainbow (default: the seed picks).

Some shapes get "echoes": larger, fainter copies around them, as if they are
vibrating. --echo 0 switches that off, --echo 1 gives every shape one.
"""

import argparse
import itertools
import math
import random

import cairo
from PIL import Image, ImageChops, ImageFilter

PALETTES = {
    "neon": ["#ff2bd6", "#00f0ff", "#9d4dff", "#ffe14a", "#39ff88", "#ff6a2b"],
    "acid": ["#b6ff00", "#ff00a8", "#00f0ff", "#ffe600", "#7a00ff", "#ff5a00"],
    "sunset": ["#ff3d7f", "#ff8a3d", "#ffd23a", "#c23dff", "#ff5ad1", "#7a3dff"],
    "ice": ["#00e5ff", "#5a8bff", "#b4f5ff", "#8a5aff", "#2bffd0", "#ffffff"],
    "candy": ["#ff7ac8", "#7ad7ff", "#9dffb8", "#fff37a", "#c79dff", "#ff9d7a"],
    "rainbow": ["#ff0040", "#ff8a00", "#ffe600", "#3dff00", "#00e5ff", "#2a4bff", "#b000ff"],
}
# Sky: top, middle, horizon; then the colour of the glow along the horizon
SKIES = {
    "neon": ("#020108", "#0b0326", "#2a0a55", "#ff2bd6"),
    "acid": ("#010204", "#04101c", "#0c2c3a", "#00f0ff"),
    "sunset": ("#05010c", "#1c0530", "#5a1050", "#ff7a3d"),
    "ice": ("#00030a", "#031030", "#0a2a66", "#5ad1ff"),
    "candy": ("#04020c", "#150a30", "#3a1f66", "#ff7ac8"),
    "rainbow": ("#020108", "#0a0424", "#24104e", "#9d4dff"),
}
PHI = (1 + 5 ** 0.5) / 2
EYE = 1.0            # camera height above the floor
HORIZON = 0.46       # horizon, as a fraction of the picture height
FOCAL = 1.7          # focal length in picture heights (smaller = wider view)


def hexc(h):
    return tuple(int(h[i:i + 2], 16) / 255 for i in (1, 3, 5))


def lerp_col(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    n = math.sqrt(dot(a, a)) or 1.0
    return (a[0] / n, a[1] / n, a[2] / n)


# ---------------------------------------------------------------------------
# Shapes: (corner points, faces as lists of corner numbers, outward normals).
# All fit in a ball of radius 1 around the origin.
# ---------------------------------------------------------------------------

def normalise(verts):
    r = max(math.sqrt(dot(v, v)) for v in verts)
    return [(x / r, y / r, z / r) for x, y, z in verts]


def hull(verts):
    """Faces of a convex shape from its corners alone."""
    verts = normalise(verts)
    n = len(verts)
    centre = tuple(sum(v[i] for v in verts) / n for i in range(3))
    faces, normals, seen = [], [], set()
    for a, b, c in itertools.combinations(range(n), 3):
        nrm = cross(sub(verts[b], verts[a]), sub(verts[c], verts[a]))
        if dot(nrm, nrm) < 1e-12:
            continue
        nrm = unit(nrm)
        side = [dot(nrm, sub(v, verts[a])) for v in verts]
        if max(side) > 1e-6 and min(side) < -1e-6:
            continue                    # corners on both sides: not an outer face
        if dot(nrm, sub(verts[a], centre)) < 0:
            nrm = (-nrm[0], -nrm[1], -nrm[2])
        on = frozenset(i for i, s in enumerate(side) if abs(s) < 1e-6)
        if on in seen:
            continue
        seen.add(on)
        # Put the corners of the face in order, going round its middle
        mid = tuple(sum(verts[i][k] for i in on) / len(on) for k in range(3))
        ax = unit(sub(verts[a], mid))
        ay = cross(nrm, ax)
        faces.append(sorted(on, key=lambda i: math.atan2(dot(sub(verts[i], mid), ay),
                                                         dot(sub(verts[i], mid), ax))))
        normals.append(nrm)
    return verts, faces, normals


def ngon(n, y, r=1.0, turn=0.0):
    return [(r * math.cos(2 * math.pi * (k + turn) / n), y, r * math.sin(2 * math.pi * (k + turn) / n))
            for k in range(n)]


def cyclic(points):
    """(x, y, z) plus the same with the axes rotated: (y, z, x) and (z, x, y)."""
    return [p[k:] + p[:k] for p in points for k in range(3)]


def signs(*vals):
    return [tuple(s * v for s, v in zip(sg, vals))
            for sg in itertools.product((1, -1), repeat=3)]


def ball(rng):
    lon, lat = 16, 9
    verts = [(0.0, 1.0, 0.0)]
    for j in range(1, lat):
        a = math.pi * j / lat
        verts += ngon(lon, math.cos(a), math.sin(a))
    verts.append((0.0, -1.0, 0.0))
    ring = lambda j, k: 1 + (j - 1) * lon + k % lon
    faces = [[0, ring(1, k + 1), ring(1, k)] for k in range(lon)]
    for j in range(1, lat - 1):
        faces += [[ring(j, k), ring(j, k + 1), ring(j + 1, k + 1), ring(j + 1, k)] for k in range(lon)]
    faces += [[len(verts) - 1, ring(lat - 1, k), ring(lat - 1, k + 1)] for k in range(lon)]
    normals = [unit(tuple(sum(verts[i][k] for i in f) for k in range(3))) for f in faces]
    return verts, faces, normals


def ring(rng):
    big, small = 18, 9
    R, r = 0.72, rng.uniform(0.16, 0.28)
    verts, faces, normals = [], [], []
    for i in range(big):
        a = 2 * math.pi * i / big
        for j in range(small):
            b = 2 * math.pi * j / small
            verts.append(((R + r * math.cos(b)) * math.cos(a), r * math.sin(b),
                          (R + r * math.cos(b)) * math.sin(a)))
    at = lambda i, j: (i % big) * small + j % small
    for i in range(big):
        a = 2 * math.pi * (i + 0.5) / big
        for j in range(small):
            b = 2 * math.pi * (j + 0.5) / small
            faces.append([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)])
            normals.append((math.cos(b) * math.cos(a), math.sin(b), math.cos(b) * math.sin(a)))
    return verts, faces, normals


SHAPES = {
    "tetra": lambda rng: hull([(1, 1, 1), (1, -1, -1), (-1, 1, -1), (-1, -1, 1)]),
    "cube": lambda rng: hull(signs(1, 1, 1)),
    "octa": lambda rng: hull(cyclic([(1, 0, 0), (-1, 0, 0)])),
    "icosa": lambda rng: hull(cyclic([(0, a, b) for a in (1, -1) for b in (PHI, -PHI)])),
    "dodeca": lambda rng: hull(signs(1, 1, 1) + cyclic([(0, a / PHI, b) for a in (1, -1)
                                                      for b in (PHI, -PHI)])),
    "pyramid": lambda rng: hull([*ngon(rng.choice((3, 4, 4, 5, 6)), -0.6), (0, 1.0, 0)]),
    "prism": lambda rng: (lambda n: hull(ngon(n, -0.8) + ngon(n, 0.8)))(rng.choice((3, 5, 6, 8))),
    "crystal": lambda rng: (lambda n: hull([*ngon(n, 0.15, 0.55), (0, 1.0, 0), (0, -1.0, 0)]))(
        rng.choice((4, 5, 6, 8))),
    "cone": lambda rng: hull([*ngon(16, -0.7), (0, 1.0, 0)]),
    "cylinder": lambda rng: hull(ngon(16, -0.9, 0.7) + ngon(16, 0.9, 0.7)),
    "ball": ball,
    "ring": ring,
}


def rotation(rng):
    """A random rotation, as a function on points."""
    a, b, c = (rng.uniform(0, 2 * math.pi) for _ in range(3))
    ca, sa, cb, sb, cc, sc = math.cos(a), math.sin(a), math.cos(b), math.sin(b), math.cos(c), math.sin(c)

    def turn(p):
        x, y, z = p
        y, z = y * ca - z * sa, y * sa + z * ca
        x, z = x * cb + z * sb, -x * sb + z * cb
        x, y = x * cc - y * sc, x * sc + y * cc
        return (x, y, z)
    return turn


# ---------------------------------------------------------------------------
# Drawing
# ---------------------------------------------------------------------------

class Layer:
    """A see-through cairo picture, later stacked with the others."""

    def __init__(self, w, h):
        self.surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
        self.ctx = cairo.Context(self.surface)
        self.ctx.set_line_join(cairo.LINE_JOIN_ROUND)
        self.ctx.set_line_cap(cairo.LINE_CAP_ROUND)

    def image(self):
        self.surface.flush()
        s = self.surface
        return Image.frombuffer("RGBA", (s.get_width(), s.get_height()), bytes(s.get_data()), "raw",
                                "BGRa", s.get_stride(), 1)


def draw_shape(layer, glow, project, eye, mesh, colours, line, strength=1.0, fill=True):
    """One shape as dark glass with neon edges: far faces first, and the faces
    turned away from the camera only as dim lines seen through the glass."""
    verts, faces, normals, heights = mesh
    a, b = colours
    order = sorted(range(len(faces)), key=lambda f: -sum(
        dot(sub(verts[i], eye), sub(verts[i], eye)) for i in faces[f]) / len(faces[f]))
    light = unit((-0.4, 0.8, -0.45))
    for f in order:
        pts = [project(verts[i]) for i in faces[f]]
        mid = tuple(sum(verts[i][k] for i in faces[f]) / len(faces[f]) for k in range(3))
        front = dot(normals[f], sub(mid, eye)) < 0
        tone = sum(heights[i] for i in faces[f]) / len(faces[f])
        col = lerp_col(a, b, tone)
        for ctx, is_glow in ((layer.ctx, False), (glow.ctx, True)):
            ctx.new_path()
            ctx.move_to(*pts[0])
            for p in pts[1:]:
                ctx.line_to(*p)
            ctx.close_path()
            if front and fill:
                if is_glow:
                    ctx.set_source_rgba(0, 0, 0, 0.55)       # glass dims the glow behind it
                else:
                    shade = 0.05 + 0.16 * max(0.0, dot(normals[f], light))
                    ctx.set_source_rgba(*(c * shade for c in col), 0.72)
                ctx.fill_preserve()
            alpha = (1.0 if front else 0.30) * strength
            ctx.set_source_rgba(*col, alpha * (0.85 if is_glow else 1.0))
            ctx.set_line_width(line * (2.6 if is_glow else 1.0) * (1.0 if front else 0.7))
            ctx.stroke()


def render(width, height, seed, palette, count, shapes, echo):
    rng = random.Random(seed)
    r_palette = rng.choice(list(PALETTES))
    palette = palette or r_palette
    cols = [hexc(c) for c in PALETTES[palette]]
    sky_top, sky_mid, sky_low, glow_col = (hexc(c) for c in SKIES[palette])
    s = height / 2160
    hz, F = HORIZON * height, FOCAL * height
    eye = (0.0, EYE, 0.0)

    def project(p):
        return (width / 2 + p[0] * F / p[2], hz - (p[1] - EYE) * F / p[2])

    def mirrored(p):
        return (p[0], -p[1], p[2])

    # --- Sky and floor ------------------------------------------------------
    base = cairo.ImageSurface(cairo.FORMAT_RGB24, width, height)
    b = cairo.Context(base)
    grad = cairo.LinearGradient(0, 0, 0, hz)
    for stop, col in ((0, sky_top), (0.6, sky_mid), (1, sky_low)):
        grad.add_color_stop_rgb(stop, *col)
    b.set_source(grad)
    b.rectangle(0, 0, width, hz)
    b.fill()
    srng = random.Random(rng.random())
    for _ in range(int(1400 * width / 7680)):       # stars, thinning out towards the horizon
        x, y = srng.uniform(0, width), hz * srng.random() ** 1.6
        b.set_source_rgba(1, 1, 1, srng.uniform(0.15, 0.8) * (1 - y / hz) ** 0.5)
        b.arc(x, y, srng.uniform(0.6, 1.7) * s, 0, 2 * math.pi)
        b.fill()
    for _ in range(4):                               # soft clouds of colour
        x, y, r = srng.uniform(0, width), srng.uniform(0.05, 0.8) * hz, srng.uniform(0.5, 1.1) * height
        col = srng.choice(cols)
        neb = cairo.RadialGradient(x, y, 0, x, y, r)
        neb.add_color_stop_rgba(0, *col, 0.16)
        neb.add_color_stop_rgba(1, *col, 0.0)
        b.set_source(neb)
        b.rectangle(0, 0, width, hz)
        b.fill()
    # The floor: dark, picking up the sky's colour near the horizon
    grad = cairo.LinearGradient(0, hz, 0, height)
    grad.add_color_stop_rgb(0, *lerp_col(sky_low, glow_col, 0.25))
    grad.add_color_stop_rgb(0.12, *lerp_col(sky_mid, sky_low, 0.5))
    grad.add_color_stop_rgb(1, *lerp_col(sky_top, (0, 0, 0), 0.3))
    b.set_source(grad)
    b.rectangle(0, hz, width, height - hz)
    b.fill()
    # Glow along the horizon, above and (mirrored) below
    # (its colour runs through the palette from left to right)
    across = cairo.LinearGradient(0, 0, width, 0)
    band = [glow_col, *srng.sample(cols, 3), glow_col]
    for i, col in enumerate(band):
        across.add_color_stop_rgb(i / (len(band) - 1), *col)
    for y0, y1 in ((hz - 0.16 * height, hz), (hz + 0.12 * height, hz)):
        grad = cairo.LinearGradient(0, y0, 0, y1)
        grad.add_color_stop_rgba(0, 0, 0, 0, 0.0)
        grad.add_color_stop_rgba(0.6, 0, 0, 0, 0.12)
        grad.add_color_stop_rgba(1, 0, 0, 0, 0.55 if y0 < hz else 0.42)
        b.save()
        b.rectangle(0, min(y0, y1), width, abs(y1 - y0))
        b.clip()
        b.set_source(across)
        b.mask(grad)
        b.restore()

    objects, glow = Layer(width, height), Layer(width, height)
    refl, refl_glow = Layer(width, height), Layer(width, height)
    glow.ctx.set_source_rgb(0, 0, 0)
    glow.ctx.paint()

    # Tiles: thin lines on the floor, so you can see it is a floor
    grid_col = lerp_col(glow_col, cols[1 % len(cols)], 0.5)
    z_near, z_far, half = EYE * F / (height - hz) * 0.9, 90.0, 110.0
    for ctx, k in ((b, 1.0), (glow.ctx, 0.5)):
        ctx.set_line_width(1.4 * s * (1 if ctx is b else 2.5))
        z = math.ceil(z_near / 2) * 2
        while z < z_far:
            y = hz + EYE * F / z
            ctx.set_source_rgba(*grid_col, 0.55 * k * min(1.0, 12 / z))
            ctx.move_to(0, y)
            ctx.line_to(width, y)
            ctx.stroke()
            z += 2
        x = -half
        while x <= half:
            grad = cairo.LinearGradient(0, hz, 0, height)
            grad.add_color_stop_rgba(0, *grid_col, 0.0)
            grad.add_color_stop_rgba(0.25, *grid_col, 0.22 * k)
            grad.add_color_stop_rgba(1, *grid_col, 0.55 * k)
            ctx.set_source(grad)
            ctx.move_to(*project((x, 0, z_far)))
            ctx.line_to(*project((x, 0, z_near)))
            ctx.stroke()
            x += 2

    # --- Where the shapes hang ---------------------------------------------
    names = shapes or list(SHAPES)
    placed = []
    prng = random.Random(rng.random())
    for n in range(count):
        for _ in range(300):
            hero = n < 2                         # one large shape in front on each screen
            z = prng.uniform(6.0, 8.0) if hero else 7 + 36 * prng.random() ** 1.5
            r = prng.uniform(1.1, 1.5) if hero else prng.uniform(0.6, 1.5) * (1 + z / 45)
            reach = (width / 2) * z / F
            x = prng.uniform(0.25, 0.8) * reach * (1 if n == 0 else -1) if hero \
                else prng.uniform(-0.97, 0.97) * reach
            top = EYE + hz * z / F - r * 1.05
            low = r + 0.35
            if top <= low:
                continue
            # Most hang low, so their mirror image is in view; some drift high up
            y = prng.uniform(low, min(top, low + (6.0 if prng.random() < 0.3 else 2.2)))
            cx, cy = project((x, y, z))
            R = r * F / z
            if abs(cx - width / 2) < R * 1.05:   # keep clear of the seam between the screens
                continue
            if any(math.hypot(cx - ox, cy - oy) < 0.9 * (R + oR) for ox, oy, oR in
                   ((p["cx"], p["cy"], p["R"]) for p in placed)):
                continue
            placed.append(dict(x=x, y=y, z=z, r=r, cx=cx, cy=cy, R=R, name=prng.choice(names),
                               seed=prng.random()))
            break

    # --- Draw them, far ones first ------------------------------------------
    for p in sorted(placed, key=lambda p: -p["z"]):
        org = random.Random(p["seed"])
        verts, faces, normals = SHAPES[p["name"]](org)
        turn = rotation(org)
        ca, cb = org.sample(cols, 2)
        ys = [v[1] for v in verts]
        heights = [(y - min(ys)) / ((max(ys) - min(ys)) or 1) for y in ys]   # colour runs up the shape
        centre = (p["x"], p["y"], p["z"])

        def world(scale, flip=False, verts=verts, centre=centre, turn=turn, r=p["r"]):
            pts = [tuple(centre[k] + r * scale * q[k] for k in range(3)) for q in map(turn, verts)]
            return [mirrored(q) for q in pts] if flip else pts
        nrm = [turn(n) for n in normals]
        line = min(6.0, max(1.8, 4.2 * (8 / p["z"]) ** 0.5)) * s
        echoes = org.random() < echo
        for flip, layer, glayer in ((True, refl, refl_glow), (False, objects, glow)):
            nn = [mirrored(n) for n in nrm] if flip else nrm
            if echoes:                           # larger, fainter copies: as if it vibrates
                for scale, strength in ((1.62, 0.13), (1.38, 0.24), (1.17, 0.42)):
                    draw_shape(layer, glayer, project, eye, (world(scale, flip), faces, nn, heights),
                               (ca, cb), line * 0.75, strength, fill=False)
            draw_shape(layer, glayer, project, eye, (world(1.0, flip), faces, nn, heights),
                       (ca, cb), line)
        # Its light on the floor underneath
        fx, fy = project((p["x"], 0, p["z"]))
        rx = 1.5 * p["R"]
        ry = max(2 * s, rx * EYE / p["z"] * 1.4)
        pool = cairo.RadialGradient(0, 0, 0, 0, 0, 1)
        pool.set_matrix(cairo.Matrix(xx=1 / rx, yy=1 / ry, x0=-fx / rx, y0=-fy / ry))
        col = lerp_col(ca, cb, 0.5)
        pool.add_color_stop_rgba(0, *col, 0.20 * min(1.0, 2.5 / (p["y"] - p["r"] + 1)))
        pool.add_color_stop_rgba(1, *col, 0.0)
        b.set_source(pool)
        b.rectangle(fx - rx, fy - ry, 2 * rx, 2 * ry)
        b.fill()

    # --- Put the layers together --------------------------------------------
    base.flush()
    img = Image.frombuffer("RGB", (width, height), bytes(base.get_data()), "raw", "BGRX",
                           base.get_stride(), 1).convert("RGBA")
    # Mirror images in the floor: a little soft, strongest near the horizon
    fade = Image.new("L", (1, height), 0)
    fade.putdata([0 if y < hz else round(255 * (0.85 - 0.40 * (y - hz) / (height - hz)))
                  for y in range(height)])
    fade = fade.resize((width, height), Image.NEAREST)
    mirror = refl.image().filter(ImageFilter.GaussianBlur(1.6 * s))
    mirror.putalpha(ImageChops.multiply(mirror.getchannel("A"), fade))
    img = Image.alpha_composite(img, mirror)
    img = Image.alpha_composite(img, objects.image()).convert("RGB")

    # Bloom: the glow layer (and a dimmer one for the mirror images), blurred
    mglow = Image.new("RGB", (width, height))
    mglow.paste(refl_glow.image(), (0, 0), ImageChops.multiply(refl_glow.image().getchannel("A"), fade))
    glow_img = ImageChops.screen(glow.image().convert("RGB"), mglow.point(lambda v: int(v * 0.7)))
    small = glow_img.resize((width // 4, height // 4), Image.BILINEAR)
    wide = small.filter(ImageFilter.GaussianBlur(16 * s)).resize((width, height), Image.BICUBIC)
    tight = small.filter(ImageFilter.GaussianBlur(3.5 * s)).resize((width, height), Image.BICUBIC)
    img = ImageChops.screen(img, ImageChops.screen(wide, tight))

    noise = Image.effect_noise((width, height), 10).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), 0.3)
    return img, f"{palette}, {len(placed)} shapes"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("--size", default="7680x2160", help="WxH (default 7680x2160)")
    ap.add_argument("--seed", type=int, default=None, help="random seed (default: random)")
    ap.add_argument("--count", type=int, default=1, help="how many pictures (seeds count up)")
    ap.add_argument("--palette", choices=tuple(PALETTES), help="colours (default: the seed picks)")
    ap.add_argument("--objects", type=int, default=22, help="how many shapes to try to fit (default 22)")
    ap.add_argument("--shapes", metavar="LIST",
                    help=f"only these shapes, comma-separated: {', '.join(SHAPES)}")
    ap.add_argument("--echo", type=float, default=0.3,
                    help="share of the shapes that get echoes, 0-1 (default 0.3)")
    ap.add_argument("-o", "--output",
                    help="output file (default neon-<seed>.png; with --count, {seed} in the "
                         "name is replaced)")
    args = ap.parse_args()

    shapes = [n.strip() for n in args.shapes.split(",") if n.strip()] if args.shapes else None
    unknown = [n for n in shapes or [] if n not in SHAPES]
    if unknown:
        raise SystemExit(f"--shapes: unknown {', '.join(unknown)}; choose from {', '.join(SHAPES)}")
    width, height = (int(v) for v in args.size.lower().split("x"))
    first = args.seed if args.seed is not None else random.randrange(1_000_000)
    for seed in range(first, first + max(1, args.count)):
        img, what = render(width, height, seed, args.palette, args.objects, shapes, args.echo)
        out = args.output or "neon-{seed}.png"
        if args.count > 1 and "{seed}" not in out:
            stem, dot_, ext = out.rpartition(".")
            out = f"{stem}-{{seed}}{dot_}{ext}" if dot_ else f"{out}-{{seed}}"
        out = out.replace("{seed}", str(seed))
        if out.lower().endswith((".jpg", ".jpeg")):
            img.save(out, quality=92, subsampling=0)
        else:
            img.save(out)
        print(f"{out} ({width}x{height}, seed {seed}: {what})")


if __name__ == "__main__":
    main()
