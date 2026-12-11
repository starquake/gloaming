//! Phase 1: every image operation the generators use, one at a time, against
//! Pillow 12.3's output. The fixtures in fixtures/ops were written by a
//! Python script that was removed with the Python generators; each test
//! repeats the Python call from that script.

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use gloaming_core::pil::{self, Flip, Grain, Image, Resample, math};
use serde_json::Value;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ops");

fn manifest() -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{DIR}/manifest.json")).unwrap()).unwrap()
}
fn png(name: &str) -> Image {
    pil::open_bytes(
        std::fs::read(format!("{DIR}/{name}.png")).unwrap_or_else(|e| panic!("{name}.png: {e}")),
    )
}
fn raw(name: &str) -> Vec<u8> {
    std::fs::read(format!("{DIR}/{name}.bin")).unwrap()
}
fn floats(name: &str) -> (u32, u32, Vec<f32>) {
    let size = &manifest()["float_sizes"][name];
    let data = std::fs::read(format!("{DIR}/{name}.f32")).unwrap();
    let v = data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    (
        size[0].as_u64().unwrap() as u32,
        size[1].as_u64().unwrap() as u32,
        v,
    )
}

/// Pixel-for-pixel equality with the Pillow fixture `name`.
#[track_caller]
fn same(name: &str, got: &Image) {
    let want = png(name);
    let (gm, wm) = (pil::mode(got), pil::mode(&want));
    assert_eq!(gm, wm, "{name}: mode");
    assert_eq!(pil::size(got), pil::size(&want), "{name}: size");
    let (g, w) = (pil::bytes(got), pil::bytes(&want));
    if g != w {
        let diffs: Vec<u8> = g.iter().zip(&w).map(|(a, b)| a.abs_diff(*b)).collect();
        let n = diffs.iter().filter(|&&d| d > 0).count();
        let max = diffs.iter().max().unwrap();
        let mean = diffs.iter().map(|&d| d as f64).sum::<f64>() / diffs.len() as f64;
        panic!(
            "{name}: {n} of {} values differ, mean {mean:.4}, max {max}",
            diffs.len()
        );
    }
}

#[track_caller]
fn same_f32(name: &str, got: &[f32]) {
    let (_, _, want) = floats(name);
    assert_eq!(got.len(), want.len(), "{name}: size");
    let bad = got
        .iter()
        .zip(&want)
        .filter(|(a, b)| a.to_bits() != b.to_bits())
        .count();
    assert_eq!(bad, 0, "{name}: {bad} of {} floats differ", want.len());
}

fn base() -> Image {
    png("in_base")
}
fn glow() -> Image {
    png("in_glow")
}
const SW: u32 = 160;
const SH: u32 = 90;
fn premul() -> Image {
    pil::from_cairo_premultiplied(&raw("in_cairo_premul"), SW, SH, SW as usize * 4)
}

// --- Reading cairo surfaces -----------------------------------------------------

#[test]
fn unpack_cairo() {
    let opaque = raw("in_cairo_opaque");
    same(
        "unpack_bgra_opaque",
        &pil::from_cairo_opaque(&opaque, SW, SH, SW as usize * 4),
    );
    same(
        "unpack_bgrx",
        &pil::from_cairo_bgrx(&opaque, SW, SH, SW as usize * 4),
    );
    same("unpack_bgra_premul", &premul());
}

#[test]
fn unpack_honours_stride() {
    // The same surface with 8 bytes of padding per row reads the same.
    let data = raw("in_cairo_opaque");
    let stride = SW as usize * 4 + 8;
    let mut padded = vec![0xAAu8; stride * SH as usize];
    for y in 0..SH as usize {
        padded[y * stride..y * stride + SW as usize * 4]
            .copy_from_slice(&data[y * SW as usize * 4..(y + 1) * SW as usize * 4]);
    }
    same(
        "unpack_bgrx",
        &pil::from_cairo_bgrx(&padded, SW, SH, stride),
    );
}

// --- Conversions -----------------------------------------------------------------

#[test]
fn conversions() {
    same("convert_rgb_rgba", &pil::convert(&base(), "RGBA"));
    same("convert_rgba_rgb", &pil::convert(&premul(), "RGB"));
    same("convert_l_rgb", &pil::convert(&png("in_l"), "RGB"));
}

// --- Resize ------------------------------------------------------------------------

#[test]
fn resize_rgb() {
    let q = pil::resize(&glow(), 80, 45, Resample::Bilinear);
    same("resize_bilinear_quarter", &q);
    same(
        "resize_bilinear_eighth",
        &pil::resize(&base(), 40, 22, Resample::Bilinear),
    );
    same(
        "resize_bicubic_x4",
        &pil::resize(&q, 320, 180, Resample::Bicubic),
    );
    same(
        "resize_bicubic_odd",
        &pil::resize(&base(), 333, 187, Resample::Bicubic),
    );
}

