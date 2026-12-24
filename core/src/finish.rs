//! Finishes: effects laid over the finished picture of any generator.
//!
//! They know nothing of the scene, only its pixels: what is bright counts
//! as a light, and up the picture counts as far away. That is true of a
//! field of blocks seen at an angle and not of a map or of space, so each
//! generator names the finishes that suit it (`Kind::finishes` in
//! `gloaming_scenes`).

use crate::pil::{self, Image, Resample};
use crate::pymath::{py_pow, smoothstep};
use crate::{Cancel, Cancelled};

/// One finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finish {
    /// Sharp in a band across the middle and out of focus above and
    /// below, where the brightest spots turn into soft discs.
    Bokeh,
    /// Streaks across the brightest spots and a slight colour fringe.
    Lens,
    /// A soft glow around everything bright.
    Bloom,
    /// The top of the picture fades into pale air.
    Haze,
    /// An old screen: scanlines, a colour fringe and darker corners.
    Retro,
}

impl Finish {
    /// Every finish, in the order the names are listed.
    pub const ALL: [Finish; 5] = [
        Finish::Bloom,
        Finish::Bokeh,
        Finish::Lens,
        Finish::Haze,
        Finish::Retro,
    ];

    /// The name the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Finish::Bokeh => "bokeh",
            Finish::Lens => "lens",
            Finish::Bloom => "bloom",
            Finish::Haze => "haze",
            Finish::Retro => "retro",
        }
    }

    /// The finish called `name`.
    pub fn from_name(name: &str) -> Option<Finish> {
        Finish::ALL.into_iter().find(|f| f.name() == name)
    }

    /// What it does, for the editors.
    pub fn description(self) -> &'static str {
        match self {
            Finish::Bokeh => "Out of focus above and below, where bright spots turn into discs",
            Finish::Lens => "Streaks across the brightest spots and a slight colour fringe",
            Finish::Bloom => "A soft glow around everything bright",
            Finish::Haze => "The top of the picture fades into pale air",
            Finish::Retro => "Scanlines, a colour fringe and darker corners, like an old screen",
        }
    }
}

/// What is bright in `img`, and nothing else: its lights, as far as the
/// pixels tell.
fn lights(img: &Image, from: f64) -> Image {
    let gain = 255.0 / (255.0 - from);
    pil::point(img, |v| (f64::from(v) - from) * gain)
}

/// An old screen: red shifted right and blue left, darker corners and
/// scanlines. At amount 1 it is synthgen's `retro` extra to the pixel.
pub(crate) fn retro(img: &Image, amount: f64) -> Image {
    let (w, h) = pil::size(img);
    let s = f64::from(h) / 2160.0;
    let shift = 1.0f64.max((2.0 * s * amount).round_ties_even()) as i32;
    // Red right, blue left; the uncovered edge columns repeat the band's
    // own edge (no wrap-around, which put red dots on the left edge).
    let bands = pil::split(img);
    let img = pil::merge(
        "RGB",
        &[
            pil::shift_x(&bands[0], shift),
            bands[1].clone(),
            pil::shift_x(&bands[2], -shift),
        ],
    );
    // Vignette and scanlines in one multiply
    let vig = pil::resize(&pil::radial_gradient(), w, h, Resample::Bilinear);
    let vig = pil::point(&vig, |v| {
        (255.0 * (1.0 - 0.28 * amount * py_pow(f64::from(v) / 255.0, 2.0))).trunc()
    });
    let pitch = 2.0f64.max((4.0 * s).round_ties_even()) as u32;
    let dark = (255.0 - 33.0 * amount).round_ties_even() as u8;
    let lines: Vec<u8> = (0..h)
        .map(|y| if y % pitch == pitch - 1 { dark } else { 255 })
        .collect();
    let mult = pil::multiply(
        &vig,
        &pil::resize(&pil::from_l(1, h, &lines), w, h, Resample::Nearest),
    );
    pil::multiply(
        &img,
        &pil::merge("RGB", &[mult.clone(), mult.clone(), mult]),
    )
}

/// The most of a finish: twice its usual strength.
pub const MOST: f64 = 2.0;

