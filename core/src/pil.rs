//! The Pillow operations the generators use, on top of `pillow-rs`.
//!
//! The Python scripts the generators were ported from post-processed with
//! Pillow, and the pictures had to come out the same, so this module calls
//! `pillow-rs` (a Rust reimplementation of Pillow, checked against Pillow
//! 12.3 by `tests/stage1_ops.rs`) the way the scripts called Pillow. What `pillow-rs` lacks is here as small helpers:
//! reading cairo's premultiplied/BGRX buffers, film grain, and tripgen's
//! `ImageMath` colour mapping (see [`math`]).
//!
//! The operations cannot fail for the inputs the generators give them, so a
//! `pillow-rs` error is a bug and panics with the operation's name.

pub use pillow_rs::Image;
use pillow_rs::{PasteSource, PilError, ResampleInput};

#[track_caller]
#[expect(
    clippy::panic,
    reason = "a pillow-rs error is a bug in the caller, reported with the operation (see above)"
)]
fn ok<T>(what: &str, r: Result<T, PilError>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("pillow-rs {what}: {e}"),
    }
}

/// `Image.NEAREST`, `Image.BILINEAR`, `Image.BICUBIC`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resample {
    /// The nearest pixel.
    Nearest,
    /// Linear between the two nearest pixels each way.
    Bilinear,
    /// Cubic through the four nearest pixels each way.
    Bicubic,
}

impl Resample {
    fn code(self) -> i64 {
        // Pillow's Image.Resampling values.
        match self {
            Resample::Nearest => 0,
            Resample::Bilinear => 2,
            Resample::Bicubic => 3,
        }
    }
}

/// `Image.FLIP_LEFT_RIGHT`, `Image.FLIP_TOP_BOTTOM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flip {
    /// Mirror left to right.
    LeftRight,
    /// Mirror top to bottom.
    TopBottom,
}

// --- Creating and reading images --------------------------------------------

/// `Image.new(mode, (w, h), color)`; `color` is the first bands of an RGBA tuple.
pub fn new(mode: &str, w: u32, h: u32, color: (u8, u8, u8, u8)) -> Image {
    ok("new", Image::new(w, h, mode, color))
}

/// An image from raw bytes in Pillow's layout for `mode` (`frombytes`).
pub fn from_bytes(mode: &str, w: u32, h: u32, data: &[u8]) -> Image {
    ok("frombytes", Image::frombytes(mode, (w, h), data))
}

/// A mode "L" image from one byte per pixel (`Image.new("L", …)` + `putdata`).
///
/// # Panics
///
/// If `data` does not hold `w * h` bytes.
pub fn from_l(w: u32, h: u32, data: &[u8]) -> Image {
    assert_eq!(data.len(), (w * h) as usize, "L data size");
    from_bytes("L", w, h, data)
}

/// A mode "F" image from 32-bit floats (`Image.new("F", …)` + `putdata`).
///
/// # Panics
///
/// If `data` does not hold `w * h` floats.
pub fn from_f32(w: u32, h: u32, data: &[f32]) -> Image {
    assert_eq!(data.len(), (w * h) as usize, "F data size");
    let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
    from_bytes("F", w, h, &bytes)
}

/// Decode an encoded picture (PNG) into an image.
pub fn open_bytes(data: Vec<u8>) -> Image {
    ok("open", Image::open_bytes(data))
}

/// Pixel bytes in Pillow's `tobytes()` layout (RGB: 3 bytes per pixel).
pub fn bytes(img: &Image) -> Vec<u8> {
    ok("tobytes", img.tobytes())
}

