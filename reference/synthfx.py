"""synthfx - optional extras for synthgen.py (--fx).

Kept in its own file so it is easy to remove: without --fx, synthgen never
loads this and renders exactly as before.

Extras, switched on by name (--fx wet,haze or --fx all):

  wet       glossy road: the sun, the neon edges and the taillights reflect in it
  haze      depth: the far skyline fades into mist and the horizon glows
  sky       warm bands of colour above the horizon and thin streaky clouds
  palms     palm silhouettes along the road and at the sides
  city      neon signs on the buildings and streetlights along the road
  stars     a few bright stars with a glint, and a shooting star at night
  mountain  a wireframe mountain range behind the city
  retro     scanlines, darker corners and a slight colour fringe
  teal      colour grade: teal in the shadows against the magenta

Every extra uses its own random numbers, so switching one on never changes
the landscape, and they sit in the same place at every hour of the day (only
their brightness follows the clock).
"""

import math
import random

import cairo
from PIL import Image, ImageChops

NAMES = ("wet", "haze", "sky", "palms", "city", "stars", "mountain", "retro", "teal")
CAR_AT = dict(distance=1.6, lane=0.40, width=0.62)   # where synthcar puts the car


def _rng(env, salt):
    return random.Random(env["seed"] * 7919 + salt)


def _night(sg):
    """0 by day .. 1 when the stars are out: how much artificial light is on."""
    return 1.0 if sg.TOD is None else sg.smoothstep(0.0, 0.5, sg.TOD["stars"])


def _hazef(sg):
    return 1.0 if sg.TOD is None else min(1.3, max(0.4, sg.TOD["haze"] / 0.30))


def _sunvis(sg):
    return 1.0 if sg.TOD is None else sg.TOD["sun_vis"]


def _both(cv, base_alpha=1.0, glow_alpha=0.6):
    return ((cv.b, base_alpha), (cv.g, glow_alpha))


# ---------------------------------------------------------------------------
# Sky
# ---------------------------------------------------------------------------

def sky(sg, FX, env, b, g):
    """Right after the sky gradient: colour bands, bright stars, shooting star."""
    W, H, hz, s = env["W"], env["H"], env["horizon"], env["s"]
    if "sky" in FX:
        k = _hazef(sg)
        b.rectangle(0, hz - 0.32 * H, W, 0.32 * H)
        b.set_source(sg.v_gradient(hz - 0.32 * H, hz, [(0, sg.HAZE, 0.0), (0.55, sg.HAZE, 0.10 * k),
                                                       (1, sg.SUN_MID, 0.26 * k)]))
        b.fill()
    if "stars" in FX:
        st = 1.0 if sg.TOD is None else sg.TOD["stars"]
        rng = _rng(env, 101)
        for _ in range(int(22 * W / 7680) + 4):
            x, y = rng.uniform(0, W), rng.uniform(0.03, 0.55) * hz
            r, a = rng.uniform(12, 26) * s, rng.uniform(0.5, 0.95) * st
            if a < 0.03:
                continue
            for ctx, k in ((b, 1.0), (g, 0.6)):
                for dx, dy in ((1, 0), (0, 1)):
                    pat = cairo.LinearGradient(x - r * dx, y - r * dy, x + r * dx, y + r * dy)
                    pat.add_color_stop_rgba(0, 1, 1, 1, 0)
                    pat.add_color_stop_rgba(0.5, 1, 1, 1, a * k)
                    pat.add_color_stop_rgba(1, 1, 1, 1, 0)
                    ctx.set_source(pat)
                    ctx.set_line_width(1.6 * s)
                    ctx.move_to(x - r * dx, y - r * dy)
                    ctx.line_to(x + r * dx, y + r * dy)
                    ctx.stroke()
                ctx.set_source_rgba(1, 1, 1, a * k)
                ctx.arc(x, y, 2.4 * s, 0, 2 * math.pi)
                ctx.fill()
        # A shooting star: in the classic picture, and in the 23:00 and 03:00 frames
        hour = None if sg.TOD is None else sg.TOD["hour"]
        spot = (0.33, 0.08) if hour is None or abs(hour - 23) < 0.05 else \
               (0.10, 0.16) if abs(hour - 3) < 0.05 else None
        if spot and st > 0.5:
            x0, y0, length = spot[0] * W, spot[1] * H, 0.11 * H
            x1, y1 = x0 + length, y0 + 0.32 * length
            for ctx, k in ((b, 1.0), (g, 0.7)):
                pat = cairo.LinearGradient(x0, y0, x1, y1)
                pat.add_color_stop_rgba(0, 1, 1, 1, 0)
                pat.add_color_stop_rgba(1, 1, 0.95, 1, 0.9 * st * k)
                ctx.set_source(pat)
                ctx.set_line_width(3 * s)
                ctx.set_line_cap(cairo.LINE_CAP_ROUND)
                ctx.move_to(x0, y0)
                ctx.line_to(x1, y1)
                ctx.stroke()


