#!/usr/bin/env python3
"""System weather: CPU load = wind, memory = water level, network = rain.
Left screen = real current state (read-only from /proc), right screen = made-up heavy load."""
import cairo, math, os, random, time
from PIL import Image, ImageFilter, ImageChops

W, H = 3840, 1080
HALF = W // 2
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/10-system-weather.jpg")
FONT = "Noto Sans Mono"


# ---------- shared drawing helpers ----------
class Canvas:
    def __init__(self):
        self.s = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
        self.c = cairo.Context(self.s)
        self.gs = cairo.ImageSurface(cairo.FORMAT_RGB24, W // 4, H // 4)
        self.g = cairo.Context(self.gs)
        self.g.scale(0.25, 0.25)
        for c in (self.c, self.g):
            c.set_line_cap(cairo.LINE_CAP_ROUND)
            c.set_line_join(cairo.LINE_JOIN_ROUND)

    def both(self):
        return (self.c, self.g)

    def line(self, pts, col, w=2.0, a=1.0, glow=1.0, close=False):
        for c in self.both():
            isg = c is self.g
            if isg and glow <= 0:
                continue
            c.set_source_rgba(col[0], col[1], col[2], min(1, a * glow) if isg else a)
            c.set_line_width(max(w * 1.6, 5) if isg else w)
            c.move_to(*pts[0])
            for p in pts[1:]:
                c.line_to(*p)
            if close:
                c.close_path()
            c.stroke()

    def mask(self, pathfn, col, a=1.0):
        """Opaque-ish fill on the picture; the same shape darkens the glow layer."""
        for c in self.both():
            pathfn(c)
            if c is self.g:
                c.set_source_rgba(0, 0, 0, a)
            else:
                c.set_source_rgba(col[0], col[1], col[2], a)
            c.fill()

    def text(self, x, y, s, size=20, col=(0.8, 0.85, 1.0), a=0.6):
        c = self.c
        c.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
        c.set_font_size(size)
        c.set_source_rgba(col[0], col[1], col[2], a)
        c.move_to(x, y)
        c.show_text(s)


def to_pil(surf):
    return Image.frombuffer("RGBA", (surf.get_width(), surf.get_height()), bytes(surf.get_data()),
                            "raw", "BGRA", surf.get_stride(), 1).convert("RGB")


def finish(cv, path, gain=1.6):
    img = to_pil(cv.s)
    g = to_pil(cv.gs)
    g = ImageChops.add(g.filter(ImageFilter.GaussianBlur(1.6)), g.filter(ImageFilter.GaussianBlur(9)))
    g = g.point(lambda v: min(255, int(v * gain))).resize((W, H), Image.BICUBIC)
    img = ImageChops.screen(img, g)
    noise = Image.effect_noise((W, H), 26).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), 0.3)
    assert img.size == (3840, 1080)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, quality=92)


# ---------- data ----------
def net_bytes():
    tot = 0
    for ln in open("/proc/net/dev").read().splitlines()[2:]:
        name, rest = ln.split(":", 1)
        name = name.strip()
        if name.startswith(("en", "wl", "eth")):
            f = rest.split()
            tot += int(f[0]) + int(f[8])
    return tot


def read_real():
    load = float(open("/proc/loadavg").read().split()[0])
    cores = os.cpu_count() or 1
    mi = {}
    for ln in open("/proc/meminfo"):
        k, v = ln.split(":", 1)
        mi[k] = int(v.split()[0])
    mem = 1 - mi["MemAvailable"] / mi["MemTotal"]
    b0 = net_bytes(); t0 = time.time()
    time.sleep(1.0)
    rate = (net_bytes() - b0) / (time.time() - t0)
    return dict(load=load, cores=cores, mem=mem, rate=rate)


def fmt_rate(r):
    for unit, d in (("MB/s", 1e6), ("kB/s", 1e3)):
        if r >= d:
            return "%.1f %s" % (r / d, unit)
    return "%d B/s" % r


def to_weather(d):
    wind = max(0.0, min(1.0, d["load"] / d["cores"]))
    rain = max(0.0, min(1.0, (math.log10(max(d["rate"], 1)) - 4) / 4))  # 10 kB/s .. 100 MB/s
    return wind, d["mem"], rain


