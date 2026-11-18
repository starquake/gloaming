#!/usr/bin/env python3
"""Preview 13: today's calendar as a landscape (road through the working day).
All data is made-up sample data. Output: 3840x1080 JPEG."""
import cairo, math, random, os
from PIL import Image, ImageFilter, ImageChops

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/13-calendar-road.jpg")
random.seed(13)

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
T0, T1 = 8 * 60, 16 * 60 + 30


def tx(hhmm):
    h, m = hhmm.split(":")
    return (int(h) * 60 + int(m) - T0) / (T1 - T0) * W      # strictly linear


MEETINGS = [  # (label, start, end, colour)
    ("Stand-up 09:15", "09:15", "09:30", "#2de2e6"),
    ("Refinement 10:00-11:00", "10:00", "11:00", "#ff3cc7"),
    ("Lunch", "12:30", "13:00", "#ffb347"),
    ("1-on-1 14:30", "14:30", "15:00", "#a47bff"),
    ("Sprint demo 15:30-16:15", "15:30", "16:15", "#ff5e7a"),
]
NOW = "11:20"

HZ = 620
RY0, RY1 = 800, 884          # far / near edge of the road
SUNX = 0.705 * W

# ---------- sky ----------
sky(HZ, [(0, "#06031a"), (0.4, "#160a3a"), (0.7, "#4a1466"), (0.9, "#c92f7c"), (1, "#ff8a3c")])
stars(700, 430)
sun(SUNX, 520, 235, HZ)

# distant jagged range
pts = [(0, HZ)]
x, y = 0, 60
while x < W:
    pts.append((x, HZ - y))
    x += random.uniform(40, 110)
    y = max(18, min(120, y + random.uniform(-45, 45)))
pts += [(W, HZ - y), (W, HZ)]
c.new_path(); poly(pts, True)(c)
c.set_source_rgb(*rgb("#1c0a3a")); c.fill()
g.new_path(); poly(pts, True)(g); g.set_source_rgb(0, 0, 0); g.fill()
neon(poly(pts[1:-1]), rgb("#ff4fd8"), 1.4, 0.45, 0.6)

# ---------- ground + grid ----------
lg = cairo.LinearGradient(0, HZ, 0, H)
lg.add_color_stop_rgb(0, *rgb("#2a0a44"))
lg.add_color_stop_rgb(0.25, *rgb("#12052a"))
lg.add_color_stop_rgb(1, *rgb("#04020c"))
c.set_source(lg); c.rectangle(0, HZ, W, H - HZ); c.fill()
GRID = rgb("#ff2bd6")
for i in range(1, 15):
    yy = HZ + (H - HZ) * (i / 14) ** 2.1
    neon(poly([(0, yy), (W, yy)]), GRID, 1.6, 0.25 + 0.3 * i / 14, 0.5)
for k in range(-40, 41):
    xb = SUNX + k * 210
    neon(poly([(SUNX + k * 14, HZ), (SUNX + (xb - SUNX) * 2.2, H)]), GRID, 1.4, 0.33, 0.5)
neon(poly([(0, HZ), (W, HZ)]), rgb("#ffd0a0"), 2.5, 0.9, 1.0)

# ---------- meeting hills on the horizon (width = duration) ----------
def hill(x0, x1, col):
    w = x1 - x0
    h = min(250, 95 + w * 0.36)
    cx = (x0 + x1) / 2

    def outline(s, n=48):
        return [(cx + (w / 2) * s * math.cos(math.pi * (1 - t / n)),
                 HZ - h * math.sin(math.pi * t / n) ** 1.6) for t in range(n + 1)]
    o = outline(1)
    c.new_path(); poly(o, True)(c)
    lg = cairo.LinearGradient(0, HZ - h, 0, HZ)
    lg.add_color_stop_rgb(0, *[v * 0.28 for v in col])
    lg.add_color_stop_rgb(1, *rgb("#12052a"))
    c.set_source(lg); c.fill()
    for s in (0.66, 0.33, 0.0, -0.33, -0.66):                 # meridians
        neon(poly(outline(s)[:25] if s else [(cx, HZ), (cx, HZ - h)]), col, 1.3, 0.45, 0.5)
    for f in (0.25, 0.5, 0.75):                               # contour lines
        t = math.asin(f ** (1 / 1.6)) / math.pi
        xa = (w / 2) * math.cos(math.pi * t)
        neon(poly([(cx - xa, HZ - h * f), (cx + xa, HZ - h * f)]), col, 1.2, 0.4, 0.5)
    neon(poly(o), col, 3.0, 1.0, 1.0)
    return h


for label, a, b, col in MEETINGS:
    col = rgb(col)
    x0, x1 = tx(a), tx(b)
    h = hill(x0, x1, col)
    text(label, (x0 + x1) / 2, HZ - h - 20, 21, (1, 1, 1), 0.92, gk=0.35)

# ---------- the road ----------
c.rectangle(0, RY0, W, RY1 - RY0)
lg = cairo.LinearGradient(0, RY0, 0, RY1)
lg.add_color_stop_rgb(0, *rgb("#0b0618")); lg.add_color_stop_rgb(1, *rgb("#150a2a"))
c.set_source(lg); c.fill()
CY = rgb("#2de2e6")
neon(poly([(0, RY0), (W, RY0)]), CY, 2.2, 0.85)
neon(poly([(0, RY1), (W, RY1)]), CY, 3.2, 1.0)
ym = (RY0 + RY1) / 2 + 2
NOWX = tx(NOW)
x = 10
while x < W:
    a = 0.35 if x < NOWX else 0.95                            # road already driven is dimmer
    neon(poly([(x, ym), (x + 46, ym)]), rgb("#fff3c4"), 3.0, a, 0.8)
    x += 94