def after_sun(sg, FX, env, b, g):
    """In front of the sun, behind the city: mountains and clouds."""
    W, H, hz, s = env["W"], env["H"], env["horizon"], env["s"]
    sun_x, sun_r = env["sun_x"], env["sun_r"]
    cv = sg.Canvas(b, g)

    if "mountain" in FX and env["theme"] in ("city", "drive"):
        rng = _rng(env, 303)
        pts, x, i = [], -0.1 * H, 0
        while x < W + 0.3 * H:
            gap = sg.smoothstep(0.08, 0.24, abs(x - sun_x) / W)   # leave the sun free
            hgt = rng.uniform(0.5, 1.0) * 0.40 * H * gap * (1.0 if i % 2 else 0.5)
            pts.append((x, hz - hgt))
            x += rng.uniform(0.13, 0.26) * H
            i += 1

        def body(c):
            c.move_to(pts[0][0], hz)
            for p in pts:
                c.line_to(*p)
            c.line_to(pts[-1][0], hz)
            c.close_path()
        cv.fill(body, sg.v_gradient(hz - 0.40 * H, hz, [(0, sg.hexc("#1c0c3e"), 1),
                                                       (1, sg.hexc("#0b0420"), 1)]))

        def facets(c):
            for k in range(1, len(pts) - 1):
                px, py = pts[k]
                for bx in ((pts[k - 1][0] + px) / 2, px, (px + pts[k + 1][0]) / 2):
                    c.move_to(px, py)
                    c.line_to(bx, hz)
            c.move_to(pts[0][0], hz - (hz - pts[0][1]) * 0.5)   # a contour halfway up
            for px, py in pts[1:]:
                c.line_to(px, hz - (hz - py) * 0.5)
        cv.stroke(facets, sg.h_gradient(W, sg.LINE_COLS, 0.38), 1.6 * s, glow_alpha=0.35)

        def ridge(c):
            c.move_to(*pts[0])
            for p in pts[1:]:
                c.line_to(*p)
        cv.stroke(ridge, sg.h_gradient(W, sg.LINE_COLS, 0.6), 2.4 * s, glow_alpha=0.5)

    if "sky" in FX:
        rng = _rng(env, 202)
        sunh = 0.35 if sg.TOD is None else sg.TOD["sun"]
        lit = sg.smoothstep(-1.3, 0.2, sunh)          # 0 at night .. 1 with the sun up
        pale = 0.6 * sg.smoothstep(0.4, 0.75, sunh)   # whiter under a high sun
        night = sg.hexc("#1c1238")
        low = sg.lerp_col(sg.lerp_col(night, sg.lerp_col(sg.HAZE, sg.SUN_MID, 0.55), lit),
                          (1, 0.9, 0.95), pale)
        top = sg.lerp_col(sg.lerp_col(sg.hexc("#140c2a"), sg.lerp_col(sg.hexc("#3a1560"), sg.HAZE, 0.35),
                                      lit), (0.85, 0.8, 0.95), pale)
        alpha = sg.lerp(0.30, 0.62, lit)
        for i in range(10):
            if i < 3:     # three of them cross the sun
                cx = sun_x + rng.uniform(-1.5, 1.5) * sun_r
                cy = hz - rng.uniform(0.15, 0.95) * sun_r
            else:
                cx, cy = rng.uniform(0, W), hz - rng.uniform(0.12, 0.40) * H
            length = rng.uniform(0.30, 0.85) * H * (0.6 if i < 3 else 1.0)
            n, t = rng.randint(2, 4), rng.uniform(0.007, 0.013) * H
            bars = []
            for j in range(n):
                bl = length * rng.uniform(0.45, 1.0)
                bars.append((cx - bl / 2 + rng.uniform(-0.2, 0.2) * length, cy + j * t * 1.25, bl))

            def cloud(c, bars=bars, t=t):
                for bx, by, bl in bars:
                    c.new_sub_path()
                    c.arc(bx + bl - t / 2, by + t / 2, t / 2, -math.pi / 2, math.pi / 2)
                    c.arc(bx + t / 2, by + t / 2, t / 2, math.pi / 2, 1.5 * math.pi)
                    c.close_path()
            cv.fill(cloud, sg.v_gradient(cy, cy + n * t * 1.25, [(0, top, alpha), (1, low, alpha)]),
                    glow=(0, 0, 0, 0.55))


