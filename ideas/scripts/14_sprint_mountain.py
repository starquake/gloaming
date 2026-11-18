#!/usr/bin/env python3
"""Preview 14: the sprint as a wireframe mountain.
All data is made-up sample data. Output: 3840x1080 JPEG."""
import cairo, math, random, os
from PIL import Image, ImageFilter, ImageChops

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/14-sprint-mountain.jpg")
random.seed(14)

# ---------- helpers (copied into every script; no shared module) ----------
base = cairo.ImageSurface(cairo.FORMAT_ARGB32, W, H)
glow = cairo.ImageSurface(cairo.FORMAT_ARGB32, W, H)
c = cairo.Context(base)
g = cairo.Context(glow)
g.set_source_rgb(0, 0, 0)
g.paint()
FONT = "Adwaita Mono"


def rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))


def poly(pts, close=False):
    def f(ctx):
        ctx.move_to(*pts[0])
        for p in pts[1:]:
            ctx.line_to(*p)
        if close:
            ctx.close_path()
    return f


def neon(path, col, w=3.0, a=1.0, gk=1.0):
    """Stroke a path on the picture and on the glow layer."""
    for ctx, aa, ww in ((c, a, w), (g, min(1, a * gk), w * 1.8)):
        ctx.new_path()
        path(ctx)
        ctx.set_source_rgba(*col, aa)
        ctx.set_line_width(ww)
        ctx.set_line_join(cairo.LINE_JOIN_ROUND)
        ctx.stroke()


def text(s, x, y, size, col, a=1.0, anchor="c", gk=0.5, bold=False):
    for ctx, aa in ((c, a), (g, a * gk)):
        ctx.select_font_face(FONT, cairo.FONT_SLANT_NORMAL,
                             cairo.FONT_WEIGHT_BOLD if bold else cairo.FONT_WEIGHT_NORMAL)
        ctx.set_font_size(size)
        ext = ctx.text_extents(s)
        xx = x - ext.x_advance / 2 if anchor == "c" else (x - ext.x_advance if anchor == "r" else x)
        ctx.move_to(xx, y)
        ctx.set_source_rgba(*col, aa)
        ctx.show_text(s)


def to_pil(s):
    return Image.frombuffer("RGBA", (W, H), bytes(s.get_data()), "raw", "BGRA", 0, 1).convert("RGB")


def finish(out, grain=0.3):
    img = to_pil(base)
    small = to_pil(glow).reduce(4)
    b1 = small.filter(ImageFilter.GaussianBlur(4)).resize((W, H), Image.BILINEAR)
    b2 = small.filter(ImageFilter.GaussianBlur(16)).resize((W, H), Image.BILINEAR).point(lambda v: v * 0.7)
    img = ImageChops.screen(ImageChops.screen(img, b1), b2)
    n = Image.effect_noise((W, H), 36)
    ov = ImageChops.overlay(img, Image.merge("RGB", (n, n, n)))
    img = Image.blend(img, ov, grain)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    img.save(out, quality=90)
    print("saved", out, img.size)


def sky(hz, stops):
    lg = cairo.LinearGradient(0, 0, 0, hz)
    for p, col in stops:
        lg.add_color_stop_rgb(p, *rgb(col))
    c.set_source(lg)
    c.rectangle(0, 0, W, hz + 1)
    c.fill()


def stars(n, ymax):
    for _ in range(n):
        x, y = random.uniform(0, W), random.uniform(0, ymax) ** 1.0
        r = random.choice((0.7, 0.9, 1.2, 1.8))
        a = random.uniform(0.25, 0.95) * (1 - y / ymax * 0.7)
        for ctx in (c, g):
            ctx.set_source_rgba(1, 0.95, 1, a)
            ctx.arc(x, y, r, 0, 7)
            ctx.fill()


