#!/usr/bin/env python3
"""Write core/tests/fixtures/ops: Pillow's output for every image operation the
generators use, one operation at a time, called the way the scripts call it.

Inputs are small crops of the golden synthwave layers (plus a few synthetic
ones), so the fixtures stay small. Images are PNG; mode F data is raw
little-endian float32 (*.f32) with its size in manifest.json, which also holds
the parameters the Rust tests need.

    python3 -I tools/make-op-fixtures.py
"""
import importlib.util
import json
import math
import pathlib
import random

import cairo
from PIL import Image, ImageChops, ImageFilter, ImageMath, ImageStat

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = ROOT / "core" / "tests" / "fixtures" / "ops"
OUT.mkdir(parents=True, exist_ok=True)
for old in OUT.iterdir():
    old.unlink()

manifest = {}


def save(name, img):
    if img.mode == "F":
        (OUT / f"{name}.f32").write_bytes(img.tobytes())
        manifest.setdefault("float_sizes", {})[name] = list(img.size)
    else:
        img.save(OUT / f"{name}.png")


def save_raw(name, data):
    (OUT / f"{name}.bin").write_bytes(bytes(data))


# --- Inputs ------------------------------------------------------------------
base_full = Image.open(ROOT / "golden" / "synth-city-7.base.png").convert("RGB")
glow_full = Image.open(ROOT / "golden" / "synth-city-7.glow.png").convert("RGB")
CW, CH = 320, 180
best = max(((x, y) for x in range(0, base_full.width - CW + 1, 80)
            for y in range(0, base_full.height - CH + 1, 30)),
           key=lambda p: sum(ImageStat.Stat(glow_full.crop((*p, p[0] + CW, p[1] + CH))).mean))
box = (*best, best[0] + CW, best[1] + CH)
manifest["crop_box"] = list(box)
base = base_full.crop(box)
glow = glow_full.crop(box)
save("in_base", base)
save("in_glow", glow)

# Cairo surfaces, read the way the scripts read them
SW, SH = 160, 90


def cairo_layer(opaque):
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, SW, SH)
    ctx = cairo.Context(surf)
    if opaque:
        ctx.set_source_rgb(0.05, 0.02, 0.12)
        ctx.paint()
    g = cairo.LinearGradient(0, 0, SW, SH)
    g.add_color_stop_rgba(0, 1.0, 0.2, 0.6, 0.9)
    g.add_color_stop_rgba(1, 0.1, 0.8, 1.0, 0.15)
    ctx.set_source(g)
    ctx.arc(SW * 0.4, SH * 0.5, SH * 0.42, 0, 2 * math.pi)
    ctx.fill()
    ctx.set_line_width(3)
    ctx.set_source_rgba(1.0, 0.9, 0.3, 0.55)
    for i in range(6):
        ctx.move_to(5 + i * 26, 3)
        ctx.line_to(30 + i * 22, SH - 4)
    ctx.stroke()
    surf.flush()
    return surf


opaque = cairo_layer(True)
assert opaque.get_stride() == SW * 4
save_raw("in_cairo_opaque", opaque.get_data())
# synthgen.surface_to_pil
save("unpack_bgra_opaque",
     Image.frombuffer("RGBA", (SW, SH), bytes(opaque.get_data()), "raw", "BGRA", 0, 1).convert("RGB"))
# gitscape / neongen base layer
save("unpack_bgrx",
     Image.frombuffer("RGB", (SW, SH), bytes(opaque.get_data()), "raw", "BGRX", opaque.get_stride(), 1))
see_through = cairo_layer(False)
save_raw("in_cairo_premul", see_through.get_data())
# neongen.Layer.image / gitscape cover
rgba = Image.frombuffer("RGBA", (SW, SH), bytes(see_through.get_data()), "raw", "BGRa",
                        see_through.get_stride(), 1)
save("unpack_bgra_premul", rgba)