/// The floats of a mode "F" image.
///
/// # Panics
///
/// If `img` is not mode "F".
pub fn f32_data(img: &Image) -> Vec<f32> {
    assert_eq!(mode(img), "F");
    bytes(img)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

/// Width and height in pixels.
pub fn size(img: &Image) -> (u32, u32) {
    ok("size", img.size())
}

/// Pillow's mode: "RGB", "L" (one byte per pixel), "F" (one float), …
pub fn mode(img: &Image) -> String {
    ok("mode", img.mode())
}

/// `img.convert(mode)` (no dithering is involved for the modes used).
pub fn convert(img: &Image, mode: &str) -> Image {
    ok("convert", img.convert(mode, None, None, None, None))
}

// --- Geometry ------------------------------------------------------------------

/// `img.resize((w, h), resample)`.
pub fn resize(img: &Image, w: u32, h: u32, resample: Resample) -> Image {
    ok(
        "resize",
        img.resize(
            (i64::from(w), i64::from(h)),
            Some(ResampleInput::Code(resample.code())),
            None,
        ),
    )
}

/// `img.crop((x0, y0, x1, y1))`; areas outside the image are black.
pub fn crop(img: &Image, x0: i32, y0: i32, x1: i32, y1: i32) -> Image {
    ok("crop", img.crop(Some((x0, y0, x1, y1))))
}

/// `img.transpose(Image.FLIP_…)`.
pub fn transpose(img: &Image, flip: Flip) -> Image {
    let method = match flip {
        Flip::LeftRight => "FLIP_LEFT_RIGHT",
        Flip::TopBottom => "FLIP_TOP_BOTTOM",
    };
    ok("transpose", img.transpose(method))
}

/// `img.filter(ImageFilter.GaussianBlur(radius))`.
///
/// Pillow receives the radius as a C `float`, so it is rounded to `f32` here
/// the same way.
pub fn gaussian_blur(img: &Image, radius: f64) -> Image {
    ok("GaussianBlur", img.gaussian_blur(radius as f32))
}

/// `Image.radial_gradient("L")`: 256x256, 0 in the middle.
pub fn radial_gradient() -> Image {
    ok("radial_gradient", pillow_rs::image_radial_gradient("L"))
}

// --- Bands -----------------------------------------------------------------------

/// `img.split()`: one mode "L" image per band.
pub fn split(img: &Image) -> Vec<Image> {
    ok("split", img.split())
}

/// `Image.merge(mode, bands)`.
pub fn merge(mode: &str, bands: &[Image]) -> Image {
    ok("merge", pillow_rs::image_merge(mode, bands))
}

/// `img.getchannel(index)` (`"A"` of RGBA is 3).
pub fn getchannel(img: &Image, index: i32) -> Image {
    ok("getchannel", img.getchannel(index))
}

/// `img.putalpha(mask)` with a mode "L" mask.
pub fn putalpha(img: &mut Image, mask: &Image) {
    ok("putalpha", img.putalpha_data(mask));
}

/// `img.point(f)` for 8-bit images: `f` is evaluated for 0..=255, rounded the
/// way `Image.point` rounds (`round()`, half to even) and clipped to 0..=255,
/// then applied to every band.
pub fn point(img: &Image, f: impl Fn(u8) -> f64) -> Image {
    let lut: Vec<u8> = (0..=255u8).map(|v| clip8(f(v).round_ties_even())).collect();
    ok(
        "point",
        pillow_rs::image_eval_replicated_for_image(img, &lut),
    )
}

/// `img.point(table)` with a 256-entry table of integers.
///
/// # Panics
///
/// If `table` does not have 256 entries.
pub fn point_table(img: &Image, table: &[i64]) -> Image {
    assert_eq!(table.len(), 256, "point table size");
    let lut: Vec<u8> = table.iter().map(|&v| v.clamp(0, 255) as u8).collect();
    ok(
        "point",
        pillow_rs::image_eval_replicated_for_image(img, &lut),
    )
}

fn clip8(v: f64) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v as u8
    }
}

// --- ImageChops and compositing ---------------------------------------------------

/// `ImageChops.screen(a, b)`: lightens, `255 - (255 - a) * (255 - b) / 255`.
pub fn screen(a: &Image, b: &Image) -> Image {
    ok("screen", pillow_rs::chops_screen(a, b))
}

/// `ImageChops.overlay(a, b)`: multiply in the darks, screen in the lights.
pub fn overlay(a: &Image, b: &Image) -> Image {
    ok("overlay", pillow_rs::chops_overlay(a, b))
}

/// `ImageChops.multiply(a, b)`: darkens, `a * b / 255`.
pub fn multiply(a: &Image, b: &Image) -> Image {
    ok("multiply", pillow_rs::chops_multiply(a, b))
}