# ---------------------------------------------------------------------------
# City
# ---------------------------------------------------------------------------

def between_layers(sg, FX, env, cv):
    """Between the far and the near skyline: a veil of mist over the far one."""
    if "haze" not in FX:
        return
    W, H, hz = env["W"], env["H"], env["horizon"]
    veil = sg.lerp_col(sg.SKY[3][1], sg.HAZE, 0.35)
    cv.fill(lambda c: c.rectangle(0, hz - 0.40 * H, W, 0.40 * H),
            sg.v_gradient(hz - 0.40 * H, hz, [(0, veil, 0.0), (0.5, veil, 0.22), (1, veil, 0.46)]),
            glow=(0, 0, 0, 0.3))


def after_city(sg, FX, env, cv, records):
    """On the finished skyline: neon signs, and a glow hugging the horizon."""
    W, H, hz, s = env["W"], env["H"], env["horizon"], env["s"]
    if "city" in FX and records:
        rng = _rng(env, 404)
        bright = sg.lerp(0.3, 1.0, _night(sg))
        colours = [sg.PINK, sg.CYAN, (1.0, 0.8, 0.3), sg.VIOLET]
        for layer, rects in records:
            if layer != 1:
                continue
            roll, kind, col = rng.random(), rng.randrange(3), rng.choice(colours)
            rx, ry, rw, rh = rects[0]
            if roll > 0.4 or rw < 0.055 * H or rh < 0.06 * H:
                continue
            src, glow = (*col, bright), (*col, bright * 0.9)
            if kind == 0:      # billboard on the roof
                tx, ty, tw, _ = rects[-1]
                bw, bh = tw * 0.75, 0.022 * H
                x0, y0 = tx + (tw - bw) / 2, ty - bh - 0.009 * H
                cv.stroke(lambda c: (c.move_to(x0 + bw * 0.2, ty), c.line_to(x0 + bw * 0.2, y0 + bh),
                                     c.move_to(x0 + bw * 0.8, ty), c.line_to(x0 + bw * 0.8, y0 + bh)),
                          (*sg.VIOLET, 0.7), 1.5 * s, glow_alpha=0.2)
                cv.fill(lambda c: c.rectangle(x0, y0, bw, bh), sg.hexc("#0a0316"))
                cv.stroke(lambda c: c.rectangle(x0, y0, bw, bh), src, 2.0 * s, glow_alpha=0.8)
                n = 4
                for k in range(n):
                    lw = bw / (n * 1.6)
                    cv.fill(lambda c, k=k: c.rectangle(x0 + bw * (k + 0.5) / n - lw / 2, y0 + bh * 0.3,
                                                       lw, bh * 0.4), src, glow=glow)
            elif kind == 1:    # vertical sign down the side
                w, h = 0.011 * H, min(0.55 * rh, 0.075 * H)
                x0, y0 = rx + rw - w - 0.006 * H, ry + 0.012 * H
                cv.fill(lambda c: c.rectangle(x0, y0, w, h), sg.hexc("#0a0316"))
                cv.stroke(lambda c: c.rectangle(x0, y0, w, h), src, 1.8 * s, glow_alpha=0.8)
                for k in range(4):
                    cv.fill(lambda c, k=k: c.rectangle(x0 + w * 0.25, y0 + h * (k + 0.3) / 4, w * 0.5,
                                                       h * 0.1), src, glow=glow)
            else:              # light strip under the roof line
                y0 = ry + 0.012 * H
                cv.stroke(lambda c: (c.move_to(rx + rw * 0.12, y0), c.line_to(rx + rw * 0.88, y0)),
                          src, 3.0 * s, glow_mult=3, glow_alpha=0.9)
    if "haze" in FX:
        k = _hazef(sg)
        band = sg.v_gradient(hz - 0.11 * H, hz, [(0, sg.HAZE, 0.0), (1, sg.HAZE, 0.42 * k)])
        cv.fill(lambda c: c.rectangle(0, hz - 0.11 * H, W, 0.11 * H), band,
                glow=sg.v_gradient(hz - 0.11 * H, hz, [(0, sg.HAZE, 0.0), (1, sg.HAZE, 0.2 * k)]))


