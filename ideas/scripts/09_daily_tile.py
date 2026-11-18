#!/usr/bin/env python3
"""09-daily-tile: woven multi-line Truchet pattern seeded from a date. 3840x1080 preview.
Usage: 09_daily_tile.py [YYYY-MM-DD]   (default 2026-11-27)"""
import colorsys, datetime, math, os, random, sys
import cairo
from PIL import Image, ImageChops, ImageFilter

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/09-daily-tile.jpg")
DATE = sys.argv[1] if len(sys.argv) > 1 else "2026-11-27"
day = datetime.date.fromisoformat(DATE)
rnd = random.Random(DATE)                 # everything below derives from the date string
S = 120                                   # tile size: 32 x 9 tiles, seam on a tile edge
COLS, ROWS = W // S, H // S
NL = 3 if day.isoweekday() % 2 else 4     # ribbon strands per tile edge (weekday parity)
doy = day.timetuple().tm_yday
HUE = (doy / 366.0 + 0.62) % 1.0          # base hue walks round the wheel over the year
BG = (0.022, 0.020, 0.048)


def surf():
    s = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); c = cairo.Context(s)
    c.set_source_rgb(0, 0, 0); c.paint(); c.set_line_cap(cairo.LINE_CAP_BUTT)
    return s, c


def to_img(s):
    return Image.frombuffer("RGB", (W, H), bytes(s.get_data()), "raw", "BGRX", s.get_stride(), 1)


# low-frequency fields (bilinear value noise on a coarse lattice, evaluated per tile)
def lattice(nx, ny):
    return [[rnd.random() for _ in range(nx + 2)] for _ in range(ny + 2)]


def sample(lat, x, y):
    xi, yi = int(x), int(y); fx, fy = x - xi, y - yi
    fx = fx * fx * (3 - 2 * fx); fy = fy * fy * (3 - 2 * fy)
    a, b, c, d = lat[yi][xi], lat[yi][xi + 1], lat[yi + 1][xi], lat[yi + 1][xi + 1]
    return a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy


F_KIND = lattice(8, 3); F_W = lattice(6, 2)
POS = [(k + 0.5) / NL * S for k in range(NL)]


def tile(c, cu, kind, rot, wscale):
    """draw one tile in a 0..S box (already translated). c = line mask, cu = knock-out mask"""
    lw = S / NL * 0.30 * wscale
    gap = lw + S / NL * 0.36

    def strands(ctx, path_fn, width):
        for p in POS:
            path_fn(ctx, p)
        ctx.set_line_width(width); ctx.stroke()

    def under(path_fn):
        strands(c, path_fn, lw)

    def over(path_fn):
        # knock a gap out of everything below, then draw the strand on top
        c.set_source_rgb(0, 0, 0); strands(c, path_fn, gap)
        c.set_source_rgb(1, 1, 1); strands(c, path_fn, lw)

    for ctx in (c,):
        ctx.save(); ctx.translate(S / 2, S / 2); ctx.rotate(rot * math.pi / 2); ctx.translate(-S / 2, -S / 2)
        ctx.rectangle(0, 0, S, S); ctx.clip()
    c.set_source_rgb(1, 1, 1)
    if kind == 0:      # two quarter-arc fans, one woven over the other
        under(lambda x, p: (x.new_sub_path(), x.arc(S, S, p, math.pi, 1.5 * math.pi)))
        over(lambda x, p: (x.new_sub_path(), x.arc(0, 0, p, 0, 0.5 * math.pi)))
    elif kind == 1:    # straight crossing: vertical strands over horizontal
        under(lambda x, p: (x.move_to(0, p), x.line_to(S, p)))
        over(lambda x, p: (x.move_to(p, 0), x.line_to(p, S)))
    elif kind == 2:    # crossing with a ring
        under(lambda x, p: (x.move_to(0, p), x.line_to(S, p)))
        over(lambda x, p: (x.move_to(p, 0), x.line_to(p, S)))
        c.set_source_rgb(0, 0, 0); c.arc(S / 2, S / 2, S * 0.30, 0, 7); c.fill()
        c.set_source_rgb(1, 1, 1)
        for k in range(NL - 1):
            c.new_sub_path(); c.arc(S / 2, S / 2, S * 0.30 * (k + 1) / (NL - 1), 0, 7)
        c.set_line_width(lw); c.stroke()
        c.arc(S / 2, S / 2, lw * 0.9, 0, 7); c.fill()
    else:              # four small corner fans (strands turn back: makes little rosettes)
        h = S / 2
        for (cx, cy, a0) in ((0, 0, 0), (S, 0, 0.5 * math.pi), (S, S, math.pi), (0, S, 1.5 * math.pi)):
            for p in POS:
                if p < h:
                    c.new_sub_path(); c.arc(cx, cy, p, a0, a0 + 0.5 * math.pi)
        c.set_line_width(lw); c.stroke()
        # the strands beyond the half way point cross the centre as arcs around edge midpoints
        if NL % 2:
            c.move_to(h, 0); c.line_to(h, S); c.set_line_width(lw); c.stroke()
            c.set_source_rgb(0, 0, 0); c.move_to(0, h); c.line_to(S, h); c.set_line_width(gap); c.stroke()
            c.set_source_rgb(1, 1, 1); c.move_to(0, h); c.line_to(S, h); c.set_line_width(lw); c.stroke()
    c.restore()


