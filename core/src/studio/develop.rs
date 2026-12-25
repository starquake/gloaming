//! From light to picture: the bloom of bright places, a film-like tone
//! curve, the colours of shadows and lights, and dithering.

use super::maths::{V3, hash, log2, pow, sin_cos, smooth, turn, v3};
use super::{Look, rows};
use crate::pil::{self, Grain, Image};
use crate::{Cancel, Cancelled};
use std::f32::consts::TAU;

/// A picture in linear light.
pub(crate) struct Light {
    pub w: usize,
    pub h: usize,
    pub px: Vec<V3>,
}

/// Half the size, each pixel the mean of four.
fn half(a: &Light) -> Light {
    let (w, h) = (a.w.div_ceil(2), a.h.div_ceil(2));
    let mut px = vec![V3::ZERO; w * h];
    rows(&mut px, w, |y, row| {
        let (y0, y1) = (2 * y, (2 * y + 1).min(a.h - 1));
        for (x, out) in row.iter_mut().enumerate() {
            let (x0, x1) = (2 * x, (2 * x + 1).min(a.w - 1));
            *out = (a.px[y0 * a.w + x0]
                + a.px[y0 * a.w + x1]
                + a.px[y1 * a.w + x0]
                + a.px[y1 * a.w + x1])
                * 0.25;
        }
    });
    Light { w, h, px }
}

/// A small blur with weights 1 4 6 4 1, across and down.
fn soften(a: &Light) -> Light {
    const K: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
    let mut across = vec![V3::ZERO; a.w * a.h];
    rows(&mut across, a.w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            for (i, k) in K.iter().enumerate() {
                let q = (x + i).saturating_sub(2).min(a.w - 1);
                *out += a.px[y * a.w + q] * *k;
            }
        }
    });
    let mut px = vec![V3::ZERO; a.w * a.h];
    rows(&mut px, a.w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            for (i, k) in K.iter().enumerate() {
                let q = (y + i).saturating_sub(2).min(a.h - 1);
                *out += across[q * a.w + x] * *k;
            }
        }
    });
    Light { w: a.w, h: a.h, px }
}

/// The light at a place between pixels, for a picture made larger.
fn between(a: &Light, x: f32, y: f32) -> V3 {
    let (x, y) = (
        (x - 0.5).clamp(0.0, (a.w - 1) as f32),
        (y - 0.5).clamp(0.0, (a.h - 1) as f32),
    );
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(a.w - 1), (y0 + 1).min(a.h - 1));
    let (u, v) = (x - x0 as f32, y - y0 as f32);
    a.px[y0 * a.w + x0]
        .mix(a.px[y0 * a.w + x1], u)
        .mix(a.px[y1 * a.w + x0].mix(a.px[y1 * a.w + x1], u), v)
}

/// The light spread out by the lens, about as wide at every size of
/// picture: halvings down to a few pixels, softened, and added up again.
fn bloom(a: &Light) -> Light {
    let mut steps: Vec<Light> = vec![half(a)];
    while steps.last().is_some_and(|s| s.h > 9 && s.w > 9) {
        let next = steps.last().map(half);
        steps.extend(next);
    }
    // From the smallest up; the shares belong to the sizes, not the order.
    let mut sum: Option<Light> = None;
    for step in steps.iter().rev() {
        let mut soft = soften(step);
        let share = match step.h {
            0..=12 => 0.35,
            13..=40 => 0.8,
            41..=150 => 1.0,
            _ => 0.7,
        };
        for p in &mut soft.px {
            *p *= share;
        }
        if let Some(small) = &sum {
            let (kx, ky) = (
                small.w as f32 / soft.w as f32,
                small.h as f32 / soft.h as f32,
            );
            let w = soft.w;
            rows(&mut soft.px, w, |y, row| {
                for (x, p) in row.iter_mut().enumerate() {
                    *p += between(small, (x as f32 + 0.5) * kx, (y as f32 + 0.5) * ky);
                }
            });
        }
        sum = Some(soft);
    }
    sum.unwrap_or_else(|| half(a))
}