/// `img`, an RGB picture, with the finishes in `set` laid over it, each
/// by its amount: 1 is the usual strength, up to [`MOST`].
///
/// # Errors
///
/// [`Cancelled`] when `cancel` asks for it.
pub fn apply(img: Image, set: &[(Finish, f64)], cancel: &Cancel<'_>) -> Result<Image, Cancelled> {
    let (out_w, out_h) = pil::size(&img);
    // How much of a finish: 1 is its usual strength, nothing when left out.
    let amount = |finish: Finish| {
        set.iter()
            .find(|(f, _)| *f == finish)
            .map(|&(_, a)| a.clamp(0.0, MOST))
            .filter(|a| *a > 0.0)
    };
    if Finish::ALL.iter().all(|f| amount(*f).is_none()) || out_w < 8 || out_h < 8 {
        return Ok(img);
    }
    let (w, h) = (out_w as usize, out_h as usize);
    // Pixels per pixel of a picture 1080 high.
    let so = f64::from(out_h) / 1080.0;
    let mut img = img;

    if let Some(amount) = amount(Finish::Bloom) {
        let bright = lights(&img, 120.0);
        let small = pil::resize(
            &bright,
            (out_w / 4).max(1),
            (out_h / 4).max(1),
            Resample::Bilinear,
        );
        let wide = pil::resize(
            &pil::gaussian_blur(&small, 5.0 * so),
            out_w,
            out_h,
            Resample::Bicubic,
        );
        img = pil::screen(&img, &pil::point(&wide, |v| f64::from(v) * 0.8 * amount));
        cancel.check()?;
    }

    if let Some(amount) = amount(Finish::Haze) {
        // The air takes the colour of the picture as a whole, paler.
        let one = pil::bytes(&pil::resize(&img, 1, 1, Resample::Bilinear));
        let air: Vec<u8> = one
            .iter()
            .take(3)
            .map(|&v| (f64::from(v) * 0.55 + 255.0 * 0.3).round_ties_even() as u8)
            .collect();
        let mut mask = Vec::with_capacity(8 * h);
        for y in 0..h {
            let up = 1.0 - (y as f64 + 0.5) / h as f64;
            let a = (255.0 * (0.7 * amount).min(1.0) * smoothstep(0.1, 1.0, up)).round_ties_even()
                as u8;
            mask.extend_from_slice(&[a; 8]);
        }
        let mask = pil::resize(
            &pil::from_l(8, out_h, &mask),
            out_w,
            out_h,
            Resample::Bilinear,
        );
        let airs = pil::new("RGB", out_w, out_h, (air[0], air[1], air[2], 255));
        img = pil::composite(&airs, &img, &mask);
        cancel.check()?;
    }

    if let Some(amount) = amount(Finish::Lens) {
        let bright = lights(&img, 200.0);
        let thin = pil::resize(
            &bright,
            (out_w / 48).max(1),
            (out_h / 2).max(1),
            Resample::Bilinear,
        );
        let streaks = pil::resize(&thin, out_w, out_h, Resample::Bicubic);
        img = pil::screen(&img, &pil::point(&streaks, |v| f64::from(v) * 1.4 * amount));
        // Red is drawn a little larger than green, and green than blue.
        let bands = pil::split(&img);
        let grown = |band: &Image, by: u32| {
            let tall = (u64::from(by) * u64::from(out_h) / u64::from(out_w)).max(1) as u32;
            let big = pil::resize(band, out_w + 2 * by, out_h + 2 * tall, Resample::Bicubic);
            pil::crop(
                &big,
                by as i32,
                tall as i32,
                (by + out_w) as i32,
                (tall + out_h) as i32,
            )
        };
        let by = (1.6 * so * amount).round().max(1.0) as u32;
        img = pil::merge(
            "RGB",
            &[
                grown(&bands[0], 2 * by),
                grown(&bands[1], by),
                bands[2].clone(),
            ],
        );
        cancel.check()?;
    }

    if let Some(amount) = amount(Finish::Bokeh) {
        let soft_at = |row: f64| smoothstep(0.15, 0.5, (row - 0.54).abs());
        // The lights are looked up in a small copy of a fixed height, so
        // that a picture of any size has the same discs.
        let sh = 270u32.min(out_h);
        let sw =
            ((f64::from(sh) * f64::from(out_w) / f64::from(out_h)).round() as u32).clamp(1, out_w);
        let small = pil::bytes(&pil::resize(
            &lights(&img, 150.0),
            sw,
            sh,
            Resample::Bilinear,
        ));
        let (sw, sh) = (sw as usize, sh as usize);
        let most = |x: usize, y: usize| {
            let at = (y * sw + x) * 3;
            small[at].max(small[at + 1]).max(small[at + 2])
        };
        let mut discs = vec![0u8; w * h * 3];
        let (kx, ky) = (w as f64 / sw as f64, h as f64 / sh as f64);
        for y in 0..sh {
            if y % 16 == 0 {
                cancel.check()?;
            }
            let soft = soft_at((y as f64 + 0.5) / sh as f64);
            if soft <= 0.02 {
                continue;
            }
            for x in 0..sw {
                let here = most(x, y);
                if here < 60 {
                    continue;
                }
                // Only the brightest of its neighbourhood, the first of equals.
                let mut top = true;
                'near: for ny in y.saturating_sub(2)..=(y + 2).min(sh - 1) {
                    for nx in x.saturating_sub(2)..=(x + 2).min(sw - 1) {
                        let other = most(nx, ny);
                        if other > here || (other == here && (ny, nx) < (y, x)) {
                            top = false;
                            break 'near;
                        }
                    }
                }
                if !top {
                    continue;
                }
                let at = (y * sw + x) * 3;
                let (cx, cy) = ((x as f64 + 0.5) * kx, (y as f64 + 0.5) * ky);
                let radius = (2.5 + 9.5 * soft) * so * amount.max(0.25);
                let strength = 0.42 * soft;
                let (x0, x1) = (
                    (cx - radius - 1.0).max(0.0) as usize,
                    ((cx + radius + 1.0).max(0.0) as usize).min(w - 1),
                );
                let (y0, y1) = (
                    (cy - radius - 1.0).max(0.0) as usize,
                    ((cy + radius + 1.0).max(0.0) as usize).min(h - 1),
                );
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (dx, dy) = (px as f64 + 0.5 - cx, py as f64 + 0.5 - cy);
                        let far = (dx * dx + dy * dy).sqrt();
                        let cover = (radius - far + 0.5).clamp(0.0, 1.0);
                        if cover <= 0.0 {
                            continue;
                        }
                        let rim = 0.72 + 0.28 * smoothstep(0.6, 1.0, far / radius);
                        let to = (py * w + px) * 3;
                        for c in 0..3 {
                            let add = f64::from(small[at + c]) * strength * rim * cover;
                            discs[to + c] = (f64::from(discs[to + c]) + add)
                                .min(255.0)
                                .round_ties_even()
                                as u8;
                        }
                    }
                }
            }
        }
        let soft = pil::gaussian_blur(&img, 3.6 * so * amount);
        let mut mask = Vec::with_capacity(8 * h);
        for y in 0..h {
            let a = (255.0 * soft_at((y as f64 + 0.5) / h as f64)).round_ties_even() as u8;
            mask.extend_from_slice(&[a; 8]);
        }
        let mask = pil::resize(
            &pil::from_l(8, out_h, &mask),
            out_w,
            out_h,
            Resample::Bilinear,
        );
        img = pil::composite(&soft, &img, &mask);
        img = pil::screen(&img, &pil::from_bytes("RGB", out_w, out_h, &discs));
        cancel.check()?;
    }

    // Last: the screen shows everything else.
    if let Some(amount) = amount(Finish::Retro) {
        img = retro(&img, amount);
        cancel.check()?;
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark picture with a bright spot in each corner and the middle.
    fn picture() -> Image {
        let (w, h) = (240usize, 120usize);
        let mut data = vec![20u8; w * h * 3];
        for (cx, cy) in [(20, 10), (220, 10), (120, 60), (20, 110), (220, 110)] {
            for y in cy - 3..cy + 3 {
                for x in cx - 3..cx + 3 {
                    data[(y * w + x) * 3..][..3].copy_from_slice(&[255, 240, 200]);
                }
            }
        }
        pil::from_bytes("RGB", w as u32, h as u32, &data)
    }

    fn finished(set: &[(Finish, f64)]) -> Vec<u8> {
        pil::bytes(&apply(picture(), set, &Cancel::NEVER).unwrap())
    }

    #[test]
    fn every_finish_shows_and_more_of_it_shows_more() {
        let plain = pil::bytes(&picture());
        let far = |other: &[u8]| -> u64 {
            plain
                .iter()
                .zip(other)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum()
        };
        for finish in Finish::ALL {
            assert_eq!(Finish::from_name(finish.name()), Some(finish));
            assert_eq!(finished(&[(finish, 0.0)]), plain, "{finish:?}");
            let (half, most) = (finished(&[(finish, 0.5)]), finished(&[(finish, MOST)]));
            assert!(far(&half) > 0, "{finish:?}");
            assert!(far(&most) > far(&half), "{finish:?}");
        }
    }

    #[test]
    fn cancel_stops_a_finish() {
        let flag = std::sync::atomic::AtomicBool::new(true);
        let cancel = Cancel::new(&flag);
        for finish in Finish::ALL {
            assert!(apply(picture(), &[(finish, 1.0)], &cancel).is_err());
        }
    }
}
