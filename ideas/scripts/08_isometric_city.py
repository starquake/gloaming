#!/usr/bin/env python3
"""08-isometric-city: isometric neon city block from above. 3840x1080 preview."""
import math, os, random
import cairo
from PIL import Image, ImageChops, ImageFilter

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/08-isometric-city.jpg")
SEED = 808
TW, TH = 112, 56          # one lot, isometric 2:1
OX, OY = W / 2 + 40, -260
PERIOD = 4                # every 4th line of lots is a street
MAXH = 400
rnd = random.Random(SEED)

NEON = [(0.10, 0.95, 1.00), (1.00, 0.18, 0.72), (0.62, 0.36, 1.00), (1.00, 0.55, 0.15), (0.25, 1.00, 0.62)]
WINC = [(1.00, 0.86, 0.50), (0.55, 0.95, 1.00), (1.00, 0.50, 0.85), (1.0, 0.95, 0.85)]

P = list(range(256)); rnd.shuffle(P); P = P + P
T = [rnd.random() for _ in range(256)]


def vnoise(x, y):
    xi = math.floor(x); yi = math.floor(y); fx = x - xi; fy = y - yi
    u = fx * fx * (3 - 2 * fx); v = fy * fy * (3 - 2 * fy); xi &= 255; yi &= 255
    a = T[P[P[xi] + yi]]; b = T[P[P[xi + 1] + yi]]; c = T[P[P[xi] + yi + 1]]; d = T[P[P[xi + 1] + yi + 1]]
    return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v


def iso(i, j, z=0.0):
    return OX + (i - j) * TW / 2, OY + (i + j) * TH / 2 - z


s1 = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); c1 = cairo.Context(s1)   # picture
s2 = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); c2 = cairo.Context(s2)   # glow sources (with occlusion)
c1.set_source_rgb(0.020, 0.018, 0.045); c1.paint()
c2.set_source_rgb(0, 0, 0); c2.paint()


def poly(c, pts):
    c.move_to(*pts[0])
    for p in pts[1:]:
        c.line_to(*p)
    c.close_path()


def face(pts, col, glowcol=(0, 0, 0)):
    poly(c1, pts); c1.set_source_rgb(*col); c1.fill()
    poly(c2, pts); c2.set_source_rgb(*glowcol); c2.fill()


def gface(pts, top, bot, y0, y1):
    """vertical gradient face: colour 'top' at y0 to 'bot' at y1"""
    g = cairo.LinearGradient(0, y0, 0, y1)
    g.add_color_stop_rgb(0, *top); g.add_color_stop_rgb(1, *bot)
    poly(c1, pts); c1.set_source(g); c1.fill()
    poly(c2, pts); c2.set_source_rgb(0, 0, 0); c2.fill()


def edge(pts, col, w=1.6, a=1.0, closed=False, g=1.0):
    for c, k in ((c1, a), (c2, g)):
        c.move_to(*pts[0])
        for p in pts[1:]:
            c.line_to(*p)
        if closed: c.close_path()
        c.set_line_width(w); c.set_source_rgba(col[0], col[1], col[2], k); c.stroke()


def mix(a, b, t):
    return tuple(a[k] + (b[k] - a[k]) * t for k in range(3))


