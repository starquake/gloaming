#!/usr/bin/env python3
"""06-planet: procedural planet seen from orbit. 3840x1080 preview."""
import math, os, random, sys
from multiprocessing import Pool
import cairo
from PIL import Image, ImageMath, ImageChops, ImageFilter

W, H = 3840, 1080
LW, LH = 1920, 540
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/06-planet.jpg")
SEED = 4127
R = 2700.0
CX, CY = 1420.0, 3010.0
_l = (-0.75, -0.25, 0.20)
_n = math.sqrt(sum(c * c for c in _l))
LX, LY, LZ = (c / _n for c in _l)

rnd = random.Random(SEED)
P = list(range(256)); rnd.shuffle(P); P = P + P + P
T = [rnd.random() for _ in range(256)]


def noise3(x, y, z):
    xi = math.floor(x); yi = math.floor(y); zi = math.floor(z)
    fx = x - xi; fy = y - yi; fz = z - zi
    u = fx * fx * (3 - 2 * fx); v = fy * fy * (3 - 2 * fy); w = fz * fz * (3 - 2 * fz)
    xi &= 255; yi &= 255; zi &= 255
    a = P[xi] + yi; b = P[xi + 1] + yi
    aa = P[a] + zi; ab = P[a + 1] + zi; ba = P[b] + zi; bb = P[b + 1] + zi
    c000 = T[P[aa]]; c100 = T[P[ba]]; c010 = T[P[ab]]; c110 = T[P[bb]]
    c001 = T[P[aa + 1]]; c101 = T[P[ba + 1]]; c011 = T[P[ab + 1]]; c111 = T[P[bb + 1]]
    x00 = c000 + (c100 - c000) * u; x10 = c010 + (c110 - c010) * u
    x01 = c001 + (c101 - c001) * u; x11 = c011 + (c111 - c011) * u
    y0 = x00 + (x10 - x00) * v; y1 = x01 + (x11 - x01) * v
    return y0 + (y1 - y0) * w


def fbm(x, y, z, octs):
    s = 0.0; a = 0.5; t = 0.0
    for _ in range(octs):
        s += a * noise3(x, y, z); t += a
        x = x * 2.03 + 11.3; y = y * 2.03 + 5.7; z = z * 2.03 + 3.1; a *= 0.5
    return s / t


# rotation of the globe (pick a nice face)
def rot(x, y, z):
    a, b = 1.45, 0.55
    ca, sa, cb, sb = math.cos(a), math.sin(a), math.cos(b), math.sin(b)
    x, z = x * ca + z * sa, -x * sa + z * ca
    y, z = y * cb + z * sb, -y * sb + z * cb
    return x, y, z


def row(yl):
    hs = []; cs = []; ts = []
    sy = (yl + 0.5) * H / LH
    ny = (sy - CY) / R
    for xl in range(LW):
        nx = ((xl + 0.5) * W / LW - CX) / R
        d = 1 - nx * nx - ny * ny
        if d <= 0:
            hs.append(0.0); cs.append(0.0); ts.append(0.0); continue
        x, y, z = rot(nx, ny, math.sqrt(d))
        # continents with domain warp
        wx = fbm(x * 2.1 + 7, y * 2.1, z * 2.1, 3) - 0.5
        wy = fbm(x * 2.1, y * 2.1 + 9, z * 2.1, 3) - 0.5
        h = fbm(x * 3.3 + wx * 1.6, y * 3.3 + wy * 1.6, z * 3.3 + wx, 9)
        # clouds: stretched along latitude, warped
        cwx = fbm(x * 3 + 20, y * 3, z * 3, 3) - 0.5
        c = fbm(x * 4.5 + cwx * 2.4 + 40, y * 13 + cwx * 3.0, z * 4.5 + 40, 8)
        c2 = fbm(x * 2.0 + 80, y * 5, z * 2.0, 3)
        c = c * (0.55 + 0.9 * c2)
        t = fbm(x * 9 + 60, y * 9, z * 9, 3)  # city clusters
        hs.append(h); cs.append(c); ts.append(t)
    return hs, cs, ts


