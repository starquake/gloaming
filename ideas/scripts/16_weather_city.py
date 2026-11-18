#!/usr/bin/env python3
"""Preview 16: the synthwave city follows the weather (clear / rain / fog / snow).
All data is made-up sample data. Output: 3840x1080 JPEG."""
import cairo, math, random, os
from PIL import Image, ImageFilter, ImageChops, ImageOps

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/16-weather-city.jpg")
random.seed(16)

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
SECTIONS = [("clear  9°", 480), ("rain  7°", 1440), ("fog  4°", 2400), ("snow  -1°", 3360)]
# In a real version only ONE of these would be shown, picked from the actual weather.

HZ = 650                  # waterline
RH = H - HZ
MAG, CY, VIO, PINK, YEL = rgb("#ff3cc7"), rgb("#2de2e6"), rgb("#a47bff"), rgb("#ff5e7a"), rgb("#ffe86b")
FOG = rgb("#8a5c9e")


def wsec(i, x):           # weight of section i at x: flat in the middle, 360px cross-fades
    cx = SECTIONS[i][1]
    d = x - cx
    if (i == 0 and d < 0) or (i == len(SECTIONS) - 1 and d > 0):
        return 1.0
    return max(0.0, min(1.0, 1 - (abs(d) - 300) / 360))


def hmask(i, a=1.0):      # horizontal alpha gradient for cairo masks
    p = cairo.LinearGradient(0, 0, W, 0)
    for k in range(0, 97):
        p.add_color_stop_rgba(k / 96, 0, 0, 0, a * wsec(i, W * k / 96))
    return p


def lmask(i, h):          # the same as a Pillow L mask
    row = Image.new("L", (W, 1))
    row.putdata([int(255 * wsec(i, x)) for x in range(W)])
    return row.resize((W, h))


def compose():            # picture + glow -> Pillow image
    img = to_pil(base)
    small = to_pil(glow).reduce(4)
    b1 = small.filter(ImageFilter.GaussianBlur(4)).resize((W, H), Image.BILINEAR)
    b2 = small.filter(ImageFilter.GaussianBlur(16)).resize((W, H), Image.BILINEAR).point(lambda v: v * 0.7)
    return ImageChops.screen(ImageChops.screen(img, b1), b2)


# ---------- sky ----------
sky(HZ, [(0, "#05031a"), (0.45, "#150a3a"), (0.72, "#451466"), (0.9, "#c92f7c"), (1, "#ff8a3c")])
stars(800, 480)
sun(0.125 * W, HZ - 190, 230, HZ)

# weather tints on the sky
for i, col, a in ((1, (0.03, 0.04, 0.12), 0.72), (3, (0.42, 0.46, 0.66), 0.42)):
    c.set_source_rgb(*col); c.mask(hmask(i, a))
    g.set_source_rgb(0, 0, 0); g.mask(hmask(i, 0.9))          # no star glow there