/// The light with each place spread over its blur (a share of the height):
/// bright points become discs, as through a wide lens.
pub(crate) fn defocus(a: Light, blur: &[f32], cancel: Cancel<'_>) -> Result<Light, Cancelled> {
    const TAPS: usize = 40;
    let most = blur.iter().fold(0.0f32, |m, b| m.max(*b)) * a.h as f32;
    if most < 0.6 {
        return Ok(a);
    }
    // Discs wide enough are gathered at half the size.
    let small = half(&a);
    let (sw, sh) = (small.w, small.h);
    let mut wide = vec![0.0f32; sw * sh];
    rows(&mut wide, sw, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            *out = blur[(2 * y).min(a.h - 1) * a.w + (2 * x).min(a.w - 1)] * sh as f32;
        }
    });
    cancel.check()?;
    // The golden angle, for discs without a pattern.
    let spots: [(f32, f32); TAPS] = std::array::from_fn(|i| {
        let r = ((i as f32 + 0.5) / TAPS as f32).sqrt();
        let (s, c) = sin_cos(i as f32 * 2.399_963_2);
        (r * c, r * s)
    });
    let reach = most * 0.5;
    let mut soft = vec![V3::ZERO; sw * sh];
    rows(&mut soft, sw, |y, row| {
        if cancel.check().is_err() {
            return;
        }
        for (x, out) in row.iter_mut().enumerate() {
            let own = wide[y * sw + x];
            // A near blurred thing also covers the sharp places beside it,
            // so look as far as the widest of a few places around.
            let mut r = own;
            for (dx, dy) in [(-0.6, 0.0), (0.6, 0.0), (0.0, -0.6), (0.0, 0.6)] {
                let i = (x as f32 + dx * reach).clamp(0.0, (sw - 1) as f32) as usize;
                let j = (y as f32 + dy * reach).clamp(0.0, (sh - 1) as f32) as usize;
                r = r.max(wide[j * sw + i].min(reach));
            }
            let mut sum = small.px[y * sw + x];
            let mut total = 1.0;
            if r > 0.4 {
                let turned = sin_cos(hash(x as i32, y as i32, 77) * TAU);
                for (k, spot) in spots.iter().enumerate() {
                    let (dx, dy) = turn(*spot, turned);
                    let i = (x as f32 + 0.5 + dx * r).clamp(0.0, (sw - 1) as f32) as usize;
                    let j = (y as f32 + 0.5 + dy * r).clamp(0.0, (sh - 1) as f32) as usize;
                    let far = r * ((k as f32 + 0.5) / TAPS as f32).sqrt();
                    // Only what is spread this far reaches here.
                    let w = smooth(far - 1.0, far + 1.0, wide[j * sw + i]);
                    sum += small.px[j * sw + i] * w;
                    total += w;
                }
            }
            *out = sum * (1.0 / total);
        }
    });
    cancel.check()?;
    let soft = Light {
        w: sw,
        h: sh,
        px: soft,
    };
    let soft = soften(&soft);
    let mut px = vec![V3::ZERO; a.w * a.h];
    rows(&mut px, a.w, |y, row| {
        for (x, out) in row.iter_mut().enumerate() {
            let c = a.px[y * a.w + x];
            let s = between(&soft, (x as f32 + 0.5) * 0.5, (y as f32 + 0.5) * 0.5);
            // A sharp place under the disc of a near thing takes it on.
            let b = blur[y * a.w + x] * a.h as f32;
            *out = c.mix(
                s,
                smooth(0.5, 2.5, b).max(smooth(0.1, 1.0, s.luma() - c.luma()) * 0.8),
            );
        }
    });
    Ok(Light { w: a.w, h: a.h, px })
}

/// Troy Sobotka's `AgX` in Benjamin Wrensch's short form: bright colours pale
/// towards white as they do on film, instead of turning into another hue.
fn film(c: V3, contrast: f32, colour: f32) -> V3 {
    let v = v3(
        0.842_479 * c.x + 0.078_433_6 * c.y + 0.079_223_7 * c.z,
        0.042_328_2 * c.x + 0.878_468_6 * c.y + 0.079_166_1 * c.z,
        0.042_375_7 * c.x + 0.078_433_6 * c.y + 0.879_143 * c.z,
    );
    let v = v.map(|x| {
        let x = ((log2(x.max(1e-10)) + 12.473_93) / 16.5).clamp(0.0, 1.0);
        let (x2, x4) = (x * x, x * x * x * x);
        let y = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x
            + 0.4298 * x2
            + 0.1191 * x
            - 0.002_32;
        pow(y.max(0.0), contrast)
    });
    let l = v.luma();
    let v = V3::all(l).mix(v, colour);
    v3(
        1.196_879 * v.x - 0.098_020_9 * v.y - 0.099_029_7 * v.z,
        -0.052_896_9 * v.x + 1.151_903_1 * v.y - 0.098_961_2 * v.z,
        -0.052_971_6 * v.x - 0.098_043_5 * v.y + 1.151_073_7 * v.z,
    )
}

/// Light as a stored colour.
fn stored(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * pow(v, 1.0 / 2.4) - 0.055
    }
}

/// The picture. The grain is laid over it as over those of the other
/// generators.
pub(crate) fn develop(
    light: &Light,
    look: Look,
    grain: Grain,
    cancel: Cancel<'_>,
) -> Result<Image, Cancelled> {
    let (w, h) = (light.w, light.h);
    let glow = bloom(light);
    cancel.check()?;
    let mut out = vec![[0u8; 3]; w * h];
    let (kx, ky) = (glow.w as f32 / w as f32, glow.h as f32 / h as f32);
    // The edges darken by the distance from the middle of one screen's
    // height, so a wide picture does not fall into black at its ends.
    let wide = w as f32 / h as f32;
    rows(&mut out, w, |y, row| {
        for (x, px) in row.iter_mut().enumerate() {
            let c = light.px[y * w + x];
            let g = between(&glow, (x as f32 + 0.5) * kx, (y as f32 + 0.5) * ky);
            let v = (y as f32 + 0.5) / h as f32 - 0.5;
            let u = ((x as f32 + 0.5) / w as f32 - 0.5) * wide.min(1.6);
            let edge = 1.0 - look.edges * smooth(0.25, 1.15, (u * u + v * v).sqrt());
            let c = c.mix(g * 0.3, look.bloom.min(0.9)) + g * (0.5 * look.bloom);
            let c = c * (look.exposure * edge);
            let t = if look.print {
                c.map(stored)
            } else {
                film(c, look.contrast, look.colour)
            };
            // Less than a step of brightness, so that dark slopes of light
            // do not fall into bands.
            let d = hash(x as i32, y as i32, 911) + hash(x as i32, y as i32, 912) - 1.0;
            let to = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + d + 0.5).clamp(0.0, 255.0) as u8;
            *px = [to(t.x), to(t.y), to(t.z)];
        }
    });
    drop(glow);
    cancel.check()?;
    let img = pil::from_bytes("RGB", w as u32, h as u32, out.as_flattened());
    drop(out);
    let noise = pil::convert(&pil::noise(w as u32, h as u32, 9.0, grain), "RGB");
    Ok(pil::blend(&img, &pil::overlay(&img, &noise), 0.3))
}