def sun(cx, cy, r, hz, top="#ffe86b", bot="#ff2e88"):
    rg = cairo.RadialGradient(cx, cy, r * 0.8, cx, cy, r * 2.6)
    rg.add_color_stop_rgba(0, 1, 0.45, 0.4, 0.45)
    rg.add_color_stop_rgba(1, 1, 0.3, 0.6, 0)
    c.set_source(rg)
    c.rectangle(0, 0, W, hz)
    c.fill()
    for ctx, a in ((c, 1.0), (g, 0.55)):
        ctx.save()
        ctx.new_path()
        y = cy - r
        ctx.rectangle(cx - r, y, 2 * r, r * 0.95)       # solid top part
        y = cy - r * 0.05
        gap = r * 0.035
        band = r * 0.16
        while y < min(cy + r, hz):
            y += gap
            ctx.rectangle(cx - r, y, 2 * r, band)
            y += band
            gap *= 1.35
            band *= 0.86
        ctx.clip()
        ctx.rectangle(0, 0, W, hz)
        ctx.clip()
        lg = cairo.LinearGradient(0, cy - r, 0, cy + r)
        lg.add_color_stop_rgba(0, *rgb(top), a)
        lg.add_color_stop_rgba(1, *rgb(bot), a)
        ctx.set_source(lg)
        ctx.arc(cx, cy, r, 0, 7)
        ctx.fill()
        ctx.restore()


# ---------- sample data ----------
TICKETS = ["TKT-101", "TKT-102", "TKT-103", "TKT-104", "TKT-105", "TKT-106",
           "TKT-107", "TKT-108", "TKT-109", "TKT-110"]
DONE = 6                 # tickets finished
PROGRESS = 0.62          # climber position along the path
DAY, DAYS = 6, 10

HZ = 800
PX = 0.672 * W           # summit, well away from the monitor seam
MAG, CY, YEL = rgb("#ff3cc7"), rgb("#2de2e6"), rgb("#ffe86b")

# ---------- sky ----------
sky(HZ, [(0, "#05031a"), (0.45, "#140a3a"), (0.72, "#431466"), (0.9, "#c12f7c"), (1, "#ff8a3c")])
stars(900, 600)
sun(0.2 * W, HZ - 150, 215, HZ)

# distant ranges
for shade, amp, a in (("#2a0e4e", 190, 0.35), ("#1b0a3a", 120, 0.5)):
    pts = [(0, HZ)]
    x, y = 0, amp * 0.5
    while x < W:
        pts.append((x, HZ - y))
        x += random.uniform(50, 130)
        y = max(20, min(amp, y + random.uniform(-55, 55)))
    pts += [(W, HZ - y), (W, HZ)]
    c.new_path(); poly(pts, True)(c); c.set_source_rgb(*rgb(shade)); c.fill()
    g.new_path(); poly(pts, True)(g); g.set_source_rgb(0, 0, 0); g.fill()
    neon(poly(pts[1:-1]), MAG, 1.3, a, 0.5)

# ---------- ground ----------
lg = cairo.LinearGradient(0, HZ, 0, H)
lg.add_color_stop_rgb(0, *rgb("#2a0a44")); lg.add_color_stop_rgb(0.3, *rgb("#12052a")); lg.add_color_stop_rgb(1, *rgb("#04020c"))
c.set_source(lg); c.rectangle(0, HZ, W, H - HZ); c.fill()
for i in range(1, 11):
    yy = HZ + (H - HZ) * (i / 10) ** 2.0
    neon(poly([(0, yy), (W, yy)]), MAG, 1.6, 0.25 + 0.35 * i / 10, 0.5)
for k in range(-45, 46):
    neon(poly([(W / 2 + k * 30, HZ), (W / 2 + k * 30 * 9, H)]), MAG, 1.4, 0.35, 0.5)
neon(poly([(0, HZ), (W, HZ)]), rgb("#ffd0a0"), 2.5, 0.9)

# ---------- the wireframe mountain ----------
def profile(x):
    d = x - PX
    main = 655 * max(0.0, 1 - abs(d) / (1750 if d < 0 else 1150)) ** 1.35
    d2 = x - 0.43 * W
    sh = 330 * max(0.0, 1 - abs(d2) / 620) ** 1.2
    d3 = x - 0.9 * W
    s3 = 300 * max(0.0, 1 - abs(d3) / 520) ** 1.2
    return max(main, sh, s3)