# ---------- scene ----------
def terrain(x):
    return (790 - 400 * math.exp(-((x - 1250) / 330) ** 2) - 250 * math.exp(-((x - 480) / 230) ** 2)
            - 120 * math.exp(-((x - 1620) / 140) ** 2) + 10 * math.sin(x / 47.0) + 6 * math.sin(x / 19.0))


def water_y(mem):
    return 1000 - mem * 520


def tree(cv, rnd, x, y, size, wind):
    segs = []

    def br(x, y, ang, ln, d):
        if d == 0 or ln < 4:
            return
        ang += wind * 0.34 + rnd.uniform(-0.06, 0.06)
        x2 = x + math.sin(ang) * ln
        y2 = y - math.cos(ang) * ln
        segs.append((d, x, y, x2, y2))
        sp = rnd.uniform(0.32, 0.55) * (1 - 0.45 * wind)
        br(x2, y2, ang - sp, ln * rnd.uniform(0.66, 0.8), d - 1)
        br(x2, y2, ang + sp, ln * rnd.uniform(0.66, 0.8), d - 1)
        if rnd.random() < 0.3:
            br(x2, y2, ang, ln * 0.6, d - 1)

    D = 7
    br(x, y + 6, 0.0, size, D)
    for d, x1, y1, x2, y2 in segs:
        t = d / D
        col = (0.15 + 0.85 * t, 1.0 - 0.75 * t, 0.75 + 0.2 * t)  # tips mint -> trunk magenta
        cv.line([(x1, y1), (x2, y2)], col, w=1.4 + 3.2 * t, a=0.55 + 0.4 * t, glow=0.12 + 0.6 * t * t)
    # torn-off leaves in strong wind
    for _ in range(int(40 * wind ** 2)):
        lx = x + rnd.uniform(40, 520); ly = y - size * rnd.uniform(0.8, 3.2)
        cv.line([(lx, ly), (lx + rnd.uniform(10, 26), ly + rnd.uniform(-4, 4))], (0.3, 1.0, 0.8), 2, 0.8, 0.8)


