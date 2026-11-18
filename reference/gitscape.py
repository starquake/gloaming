#!/usr/bin/env python3
"""gitscape - your git history of the past year as a retrowave skyline (7680x2160).

One building per week, oldest on the left, this week on the right with a
beacon. Its seven columns of windows are the days, Monday first, and every lit
window is one commit of that day, coloured by the repository it went into. A
week is as tall as its busiest day, so busy weeks are towers and quiet ones
are low. Behind the city a striped sun sets between wireframe
mountains; in front it mirrors in water under a neon grid.

    ./gitscape.py                         # repos under ~/src, the past 365 days
    ./gitscape.py --root ~/code --days 180
    ./gitscape.py --author someone@example.com -o city.png

Only commit dates and repository names are read; nothing leaves this machine.
"""

import argparse
import collections
import datetime
import math
import pathlib
import random
import subprocess

import cairo
from PIL import Image, ImageChops, ImageFilter

REPO_COLOURS = ["#00f0ff", "#ff2bd6", "#ffe14a", "#39ff88", "#ff6a2b", "#9d4dff"]
OTHER = "#b9a6ff"
HORIZON = 0.66


def hexc(h):
    return tuple(int(h[i:i + 2], 16) / 255 for i in (1, 3, 5))


def git(repo, *args):
    return subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True).stdout


def collect(root, author, since, depth):
    """{date: [repo name, ...]}: one entry per commit by `author` since `since`."""
    root = pathlib.Path(root).expanduser()
    found = subprocess.run(["find", str(root), "-maxdepth", str(depth), "-name", ".git", "-prune"],
                           capture_output=True, text=True).stdout.split("\n")
    days, seen = collections.defaultdict(list), set()
    for g in filter(None, found):
        repo = pathlib.Path(g).parent
        log = git(repo, "log", "--all", f"--author={author}", f"--since={since.isoformat()}",
                  "--format=%H %ad", "--date=short")
        for line in log.splitlines():
            sha, _, day = line.partition(" ")
            if sha not in seen:            # the same commit in two clones counts once
                seen.add(sha)
                days[datetime.date.fromisoformat(day)].append(repo.name)
    return days