# clouds over rain and snow (low-res noise, upscaled)
def clouds(i, colour_top, colour_bot, thr, gain):
    n1 = ImageOps.autocontrast(Image.effect_noise((70, 10), 90).filter(ImageFilter.GaussianBlur(1.1))
                               .resize((W // 4, HZ // 4), Image.BICUBIC), cutoff=1)
    n2 = ImageOps.autocontrast(Image.effect_noise((240, 34), 90).filter(ImageFilter.GaussianBlur(1.0))
                               .resize((W // 4, HZ // 4), Image.BICUBIC), cutoff=1)
    m = ImageChops.add(n1, n2, scale=2.0).point(lambda v: max(0, min(255, (v - thr) * gain)))
    m = ImageChops.multiply(m, lmask(i, 1).resize((W // 4, HZ // 4))).filter(ImageFilter.GaussianBlur(2))
    sh = Image.linear_gradient("L").resize((W // 4, HZ // 4))
    cl = Image.merge("RGB", [sh.point(lambda v, a=a, b=b: a + (b - a) * v / 255)
                             for a, b in zip(colour_top, colour_bot)])
    cl.putalpha(m)
    cl = cl.resize((W, HZ), Image.BICUBIC)
    buf = bytearray(cl.convert("RGBa").tobytes("raw", "BGRa"))
    s = cairo.ImageSurface.create_for_data(buf, cairo.FORMAT_ARGB32, W, HZ, W * 4)
    c.set_source_surface(s, 0, 0); c.paint()
    return buf


_k1 = clouds(1, (14, 14, 40), (92, 34, 110), 104, 4.0)
_k2 = clouds(3, (96, 102, 150), (190, 150, 200), 120, 1.6)

# ---------- skyline ----------
roofs = []                # (x0, x1, y) of every flat roof of the front row


def building(x, w, h, col, front):
    y = HZ - h
    if front:
        lgb = cairo.LinearGradient(0, y, 0, HZ)
        lgb.add_color_stop_rgb(0, *rgb("#0d0624")); lgb.add_color_stop_rgb(1, *rgb("#1a0a34"))
        c.set_source(lgb)
    else:
        c.set_source_rgb(*rgb("#2a1254"))
    c.rectangle(x, y, w, h); c.fill()
    g.set_source_rgb(0, 0, 0); g.rectangle(x, y, w, h); g.fill()      # silhouettes block the sun's bloom
    parts = [(x, x + w, y)]
    style = random.random()
    if style < 0.35 and w > 80:                       # stepped crown
        cw, ch = w * random.uniform(0.4, 0.65), random.uniform(18, 46)
        cx0 = x + (w - cw) * random.choice((0.5, 0.2, 0.8))
        c.rectangle(cx0, y - ch, cw, ch); c.fill()
        g.set_source_rgb(0, 0, 0); g.rectangle(cx0, y - ch, cw, ch); g.fill()
        parts = [(x, cx0, y), (cx0, cx0 + cw, y - ch), (cx0 + cw, x + w, y)]
        if front:
            neon(lambda ctx: ctx.rectangle(cx0, y - ch, cw, ch), col, 2, 0.9)
    if front:
        neon(poly([(x, HZ), (x, y), (x + w, y), (x + w, HZ)]), col, 2.4, 1.0)
        roofs.extend(parts)
        if 0.35 <= style < 0.6:                       # antenna
            ax = x + w * random.uniform(0.3, 0.7)
            ah = random.uniform(30, 90)
            neon(poly([(ax, y), (ax, y - ah)]), col, 1.6, 0.9)
            for ctx in (c, g):
                ctx.new_path(); ctx.set_source_rgb(1, 0.2, 0.3); ctx.arc(ax, y - ah, 3, 0, 7); ctx.fill()
        elif 0.6 <= style < 0.72 and w > 90:          # roof sign
            sw = w * 0.5
            neon(lambda ctx: ctx.rectangle(x + w * 0.25, y - 20, sw, 12), random.choice((PINK, YEL, CY)), 2.2, 1.0, 1.0)
        # windows
        cwid, chei = 14, 19
        nx, ny = int((w - 14) // cwid), int((h - 16) // chei)
        ox = x + (w - nx * cwid) / 2
        wc = random.choice((YEL, CY, PINK, rgb("#ffb347")))
        for iy in range(ny):
            for ix in range(nx):
                if random.random() < 0.3:
                    cc = wc if random.random() < 0.75 else random.choice((YEL, CY, PINK))
                    for ctx, aa in ((c, 0.95), (g, 0.55)):
                        ctx.set_source_rgba(*cc, aa)
                        ctx.rectangle(ox + ix * cwid + 3, y + 12 + iy * chei, cwid - 6, chei - 9); ctx.fill()
    else:
        neon(poly([(x, HZ), (x, y), (x + w, y), (x + w, HZ)]), VIO, 1.4, 0.5, 0.4)
        for _ in range(int(w * h / 2600)):
            c.set_source_rgba(*random.choice((YEL, PINK, CY)), 0.35)
            c.rectangle(x + random.uniform(6, w - 12), y + random.uniform(8, h - 14), 5, 7); c.fill()


x = -30
while x < W:                                         # back row: taller, dim
    w = random.uniform(90, 210)
    building(x, w, random.uniform(120, 300) if random.random() < 0.85 else random.uniform(320, 400), VIO, False)
    x += w + random.uniform(-10, 60)
# landmark tower, on the left screen and clear of the seam
lx_, lw_, lh_ = 1210, 110, 400
x = -20
while x < W:                                         # front row
    w = random.uniform(70, 190)
    if x < lx_ < x + w + 20:
        building(lx_, lw_, lh_, CY, True)
        neon(poly([(lx_ + 30, HZ - lh_), (lx_ + 60, HZ - lh_ - 80), (lx_ + 90, HZ - lh_)]), CY, 2.2, 1)
        neon(poly([(lx_ + 60, HZ - lh_ - 80), (lx_ + 60, HZ - lh_ - 150)]), CY, 1.8, 1)
        x = lx_ + lw_ + 6
        continue
    h = random.uniform(60, 190) if random.random() < 0.84 else random.uniform(210, 300)
    building(x, w, h, random.choice((MAG, MAG, CY, VIO, PINK)), True)
    x += w + random.choice((0, 0, 6, 14))

# snow on the roofs (thicker towards the middle of the snow section)
for x0, x1, y in roofs:
    wgt = wsec(3, (x0 + x1) / 2)
    if wgt < 0.08 or x1 - x0 < 6:
        continue
    t = 4 + 9 * wgt
    pts = [(x0 - 3, y + 2)]
    n = max(2, int((x1 - x0) / 14))
    for k in range(n + 1):
        pts.append((x0 - 3 + (x1 - x0 + 6) * k / n, y - t * (0.75 + 0.25 * math.sin(k * 1.9 + x0)) * (0.55 if k in (0, n) else 1)))
    pts.append((x1 + 3, y + 2))
    for ctx, aa in ((c, min(1, wgt * 1.6)), (g, 0.25 * wgt)):
        ctx.new_path(); poly(pts, True)(ctx); ctx.set_source_rgba(0.94, 0.97, 1, aa); ctx.fill()

# fog: the skyline fades into a purple haze
lg = cairo.LinearGradient(0, 0, 0, HZ)
lg.add_color_stop_rgba(0, *FOG, 0.55); lg.add_color_stop_rgba(0.55, *FOG, 0.80); lg.add_color_stop_rgba(1, *FOG, 0.93)
c.set_source(lg); c.mask(hmask(2))
g.set_source_rgb(0, 0, 0); g.mask(hmask(2, 0.45))
# a hint of the nearest buildings and a few lights still showing through the fog
for x0, x1, y in roofs:
    wgt = wsec(2, (x0 + x1) / 2)
    if wgt > 0.3 and x1 - x0 > 60 and random.random() < 0.6:
        neon(poly([(x0, HZ), (x0, y), (x1, y), (x1, HZ)]), rgb("#e9c8f5"), 1.6, 0.16 * wgt, 0.5)
        for _ in range(random.randint(1, 4)):
            for ctx, aa in ((c, 0.5 * wgt), (g, 0.7 * wgt)):
                ctx.set_source_rgba(1, 0.9, 0.7, aa)
                ctx.rectangle(random.uniform(x0 + 8, x1 - 14), random.uniform(y + 12, HZ - 30), 8, 11); ctx.fill()

upper = compose().crop((0, 0, W, HZ))

# ---------- water: reflections per weather ----------
def ripple(im, amp):
    out = im.copy()
    for yy in range(im.height):
        dx = int(round(math.sin(yy * 0.16 + 1.3 * math.sin(yy * 0.045)) * amp * (0.3 + 1.6 * yy / im.height)))
        if dx:
            out.paste(ImageChops.offset(im.crop((0, yy, W, yy + 1)), dx, 0), (0, yy))
    return out.filter(ImageFilter.GaussianBlur(1.2))


flip = upper.crop((0, HZ - RH, W, HZ)).transpose(Image.FLIP_TOP_BOTTOM)
fade = Image.linear_gradient("L").resize((W, RH))                  # 0 at the waterline -> 255 at the bottom
clear = ripple(flip, 4)
clear = ImageChops.multiply(clear, Image.merge("RGB", [fade.point(lambda v: 185 - v * 0.6)] * 3))
# rain: long, bright, smeared reflections
wet = upper.crop((0, HZ - 250, W, HZ)).transpose(Image.FLIP_TOP_BOTTOM).resize((W, RH), Image.BILINEAR)
smear = wet.resize((W, 20), Image.BILINEAR).resize((W, RH), Image.BICUBIC)
wet = ripple(ImageChops.screen(wet.point(lambda v: v * 0.8), smear), 3)
wet = ImageChops.multiply(wet, Image.merge("RGB", [fade.point(lambda v: 250 - v * 0.55)] * 3))
foggy = Image.blend(clear, Image.new("RGB", (W, RH), tuple(int(v * 255 * 0.62) for v in FOG)), 0.72)
foggy = ImageChops.multiply(foggy, Image.merge("RGB", [fade.point(lambda v: 255 - v * 0.6)] * 3))
icy = Image.blend(clear, Image.new("RGB", (W, RH), (96, 104, 150)), 0.45)
icy = ImageChops.multiply(icy, Image.merge("RGB", [fade.point(lambda v: 255 - v * 0.55)] * 3))
water = clear
for i, layer in ((1, wet), (2, foggy), (3, icy)):
    water = Image.composite(layer, water, lmask(i, RH))

full = Image.new("RGB", (W, H))
full.paste(upper, (0, 0))
full.paste(water, (0, HZ))

# ---------- second cairo pass on top of the composed picture ----------
buf = bytearray(full.convert("RGBA").tobytes("raw", "BGRA"))
base = cairo.ImageSurface.create_for_data(buf, cairo.FORMAT_ARGB32, W, H, W * 4)
glow = cairo.ImageSurface(cairo.FORMAT_ARGB32, W, H)
c = cairo.Context(base)
g = cairo.Context(glow)
g.set_source_rgb(0, 0, 0); g.paint()

# quay line + water lines
linecol = cairo.LinearGradient(0, 0, W, 0)
for k in range(0, 97):
    xx = W * k / 96
    ws = [wsec(i, xx) for i in range(4)]
    tot = sum(ws)
    cols = (rgb("#ff9bd0"), CY, rgb("#cfa6dd"), rgb("#eef4ff"))
    linecol.add_color_stop_rgba(k / 96, *[sum(ws[i] * cols[i][j] for i in range(4)) / tot for j in range(3)],
                                (ws[0] * 1 + ws[1] * 1 + ws[2] * 0.35 + ws[3] * 0.9) / tot)
for ctx, ww in ((c, 3), (g, 5)):
    ctx.set_source(linecol); ctx.set_line_width(ww); ctx.move_to(0, HZ); ctx.line_to(W, HZ); ctx.stroke()
for j in range(1, 15):
    d = (j / 14) ** 1.8
    yy = HZ + 8 + RH * d
    ph = random.uniform(0, 6.28)
    pts = [(xx, yy + (1 + 5 * d) * math.sin(xx / (70 + 160 * d) + ph)) for xx in range(-20, W + 40, 16)]
    for ctx, ww, aa in ((c, 1.2 + 1.6 * d, 0.22 + 0.25 * d), (g, 2.5, 0.12)):
        ctx.push_group(); ctx.new_path(); poly(pts)(ctx); ctx.set_source(linecol); ctx.set_line_width(ww); ctx.stroke()
        ctx.pop_group_to_source(); ctx.paint_with_alpha(aa)

# snow lying on the quay and thin ice sheets on the water
for xx in range(2600, W, 9):
    wgt = wsec(3, xx)
    if wgt > 0.05:
        c.set_source_rgba(0.94, 0.97, 1, min(1, wgt * 1.4))
        c.rectangle(xx, HZ - 3 - 5 * wgt * (0.6 + 0.4 * math.sin(xx * 0.05)), 9, 6 + 5 * wgt); c.fill()
for _ in range(60):
    xx = random.uniform(2700, W)
    wgt = wsec(3, xx)
    d = random.uniform(0.03, 1) ** 1.5
    yy = HZ + 14 + RH * d
    hw = random.uniform(30, 120) * (0.4 + d)
    c.new_path(); c.save(); c.translate(xx, yy); c.scale(hw, 3 + 9 * d); c.arc(0, 0, 1, 0, 7); c.restore()
    c.set_source_rgba(0.9, 0.94, 1, 0.20 * wgt); c.fill()

# fog banks drifting over the water
for _ in range(26):
    xx = random.uniform(1700, 3100)
    wgt = wsec(2, xx)
    yy = HZ + random.uniform(-30, 250)
    hw = random.uniform(200, 520)
    rg = cairo.RadialGradient(0, 0, 0, 0, 0, 1)
    rg.add_color_stop_rgba(0, *FOG, 0.30 * wgt); rg.add_color_stop_rgba(1, *FOG, 0)
    c.save(); c.translate(xx, yy); c.scale(hw, random.uniform(14, 34)); c.set_source(rg); c.arc(0, 0, 1, 0, 7); c.fill(); c.restore()

# rain: streaks + rings on the water
for _ in range(5200):
    xx = random.uniform(700, 2250)
    wgt = wsec(1, xx)
    if random.random() > wgt:
        continue
    yy = random.uniform(-60, H)
    L = random.uniform(26, 78)
    c.set_source_rgba(0.75, 0.9, 1, random.uniform(0.10, 0.42)); c.set_line_width(random.choice((1.0, 1.3, 1.8)))
    c.move_to(xx, yy); c.line_to(xx - L * 0.22, yy + L); c.stroke()
for _ in range(230):
    xx = random.uniform(800, 2150)
    wgt = wsec(1, xx)
    d = random.uniform(0.02, 1) ** 1.4
    yy = HZ + 10 + RH * d
    r = random.uniform(6, 26) * (0.4 + d)
    for ctx, aa in ((c, 0.55 * wgt), (g, 0.25 * wgt)):
        ctx.new_path(); ctx.save(); ctx.translate(xx, yy); ctx.scale(r, r * 0.28); ctx.arc(0, 0, 1, 0, 7); ctx.restore()
        ctx.set_source_rgba(0.7, 0.95, 1, aa); ctx.set_line_width(1.3); ctx.stroke()

# snow flakes
for _ in range(4200):
    xx = random.uniform(2650, W)
    wgt = wsec(3, xx)
    if random.random() > wgt:
        continue
    yy = random.uniform(0, H)
    r = random.choice((1.2, 1.6, 2.0, 2.6, 3.4, 4.6))
    aa = random.uniform(0.35, 0.95) * (0.55 if r > 3 else 1)
    for ctx, a2 in ((c, aa), (g, aa * 0.35)):
        ctx.new_path(); ctx.set_source_rgba(1, 1, 1, a2); ctx.arc(xx, yy, r, 0, 7); ctx.fill()

# labels
for (label, cx), col in zip(SECTIONS, (rgb("#ffb347"), CY, rgb("#e0c0ee"), (1, 1, 1))):
    c.new_path(); c.set_source_rgba(0.02, 0.01, 0.06, 0.72)
    c.rectangle(cx - 78, 1012, 156, 36); c.fill()
    text(label, cx, 1037, 20, col, 0.95, gk=0.25)

img = compose()
n = Image.effect_noise((W, H), 36)
img = Image.blend(img, ImageChops.overlay(img, Image.merge("RGB", (n, n, n))), 0.3)
os.makedirs(os.path.dirname(OUT), exist_ok=True)
img.save(OUT, quality=90)
print("saved", OUT, img.size)
