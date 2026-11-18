#!/usr/bin/env python3
"""synthgen - generate a synthwave wallpaper at native resolution.

Every theme shares a dark gradient sky with stars, a striped retro sun with a
glow, and neon colours. Everything is vector-drawn with cairo, so it renders
crisp at any size; Pillow adds the bloom and a little film grain.

Themes:
  ridges  layered neon wireframe ridges (abstract; the default)
  road    rolling wireframe dunes, smooth hills and a winding road into the sun
  city    neon skyline with lit windows over rippling water
  drive   city skyline over the dunes and the winding road
  all     render every theme with the same seed

Default size is 7680x2160 (2x 4K side by side). The sun sits off-centre so the
bezel between the two screens doesn't cut it in half.

    ./synthgen.py                          # ridges, random seed
    ./synthgen.py --theme road --seed 7
    ./synthgen.py --theme all --seed 2     # one file per theme
    ./synthgen.py --sun-x 0.28             # sun on the left screen instead
    ./synthgen.py --palette ember          # synthwave, miami, vapor, ember, ice
    ./synthgen.py --size 5120x1440 -o out.png
"""

import argparse
import math
import random

import cairo
from PIL import Image, ImageChops, ImageFilter

THEMES = ("ridges", "road", "city", "drive")


# Palette (r, g, b in 0..1)
def hexc(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))

SKY = [(0.00, hexc("#05010c")), (0.35, hexc("#120326")),
       (0.55, hexc("#2a0845")), (0.62, hexc("#3d0b52"))]
GROUND = hexc("#07010f")
SUN_TOP, SUN_MID, SUN_BOTTOM = hexc("#ffb13b"), hexc("#ff4f6a"), hexc("#e0179a")
CYAN, VIOLET, PINK = hexc("#00e5ff"), hexc("#7b2ff7"), hexc("#ff2e97")
LINE_COLS = [CYAN, VIOLET, PINK, VIOLET, CYAN]
LINE_DIM = hexc("#4a1470")  # far-away lines fade towards this
HAZE = PINK
WINDOW_COLS = [hexc("#ff4fb0"), hexc("#4fe3ff"), hexc("#ffc46b"), hexc("#b18cff")]

# Alternative colour schemes for --palette. Each one overrides the globals
# above; "synthwave" is the default and keeps them exactly as they are.
PALETTES = {
    "synthwave": {},
    "miami": dict(
        SKY=[(0.00, "#02040f"), (0.35, "#071433"), (0.55, "#10225a"), (0.62, "#1a2f6e")],
        SUN=("#ffe66b", "#ff7a59", "#ff2e97"),
        LINES=("#00f0ff", "#2f7bff", "#ff2e97"), DIM="#1a3a70", HAZE="#ff4f9a",
        WINDOWS=("#4fe3ff", "#ff4fb0", "#ffe66b", "#7fb2ff")),
    "vapor": dict(
        SKY=[(0.00, "#0b0518"), (0.35, "#1c1035"), (0.55, "#2b1a4f"), (0.62, "#4a2672")],
        SUN=("#fff3a0", "#ff9bd2", "#b967ff"),
        LINES=("#01cdfe", "#b967ff", "#ff71ce"), DIM="#3c2a66", HAZE="#ff71ce",
        WINDOWS=("#01cdfe", "#ff71ce", "#fffb96", "#b967ff")),
    "ember": dict(
        SKY=[(0.00, "#070203"), (0.35, "#160407"), (0.55, "#2a070c"), (0.62, "#3a0a10")],
        SUN=("#ffcf5c", "#ff5a2a", "#c3122f"),
        LINES=("#ff8a00", "#ff2a2a", "#ff0066"), DIM="#4a0f14", HAZE="#ff3a2a",
        WINDOWS=("#ffb347", "#ff4f4f", "#ffd27a", "#ff7a9a")),
    "ice": dict(
        SKY=[(0.00, "#01030a"), (0.35, "#040b1f"), (0.55, "#081739"), (0.62, "#0d2150")],
        SUN=("#f2fbff", "#7fd8ff", "#3a6cff"),
        LINES=("#00e5ff", "#3a6cff", "#a46bff"), DIM="#12245a", HAZE="#3a8cff",
        WINDOWS=("#7fe8ff", "#a4c8ff", "#c9a6ff", "#ffffff")),
}


def apply_palette(name):
    """Swap the global colours for one of the PALETTES."""
    global SKY, SUN_TOP, SUN_MID, SUN_BOTTOM, CYAN, VIOLET, PINK
    global LINE_COLS, LINE_DIM, HAZE, WINDOW_COLS
    p = PALETTES[name]
    if not p:
        return
    SKY = [(off, hexc(c)) for off, c in p["SKY"]]
    SUN_TOP, SUN_MID, SUN_BOTTOM = (hexc(c) for c in p["SUN"])
    CYAN, VIOLET, PINK = (hexc(c) for c in p["LINES"])
    LINE_COLS = [CYAN, VIOLET, PINK, VIOLET, CYAN]
    LINE_DIM = hexc(p["DIM"])
    HAZE = hexc(p["HAZE"])
    WINDOW_COLS = [hexc(c) for c in p["WINDOWS"]]


def lerp(a, b, t):
    return a + (b - a) * t


def lerp_col(c1, c2, t):
    return tuple(lerp(a, b, t) for a, b in zip(c1, c2))


def smoothstep(e0, e1, x):
    t = min(1.0, max(0.0, (x - e0) / (e1 - e0)))
    return t * t * (3 - 2 * t)


