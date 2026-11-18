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

# ---- 01: two strange attractors (Clifford left, de Jong right) as density smoke ----
from multiprocessing import Pool

GW, GH = 1534, 720          # density grid per attractor, shown at 2300x1080
JOBS, NPTS = 10, 6_000_000  # per attractor: JOBS processes x NPTS points

def step_fn(kind, p):
    a, b, c, d = p
    sin, cos = math.sin, math.cos
    if kind == "clifford":
        return lambda x, y: (sin(a * y) + c * cos(a * x), sin(b * x) + d * cos(b * y))
    return lambda x, y: (sin(a * y) - cos(b * x), sin(c * x) - cos(d * y))

def bounds(kind, p):
    f = step_fn(kind, p)
    x, y = 0.1, 0.1
    xs, ys = [], []
    for i in range(60000):
        x, y = f(x, y)
        if i > 50:
            xs.append(x); ys.append(y)
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
    mx, my = (x1 - x0) * 0.03, (y1 - y0) * 0.05
    return (x0 - mx, x1 + mx, y0 - my, y1 + my)

def work(job):
    kind, p, seed, n, (x0, x1, y0, y1) = job
    a, b, c, d = p
    sin, cos = math.sin, math.cos
    g = array.array('I', [0]) * (GW * GH)
    sx = (GW - 1) / (x1 - x0); sy = (GH - 1) / (y1 - y0)
    rnd = random.Random(seed)
    x, y = rnd.uniform(-.5, .5), rnd.uniform(-.5, .5)
    f = step_fn(kind, p)
    for _ in range(100):
        x, y = f(x, y)
    gw = GW
    if kind == "clifford":
        for _ in range(n):
            x, y = sin(a * y) + c * cos(a * x), sin(b * x) + d * cos(b * y)
            g[int((y - y0) * sy) * gw + int((x - x0) * sx)] += 1
    else:
        for _ in range(n):
            x, y = sin(a * y) - cos(b * x), sin(c * x) - cos(d * y)
            g[int((y - y0) * sy) * gw + int((x - x0) * sx)] += 1
    return kind, g

def colourise(tot, stops):
    logs = [math.log1p(v) for v in tot]
    nz = sorted(v for v in logs[::7] if v > 0)
    print("  fill fraction %.2f" % (len(nz) * 7 / len(logs)))
    top = nz[int(len(nz) * 0.9995)]
    f = array.array('f', [min(1.0, v / top) for v in logs])
    im = Image.frombytes("F", (GW, GH), f.tobytes()).resize((2300, 1080), Image.BICUBIC)
    L = im.point(lambda v: v * 255).convert("L").filter(ImageFilter.GaussianBlur(0.7))
    luts = [[int(255 * pal(stops, (i / 255) ** 1.45)[k]) for i in range(256)] for k in range(3)]
    return Image.merge("RGB", [L.point(luts[k]) for k in range(3)])

if __name__ == "__main__":
    A = ("clifford", (-1.4, 1.6, 1.0, 0.7))
    B = ("dejong", (1.4, -2.3, 2.4, -2.1))
    jobs = []
    for kind, p in (A, B):
        bd = bounds(kind, p)
        jobs += [(kind, p, s, NPTS, bd) for s in range(JOBS)]
    with Pool(min(len(jobs), os.cpu_count() or 4)) as pool:
        res = pool.map(work, jobs, chunksize=1)
    tot = {}
    for kind in ("clifford", "dejong"):
        gs = [g for k, g in res if k == kind]
        tot[kind] = [sum(t) for t in zip(*gs)]
    warm = [hexc(c) for c in ("000000", "1c0638", "5b12a8", "e0218a", "ff7a45", "ffd9a0", "fffaf0")]
    cool = [hexc(c) for c in ("000000", "060b3a", "2a2ad8", "1e9bff", "25f0e6", "c8fff4", "ffffff")]
    left = colourise(tot["clifford"], warm)
    right = colourise(tot["dejong"], cool)
    img = lowres_rgb(lambda u, v: (0.020 + 0.02 * (1 - u), 0.016, 0.045 + 0.03 * v))
    la = Image.new("RGB", (W, H)); la.paste(left, (-300, 0))
    lb = Image.new("RGB", (W, H)); lb.paste(right, (W - 2300 + 300, 0))
    img = ImageChops.screen(ImageChops.screen(img, la), lb)
    img = glow(img, radius=10, gain=0.45)
    finish(img, "01-attractor.jpg")