def box(i0, j0, i1, j1, z0, z1, col, wcol, r, windows=True, lit=0.4):
    """draw a box; visible faces are the +j face (left on screen) and +i face (right)"""
    A = iso(i0, j0, z1); B = iso(i1, j0, z1); C = iso(i1, j1, z1); D = iso(i0, j1, z1)
    Bb = iso(i1, j0, z0); Cb = iso(i1, j1, z0); Db = iso(i0, j1, z0)
    dark = (0.035, 0.035, 0.075)
    base_l = mix(dark, col, 0.10); base_r = mix(dark, col, 0.20)
    gface([D, C, Cb, Db], (0.030, 0.030, 0.066), base_l, C[1], Cb[1])
    gface([C, B, Bb, Cb], (0.055, 0.052, 0.105), base_r, C[1], Cb[1])
    face([A, B, C, D], mix((0.045, 0.045, 0.095), col, 0.06))
    hgt = z1 - z0
    if windows and hgt > 26:
        fl = 15.0                                  # floor height px
        nf = int((hgt - 12) / fl)
        style = r.random()
        for (P0, P1, n, shade) in ((Db, Cb, max(1, int(round((i1 - i0) * 5))), 0.62),
                                   (Cb, Bb, max(1, int(round((j1 - j0) * 5))), 1.0)):
            ex = (P1[0] - P0[0]); ey = (P1[1] - P0[1])
            for f in range(nf):
                zb = 8 + f * fl
                if style < 0.25:                   # ribbon windows: whole floors lit
                    if r.random() < lit * 0.9:
                        a0, a1 = 0.08, 0.92
                        pts = [(P0[0] + ex * a0, P0[1] + ey * a0 - zb), (P0[0] + ex * a1, P0[1] + ey * a1 - zb),
                               (P0[0] + ex * a1, P0[1] + ey * a1 - zb - 6), (P0[0] + ex * a0, P0[1] + ey * a0 - zb - 6)]
                        k = shade * r.uniform(0.45, 0.9)
                        poly(c1, pts); c1.set_source_rgb(wcol[0] * k, wcol[1] * k, wcol[2] * k); c1.fill()
                        poly(c2, pts); c2.set_source_rgb(wcol[0] * k * .6, wcol[1] * k * .6, wcol[2] * k * .6); c2.fill()
                    continue
                for w in range(n):
                    if r.random() > lit: continue
                    a0 = (w + 0.22) / n; a1 = (w + 0.78) / n
                    pts = [(P0[0] + ex * a0, P0[1] + ey * a0 - zb), (P0[0] + ex * a1, P0[1] + ey * a1 - zb),
                           (P0[0] + ex * a1, P0[1] + ey * a1 - zb - 8), (P0[0] + ex * a0, P0[1] + ey * a0 - zb - 8)]
                    k = shade * r.uniform(0.5, 1.0)
                    wc = wcol if r.random() < 0.85 else r.choice(WINC)
                    poly(c1, pts); c1.set_source_rgb(wc[0] * k, wc[1] * k, wc[2] * k); c1.fill()
                    poly(c2, pts); c2.set_source_rgb(wc[0] * k * .7, wc[1] * k * .7, wc[2] * k * .7); c2.fill()
    # neon edges: roof outline + the three visible verticals (faint)
    edge([D, Db], col, 1.2, 0.35, g=0.2); edge([B, Bb], col, 1.2, 0.35, g=0.2); edge([C, Cb], col, 1.4, 0.55, g=0.35)
    edge([A, B, C, D], col, 2.0, 0.95, closed=True, g=1.0)
    return A, B, C, D


def height_at(i, j, r):
    x, y = iso(i, j)
    # two downtown clusters, one per screen, none on the seam
    e = 0.0
    for cx, cy, sx, sy, amp in ((880, 520, 620, 420, 1.0), (2960, 430, 560, 400, 0.95), (2130, 900, 300, 260, 0.45),
                                (160, 150, 300, 250, 0.5), (3700, 950, 300, 260, 0.5)):
        e = max(e, amp * math.exp(-((x - cx) / sx) ** 2 - ((y - cy) / sy) ** 2))
    n = vnoise(i * 0.23 + 5, j * 0.23 + 9)
    seam = 1 - 0.55 * math.exp(-((x - W / 2) / 170) ** 2)
    h = 26 + 70 * n + (e ** 1.4) * MAXH * (0.35 + 0.65 * r.random() ** 0.8)
    if r.random() < 0.05: h *= 1.5
    return min(MAXH, h * seam)


def cars(i, j, along_i):
    """light streaks on a street lot"""
    r = random.Random((i * 7349 + j * 9151 + SEED) & 0xffffff)
    for lane, colr in ((0.36, (1.0, 0.25, 0.2)), (0.64, (1.0, 0.95, 0.8))):
        if r.random() < 0.45:
            t = r.random() * 0.7; ln = r.uniform(0.08, 0.22)
            if along_i: a = iso(i + t, j + lane); b = iso(i + t + ln, j + lane)
            else: a = iso(i + lane, j + t); b = iso(i + lane, j + t + ln)
            edge([a, b], colr, 2.2, 0.9, g=0.9)