def lowF(rows, k):
    im = Image.new("F", (LW, LH))
    im.putdata([v for r in rows for v in r[k]])
    return im.resize((W, H), Image.BICUBIC)


def randF(w, h, seed):
    r = random.Random(seed)
    im = Image.new("F", (w, h)); im.putdata([r.random() - 0.5 for _ in range(w * h)])
    return im.resize((W, H), Image.BICUBIC)


def lut(stops):
    """stops: [(pos 0..255, (r,g,b))] -> three 256 LUTs"""
    out = [[], [], []]
    for i in range(256):
        for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
            if p0 <= i <= p1:
                f = (i - p0) / max(1, p1 - p0)
                for k in range(3):
                    out[k].append(int(c0[k] + (c1[k] - c0[k]) * f))
                break
    return out


def surf2img(s):
    return Image.frombuffer("RGB", (W, H), bytes(s.get_data()), "raw", "BGRX", s.get_stride(), 1)


def E(fn_, **kw):
    return ImageMath.lambda_eval(fn_, **kw)


def main():
    with Pool(min(16, os.cpu_count() or 4)) as pool:
        rows = pool.map(row, range(LH), chunksize=8)
    vis = sorted(v for r in rows for v in r[0] if v > 0)
    sea = vis[int(len(vis) * 0.47)]
    lo, hi = vis[int(len(vis) * 0.01)], vis[int(len(vis) * 0.995)]

    Hf = lowF(rows, 0); Cf = lowF(rows, 1); Tf = lowF(rows, 2)
    fine = E(lambda _: _["a"] * 0.004 + _["b"] * 0.008 + _["c"] * 0.007,
             a=randF(480, 135, 1), b=randF(960, 270, 2), c=randF(1920, 540, 3))
    Hf = E(lambda _: _["h"] + _["f"], h=Hf, f=fine)
    Cf = E(lambda _: _["c"] + _["f"] * 1.2, c=Cf, f=fine.transpose(Image.FLIP_LEFT_RIGHT))

    # coordinate ramps
    xr = Image.new("F", (W, 1)); xr.putdata([(x + 0.5 - CX) / R for x in range(W)]); xr = xr.resize((W, H), Image.NEAREST)
    yr = Image.new("F", (1, H)); yr.putdata([(y + 0.5 - CY) / R for y in range(H)]); yr = yr.resize((W, H), Image.NEAREST)
    d2 = E(lambda _: _["x"] * _["x"] + _["y"] * _["y"], x=xr, y=yr)
    nz = E(lambda _: _["max"](1 - _["d"], 0) ** 0.5, d=d2)
    disc = E(lambda _: _["min"](_["max"]((1 - _["d"] ** 0.5) * R + 0.5, 0), 1), d=d2)
    ndl = E(lambda _: _["x"] * LX + _["y"] * LY + _["z"] * LZ, x=xr, y=yr, z=nz)
    lit = E(lambda _: _["min"](_["max"](_["n"] * 2.6 + 0.10, 0), 1) ** 0.85, n=ndl)
    night = E(lambda _: _["min"](_["max"](-_["n"] * 8 + 0.02, 0), 1), n=ndl)
    rim = E(lambda _: (1 - _["z"]) ** 5, z=nz)

    # surface colour through LUT
    ks = 110.0 / (sea - lo); kl = 127.0 / (hi - sea)
    h8 = E(lambda _: _["convert"](_["min"](_["max"](
        128 + (_["h"] - sea) * (ks + (kl - ks) * (_["h"] > sea)), 0), 255), "L"), h=Hf)
    stops = [(0, (3, 8, 40)), (60, (5, 22, 78)), (105, (8, 52, 120)), (122, (14, 104, 150)),
             (127, (40, 170, 180)), (128, (150, 140, 96)), (131, (46, 104, 58)), (160, (30, 84, 50)),
             (190, (96, 104, 60)), (215, (120, 92, 70)), (244, (112, 96, 100)), (252, (225, 228, 235)),
             (255, (250, 250, 255))]
    L3 = lut(stops)
    base = [h8.point(L3[k]).filter(ImageFilter.GaussianBlur(0.6)) for k in range(3)]
    land = h8.point([0] * 129 + [255] * 127)

    # clouds
    cv = sorted(v for r in rows for v in r[1] if v > 0)
    c0, c1 = cv[int(len(cv) * 0.64)], cv[int(len(cv) * 0.992)]
    ca = E(lambda _: _["min"](_["max"]((_["c"] - c0) / (c1 - c0), 0), 1) ** 1.3 * 0.92, c=Cf)
    # soft shadow: clouds offset away from light
    sh = E(lambda _: _["convert"](_["a"] * 255, "L"), a=ca).transform((W, H), Image.AFFINE, (1, 0, -10, 0, 1, -5))
    sh = E(lambda _: _["a"] / 255.0, a=sh.filter(ImageFilter.GaussianBlur(4)).convert("F"))

    # city lights
    dots = Image.effect_noise((W, H), 60)
    dots = dots.point(lambda v: 255 if v > 232 else 0)
    big = Image.effect_noise((W, H), 60).point(lambda v: 255 if v > 250 else 0).filter(ImageFilter.MaxFilter(3))
    dots = ImageChops.lighter(dots, big)
    tv = sorted(v for r in rows for v in r[2] if v > 0)
    t0, t1 = tv[int(len(tv) * 0.35)], tv[int(len(tv) * 0.93)]
    city = E(lambda _: _["d"] / 255.0 * (_["l"] / 255.0) * _["n"]
             * _["min"](_["max"]((_["t"] - t0) / (t1 - t0), 0), 1) ** 2.2
             * _["min"](_["max"](1.25 - (_["h"] - sea) * kl / 170.0, 0), 1)
             * (1 - _["c"] * 0.8),
             d=dots.convert("F"), l=land.convert("F"), n=night, t=Tf, h=Hf, c=ca)
    cglow = E(lambda _: _["a"] * 255, a=city).convert("L")
    cglow = cglow.resize((W // 2, H // 2), Image.BILINEAR).filter(ImageFilter.GaussianBlur(3)).resize((W, H), Image.BICUBIC)
    cglow = cglow.point(lambda v: min(255, v * 9)).convert("F")

    atm = (70, 150, 255); warm = (255, 120, 60); ccol = (255, 190, 110)
    # sunset band near the terminator
    band = E(lambda _: _["max"](1 - ((_["n"] - 0.03) / 0.10) ** 2, 0), n=ndl)
    chans = []
    for k in range(3):
        ch = E(lambda _: _["convert"](_["min"]((
            (_["b"] * (1 - _["s"] * 0.45) * (1 - _["a"]) + (236 + 6 * k) * _["a"])
            * _["lit"] * (0.55 + 0.45 * _["z"] ** 0.5)
            * (1 + _["band"] * (warm[k] / 140.0 - 1) * 0.55)
            + atm[k] * _["rim"] * (0.10 + 1.5 * _["lit"])
            + (atm[k] * 0.06 + _["b"] * 0.05) * (1 - _["lit"])
            + ccol[k] * (_["city"] * 1.0 + _["cg"] / 255.0 * 0.9)
        ) * 1.0, 255) * _["disc"], "L"),
            b=base[k].convert("F"), a=ca, s=sh, lit=lit, z=nz, band=band, rim=rim,
            city=city, cg=cglow, disc=disc)
        chans.append(ch)
    planet = Image.merge("RGB", chans)

    # ---- background: stars, faint nebula, moon -------------------------------
    s = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); c = cairo.Context(s)
    c.set_source_rgb(0.008, 0.008, 0.022); c.paint()
    r = random.Random(SEED + 1)
    for _ in range(5200):
        x, y = r.uniform(0, W), r.uniform(0, H)
        b = r.random() ** 3.2
        rad = 0.5 + 1.5 * b
        tint = r.choice([(1, 1, 1), (0.8, 0.88, 1), (1, 0.9, 0.78), (0.9, 0.8, 1)])
        c.set_source_rgba(*tint, 0.25 + 0.75 * b)
        c.arc(x, y, rad, 0, 7); c.fill()
    bright = []
    for _ in range(46):
        x, y = r.uniform(0, W), r.uniform(0, H * 0.8)
        bright.append((x, y, r.uniform(1.6, 2.8), r.choice([(0.75, 0.88, 1), (1, 0.85, 0.7), (1, 0.75, 0.95)])))
    for x, y, rad, tint in bright:
        c.set_source_rgb(1, 1, 1); c.arc(x, y, rad, 0, 7); c.fill()
    stars = surf2img(s)
    g = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H); gc = cairo.Context(g)
    for x, y, rad, tint in bright:
        gc.set_source_rgb(*tint); gc.arc(x, y, rad * 4.5, 0, 7); gc.fill()
    # atmosphere halo outside the limb: bright on the day side, fading to night
    lg = cairo.LinearGradient(0, 0, W, 0)
    lg.add_color_stop_rgb(0.0, 0.30, 0.62, 1.0); lg.add_color_stop_rgb(0.50, 0.26, 0.50, 1.0)
    lg.add_color_stop_rgb(0.66, 0.9, 0.42, 0.30); lg.add_color_stop_rgb(0.74, 0.10, 0.10, 0.25)
    lg.add_color_stop_rgb(1.0, 0.03, 0.04, 0.10)
    gc.set_source(lg); gc.set_line_width(26); gc.arc(CX, CY, R + 4, 0, 7); gc.stroke()
    glow = surf2img(g)
    gl1 = glow.resize((W // 4, H // 4), Image.BILINEAR).filter(ImageFilter.GaussianBlur(5)).resize((W, H), Image.BICUBIC)
    gl2 = glow.resize((W // 8, H // 8), Image.BILINEAR).filter(ImageFilter.GaussianBlur(9)).resize((W, H), Image.BICUBIC)
    # nebula
    nb = E(lambda _: _["convert"](_["min"](_["max"]((_["a"] + _["b"] * 0.5 + 0.12) * 190, 0), 255), "L"),
           a=randF(10, 4, 11), b=randF(40, 12, 12))
    neb = Image.merge("RGB", [nb.point(lambda v: v * 0.16), nb.point(lambda v: v * 0.07), nb.point(lambda v: v * 0.30)])
    bg = ImageChops.screen(stars, neb)
    bg = ImageChops.screen(bg, gl1); bg = ImageChops.screen(bg, gl2.point(lambda v: v * 0.7))

    # moon
    ms = cairo.ImageSurface(cairo.FORMAT_ARGB32, W, H); mc = cairo.Context(ms)
    mx, my, mr = 3310, 250, 46
    mc.arc(mx, my, mr, 0, 7); mc.clip()
    rg = cairo.RadialGradient(mx - 26, my - 14, 4, mx - 10, my - 5, mr * 1.5)
    rg.add_color_stop_rgb(0, 0.86, 0.84, 0.90); rg.add_color_stop_rgb(0.55, 0.42, 0.40, 0.50); rg.add_color_stop_rgb(1, 0.02, 0.02, 0.04)
    mc.set_source(rg); mc.paint()
    for _ in range(16):
        a, d = r.uniform(0, 7), r.uniform(0, mr * 0.9)
        mc.set_source_rgba(0, 0, 0, 0.13); mc.arc(mx + d * math.cos(a), my + d * math.sin(a), r.uniform(3, 10), 0, 7); mc.fill()
    mc.reset_clip()
    moon = Image.frombuffer("RGBA", (W, H), bytes(ms.get_data()), "raw", "BGRA", ms.get_stride(), 1)
    bg.paste(moon, (0, 0), moon)

    dm = E(lambda _: _["convert"](_["d"] * 255, "L"), d=disc)
    img = Image.composite(planet, bg, dm)
    # atmosphere glow also bleeds a little over the limb
    img = ImageChops.screen(img, Image.composite(gl1.point(lambda v: v * 0.55), Image.new("RGB", (W, H)), dm))

    n = Image.effect_noise((W, H), 22).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, n), 0.3)
    assert img.size == (W, H)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    img.save(OUT, quality=92)
    print("saved", OUT)


if __name__ == "__main__":
    main()
