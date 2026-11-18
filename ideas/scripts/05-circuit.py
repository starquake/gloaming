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

# ---- 05: neon circuit board / metro map: traces on a 24px grid, 0/45/90 degrees only ----
# (grid router with occupancy; it is decoration, not a real netlist)
random.seed(5)
P = 24
GX, GY = W // P, H // P                      # nodes 0..GX, 0..GY
DIRS = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]
occ, cross = set(), set()
COLS = [hexc(c) for c in ("00e5ff", "ff2d95", "9d5cff", "ffb020", "2dffb3", "3d7bff")]
RAMP = [hexc(c) for c in ("00e5ff", "3d7bff", "9d5cff", "ff2d95", "9d5cff", "3d7bff", "00e5ff", "2dffb3")]
def pick(x, y):
    """Colour drifts slowly across the board; ~12% amber/mint accents."""
    if random.random() < 0.12:
        return random.choice((COLS[3], COLS[4]))
    return pal(RAMP, x / GX + 0.10 * math.sin(y / 7.0) + random.uniform(-0.07, 0.07))

def can(x, y, d):
    dx, dy = DIRS[d]
    if (x + dx, y + dy) in occ:
        return False
    if dx and dy and (2 * x + dx, 2 * y + dy) in cross:
        return False
    return True

def walk(x, y, d, script, extra):
    """Follow script [(dir,len),...] then roam; returns list of nodes (occupancy is claimed)."""
    if (x, y) in occ:
        return None
    path = [(x, y)]; occ.add((x, y)); cr = []
    plan = [dd % 8 for dd, l in script for _ in range(l)]
    i, run, total = 0, 0, len(plan) + extra
    while i < total:
        want = d
        if i < len(plan):
            want = plan[i]
            if (want - d) % 8 not in (0, 1, 7):
                plan = []; want = d
        elif run >= 3 and random.random() < 0.09:
            want = (d + random.choice((-1, 1))) % 8
        alts = [(d + 1) % 8, (d - 1) % 8]
        random.shuffle(alts)
        nd = next((c for c in [want, d] + alts if can(x, y, c)), None)
        if nd is None:
            break
        dx, dy = DIRS[nd]
        if dx and dy:
            cross.add((2 * x + dx, 2 * y + dy)); cr.append((2 * x + dx, 2 * y + dy))
        x += dx; y += dy
        path.append((x, y)); occ.add((x, y))
        run = run + 1 if nd == d else 0
        d = nd; i += 1
        if x < 0 or x > GX or y < 0 or y > GY:
            break
    if len(path) < 4:
        for n in path: occ.discard(n)
        for c in cr: cross.discard(c)
        return None
    return path

def bundle(starts, h, u, col):
    """Parallel lanes: starts ordered along lane vector u, all heading h (orthogonal)."""
    n = len(starts)
    s = random.choice((-1, 1))
    L0, D, long_ = random.randint(2, 6), random.randint(2, 7), random.randint(5, 26)
    mode = random.choice(("jog", "turn", "turn", "straight"))
    dg = DIRS[(h + s) % 8]
    toward = dg[0] * u[0] + dg[1] * u[1] > 0
    out = []
    for i, (x, y) in enumerate(starts):
        if mode == "jog":
            sc = [(h, L0), (h + s, D), (h, long_)]
        elif mode == "turn":
            stag = (n - 1 - i) if toward else i
            sc = [(h, L0), (h + s, D + stag), (h + 2 * s, long_)]
        else:
            sc = [(h, L0 + long_)]
        p = walk(x, y, h, sc, random.randint(0, 22))
        if p:
            out.append(p)
    return out

traces = []   # (path, colour, brightness, from_chip)
chips = []
# chips first: spread over the width, none straddling the monitor seam (node column GX/2)
slots = [8, 30, 52, 88, 108, 128, 146]
for cx0 in slots:
    w, h = random.randint(7, 12), random.randint(4, 8)
    cx = max(3, min(GX - w - 3, cx0 + random.randint(-4, 4)))
    if cx <= GX // 2 <= cx + w or abs(cx - GX // 2) < 3 or abs(cx + w - GX // 2) < 3:
        cx = GX // 2 + 5
    cy = random.randint(6, GY - h - 6)
    chips.append((cx, cy, w, h, pal(RAMP, (cx + w / 2) / GX)))
    for x in range(cx, cx + w + 1):
        for y in range(cy, cy + h + 1):
            occ.add((x, y))
for cx, cy, w, h, col in chips:
    sides = [([(cx + i, cy - 1) for i in range(1, w)], 6, (1, 0)),
             ([(cx + i, cy + h + 1) for i in range(1, w)], 2, (1, 0)),
             ([(cx - 1, cy + i) for i in range(1, h)], 4, (0, 1)),
             ([(cx + w + 1, cy + i) for i in range(1, h)], 0, (0, 1))]
    for starts, hd, u in sides:
        # split each side into two or three sub-buses with their own colour
        k = 0
        while k < len(starts):
            n = random.randint(2, 5)
            c = pick(*starts[k])
            for p in bundle(starts[k:k + n], hd, u, c):
                traces.append((p, c, random.uniform(0.75, 1.0), True))
            k += n

