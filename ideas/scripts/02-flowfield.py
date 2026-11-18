#!/usr/bin/env python3
# Standalone wallpaper-concept preview (3840x1080). Needs only pycairo + Pillow.
import math, random, os, array, time
import cairo
from PIL import Image, ImageFilter, ImageChops

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/")
T0 = time.time()

def hexc(s):
    s = s.lstrip('#')
    return tuple(int(s[i:i + 2], 16) / 255 for i in (0, 2, 4))

def pal(stops, t):
    t = max(0.0, min(1.0, t)) * (len(stops) - 1)
    i = min(int(t), len(stops) - 2)
    f = t - i
    a, b = stops[i], stops[i + 1]
    return (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f)

def surf2img(s):
    return Image.frombuffer("RGB", (s.get_width(), s.get_height()), bytes(s.get_data()),
                            "raw", "BGRX", s.get_stride(), 1)

def lowres_rgb(fn, gw=96, gh=27):
    """fn(u,v)->(r,g,b) in 0..1, evaluated on a tiny grid and upscaled smoothly."""
    px = []
    for j in range(gh):
        for i in range(gw):
            c = fn(i / (gw - 1), j / (gh - 1))
            px.append(tuple(max(0, min(255, int(k * 255))) for k in c))
    im = Image.new("RGB", (gw, gh))
    im.putdata(px)
    return im.resize((W, H), Image.BICUBIC)

def glow(img, src=None, radius=8, gain=1.0):
    src = src or img
    small = src.resize((W // 4, H // 4), Image.BILINEAR).filter(ImageFilter.GaussianBlur(radius))
    big = small.resize((W, H), Image.BICUBIC)
    if gain != 1.0:
        big = big.point(lambda v: min(255, int(v * gain)))
    return ImageChops.screen(img, big)

def finish(img, name, grain=0.3):
    noise = Image.effect_noise((W, H), 22).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), grain)
    os.makedirs(OUT, exist_ok=True)
    img.save(OUT + name, quality=92, subsampling=0)
    bands = list(img.convert("L").resize((16, 1), Image.BOX).tobytes())
    print(name, img.size, "bands", bands, "%.1fs" % (time.time() - T0))

# ---- 02: flow field — long thin lines following a smooth value-noise angle field ----
random.seed(2)
GN = 64
grid = [[random.random() for _ in range(GN)] for _ in range(GN)]

def vnoise(x, y):
    xi = math.floor(x); yi = math.floor(y)
    fx = x - xi; fy = y - yi
    fx = fx * fx * (3 - 2 * fx); fy = fy * fy * (3 - 2 * fy)
    r0 = grid[yi % GN]; r1 = grid[(yi + 1) % GN]
    a = xi % GN; b = (xi + 1) % GN
    return (r0[a] + (r0[b] - r0[a]) * fx) * (1 - fy) + (r1[a] + (r1[b] - r1[a]) * fx) * fy

def angle(x, y):
    n = vnoise(x / 620, y / 620) + 0.45 * vnoise(x / 260 + 17.3, y / 260 + 9.1)
    return (n / 1.45 - 0.5) * math.tau * 1.7

STOPS = [hexc(c) for c in ("2b1bd6", "8a2be2", "ff2d95", "ff7a45", "ffd166", "25f0e6", "1e7bff")]

surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
ctx = cairo.Context(surf)
ctx.set_operator(cairo.OPERATOR_ADD)
ctx.set_line_cap(cairo.LINE_CAP_BUTT); ctx.set_line_join(cairo.LINE_JOIN_ROUND)

STEP, CH = 5.0, 16
cols, rows = 96, 38
seeds = [((i + random.random()) / cols * (W + 600) - 300, (j + random.random()) / rows * (H + 400) - 200)
         for i in range(cols) for j in range(rows)]
random.shuffle(seeds)
for x, y in seeds:
    n = random.randint(140, 420)
    pts = [(x, y)]
    for _ in range(n):
        a = angle(x, y)
        x += math.cos(a) * STEP; y += math.sin(a) * STEP
        pts.append((x, y))
        if x < -400 or x > W + 400 or y < -300 or y > H + 300:
            break
    thick = random.random() < 0.15
    lw = random.uniform(2.2, 3.4) if thick else random.uniform(0.9, 1.6)
    al = random.uniform(0.25, 0.5) if thick else random.uniform(0.3, 0.7)
    jit = random.uniform(-0.09, 0.09)
    ctx.set_line_width(lw)
    m = len(pts)
    for s in range(0, m - 1, CH):
        seg = pts[s:s + CH + 1]
        px, py = seg[0]
        t = (vnoise(px / 1100 + 40.5, py / 1100 + 80.2) - 0.5) * 1.9 + 0.5 + jit
        u = (s + CH / 2) / m
        taper = min(1.0, math.sin(math.pi * min(1, max(0, u))) * 1.6)
        r, g, b = pal(STOPS, t)
        ctx.set_source_rgba(r, g, b, al * taper)
        ctx.move_to(*seg[0])
        for p in seg[1:]:
            ctx.line_to(*p)
        ctx.stroke()

lines = surf2img(surf)
img = lowres_rgb(lambda u, v: (0.030 + 0.025 * v, 0.018, 0.060 + 0.03 * (1 - v)))
img = ImageChops.screen(img, lines)
img = glow(img, lines, radius=7, gain=0.8)
finish(img, "02-flowfield.jpg")