# --- Conversions -------------------------------------------------------------
save("convert_rgb_rgba", base.convert("RGBA"))
save("convert_rgba_rgb", rgba.convert("RGB"))
grey = base.getchannel("G")
save("in_l", grey)
save("convert_l_rgb", grey.convert("RGB"))

# --- Resize --------------------------------------------------------------------
q = glow.resize((CW // 4, CH // 4), Image.BILINEAR)
save("resize_bilinear_quarter", q)
save("resize_bilinear_eighth", base.resize((CW // 8, CH // 8), Image.BILINEAR))
save("resize_bicubic_x4", q.resize((CW, CH), Image.BICUBIC))
save("resize_bicubic_odd", base.resize((333, 187), Image.BICUBIC))
save("resize_l_bilinear", Image.radial_gradient("L").resize((CW, CH), Image.BILINEAR))
lines = Image.new("L", (1, CH))
lines.putdata([222 if y % 3 == 2 else 255 for y in range(CH)])
save("in_lines", lines)
save("resize_l_nearest", lines.resize((CW, CH), Image.NEAREST))
field = Image.new("F", (37, 21))
r = random.Random(11)
field.putdata([r.random() for _ in range(37 * 21)])
save("in_field", field)
save("resize_f_bicubic", field.resize((CW, CH), Image.BICUBIC))

# --- Gaussian blur ---------------------------------------------------------------
blurs = {"q_3_5": (q, 14 * 0.25), "q_0_75": (q, 3 * 0.25), "q_4": (q, 16 * 0.25),
         "q_0_875": (q, 3.5 * 0.25), "base_14": (base, 14.0), "base_0_15": (base, 0.6 * 540 / 2160),
         "base_2_5": (base, 2.5), "l_6": (grey, 6.0)}
manifest["blurs"] = {}
for name, (img, radius) in blurs.items():
    save(f"blur_{name}", img.filter(ImageFilter.GaussianBlur(radius)))
    manifest["blurs"][name] = radius
save("blur_rgba_1_6", rgba.filter(ImageFilter.GaussianBlur(1.6)))

# --- Channel operations ----------------------------------------------------------
wide = q.resize((CW, CH), Image.BICUBIC)
save("screen", ImageChops.screen(base, wide))
noise = Image.effect_noise((CW, CH), 10)    # one real noise picture, frozen in the fixture
save("in_noise", noise)
save("overlay", ImageChops.overlay(base, noise.convert("RGB")))
save("overlay_flat", ImageChops.overlay(base, Image.new("L", (CW, CH), 128).convert("RGB")))
vig = Image.radial_gradient("L").resize((CW, CH), Image.BILINEAR)
save("multiply_l", ImageChops.multiply(vig, lines.resize((CW, CH), Image.NEAREST)))
save("multiply_rgb", ImageChops.multiply(base, glow))
save("offset_l_2", ImageChops.offset(grey, 2, 0))
save("offset_rgb_minus_5", ImageChops.offset(base, -5, 0))
save("blend_0_35", Image.blend(base, glow, 0.35))
save("blend_0_3", Image.blend(base, ImageChops.overlay(base, noise.convert("RGB")), 0.3))

# --- Compositing -----------------------------------------------------------------
fade = Image.new("L", (1, CH))
fade.putdata([round(255 * (0.55 - 0.40 * y / CH)) for y in range(CH)])
save("putdata_l", fade)
tint = Image.new("RGB", (CW, CH), (4, 2, 14))
save("new_rgb", tint)
save("composite", Image.composite(glow, tint, fade.resize((CW, CH), Image.NEAREST)))
big = base.resize((SW, SH), Image.BILINEAR).convert("RGBA")
save("alpha_composite", Image.alpha_composite(big, rgba))
pasted = base.copy()
pasted.paste(q, (-7, 150))
pasted.paste(q, (290, 20))
save("paste_plain", pasted)
mglow = Image.new("RGB", (SW, SH))
mfade = Image.new("L", (1, SH), 0)
mfade.putdata([0 if y < 30 else round(255 * (0.85 - 0.40 * (y - 30) / (SH - 30))) for y in range(SH)])
mfade = mfade.resize((SW, SH), Image.NEAREST)
mglow.paste(rgba, (0, 0), ImageChops.multiply(rgba.getchannel("A"), mfade))
save("paste_rgba_masked", mglow)
mirror = rgba.copy()
mirror.putalpha(ImageChops.multiply(mirror.getchannel("A"), mfade))
save("putalpha", mirror)

# --- Point, split, merge, transpose, crop ----------------------------------------
save("point_vignette", vig.point(lambda v: int(255 * (1 - 0.28 * (v / 255) ** 2))))
save("point_rgb", glow.point(lambda v: int(v * 0.22)))
rr, gg, bb = base.split()
lift = lambda amount: (lambda v: int(min(255, v + amount * (1 - v / 255) ** 2)))
rr = rr.point(lambda v: int(v * (0.90 + 0.10 * v / 255)))
save("teal", Image.merge("RGB", (rr, gg.point(lift(9)), bb.point(lift(15)))))
rr, gg, bb = base.split()
save("fringe", Image.merge("RGB", (ImageChops.offset(rr, 2, 0), gg, ImageChops.offset(bb, -2, 0))))
save("transpose_lr", base.transpose(Image.FLIP_LEFT_RIGHT))
save("transpose_tb", base.transpose(Image.FLIP_TOP_BOTTOM))
save("crop_inside", base.crop((10, 20, 210, 120)))
save("crop_outside", base.crop((250, 150, 350, 200)))
save("radial_gradient", Image.radial_gradient("L"))

# --- tripgen colour mapping (ImageMath on mode F) --------------------------------
spec = importlib.util.spec_from_file_location("tripgen", ROOT / "reference" / "tripgen.py")
tripgen = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tripgen)
cols = [tripgen.hexc(c) for c in tripgen.PALETTES[list(tripgen.PALETTES)[0]]]
tables = tripgen.colour_tables(cols, "tubes", random.Random(5))
cycles, phase = 3.7 * 2.2, 0.4137
manifest["tripgen"] = {"tables": tables, "cycles": cycles, "phase": phase}
up = field.resize((CW, CH), Image.BICUBIC)
where = ImageMath.lambda_eval(lambda a: (a["f"] * cycles + phase + 8) % 1 * 255.999, f=up)
index = ImageMath.lambda_eval(lambda a: a["convert"](a["int"](a["x"]), "L"), x=where)
part = ImageMath.lambda_eval(lambda a: a["x"] - a["float"](a["i"]), x=where, i=index)
save("math_where", where)
save("math_index", index)
save("math_part", part)


def channel(table):
    c0, c1 = index.point(table), index.point(table[1:] + table[:1])
    return ImageMath.lambda_eval(
        lambda a: a["convert"](a["c0"] + (a["c1"] - a["c0"]) * a["t"] + 0.5, "L"),
        c0=c0, c1=c1, t=part)


save("math_colour", Image.merge("RGB", [channel(t) for t in tables]))

# --- The synthwave finish on the crop, end to end (flat grain) --------------------
s = CH / 2160
small = glow.resize((CW // 4, CH // 4), Image.BILINEAR)
w2 = small.filter(ImageFilter.GaussianBlur(14 * s)).resize((CW, CH), Image.BICUBIC)
t2 = small.filter(ImageFilter.GaussianBlur(3 * s)).resize((CW, CH), Image.BICUBIC)
img = ImageChops.screen(base, ImageChops.screen(w2, t2))
flat = Image.new("L", (CW, CH), 128).convert("RGB")
save("chain_synth_finish", Image.blend(img, ImageChops.overlay(img, flat), 0.35))

(OUT / "manifest.json").write_text(json.dumps(manifest, indent=1))
print(len(list(OUT.iterdir())), "files in", OUT)