def surface_to_pil(surface):
    w, h = surface.get_width(), surface.get_height()
    img = Image.frombuffer("RGBA", (w, h), bytes(surface.get_data()), "raw", "BGRA", 0, 1)
    return img.convert("RGB")


def set_src(ctx, src):
    if isinstance(src, cairo.Pattern):
        ctx.set_source(src)
    elif len(src) == 4:
        ctx.set_source_rgba(*src)
    else:
        ctx.set_source_rgb(*src)


def h_gradient(width, cols, alpha=1.0):
    """Horizontal gradient across the full width through the given colours."""
    pat = cairo.LinearGradient(0, 0, width, 0)
    for k, col in enumerate(cols):
        pat.add_color_stop_rgba(k / (len(cols) - 1), *col, alpha)
    return pat


def v_gradient(y0, y1, stops):
    """Vertical gradient; stops are (offset, (r, g, b), alpha)."""
    pat = cairo.LinearGradient(0, y0, 0, y1)
    for off, col, a in stops:
        pat.add_color_stop_rgba(off, *col, a)
    return pat


class Canvas:
    """Draws everything twice: on the visible image and on the glow layer.

    The glow layer starts black; bright things drawn on it bloom, and solid
    objects are filled black on it so they block the glow behind them.
    """

    def __init__(self, base_ctx, glow_ctx):
        self.b, self.g = base_ctx, glow_ctx

    def fill(self, path, src, glow=(0, 0, 0)):
        for ctx, s in ((self.b, src), (self.g, glow)):
            if s is None:
                continue
            ctx.new_path()
            path(ctx)
            set_src(ctx, s)
            ctx.fill()

    def stroke(self, path, src, width, glow_mult=2.5, glow_alpha=0.9):
        for ctx, w, a in ((self.b, width, 1.0), (self.g, width * glow_mult, glow_alpha)):
            if a <= 0:
                continue
            ctx.new_path()
            path(ctx)
            ctx.set_line_width(w)
            ctx.set_line_join(cairo.LINE_JOIN_ROUND)
            ctx.set_line_cap(cairo.LINE_CAP_ROUND)
            if a >= 0.999:
                set_src(ctx, src)
                ctx.stroke()
            else:
                # Partial alpha: composite through a group clipped to the stroke
                x0, y0, x1, y1 = ctx.stroke_extents()
                path_copy = ctx.copy_path()
                ctx.save()
                ctx.new_path()
                ctx.rectangle(x0, y0, x1 - x0, y1 - y0)
                ctx.clip()
                ctx.push_group()
                ctx.append_path(path_copy)
                set_src(ctx, src)
                ctx.stroke()
                ctx.pop_group_to_source()
                ctx.paint_with_alpha(a)
                ctx.restore()


# ---------------------------------------------------------------------------
# Theme: ridges
# ---------------------------------------------------------------------------

class Terrain:
    """A smooth height field: h(x, row) built from a few sines, plus a valley."""

    def __init__(self, rng, width, sun_x):
        self.w = width
        self.sun_x = sun_x
        self.waves = [(rng.uniform(0.4, 1.0) / (k + 1),           # amplitude
                       rng.uniform(1.5, 3.5) * (k + 1) * 2 * math.pi / width,  # x freq
                       rng.uniform(0.15, 0.45) * (k + 1),          # row freq
                       rng.uniform(0, 2 * math.pi))                # phase
                      for k in range(5)]
        # A few big "mountain" bumps away from the sun
        self.peaks = []
        while len(self.peaks) < 6:
            px = rng.uniform(0, width)
            if abs(px - sun_x) > width * 0.12:
                self.peaks.append((px, rng.uniform(0.04, 0.09) * width, rng.uniform(0.8, 1.6)))

    def height(self, x, row):
        v = sum(a * (0.5 + 0.5 * math.sin(x * fx + row * fr + ph)) for a, fx, fr, ph in self.waves)
        for px, spread, hgt in self.peaks:
            v += hgt * math.exp(-((x - px) / spread) ** 2)
        # Flat valley in front of the sun so it stays visible
        valley = 1 - 0.9 * math.exp(-((x - self.sun_x) / (self.w * 0.11)) ** 2)
        return v * valley


def draw_ridges(b, g, rng, width, height, s, horizon, sun_x):
    """Neon ridge lines, back to front; each one occludes what's behind."""
    terrain = Terrain(rng, width, sun_x)
    rows = 38
    step = max(4, int(6 * s))
    xs = list(range(-step, width + 2 * step, step))

    for i in range(rows):
        t = i / (rows - 1)                     # 0 = far, 1 = near
        y0 = horizon + (height * 1.05 - horizon) * t ** 1.9
        amp = lerp(0.02, 0.22, t ** 1.2) * height
        pts = [(x, y0 - amp * terrain.height(x, i)) for x in xs]

        def path(ctx):
            ctx.move_to(*pts[0])
            for p in pts[1:]:
                ctx.line_to(*p)

        width_px = lerp(1.2, 5.0, t ** 1.5) * s
        line_alpha = lerp(0.35, 1.0, t ** 0.7)
        # Horizontal neon gradient, washed towards dim purple in the distance
        line_grad = cairo.LinearGradient(0, 0, width, 0)
        for k, col in enumerate(LINE_COLS):
            line_grad.add_color_stop_rgb(k / (len(LINE_COLS) - 1),
                                         *lerp_col(LINE_DIM, col, t ** 0.6))

        for ctx, fill_col, stroke_w, alpha in (
                (b, lerp_col(hexc("#12031f"), GROUND, t), width_px, line_alpha),
                (g, (0, 0, 0), width_px * 2.5, line_alpha * 0.9)):
            # Occluding fill under the line
            path(ctx)
            ctx.line_to(width + step, height + 10)
            ctx.line_to(-step, height + 10)
            ctx.close_path()
            ctx.set_source_rgb(*fill_col)
            ctx.fill()
            # The neon line itself
            ctx.push_group()
            path(ctx)
            ctx.set_line_width(stroke_w)
            ctx.set_line_join(cairo.LINE_JOIN_ROUND)
            ctx.set_source(line_grad)
            ctx.stroke()
            ctx.pop_group_to_source()
            ctx.paint_with_alpha(alpha)