def main():
    # ground: asphalt everywhere, block pads, lane markings
    smin = int((0 - OY) / (TH / 2)) - 3
    smax = int((H + MAXH - OY) / (TH / 2)) + 3
    dmin = int((0 - OX) / (TW / 2)) - 3
    dmax = int((W - OX) / (TW / 2)) + 3
    cells = []
    for s in range(smin, smax + 1):
        for d in range(dmin, dmax + 1):
            if (s + d) % 2: continue
            cells.append(((s + d) // 2, (s - d) // 2))
    blocks = {}
    for (i, j) in cells:
        si, sj = i % PERIOD == 0, j % PERIOD == 0
        if si or sj:
            pts = [iso(i, j), iso(i + 1, j), iso(i + 1, j + 1), iso(i, j + 1)]
            face(pts, (0.040, 0.038, 0.085))
            if si and sj:
                continue
            if sj:   # street runs along i
                edge([iso(i + 0.1, j + 0.5), iso(i + 0.45, j + 0.5)], (0.9, 0.75, 0.3), 1.2, 0.45, g=0.1)
                edge([iso(i + 0.6, j + 0.5), iso(i + 0.95, j + 0.5)], (0.9, 0.75, 0.3), 1.2, 0.45, g=0.1)
                edge([iso(i, j + 0.04), iso(i + 1, j + 0.04)], (0.35, 0.2, 0.7), 1.2, 0.6, g=0.25)
                edge([iso(i, j + 0.96), iso(i + 1, j + 0.96)], (0.35, 0.2, 0.7), 1.2, 0.6, g=0.25)
                cars(i, j, True)
            else:
                edge([iso(i + 0.5, j + 0.1), iso(i + 0.5, j + 0.45)], (0.9, 0.75, 0.3), 1.2, 0.45, g=0.1)
                edge([iso(i + 0.5, j + 0.6), iso(i + 0.5, j + 0.95)], (0.9, 0.75, 0.3), 1.2, 0.45, g=0.1)
                edge([iso(i + 0.04, j), iso(i + 0.04, j + 1)], (0.35, 0.2, 0.7), 1.2, 0.6, g=0.25)
                edge([iso(i + 0.96, j), iso(i + 0.96, j + 1)], (0.35, 0.2, 0.7), 1.2, 0.6, g=0.25)
                cars(i, j, False)
        else:
            blocks.setdefault((i // PERIOD, j // PERIOD), None)
    # buildings per block (3x3 lots), a few layouts
    LAY = [
        [(0, 0, 1, 1), (1, 0, 1, 1), (2, 0, 1, 1), (0, 1, 1, 1), (1, 1, 1, 1), (2, 1, 1, 1), (0, 2, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1)],
        [(0, 0, 2, 2), (2, 0, 1, 1), (2, 1, 1, 1), (0, 2, 1, 1), (1, 2, 1, 1), (2, 2, 1, 1)],
        [(0, 0, 1, 1), (1, 0, 1, 1), (2, 0, 1, 1), (0, 1, 1, 1), (0, 2, 1, 1), (1, 1, 2, 2)],
        [(0, 0, 2, 1), (2, 0, 1, 2), (0, 1, 1, 2), (1, 1, 1, 1), (1, 2, 2, 1)],
        [(0, 0, 1, 2), (1, 0, 2, 1), (1, 1, 1, 1), (2, 1, 1, 2), (0, 2, 2, 1)],
        [(0, 0, 3, 3)],
        [(0, 0, 2, 2), (2, 0, 1, 2), (0, 2, 2, 1), (2, 2, 1, 1)],
    ]
    items = []
    for (bi, bj) in blocks:
        r = random.Random((bi * 92821 + bj * 68917 + SEED) & 0xffffffff)
        bx, by = iso(bi * PERIOD + 2.5, bj * PERIOD + 2.5)
        dn = vnoise(bi * 0.35 + 30, bj * 0.35 + 70)
        district = NEON[int(dn * 2.999 + (bx / W) * 2.0) % len(NEON)]
        lay = r.choices(LAY, weights=[5, 4, 4, 3, 3, 0.7, 3])[0]
        park = r.random() < 0.06
        for (a, b, w, h) in lay:
            i0 = bi * PERIOD + 1 + a; j0 = bj * PERIOD + 1 + b
            items.append((i0 + j0 + (w + h) / 2.0, i0, j0, w, h, district, park, r.random(), lay is LAY[5]))
    items.sort()
    nb = 0
    for (_, i0, j0, w, h, district, park, rv, plaza) in items:
        r = random.Random(int(rv * 1e9))
        m = 0.10
        a0, b0, a1, b1 = i0 + m, j0 + m, i0 + w - m, j0 + h - m
        # lot pad
        pad = [iso(i0 + 0.03, j0 + 0.03), iso(i0 + w - 0.03, j0 + 0.03), iso(i0 + w - 0.03, j0 + h - 0.03), iso(i0 + 0.03, j0 + h - 0.03)]
        face(pad, (0.050, 0.048, 0.10))
        col = district if r.random() < 0.72 else r.choice(NEON)
        wcol = r.choice(WINC)
        if park or (plaza and r.random() < 0.5):
            # plaza / park: glowing grid + a few dots
            edge(pad, (0.2, 1.0, 0.6), 1.5, 0.7, closed=True, g=0.6)
            for k in range(1, int(w * 3)):
                edge([iso(i0 + k / 3.0, j0 + 0.1), iso(i0 + k / 3.0, j0 + h - 0.1)], (0.15, 0.7, 0.45), 1, 0.35, g=0.1)
            for k in range(1, int(h * 3)):
                edge([iso(i0 + 0.1, j0 + k / 3.0), iso(i0 + w - 0.1, j0 + k / 3.0)], (0.15, 0.7, 0.45), 1, 0.35, g=0.1)
            continue
        z = height_at(i0 + w / 2, j0 + h / 2, r) * (1.0 if w * h == 1 else 0.8 if w * h < 9 else 0.6)
        if plaza: z = max(z, 60)
        lit = r.uniform(0.18, 0.55)
        A, B, C, D = box(a0, b0, a1, b1, 0, z, col, wcol, r, lit=lit)
        nb += 1
        top = z
        # setbacks for tall buildings
        tiers = 0
        while top > 150 and tiers < 2 and r.random() < 0.7:
            sh = 0.14 * (tiers + 1) * min(w, h)
            if a1 - a0 - 2 * sh < 0.25 or b1 - b0 - 2 * sh < 0.25: break
            a0 += sh; b0 += sh; a1 -= sh; b1 -= sh
            z2 = top + r.uniform(0.15, 0.4) * z
            box(a0, b0, a1, b1, top, z2, col, wcol, r, lit=lit)
            top = z2; tiers += 1
        cx, cy = (a0 + a1) / 2, (b0 + b1) / 2
        t = r.random()
        if top > 200 and t < 0.6:                       # antenna with beacon
            p0 = iso(cx, cy, top); p1 = iso(cx, cy, top + r.uniform(30, 80))
            edge([p0, p1], (0.7, 0.7, 0.9), 1.5, 0.8, g=0.3)
            for c, k in ((c1, 1.0), (c2, 1.0)):
                c.arc(p1[0], p1[1], 3.2, 0, 7); c.set_source_rgb(1.0 * k, 0.15 * k, 0.2 * k); c.fill()
        elif t < 0.30:                                  # roof unit
            u = 0.16
            box(cx - u, cy - u, cx + u, cy + u, top, top + 9, mix(col, (0.3, 0.3, 0.4), 0.6), wcol, r, windows=False)
        elif t < 0.42:                                  # glowing roof (skylight / pool)
            q = 0.22 * min(a1 - a0, b1 - b0) / 0.8 + 0.08
            pts = [iso(cx - q, cy - q, top), iso(cx + q, cy - q, top), iso(cx + q, cy + q, top), iso(cx - q, cy + q, top)]
            face(pts, mix((0, 0, 0), col, 0.75), mix((0, 0, 0), col, 0.75))
        elif t < 0.50 and top > 60:                     # helipad ring
            p = iso(cx, cy, top)
            for c in (c1, c2):
                c.save(); c.translate(*p); c.scale(1, 0.5); c.arc(0, 0, 0.26 * TW * min(a1 - a0, b1 - b0), 0, 7); c.restore()
                c.set_line_width(1.6); c.set_source_rgb(*col); c.stroke()

    def to_img(s):
        return Image.frombuffer("RGB", (W, H), bytes(s.get_data()), "raw", "BGRX", s.get_stride(), 1)

    img = to_img(s1); gl = to_img(s2)
    g1 = gl.resize((W // 4, H // 4), Image.BILINEAR).filter(ImageFilter.GaussianBlur(3)).resize((W, H), Image.BICUBIC)
    g2 = gl.resize((W // 8, H // 8), Image.BILINEAR).filter(ImageFilter.GaussianBlur(9)).resize((W, H), Image.BICUBIC)
    img = ImageChops.screen(img, g1.point(lambda v: min(255, int(v * 1.0))))
    img = ImageChops.screen(img, g2.point(lambda v: min(255, int(v * 0.8))))
    # colour haze: magenta from lower-left, cyan from upper-right, plus vignette
    haze = Image.linear_gradient("L").rotate(90, expand=True).resize((W, H), Image.BICUBIC)
    hz = Image.merge("RGB", [haze.point(lambda v: int((255 - v) * 0.05)), haze.point(lambda v: int(v * 0.03)),
                             haze.point(lambda v: int(6 + v * 0.06))])
    img = ImageChops.screen(img, hz)
    vg = Image.radial_gradient("L").resize((W, H), Image.BICUBIC).point(lambda v: 255 - int(max(0, v - 80) * 0.85))
    img = ImageChops.multiply(img, Image.merge("RGB", [vg] * 3))
    n = Image.effect_noise((W, H), 20).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, n), 0.3)
    assert img.size == (W, H)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    img.save(OUT, quality=92)
    print("saved", OUT, "buildings", nb)


if __name__ == "__main__":
    main()
