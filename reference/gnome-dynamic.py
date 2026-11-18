#!/usr/bin/env python3
"""gnome-dynamic - build a GNOME time-of-day wallpaper from synthgen.py.

Renders a frame for every hour (synthgen.py --hour), writes a GNOME timed
slideshow XML that shows the right frame for the time of day and cross-fades
into the next one, and registers it so it appears in Settings > Appearance.

Over the day: the moon crosses the sky at night while stars shine and city
lights go out one by one; the sun rises at dawn, stands high in a blue sky at
noon, and sets again in the classic synthwave evening.

    ./gnome-dynamic.py                          # city theme, seed 7
    ./gnome-dynamic.py --theme ridges --seed 2
    ./gnome-dynamic.py --theme drive --palette miami --activate
    ./gnome-dynamic.py --daylight 08:45-16:29   # shortest day in the Netherlands
    ./gnome-dynamic.py --dense 10 --format jpg  # extra frames around sunrise/sunset
    ./gnome-dynamic.py --theme ridges --seed 2 --window 8-17

--dense N adds a frame every N minutes around sunrise and sunset, where the
sky changes fastest, so the sun moves in small steps instead of jumping (or
showing two suns while fading). The rest of the day stays hourly.

--window squeezes the day into your working hours instead of following the
real clock: sunrise when the window opens, sunset towards the end, and the
night (with the moon) when it closes. Outside the window it stays night.

Frames go to ~/Pictures/Wallpapers/Generated/dynamic/<name>/ by default.
--activate also sets it as the current wallpaper (spanned across screens).
"""

import argparse
import hashlib
import math
import os
import pathlib
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from xml.sax.saxutils import escape

HERE = pathlib.Path(__file__).resolve().parent
SYNTHGEN = HERE / "synthgen.py"
PROPS_DIR = pathlib.Path.home() / ".local/share/gnome-background-properties"
DEFAULT_DAYLIGHT = (6.75, 19.5)   # what synthgen --hour uses without --daylight


def frame_args(args):
    """synthgen options shared by all frames (also used to spot outdated frames)."""
    a = ["--theme", args.theme, "--seed", str(args.seed), "--palette", args.palette,
         "--sun-x", str(args.sun_x), "--size", args.size]
    if args.daylight:
        a += ["--daylight", args.daylight]
    if args.car and args.theme in ("road", "drive"):   # the others have no road
        a += ["--car"]
    if args.fx:
        a += ["--fx", args.fx]
    return a


def clock(minutes):
    return f"{minutes // 60:02d}:{minutes % 60:02d}"


def parse_daylight(text):
    """'08:45-16:29' -> (8.75, 16.483)"""
    def hours(s):
        hh, _, mm = s.strip().partition(":")
        return int(hh) + int(mm or 0) / 60
    try:
        return tuple(hours(x) for x in text.split("-"))
    except ValueError:
        sys.exit(f"--daylight: expected SUNRISE-SUNSET like 08:45-16:29, got {text!r}")


def frame_times(daylight, dense):
    """Minutes after midnight to render: every hour, plus every `dense` minutes
    around sunrise (from 1h45 before to 1h15 after) and sunset (1h before to
    1h30 after), which is when the sky changes."""
    times = set(range(0, 24 * 60, 60))
    if dense:
        rise, set_ = daylight or DEFAULT_DAYLIGHT
        for a, b in ((rise - 1.75, rise + 1.25), (set_ - 1.0, set_ + 1.5)):
            start = math.floor(a * 60 / dense) * dense
            end = math.ceil(b * 60 / dense) * dense
            times.update(t for t in range(start, end + 1, dense) if 0 <= t < 24 * 60)
    return sorted(times)


def render(minutes, out, args):
    cmd = [sys.executable, "-I", str(SYNTHGEN), *frame_args(args),
           "--hour", f"{minutes / 60:.6f}", "-o", str(out)]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    print(f"  {clock(minutes)}  {out.name}", flush=True)