# hour posts
for hh in range(8, 17):
    for mm in ((0, 30) if hh == 16 else (0,)):
        xx = tx(f"{hh}:{mm:02d}")
        xx = min(max(xx, 4), W - 4)
        neon(poly([(xx, RY1), (xx, RY1 + 16)]), CY, 2, 0.8)
        anchor = "l" if xx < 50 else ("r" if xx > W - 50 else "c")
        text(f"{hh:02d}:{mm:02d}", xx + (6 if anchor == "l" else -6 if anchor == "r" else 0),
             RY1 + 40, 17, CY, 0.7, anchor, gk=0.3)

# ---------- gates: a neon box-tunnel over the road, as long as the meeting ----------
GH = 118
DX = 26        # slight shear so the tunnel reads as 3D


def gate(x0, x1, col, front):
    fy, ny = RY0, RY1
    ft, nt = fy - GH, ny - GH
    if not front:
        # roof + far frame
        c.new_path(); poly([(x0 + DX, ft), (x1 + DX, ft), (x1, nt), (x0, nt)], True)(c)
        c.set_source_rgba(*col, 0.16); c.fill()
        neon(poly([(x0 + DX, fy), (x0 + DX, ft), (x1 + DX, ft), (x1 + DX, fy)]), col, 2.2, 0.75)
        n = max(1, round((x1 - x0) / 37.65))                  # one rib per 5 minutes
        for i in range(1, n):
            xx = x0 + (x1 - x0) * i / n
            neon(poly([(xx + DX, ft), (xx, nt)]), col, 1.5, 0.6, 0.6)
    else:
        c.new_path(); poly([(x0, ny), (x0, nt), (x1, nt), (x1, ny)], True)(c)
        c.set_source_rgba(*col, 0.07); c.fill()
        neon(poly([(x0, ny), (x0, nt), (x1, nt), (x1, ny)]), col, 4.0, 1.0, 1.0)
        neon(poly([(x0, nt), (x0 + DX, ft)]), col, 2.2, 0.8)
        neon(poly([(x1, nt), (x1 + DX, ft)]), col, 2.2, 0.8)


for label, a, b, col in MEETINGS:
    gate(tx(a), tx(b), rgb(col), False)

# ---------- the car at "now" ----------
def car(x, y, s=1.25):
    P = [(0, -12), (3, -27), (28, -31), (54, -46), (94, -46), (120, -29), (148, -23), (154, -11), (0, -11)]
    P = [(x + (px - 77) * s, y + py * s) for px, py in P]
    # tail-light trail
    for off, a in ((-22, 0.8), (-30, 0.5)):
        lgc = cairo.LinearGradient(x - 620, 0, x - 90, 0)
        lgc.add_color_stop_rgba(0, 1, 0.1, 0.3, 0)
        lgc.add_color_stop_rgba(1, 1, 0.1, 0.3, a)
        for ctx in (c, g):
            ctx.set_source(lgc); ctx.set_line_width(3)
            ctx.move_to(x - 620, y + off * s); ctx.line_to(x - 92, y + off * s); ctx.stroke()
    # headlight cone
    lgc = cairo.LinearGradient(x + 90, 0, x + 560, 0)
    lgc.add_color_stop_rgba(0, 1, 0.95, 0.7, 0.55)
    lgc.add_color_stop_rgba(1, 1, 0.95, 0.7, 0)
    for ctx in (c, g):
        ctx.set_source(lgc)
        ctx.move_to(x + 92, y - 24 * s); ctx.line_to(x + 560, y - 62); ctx.line_to(x + 560, y + 8)
        ctx.close_path(); ctx.fill()
    c.new_path(); poly(P, True)(c); c.set_source_rgb(*rgb("#0a0418")); c.fill()
    neon(poly(P, True), rgb("#ffffff"), 2.6, 1.0, 1.0)
    neon(poly([(x - 20 * s, y - 31 * s), (x - 20 * s + 22 * s, y - 43 * s), (x + 14 * s, y - 43 * s), (x + 36 * s, y - 30 * s)]),
         rgb("#2de2e6"), 2, 0.9)
    for wx in (-45, 43):
        c.new_path(); c.arc(x + wx * s, y - 9 * s, 12 * s, 0, 7); c.set_source_rgb(0.02, 0.01, 0.05); c.fill()
        neon(lambda ctx, wx=wx: ctx.arc(x + wx * s, y - 9 * s, 12 * s, 0, 7), rgb("#ff3cc7"), 2.6, 1.0)
    for ctx in (c, g):
        ctx.set_source_rgb(1, 0.15, 0.3); ctx.rectangle(x - 77 * s, y - 27 * s, 5, 10); ctx.fill()
        ctx.set_source_rgb(1, 1, 0.8); ctx.rectangle(x + 73 * s, y - 24 * s, 6, 8); ctx.fill()


car(NOWX, RY1 - 8)
text(NOW, NOWX, RY1 - 8 - 78, 20, (1, 1, 1), 0.95, bold=True)

for label, a, b, col in MEETINGS:
    gate(tx(a), tx(b), rgb(col), True)

finish(OUT)