def draw_half(cv, x0, wind, mem, rain, title, caption):
    rnd = random.Random(11)          # same terrain / trees for both halves
    wrnd = random.Random(5 + x0)     # weather randomness
    wy = water_y(mem)
    for c in cv.both():
        c.save(); c.rectangle(x0, 0, HALF, H); c.clip(); c.translate(x0, 0)
    c = cv.c
    storm = max(wind, rain)

    # sky
    g = cairo.LinearGradient(0, 0, 0, wy)
    k = 1 - 0.55 * storm
    g.add_color_stop_rgb(0.0, 0.015, 0.01, 0.06)
    g.add_color_stop_rgb(0.55, 0.10 * k, 0.03 * k, 0.22 * k + 0.03)
    g.add_color_stop_rgb(0.88, 0.50 * k, 0.08 * k, 0.42 * k)
    g.add_color_stop_rgb(1.0, 1.0 * k, 0.38 * k, 0.30 * k)
    c.set_source(g); c.rectangle(0, 0, HALF, H); c.fill()

    # stars
    for _ in range(int(260 * (1 - storm) ** 2)):
        sx, sy = wrnd.uniform(0, HALF), wrnd.uniform(0, wy * 0.7)
        c.set_source_rgba(0.9, 0.9, 1, wrnd.uniform(0.2, 0.9) * (1 - sy / wy))
        c.arc(sx, sy, wrnd.uniform(0.8, 2.0), 0, 7); c.fill()

    # sun (off-centre), striped synthwave style
    sx, sy, sr = 835, 380, 175
    for cc in cv.both():
        cc.save()
        cc.arc(sx, sy, sr, 0, 2 * math.pi); cc.clip()
        sg = cairo.LinearGradient(0, sy - sr, 0, sy + sr)
        dim = 1 - 0.45 * storm
        sg.add_color_stop_rgb(0, 1.0 * dim, 0.85 * dim, 0.30 * dim)
        sg.add_color_stop_rgb(1, 1.0 * dim, 0.10 * dim, 0.55 * dim)
        cc.set_source(sg); cc.paint_with_alpha(1.0 if cc is c else 0.55)
        cc.set_source_rgb(0.10 * k, 0.03 * k, 0.2 * k) if cc is c else cc.set_source_rgb(0, 0, 0)
        for i in range(7):
            yy = sy + sr * (-0.05 + i * 0.16)
            cc.rectangle(sx - sr, yy, 2 * sr, 4 + i * 3.2); cc.fill()
        cc.restore()

    # wind streaks in the sky
    for _ in range(int(10 + 45 * wind)):
        yy = wrnd.uniform(30, wy - 40); xx = wrnd.uniform(-300, HALF)
        ln = wrnd.uniform(0.5, 1.0) * (90 + 900 * wind)
        amp = wrnd.uniform(-1, 1) * (4 + 10 * wind)
        pts = [(xx + ln * i / 12, yy + amp * math.sin(i / 12 * math.pi * wrnd.choice((1, 2)))) for i in range(13)]
        col = wrnd.choice(((1.0, 0.55, 0.85), (0.55, 0.9, 1.0), (1.0, 0.8, 0.6)))
        cv.line(pts, col, w=1.5 + 1.5 * wrnd.random(), a=0.18 + 0.4 * wind * wrnd.random(), glow=0.5)

    # clouds (grow with rain)
    ncl = int(1 + 9 * rain + 3 * wind)
    blobs = []
    for i in range(ncl):
        cx = wrnd.uniform(0, HALF); cy = wrnd.uniform(60, 150 + 120 * storm)
        sc = wrnd.uniform(0.7, 1.3) * (0.7 + 0.9 * storm)
        for j in range(7):
            blobs.append((cx + (j - 3) * 62 * sc + wrnd.uniform(-15, 15), cy + wrnd.uniform(-22, 22) * sc,
                          wrnd.uniform(48, 86) * sc * (1 - abs(j - 3) * 0.13)))
    if blobs:
        for cc in cv.both():
            cc.new_path()
            for bx, by, br_ in blobs:
                cc.new_sub_path(); cc.arc(bx, by, br_, 0, 2 * math.pi)
            cc.set_source_rgba(0.85, 0.3, 1.0, 0.55 if cc is c else 0.35)
            cc.set_line_width(5 if cc is c else 9); cc.stroke_preserve()
            cc.set_source_rgba(0.07, 0.035, 0.15, 1) if cc is c else cc.set_source_rgba(0, 0, 0, 1)
            cc.fill()

    # land
    def land(cc):
        cc.move_to(0, H)
        for x in range(0, HALF + 1, 8):
            cc.line_to(x, terrain(x))
        cc.line_to(HALF, H); cc.close_path()
    cv.mask(land, (0.035, 0.015, 0.09))
    cv.line([(x, terrain(x)) for x in range(0, HALF + 1, 8)], (1.0, 0.25, 0.75), 2.6, 0.9, 0.8)
    # contour hatching on land
    for i in range(1, 9):
        pts = [(x, terrain(x) + i * i * 4.5 + 6 * math.sin(x / 90 + i)) for x in range(0, HALF + 1, 16)]
        cv.line(pts, (0.6, 0.2, 0.9), 1.5, 0.28 - i * 0.025, 0.25)

    # trees
    for tx in (300, 395, 480, 570, 660, 930, 1040, 1140, 1250, 1350, 1450, 1560, 1640, 1720):
        tree(cv, rnd, tx, terrain(tx), rnd.uniform(40, 74), wind)

    # tide pole (10 ticks = 0..100 % memory)
    px = 1790
    cv.line([(px, water_y(1.0) - 30), (px, H)], (1.0, 0.85, 0.3), 4, 1, 0.8)
    for i in range(11):
        yy = water_y(i / 10)
        cv.line([(px - (16 if i % 5 == 0 else 9), yy), (px + (16 if i % 5 == 0 else 9), yy)], (1.0, 0.85, 0.3), 3, 1, 0.6)
    cv.line([(px - 3, water_y(1.0) - 36), (px + 3, water_y(1.0) - 36)], (1.0, 0.3, 0.3), 9, 1, 1)

    # water body
    def waterp(cc):
        cc.rectangle(0, wy, HALF, H - wy)
    for cc in cv.both():
        waterp(cc)
        if cc is c:
            wg = cairo.LinearGradient(0, wy, 0, H)
            wg.add_color_stop_rgba(0, 0.05, 0.05, 0.30 - 0.1 * storm, 0.80)
            wg.add_color_stop_rgba(1, 0.01, 0.01, 0.06, 0.95)
            cc.set_source(wg)
        else:
            cc.set_source_rgba(0, 0, 0, 0.82)
        cc.fill()

    # sun reflection
    for i in range(46):
        t = i / 46
        yy = wy + 6 + (H - wy) * t ** 1.3
        hw = sr * (0.9 - 0.6 * t) * wrnd.uniform(0.3, 1.0)
        jx = wrnd.uniform(-1, 1) * (8 + 90 * wind) * (0.3 + t)
        cv.line([(sx + jx - hw, yy), (sx + jx + hw, yy)], (1.0, 0.45 + 0.3 * (1 - t), 0.45), 2.5, (0.75 - 0.5 * t) * (1 - 0.4 * storm), 0.6)

    # waves
    NR = 15
    for kx in range(NR):
        t = kx / (NR - 1)
        yk = wy + (H - wy) * t ** 1.5
        A = (1.2 + 24 * wind ** 1.2) * (0.3 + 0.9 * t)
        lam = (110 + 330 * t) * (1 - 0.25 * wind)
        ph = wrnd.uniform(0, 7); ph2 = wrnd.uniform(0, 7)
        pw = 1 + 2.5 * wind
        pts = []
        for x in range(-10, HALF + 11, 10):
            th = x / lam * 2 * math.pi + ph
            s = (0.5 + 0.5 * math.sin(th)) ** pw * 2 - 1
            pts.append((x, yk - A * s - A * 0.25 * math.sin(th * 2.7 + ph2)))
        col = (0.2 + 0.7 * t, 0.95 - 0.6 * t, 1.0)
        cv.line(pts, col, w=2.0 + 1.6 * t, a=0.9 - 0.25 * t, glow=0.9 if kx == 0 else 0.55)
        # foam flecks on crests when windy
        if wind > 0.4:
            for x, y in pts[::3]:
                if wrnd.random() < 0.25:
                    cv.line([(x, y - 4), (x + 14 + 30 * wind * wrnd.random(), y - 9)], (0.9, 1, 1), 2, 0.7, 0.6)

    # rain
    n = int(800 * rain ** 1.5)
    slant = math.tan(min(1.15, 0.1 + wind * 1.1))
    for _ in range(n):
        ln = wrnd.uniform(26, 70) * (0.6 + 0.6 * rain)
        x = wrnd.uniform(-600, HALF); y = wrnd.uniform(120, H)
        cv.line([(x, y), (x + ln * slant * 0.7, y + ln * 0.7)], (0.5, 0.8, 1.0), 1.6 + wrnd.random(),
                wrnd.uniform(0.2, 0.55), 0.2)
    for _ in range(n // 9):  # splash rings
        x = wrnd.uniform(0, HALF); y = wrnd.uniform(wy + 8, H)
        rr = wrnd.uniform(6, 22) * (0.5 + (y - wy) / (H - wy))
        for cc in cv.both():
            cc.save(); cc.translate(x, y); cc.scale(1, 0.3); cc.arc(0, 0, rr, 0, 2 * math.pi); cc.restore()
            cc.set_source_rgba(0.6, 0.9, 1, 0.5 if cc is c else 0.25); cc.set_line_width(1.6 if cc is c else 4); cc.stroke()

    # captions
    c.set_source_rgba(0, 0, 0.03, 0.6); c.rectangle(14, H - 78, 860, 66); c.fill()
    cv.g.set_source_rgba(0, 0, 0, 0.8); cv.g.rectangle(14, H - 78, 860, 66); cv.g.fill()
    cv.text(28, H - 52, title, 20, (1.0, 0.75, 0.95), 0.75)
    cv.text(28, H - 24, caption, 18, (0.8, 0.88, 1.0), 0.6)
    for cc in cv.both():
        cc.restore()


def main():
    t0 = time.time()
    real = read_real()
    fake = dict(load=round(real["cores"] * 0.93, 1), cores=real["cores"], mem=0.94, rate=85e6)
    cv = Canvas()
    for x0, d, title in ((0, real, "NOW (real)"), (HALF, fake, "HEAVY LOAD (made up)")):
        wind, mem, rain = to_weather(d)
        cap = "wind = load %.2f / %d cores   water = memory %d%%   rain = network %s" % (
            d["load"], d["cores"], round(d["mem"] * 100), fmt_rate(d["rate"]))
        draw_half(cv, x0, wind, mem, rain, title, cap)
    finish(cv, OUT)
    print("saved", OUT, "%.1fs" % (time.time() - t0), real)


if __name__ == "__main__":
    main()
