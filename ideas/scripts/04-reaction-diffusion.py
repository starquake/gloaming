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

# ---- 04: Turing-style pattern via the cheap trick: iterated band-pass (DoG) + contrast ----
# (not a real Gray-Scott simulation)
random.seed(4)
PAD = 64
PW, PH = W // 2 + 2 * PAD, H // 2 + 2 * PAD
R1, R2, ITER, GAIN = 4.0, 8.0, 32, 9.0

im = Image.effect_noise((PW, PH), 48)
# slow bias field: where it is off-centre the stripes break up into spots/coral
gb = 24
bias = Image.new("L", (gb, 8))
bias.putdata([int(128 + random.uniform(-1, 1) * 7) for _ in range(gb * 8)])
bias = bias.resize((PW, PH), Image.BICUBIC)
amp = [max(0, min(255, int(128 + (v - 128) * GAIN))) for v in range(256)]
for i in range(ITER):
    a = im.filter(ImageFilter.GaussianBlur(R1))
    b = im.filter(ImageFilter.GaussianBlur(R2))
    d = ImageChops.subtract(a, b, 1, 128)
    d = ImageChops.add(d, bias, 1, -128)
    im = d.point(amp)

m = im.crop((PAD, PAD, PAD + W // 2, PAD + H // 2)).resize((W, H), Image.BICUBIC)
m = m.filter(ImageFilter.GaussianBlur(2.5))
sig = [int(255 / (1 + math.exp(-(v - 128) / 9.0))) for v in range(256)]
m = m.point(sig)                                   # crisp but anti-aliased mask
soft = m.filter(ImageFilter.GaussianBlur(4))
rim = ImageChops.subtract(m, soft, 1, 0).point(lambda v: min(255, int(v * 2.6)))  # bright inner edge
body = m.point(lambda v: int(v * 0.16))
lum = ImageChops.add(body, rim)

STOPS = [hexc(c) for c in ("ff2d95", "c026ff", "5b3bff", "1e9bff", "25f0e6", "5b3bff", "ff2d95", "ff8a3c")]
random.seed(44)
ph = [random.uniform(0, 6.28) for _ in range(4)]
def hue(u, v):
    t = u * 0.9 + 0.10 * math.sin(v * 3.1 + ph[0] + u * 5) + 0.06 * math.sin(u * 14 + ph[1])
    c = pal(STOPS, t)
    k = 0.72 + 0.28 * math.sin(u * 9.0 + ph[2]) * math.sin(v * 2.4 + ph[3])   # slow brightness drift
    return (c[0] * k, c[1] * k, c[2] * k)
G = lowres_rgb(hue)
pat = ImageChops.multiply(G, Image.merge("RGB", [lum] * 3))
hot = ImageChops.multiply(Image.merge("RGB", [rim.point(lambda v: int(v * 0.15))] * 3),
                          Image.new("RGB", (W, H), (255, 240, 255)))
img = lowres_rgb(lambda u, v: (0.020, 0.014, 0.040 + 0.015 * v))
img = ImageChops.screen(ImageChops.screen(img, pat), hot)
img = glow(img, pat, radius=5, gain=0.45)
finish(img, "04-reaction-diffusion.jpg")