def main():
    sm, cm = surf()
    for j in range(ROWS):
        for i in range(COLS):
            k = sample(F_KIND, i / COLS * 8, j / ROWS * 3)
            r = rnd.random()
            # arcs dominate; straight/rings/rosettes appear in date-dependent patches
            if k > 0.62 and r < 0.55: kind = 1
            elif k < 0.34 and r < 0.40: kind = 3
            elif r < 0.05: kind = 2
            else: kind = 0
            ws = 1.0
            cm.save(); cm.translate(i * S, j * S)
            tile(cm, None, kind, rnd.randrange(4), ws)
            cm.restore()
    mask = to_img(sm).convert("L")

    # colour field: three date-derived hues blended along a wavy diagonal
    hues = [HUE, (HUE + 0.22) % 1, (HUE + 0.31) % 1, (HUE + 0.55) % 1]
    cols = [colorsys.hsv_to_rgb(h, 0.88, 1.0) for h in hues]
    ph = [rnd.uniform(0, 6.28) for _ in range(4)]
    cw, chh = 96, 27
    data = []
    for y in range(chh):
        for x in range(cw):
            u = x / cw; v = y / chh
            t = (u * 1.7 + 0.35 * math.sin(v * 3.1 + ph[0] + u * 4) + 0.25 * math.sin(u * 9 + ph[1]) + v * 0.4 + ph[2] / 6.28) % 2.0
            t = t if t < 1 else 2 - t           # triangle wave: no hard wrap
            f = t * (len(cols) - 1); a = min(int(f), len(cols) - 2); f -= a
            data.append(tuple(int(255 * (cols[a][k] + (cols[a + 1][k] - cols[a][k]) * f)) for k in range(3)))
    cf = Image.new("RGB", (cw, chh)); cf.putdata(data)
    cf = cf.resize((W, H), Image.BICUBIC)

    # brightness field: bright islands, dim valleys (gives the weave some depth)
    bd = []
    for y in range(chh):
        for x in range(cw):
            v = sample(F_W, x / cw * 6, y / chh * 2)
            bd.append(int(255 * (0.16 + 0.84 * min(1.0, max(0.0, (v - 0.25) / 0.45)) ** 1.5)))
    bf = Image.new("L", (cw, chh)); bf.putdata(bd); bf = bf.resize((W, H), Image.BICUBIC)
    mask_full = mask
    mask = ImageChops.multiply(mask, bf)
    lines = ImageChops.multiply(cf, Image.merge("RGB", [mask] * 3))
    # white-hot core
    core = ImageChops.multiply(mask_full.filter(ImageFilter.MinFilter(5)).filter(ImageFilter.GaussianBlur(1.2)), bf.point(lambda v: max(0, v * 2 - 255)))
    lines = ImageChops.screen(lines, Image.merge("RGB", [core.point(lambda v: int(v * 0.35))] * 3))

    # background: dark, slightly tinted by the colour field, tile lattice dots
    sb, cb = surf()
    cb.set_source_rgb(*BG); cb.paint()
    cb.set_source_rgb(0.10, 0.10, 0.18)
    for j in range(ROWS + 1):
        for i in range(COLS + 1):
            cb.arc(i * S, j * S, 2.0, 0, 7); cb.fill()
    bg = to_img(sb)
    bg = ImageChops.add(bg, cf.filter(ImageFilter.GaussianBlur(40)).point(lambda v: int(v * 0.03)))

    img = ImageChops.screen(bg, lines)
    g1 = lines.resize((W // 4, H // 4), Image.BILINEAR).filter(ImageFilter.GaussianBlur(4)).resize((W, H), Image.BICUBIC)
    g2 = lines.resize((W // 8, H // 8), Image.BILINEAR).filter(ImageFilter.GaussianBlur(10)).resize((W, H), Image.BICUBIC)
    img = ImageChops.screen(img, g1.point(lambda v: int(v * 0.55)))
    img = ImageChops.screen(img, g2.point(lambda v: int(v * 0.35)))

    # date stamp, bottom-right corner
    st, ct = surf()
    ct.select_font_face("Noto Sans Mono", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    txt = DATE.replace("-", " · ")
    sub = "%s  ·  DAY %03d  ·  %d STRANDS" % (day.strftime("%A").upper(), doy, NL)
    ct.set_font_size(30); e1 = ct.text_extents(txt)
    ct.set_font_size(15); e2 = ct.text_extents(sub)
    bw = max(e1.x_advance, e2.x_advance) + 44; bh = 86
    bx, by = W - bw - 60, H - bh - 54
    sp, cp = surf(); cp.set_source_rgb(1, 1, 1); cp.rectangle(bx, by, bw, bh); cp.fill()
    plate = to_img(sp).convert("L").filter(ImageFilter.GaussianBlur(10)).point(lambda v: int(v * 0.88))
    img = Image.composite(Image.new("RGB", (W, H), tuple(int(255 * v) for v in BG)), img, plate)
    ct.set_font_size(30); ct.set_source_rgb(0.95, 0.96, 1.0); ct.move_to(bx + 22, by + 40); ct.show_text(txt)
    ct.set_font_size(15); ct.set_source_rgb(*[0.45 + 0.4 * v for v in cols[0]]); ct.move_to(bx + 22, by + 66); ct.show_text(sub)
    img = ImageChops.screen(img, to_img(st))

    vg = Image.radial_gradient("L").resize((W, H), Image.BICUBIC).point(lambda v: 255 - int(max(0, v - 90) * 0.8))
    img = ImageChops.multiply(img, Image.merge("RGB", [vg] * 3))
    n = Image.effect_noise((W, H), 20).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, n), 0.3)
    assert img.size == (W, H)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    img.save(OUT, quality=92)
    print("saved", OUT, DATE, "strands", NL, "hue %.2f" % HUE)


if __name__ == "__main__":
    main()
