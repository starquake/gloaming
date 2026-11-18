#!/usr/bin/env python3
"""Uptime garden: neon plants that grow while the machine stays up.
Preview strip: growth stage runs left to right (1 hour, 1 day, 1 week, 1 month); a lantern marks the real uptime."""
import cairo, math, os, random, time
from PIL import Image, ImageFilter, ImageChops

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/12-uptime-garden.jpg")
FONT = "Noto Sans Mono"


# ---------- shared drawing helpers ----------
class Canvas:
    def __init__(self):
        self.s = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
        self.c = cairo.Context(self.s)
        self.gs = cairo.ImageSurface(cairo.FORMAT_RGB24, W // 4, H // 4)
        self.g = cairo.Context(self.gs)
        self.g.scale(0.25, 0.25)
        for c in (self.c, self.g):
            c.set_line_cap(cairo.LINE_CAP_ROUND)
            c.set_line_join(cairo.LINE_JOIN_ROUND)

    def both(self):
        return (self.c, self.g)

    def line(self, pts, col, w=2.0, a=1.0, glow=1.0, close=False):
        for c in self.both():
            isg = c is self.g
            if isg and glow <= 0:
                continue
            c.set_source_rgba(col[0], col[1], col[2], min(1, a * glow) if isg else a)
            c.set_line_width(max(w * 1.6, 5) if isg else w)
            c.move_to(*pts[0])
            for p in pts[1:]:
                c.line_to(*p)
            if close:
                c.close_path()
            c.stroke()

    def mask(self, pathfn, col, a=1.0):
        """Opaque-ish fill on the picture; the same shape darkens the glow layer."""
        for c in self.both():
            pathfn(c)
            if c is self.g:
                c.set_source_rgba(0, 0, 0, a)
            else:
                c.set_source_rgba(col[0], col[1], col[2], a)
            c.fill()

    def text(self, x, y, s, size=20, col=(0.8, 0.85, 1.0), a=0.6):
        c = self.c
        c.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
        c.set_font_size(size)
        c.set_source_rgba(col[0], col[1], col[2], a)
        c.move_to(x, y)
        c.show_text(s)


def to_pil(surf):
    return Image.frombuffer("RGBA", (surf.get_width(), surf.get_height()), bytes(surf.get_data()),
                            "raw", "BGRA", surf.get_stride(), 1).convert("RGB")


def finish(cv, path, gain=1.6):
    img = to_pil(cv.s)
    g = to_pil(cv.gs)
    g = ImageChops.add(g.filter(ImageFilter.GaussianBlur(1.6)), g.filter(ImageFilter.GaussianBlur(9)))
    g = g.point(lambda v: min(255, int(v * gain))).resize((W, H), Image.BICUBIC)
    img = ImageChops.screen(img, g)
    noise = Image.effect_noise((W, H), 26).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), 0.3)
    assert img.size == (3840, 1080)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, quality=92)



# ---------- data ----------
def uptime_s():
    return float(open("/proc/uptime").read().split()[0])