# free buses to fill the board evenly: stratified over 16 column bands
BANDS = 16
for rnd in range(40):
    for b in range(BANDS):
        x = random.randint(b * GX // BANDS, (b + 1) * GX // BANDS)
        y = random.randint(0, GY)
        c = pick(x, y); br = random.choice((0.4, 0.55, 0.8, 1.0, 1.0))
        if random.random() < 0.75:
            hd = random.choice((0, 2, 4, 6, 0, 4))
            ux, uy = DIRS[(hd + 2) % 8]
            n = random.choice((1, 2, 2, 3, 3, 4, 5))
            starts = [(x + ux * i, y + uy * i) for i in range(n)]
            for p in bundle(starts, hd, (ux, uy), c):
                traces.append((p, c, br, False))
        else:
            hd = random.choice((1, 3, 5, 7))
            ux, uy = DIRS[(hd + 1) % 8]
            for i in range(random.randint(1, 4)):
                p = walk(x + ux * i, y + uy * i, hd, [(hd, random.randint(4, 14))], random.randint(4, 30))
                if p:
                    traces.append((p, c, br, False))
band_occ = [0] * BANDS
for (x, y) in occ:
    if 0 <= x < GX: band_occ[x * BANDS // GX] += 1
print("traces", len(traces), "occupancy per band", [round(v / (GX / BANDS * (GY + 1)), 2) for v in band_occ])

# ---------- drawing ----------
surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)      # picture
gsurf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)     # glow source
ctx, g = cairo.Context(surf), cairo.Context(gsurf)
BG = (0.022, 0.028, 0.060)
ctx.set_source_rgb(*BG); ctx.paint()
ctx.set_source_rgba(0.45, 0.55, 1.0, 0.10)
for x in range(GX + 1):
    for y in range(GY + 1):
        ctx.rectangle(x * P - 1, y * P - 1, 2, 2)
ctx.fill()
for c in (ctx, g):
    c.set_line_cap(cairo.LINE_CAP_ROUND); c.set_line_join(cairo.LINE_JOIN_ROUND)

def poly(c, path):
    c.move_to(path[0][0] * P, path[0][1] * P)
    for x, y in path[1:]:
        c.line_to(x * P, y * P)

for path, col, br, chip in traces:
    r, gg, b = (k * br for k in col)
    poly(g, path); g.set_source_rgb(r, gg, b); g.set_line_width(5); g.stroke()
    poly(ctx, path); ctx.set_source_rgb(r * 0.9, gg * 0.9, b * 0.9); ctx.set_line_width(4.2); ctx.stroke()
    poly(ctx, path); ctx.set_source_rgba(1, 1, 1, 0.55 * br); ctx.set_line_width(1.3); ctx.stroke()
for path, col, br, chip in traces:
    r, gg, b = (k * br for k in col)
    ends = [path[-1]] if chip else [path[0], path[-1]]
    for (x, y) in ends:
        if 0 <= x <= GX and 0 <= y <= GY:
            ctx.arc(x * P, y * P, 7.5, 0, math.tau); ctx.set_source_rgb(*BG); ctx.fill_preserve()
            ctx.set_source_rgb(r, gg, b); ctx.set_line_width(3.2); ctx.stroke()
            g.arc(x * P, y * P, 8, 0, math.tau); g.set_source_rgb(r, gg, b); g.fill()
    # a few "stations" on straight stretches
    for k in range(2, len(path) - 2):
        if random.random() < 0.035 and path[k + 1][0] - path[k][0] == path[k][0] - path[k - 1][0] \
                and path[k + 1][1] - path[k][1] == path[k][1] - path[k - 1][1]:
            x, y = path[k]
            ctx.arc(x * P, y * P, 5.2, 0, math.tau); ctx.set_source_rgb(0.96, 0.98, 1); ctx.fill_preserve()
            ctx.set_source_rgb(r, gg, b); ctx.set_line_width(2); ctx.stroke()

def rrect(c, x, y, w, h, r):
    c.new_sub_path()
    c.arc(x + w - r, y + r, r, -math.pi / 2, 0); c.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    c.arc(x + r, y + h - r, r, math.pi / 2, math.pi); c.arc(x + r, y + r, r, math.pi, 1.5 * math.pi)
    c.close_path()

for cx, cy, w, h, col in chips:
    x0, y0, ww, hh = cx * P - 8, cy * P - 8, w * P + 16, h * P + 16
    # pin stubs
    ctx.set_source_rgb(0.75, 0.8, 0.9)
    for i in range(1, w):
        ctx.rectangle((cx + i) * P - 4, y0 - 12, 8, 14); ctx.rectangle((cx + i) * P - 4, y0 + hh - 2, 8, 14)
    for i in range(1, h):
        ctx.rectangle(x0 - 12, (cy + i) * P - 4, 14, 8); ctx.rectangle(x0 + ww - 2, (cy + i) * P - 4, 14, 8)
    ctx.fill()
    rrect(ctx, x0, y0, ww, hh, 10); ctx.set_source_rgb(0.035, 0.042, 0.085); ctx.fill_preserve()
    ctx.set_source_rgb(*col); ctx.set_line_width(3); ctx.stroke()
    rrect(g, x0, y0, ww, hh, 10); g.set_source_rgb(*col); g.set_line_width(6); g.stroke()
    rrect(ctx, x0 + 14, y0 + 14, ww - 28, hh - 28, 5); ctx.set_source_rgba(*col, 0.28); ctx.set_line_width(1.5); ctx.stroke()
    ctx.arc(x0 + 30, y0 + 30, 6, 0, math.tau); ctx.set_source_rgba(*col, 0.8); ctx.fill()
    ctx.set_source_rgba(*col, 0.35)
    for k in range(3):
        ctx.rectangle(x0 + 30, y0 + hh / 2 - 6 + k * 14, (ww - 60) * (1.0, 0.7, 0.45)[k], 5)
    ctx.fill()

img = surf2img(surf)
img = glow(img, surf2img(gsurf), radius=5, gain=1.25)
img = glow(img, surf2img(gsurf), radius=16, gain=0.5)
finish(img, "05-circuit.jpg", grain=0.25)
