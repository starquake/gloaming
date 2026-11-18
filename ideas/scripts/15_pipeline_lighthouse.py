#!/usr/bin/env python3
"""Preview 15: build status lighthouse (left half passing, right half failing).
All data is made-up sample data. Output: 3840x1080 JPEG."""
import cairo, math, random, os
from PIL import Image, ImageFilter, ImageChops, ImageOps

W, H = 3840, 1080
OUT = os.path.expanduser("~/Pictures/Wallpapers/Generated/ideas/15-pipeline-lighthouse.jpg")
random.seed(15)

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
LEFT_LABEL, RIGHT_LABEL = "passing", "failing"      # left screen = green build, right screen = broken build

HZ = 640
LX = 1690                 # lighthouse stands left of the monitor seam (x=1920), not on it
LAMP = (LX, HZ - 318)
TEAL, RED, MAG = rgb("#2de2e6"), rgb("#ff2a4a"), rgb("#ff3cc7")


def smooth(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


def storm(x):             # 0 = calm (left), 1 = storm (right)
    return smooth((x - 1780) / 760)


# ---------- sky ----------
sky(HZ, [(0, "#04031a"), (0.45, "#120a38"), (0.74, "#3d1464"), (0.91, "#c12f7c"), (1, "#ff8a3c")])
for _ in range(900):
    x, y = random.uniform(0, W), random.uniform(0, 470)
    if random.random() < storm(x + 300):
        continue
    for ctx in (c, g):
        ctx.set_source_rgba(1, 0.95, 1, random.uniform(0.25, 0.95) * (1 - y / 470 * 0.7))
        ctx.arc(x, y, random.choice((0.7, 0.9, 1.2, 1.8)), 0, 7); ctx.fill()
sun(0.17 * W, HZ - 40, 200, HZ)

# storm side: darker, redder sky
lg = cairo.LinearGradient(1750, 0, 2900, 0)
lg.add_color_stop_rgba(0, 0.03, 0.01, 0.05, 0)
lg.add_color_stop_rgba(1, 0.05, 0.01, 0.05, 0.72)
c.set_source(lg); c.rectangle(0, 0, W, HZ); c.fill()
lg = cairo.LinearGradient(0, HZ - 150, 0, HZ)
lg.add_color_stop_rgba(0, 1, 0.1, 0.2, 0); lg.add_color_stop_rgba(1, 1, 0.12, 0.2, 0.5)
c.set_source(lg)
mk = cairo.LinearGradient(1900, 0, 2800, 0)
mk.add_color_stop_rgba(0, 0, 0, 0, 0); mk.add_color_stop_rgba(1, 0, 0, 0, 1)
c.mask(mk)

# storm clouds: low-res noise, blurred and upscaled, used as alpha (right side only)
def noise_field(cells, sigma, blur):
    n = Image.effect_noise(cells, sigma).filter(ImageFilter.GaussianBlur(blur))
    return ImageOps.autocontrast(n.resize((W // 4, HZ // 4), Image.BICUBIC), cutoff=1)


n1 = noise_field((60, 12), 90, 1.2)
n2 = noise_field((200, 36), 90, 1.0)
m = ImageChops.add(n1, n2, scale=2.0).point(lambda v: max(0, min(255, (v - 118) * 4.5)))
ramp = Image.new("L", (W // 4, HZ // 4))
ramp.putdata([int(255 * storm(x * 4 - 150) * (1 - (y * 4 / HZ) ** 2.2 * 0.75))
              for y in range(HZ // 4) for x in range(W // 4)])
m = ImageChops.multiply(m, ramp).filter(ImageFilter.GaussianBlur(2.5))
shade = Image.linear_gradient("L").resize((W // 4, HZ // 4))           # dark top -> lit underside
cloud = Image.merge("RGB", (shade.point(lambda v: 14 + v * 0.62), shade.point(lambda v: 7 + v * 0.07),
                            shade.point(lambda v: 24 + v * 0.2)))
cloud.putalpha(m)
cloud = cloud.resize((W, HZ), Image.BICUBIC)
buf = bytearray(cloud.convert("RGBa").tobytes("raw", "BGRa"))
cs = cairo.ImageSurface.create_for_data(buf, cairo.FORMAT_ARGB32, W, HZ, W * 4)
c.set_source_surface(cs, 0, 0); c.paint()

# lightning far right
for bx, a in ((3180, 1.0), (3560, 0.5)):
    pts = [(bx, 150)]
    while pts[-1][1] < HZ - 6:
        pts.append((pts[-1][0] + random.uniform(-38, 34), min(HZ - 4, pts[-1][1] + random.uniform(30, 70))))
    neon(poly(pts), rgb("#ffd9e6"), 2.6 * a + 0.6, a, 1.0)
    k = len(pts) // 2
    neon(poly([pts[k], (pts[k][0] + 60, pts[k][1] + 70), (pts[k][0] + 48, pts[k][1] + 130)]), rgb("#ffd9e6"), 1.5, a * 0.7, 0.8)

# ---------- beams ----------
def beam(xe, y0, y1, col, a0, core):
    lgb = cairo.LinearGradient(LAMP[0], 0, xe, 0)
    lgb.add_color_stop_rgba(0, *col, a0)
    lgb.add_color_stop_rgba(0.5, *col, a0 * 0.42)
    lgb.add_color_stop_rgba(1, *col, a0 * 0.12)
    for ctx in (c, g):
        ctx.set_source(lgb)
        ctx.move_to(*LAMP); ctx.line_to(xe, y0); ctx.line_to(xe, y1); ctx.close_path(); ctx.fill()
    for yy, aa in core:
        lgc = cairo.LinearGradient(LAMP[0], 0, xe, 0)
        lgc.add_color_stop_rgba(0, *col, aa); lgc.add_color_stop_rgba(1, *col, aa * 0.15)
        for ctx in (c, g):
            ctx.set_source(lgc); ctx.set_line_width(2.2)
            ctx.move_to(*LAMP); ctx.line_to(xe, yy); ctx.stroke()


beam(-10, LAMP[1] - 250, LAMP[1] + 70, TEAL, 0.5, [(LAMP[1] - 250, 0.9), (LAMP[1] + 70, 0.9), (LAMP[1] - 90, 0.35)])
beam(W + 10, LAMP[1] - 330, LAMP[1] + 190, RED, 0.62,
     [(LAMP[1] - 330, 1.0), (LAMP[1] + 190, 1.0), (LAMP[1] - 160, 0.45), (LAMP[1] - 20, 0.6), (LAMP[1] + 90, 0.4)])

# ---------- sea ----------
lg = cairo.LinearGradient(0, HZ, 0, H)
lg.add_color_stop_rgb(0, *rgb("#1c0a3c")); lg.add_color_stop_rgb(0.3, *rgb("#0c0626")); lg.add_color_stop_rgb(1, *rgb("#03020b"))
c.set_source(lg); c.rectangle(0, HZ, W, H - HZ); c.fill()
lg = cairo.LinearGradient(1800, 0, 2700, 0)                  # red wash under the storm
lg.add_color_stop_rgba(0, 0.5, 0.02, 0.1, 0); lg.add_color_stop_rgba(1, 0.5, 0.02, 0.1, 0.22)
c.set_source(lg); c.rectangle(0, HZ, W, H - HZ); c.fill()
neon(poly([(0, HZ), (1900, HZ)]), rgb("#ffd0a0"), 2.4, 0.9)

seacol = cairo.LinearGradient(1700, 0, 2500, 0)
seacol.add_color_stop_rgba(0, *TEAL, 1); seacol.add_color_stop_rgba(0.5, *MAG, 1); seacol.add_color_stop_rgba(1, *RED, 1)
ROWS = 22
for j in range(1, ROWS + 1):
    d = (j / ROWS) ** 1.9
    y0 = HZ + 6 + (H - HZ) * d
    ph = [random.uniform(0, 6.28) for _ in range(4)]
    pts = []
    x = -20
    while x <= W + 20:
        s = storm(x)
        calm = (1.0 + 4.5 * d) * math.sin(x / (55 + 150 * d) + ph[0])
        u = x / (38 + 115 * d)
        crest = abs(math.sin(u + ph[1])) ** 0.55                        # sharp, breaking crests
        rough = (8 + 50 * d) * (0.5 - crest) + (4 + 20 * d) * math.sin(u * 2.7 + ph[2]) \
            + (3 + 26 * d) * math.sin(x / (420 + 300 * d) + ph[3])
        pts.append((x, y0 + calm * (1 - s) + rough * s))
        x += 9
    for ctx, ww, aa in ((c, 1.2 + 2.2 * d, 0.45 + 0.5 * d), (g, 2.4 + 3.5 * d, 0.3 + 0.4 * d)):
        ctx.new_path(); poly(pts)(ctx)
        ctx.set_source(seacol); ctx.set_line_width(ww)
        ctx.push_group(); ctx.set_source(seacol); ctx.stroke(); ctx.pop_group_to_source(); ctx.paint_with_alpha(aa)
    # dark fill under each storm wave so nearer waves hide farther ones
    c.new_path(); poly(pts + [(W + 20, H), (-20, H)], True)(c)
    c.set_source_rgba(0.02, 0.01, 0.05, 0.38); c.fill()

# sun glitter on the calm side, red glints on the storm side
for _ in range(120):
    yy = HZ + 8 + random.uniform(0, 1) ** 1.6 * 260
    hw = random.uniform(8, 60) * (0.4 + (yy - HZ) / 200)
    xx = 0.17 * W + random.gauss(0, 60 + (yy - HZ) * 0.5)
    neon(poly([(xx - hw, yy), (xx + hw, yy)]), rgb("#ffb070"), 2, random.uniform(0.3, 0.8), 0.7)
for _ in range(70):
    yy = HZ + 14 + random.uniform(0, 1) ** 1.3 * 380
    xx = random.uniform(2100, W)
    hw = random.uniform(10, 50)
    neon(poly([(xx - hw, yy), (xx + hw, yy - random.uniform(-6, 6))]), RED, 2, random.uniform(0.2, 0.6) * storm(xx), 0.7)

# little sailboat on the calm side
bx, by = 880, HZ + 46
for ctx in (c,):
    ctx.new_path(); poly([(bx - 46, by), (bx + 50, by), (bx + 36, by + 14), (bx - 34, by + 14)], True)(ctx)
    ctx.set_source_rgb(*rgb("#080418")); ctx.fill()
neon(poly([(bx - 46, by), (bx + 50, by), (bx + 36, by + 14), (bx - 34, by + 14)], True), TEAL, 2, 0.9)
neon(poly([(bx, by), (bx, by - 92), (bx + 40, by - 8), (bx, by - 8)]), rgb("#ffffff"), 2, 0.9)
neon(poly([(bx - 6, by - 80), (bx - 34, by - 8), (bx - 6, by - 8)], True), rgb("#ffffff"), 1.6, 0.7)

# rain on the storm side
for _ in range(1500):
    x = random.uniform(1900, W + 100)
    if random.random() > storm(x - 100):
        continue
    y = random.uniform(-40, H)
    L = random.uniform(22, 60)
    for ctx, aa in ((c, random.uniform(0.08, 0.3)),):
        ctx.set_source_rgba(1, 0.75, 0.85, aa); ctx.set_line_width(1.3)
        ctx.move_to(x, y); ctx.line_to(x - L * 0.32, y + L); ctx.stroke()

# ---------- rock + lighthouse ----------
rock = [(LX - 330, HZ + 62), (LX - 290, HZ + 20), (LX - 230, HZ + 2), (LX - 190, HZ - 30), (LX - 120, HZ - 44),
        (LX - 70, HZ - 78), (LX + 60, HZ - 80), (LX + 105, HZ - 52), (LX + 170, HZ - 44), (LX + 215, HZ - 8),
        (LX + 290, HZ + 6), (LX + 345, HZ + 40), (LX + 380, HZ + 66)]
c.new_path(); poly(rock, True)(c); c.set_source_rgb(*rgb("#07031a")); c.fill()
rockcol = cairo.LinearGradient(LX - 60, 0, LX + 60, 0)
rockcol.add_color_stop_rgba(0, *TEAL, 1); rockcol.add_color_stop_rgba(1, *RED, 1)
for ctx, ww in ((c, 2.6), (g, 4.5)):
    ctx.new_path(); poly(rock)(ctx); ctx.set_source(rockcol); ctx.set_line_width(ww); ctx.stroke()
for a_, b_ in (((LX - 190, HZ - 30), (LX - 150, HZ + 30)), ((LX - 70, HZ - 78), (LX - 100, HZ + 10)),
               ((LX + 105, HZ - 52), (LX + 130, HZ + 26)), ((LX + 215, HZ - 8), (LX + 190, HZ + 46)),
               ((LX - 150, HZ + 30), (LX - 100, HZ + 10)), ((LX + 130, HZ + 26), (LX + 190, HZ + 46))):
    for ctx in (c,):
        ctx.new_path(); poly([a_, b_])(ctx); ctx.set_source(rockcol); ctx.set_line_width(1.2); ctx.stroke()

TB, TT = HZ - 78, LAMP[1] + 26           # tower bottom / top
wb, wt = 46, 27
tower = [(LX - wb, TB), (LX - wt, TT), (LX + wt, TT), (LX + wb, TB)]
c.new_path(); poly(tower, True)(c); c.set_source_rgb(*rgb("#0a0520")); c.fill()
for k in range(5):                        # painted bands
    if k % 2 == 0:
        f0, f1 = k / 5, (k + 1) / 5
        y_0, y_1 = TB + (TT - TB) * f0, TB + (TT - TB) * f1
        w0, w1 = wb + (wt - wb) * f0, wb + (wt - wb) * f1
        c.new_path(); poly([(LX - w0, y_0), (LX - w1, y_1), (LX + w1, y_1), (LX + w0, y_0)], True)(c)
        c.set_source_rgba(1, 0.24, 0.78, 0.30); c.fill()
neon(poly(tower, True), rgb("#ffffff"), 2.6, 1)
neon(poly([(LX - wt - 16, TT), (LX + wt + 16, TT)]), rgb("#ffffff"), 4, 1)             # gallery
neon(poly([(LX - wt - 16, TT), (LX - wt - 16, TT - 14), (LX + wt + 16, TT - 14), (LX + wt + 16, TT)]), rgb("#ffffff"), 1.6, 0.8)
lamp_box = [(LX - 20, TT), (LX - 20, TT - 50), (LX + 20, TT - 50), (LX + 20, TT)]
for ctx in (c, g):                        # lamp: teal half / red half
    ctx.set_source_rgb(*TEAL); ctx.rectangle(LX - 20, TT - 50, 20, 50); ctx.fill()
    ctx.set_source_rgb(*RED); ctx.rectangle(LX, TT - 50, 20, 50); ctx.fill()
    ctx.set_source_rgba(1, 1, 1, 0.9); ctx.arc(LX, LAMP[1], 9, 0, 7); ctx.fill()
neon(poly(lamp_box), rgb("#ffffff"), 2.2, 1)
roof = [(LX - 27, TT - 50), (LX, TT - 84), (LX + 27, TT - 50)]
c.new_path(); poly(roof, True)(c); c.set_source_rgb(*rgb("#0a0520")); c.fill()
neon(poly(roof, True), rgb("#ffffff"), 2.4, 1)
neon(poly([(LX, TT - 84), (LX, TT - 104)]), rgb("#ffffff"), 2, 0.9)
for k, yy in enumerate((TB - 40, TB - 110, TB - 178)):                             # windows
    for ctx in (c, g):
        ctx.set_source_rgb(*rgb("#ffe86b")); ctx.rectangle(LX - 5, yy, 10, 16); ctx.fill()
c.new_path(); c.rectangle(LX - 9, TB - 24, 18, 24); c.set_source_rgb(0.01, 0, 0.03); c.fill()
neon(lambda ctx: ctx.rectangle(LX - 9, TB - 24, 18, 24), rgb("#ffffff"), 1.5, 0.8)

# ---------- labels ----------
for x, s, col in ((960, LEFT_LABEL, TEAL), (2880, RIGHT_LABEL, RED)):
    for ctx in (c, g):
        ctx.new_path(); ctx.set_source_rgb(*col); ctx.arc(x - 62, 1017, 6, 0, 7); ctx.fill()
    text(s, x - 46, 1024, 22, (1, 1, 1), 0.9, "l", gk=0.3)

finish(OUT)