# ---------------------------------------------------------------------------
# Ground
# ---------------------------------------------------------------------------

def _road(fl, inset=0.0):
    zs, z = [], 0.62
    while z < 40:
        zs.append(z)
        z *= 1.07
    rw = fl.corridor - inset
    left = [fl.proj(fl.xr(z) - rw, z, 0) for z in zs]
    right = [fl.proj(fl.xr(z) + rw, z, 0) for z in zs]

    def path(c):
        c.move_to(*left[0])
        for p in left[1:]:
            c.line_to(*p)
        for p in reversed(right):
            c.line_to(*p)
        c.close_path()
    return path


def ground(sg, FX, env, cv, fl):
    """On the finished floor, behind the car: mist, wet road, streetlights."""
    W, H, hz, s = env["W"], env["H"], env["horizon"], env["s"]
    sun_x, sun_r = env["sun_x"], env["sun_r"]
    has_road = fl.corridor > 0

    if "haze" in FX:
        col = sg.lerp_col(sg.SKY[3][1], sg.HAZE, 0.5)
        cv.fill(lambda c: c.rectangle(0, hz, W, 0.06 * H),
                sg.v_gradient(hz, hz + 0.06 * H, [(0, col, 0.38 * _hazef(sg)), (1, col, 0.0)]), glow=None)

    if "wet" in FX and has_road:
        sv = _sunvis(sg)
        sheen = sg.lerp_col(sg.SKY[3][1], sg.HAZE, 0.3)
        sun_col = sg.lerp_col(sg.SUN_MID, sg.SUN_BOTTOM, 0.4)
        hw = 0.6 * sun_r
        rng = _rng(env, 606)
        ripples = [(rng.uniform(0.02, 0.75) ** 1.3, rng.uniform(0.3, 0.9), rng.uniform(2.5, 6.0),
                    rng.uniform(-0.2, 0.2)) for _ in range(18)]
        road, inner1, inner2 = _road(fl), _road(fl, 0.14), _road(fl, 0.36)
        for ctx, k in _both(cv):
            ctx.save()
            ctx.new_path()
            road(ctx)
            ctx.clip()
            if ctx is cv.b:      # the sky's sheen on the asphalt
                ctx.set_source(sg.v_gradient(hz, H, [(0, sheen, 0.28), (0.5, sheen, 0.10), (1, sheen, 0.03)]))
                ctx.paint()
            if sv > 0.01:        # a column of sunlight down the road, broken into ripples
                across = cairo.LinearGradient(sun_x - hw, 0, sun_x + hw, 0)
                across.add_color_stop_rgba(0, *sun_col, 0)
                across.add_color_stop_rgba(0.5, *sun_col, 1)
                across.add_color_stop_rgba(1, *sun_col, 0)
                down = cairo.LinearGradient(0, hz, 0, hz + 0.8 * (H - hz))
                down.add_color_stop_rgba(0, 0, 0, 0, 0.6 * sv * k)
                down.add_color_stop_rgba(1, 0, 0, 0, 0)
                ctx.set_source(across)
                ctx.mask(down)
                for t, wide, thick, shift in ripples:
                    ctx.rectangle(sun_x - hw * wide + shift * hw, hz + (H - hz) * t, 2 * hw * wide, thick * s)
                    ctx.set_source_rgba(*sg.SUN_BOTTOM, 0.3 * sv * k * (1 - t))
                    ctx.fill()
            # The neon edges mirrored into the road
            ctx.set_fill_rule(cairo.FILL_RULE_EVEN_ODD)
            for inner, a in ((inner1, 0.20), (inner2, 0.11)):
                ctx.new_path()
                road(ctx)
                inner(ctx)
                ctx.set_source(sg.v_gradient(hz, H, [(0, sg.VIOLET, 0.0), (0.12, sg.VIOLET, a * 0.5 * k),
                                                     (1, sg.CYAN, a * k)]))
                ctx.fill()
            ctx.set_fill_rule(cairo.FILL_RULE_WINDING)
            if sg.CAR:           # long red streaks under the taillights
                d, w = CAR_AT["distance"], CAR_AT["width"]
                cx, by = fl.proj(fl.xr(d) + CAR_AT["lane"], d, 0)
                U = w * fl.F / d
                red = (1.0, 0.15, 0.3)
                for sx in (-1, 1):
                    x, half = cx + sx * 0.29 * U, 0.2 * U
                    across = cairo.LinearGradient(x - half, 0, x + half, 0)
                    across.add_color_stop_rgba(0, *red, 0)
                    across.add_color_stop_rgba(0.5, *red, 1)
                    across.add_color_stop_rgba(1, *red, 0)
                    down = cairo.LinearGradient(0, by, 0, by + 1.3 * U)
                    down.add_color_stop_rgba(0, 0, 0, 0, 0.6 * k)
                    down.add_color_stop_rgba(1, 0, 0, 0, 0)
                    ctx.set_source(across)
                    ctx.mask(down)
            ctx.restore()

    if "city" in FX and has_road:
        on = _night(sg)
        warm = (1.0, 0.86, 0.62)
        for Z in (25, 16, 10.5, 7, 4.8, 3.3, 2.3):
            X = fl.xr(Z) - (fl.corridor + 0.22)
            ppu = fl.F / Z
            foot, top, lamp = fl.proj(X, Z, 0), fl.proj(X, Z, 1.26), fl.proj(X + 0.45, Z, 1.33)
            if on > 0.02:        # pool of light on the road
                px, py = fl.proj(X + 0.65, Z, 0)
                rx, ry = 0.6 * ppu, max(2 * s, fl.F * (1 / (Z - 0.35) - 1 / (Z + 0.35)) / 2)
                pool = cairo.RadialGradient(0, 0, 0, 0, 0, 1)
                pool.set_matrix(cairo.Matrix(xx=1 / rx, yy=1 / ry, x0=-px / rx, y0=-py / ry))
                pool.add_color_stop_rgba(0, *warm, 0.22 * on)
                pool.add_color_stop_rgba(1, *warm, 0.0)
                cv.fill(lambda c: c.rectangle(px - rx, py - ry, 2 * rx, 2 * ry), pool, glow=pool)
            width = max(1.3 * s, 0.03 * ppu)
            cv.stroke(lambda c: (c.move_to(*foot), c.line_to(*top),
                                 c.curve_to(top[0], top[1] - 0.06 * ppu, lamp[0] - 0.2 * ppu, lamp[1],
                                            *lamp)),
                      sg.hexc("#1b1030"), width, glow_mult=1, glow_alpha=1)
            if on > 0.02:
                r = max(1.6 * s, 0.045 * ppu)
                halo = cairo.RadialGradient(*lamp, 0, *lamp, 9 * r)
                halo.add_color_stop_rgba(0, *warm, 0.30 * on)
                halo.add_color_stop_rgba(1, *warm, 0.0)
                cv.fill(lambda c: c.arc(*lamp, 9 * r, 0, 2 * math.pi), halo, glow=None)
                cv.fill(lambda c: c.arc(*lamp, r, 0, 2 * math.pi), (*warm, on), glow=(*warm, on))