N, J = 78, 9
XL, XR = 700, W + 60
jx = [random.uniform(-14, 14) for _ in range(N + 1)]
jh = [[random.uniform(0.9, 1.08) for _ in range(N + 1)] for _ in range(J + 1)]
peak_i = min(range(N + 1), key=lambda i: abs(XL + (XR - XL) * i / N - PX))
jx[peak_i] = PX - (XL + (XR - XL) * peak_i / N)
jh[0][peak_i] = 1.0


def P(i, j):
    x = XL + (XR - XL) * i / N + jx[i] + j * 5 * math.sin(i * 1.7)
    f = (1 - j / J) ** 1.25
    return (x, HZ + 62 * (j / J) - profile(x) * f * (jh[j][i] if j else jh[0][i]))


sil = [P(i, 0) for i in range(N + 1)]
c.new_path(); poly([(XL, HZ + 62)] + sil + [(XR, HZ + 62)], True)(c)
lg = cairo.LinearGradient(0, HZ - 655, 0, HZ + 62)
lg.add_color_stop_rgb(0, *rgb("#1d1648")); lg.add_color_stop_rgb(0.5, *rgb("#150a34")); lg.add_color_stop_rgb(1, *rgb("#0b0420"))
c.set_source(lg); c.fill()


def hcol(y):                         # cyan snow cap -> magenta foot
    t = max(0.0, min(1.0, (HZ - y) / 655))
    t = t ** 1.5
    return tuple(MAG[k] * (1 - t) + CY[k] * t for k in range(3))


for j in range(J + 1):
    for i in range(N + 1):
        p = P(i, j)
        col = hcol(p[1])
        if i < N:
            q = P(i + 1, j)
            if j == 0:
                neon(poly([p, q]), col, 3.0, 1.0)
            elif p[1] < HZ + 55 or q[1] < HZ + 55:
                neon(poly([p, q]), col, 1.3, 0.5, 0.45)
        if j < J:
            q = P(i, j + 1)
            if abs(p[1] - q[1]) > 3:
                neon(poly([p, q]), col, 1.3, 0.5, 0.45)
            if i < N:
                q = P(i + 1, j + 1) if (i + j) % 2 else None
                if q and abs(p[1] - q[1]) > 3:
                    neon(poly([p, q]), col, 1.0, 0.32, 0.4)

# ---------- the route ----------
SUMMIT = P(peak_i, 0)
CAMP = (430, HZ + 118)
route = [CAMP, (760, HZ + 100), (1050, HZ + 78)]
K = 15
for k in range(1, K + 1):
    t = k / K
    side = 1 if k % 2 else -1
    x = 1050 + (PX - 1050) * t ** 1.15 + side * 120 * (1 - t) ** 0.6 * (0.35 if k == 1 else 1)
    f = t ** 1.05
    y = HZ + 62 * (1 - t) - f * 0.93 * profile(x) if k < K else SUMMIT[1]
    route.append((x, y) if k < K else SUMMIT)
seg = [math.dist(route[i], route[i + 1]) for i in range(len(route) - 1)]
TOT = sum(seg)


def at(fr):
    d = fr * TOT
    for i, s in enumerate(seg):
        if d <= s or i == len(seg) - 1:
            u = min(1, d / s)
            a, b = route[i], route[i + 1]
            return (a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u), i
        d -= s


cp, ci = at(PROGRESS)
done_pts = route[:ci + 1] + [cp]
todo_pts = [cp] + route[ci + 1:]
for ctx in (c, g):
    ctx.set_dash([10, 12])
neon(poly(todo_pts), rgb("#ffffff"), 2.2, 0.45, 0.3)
for ctx in (c, g):
    ctx.set_dash([])
neon(poly(done_pts), YEL, 4.0, 1.0, 1.0)