# ---------------------------------------------------------------------------
# Building blocks for the scene themes
# ---------------------------------------------------------------------------

def spline(c, pts, start=True):
    """Smooth Catmull-Rom curve through pts (as cubic Béziers)."""
    if start:
        c.move_to(*pts[0])
    n = len(pts)
    for i in range(n - 1):
        p0 = pts[i - 1] if i > 0 else pts[i]
        p1, p2 = pts[i], pts[i + 1]
        p3 = pts[i + 2] if i + 2 < n else pts[i + 1]
        c.curve_to(p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6,
                   p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6,
                   p2[0], p2[1])


def ground_col(t):
    """Floor colour: a little purple near the horizon (t=0), black up close (t=1)."""
    if t < 0.25:
        return lerp_col(hexc("#1d0533"), hexc("#0c0219"), t / 0.25)
    return lerp_col(hexc("#0c0219"), GROUND, min(1.0, (t - 0.25) / 0.75))


class Floor:
    """A 3D ground surface seen from a camera at height 1, looking at the sun.

    World X runs sideways, Z into the distance, Y up. A winding corridor (the
    road, or a calm strip of water) follows Xr(Z); rolling dunes rise on either
    side of it. Everything projects onto the screen with the vanishing point
    at (vp_x, horizon).
    """

    def __init__(self, rng, W, H, horizon, vp_x, corridor, curve_amp, hill_amp, ripple=False):
        self.W, self.H, self.hz, self.vp = W, H, horizon, vp_x
        self.F = H - horizon          # focal length * camera height
        self.corridor = corridor      # half-width of the flat strip (0 = none)
        self.curve = (curve_amp, rng.uniform(0.18, 0.28), rng.uniform(0, 2 * math.pi))
        f = 3.0 if ripple else 1.0
        self.waves = [(rng.uniform(0.5, 1.0) / (k + 1),
                       rng.uniform(0.22, 0.5) * (k + 1) * f,
                       rng.uniform(0.12, 0.3) * (k + 1) * f,
                       rng.uniform(0, 2 * math.pi)) for k in range(4)]
        self.norm = sum(w[0] for w in self.waves)
        self.hill_amp = hill_amp

    def xr(self, Z):
        """Centre of the corridor: starts and ends in line with the sun, winds in between."""
        a, k, p = self.curve
        env = smoothstep(0.5, 6.0, Z) * (1 - smoothstep(12.0, 40.0, Z))
        return Z * a * env * math.sin(Z * k + p)

    def height(self, X, Z):
        mask = 1.0
        if self.corridor > 0:
            mask = smoothstep(self.corridor + 0.5, self.corridor + 4.0, abs(X - self.xr(Z)))
            if mask <= 0:
                return 0.0
        n = sum(a * (0.5 + 0.5 * math.sin(X * fx + Z * fz + ph))
                for a, fx, fz, ph in self.waves) / self.norm
        return self.hill_amp * mask * n

    def proj(self, X, Z, Y=None):
        if Y is None:
            Y = self.height(X, Z)
        return self.vp + X * self.F / Z, self.hz + (1 - Y) * self.F / Z


