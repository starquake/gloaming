#!/usr/bin/env python3
"""Disk city: the folders of ~/Pictures/Wallpapers as city districts.
District ground area = folder size (du -k --max-depth=2). Buildings inside a district are decoration."""
import cairo, math, os, random, subprocess, time
from PIL import Image, ImageFilter, ImageChops

W, H = 3840, 1080
ROOT = os.path.expanduser("~/Pictures/Wallpapers")
OUT = os.path.join(ROOT, "Generated/ideas/11-disk-city.jpg")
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
def read_sizes():
    out = subprocess.run(["du", "-k", "--max-depth=2", ROOT], capture_output=True, text=True).stdout
    sizes = {}
    for ln in out.splitlines():
        kb, path = ln.split("\t", 1)
        rel = os.path.relpath(path, ROOT)
        sizes[() if rel == "." else tuple(rel.split(os.sep))] = int(kb)
    total = sizes[()]
    items = []
    tops = [k for k in sizes if len(k) == 1]
    for t in tops:
        kids = [k for k in sizes if len(k) == 2 and k[0] == t[0]]
        if kids:
            for k in kids:
                items.append((k[1], sizes[k]))
            rest = sizes[t] - sum(sizes[k] for k in kids)
            if rest > 0:
                items.append((t[0] + "/ loose files", rest))
        else:
            items.append((t[0], sizes[t]))
    rest = total - sum(sizes[t] for t in tops)
    if rest > 0:
        items.append(("Wallpapers/ loose files", rest))
    items.sort(key=lambda i: -i[1])
    return total, items


def fmt(kb):
    if kb >= 1024 * 1024:
        return "%.1f GiB" % (kb / 1048576)
    if kb >= 1024:
        return "%.0f MiB" % (kb / 1024)
    return "%d kB" % kb


# ---------- squarified treemap ----------
def squarify(items, x, y, w, h):
    """items: [(name, area)] sorted desc, areas already scaled to w*h. Returns [(name, x, y, w, h)]."""
    res = []
    items = list(items)

    def worst(row, side):
        s = sum(a for _, a in row)
        return max(max(side * side * a / (s * s), s * s / (side * side * a)) for _, a in row)

    while items:
        side = min(w, h)
        row = [items.pop(0)]
        while items and worst(row + [items[0]], side) <= worst(row, side):
            row.append(items.pop(0))
        s = sum(a for _, a in row)
        if w >= h:   # column on the left
            cw = s / h
            yy = y
            for n, a in row:
                res.append((n, x, yy, cw, a / cw)); yy += a / cw
            x += cw; w -= cw
        else:        # row on top
            rh = s / w
            xx = x
            for n, a in row:
                res.append((n, xx, y, a / rh, rh)); xx += a / rh
            y += rh; h -= rh
    return res


# ---------- scene ----------
U, V = 3000.0, 1500.0
KX, KY = 0.20, 0.5
X0, Y0 = 130.0, 290.0


def P(u, v, h=0.0):
    return (X0 + u + KX * v, Y0 + v * KY - h)


PALETTE = [(0.1, 0.9, 1.0), (1.0, 0.2, 0.75), (1.0, 0.62, 0.15), (0.45, 1.0, 0.4),
           (0.65, 0.4, 1.0), (1.0, 0.92, 0.3), (1.0, 0.4, 0.4), (0.3, 0.6, 1.0)]


def poly(pts):
    def f(c):
        c.move_to(*pts[0])
        for p in pts[1:]:
            c.line_to(*p)
        c.close_path()
    return f


