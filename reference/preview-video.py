#!/usr/bin/env python3
"""preview-video - make a time-lapse video of a GNOME dynamic wallpaper.

Plays the slideshow XML exactly as GNOME would: the same frames at the same
times, with the same cross-fades, sped up so a whole day takes a few seconds,
with a clock in the corner.

    ./preview-video.py                              # the current wallpaper, 2 days
    ./preview-video.py --theme ridges               # synthwave-ridges-2 day cycle
    ./preview-video.py path/to/slideshow.xml --days 1 --seconds-per-day 60

Needs ffmpeg (uses the OpenH264 encoder that Fedora ships).
"""

import argparse
import os
import pathlib
import subprocess
import sys
import urllib.parse
import xml.dom.minidom as minidom

from PIL import Image, ImageDraw, ImageFont

DYNAMIC = pathlib.Path.home() / "Pictures/Wallpapers/Generated/dynamic"
NAMES = {"ridges": "synthwave-ridges-2", "city": "synthwave-city-7", "drive": "synthwave-drive-7"}


def current_wallpaper():
    uri = subprocess.run(["gsettings", "get", "org.gnome.desktop.background", "picture-uri"],
                         capture_output=True, text=True, check=True).stdout.strip().strip("'")
    path = urllib.parse.unquote(urllib.parse.urlparse(uri).path)
    if not path.endswith(".xml"):
        sys.exit(f"The current wallpaper is not a slideshow: {path}")
    return pathlib.Path(path)


def load_schedule(xml_path):
    """[(start_second, duration, file, next_file_or_None)], day length, start offset."""
    doc = minidom.parse(str(xml_path))
    text = lambda node, tag: node.getElementsByTagName(tag)[0].firstChild.data.strip()
    st = doc.getElementsByTagName("starttime")[0]
    offset = int(text(st, "hour")) * 3600 + int(text(st, "minute")) * 60 + int(text(st, "second"))
    slides, t = [], 0.0
    for node in doc.documentElement.childNodes:
        if node.nodeType != node.ELEMENT_NODE or node.tagName not in ("static", "transition"):
            continue
        dur = float(text(node, "duration"))
        if node.tagName == "static":
            slides.append((t, dur, text(node, "file"), None))
        else:
            slides.append((t, dur, text(node, "from"), text(node, "to")))
        t += dur
    return slides, t, offset


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog="\n".join(__doc__.split("\n")[2:]))
    ap.add_argument("xml", nargs="?", help="slideshow XML (default: the current wallpaper)")
    ap.add_argument("--theme", choices=tuple(NAMES), help="one of the favourites instead")
    ap.add_argument("--days", type=float, default=2, help="how many days to show (default 2)")
    ap.add_argument("--seconds-per-day", type=float, default=30,
                    help="video seconds per 24 hours (default 30)")
    ap.add_argument("--fps", type=int, default=30)
    ap.add_argument("--size", default="3840x1080", help="video size (default 3840x1080)")
    ap.add_argument("-o", "--output", help="output .mp4 (default next to the slideshow)")
    args = ap.parse_args()

    if args.theme:
        xml_path = DYNAMIC / NAMES[args.theme] / f"{NAMES[args.theme]}.xml"
    else:
        xml_path = pathlib.Path(args.xml) if args.xml else current_wallpaper()
    slides, day, offset = load_schedule(xml_path)
    days_tag = f"{args.days:g}day{'s' if args.days != 1 else ''}"
    out = pathlib.Path(args.output or xml_path.with_name(f"{xml_path.stem}-{days_tag}.mp4"))
    w, h = (int(v) for v in args.size.split("x"))

    cache = {}

    def image(path):
        if path not in cache:
            im = Image.open(path)
            im.draft("RGB", (w, h))  # fast JPEG decode at reduced size
            cache[path] = im.convert("RGB").resize((w, h), Image.LANCZOS)
        return cache[path]

    font = ImageFont.load_default(size=int(h * 0.045))
    pad = int(h * 0.025)
    frames = int(args.days * args.seconds_per_day * args.fps)
    step = 86400 / (args.seconds_per_day * args.fps)   # wallpaper seconds per video frame

    ffmpeg = subprocess.Popen(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
         "-s", f"{w}x{h}", "-r", str(args.fps), "-i", "-",
         "-c:v", "libopenh264", "-b:v", "16M", "-pix_fmt", "yuv420p",
         "-movflags", "+faststart", str(out)],
        stdin=subprocess.PIPE)
    k = 0
    for n in range(frames):
        clock = n * step                                   # seconds since the first midnight
        elapsed = (clock % 86400 - offset) % day
        while not (slides[k][0] <= elapsed < slides[k][0] + slides[k][1]):
            k = (k + 1) % len(slides)
        start, dur, a, b = slides[k]
        frame = image(a) if b is None else Image.blend(image(a), image(b), (elapsed - start) / dur)
        frame = frame.copy()
        d = ImageDraw.Draw(frame)
        label = (f"day {int(clock // 86400) + 1}  "
                 f"{int(clock % 86400 // 3600):02d}:{int(clock % 3600 // 60):02d}")
        box = d.textbbox((0, 0), label, font=font)
        d.rounded_rectangle((pad, pad, pad * 3 + box[2], pad * 2.6 + box[3]),
                            radius=pad, fill=(0, 0, 0))
        d.text((pad * 2, pad * 1.6), label, font=font, fill=(235, 225, 255))
        ffmpeg.stdin.write(frame.tobytes())
        if n % (args.fps * 5) == 0:
            print(f"\r  {n / frames:5.0%}", end="", flush=True)
    ffmpeg.stdin.close()
    if ffmpeg.wait() != 0:
        sys.exit("ffmpeg failed")
    print(f"\r{out} ({frames / args.fps:.0f} s, {args.days:g} day(s), "
          f"{os.path.getsize(out) / 1e6:.0f} MB)")


if __name__ == "__main__":
    main()
