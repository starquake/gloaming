#!/usr/bin/env python3
"""07-topographic: glowing contour map of an invented mountain range. 3840x1080 preview."""
import math, os, random
from multiprocessing import Pool
import cairo
from PIL import Image, ImageMath, ImageChops, ImageFilter

W, H = 3840, 1080
LW, LH = 960, 270
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/07-topographic.jpg")
SEED = 77
MAXELEV = 4400.0      # metres at h = 1
NLEV = 44             # -> 100 m contour interval, index contour every 500 m
FONT = "Noto Sans Mono"

rnd = random.Random(SEED)
P = list(range(256)); rnd.shuffle(P); P = P + P
G = [(math.cos(a), math.sin(a)) for a in (rnd.uniform(0, 2 * math.pi) for _ in range(256))]


def perlin(x, y):
    xi = math.floor(x); yi = math.floor(y)
    fx = x - xi; fy = y - yi
    u = fx * fx * fx * (fx * (fx * 6 - 15) + 10); v = fy * fy * fy * (fy * (fy * 6 - 15) + 10)
    xi &= 255; yi &= 255
    g00 = G[P[P[xi] + yi]]; g10 = G[P[P[xi + 1] + yi]]
    g01 = G[P[P[xi] + yi + 1]]; g11 = G[P[P[xi + 1] + yi + 1]]
    a = g00[0] * fx + g00[1] * fy; b = g10[0] * (fx - 1) + g10[1] * fy
    c = g01[0] * fx + g01[1] * (fy - 1); d = g11[0] * (fx - 1) + g11[1] * (fy - 1)
    x0 = a + (b - a) * u; x1 = c + (d - c) * u
    return (x0 + (x1 - x0) * v) * 1.5  # roughly -1..1


def height(px, py):
    """px in 0..32/9*... map units: x 0..7.1, y 0..2"""
    x, y = px, py
    wx = perlin(x * 0.7 + 3.1, y * 0.7 + 8.2); wy = perlin(x * 0.7 + 12.5, y * 0.7 + 1.9)
    x += wx * 0.35; y += wy * 0.35
    # meandering spine of the range
    spine = 1.0 + 0.42 * math.sin(px * 0.85 + 0.6) + 0.22 * math.sin(px * 1.9 + 2.0)
    dy = (y - spine)
    env = math.exp(-(dy * dy) / 0.55)
    # a second, lower side range
    spine2 = 0.25 + 0.3 * math.sin(px * 0.6 + 4.0)
    env2 = 0.55 * math.exp(-((y - spine2) ** 2) / 0.12) * (0.5 + 0.5 * math.sin(px * 1.3 + 1.0)) ** 2
    e = max(env, env2)
    rid = 0.0; fb = 0.0; a = 0.5; f = 1.1; t = 0.0
    for o in range(5):
        n = perlin(x * f + o * 17.3, y * f + o * 9.1)
        r = 1 - abs(n); rid += a * r * r; fb += a * (n * 0.5 + 0.5); t += a
        a *= 0.42; f *= 2.07
    rid /= t; fb /= t
    big = perlin(px * 0.9 + 40, py * 0.9 + 40) * 0.5 + 0.5
    return (0.10 + 0.90 * e) * (0.72 * rid + 0.28 * fb) * (0.6 + 0.6 * big) + 0.05 * fb


def row(yl):
    return [height((xl + 0.5) / LH * 2.0, (yl + 0.5) / LH * 2.0) for xl in range(LW)]


def surf2img(s):
    return Image.frombuffer("RGB", (W, H), bytes(s.get_data()), "raw", "BGRX", s.get_stride(), 1)


def E(fn_, **kw):
    return ImageMath.lambda_eval(fn_, **kw)


def ramp(stops):
    out = [[], [], []]
    for i in range(256):
        for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
            if p0 <= i <= p1:
                f = (i - p0) / max(1, p1 - p0)
                for k in range(3):
                    out[k].append(int(c0[k] + (c1[k] - c0[k]) * f))
                break
    return out


NAMES = ["KETHRA SPIRE", "MT. VALDRIS", "OSSENHORN", "THE ANVIL", "PIC LUMIERE", "NARROWTOOTH",
         "DRUMA KA", "HALVARD PEAK", "SILVERNE", "CAIRN ORREL", "TORVIK", "AELMOOR HEAD"]