def draw_floor(cv, fl, s, road=False, long_lines=True, density=1.0):
    """Rolling neon wireframe floor, drawn back to front so nearer dunes hide
    what is behind them. Optionally a winding road along the corridor."""
    W, H, hz, F = fl.W, fl.H, fl.hz, fl.F
    cv.fill(lambda c: c.rectangle(0, hz, W, H - hz + 2),
            v_gradient(hz, H, [(0, hexc("#1d0533"), 1), (0.25, hexc("#0c0219"), 1),
                               (1, GROUND, 1)]))
    lines = v_gradient(hz, H, [(0, LINE_DIM, 0.0), (0.06, VIOLET, 0.25),
                               (0.45, PINK, 0.6), (1, PINK, 0.9)])

    zs, z = [], 0.8
    while z < 34:
        zs.append(z)
        z += (0.42 + z * 0.035) / density
    spacing = 0.33
    reach = int(2.4 * W / (spacing * F))
    offsets = [j * spacing for j in range(-reach, reach + 1)
               if not road or abs(j * spacing) > fl.corridor + 0.05]
    rw = fl.corridor

    prev = None
    for idx in range(len(zs) - 1, -1, -1):
        Z = zs[idx]
        xr = fl.xr(Z)
        dX = 7 * s * Z / F if s > 0 else 0.01
        X0, X1 = (-fl.vp - 60 * s) * Z / F, (W - fl.vp + 60 * s) * Z / F
        row = []
        X = X0
        while X1 + dX >= X:
            row.append((X - xr, fl.proj(X, Z)))
            X += dX

        # Occluding ground under this row
        def below(c, row=row):
            c.move_to(*row[0][1])
            for _, p in row[1:]:
                c.line_to(*p)
            c.line_to(W + 100, H + 100)
            c.line_to(-100, H + 100)
            c.close_path()
        cv.fill(below, ground_col(min(1.0, 1.0 / Z)))

        lw = max(0.8, 3.4 / Z ** 0.6) * s
        if prev is not None:
            Zf, _ = prev
            # Sub-steps between the two rows so curves stay smooth, not kinked
            sub = [Zf + (Z - Zf) * k / 6 for k in range(7)]
            if road:
                left = [fl.proj(fl.xr(z) - rw, z, 0) for z in sub]
                right = [fl.proj(fl.xr(z) + rw, z, 0) for z in sub]

                def strip(c, left=left, right=right):
                    c.move_to(*left[0])
                    for p in left[1:]:
                        c.line_to(*p)
                    for p in reversed(right):
                        c.line_to(*p)
                    c.close_path()
                cv.fill(strip, lerp_col(hexc("#14061f"), hexc("#050109"), min(1.0, 1.0 / Z)))
                near = smoothstep(0.0, 1.0, 1.6 / Z)
                ecol = (*lerp_col(VIOLET, CYAN, near), min(1.0, 5.0 / Z))
                ew = max(1.2, 0.03 * F / ((Z + Zf) / 2))
                for side in (left, right):
                    cv.stroke(lambda c, side=side: (c.move_to(*side[0]),
                                                    [c.line_to(*p) for p in side[1:]]),
                              ecol, ew, glow_alpha=0.9)
                if idx % 2 == 0:  # dashed centre line
                    d = 0.03
                    dl = [fl.proj(fl.xr(z) - d, z, 0) for z in sub]
                    dr = [fl.proj(fl.xr(z) + d, z, 0) for z in sub]
                    a = min(1.0, 4.0 / Z)
                    cv.fill(lambda c, dl=dl, dr=dr: (c.move_to(*dl[0]), [c.line_to(*p) for p in dl[1:]],
                                                     [c.line_to(*p) for p in reversed(dr)],
                                                     c.close_path()),
                            (1, 0.85, 0.95, a), glow=(1, 0.6, 0.85, a * 0.8))
            if long_lines:
                xrs = [fl.xr(z) for z in sub]

                def longs(c, sub=sub, xrs=xrs):
                    for o in offsets:
                        c.move_to(*fl.proj(xrs[0] + o, sub[0]))
                        for z, x in zip(sub[1:], xrs[1:]):
                            c.line_to(*fl.proj(x + o, z))
                cv.stroke(longs, lines, lw * 0.8, glow_alpha=0.45)

        # This row's line, broken where the road is
        def row_line(c, row=row):
            pen = False
            for o, p in row:
                if road and abs(o) < rw:
                    pen = False
                    continue
                if pen:
                    c.line_to(*p)
                else:
                    c.move_to(*p)
                    pen = True
        cv.stroke(row_line, lines, lw, glow_alpha=0.45)
        prev = (Z, xr)


def draw_mountains(cv, rng, W, H, horizon, vp_x, s):
    """Two ranges of smooth, rounded hills with topographic contour lines."""
    for maxh, top_col, edge_alpha, contour_alpha in ((0.27, hexc("#1c0838"), 0.55, 0.22),
                                                     (0.16, hexc("#0d0420"), 1.0, 0.4)):
        pts = []
        x = -0.1 * H
        while x < W + 0.3 * H:
            env = smoothstep(0.05, 0.20, abs(x - vp_x) / W)
            pts.append((x, horizon - rng.uniform(0.3, 1.0) * maxh * H * env))
            x += rng.uniform(0.08, 0.16) * H

        def body(c, pts=pts):
            c.move_to(pts[0][0], horizon)
            c.line_to(*pts[0])
            spline(c, pts, start=False)
            c.line_to(pts[-1][0], horizon)
            c.close_path()

        cv.fill(body, v_gradient(horizon - maxh * H, horizon,
                                 [(0, top_col, 1), (1, hexc("#08020f"), 1)]))
        for f in (0.72, 0.46, 0.22):
            cpts = [(px, horizon - (horizon - py) * f) for px, py in pts]
            cv.stroke(lambda c, cpts=cpts: spline(c, cpts),
                      h_gradient(W, LINE_COLS, contour_alpha * (0.5 + f / 2)), 1.5 * s,
                      glow_alpha=0.4)
        cv.stroke(lambda c, pts=pts: spline(c, pts), h_gradient(W, LINE_COLS, edge_alpha),
                  3.2 * s)