#[test]
fn resize_l() {
    same(
        "resize_l_bilinear",
        &pil::resize(&pil::radial_gradient(), 320, 180, Resample::Bilinear),
    );
    same(
        "resize_l_nearest",
        &pil::resize(&png("in_lines"), 320, 180, Resample::Nearest),
    );
}

#[test]
fn resize_float() {
    let (w, h, data) = floats("in_field");
    let up = pil::resize(&pil::from_f32(w, h, &data), 320, 180, Resample::Bicubic);
    same_f32("resize_f_bicubic", &pil::f32_data(&up));
}

// --- Gaussian blur -----------------------------------------------------------------

#[test]
fn gaussian_blur() {
    let q = png("resize_bilinear_quarter");
    let m = manifest();
    for (name, radius) in m["blurs"].as_object().unwrap() {
        let radius = radius.as_f64().unwrap();
        let src = match name.split('_').next().unwrap() {
            "q" => q.clone(),
            "base" => base(),
            "l" => png("in_l"),
            other => panic!("unknown blur source {other}"),
        };
        same(&format!("blur_{name}"), &pil::gaussian_blur(&src, radius));
    }
    same("blur_rgba_1_6", &pil::gaussian_blur(&premul(), 1.6));
}

// --- Channel operations --------------------------------------------------------------

#[test]
fn chops() {
    let (base, glow) = (base(), glow());
    let wide = pil::resize(&png("resize_bilinear_quarter"), 320, 180, Resample::Bicubic);
    same("screen", &pil::screen(&base, &wide));
    let noise = pil::convert(&png("in_noise"), "RGB");
    same("overlay", &pil::overlay(&base, &noise));
    let flat = pil::convert(&pil::noise(320, 180, 10.0, Grain::Flat), "RGB");
    same("overlay_flat", &pil::overlay(&base, &flat));
    let vig = pil::resize(&pil::radial_gradient(), 320, 180, Resample::Bilinear);
    same(
        "multiply_l",
        &pil::multiply(
            &vig,
            &pil::resize(&png("in_lines"), 320, 180, Resample::Nearest),
        ),
    );
    same("multiply_rgb", &pil::multiply(&base, &glow));
    same("offset_l_2", &pil::offset(&png("in_l"), 2, 0));
    same("offset_rgb_minus_5", &pil::offset(&base, -5, 0));
    same("blend_0_35", &pil::blend(&base, &glow, 0.35));
    same(
        "blend_0_3",
        &pil::blend(&base, &pil::overlay(&base, &noise), 0.3),
    );
}

// --- Compositing -----------------------------------------------------------------------

fn fade_column(h: u32) -> Vec<u8> {
    (0..h)
        .map(|y| (255.0 * (0.55 - 0.40 * y as f64 / h as f64)).round_ties_even() as u8)
        .collect()
}

#[test]
fn new_and_putdata() {
    same("putdata_l", &pil::from_l(1, 180, &fade_column(180)));
    same("new_rgb", &pil::new("RGB", 320, 180, (4, 2, 14, 255)));
}

#[test]
fn composite() {
    let fade = pil::resize(
        &pil::from_l(1, 180, &fade_column(180)),
        320,
        180,
        Resample::Nearest,
    );
    let tint = pil::new("RGB", 320, 180, (4, 2, 14, 255));
    same("composite", &pil::composite(&glow(), &tint, &fade));
}

#[test]
fn alpha_composite() {
    let big = pil::convert(&pil::resize(&base(), SW, SH, Resample::Bilinear), "RGBA");
    same("alpha_composite", &pil::alpha_composite(&big, &premul()));
}

#[test]
fn paste_plain() {
    let q = png("resize_bilinear_quarter");
    let mut img = base();
    pil::paste(&mut img, &q, -7, 150, None);
    pil::paste(&mut img, &q, 290, 20, None);
    same("paste_plain", &img);
}

fn mirror_fade() -> Image {
    let col: Vec<u8> = (0..SH)
        .map(|y| {
            if y < 30 {
                0
            } else {
                (255.0 * (0.85 - 0.40 * (y - 30) as f64 / (SH - 30) as f64)).round_ties_even() as u8
            }
        })
        .collect();
    pil::resize(&pil::from_l(1, SH, &col), SW, SH, Resample::Nearest)
}

#[test]
fn paste_rgba_with_mask() {
    // neongen: mglow.paste(refl_glow.image(), (0, 0), multiply(alpha, fade))
    let rgba = premul();
    let mut mglow = pil::new("RGB", SW, SH, (0, 0, 0, 255));
    let mask = pil::multiply(&pil::getchannel(&rgba, 3), &mirror_fade());
    pil::paste(&mut mglow, &rgba, 0, 0, Some(&mask));
    same("paste_rgba_masked", &mglow);
}

#[test]
fn putalpha() {
    let mut mirror = premul();
    let a = pil::multiply(&pil::getchannel(&mirror, 3), &mirror_fade());
    pil::putalpha(&mut mirror, &a);
    same("putalpha", &mirror);
}

// --- Point, split, merge, transpose, crop -------------------------------------------------