# ---------------------------------------------------------------------------
# Foreground
# ---------------------------------------------------------------------------

def _palm(sg, cv, rng, bx, by, ppu, s):
    """One palm silhouette standing at (bx, by); ppu = pixels per world unit there."""
    h = rng.uniform(1.75, 2.35) * ppu
    lean = rng.uniform(-0.16, 0.16)
    tx, ty = bx + lean * h, by - h
    qx, qy = bx + lean * h * 0.15, by - h * 0.55     # control point: a gentle bend
    dark = sg.hexc("#07030d")

    def at(t):
        return ((1 - t) ** 2 * bx + 2 * t * (1 - t) * qx + t * t * tx,
                (1 - t) ** 2 * by + 2 * t * (1 - t) * qy + t * t * ty)
    steps = [at(k / 12) for k in range(13)]
    widths = [sg.lerp(0.085, 0.04, k / 12) * ppu for k in range(13)]

    def trunk(c):
        c.move_to(steps[0][0] - widths[0] / 2, steps[0][1])
        for (x, y), w in zip(steps[1:], widths[1:]):
            c.line_to(x - w / 2, y)
        for (x, y), w in zip(reversed(steps), reversed(widths)):
            c.line_to(x + w / 2, y)
        c.close_path()
    cv.fill(trunk, dark)
    rim = sg.lerp_col(sg.VIOLET, sg.PINK, 0.5)
    cv.stroke(lambda c: (c.move_to(steps[0][0] + widths[0] / 2, steps[0][1]),
                         [c.line_to(x + w / 2, y) for (x, y), w in zip(steps[1:], widths[1:])]),
              (*rim, 0.4), max(1.0, 1.3 * s), glow_alpha=0.15)

    n = 10
    spines, leaflets = [], []
    for i in range(n):
        a = math.radians(sg.lerp(-35, 215, i / (n - 1)) + rng.uniform(-8, 8))
        L = 0.62 * ppu * rng.uniform(0.85, 1.12)
        ex = tx + L * math.cos(a)
        ey = ty - L * math.sin(a) + 0.5 * L * (1 - 0.6 * abs(math.sin(a)))   # droop
        cxp, cyp = tx + 0.55 * L * math.cos(a), ty - 0.55 * L * math.sin(a) - 0.22 * L
        spines.append((cxp, cyp, ex, ey))
        for k in range(1, 15):
            t = k / 15
            px = (1 - t) ** 2 * tx + 2 * t * (1 - t) * cxp + t * t * ex
            py = (1 - t) ** 2 * ty + 2 * t * (1 - t) * cyp + t * t * ey
            ll = 0.2 * L * math.sin(math.pi * t) ** 0.6
            lean_x = 0.35 * ll * (1 if math.cos(a) >= 0 else -1)
            leaflets.append((px, py, px + lean_x, py + ll))

    def fronds(c):
        for cxp, cyp, ex, ey in spines:
            c.move_to(tx, ty)
            c.curve_to(tx + (cxp - tx) * 2 / 3, ty + (cyp - ty) * 2 / 3,
                       ex + (cxp - ex) * 2 / 3, ey + (cyp - ey) * 2 / 3, ex, ey)
    cv.stroke(fronds, dark, max(1.2 * s, 0.035 * ppu), glow_mult=1, glow_alpha=1)

    def leaves(c):
        for x0, y0, x1, y1 in leaflets:
            c.move_to(x0, y0)
            c.line_to(x1, y1)
    cv.stroke(leaves, dark, max(1.0 * s, 0.022 * ppu), glow_mult=1, glow_alpha=1)
    cv.fill(lambda c: c.arc(tx, ty, 0.06 * ppu, 0, 2 * math.pi), dark)