def fmt_up(s):
    d, r = divmod(int(s), 86400)
    h, r = divmod(r, 3600)
    return ("%dd %dh" % (d, h)) if d else ("%dh %dm" % (h, r // 60))


# growth stage: 0 = 1 hour, 1 = 1 day, 2 = 1 week, 3 = 1 month (log-interpolated in between)
ANCH = [(1.0, 0.0), (24.0, 1.0), (168.0, 2.0), (720.0, 3.0)]
XA, XB = 480.0, 960.0   # stage s sits at x = XA + XB * s


def stage_of_hours(hrs):
    hrs = max(hrs, 0.05)
    for (h0, s0), (h1, s1) in zip(ANCH, ANCH[1:]):
        if hrs <= h1 or h1 == ANCH[-1][0]:
            return s0 + (math.log(hrs) - math.log(h0)) / (math.log(h1) - math.log(h0)) * (s1 - s0)


def stage_at(x):
    return (x - XA) / XB


SIZE = [(-0.6, 12), (0, 34), (1, 150), (2, 400), (3, 760), (3.6, 840)]


def size_at(s):
    s = max(SIZE[0][0], min(SIZE[-1][0], s))
    for (a, va), (b, vb) in zip(SIZE, SIZE[1:]):
        if s <= b:
            t = (s - a) / (b - a)
            return va * (vb / va) ** t
    return SIZE[-1][1]


def ground(x):
    return 925 + 14 * math.sin(x / 310.0) + 7 * math.sin(x / 97.0 + 1) - 18 * (x / W)


SCHEMES = [((1.0, 0.15, 0.7), (0.2, 1.0, 0.95)), ((0.6, 0.25, 1.0), (0.55, 1.0, 0.35)),
           ((1.0, 0.45, 0.15), (1.0, 0.35, 0.8)), ((0.2, 0.45, 1.0), (0.4, 1.0, 0.75))]
BLOOM = [(1.0, 0.85, 0.3), (1.0, 0.4, 0.75), (1.0, 1.0, 1.0), (1.0, 0.55, 0.2)]


def lerp(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


def dot(cv, x, y, r, col, a=1.0, glow=1.0):
    for c in cv.both():
        c.arc(x, y, r if c is cv.c else max(r * 1.5, 5), 0, 2 * math.pi)
        c.set_source_rgba(col[0], col[1], col[2], a if c is cv.c else min(1, a * glow))
        c.fill()


def sprout(cv, rnd, x, y, h, col):
    lean = rnd.uniform(-0.25, 0.25)
    tx, ty = x + math.sin(lean) * h, y - math.cos(lean) * h
    cv.line([(x, y), (tx, ty)], col, 2.2, 0.95, 0.7)
    for sg in (-1, 1):
        l = h * rnd.uniform(0.45, 0.7)
        for c in cv.both():
            c.move_to(tx, ty)
            c.curve_to(tx + sg * l * 0.3, ty - l * 0.6, tx + sg * l, ty - l * 0.6, tx + sg * l, ty - l * 0.1)
            c.curve_to(tx + sg * l * 0.7, ty + l * 0.25, tx + sg * l * 0.2, ty + l * 0.1, tx, ty)
            c.set_source_rgba(col[0], col[1], col[2], 0.85 if c is cv.c else 0.5)
            c.set_line_width(2 if c is cv.c else 5); c.stroke()


def tree(cv, rnd, x, y, s, mult, scheme):
    h = size_at(s) * mult
    D = max(1, min(10, int(round(1.2 + s * 3.0))))
    if D <= 1 or h < 45:
        sprout(cv, rnd, x, y, max(h, 14), scheme[1]); return
    ratio = 0.77
    L0 = h / sum(ratio ** i for i in range(D)) * 1.25
    trunk, tip = scheme
    segs, tips = [], []

    def br(x, y, ang, ln, d):
        ang += rnd.uniform(-0.10, 0.10)
        mx = x + math.sin(ang - 0.08) * ln * 0.5; my = y - math.cos(ang - 0.08) * ln * 0.5
        x2 = x + math.sin(ang) * ln; y2 = y - math.cos(ang) * ln
        segs.append((d, x, y, mx, my, x2, y2))
        if d <= 1:
            tips.append((x2, y2)); return
        sp = rnd.uniform(0.28, 0.58)
        k = rnd.uniform(0.35, 0.65)
        br(x2, y2, ang - sp * k * 2, ln * rnd.uniform(0.68, 0.84), d - 1)
        br(x2, y2, ang + sp * (1 - k) * 2, ln * rnd.uniform(0.68, 0.84), d - 1)
        if d > 3 and rnd.random() < 0.28:
            br(x2, y2, ang + rnd.uniform(-0.2, 0.2), ln * 0.62, d - 2)

    br(x, y + 4, rnd.uniform(-0.08, 0.08), L0, D)
    # roots, dim, under the ground
    if D >= 4:
        def root(x, y, ang, ln, d):
            x2 = x + math.sin(ang) * ln; y2 = y + math.cos(ang) * ln * 0.55
            cv.line([(x, y), (x2, y2)], lerp(trunk, (1, 0.6, 0.2), 0.5), 1.2 + d * 0.9, 0.35, 0.15)
            if d > 1:
                root(x2, y2, ang - rnd.uniform(0.3, 0.8), ln * 0.75, d - 1)
                root(x2, y2, ang + rnd.uniform(0.3, 0.8), ln * 0.75, d - 1)
        for a0 in (-0.9, 0.0, 0.9):
            root(x, y + 4, a0 + rnd.uniform(-0.2, 0.2), L0 * 0.32, min(4, D - 3))
    segs.sort(key=lambda sg: -sg[0])
    for d, x1, y1, mx, my, x2, y2 in segs:
        t = (d - 1) / max(1, D - 1)
        col = lerp(tip, trunk, t ** 0.8)
        w = 1.5 + (t ** 1.4) * D * 1.7
        cv.line([(x1, y1), (mx, my), (x2, y2)], col, w, 0.6 + 0.4 * t, 0.10 + 0.55 * t)
    # leaves / blossoms
    if D >= 3:
        bl = rnd.choice(BLOOM)
        pb = max(0.0, min(0.5, (s - 1.6) * 0.3)) * min(1.0, 260.0 / len(tips))
        for tx, ty in tips:
            if rnd.random() < pb:
                dot(cv, tx + rnd.uniform(-4, 4), ty + rnd.uniform(-4, 4), rnd.uniform(2.5, 5.0), bl, 0.95, 0.5)
            elif rnd.random() < 0.5:
                dot(cv, tx, ty, rnd.uniform(1.5, 2.6), tip, 0.8, 0.25)


def fern(cv, rnd, x, y, s, mult, col):
    h = size_at(s) * mult
    if h < 26:
        sprout(cv, rnd, x, y, max(h, 12), col); return
    n = int(3 + min(9, s * 3))
    for i in range(n):
        a = (i / (n - 1) - 0.5) * 2.0 + rnd.uniform(-0.15, 0.15)
        l = h * rnd.uniform(0.6, 1.0)
        pts = []
        for j in range(11):
            t = j / 10
            ang = a * (0.35 + 1.0 * t)
            pts.append((x + math.sin(ang) * l * t, y - math.cos(ang * 0.8) * l * t * (1 - 0.25 * t * abs(a))))
        cv.line(pts, col, 2.4, 0.9, 0.22)
        if h > 70:   # leaflets
            for j in range(3, 10):
                px, py = pts[j]
                dx, dy = pts[j][0] - pts[j - 1][0], pts[j][1] - pts[j - 1][1]
                ll = l * 0.09 * (1.1 - j / 10)
                for sg in (-1, 1):
                    cv.line([(px, py), (px + dx * 0.5 - sg * dy * ll / 6, py + dy * 0.5 + sg * dx * ll / 6)], col, 1.6, 0.7, 0.15)


def flower(cv, rnd, x, y, s, mult, col):
    h = size_at(s) * mult
    if h < 30:
        sprout(cv, rnd, x, y, max(h, 12), (0.4, 1.0, 0.6)); return
    lean = rnd.uniform(-0.3, 0.3)
    pts = [(x + math.sin(lean * t) * h * t, y - h * t) for t in [i / 8 for i in range(9)]]
    cv.line(pts, (0.3, 1.0, 0.6), 2.4, 0.9, 0.4)
    tx, ty = pts[-1]
    r = min(26, 6 + h * 0.07)
    n = rnd.choice((5, 6, 8))
    for i in range(n):
        a = i / n * 2 * math.pi + lean
        for c in cv.both():
            c.save(); c.translate(tx + math.cos(a) * r * 0.75, ty + math.sin(a) * r * 0.75); c.rotate(a)
            c.scale(1, 0.45); c.arc(0, 0, r * 0.75, 0, 2 * math.pi); c.restore()
            c.set_source_rgba(col[0], col[1], col[2], 0.9 if c is cv.c else 0.6)
            c.set_line_width(2 if c is cv.c else 5); c.stroke()
    dot(cv, tx, ty, r * 0.28, (1, 1, 0.8), 1, 1)


def main():
    t0 = time.time()
    up = uptime_s()
    rnd = random.Random(2026)
    cv = Canvas()
    c = cv.c

    # sky: deep night on the left, warmer dusk glow where the garden is old
    g = cairo.LinearGradient(0, 0, 0, H)
    g.add_color_stop_rgb(0, 0.01, 0.015, 0.06)
    g.add_color_stop_rgb(0.7, 0.03, 0.05, 0.16)
    g.add_color_stop_rgb(0.87, 0.10, 0.07, 0.26)
    c.set_source(g); c.paint()
    hg = cairo.LinearGradient(0, 0, W, 0)
    hg.add_color_stop_rgba(0, 0, 0.1, 0.25, 0.0)
    hg.add_color_stop_rgba(1, 0.55, 0.08, 0.45, 0.33)
    c.set_source(hg); c.paint()
    for _ in range(900):
        sx = rnd.uniform(0, W); sy = rnd.uniform(0, 820)
        c.set_source_rgba(0.85, 0.9, 1, rnd.uniform(0.15, 0.9) * (1 - sy / 900))
        c.arc(sx, sy, rnd.uniform(0.8, 2.2), 0, 7); c.fill()
    # crescent moon over the young (empty) end
    mx, my, mr = 700, 270, 88
    for cc in cv.both():
        cc.push_group()
        cc.arc(mx, my, mr, 0, 2 * math.pi); cc.set_source_rgb(0.75, 0.95, 1.0); cc.fill()
        cc.set_operator(cairo.OPERATOR_CLEAR); cc.arc(mx + 38, my - 22, mr * 0.92, 0, 2 * math.pi); cc.fill()
        cc.set_operator(cairo.OPERATOR_OVER)
        cc.pop_group_to_source(); cc.paint_with_alpha(1.0 if cc is c else 0.7)
    # far hills
    for k, (base, amp, col) in enumerate(((800, 60, (0.25, 0.3, 0.9)), (850, 40, (0.6, 0.25, 0.9)))):
        pts = [(x, base - amp * (0.5 + 0.5 * math.sin(x / (420.0 - 110 * k) + k * 2)) - 22 * math.sin(x / 130.0 + k)) for x in range(0, W + 1, 16)]
        cv.mask(lambda cc: (cc.move_to(0, H), [cc.line_to(*p) for p in pts], cc.line_to(W, H), cc.close_path()),
                (0.025 + 0.01 * k, 0.03, 0.10 + 0.02 * k))
        cv.line(pts, col, 2, 0.45, 0.25)

    # ground
    gpts = [(x, ground(x)) for x in range(0, W + 1, 12)]
    cv.mask(lambda cc: (cc.move_to(0, H), [cc.line_to(*p) for p in gpts], cc.line_to(W, H), cc.close_path()),
            (0.02, 0.012, 0.05))
    for i in range(1, 7):
        cv.line([(x, y + i * i * 3.6 + 5 * math.sin(x / 140.0 + i * 1.7)) for x, y in gpts[::2]],
                (0.45, 0.2, 0.8), 1.5, 0.3 - i * 0.035, 0.1)

    # plants: trees at the back, undergrowth in front
    trees = []
    x = 60.0
    while x < W - 40:
        s = stage_at(x)
        trees.append((x, rnd.uniform(0.55, 1.0)))
        x += rnd.uniform(0.8, 1.25) * (120 + 150 * max(0, s))
    trees = [(tx, m) for tx, m in trees if abs(tx - 3130) > 230 and abs(tx - W / 2) > 150]
    trees.append((3130.0, 1.12))                 # hero tree, away from the monitor seam
    trees.sort(key=lambda t: t[1])
    for i, (tx, m) in enumerate(trees):
        tree(cv, rnd, tx, ground(tx), stage_at(tx), m, SCHEMES[i % len(SCHEMES)])
    cv.line(gpts, (0.3, 1.0, 0.7), 3, 0.95, 0.9)
    x = 20.0
    while x < W:
        s = stage_at(x)
        kind = rnd.random()
        if kind < 0.5:
            fern(cv, rnd, x, ground(x) + 2, s, rnd.uniform(0.10, 0.26) + 0.12 * (s < 1), rnd.choice(((0.3, 1.0, 0.55), (0.2, 0.95, 0.9), (0.6, 1.0, 0.3))))
        elif kind < 0.85:
            flower(cv, rnd, x, ground(x) + 2, s, rnd.uniform(0.10, 0.24) + 0.15 * (s < 1), rnd.choice(BLOOM))
        else:
            sprout(cv, rnd, x, ground(x) + 2, rnd.uniform(14, 30), (0.5, 1.0, 0.6))
        x += rnd.uniform(28, 70)

    # fireflies: more of them as the garden ages
    for _ in range(420):
        fx = W * rnd.random() ** 0.55
        s = stage_at(fx)
        if s < 0.2 and rnd.random() < 0.8:
            continue
        top = size_at(s) * 1.05
        fy = ground(fx) - rnd.uniform(10, max(40, top))
        dot(cv, fx, fy, rnd.uniform(1.6, 3.2), rnd.choice(((1, 1, 0.5), (0.6, 1, 0.8), (1, 0.7, 0.9))), 0.9, 0.9)

    # stage ticks and the real "now" lantern
    for hrs, lab in ((1, "1 hour"), (24, "1 day"), (168, "1 week"), (720, "1 month")):
        tx = XA + XB * stage_of_hours(hrs)
        cv.line([(tx, H - 62), (tx, H - 50)], (0.8, 0.85, 1), 2, 0.5, 0.0)
        c.select_font_face(FONT); c.set_font_size(18)
        cv.text(tx - c.text_extents(lab).x_advance / 2, H - 26, lab, 18, (0.8, 0.88, 1.0), 0.55)
    nx = max(40, min(W - 40, XA + XB * stage_of_hours(up / 3600)))
    ny = ground(nx)
    cv.line([(nx, ny + 2), (nx, ny - 64)], (1, 0.85, 0.4), 3, 1, 0.6)
    for cc in cv.both():
        cc.rectangle(nx - 9, ny - 90, 18, 26)
        cc.set_source_rgba(1, 0.8, 0.3, 1 if cc is c else 1); cc.fill()
    dot(cv, nx, ny - 77, 4, (1, 1, 0.9), 1, 1)
    cv.line([(nx, H - 96), (nx, H - 50)], (1, 0.85, 0.4), 2, 0.7, 0.2)
    lab = "now: up %s" % fmt_up(up)
    c.set_font_size(18)
    cv.text(nx + 12, H - 60, lab, 18, (1, 0.9, 0.55), 0.85)

    cv.text(28, 40, "uptime garden   it grows while the machine stays up   (strip = simulated stages, lantern = real uptime %s)" % fmt_up(up),
            18, (0.8, 0.88, 1.0), 0.55)
    finish(cv, OUT, gain=1.6)
    print("saved", OUT, "%.1fs" % (time.time() - t0), "uptime", fmt_up(up), "now x", int(nx))


if __name__ == "__main__":
    main()