#[test]
fn point() {
    let vig = pil::resize(&pil::radial_gradient(), 320, 180, Resample::Bilinear);
    same(
        "point_vignette",
        &pil::point(&vig, |v| {
            (255.0 * (1.0 - 0.28 * (v as f64 / 255.0).powi(2))).trunc()
        }),
    );
    same(
        "point_rgb",
        &pil::point(&glow(), |v| (v as f64 * 0.22).trunc()),
    );
}

#[test]
fn split_point_merge() {
    // synthfx "teal"
    let bands = pil::split(&base());
    let lift = |amount: f64| {
        move |v: u8| (255f64.min(v as f64 + amount * (1.0 - v as f64 / 255.0).powi(2))).trunc()
    };
    let r = pil::point(&bands[0], |v| {
        (v as f64 * (0.90 + 0.10 * v as f64 / 255.0)).trunc()
    });
    same(
        "teal",
        &pil::merge(
            "RGB",
            &[
                r,
                pil::point(&bands[1], lift(9.0)),
                pil::point(&bands[2], lift(15.0)),
            ],
        ),
    );
    // colour fringe
    let bands = pil::split(&base());
    same(
        "fringe",
        &pil::merge(
            "RGB",
            &[
                pil::offset(&bands[0], 2, 0),
                bands[1].clone(),
                pil::offset(&bands[2], -2, 0),
            ],
        ),
    );
}

#[test]
fn transpose_and_crop() {
    let b = base();
    same("transpose_lr", &pil::transpose(&b, Flip::LeftRight));
    same("transpose_tb", &pil::transpose(&b, Flip::TopBottom));
    same("crop_inside", &pil::crop(&b, 10, 20, 210, 120));
    same("crop_outside", &pil::crop(&b, 250, 150, 350, 200));
    same("radial_gradient", &pil::radial_gradient());
}

// --- tripgen colour mapping (ImageMath) ----------------------------------------------------

#[test]
fn tripgen_colour_mapping() {
    let m = manifest();
    let t = &m["tripgen"];
    let (cycles, phase) = (t["cycles"].as_f64().unwrap(), t["phase"].as_f64().unwrap());
    let tables: Vec<Vec<i64>> = t["tables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tab| {
            tab.as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect()
        })
        .collect();
    let (w, h, field) = floats("in_field");
    let up = pil::f32_data(&pil::resize(
        &pil::from_f32(w, h, &field),
        320,
        180,
        Resample::Bicubic,
    ));

    let where_ = math::cycle_position(&up, cycles, phase);
    same_f32("math_where", &where_);
    let index = math::table_index(&where_);
    same("math_index", &pil::from_l(320, 180, &index));
    let part = math::fraction(&where_, &index);
    same_f32("math_part", &part);
    let channels: Vec<Image> = tables
        .iter()
        .map(|tab| pil::from_l(320, 180, &math::channel(tab, &index, &part)))
        .collect();
    same("math_colour", &pil::merge("RGB", &channels));
}

// --- End to end: the synthwave finish on the crop ------------------------------------------

#[test]
fn synth_finish_chain() {
    let (w, h) = (320, 180);
    let s = h as f64 / 2160.0;
    let small = pil::resize(&glow(), w / 4, h / 4, Resample::Bilinear);
    let wide = pil::resize(
        &pil::gaussian_blur(&small, 14.0 * s),
        w,
        h,
        Resample::Bicubic,
    );
    let tight = pil::resize(
        &pil::gaussian_blur(&small, 3.0 * s),
        w,
        h,
        Resample::Bicubic,
    );
    let img = pil::screen(&base(), &pil::screen(&wide, &tight));
    let grain = pil::convert(&pil::noise(w, h, 10.0, Grain::Flat), "RGB");
    same(
        "chain_synth_finish",
        &pil::blend(&img, &pil::overlay(&img, &grain), 0.35),
    );
}

// --- Real grain: not Pillow's numbers, but the right distribution --------------------------

#[test]
fn grain_statistics() {
    let n = pil::bytes(&pil::noise(400, 300, 10.0, Grain::Seeded(1)));
    let mean = n.iter().map(|&v| v as f64).sum::<f64>() / n.len() as f64;
    let sd = (n.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n.len() as f64).sqrt();
    assert!((mean - 128.0).abs() < 0.2, "mean {mean}");
    assert!((sd - 10.0).abs() < 0.2, "sd {sd}");
    assert_eq!(
        n,
        pil::bytes(&pil::noise(400, 300, 10.0, Grain::Seeded(1))),
        "seeded grain repeats"
    );
    assert_ne!(
        n,
        pil::bytes(&pil::noise(400, 300, 10.0, Grain::Random)),
        "random grain varies"
    );
}

// --- The comparison itself ---------------------------------------------------------------

#[test]
fn comparison_catches_a_wrong_result() {
    // A blur with a slightly different radius must not pass as the fixture.
    let q = png("resize_bilinear_quarter");
    let wrong = pil::gaussian_blur(&q, 3.4);
    let caught =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| same("blur_q_3_5", &wrong)));
    assert!(caught.is_err(), "same() accepted a different blur");
}