/// `ImageChops.offset(img, dx, dy)`: shift with wrap-around.
pub fn offset(img: &Image, dx: i32, dy: i32) -> Image {
    ok("offset", pillow_rs::chops_offset(img, dx, dy))
}

/// Shift a mode "L" band `dx` pixels sideways without wrap-around: the
/// columns the shift uncovers repeat the band's own edge column (column 0
/// when shifting right, the last column when shifting left). As
/// `_shift_x` in the Python script `synthfx.py`.
///
/// # Panics
///
/// If `band` is not mode "L".
pub fn shift_x(band: &Image, dx: i32) -> Image {
    assert_eq!(mode(band), "L", "shift_x takes one band");
    let (w, h) = size(band);
    let src = bytes(band);
    let mut out = Vec::with_capacity(src.len());
    for row in src.chunks_exact(w as usize) {
        out.extend((0..i64::from(w)).map(|x| {
            let from = (x - i64::from(dx)).clamp(0, i64::from(w) - 1);
            row[from as usize]
        }));
    }
    from_l(w, h, &out)
}

/// `Image.blend(a, b, alpha)`.
pub fn blend(a: &Image, b: &Image, alpha: f64) -> Image {
    ok("blend", pillow_rs::image_blend(a, b, alpha))
}

/// `Image.composite(a, b, mask)`: `a` where the mask is white.
pub fn composite(a: &Image, b: &Image, mask: &Image) -> Image {
    ok("composite", pillow_rs::image_composite(a, b, mask))
}

/// `Image.alpha_composite(dst, src)` (both RGBA).
pub fn alpha_composite(dst: &Image, src: &Image) -> Image {
    ok(
        "alpha_composite",
        pillow_rs::image_alpha_composite(dst, src),
    )
}

/// `dst.paste(src, (x, y), mask)`.
pub fn paste(dst: &mut Image, src: &Image, x: i32, y: i32, mask: Option<&Image>) {
    let (w, h) = size(src);
    let bx = (x, y, x + w as i32, y + h as i32);
    ok(
        "paste",
        dst.paste(PasteSource::Image(Box::new(src.clone())), Some(bx), mask),
    );
}

// --- Reading cairo image surfaces ---------------------------------------------------

/// cairo `FORMAT_ARGB32` bytes, row by row, without stride padding.
fn packed(data: &[u8], w: u32, h: u32, stride: usize) -> Vec<u8> {
    let row = w as usize * 4;
    assert!(
        stride >= row && data.len() >= stride * (h as usize - 1) + row,
        "cairo buffer too small"
    );
    (0..h as usize)
        .flat_map(|y| &data[y * stride..y * stride + row])
        .copied()
        .collect()
}

/// Swap cairo's little-endian B, G, R, A byte order to R, G, B, A.
fn bgra_to_rgba(mut px: Vec<u8>) -> Vec<u8> {
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    px
}

/// `frombuffer("RGBA", …, "raw", "BGRA").convert("RGB")` (synthgen's
/// `surface_to_pil`): the alpha byte is dropped, so the surface must be opaque.
pub fn from_cairo_opaque(data: &[u8], w: u32, h: u32, stride: usize) -> Image {
    convert(
        &from_bytes("RGBA", w, h, &bgra_to_rgba(packed(data, w, h, stride))),
        "RGB",
    )
}

/// `frombuffer("RGB", …, "raw", "BGRX")`.
pub fn from_cairo_bgrx(data: &[u8], w: u32, h: u32, stride: usize) -> Image {
    let px = packed(data, w, h, stride);
    let rgb: Vec<u8> = px
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    from_bytes("RGB", w, h, &rgb)
}

/// `frombuffer("RGBA", …, "raw", "BGRa")`: premultiplied cairo pixels,
/// un-premultiplied with Pillow's rounding (through mode "RGBa").
pub fn from_cairo_premultiplied(data: &[u8], w: u32, h: u32, stride: usize) -> Image {
    convert(
        &from_bytes("RGBa", w, h, &bgra_to_rgba(packed(data, w, h, stride))),
        "RGBA",
    )
}

// --- Film grain ------------------------------------------------------------------------

/// Film grain source. Pillow's `Image.effect_noise` is different on every run,
/// so the golden pictures were made with flat grey instead; tests use
/// [`Grain::Flat`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    /// Flat grey (128), as in the golden pictures.
    Flat,
    /// Gaussian noise from a fixed seed.
    Seeded(u64),
    /// Gaussian noise, different every time.
    Random,
}