for n, key in enumerate(TICKETS, 1):
    (x, y), _ = at(n / len(TICKETS) * 0.985 if n < len(TICKETS) else 1.0)
    done = n <= DONE
    if n == len(TICKETS):
        continue                                   # the last ticket is the summit flag
    c.new_path(); c.arc(x, y, 9, 0, 7); c.set_source_rgb(*rgb("#0b0420")); c.fill()
    if done:
        for ctx in (c, g):
            ctx.new_path(); ctx.arc(x, y, 6.5, 0, 7); ctx.set_source_rgb(*YEL); ctx.fill()
        neon(lambda ctx: ctx.arc(x, y, 11, 0, 7), YEL, 2, 0.9)
    else:
        neon(lambda ctx: ctx.arc(x, y, 8, 0, 7), rgb("#ffffff"), 1.8, 0.55, 0.3)
    text(key, x + 18, y + 22, 15, YEL if done else (1, 1, 1), 0.85 if done else 0.45, "l", gk=0.2)

# summit flag = sprint goal
sx, sy = SUMMIT
neon(poly([(sx, sy), (sx, sy - 62)]), rgb("#ffffff"), 2.5, 1)
for ctx in (c, g):
    ctx.new_path(); poly([(sx, sy - 62), (sx + 44, sy - 50), (sx, sy - 36)], True)(ctx)
    ctx.set_source_rgba(*rgb("#ff5e7a"), 0.55 if ctx is c else 0.3); ctx.fill()
neon(poly([(sx, sy - 62), (sx + 44, sy - 50), (sx, sy - 36)]), rgb("#ff5e7a"), 2, 0.8)
text("sprint goal", sx + 58, sy - 44, 21, (1, 1, 1), 0.9, "l", gk=0.3)
text(TICKETS[-1], sx + 58, sy - 20, 15, (1, 1, 1), 0.45, "l", gk=0.2)

# climber
x, y = cp
W_ = rgb("#ffffff")
neon(lambda ctx: ctx.arc(x + 3, y - 39, 6, 0, 7), W_, 2.4, 1)
neon(poly([(x + 2, y - 33), (x - 1, y - 14)]), W_, 2.8, 1)                    # body
neon(poly([(x - 1, y - 14), (x - 9, y)]), W_, 2.6, 1)                        # legs
neon(poly([(x - 1, y - 14), (x + 9, y - 6), (x + 10, y + 2)]), W_, 2.6, 1)
neon(poly([(x + 1, y - 28), (x + 14, y - 24), (x + 22, y - 34)]), W_, 2.4, 1)  # arm
neon(poly([(x + 22, y - 50), (x + 22, y + 2)]), CY, 2, 0.9)                  # pole
c.new_path(); c.rectangle(x - 10, y - 32, 8, 15); c.set_source_rgb(*rgb("#ff5e7a")); c.fill()  # rucksack
text("you are here", x - 30, y - 30, 15, (1, 1, 1), 0.7, "r", gk=0.2)

# base camp
bx, by = CAMP
for dx, s, col in ((-70, 1.0, CY), (-10, 1.35, rgb("#ffb347")), (62, 0.9, CY)):
    T = [(bx + dx - 30 * s, by), (bx + dx, by - 42 * s), (bx + dx + 30 * s, by)]
    c.new_path(); poly(T, True)(c); c.set_source_rgb(*rgb("#0b0420")); c.fill()
    neon(poly(T, True), col, 2.4, 1)
    neon(poly([(bx + dx, by - 42 * s), (bx + dx - 4 * s, by)]), col, 1.5, 0.7)
neon(poly([(bx + 110, by), (bx + 110, by - 70)]), W_, 2, 0.9)
for ctx in (c, g):
    ctx.new_path(); poly([(bx + 110, by - 70), (bx + 142, by - 61), (bx + 110, by - 52)], True)(ctx)
    ctx.set_source_rgb(*CY); ctx.fill()
text("base camp", bx - 100, by + 34, 19, (1, 1, 1), 0.85, "l", gk=0.3)
text(f"sprint 48  ·  day {DAY}/{DAYS}  ·  {DONE}/{len(TICKETS)} done", bx - 100, by + 60, 15, CY, 0.75, "l", gk=0.2)

finish(OUT)
