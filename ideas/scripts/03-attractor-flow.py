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

# ---- 03: flow lines through an attractor-style vector field ----
#   dx = sin(a*y) - cos(b*x),  dy = sin(c*x) - cos(d*y)
random.seed(3)
A_, B_, C_, D_ = 1.25, 0.85, 1.05, 1.65
SCALE, OX, OY = 150.0, 1.3, 0.4          # px per unit, domain offset
sin, cos, hypot = math.sin, math.cos, math.hypot

STOPS = [hexc(c) for c in ("1a2bd0", "1e9bff", "25f0e6", "b06bff", "ff2d95", "ff9a3c", "ffe9a8")]
surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
ctx = cairo.Context(surf)
ctx.set_operator(cairo.OPERATOR_ADD)
ctx.set_line_cap(cairo.LINE_CAP_BUTT); ctx.set_line_join(cairo.LINE_JOIN_ROUND)

STEP, CH, NST = 3.0 / SCALE, 4, 260

def trace(u, v, sgn):
    pts = [(u, v, 0.0)]
    for _ in range(NST):
        fx = sin(A_ * v) - cos(B_ * u); fy = sin(C_ * u) - cos(D_ * v)
        sp = hypot(fx, fy)
        if sp < 0.04:
            break
        # midpoint step, unit speed, so lines neither stall nor overshoot
        um = u + sgn * fx / sp * STEP * 0.5; vm = v + sgn * fy / sp * STEP * 0.5
        fx = sin(A_ * vm) - cos(B_ * um); fy = sin(C_ * um) - cos(D_ * vm)
        s2 = hypot(fx, fy) or 1e-9
        u += sgn * fx / s2 * STEP; v += sgn * fy / s2 * STEP
        pts.append((u, v, sp))
        if abs((u - OX) * SCALE) > W / 2 + 150 or abs((v - OY) * SCALE) > H / 2 + 150:
            break
    return pts

cols, rows = 110, 44
for i in range(cols):
    for j in range(rows):
        px = (i + random.random()) / cols * W; py = (j + random.random()) / rows * H
        u0 = (px - W / 2) / SCALE + OX; v0 = (py - H / 2) / SCALE + OY
        back = trace(u0, v0, -1.0)
        pts = back[::-1] + trace(u0, v0, 1.0)[1:]
        m = len(pts)
        if m < 12:
            continue
        thick = random.random() < 0.1
        ctx.set_line_width(random.uniform(2.0, 3.0) if thick else random.uniform(0.8, 1.4))
        al = random.uniform(0.18, 0.4)
        jit = random.uniform(-0.06, 0.06)
        for s in range(0, m - 1, CH):
            seg = pts[s:s + CH + 1]
            sp = seg[len(seg) // 2][2]
            taper = min(1.0, math.sin(math.pi * (s + CH / 2) / m) * 1.8)
            r, g, b = pal(STOPS, sp / 2.6 + jit)
            ctx.set_source_rgba(r, g, b, al * max(0.0, taper))
            ctx.move_to((seg[0][0] - OX) * SCALE + W / 2, (seg[0][1] - OY) * SCALE + H / 2)
            for q in seg[1:]:
                ctx.line_to((q[0] - OX) * SCALE + W / 2, (q[1] - OY) * SCALE + H / 2)
            ctx.stroke()

lines = surf2img(surf)
img = lowres_rgb(lambda u, v: (0.016, 0.018 + 0.01 * u, 0.050 + 0.03 * v))
img = ImageChops.screen(img, lines)
img = glow(img, lines, radius=8, gain=0.85)
finish(img, "03-attractor-flow.jpg")