/// `Image.effect_noise((w, h), sigma)`: mode "L", Gaussian around 128.
///
/// # Panics
///
/// Only if a normal distribution could not be made with a `sigma` of at
/// least 0, which cannot happen.
pub fn noise(w: u32, h: u32, sigma: f64, grain: Grain) -> Image {
    use rand::{SeedableRng, rngs::StdRng};
    use rand_distr::{Distribution, Normal};
    let n = (w * h) as usize;
    let data = match grain {
        Grain::Flat => vec![128u8; n],
        Grain::Seeded(_) | Grain::Random => {
            let mut rng = match grain {
                Grain::Seeded(seed) => StdRng::seed_from_u64(seed),
                _ => StdRng::from_rng(&mut rand::rng()),
            };
            let normal = Normal::new(128.0, sigma.max(0.0)).expect("sigma is at least 0");
            (0..n)
                .map(|_| clip8(Distribution::<f64>::sample(&normal, &mut rng).round()))
                .collect::<Vec<u8>>()
        }
    };
    from_l(w, h, &data)
}

/// tripgen's colour mapping, done with `ImageMath.lambda_eval` on mode "F"
/// images in Python. Pillow evaluates each operator on whole images and
/// stores every intermediate result as a 32-bit float (or 32-bit int), so the
/// steps are written out here in the same order and types.
pub mod math {
    /// `(f * cycles + phase + 8) % 1 * 255.999`: position in the colour cycle.
    pub fn cycle_position(field: &[f32], cycles: f64, phase: f64) -> Vec<f32> {
        let (c, p) = (cycles as f32, phase as f32);
        field
            .iter()
            .map(|&f| ((f * c + p) + 8.0) % 1.0 * 255.999f32)
            .collect()
    }

    /// `convert(int(x), "L")`: truncate to int, then clip to 0..=255.
    pub fn table_index(where_: &[f32]) -> Vec<u8> {
        where_
            .iter()
            .map(|&x| (x as i32).clamp(0, 255) as u8)
            .collect()
    }

    /// `x - float(i)`: the fraction between two table entries.
    pub fn fraction(where_: &[f32], index: &[u8]) -> Vec<f32> {
        where_
            .iter()
            .zip(index)
            .map(|(&x, &i)| x - f32::from(i))
            .collect()
    }

    /// `convert(c0 + (c1 - c0) * t + 0.5, "L")` with `c0 = index.point(table)`
    /// and `c1` the table rotated by one.
    ///
    /// # Panics
    ///
    /// If `table` does not have 256 entries.
    pub fn channel(table: &[i64], index: &[u8], t: &[f32]) -> Vec<u8> {
        assert_eq!(table.len(), 256);
        let lut = |i: usize| table[i].clamp(0, 255) as i32; // point() on mode L clips
        index
            .iter()
            .zip(t)
            .map(|(&i, &t)| {
                let c0 = lut(i as usize);
                let c1 = lut((i as usize + 1) % 256);
                let v = (c0 as f32 + ((c1 - c0) as f32 * t)) + 0.5f32;
                if v <= 0.0 {
                    0
                } else if v >= 255.0 {
                    255
                } else {
                    v as u8
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_x_repeats_the_edge_column_instead_of_wrapping() {
        // Two rows of five pixels.
        let band = from_l(5, 2, &[10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
        assert_eq!(
            bytes(&shift_x(&band, 2)),
            [10, 10, 10, 20, 30, 60, 60, 60, 70, 80]
        );
        assert_eq!(
            bytes(&shift_x(&band, -2)),
            [30, 40, 50, 50, 50, 80, 90, 100, 100, 100]
        );
        assert_eq!(bytes(&shift_x(&band, 0)), bytes(&band));
        // Away from the uncovered columns it is the same as Pillow's offset.
        let wrapped = bytes(&offset(&band, 2, 0));
        let clamped = bytes(&shift_x(&band, 2));
        for row in 0..2 {
            for x in 2..5 {
                assert_eq!(clamped[row * 5 + x], wrapped[row * 5 + x]);
            }
        }
    }
}