def main():
    with Pool(min(16, os.cpu_count() or 4)) as pool:
        rows = pool.map(row, range(LH), chunksize=6)
    flat = [v for r in rows for v in r]
    lo, hi = min(flat), max(flat)
    WATER = 0.085
    norm = [[max(WATER, (v - lo) / (hi - lo) * 0.985) for v in r] for r in rows]
    low = Image.new("F", (LW, LH)); low.putdata([v for r in norm for v in r])
    hf = low.resize((W, H), Image.BICUBIC)

    def edges(div, size):
        par = E(lambda _: _["convert"]((_["int"](_["h"] * (NLEV / div) + 100) % 2) * 255, "L"), h=hf)
        e = ImageChops.subtract(par.filter(ImageFilter.MaxFilter(size)), par.filter(ImageFilter.MinFilter(size)))
        return e.filter(ImageFilter.GaussianBlur(0.7))

    thin = edges(1, 3)
    index = edges(5, 5)
    water = E(lambda _: _["convert"]((_["h"] <= WATER + 0.0005) * 255, "L"), h=hf)
    shore = ImageChops.subtract(water.filter(ImageFilter.MaxFilter(5)), water.filter(ImageFilter.MinFilter(5))).filter(ImageFilter.GaussianBlur(0.8))

    h8 = E(lambda _: _["convert"](_["min"](_["max"](_["h"] * 255, 0), 255), "L"), h=hf)
    stops = [(0, (40, 60, 200)), (30, (60, 90, 255)), (70, (0, 190, 255)), (115, (60, 255, 200)),
             (150, (200, 110, 255)), (190, (255, 60, 170)), (225, (255, 130, 60)), (255, (255, 230, 120))]
    L3 = ramp(stops)
    col = Image.merge("RGB", [h8.point(L3[k]) for k in range(3)])

    # hill shading from the low-res field (light from the north-west), used very subtly
    shade = Image.new("L", (LW, LH))
    sd = []
    for y in range(LH):
        r0 = norm[y]; ru = norm[max(0, y - 1)]
        for x in range(LW):
            d = (r0[x] - r0[max(0, x - 1)]) + (r0[x] - ru[x])
            sd.append(max(0, min(255, int(128 + d * 5200))))
    shade.putdata(sd)
    shade = shade.resize((W, H), Image.BICUBIC).filter(ImageFilter.GaussianBlur(3))

    black = Image.new("RGB", (W, H))
    bg = Image.new("RGB", (W, H), (7, 8, 20))
    fill = Image.blend(black, col, 0.08)
    fill = ImageChops.multiply(fill, Image.merge("RGB", [shade.point(lambda v: min(255, 60 + v * 1.5))] * 3))
    img = ImageChops.add(bg, fill)
    # water tint
    img = Image.composite(Image.new("RGB", (W, H), (6, 14, 40)), img, water.filter(ImageFilter.GaussianBlur(1)))

    lines_thin = ImageChops.multiply(col, Image.merge("RGB", [thin.point(lambda v: int(v * 0.50))] * 3))
    lines_idx = ImageChops.multiply(col, Image.merge("RGB", [index] * 3))
    lines_shore = ImageChops.multiply(Image.new("RGB", (W, H), (70, 160, 255)), Image.merge("RGB", [shore] * 3))
    lines = ImageChops.lighter(ImageChops.lighter(lines_thin, lines_idx), lines_shore)
    img = ImageChops.screen(img, lines)
    gsrc = ImageChops.lighter(lines_idx, lines_thin.point(lambda v: int(v * 0.6)))
    g1 = gsrc.resize((W // 4, H // 4), Image.BILINEAR).filter(ImageFilter.GaussianBlur(4)).resize((W, H), Image.BICUBIC)
    g2 = gsrc.resize((W // 8, H // 8), Image.BILINEAR).filter(ImageFilter.GaussianBlur(10)).resize((W, H), Image.BICUBIC)
    img = ImageChops.screen(img, g1.point(lambda v: min(255, int(v * 0.9))))
    img = ImageChops.screen(img, g2.point(lambda v: min(255, int(v * 0.8))))

    # ---- vector overlay: grid, peaks, legend ---------------------------------
    s = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); c = cairo.Context(s)
    c.set_source_rgb(0, 0, 0); c.paint()
    ps = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); pc = cairo.Context(ps)
    pc.set_source_rgb(1, 1, 1)
    c.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    GS = 240
    c.set_line_width(1)
    c.set_source_rgb(0.11, 0.13, 0.22)
    for x in range(GS // 2, W, GS):
        c.move_to(x + 0.5, 0); c.line_to(x + 0.5, H)
    for y in range(GS // 2 - 60, H, GS):
        c.move_to(0, y + 0.5); c.line_to(W, y + 0.5)
    c.stroke()
    c.set_source_rgb(0.24, 0.30, 0.45)
    for x in range(GS // 2, W, GS):
        for y in range(GS // 2 - 60, H, GS):
            c.move_to(x - 7, y + 0.5); c.line_to(x + 8, y + 0.5); c.move_to(x + 0.5, y - 7); c.line_to(x + 0.5, y + 8)
    c.stroke()
    c.set_font_size(15); c.set_source_rgb(0.26, 0.32, 0.46)
    for i, x in enumerate(range(GS // 2, W, GS)):
        c.move_to(x + 6, 20); c.show_text("%d" % (412 + i * 2))
    for i, y in enumerate(range(GS // 2 - 60, H, GS)):
        c.move_to(8, y - 6); c.show_text("%d" % (6718 - i * 2))

    # peaks: local maxima of the low-res field
    cand = []
    for y in range(6, LH - 6):
        r0 = norm[y]
        for x in range(6, LW - 6):
            v = r0[x]
            if v < 0.50: continue
            if all(v >= norm[y + dy][x + dx] for dy in (-2, -1, 0, 1, 2) for dx in (-2, -1, 0, 1, 2)):
                cand.append((v, x * 4 + 2, y * 4 + 2))
    cand.sort(reverse=True)
    peaks = []
    for v, x, y in cand:
        if abs(x - W / 2) < 190 or x < 120 or x > W - 420 or y < 70 or y > H - 110: continue
        if all((x - px) ** 2 + (y - py) ** 2 > 330 ** 2 for _, px, py in peaks):
            peaks.append((v, x, y))
        if len(peaks) >= 9: break
    names = NAMES[:]; random.Random(SEED).shuffle(names)
    for k, (v, x, y) in enumerate(peaks):
        elev = int(round(v * MAXELEV))
        c.set_source_rgb(1, 1, 1)
        c.move_to(x, y - 9); c.line_to(x + 8, y + 6); c.line_to(x - 8, y + 6); c.close_path(); c.fill()
        c.set_line_width(1.5); c.set_source_rgb(0.75, 0.8, 0.9)
        c.move_to(x + 12, y - 10); c.line_to(x + 34, y - 30); c.line_to(x + 52, y - 30); c.stroke()
        c.set_font_size(24); c.set_source_rgb(0.97, 0.98, 1.0)
        nm = names[k % len(names)]
        tw = c.text_extents(nm).x_advance
        pc.rectangle(x + 48, y - 52, tw + 22, 64); pc.fill()
        c.move_to(x + 58, y - 26); c.show_text(nm)
        c.set_font_size(20); c.set_source_rgb(0.70, 0.78, 0.92)
        c.move_to(x + 58, y - 1); c.show_text("{:,} m".format(elev).replace(",", " "))

    # legend, bottom-left
    lx, ly = 70, H - 60
    pc.rectangle(lx - 20, ly - 66, 640, 116); pc.fill()
    c.set_font_size(22); c.set_source_rgb(0.9, 0.92, 1.0)
    c.move_to(lx, ly - 34); c.show_text("VALDRIS RANGE  ·  SHEET 07")
    c.set_font_size(16); c.set_source_rgb(0.62, 0.70, 0.86)
    c.move_to(lx, ly - 10); c.show_text("CONTOUR INTERVAL 100 m   INDEX CONTOURS 500 m   1 : 50 000")
    c.set_source_rgb(0.75, 0.8, 0.92); c.set_line_width(2)
    c.move_to(lx, ly + 14); c.line_to(lx + 360, ly + 14)
    for i in range(4):
        c.move_to(lx + i * 120, ly + 7); c.line_to(lx + i * 120, ly + 21)
    c.stroke()
    c.set_font_size(13); c.set_source_rgb(0.5, 0.58, 0.75)
    for i in range(4):
        c.move_to(lx + i * 120 - 4, ly + 38); c.show_text("%d km" % i if i else "0")
    over = surf2img(s)
    plate = surf2img(ps).convert("L").filter(ImageFilter.GaussianBlur(6)).point(lambda v: int(v * 0.72))
    img = Image.composite(Image.new("RGB", (W, H), (5, 6, 16)), img, plate)
    img = ImageChops.screen(img, over)
    og = over.resize((W // 4, H // 4), Image.BILINEAR).filter(ImageFilter.GaussianBlur(3)).resize((W, H), Image.BICUBIC)
    img = ImageChops.screen(img, og.point(lambda v: int(v * 0.5)))

    # vignette + grain
    vg = Image.radial_gradient("L").resize((W, H), Image.BICUBIC).point(lambda v: 255 - int(max(0, v - 90) * 0.75))
    img = ImageChops.multiply(img, Image.merge("RGB", [vg] * 3))
    n = Image.effect_noise((W, H), 20).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, n), 0.3)
    assert img.size == (W, H)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    img.save(OUT, quality=92)
    print("saved", OUT, "peaks", len(peaks))


if __name__ == "__main__":
    main()