def draw_city(cv, rng, W, H, horizon, s, sun_x, sun_r, between=None, record=None):
    """Two layers of square skyline with neon outlines and randomly lit windows."""
    layers = (
        # hmin, hmax, fill, edge alpha, lit chance, window alpha, dip near sun
        (0.10, 0.30, hexc("#1a0a36"), 0.45, 0.10, 0.35, 0.55),
        (0.05, 0.17, hexc("#0a0316"), 0.95, 0.26, 0.80, 0.25),
    )
    ww, wh, gx, gy = 0.0065 * H, 0.010 * H, 0.0055 * H, 0.008 * H
    # Lights go out through the night. A separate RNG decides which, so the
    # same windows stay lit as the evening goes on and the skyline is unchanged.
    lights_on = TOD["win"] if TOD else 1.0
    wrng = random.Random(4242)
    for layer, (hmin, hmax, fill_col, edge_a, lit, win_a, dip) in enumerate(layers):
        edge = h_gradient(W, LINE_COLS, edge_a)
        x = -rng.uniform(0, 0.05) * H
        while x < W:
            bw = rng.uniform(0.035, 0.11) * H
            near_sun = math.exp(-((x + bw / 2 - sun_x) / (sun_r * 1.3)) ** 2)
            bh = rng.uniform(hmin, hmax) * H * (1 - dip * near_sun)
            rects = [(x, horizon - bh, bw, bh)]
            if rng.random() < 0.35:  # setback tower on top
                sw, sh = bw * rng.uniform(0.45, 0.7), bh * rng.uniform(0.12, 0.3)
                rects.append((x + (bw - sw) / 2, horizon - bh - sh, sw, sh))
            path = lambda c, rects=rects: [c.rectangle(rx, ry, rw, rh + 1)
                                           for rx, ry, rw, rh in rects]
            top_x, top_y, top_w, _ = rects[-1]
            top_pt = (top_x + top_w * rng.uniform(0.3, 0.7), top_y)
            win_rects = rects
            cv.fill(path, fill_col)
            cv.stroke(path, edge, 2.0 * s, glow_alpha=0.7)
            if record is not None:
                record.append((layer, rects))

            if rng.random() < 0.2:  # antenna with a red light
                ax, ay = top_pt
                ah = rng.uniform(0.03, 0.08) * H
                cv.stroke(lambda c: (c.move_to(ax, ay), c.line_to(ax, ay - ah)),
                          (*VIOLET, 0.8), 1.5 * s, glow_alpha=0.4)
                cv.fill(lambda c: c.arc(ax, ay - ah, 4 * s, 0, 2 * math.pi),
                        hexc("#ff3355"), glow=hexc("#ff3355"))

            # Windows below the roof; some buildings are much busier than others
            busy = lit * rng.uniform(0.3, 1.8)
            for rx, ry, rw, rh in win_rects:
                cols = int((rw - gx) // (ww + gx))
                rows = int((rh - gy) // (wh + gy))
                if cols < 1 or rows < 1:
                    continue
                ox = rx + (rw - (cols * (ww + gx) - gx)) / 2
                for row in range(rows):
                    for col in range(cols):
                        if rng.random() >= busy:
                            continue
                        colr = rng.choice(WINDOW_COLS)
                        a = win_a * rng.uniform(0.5, 1.0)
                        if wrng.random() > lights_on:
                            continue
                        wx, wy = ox + col * (ww + gx), ry + gy + row * (wh + gy)
                        for ctx, aa in ((cv.b, a), (cv.g, a * 0.6)):
                            ctx.rectangle(wx, wy, ww, wh)
                            ctx.set_source_rgba(*colr, aa)
                            ctx.fill()
            x += bw + rng.uniform(0, 0.012) * H
        if between and layer == 0:
            between()


def draw_sun_reflection(cv, rng, H, horizon, sun_x, sun_r, s):
    """Rounded, broken streaks of sunlight on the water below the sun."""
    n = 18
    for k in range(n):
        t = k / (n - 1)
        y = horizon + (H - horizon) * 0.8 * t ** 1.4 + 6 * s
        half = sun_r * lerp(0.9, 0.3, t) * rng.uniform(0.75, 1.1)
        shift = sun_r * 0.08 * rng.uniform(-1, 1) * t
        hgt = lerp(4, 18, t) * s
        col = lerp_col(SUN_MID, SUN_BOTTOM, t)
        a = lerp(0.85, 0.05, t ** 0.8) * (TOD["sun_vis"] if TOD else 1.0)
        if a < 0.004:
            continue
        cv.stroke(lambda c, y=y, half=half, shift=shift: (
                      c.move_to(sun_x - half + shift, y), c.line_to(sun_x + half + shift, y)),
                  (*col, a), hgt, glow_mult=1.6, glow_alpha=0.8)


# ---------------------------------------------------------------------------
# Time of day (--hour): sky colours, sun height, stars, moon and city lights
# ---------------------------------------------------------------------------

# hour, sky (top .. horizon), haze strength, star brightness,
# sun height (in sun radii above the horizon; <= -1 is set), lit windows.
# Sky None = the palette's own sky (the classic look, at 19:00).
TIME_KEYS = [
    (0.0, ("#020107", "#05021a", "#0c0424", "#150732"), 0.10, 1.0, -1.6, 0.55),
    (3.0, ("#010005", "#030113", "#08031d", "#0f0529"), 0.06, 1.0, -1.6, 0.15),
    (5.0, ("#03021a", "#0a0a33", "#1a1450", "#2e1a5a"), 0.12, 0.7, -1.3, 0.25),
    (6.5, ("#0b0d33", "#24205e", "#6a3478", "#c8506e"), 0.35, 0.25, -0.25, 0.35),
    (8.0, ("#16245e", "#2e3a8a", "#7a4fa8", "#e87aa0"), 0.25, 0.0, 0.55, 0.15),
    (12.5, ("#1f2f78", "#3b4fae", "#8a72d0", "#f0a0d0"), 0.15, 0.0, 0.75, 0.08),
    (16.5, ("#1a2366", "#352d8a", "#9a4a9e", "#f08080"), 0.25, 0.0, 0.6, 0.2),
    (18.0, ("#0c0526", "#220a44", "#5a1060", "#8a1f62"), 0.35, 0.15, 0.5, 0.6),
    (19.0, None, 0.30, 1.0, 0.35, 1.0),
    (20.0, ("#04010a", "#0e0220", "#200638", "#300946"), 0.22, 1.0, -0.5, 1.0),
    (21.0, ("#030108", "#08021c", "#12042c", "#1c063a"), 0.12, 1.0, -1.3, 0.9),
]
TOD = None  # set by set_hour(); None = the classic look
CAR = False  # --car: draw the car from synthcar.py on the road
FX = frozenset()  # --fx: extras from synthfx.py that are switched on
_FX_MODULE = None


def fx(stage, env, **kw):
    """Run one stage of the optional extras (synthfx.py). Does nothing without --fx."""
    global _FX_MODULE
    if not FX:
        return kw.get("img")
    import sys
    if _FX_MODULE is None:
        # Loaded by path, so it also works with python -I
        import importlib.util
        import pathlib
        spec = importlib.util.spec_from_file_location(
            "synthfx", pathlib.Path(__file__).resolve().with_name("synthfx.py"))
        _FX_MODULE = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(_FX_MODULE)
    return getattr(_FX_MODULE, stage)(sys.modules[__name__], FX, env, **kw)


def daylight_keys(sunrise, sunset):
    """TIME_KEYS re-timed around a real sunrise and sunset (hours, e.g. 8.75).

    Dawn, morning, the golden hour, the classic look, dusk and nightfall all
    move with the sun. A short day also keeps the sun low at noon: about half
    as high on the shortest day as on the longest.
    """
    (night0, deep, predawn, dawn, morning, noon, afternoon, golden,
     classic, dusk, night) = TIME_KEYS
    length = sunset - sunrise
    nh = lerp(0.45, 0.75, min(1.0, max(0.0, (length - 7.5) / 9.0)))  # noon height
    with_sun = lambda key, h, sun: (h,) + key[1:4] + (sun,) + key[5:]
    keys = [
        night0, deep,
        with_sun(predawn, sunrise - 1.5, predawn[4]),
        with_sun(dawn, sunrise - 0.3, dawn[4]),
        with_sun(morning, sunrise + 0.9, 0.7 * nh),
        with_sun(noon, (sunrise + sunset) / 2, nh),
        with_sun(afternoon, sunset - 1.6, 0.8 * nh),
        with_sun(golden, sunset - 0.9, (classic[4] + 0.8 * nh) / 2),
        with_sun(classic, sunset - 0.4, classic[4]),
        with_sun(dusk, sunset + 0.3, dusk[4]),
        with_sun(night, sunset + 1.2, night[4]),
    ]
    # Keep them in order between 03:00 and midnight, whatever the times given
    out = keys[:2]
    for k in keys[2:]:
        h = min(max(k[0], out[-1][0] + 0.05), 23.9)
        out.append((h,) + k[1:])
    return out


def set_hour(hour, daylight=None):
    """Set the time of day for the next draw(): blends between the keyframes.

    daylight = (sunrise, sunset) in hours re-times the day around those;
    None uses TIME_KEYS as they are (sunrise ~6:45, sunset ~19:30).
    """
    global TOD, SKY, SUN_TOP, SUN_MID, SUN_BOTTOM
    hour %= 24
    base = TIME_KEYS if daylight is None else daylight_keys(*daylight)
    keys = base + [(base[0][0] + 24,) + base[0][1:]]
    if hour < keys[0][0]:
        hour += 24
    k = max(i for i in range(len(keys) - 1) if keys[i][0] <= hour)
    (h0, sky0, *v0), (h1, sky1, *v1) = keys[k], keys[k + 1]
    t = (hour - h0) / (h1 - h0)
    own = [c for _, c in SKY]
    sky0 = own if sky0 is None else [hexc(c) for c in sky0]
    sky1 = own if sky1 is None else [hexc(c) for c in sky1]
    SKY = [(off, lerp_col(a, b, t)) for off, a, b in zip((0.0, 0.35, 0.55, 0.62), sky0, sky1)]
    haze, stars, sun, win = (lerp(a, b, t) for a, b in zip(v0, v1))
    # A high sun turns paler
    pale = smoothstep(0.35, 0.9, sun) * 0.5
    SUN_TOP, SUN_MID, SUN_BOTTOM = (lerp_col(c, (1.0, 0.96, 0.85), pale)
                                    for c in (SUN_TOP, SUN_MID, SUN_BOTTOM))
    # The moon is up from soon after sunset until a while before sunrise
    moon = (20.5, 5.5) if daylight is None else (daylight[1] + 0.6, daylight[0] - 1.2)
    TOD = dict(hour=hour % 24, haze=haze, stars=stars, sun=sun, win=win,
               sun_vis=smoothstep(-1.0, -0.6, sun), moon=moon)


def moon_position(hour, W, H, horizon, sun_xf, window=(20.5, 5.5)):
    """The moon crosses the other screen during the night window (rise, set).

    Returns (x, y, radius, alpha) or None during the day.
    """
    rise, set_ = window
    length = (set_ - rise) % 24
    d = (hour - rise) % 24
    if d > length:
        return None
    m = d / length
    alpha = smoothstep(0, 0.08, m) * smoothstep(1, 0.92, m)
    x0, x1 = (0.06, 0.42) if sun_xf > 0.5 else (0.58, 0.94)
    x = W * lerp(x0, x1, m)
    y = horizon - H * (0.10 + 0.32 * math.sin(math.pi * m))
    return x, y, 0.07 * H, alpha


def draw_moon(b, g, mx, my, R, alpha):
    """A pale crescent moon with a soft halo."""
    halo = cairo.RadialGradient(mx, my, R * 0.8, mx, my, R * 4)
    halo.add_color_stop_rgba(0, 0.85, 0.8, 1.0, 0.16 * alpha)
    halo.add_color_stop_rgba(1, 0.85, 0.8, 1.0, 0.0)
    b.set_source(halo)
    b.paint()
    for ctx, a in ((b, alpha), (g, alpha * 0.7)):
        ctx.push_group()
        ctx.set_source_rgb(*hexc("#f4ecff"))
        ctx.arc(mx, my, R, 0, 2 * math.pi)
        ctx.fill()
        ctx.set_source_rgba(*hexc("#b9a8e0"), 0.18)
        for cx, cy, cr in ((-0.35, 0.2, 0.18), (-0.5, -0.25, 0.12), (-0.15, 0.55, 0.1)):
            ctx.arc(mx + cx * R, my + cy * R, cr * R, 0, 2 * math.pi)
            ctx.fill()
        ctx.set_operator(cairo.OPERATOR_CLEAR)
        ctx.arc(mx + 0.4 * R, my - 0.2 * R, R * 0.9, 0, 2 * math.pi)
        ctx.fill()
        ctx.set_operator(cairo.OPERATOR_OVER)
        ctx.pop_group_to_source()
        ctx.paint_with_alpha(a)


# ---------------------------------------------------------------------------

def draw(width, height, seed, sun_xf, theme="ridges"):
    rng = random.Random(seed)
    s = height / 2160  # scale factor for line widths etc.
    horizon = height * 0.60
    sun_x = width * sun_xf
    sun_r = height * 0.30
    sun_cy = horizon - sun_r * (TOD["sun"] if TOD else 0.35)

    base = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
    glow = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
    b = cairo.Context(base)
    g = cairo.Context(glow)
    g.set_source_rgb(0, 0, 0)
    g.paint()

    # --- Sky -------------------------------------------------------------
    sky = cairo.LinearGradient(0, 0, 0, height)
    for off, col in SKY:
        sky.add_color_stop_rgb(off, *col)
    sky.add_color_stop_rgb(1.0, *GROUND)
    b.set_source(sky)
    b.paint()

    # Magenta haze around the horizon and behind the sun
    haze = cairo.RadialGradient(sun_x, horizon, 0, sun_x, horizon, width * 0.45)
    hz = TOD["haze"] / 0.30 if TOD else 1.0
    haze.add_color_stop_rgba(0, *HAZE, 0.30 * hz)
    haze.add_color_stop_rgba(0.5, *HAZE, 0.08 * hz)
    haze.add_color_stop_rgba(1, *HAZE, 0.0)
    b.set_source(haze)
    b.paint()
    env = dict(W=width, H=height, horizon=horizon, sun_x=sun_x, sun_r=sun_r, s=s, seed=seed,
               theme=theme)
    fx("sky", env, b=b, g=g)

    # --- Stars -----------------------------------------------------------
    for _ in range(int(900 * (width * height) / (7680 * 2160))):
        x = rng.uniform(0, width)
        y = horizon * 0.85 * rng.random() ** 1.6  # denser near the top
        r = rng.choice([0.8, 1.0, 1.2, 1.6, 2.2]) * s
        a = rng.uniform(0.25, 0.9) * (1 - y / horizon) ** 0.5
        tint = lerp_col((1, 1, 1), rng.choice(LINE_COLS), rng.uniform(0, 0.5))
        if TOD:
            a *= TOD["stars"]
            if a < 0.004:
                continue
        for ctx, alpha in ((b, a), (g, a * 0.6)):
            ctx.set_source_rgba(*tint, alpha)
            ctx.arc(x, y, r, 0, 2 * math.pi)
            ctx.fill()

    # --- Sun -------------------------------------------------------------
    def sun(ctx, alpha):
        ctx.push_group()
        # Gradient spans only the visible part (top of sun down to the horizon)
        grad = cairo.LinearGradient(0, sun_cy - sun_r, 0, horizon)
        grad.add_color_stop_rgb(0.0, *SUN_TOP)
        grad.add_color_stop_rgb(0.55, *SUN_MID)
        grad.add_color_stop_rgb(1.0, *SUN_BOTTOM)
        ctx.set_source(grad)
        ctx.arc(sun_x, sun_cy, sun_r, 0, 2 * math.pi)
        ctx.fill()
        # Cut horizontal stripes, getting thicker towards the horizon
        ctx.set_operator(cairo.OPERATOR_CLEAR)
        n = 7
        for i in range(n):
            t = i / (n - 1)
            y = lerp(sun_cy - sun_r * 0.25, horizon, t)
            ctx.rectangle(sun_x - sun_r, y, 2 * sun_r, lerp(4, 30, t) * s)
        ctx.fill()
        ctx.set_operator(cairo.OPERATOR_OVER)
        ctx.pop_group_to_source()
        ctx.paint_with_alpha(alpha)

    if TOD:
        moon = moon_position(TOD["hour"], width, height, horizon, sun_xf, TOD["moon"])
        if moon and moon[3] > 0:
            draw_moon(b, g, *moon)
    if TOD is None or TOD["sun_vis"] > 0:
        sun(b, 1.0)
        sun(g, 0.4)  # gentler bloom so the sun keeps its colours
    fx("after_sun", env, b=b, g=g)

    # --- Theme -----------------------------------------------------------
    if theme == "ridges":
        draw_ridges(b, g, rng, width, height, s, horizon, sun_x)
    else:
        cv = Canvas(b, g)
        buildings = []
        if theme in ("city", "drive"):
            draw_city(cv, rng, width, height, horizon, s, sun_x, sun_r,
                      between=lambda: fx("between_layers", env, cv=cv), record=buildings)
        if theme == "road":
            draw_mountains(cv, rng, width, height, horizon, sun_x, s)
        fx("after_city", env, cv=cv, records=buildings)
        if theme == "city":
            # Calm rippling water; no grid, just gentle swells
            fl = Floor(rng, width, height, horizon, sun_x, corridor=0, curve_amp=0.0,
                       hill_amp=0.14, ripple=True)
            draw_floor(cv, fl, s, road=False, long_lines=False, density=2.2)
            draw_sun_reflection(cv, rng, height, horizon, sun_x, sun_r, s)
            fx("ground", env, cv=cv, fl=fl)
        else:
            # Rolling dunes with a winding road into the sun
            fl = Floor(rng, width, height, horizon, sun_x, corridor=0.9, curve_amp=0.75,
                       hill_amp=0.75)
            draw_floor(cv, fl, s, road=True)
            fx("ground", env, cv=cv, fl=fl)
            if CAR:
                # Loaded by path, so it also works with python -I
                import importlib.util
                import pathlib
                import sys
                spec = importlib.util.spec_from_file_location(
                    "synthcar", pathlib.Path(__file__).resolve().with_name("synthcar.py"))
                synthcar = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(synthcar)
                synthcar.draw_car(cv, fl, s, sys.modules[__name__])
            fx("front", env, cv=cv, fl=fl)

    base.flush()
    glow.flush()
    img = surface_to_pil(base)
    glow_img = surface_to_pil(glow)

    # --- Bloom: blur the glow layer at quarter size (fast), screen it on --
    small = glow_img.resize((width // 4, height // 4), Image.BILINEAR)
    wide = small.filter(ImageFilter.GaussianBlur(14 * s)).resize((width, height), Image.BICUBIC)
    tight = small.filter(ImageFilter.GaussianBlur(3 * s)).resize((width, height), Image.BICUBIC)
    img = ImageChops.screen(img, ImageChops.screen(wide, tight))

    # --- Film grain against banding --------------------------------------
    noise = Image.effect_noise((width, height), 10).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), 0.35)
    if FX:
        img = fx("post", env, img=img)
    return img


def parse_daylight(text):
    """'08:45-16:29' -> (8.75, 16.483)"""
    def hours(s):
        hh, _, mm = s.strip().partition(":")
        return int(hh) + int(mm or 0) / 60
    try:
        rise, set_ = (hours(x) for x in text.split("-"))
    except ValueError:
        raise SystemExit(f"--daylight: expected SUNRISE-SUNSET like 08:45-16:29, "
                         f"got {text!r}") from None
    if not 3.5 < rise < set_ < 23:
        raise SystemExit("--daylight: sunrise must come before sunset, between 03:30 and 23:00")
    return rise, set_


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[6:12]))
    ap.add_argument("--theme", default="ridges", choices=THEMES + ("all",),
                    help="what to draw (default: ridges)")
    ap.add_argument("--palette", default="synthwave", choices=tuple(PALETTES),
                    help="colour scheme (default: synthwave)")
    ap.add_argument("--car", action="store_true",
                    help="add a car on the road (road and drive themes; see synthcar.py)")
    ap.add_argument("--fx", default="", metavar="LIST",
                    help="extras from synthfx.py, comma-separated, or 'all': wet, haze, sky, "
                         "palms, city, stars, mountain, retro, teal")
    ap.add_argument("--hour", type=float, default=None,
                    help="time of day 0-24: sky, sun height, stars, moon and city lights "
                         "follow the clock (default: the classic evening look)")
    ap.add_argument("--daylight", metavar="SUNRISE-SUNSET",
                    help="with --hour: real sun times to follow, e.g. 08:45-16:29 for the "
                         "shortest day in the Netherlands (default: ~06:45-19:30)")
    ap.add_argument("--size", default="7680x2160", help="WxH (default 7680x2160)")
    ap.add_argument("--seed", type=int, default=None, help="random seed (default: random)")
    ap.add_argument("--sun-x", type=float, default=0.72,
                    help="sun position as a fraction of the width (default 0.72 = right screen)")
    ap.add_argument("-o", "--output",
                    help="output file (default synthwave-<theme>[-<palette>]-<seed>.png; "
                         "with --theme all, {theme} in the name is replaced)")
    args = ap.parse_args()

    apply_palette(args.palette)
    global CAR, FX
    CAR = args.car
    names = ("wet", "haze", "sky", "palms", "city", "stars", "mountain", "retro", "teal")
    wanted = [n.strip() for n in args.fx.split(",") if n.strip()]
    if "all" in wanted:
        wanted = list(names)
    unknown = [n for n in wanted if n not in names]
    if unknown:
        raise SystemExit(f"--fx: unknown {', '.join(unknown)}; choose from {', '.join(names)} or all")
    FX = frozenset(wanted)
    if args.hour is not None:
        set_hour(args.hour, parse_daylight(args.daylight) if args.daylight else None)
    w, h = (int(v) for v in args.size.lower().split("x"))
    seed = args.seed if args.seed is not None else random.randrange(1_000_000)
    themes = THEMES if args.theme == "all" else (args.theme,)
    for theme in themes:
        if args.output:
            out = args.output.replace("{theme}", theme)
            if len(themes) > 1 and out == args.output:
                stem, dot, ext = args.output.rpartition(".")
                out = f"{stem}-{theme}.{ext}" if dot else f"{args.output}-{theme}"
        else:
            pal = "" if args.palette == "synthwave" else f"-{args.palette}"
            hr = "" if args.hour is None else f"-h{args.hour:05.2f}".replace(".00", "")
            car = "-car" if args.car and theme in ("road", "drive") else ""
            out = f"synthwave-{theme}{pal}{car}{'-fx' if FX else ''}-{seed}{hr}.png"
        img = draw(w, h, seed, args.sun_x, theme)
        if out.lower().endswith((".jpg", ".jpeg")):
            # Full-resolution colour (4:4:4) keeps thin neon lines crisp
            img.save(out, quality=92, subsampling=0, optimize=True)
        else:
            img.save(out)
        print(f"{out} ({w}x{h}, {theme}, seed {seed})")


if __name__ == "__main__":
    main()