def front(sg, FX, env, cv, fl):
    """In front of everything: palm silhouettes."""
    if "palms" not in FX or fl.corridor <= 0:
        return
    W, s = env["W"], env["s"]
    rng = _rng(env, 505)
    spots = [(fl.xr(Z) + fl.corridor + off, Z) for Z, off in
             ((11.0, 0.6), (7.0, 0.75), (4.6, 0.6), (3.0, 0.8), (2.05, 0.7))]
    # Groups at the far left and right, clear of the seam between the screens
    for frac, Z in ((0.30, 2.6), (0.105, 2.0), (0.17, 1.45), (0.965, 1.5)):
        spots.append(((frac * W - fl.vp) * Z / fl.F, Z))
    for X, Z in sorted(spots, key=lambda p: -p[1]):       # far ones first
        bx, by = fl.proj(X, Z)
        _palm(sg, cv, rng, bx, by, fl.F / Z, s)


# ---------------------------------------------------------------------------
# Finish
# ---------------------------------------------------------------------------

def _shift_x(band, dx):
    """Shift a band dx pixels sideways without wrap-around: the uncovered
    columns repeat the band's own edge column. (ImageChops.offset wraps, which
    put the right edge's red on the left edge and the left edge's blue on the
    right.)"""
    W, H = band.size
    out = ImageChops.offset(band, dx, 0)
    if dx > 0:
        out.paste(band.crop((0, 0, 1, H)).resize((min(dx, W), H), Image.NEAREST), (0, 0))
    elif dx < 0:
        n = min(-dx, W)
        out.paste(band.crop((W - 1, 0, W, H)).resize((n, H), Image.NEAREST), (W - n, 0))
    return out