def right_half(src, dst, size):
    """Cut the right half out of a frame, for when only one screen is connected."""
    w, h = (int(x) for x in size.split("x"))
    geometry = f"{w // 2}x{h}+{w - w // 2}+0"
    if src.suffix == ".jpg" and shutil.which("jpegtran") and (w - w // 2) % 16 == 0:
        # Without loss: copies the JPEG blocks instead of compressing again
        subprocess.run(["jpegtran", "-crop", geometry, "-copy", "none", "-outfile", str(dst),
                        str(src)], check=True)
    else:
        subprocess.run(["magick", str(src), "-crop", geometry, "+repage", "-quality", "92",
                        "-sampling-factor", "4:4:4", str(dst)], check=True)


def slideshow_xml(frames, fade):
    """GNOME timed slideshow from {minutes: file}: each frame is shown from its
    time and cross-fades into the next one during the last `fade` seconds."""
    times = sorted(frames)
    parts = ["<background>",
             "  <!-- Starts at midnight; GNOME repeats it every 24 hours. -->",
             "  <starttime><year>2026</year><month>1</month><day>1</day>"
             "<hour>0</hour><minute>0</minute><second>0</second></starttime>"]
    for i, t in enumerate(times):
        nxt = times[(i + 1) % len(times)]
        length = ((nxt - t) % (24 * 60) or 24 * 60) * 60
        f = min(fade, length / 2)
        a, b = escape(str(frames[t])), escape(str(frames[nxt]))
        parts += [f"  <!-- {clock(t)} -->",
                  f"  <static><duration>{length - f:.1f}</duration><file>{a}</file></static>",
                  f'  <transition type="overlay"><duration>{f:.1f}</duration>'
                  f"<from>{a}</from><to>{b}</to></transition>"]
    parts.append("</background>\n")
    return "\n".join(parts)


def window_xml(frames, story, start, end, fade):
    """Play story hours story[0]..story[1] between clock hours start and end,
    using the whole-hour frames. The last story frame is held outside the
    window, then fades back to the first one just before it opens again."""
    s0, s1 = story
    hours = list(range(s0, s1 + 1))
    step = (end - start) * 3600 / (len(hours) - 1)       # seconds per story hour
    fade = min(fade, step * 0.5)
    rest = 24 * 3600 - (end - start) * 3600              # outside the window
    back = min(600.0, rest * 0.5)                        # fade back to sunrise
    hh, mm = int(start), round((start % 1) * 60)
    f = lambda h: escape(str(frames[(h % 24) * 60]))
    parts = ["<background>",
             f"  <!-- Starts at {hh:02d}:{mm:02d} with story hour {s0}:00; repeats daily. -->",
             f"  <starttime><year>2026</year><month>1</month><day>1</day>"
             f"<hour>{hh}</hour><minute>{mm}</minute><second>0</second></starttime>"]
    for a, b in zip(hours, hours[1:]):
        parts += [f"  <static><duration>{step - fade:.1f}</duration><file>{f(a)}</file></static>",
                  f'  <transition type="overlay"><duration>{fade:.1f}</duration>'
                  f"<from>{f(a)}</from><to>{f(b)}</to></transition>"]
    parts += ["  <!-- Window closed: hold the night until just before it opens again. -->",
              f"  <static><duration>{rest - back:.1f}</duration><file>{f(s1)}</file></static>",
              f'  <transition type="overlay"><duration>{back:.1f}</duration>'
              f"<from>{f(s1)}</from><to>{f(s0)}</to></transition>",
              "</background>\n"]
    return "\n".join(parts)


def parse_hours(text, what):
    try:
        a, b = (float(x.replace(":30", ".5").replace(":00", "")) for x in text.split("-"))
    except ValueError:
        sys.exit(f"{what}: expected e.g. 8-17 or 8:30-16:30, got {text!r}")
    return a, b


def properties_xml(title, xml_path):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE wallpapers SYSTEM "gnome-wp-list.dtd">
<wallpapers>
    <wallpaper deleted="false">
        <name>{escape(title)}</name>
        <filename>{escape(str(xml_path))}</filename>
        <options>spanned</options>
    </wallpaper>
</wallpapers>
"""


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("--theme", default="city", choices=("ridges", "road", "city", "drive"))
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--palette", default="synthwave")
    ap.add_argument("--sun-x", type=float, default=0.72)
    ap.add_argument("--size", default="7680x2160")
    ap.add_argument("--daylight", metavar="SUNRISE-SUNSET",
                    help="follow these sun times, e.g. 08:45-16:29 (default: ~06:45-19:30)")
    ap.add_argument("--car", action="store_true",
                    help="add a car on the road (road and drive themes)")
    ap.add_argument("--fx", default="", metavar="LIST",
                    help="extras, comma-separated or 'all' (see synthgen.py --help)")
    ap.add_argument("--dense", type=int, default=0, metavar="MINUTES",
                    help="extra frames every MINUTES around sunrise and sunset (default: off)")
    ap.add_argument("--format", default="png", choices=("png", "jpg"),
                    help="frame format; jpg is ~7x smaller (default png)")
    ap.add_argument("--name", help="short name (default synthwave-<theme>[-<palette>]-<seed>)")
    ap.add_argument("--dir", help="where to put frames and XML "
                                  "(default ~/Pictures/Wallpapers/Generated/dynamic/<name>)")
    ap.add_argument("--window", help="play the day within these clock hours, e.g. 8-17 "
                                     "(default: follow the real 24-hour clock)")
    ap.add_argument("--story", default="6-22",
                    help="with --window: which part of the day to play (default 6-22: "
                         "sunrise to moonrise)")
    ap.add_argument("--fade", type=float, default=1,
                    help="minutes of cross-fade into the next frame (default 1; longer "
                         "fades show two suns at once)")
    ap.add_argument("--jobs", type=int, default=2,
                    help="frames rendered in parallel; each needs ~700 MB RAM (default 2)")
    ap.add_argument("--force", action="store_true", help="re-render frames that already exist")
    ap.add_argument("--no-right-half", dest="right_half", action="store_false",
                    help="do not make the single-screen version (the right half of every "
                         "frame, used by wallpaper-screens.py)")
    ap.add_argument("--activate", action="store_true",
                    help="also set it as the current wallpaper via gsettings")
    args = ap.parse_args()

    pal = "" if args.palette == "synthwave" else f"-{args.palette}"
    name = args.name or f"synthwave-{args.theme}{pal}-{args.seed}"
    out_dir = pathlib.Path(os.path.expanduser(
        args.dir or f"~/Pictures/Wallpapers/Generated/dynamic/{name}")).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    daylight = parse_daylight(args.daylight) if args.daylight else None
    # The frame names carry a short code of the settings they were made with.
    # GNOME keeps images in memory by file name and does not notice when a
    # file's contents change, so re-rendered frames need new names to show up.
    settings = " ".join(frame_args(args)) + "\n"
    tag = hashlib.sha1(settings.encode()).hexdigest()[:6]
    frames = {t: out_dir / f"{name}-{t // 60:02d}{t % 60:02d}-{tag}.{args.format}"
              for t in frame_times(daylight, args.dense)}

    # Frames made with other settings (e.g. other sun times) are re-rendered
    stamp = out_dir / ".frame-settings"
    if stamp.exists() and stamp.read_text() == settings:
        # Frames from before the names carried a code: same picture, new name
        for t, f in frames.items():
            old = out_dir / f"{name}-{t // 60:02d}{t % 60:02d}.{args.format}"
            if old.exists() and not f.exists():
                old.rename(f)
    if stamp.exists() and stamp.read_text() != settings:
        print("Settings changed since the frames were made; rendering them again.")
        args.force = True
    todo = [(t, f) for t, f in frames.items() if args.force or not f.exists()]
    print(f"Rendering {len(todo)} of {len(frames)} frames into {out_dir}")
    with ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        for fut in [pool.submit(render, t, f, args) for t, f in todo]:
            fut.result()
    stamp.write_text(settings)

    # Remove this wallpaper's old frames that the new timeline no longer uses
    # (e.g. hourly PNGs after switching to --format jpg)
    keep = set(frames.values())
    pattern = re.compile(rf"^{re.escape(name)}-\d{{2}}(\d{{2}})?(-[0-9a-f]{{6}})?\.(png|jpg)$")
    stale = [p for p in out_dir.iterdir() if pattern.match(p.name) and p not in keep]
    for p in stale:
        p.unlink()
    if stale:
        print(f"Removed {len(stale)} old frames no longer used")

    # The right half of every frame, for when only one screen is connected
    # (wallpaper-screens.py switches to it). Same file names, in right/.
    right_dir = out_dir / "right"
    right = {t: right_dir / f.name for t, f in frames.items()}
    if args.right_half:
        right_dir.mkdir(exist_ok=True)
        fresh = {f for _, f in todo}
        cut = [t for t, f in frames.items() if f in fresh or not right[t].exists()]
        for t in cut:
            right_half(frames[t], right[t], args.size)
        if cut:
            print(f"Cut {len(cut)} right halves into {right_dir}")
        for p in set(right_dir.iterdir()) - set(right.values()):
            p.unlink()
    elif right_dir.is_dir():
        shutil.rmtree(right_dir)

    fade = max(0.1, min(59.0, args.fade)) * 60
    if args.window:
        start, end = parse_hours(args.window, "--window")
        s0, s1 = (int(x) for x in parse_hours(args.story, "--story"))
        if not (0 <= start < end <= 24 and 0 <= s0 < s1 <= 24):
            sys.exit("--window/--story: need start < end within 0-24")
        tag = (f"{int(start):02d}{round(start % 1 * 60):02d}-"
               f"{int(end):02d}{round(end % 1 * 60):02d}")
        xml_path = out_dir / f"{name}-{tag}.xml"
        xml_path.write_text(window_xml(frames, (s0, s1), start, end, fade))
        right_xml = window_xml(right, (s0, s1), start, end, fade)
        label = f" ({args.window})"
        name = f"{name}-{tag}"
    else:
        xml_path = out_dir / f"{name}.xml"
        xml_path.write_text(slideshow_xml(frames, fade))
        right_xml = slideshow_xml(right, fade)
        label = " (day cycle)"

    # Not listed in Settings: wallpaper-screens.py picks it when one screen is connected
    right_path = xml_path.with_name(xml_path.stem + "-right.xml")
    if args.right_half:
        right_path.write_text(right_xml)
    else:
        right_path.unlink(missing_ok=True)

    PROPS_DIR.mkdir(parents=True, exist_ok=True)
    title = f"Synthwave {args.theme.title()}{' ' + args.palette.title() if pal else ''} " \
            f"{args.seed}{label}"
    props = PROPS_DIR / f"{name}.xml"
    props.write_text(properties_xml(title, xml_path))
    print(f"Slideshow: {xml_path}")
    if args.right_half:
        print(f"Single screen: {right_path}")
    print(f"Listed in Settings > Appearance as \"{title}\" ({props})")

    uri = xml_path.as_uri()
    gs = [["gsettings", "set", "org.gnome.desktop.background", k, v]
          for k, v in (("picture-uri", uri), ("picture-uri-dark", uri), ("picture-options", "spanned"))]
    if args.activate:
        for cmd in gs:
            subprocess.run(cmd, check=True)
        print("Set as the current wallpaper.")
    else:
        print("To use it now:")
        for cmd in gs:
            print("  " + " ".join(cmd[:4]) + f" '{cmd[4]}'")


if __name__ == "__main__":
    main()