def render(width, height, days, today, span, legend):
    s = height / 2160
    hz = HORIZON * height
    rng = random.Random(today.toordinal())
    base = cairo.ImageSurface(cairo.FORMAT_RGB24, width, height)
    glow = cairo.ImageSurface(cairo.FORMAT_RGB24, width, height)
    b, g = cairo.Context(base), cairo.Context(glow)

    # Sky: night above, a retrowave sunset at the horizon
    grad = cairo.LinearGradient(0, 0, 0, hz)
    for stop, col in ((0, "#03010c"), (0.40, "#0f0430"), (0.70, "#3a0c66"), (0.88, "#a01a7a"),
                      (1, "#ff5a4a")):
        grad.add_color_stop_rgb(stop, *hexc(col))
    b.set_source(grad)
    b.paint()
    for _ in range(int(1600 * width / 7680)):
        x, y = rng.uniform(0, width), 0.8 * hz * rng.random() ** 1.5
        b.set_source_rgba(1, 1, 1, rng.uniform(0.15, 0.8) * (1 - y / hz) ** 0.6)
        b.arc(x, y, rng.uniform(0.6, 1.8) * s, 0, 2 * math.pi)
        b.fill()

    # The sun: half sunk behind the city, cut into stripes that widen downwards
    sx, sr = 0.72 * width, 0.30 * height
    sy = hz - 0.55 * sr
    halo = cairo.RadialGradient(sx, sy, sr * 0.9, sx, sy, sr * 2.2)
    halo.add_color_stop_rgba(0, 1.0, 0.35, 0.55, 0.30)
    halo.add_color_stop_rgba(1, 1.0, 0.35, 0.55, 0.0)
    b.set_source(halo)
    b.rectangle(0, 0, width, hz)
    b.fill()
    for ctx in (b, g):
        ctx.save()
        ctx.rectangle(0, 0, width, hz)
        ctx.clip()
        ctx.arc(sx, sy, sr, 0, 2 * math.pi)
        ctx.clip()
        y, k = sy - sr, 0
        while y < hz:                        # bands of sun, with gaps from the middle down
            t = max(0.0, (y - (sy - 0.25 * sr)) / (hz - (sy - 0.25 * sr)))
            band, gap = sr * (0.13 - 0.07 * t), sr * (0.02 + 0.075 * t) if y > sy - 0.25 * sr else 0
            if y <= sy - 0.25 * sr:
                band = (sy - 0.25 * sr) - y + 1
            ctx.rectangle(sx - sr, y, 2 * sr, band)
            y += band + gap
            k += 1
        fill = cairo.LinearGradient(0, sy - sr, 0, hz)
        for stop, col in ((0, "#fff27a"), (0.45, "#ffb03a"), (0.75, "#ff4d8a"), (1, "#d81e9a")):
            fill.add_color_stop_rgba(stop, *hexc(col), 1.0 if ctx is b else 0.75)
        ctx.set_source(fill)
        ctx.fill()
        ctx.restore()

    # Wireframe mountains behind the city, lower where the sun is
    pts, x, i = [], -0.05 * height, 0
    while x < width + 0.3 * height:
        clear = min(1.0, abs(x - sx) / (0.22 * width)) ** 1.5
        pts.append((x, hz - rng.uniform(0.45, 1.0) * 0.24 * height * (0.25 + 0.75 * clear)
                    * (1.0 if i % 2 else 0.45)))
        x += rng.uniform(0.10, 0.20) * height
        i += 1
    for ctx in (b, g):
        ctx.move_to(pts[0][0], hz)
        for q in pts:
            ctx.line_to(*q)
        ctx.line_to(pts[-1][0], hz)
        ctx.close_path()
        if ctx is b:
            fill = cairo.LinearGradient(0, hz - 0.24 * height, 0, hz)
            fill.add_color_stop_rgb(0, *hexc("#1a0a3c"))
            fill.add_color_stop_rgb(1, *hexc("#0a0420"))
            ctx.set_source(fill)
        else:
            ctx.set_source_rgb(0, 0, 0)
        ctx.fill()
        ctx.set_line_join(cairo.LINE_JOIN_ROUND)
        for k in range(1, len(pts) - 1):         # facets running down from every peak
            px, py = pts[k]
            for bx in ((pts[k - 1][0] + px) / 2, px, (px + pts[k + 1][0]) / 2):
                ctx.move_to(px, py)
                ctx.line_to(bx, hz)
        ctx.set_source_rgba(*hexc("#b04dff"), 0.40 if ctx is b else 0.22)
        ctx.set_line_width((1.5 if ctx is b else 3.5) * s)
        ctx.stroke()
        ctx.move_to(*pts[0])
        for q in pts[1:]:
            ctx.line_to(*q)
        ctx.set_source_rgba(*hexc("#ff4dd2"), 0.85 if ctx is b else 0.5)
        ctx.set_line_width((2.4 if ctx is b else 6) * s)
        ctx.stroke()

    # Repositories, busiest first, each with its own colour
    counts = collections.Counter(r for repos in days.values() for r in repos)
    colour = {name: hexc(REPO_COLOURS[i]) if i < len(REPO_COLOURS) else hexc(OTHER)
              for i, (name, _) in enumerate(counts.most_common())}

    # The city: one building per week. Its seven columns of windows are the
    # days (Monday on the left); a lit window is a commit of that day.
    first = today - datetime.timedelta(days=span - 1)
    margin = 0.012 * width
    pitch = (width - 2 * margin) / span
    busiest = max((len(v) for v in days.values()), default=1)
    row_h = min(46 * s, 0.50 * height / (busiest + 2))
    dark, edge_dim = hexc("#0a0418"), hexc("#3a2a6a")
    unlit = hexc("#1a1034")

    # A row of plain dark blocks behind, so the gaps between weeks are not empty
    x = 0.0
    while x < width:
        bw, bh = rng.uniform(2.5, 6) * pitch, rng.uniform(0.6, 2.6) * row_h
        for ctx in (b, g):
            ctx.set_source_rgb(*(hexc("#120828") if ctx is b else (0, 0, 0)))
            ctx.rectangle(x, hz - bh, bw, bh)
            ctx.fill()
        x += bw + rng.uniform(0, 1.5) * pitch

    weeks = collections.defaultdict(list)          # Monday -> its days within the period
    for i in range(span):
        day = first + datetime.timedelta(days=i)
        weeks[day - datetime.timedelta(days=day.weekday())].append(day)
    beacon = (margin + (span - 0.5) * pitch, hz)
    for monday, members in sorted(weeks.items()):
        i0 = (monday - first).days                  # may be before the period starts
        x0, bw = margin + i0 * pitch + 0.45 * pitch, 6.1 * pitch
        per_day = {day.weekday(): days.get(day, []) for day in members}
        most = max((len(v) for v in per_day.values()), default=0)
        rows = max(2, most + 1) if most else rng.choice((1, 2, 2, 3))
        bh = (rows + 0.7) * row_h
        y0 = hz - bh
        everything = [r for v in per_day.values() for r in v]
        main = colour[collections.Counter(everything).most_common(1)[0][0]] if everything else None
        cell = bw / 7
        ww, wh = cell * 0.56, row_h * 0.56
        tall, mast = rows >= 4, rows >= 9
        for ctx in (b, g):
            is_glow = ctx is g
            ctx.rectangle(x0, y0, bw, bh)
            if tall:                                # a block on the roof
                ctx.rectangle(x0 + bw * 0.30, y0 - 0.5 * row_h, bw * 0.40, 0.5 * row_h)
            ctx.set_source_rgb(*((0, 0, 0) if is_glow else dark))
            ctx.fill()
            if is_glow and not main:
                continue                            # empty weeks do not glow
            ctx.set_source_rgba(*(main or edge_dim), (0.55 if is_glow else 0.9) if main else 0.7)
            ctx.set_line_width((4.5 if is_glow else 1.8) * s)
            ctx.rectangle(x0, y0, bw, bh)
            if tall:
                ctx.rectangle(x0 + bw * 0.30, y0 - 0.5 * row_h, bw * 0.40, 0.5 * row_h)
            if mast:                                # and an antenna on the tallest
                ctx.move_to(x0 + bw * 0.5, y0 - 0.5 * row_h)
                ctx.line_to(x0 + bw * 0.5, y0 - (0.5 + 0.12 * rows) * row_h)
            ctx.move_to(x0, y0 + 0.28 * row_h)     # roof ledge
            ctx.line_to(x0 + bw, y0 + 0.28 * row_h)
            ctx.stroke()
        for wd, repos in per_day.items():
            repos = sorted(repos, key=lambda r: -counts[r])
            slots = list(range(rows))               # which floors are lit: scattered, like a real building
            random.Random(monday.toordinal() * 7 + wd).shuffle(slots)
            lit = dict(zip(slots, repos))
            wx = x0 + cell * wd + (cell - ww) / 2
            for row in range(rows):
                wy = y0 + row_h * (0.55 + row)
                if row in lit:
                    for ctx in (b, g):
                        ctx.set_source_rgba(*colour[lit[row]], 0.95 if ctx is b else 0.85)
                        ctx.rectangle(wx, wy, ww, wh)
                        ctx.fill()
                else:
                    b.set_source_rgb(*unlit)
                    b.rectangle(wx, wy, ww, wh)
                    b.fill()
        if today in members:
            beacon = (x0 + cell * (today.weekday() + 0.5), y0)

    # Today: a beacon above today's column of this week's building
    tx, ty = beacon
    for ctx in (b, g):
        beam = cairo.LinearGradient(0, ty, 0, ty - 0.42 * height)
        beam.add_color_stop_rgba(0, 1, 1, 1, 0.75 if ctx is b else 0.6)
        beam.add_color_stop_rgba(1, 1, 1, 1, 0.0)
        ctx.set_source(beam)
        ctx.set_line_width(3 * s)
        ctx.move_to(tx, ty)
        ctx.line_to(tx, ty - 0.42 * height)
        ctx.stroke()
        ctx.set_source_rgb(1, 0.3, 0.4)
        ctx.arc(tx, ty - 6 * s, 6 * s, 0, 2 * math.pi)
        ctx.fill()

    # Put sky and city together, then mirror them in the water
    for surf in (base, glow):
        surf.flush()
    img = Image.frombuffer("RGB", (width, height), bytes(base.get_data()), "raw", "BGRX",
                           base.get_stride(), 1)
    glow_img = Image.frombuffer("RGB", (width, height), bytes(glow.get_data()), "raw", "BGRX",
                                glow.get_stride(), 1)
    small = glow_img.resize((width // 4, height // 4), Image.BILINEAR)
    wide = small.filter(ImageFilter.GaussianBlur(14 * s)).resize((width, height), Image.BICUBIC)
    tight = small.filter(ImageFilter.GaussianBlur(3 * s)).resize((width, height), Image.BICUBIC)
    img = ImageChops.screen(img, ImageChops.screen(wide, tight))

    hy, depth = round(hz), height - round(hz)
    water = img.crop((0, hy - depth, width, hy)).transpose(Image.FLIP_TOP_BOTTOM)
    water = water.filter(ImageFilter.GaussianBlur(2.5 * s))
    # Ripples: shift every few rows a little sideways, more towards the front
    rippled = Image.new("RGB", (width, depth))
    y = 0
    while y < depth:
        band = max(2, round((2 + 10 * y / depth) * s))
        shift = round(math.sin(y * 0.11 / s + rng.uniform(0, 1)) * (2 + 14 * y / depth) * s)
        rippled.paste(ImageChops.offset(water.crop((0, y, width, y + band)), shift, 0), (0, y))
        y += band
    fade = Image.new("L", (1, depth))
    fade.putdata([round(255 * (0.55 - 0.40 * y / depth)) for y in range(depth)])
    tint = Image.new("RGB", (width, depth), tuple(round(255 * c) for c in hexc("#04020e")))
    img.paste(Image.composite(rippled, tint, fade.resize((width, depth), Image.NEAREST)), (0, hy))

    # A neon grid on the water, running to the horizon under the sun
    cover = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
    c = cairo.Context(cover)
    grid = hexc("#ff3dc8")
    for wide, alpha in ((7.0, 0.10), (1.8, 0.55)):          # a soft glow, then the line itself
        z = 1.0
        while z < 60:
            y = hz + (height - hz) / z
            c.set_source_rgba(*grid, alpha * min(1.0, 5 / z))
            c.set_line_width(wide * s * min(1.0, 3 / z + 0.35))
            c.move_to(0, y)
            c.line_to(width, y)
            c.stroke()
            z *= 1.22
        fan = cairo.LinearGradient(0, hz, 0, height)
        fan.add_color_stop_rgba(0, *grid, 0.0)
        fan.add_color_stop_rgba(0.2, *grid, alpha * 0.35)
        fan.add_color_stop_rgba(1, *grid, alpha)
        c.set_source(fan)
        c.set_line_width(wide * s)
        for k in range(-60, 61):
            c.move_to(sx + k * 0.012 * width, hz)
            c.line_to(sx + k * 0.16 * width, height)
        c.stroke()

    # Month names along the waterline, and which colour is which repository
    c.select_font_face("sans-serif", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    c.set_source_rgba(1, 0.4, 0.85, 0.8)
    c.set_line_width(2 * s)
    c.move_to(0, hz)
    c.line_to(width, hz)
    c.stroke()
    c.set_font_size(26 * s)
    for i in range(span):
        day = first + datetime.timedelta(days=i)
        if day.day == 1:
            x = margin + i * pitch
            c.set_source_rgba(1, 1, 1, 0.35)
            c.move_to(x, hz)
            c.line_to(x, hz + 14 * s)
            c.stroke()
            c.set_source_rgba(1, 1, 1, 0.6)
            c.move_to(x + 8 * s, hz + 34 * s)
            c.show_text(day.strftime("%b %Y" if day.month == 1 or i < 31 else "%b").upper())
    if legend:
        c.set_font_size(24 * s)
        x, y = margin, height - 30 * s
        for name, n in counts.most_common(len(REPO_COLOURS)):
            c.set_source_rgba(*colour[name], 0.9)
            c.rectangle(x, y - 16 * s, 16 * s, 16 * s)
            c.fill()
            label = f"{name}  {n}"
            c.set_source_rgba(1, 1, 1, 0.55)
            c.move_to(x + 26 * s, y)
            c.show_text(label)
            x += 26 * s + c.text_extents(label).x_advance + 40 * s
    cover.flush()
    over = Image.frombuffer("RGBA", (width, height), bytes(cover.get_data()), "raw", "BGRa",
                            cover.get_stride(), 1)
    img = Image.alpha_composite(img.convert("RGBA"), over).convert("RGB")

    noise = Image.effect_noise((width, height), 10).convert("RGB")
    img = Image.blend(img, ImageChops.overlay(img, noise), 0.3)

    # Old-screen finish: a slight colour fringe, scanlines, darker corners
    shift = max(1, round(2 * s))
    r, gr, bl = img.split()
    img = Image.merge("RGB", (ImageChops.offset(r, shift, 0), gr, ImageChops.offset(bl, -shift, 0)))
    vig = Image.radial_gradient("L").resize((width, height), Image.BILINEAR)
    vig = vig.point(lambda v: int(255 * (1 - 0.28 * (v / 255) ** 2)))
    pitch_px = max(2, round(4 * s))
    lines = Image.new("L", (1, height))
    lines.putdata([222 if y % pitch_px == pitch_px - 1 else 255 for y in range(height)])
    mult = ImageChops.multiply(vig, lines.resize((width, height), Image.NEAREST))
    return ImageChops.multiply(img, Image.merge("RGB", (mult, mult, mult)))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("--root", default="~/src", help="folder to search for repositories (default ~/src)")
    ap.add_argument("--depth", type=int, default=8, help="how deep to search (default 8)")
    ap.add_argument("--author", help="author e-mail (default: git config user.email)")
    ap.add_argument("--days", type=int, default=365, help="how far back (default 365)")
    ap.add_argument("--size", default="7680x2160", help="WxH (default 7680x2160)")
    ap.add_argument("--no-legend", dest="legend", action="store_false",
                    help="leave out the repository names at the bottom")
    ap.add_argument("-o", "--output", default="gitscape.png", help="output file (default gitscape.png)")
    args = ap.parse_args()

    author = args.author or subprocess.run(["git", "config", "--global", "user.email"],
                                           capture_output=True, text=True).stdout.strip()
    if not author:
        raise SystemExit("No author: set git config user.email or pass --author")
    today = datetime.date.today()
    days = collect(args.root, author, today - datetime.timedelta(days=args.days - 1), args.depth)
    width, height = (int(v) for v in args.size.lower().split("x"))
    img = render(width, height, days, today, args.days, args.legend)
    if args.output.lower().endswith((".jpg", ".jpeg")):
        img.save(args.output, quality=92, subsampling=0)
    else:
        img.save(args.output)
    total = sum(len(v) for v in days.values())
    print(f"{args.output} ({width}x{height}: {total} commits on {len(days)} days, "
          f"{len({r for v in days.values() for r in v})} repositories)")


if __name__ == "__main__":
    main()