def post(sg, FX, env, img):
    """On the finished picture: colour grade, colour fringe, scanlines, vignette."""
    W, H, s = env["W"], env["H"], env["s"]
    if "teal" in FX:
        r, g, b = img.split()
        lift = lambda amount: (lambda v: int(min(255, v + amount * (1 - v / 255) ** 2)))
        r = r.point(lambda v: int(v * (0.90 + 0.10 * v / 255)))
        img = Image.merge("RGB", (r, g.point(lift(9)), b.point(lift(15))))
    if "retro" in FX:
        shift = max(1, round(2 * s))
        r, g, b = img.split()
        img = Image.merge("RGB", (_shift_x(r, shift), g, _shift_x(b, -shift)))
        # Vignette and scanlines in one multiply
        vig = Image.radial_gradient("L").resize((W, H), Image.BILINEAR)
        vig = vig.point(lambda v: int(255 * (1 - 0.28 * (v / 255) ** 2)))
        pitch = max(2, round(4 * s))
        lines = Image.new("L", (1, H))
        lines.putdata([222 if y % pitch == pitch - 1 else 255 for y in range(H)])
        mult = ImageChops.multiply(vig, lines.resize((W, H), Image.NEAREST))
        img = ImageChops.multiply(img, Image.merge("RGB", (mult, mult, mult)))
    return img