def building(cv, rnd, u0, v0, u1, v1, h, col, lit=0.35):
    r, g, b = col
    A, B = P(u0, v0), P(u0, v1)
    C, D = P(u1, v1), P(u1, v0)
    At, Bt, Ct, Dt = P(u0, v0, h), P(u0, v1, h), P(u1, v1, h), P(u1, v0, h)
    cv.mask(poly([A, B, Bt, At]), (r * 0.05, g * 0.05, b * 0.05 + 0.02))
    cv.mask(poly([B, C, Ct, Bt]), (r * 0.10 + 0.01, g * 0.10 + 0.01, b * 0.10 + 0.04))
    cv.mask(poly([At, Bt, Ct, Dt]), (r * 0.11 + 0.01, g * 0.11 + 0.01, b * 0.11 + 0.04))
    # windows on the front face
    cols = int((u1 - u0 - 8) / 13); rows = int((h - 8) / 15)
    if cols > 0 and rows > 0:
        wc = rnd.choice(((1.0, 0.9, 0.55), (0.6, 0.95, 1.0), (1.0, 0.6, 0.9), col))
        for c in cv.both():
            any_ = False
            st = random.Random(int(u0 * 7 + v1 * 13))
            for i in range(cols):
                for j in range(rows):
                    if st.random() < lit:
                        c.rectangle(B[0] + 6 + i * 13, B[1] - 12 - j * 15, 6, 7); any_ = True
            if any_:
                c.set_source_rgba(wc[0], wc[1], wc[2], 0.9 if c is cv.c else 0.45)
                c.fill()
    cv.line([B, Bt], col, 1.5, 0.5, 0.2)
    cv.line([C, Ct], col, 1.5, 0.5, 0.2)
    cv.line([A, At], col, 1.2, 0.35, 0.0)
    k = min(1.0, h / 130.0)
    cv.line([At, Bt, Ct, Dt], col, 1.8 + 1.2 * k, 0.45 + 0.55 * k, 0.12 + 0.7 * k, close=True)


def main():
    t0 = time.time()
    total, items = read_sizes()
    rnd = random.Random(42)
    cv = Canvas()
    c = cv.c

    # background + ground grid
    g = cairo.LinearGradient(0, 0, 0, H)
    g.add_color_stop_rgb(0, 0.03, 0.01, 0.08)
    g.add_color_stop_rgb(1, 0.01, 0.02, 0.06)
    c.set_source(g); c.paint()
    rg = cairo.RadialGradient(1150, 600, 50, 1150, 600, 1900)
    rg.add_color_stop_rgba(0, 0.35, 0.05, 0.5, 0.35); rg.add_color_stop_rgba(1, 0, 0, 0, 0)
    c.set_source(rg); c.paint()
    for i in range(-20, 60):
        u = i * 100
        cv.line([P(u, -700), P(u, 2000)], (0.5, 0.25, 0.9), 1.3, 0.13, 0.0)
    for j in range(-7, 21):
        v = j * 100
        cv.line([P(-2000, v), P(6000, v)], (0.5, 0.25, 0.9), 1.3, 0.13, 0.0)

    # layout (true areas; a district smaller than ~1 px would vanish, none are forced bigger)
    scale = U * V / sum(a for _, a in items)
    rects = squarify([(n, a * scale) for n, a in items if a > 0], 0, 0, U, V)
    size_of = dict(items)
    colour = {n: PALETTE[i % len(PALETTE)] for i, (n, _) in enumerate(items)}

    boxes = []
    biggest = max(rects, key=lambda r: r[3] * r[4])
    for name, x, y, w, h in rects:
        col = colour[name]
        # district ground + neon border
        gp = [P(x + 5, y + 5), P(x + w - 5, y + 5), P(x + w - 5, y + h - 5), P(x + 5, y + h - 5)]
        cv.mask(poly(gp), (col[0] * 0.06 + 0.01, col[1] * 0.06 + 0.01, col[2] * 0.06 + 0.03), 0.92)
        cv.line(gp, col, 3.5, 1.0, 1.0, close=True)
        m = 22 if min(w, h) > 120 else min(w, h) * 0.18
        iw, ih = w - 2 * m, h - 2 * m
        if iw < 6 or ih < 6:
            continue
        cell = 104 if w * h > 400000 else 84
        nc, nr = max(1, round(iw / cell)), max(1, round(ih / cell))
        cw, ch = iw / nc, ih / nr
        gap = min(20, cw * 0.2, ch * 0.2)
        dscale = rnd.uniform(0.7, 1.2)
        # downtown centre of the biggest district, kept left of the monitor seam
        dcx, dcy = x + w * 0.33, y + h * 0.52
        for i in range(nc):
            for j in range(nr):
                u0, v0 = x + m + i * cw + gap / 2, y + m + j * ch + gap / 2
                u1, v1 = u0 + cw - gap, v0 + ch - gap
                if rnd.random() < 0.07 and nc * nr > 6:      # park
                    boxes.append((v1, -u0, "park", (u0, v0, u1, v1, 0, col)))
                    continue
                ins = rnd.uniform(0, 0.12)
                du, dv = (u1 - u0) * ins, (v1 - v0) * ins
                hh = rnd.uniform(10, 46) * dscale
                if rnd.random() < 0.12:
                    hh *= 1.9
                if (name, x, y, w, h) == biggest:
                    d2 = ((u0 - dcx) / 430) ** 2 + ((v0 - dcy) / 300) ** 2
                    hh += 330 * math.exp(-d2) * rnd.uniform(0.35, 1.0)
                    d3 = ((u0 - x - w * 0.8) / 260) ** 2 + ((v0 - y - h * 0.3) / 200) ** 2
                    hh += 150 * math.exp(-d3) * rnd.uniform(0.3, 1.0)
                hh = min(hh, max(18, (u1 - u0) * 4.5))
                boxes.append((v1, -u0, "b", (u0 + du, v0 + dv, u1 - du, v1 - dv, hh, col)))
        # street traffic: tiny light streaks
        for _ in range(int(nc * nr * 0.5)):
            if rnd.random() < 0.5:
                uu = x + m + rnd.randint(0, nc) * cw; vv = y + m + rnd.uniform(0, ih)
                a, b = P(uu, vv), P(uu, vv + rnd.uniform(8, 26))
            else:
                vv = y + m + rnd.randint(0, nr) * ch; uu = x + m + rnd.uniform(0, iw)
                a, b = P(uu, vv), P(uu + rnd.uniform(8, 26), vv)
            cv.line([a, b], rnd.choice(((1, 1, 0.85), (1, 0.25, 0.25))), 2.2, 0.9, 0.6)

    boxes.sort(key=lambda b: (b[0], b[1]))
    tallest = None
    for _, _, kind, (u0, v0, u1, v1, hh, col) in boxes:
        if kind == "park":
            for _ in range(7):
                px, py = P(rnd.uniform(u0, u1), rnd.uniform(v0, v1))
                cv.line([(px, py), (px, py - rnd.uniform(5, 11))], (0.3, 1.0, 0.5), 3, 0.9, 0.5)
            continue
        building(cv, rnd, u0, v0, u1, v1, hh, col)
        if tallest is None or hh > tallest[4]:
            tallest = (u0, v0, u1, v1, hh, col)
    # antenna on the landmark tower
    u0, v0, u1, v1, hh, col = tallest
    ax, ay = P((u0 + u1) / 2, (v0 + v1) / 2, hh)
    cv.line([(ax, ay), (ax, ay - 70)], (1, 1, 1), 2.5, 0.9, 0.5)
    cv.line([(ax - 2, ay - 72), (ax + 2, ay - 72)], (1, 0.2, 0.2), 9, 1, 1)

    # labels: sign pole at the far-left corner for big districts, leader into the margin for small ones
    c.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    c.set_font_size(22)
    small = []
    for name, x, y, w, h in rects:
        txt = "%s  %s" % (name, fmt(size_of[name]))
        tw = c.text_extents(txt).x_advance
        col = colour[name]
        if w > tw + 60 and h > 200:
            bx, by = P(x + 5, y + 5)
            ty = by - 78
            cv.line([(bx, by), (bx, ty)], col, 2.5, 1, 0.6)
            c.set_source_rgba(0.01, 0.01, 0.05, 0.85); c.rectangle(bx, ty - 30, tw + 28, 38); c.fill()
            cv.line([(bx, ty - 30), (bx + tw + 28, ty - 30), (bx + tw + 28, ty + 8), (bx, ty + 8)], col, 1.8, 0.9, 0.4, close=True)
            cv.text(bx + 14, ty - 3, txt, 22, (1, 1, 1), 0.92)
        else:
            small.append((P(x + w / 2, y + h / 2), txt, col))
    small.sort(key=lambda s: s[0][1])
    lx = X0 + U + KX * V + 70
    ly = None
    for (px, py), txt, col in small:
        ty = py - 60 if ly is None else max(py - 60, ly + 44)
        ly = ty
        tw = c.text_extents(txt).x_advance
        cv.line([(px, py), (lx - 30, ty), (lx, ty)], col, 2, 0.9, 0.5)
        cv.line([(px - 3, py), (px + 3, py)], col, 8, 1, 0.9)
        c.set_source_rgba(0.01, 0.01, 0.05, 0.85); c.rectangle(lx, ty - 22, tw + 24, 36); c.fill()
        cv.text(lx + 12, ty + 4, txt, 22, (1, 1, 1), 0.9)

    cv.text(28, 40, "disk city  ~/Pictures/Wallpapers  %s   district area = folder size (du)" % fmt(total),
            18, (0.8, 0.88, 1.0), 0.6)
    finish(cv, OUT, gain=1.5)
    print("saved", OUT, "%.1fs" % (time.time() - t0), items)


if __name__ == "__main__":
    main()
