//! Psychedelic abstract pictures, ported from `tripgen.py`.
//!
//! A smooth "landscape" of numbers is worked out at low resolution, scaled
//! up, and coloured in repeating bands, so its contour lines become the
//! swirling stripes of a 60s concert poster.

// The script draws phases from uniform(0, 6.28), not from 2π.
#![allow(clippy::approx_constant)]

use crate::palettes::Shared;
use crate::pil::{self, Flip, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, py_hypot, py_mod, py_pow, py_sum, smoothstep};
use crate::pyrandom::Random;
use crate::{Cancel, Cancelled};
use std::f64::consts::PI;

/// Rows the pattern is worked out at, before scaling up.
const FIELD_HEIGHT: f64 = 540.0;

macro_rules! named {
    ($(#[$m:meta])* $ty:ident { $($(#[$vm:meta])* $v:ident => $n:literal),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $ty { $($(#[$vm])* $v),* }

        impl $ty {
            /// In the script's order (which the random choices depend on).
            pub const ALL: &[$ty] = &[$($ty::$v),*];

            /// The name the options and the settings use.
            pub fn name(self) -> &'static str {
                match self { $($ty::$v => $n),* }
            }

            /// The value called `name` (see `name`).
            pub fn from_name(name: &str) -> Option<$ty> {
                Self::ALL.iter().copied().find(|v| v.name() == name)
            }
        }
    };
}

named!(
    /// The pattern.
    Style {
        /// A plane folded over and over by waves: marbled, flowing stripes.
        Liquid => "liquid",
        /// Crossing waves bent round a centre.
        Plasma => "plasma",
        /// Petals and rings round a centre.
        Mandala => "mandala",
        /// Soft blobs melting into each other.
        Lava => "lava",
        /// Rings spreading from a few points and crossing.
        Ripple => "ripple",
        /// A twisting tunnel into a centre, round or with 3 to 8 sides.
        Tunnel => "tunnel",
    }
);

named!(
    /// How the colour bands are drawn.
    Look {
        /// Flat bands of colour with a short blend between them.
        Bands => "bands",
        /// Each band shaded like a round tube.
        Tubes => "tubes",
        /// A black line where two bands meet.
        Lines => "lines",
        /// The colours blend into each other all the way.
        Smooth => "smooth",
    }
);

named!(
    /// `X`: the right half mirrors the left; `Xy`: also top and bottom.
    Mirror {
        /// No mirroring.
        None => "none",
        /// The right half mirrors the left.
        X => "x",
        /// The right half mirrors the left, the bottom the top.
        Xy => "xy",
    }
);

named!(
    /// The fixed palettes.
    Palette {
        /// The seven colours of the rainbow.
        Rainbow => "rainbow",
        /// Magenta, yellow, cyan, lime, purple and orange.
        Acid => "acid",
        /// Deep purple through pink and orange to gold.
        Sunset => "sunset",
        /// Navy, blue, teal, mint and cyan.
        Ocean => "ocean",
        /// Pastel pink, blue, mint, lemon, lilac and peach.
        Candy => "candy",
        /// Bright pink, cyan, violet, yellow, green and orange.
        Neon => "neon",
        /// Dark red through red and orange to pale yellow, with pink.
        Fire => "fire",
    }
);

impl Palette {
    fn colours(self) -> &'static [&'static str] {
        match self {
            Palette::Rainbow => &[
                "#ff0040", "#ff8a00", "#ffe600", "#3dff00", "#00e5ff", "#2a4bff", "#b000ff",
            ],
            Palette::Acid => &[
                "#ff00a8", "#ffe600", "#00f0ff", "#7cff00", "#7a00ff", "#ff5a00",
            ],
            Palette::Sunset => &[
                "#2b0a5c", "#8a1fb0", "#ff2a8a", "#ff7a1a", "#ffd23a", "#ff4d6d",
            ],
            Palette::Ocean => &[
                "#06123f", "#1247c4", "#00c2c7", "#7dffb0", "#3a1fa8", "#00e0ff",
            ],
            Palette::Candy => &[
                "#ff7ac8", "#7ad7ff", "#9dffb8", "#fff37a", "#c79dff", "#ff9d7a",
            ],
            Palette::Neon => &[
                "#000000", "#ff00d4", "#000000", "#00f5ff", "#000000", "#b6ff00", "#000000",
                "#ff6a00",
            ],
            Palette::Fire => &[
                "#1a0010", "#7a0030", "#ff1e00", "#ff9a00", "#fff07a", "#ff3aa0",
            ],
        }
    }
}

/// The colours: a fixed palette, or new colours made from the seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Colours {
    /// One of the fixed palettes.
    Fixed(Palette),
    /// New colours from the seed (`--palette random`).
    Random,
}

impl Colours {
    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Colours::Fixed(p) => p.name(),
            Colours::Random => "random",
        }
    }

    /// The colours called `name` (see [`Colours::name`]).
    pub fn from_name(name: &str) -> Option<Colours> {
        match name {
            "random" => Some(Colours::Random),
            _ => Palette::from_name(name).map(Colours::Fixed),
        }
    }
}

/// What to render. `None` lets the seed pick (the scripts' `random` and,
/// for the palette, `auto`).
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same picture.
    pub seed: i64,
    /// The pattern.
    pub style: Option<Style>,
    /// The colours.
    pub colours: Option<Colours>,
    /// A shared palette, used instead of `colours` when set. The seed
    /// still makes its own pick first, so nothing else changes.
    pub shared: Option<&'static Shared>,
    /// How the bands are drawn.
    pub look: Option<Look>,
    /// Which parts mirror each other.
    pub mirror: Option<Mirror>,
    /// The film grain over the finished picture.
    pub grain: Grain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 7680,
            height: 2160,
            seed: 0,
            style: None,
            colours: None,
            shared: None,
            look: None,
            mirror: None,
            grain: Grain::Random,
        }
    }
}

/// The choices a render ends up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// The pattern used.
    pub style: Style,
    /// The colours the seed picked or the ones set; not used when
    /// `shared` is there.
    pub colours: Colours,
    /// The shared palette used, if one was set.
    pub shared: Option<&'static Shared>,
    /// How the bands were drawn.
    pub look: Look,
    /// Which parts mirror each other.
    pub mirror: Mirror,
}

impl std::fmt::Display for Resolved {
    /// What tripgen.py prints: `liquid, acid, tubes, mirror x`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, {}, {}, mirror {}",
            self.style.name(),
            self.shared.map_or(self.colours.name(), |s| s.name),
            self.look.name(),
            self.mirror.name()
        )
    }
}

/// The seed's choices, drawn in a fixed order so a seed with one option set
/// by hand still gives the same picture for everything else.
fn draw_choices(rng: &mut Random, p: &Params) -> Resolved {
    let r_style = *rng.choice(Style::ALL);
    // [*PALETTES, "random", "random"]
    let n = Palette::ALL.len();
    let k = rng.choice_index(n + 2);
    let r_colours = if k < n {
        Colours::Fixed(Palette::ALL[k])
    } else {
        Colours::Random
    };
    let r_look = Look::ALL[rng.choices_index(&[4.0, 4.0, 3.0, 2.0])];
    let r_mirror = Mirror::ALL[rng.choices_index(&[3.0, 5.0, 2.0])];
    Resolved {
        style: p.style.unwrap_or(r_style),
        colours: p.colours.unwrap_or(r_colours),
        shared: p.shared,
        look: p.look.unwrap_or(r_look),
        mirror: p.mirror.unwrap_or(r_mirror),
    }
}

/// What the seed picks for everything left open.
pub fn resolve(p: &Params) -> Resolved {
    draw_choices(&mut Random::new(i128::from(p.seed)), p)
}

// ---------------------------------------------------------------------------
// Patterns: f(u, v) for v from -1 (top) to 1 (bottom) and u the same scale
// sideways, plus how strongly the colours should repeat.
// ---------------------------------------------------------------------------

enum Pattern {
    Liquid {
        steps: Vec<[f64; 4]>,
        a: f64,
        b: f64,
    },
    Plasma {
        waves: Vec<[f64; 4]>,
        cx: f64,
        cy: f64,
        rf: f64,
        rp: f64,
        bend: f64,
    },
    Mandala {
        cx: f64,
        cy: f64,
        petals: Vec<(f64, f64, f64, f64)>,
        ring_f: f64,
        ring_a: f64,
    },
    Lava {
        blobs: Vec<[f64; 3]>,
        sharp: f64,
        bend: f64,
        p: f64,
        q: f64,
    },
    Ripple {
        points: Vec<[f64; 4]>,
    },
    Tunnel {
        cx: f64,
        cy: f64,
        sides: i64,
        twist: f64,
        arms: f64,
        wob: f64,
        wf: f64,
        wp: f64,
    },
}

fn make_pattern(style: Style, rng: &mut Random, centres: &[(f64, f64)]) -> (Pattern, f64) {
    match style {
        Style::Liquid => {
            let k = rng.uniform(1.0, 1.9);
            let n = rng.randint(4, 6);
            let steps = (1..n)
                .map(|i| {
                    let i = i as f64;
                    // (amp, freq, p, q), drawn in that order
                    [
                        rng.uniform(0.45, 0.85) / py_pow(i, 0.7),
                        k * i * rng.uniform(0.8, 1.25),
                        rng.uniform(0.0, 6.28),
                        rng.uniform(0.0, 6.28),
                    ]
                })
                .collect();
            let a = rng.uniform(0.7, 1.4);
            let b = rng.uniform(0.7, 1.4);
            (Pattern::Liquid { steps, a, b }, rng.uniform(1.6, 3.2))
        }
        Style::Plasma => {
            let n = rng.randint(4, 6);
            let mut waves = Vec::new();
            for _ in 0..n {
                let ang = rng.uniform(0.0, PI);
                let freq = rng.uniform(0.8, 3.2);
                let p = rng.uniform(0.0, 6.28);
                let a = rng.uniform(0.5, 1.0);
                waves.push([freq * ang.cos(), freq * ang.sin(), p, a]);
            }
            let (cx, cy) = *rng.choice(centres);
            let rf = rng.uniform(2.0, 5.0);
            let rp = rng.uniform(0.0, 6.28);
            let bend = rng.uniform(0.2, 0.6);
            let pat = Pattern::Plasma {
                waves,
                cx,
                cy,
                rf,
                rp,
                bend,
            };
            (pat, rng.uniform(1.4, 2.8))
        }
        Style::Mandala => {
            let (cx, cy) = *rng.choice(centres);
            let n = rng.randint(2, 3);
            let petals = (0..n)
                .map(|_| {
                    let k = *rng.choice(&[3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0]);
                    let a = rng.uniform(0.10, 0.34);
                    let p = rng.uniform(0.0, 6.28);
                    let twist = rng.uniform(-2.5, 2.5);
                    (k, a, p, twist)
                })
                .collect();
            let ring_f = rng.uniform(3.0, 8.0);
            let ring_a = rng.uniform(0.0, 0.25);
            let pat = Pattern::Mandala {
                cx,
                cy,
                petals,
                ring_f,
                ring_a,
            };
            (pat, rng.uniform(1.6, 3.0))
        }
        Style::Lava => {
            let n = rng.randint(7, 10);
            let blobs = (0..n)
                .map(|_| {
                    let x = rng.uniform(-3.6, 3.6);
                    let y = rng.uniform(-1.0, 1.0);
                    [x, y, rng.uniform(0.6, 1.5)]
                })
                .collect();
            let sharp = rng.uniform(1.6, 2.6);
            let bend = rng.uniform(0.15, 0.4);
            let p = rng.uniform(0.0, 6.28);
            let q = rng.uniform(0.0, 6.28);
            let pat = Pattern::Lava {
                blobs,
                sharp,
                bend,
                p,
                q,
            };
            (pat, rng.uniform(2.2, 4.0))
        }
        Style::Ripple => {
            let n = rng.randint(3, 5);
            let mut points: Vec<[f64; 4]> = (0..n)
                .map(|_| {
                    let x = rng.uniform(-3.6, 3.6);
                    let y = rng.uniform(-1.3, 1.3);
                    let f = rng.uniform(2.5, 7.0);
                    [x, y, f, rng.uniform(0.0, 6.28)]
                })
                .collect();
            if rng.random() < 0.6 {
                let (cx, cy) = *rng.choice(centres);
                points[0][0] = cx;
                points[0][1] = cy;
            }
            (Pattern::Ripple { points }, rng.uniform(1.5, 2.6))
        }
        Style::Tunnel => {
            let (cx, cy) = *rng.choice(centres);
            let sides = *rng.choice(&[0, 0, 3, 4, 6, 8]);
            let twist = rng.uniform(-1.6, 1.6);
            let arms = *rng.choice(&[2.0, 3.0, 4.0, 5.0, 6.0]);
            let wob = rng.uniform(0.05, 0.22);
            let wf = rng.uniform(1.5, 4.0);
            let wp = rng.uniform(0.0, 6.28);
            let pat = Pattern::Tunnel {
                cx,
                cy,
                sides,
                twist,
                arms,
                wob,
                wf,
                wp,
            };
            (pat, rng.uniform(1.6, 2.8))
        }
    }
}

impl Pattern {
    fn eval(&self, u: f64, v: f64) -> f64 {
        match self {
            Pattern::Liquid { steps, a, b } => {
                let (mut u, mut v) = (u, v);
                for &[amp, freq, p, q] in steps {
                    (u, v) = (
                        u + amp * (freq * v + p).sin(),
                        v + amp * (freq * u + q).cos(),
                    );
                }
                0.5 * ((a * u).sin() + (b * v).sin())
            }
            Pattern::Plasma {
                waves,
                cx,
                cy,
                rf,
                rp,
                bend,
            } => {
                let u2 = u + bend * (1.7 * v + rp).sin();
                let v2 = v + bend * (1.3 * u - rp).sin();
                let s = py_sum(
                    waves
                        .iter()
                        .map(|&[fx, fy, p, a]| a * (fx * u2 + fy * v2 + p).sin()),
                );
                0.3 * (s + (rf * py_hypot(&[u - cx, v - cy]) + rp).sin())
            }
            Pattern::Mandala {
                cx,
                cy,
                petals,
                ring_f,
                ring_a,
            } => {
                let (dx, dy) = (u - cx, v - cy);
                let lr = 0.5 * (dx * dx + dy * dy + 0.012).ln();
                let th = dy.atan2(dx);
                let s = py_sum(
                    petals
                        .iter()
                        .map(|&(n, a, p, twist)| a * (n * th + twist * lr + p).sin()),
                );
                (lr + s) + ring_a * (ring_f * lr).sin()
            }
            Pattern::Lava {
                blobs,
                sharp,
                bend,
                p,
                q,
            } => {
                let (u, v) = (
                    u + bend * (2.1 * v + p).sin(),
                    v + bend * (1.6 * u + q).sin(),
                );
                let s =
                    py_sum(blobs.iter().map(|&[bx, by, size]| {
                        (-sharp * py_hypot(&[u - bx, v - by]) / size).exp()
                    }));
                -(s + 1e-9).ln() / sharp
            }
            Pattern::Ripple { points } => {
                py_sum(
                    points
                        .iter()
                        .map(|&[px, py, freq, p]| (freq * py_hypot(&[u - px, v - py]) + p).sin()),
                ) / points.len() as f64
            }
            &Pattern::Tunnel {
                cx,
                cy,
                sides,
                twist,
                arms,
                wob,
                wf,
                wp,
            } => {
                let (dx, dy) = (u - cx, v - cy);
                let mut r = (dx * dx + dy * dy + 0.006).sqrt();
                let th = dy.atan2(dx);
                if sides != 0 {
                    // straight walls: distance to a polygon instead of a circle
                    let seg = PI / sides as f64;
                    r *= (py_mod(th + wp, 2.0 * seg) - seg).cos() / seg.cos();
                }
                let depth = 1.0 / (r + 0.12);
                0.45 * depth
                    + wob * (arms * th + twist * depth + wp).sin()
                    + 0.08 * (wf * depth + wp).sin()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

/// `colorsys.hsv_to_rgb`.
fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Rgb {
    if s == 0.0 {
        return [v, v, v];
    }
    let i = (h * 6.0) as i64; // int() truncates
    let f = (h * 6.0) - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// A fresh set of strong colours: hues stepping around the colour wheel.
fn random_palette(rng: &mut Random) -> Vec<Rgb> {
    let n = rng.randint(4, 7);
    let hue = rng.random();
    let step = *rng.choice(&[0.11, 0.17, 0.23, 0.31, 0.38]);
    (0..n)
        .map(|i| {
            let dark = rng.random() < 0.2;
            let h = py_mod(hue + i as f64 * step + rng.uniform(-0.03, 0.03), 1.0);
            let s = rng.uniform(0.75, 1.0);
            let v = if dark { 0.18 } else { rng.uniform(0.85, 1.0) };
            hsv_to_rgb(h, s, v)
        })
        .collect()
}

/// Three 256-entry tables (red, green, blue) for one trip around the palette.
fn colour_tables(cols: &[Rgb], look: Look, rng: &mut Random) -> [Vec<i64>; 3] {
    let n = cols.len();
    let edge = 0.10; // part of each band used to blend into the next
    let shade_from = *rng.choice(&[0.25, 0.4, 0.55]);
    let mut tables: [Vec<i64>; 3] = Default::default();
    for i in 0..256 {
        let p = i as f64 / 256.0 * n as f64;
        let (k, fr) = ((p as i64 as usize) % n, py_mod(p, 1.0));
        let (a, b) = (cols[k], cols[(k + 1) % n]);
        let (t, bright) = if look == Look::Smooth {
            (smoothstep(0.0, 1.0, fr), 1.0)
        } else {
            let t = smoothstep(1.0 - edge, 1.0, fr);
            let bright = match look {
                // each band lit like a round tube
                Look::Tubes => shade_from + (1.0 - shade_from) * py_pow((PI * fr).sin(), 0.8),
                // a black line where two bands meet
                Look::Lines => smoothstep(0.0, 0.07, fr) * smoothstep(1.0, 0.93, fr),
                _ => 1.0,
            };
            (t, bright)
        };
        for ch in 0..3 {
            let v = 255.0 * bright * (a[ch] + (b[ch] - a[ch]) * t);
            tables[ch].push(v.round_ties_even() as i64);
        }
    }
    tables
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// Render a picture. Returns the image and the choices it was made with.
///
/// # Errors
///
/// [`Cancelled`] if `cancel` was set before the picture was finished.
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<(Image, Resolved), Cancelled> {
    let (width, height) = (p.width, p.height);
    let mut rng = Random::new(i128::from(p.seed));
    let res = draw_choices(&mut rng, p);
    let Resolved {
        style,
        colours,
        shared,
        look,
        mirror,
    } = res;

    let aspect = f64::from(width) / f64::from(height);
    let mirrored_x = matches!(mirror, Mirror::X | Mirror::Xy);
    // The part that is actually worked out; mirroring fills in the rest
    let pw = if mirrored_x { width / 2 } else { width };
    let ph = if mirror == Mirror::Xy {
        height / 2
    } else {
        height
    };
    // Centres worth using: the middle of this part (so: of each screen, when mirrored)
    let (u0, u1) = (-aspect, if mirrored_x { 0.0 } else { aspect });
    let (v0, v1) = (-1.0, if mirror == Mirror::Xy { 0.0 } else { 1.0 });
    let mut centres = vec![((u0 + u1) / 2.0, (v0 + v1) / 2.0)];
    match mirror {
        Mirror::None => centres.extend([(-aspect / 2.0, 0.0), (aspect / 2.0, 0.0)]),
        Mirror::Xy => centres.extend([(0.0, 0.0), (-aspect / 2.0, 0.0)]),
        Mirror::X => {}
    }

    let (pattern, mut repeat) =
        make_pattern(style, &mut Random::from_float(rng.random()), &centres);
    let mut cols: Vec<Rgb> = match colours {
        Colours::Random => random_palette(&mut Random::from_float(rng.random())),
        Colours::Fixed(pal) => pal.colours().iter().map(|c| hexc(c)).collect(),
    };
    // A shared palette, in its own order where it is a gradient.
    let shuffled = match shared {
        Some(shared) => {
            cols = shared.colours();
            !shared.ordered
        }
        None => colours != Colours::Random && colours != Colours::Fixed(Palette::Neon),
    };
    let mut prng = Random::from_float(rng.random());
    if shuffled && prng.random() < 0.5 {
        prng.shuffle(&mut cols);
    }
    let tables = colour_tables(&cols, look, &mut prng);
    repeat *= prng.uniform(0.8, 1.25) * if look == Look::Smooth { 0.75 } else { 1.0 };

    // 1. The pattern, small
    let fh = 24u32
        .max(ph.min((FIELD_HEIGHT * f64::from(ph) / f64::from(height)).round_ties_even() as u32));
    let fw = 24u32.max((f64::from(fh) * f64::from(pw) / f64::from(ph)).round_ties_even() as u32);
    let (du, dv) = ((u1 - u0) / f64::from(fw), (v1 - v0) / f64::from(fh));
    let mut values = Vec::with_capacity((fw * fh) as usize);
    for j in 0..fh {
        cancel.check()?;
        for i in 0..fw {
            values.push(pattern.eval(
                u0 + (f64::from(i) + 0.5) * du,
                v0 + (f64::from(j) + 0.5) * dv,
            ));
        }
    }
    let lo = values
        .iter()
        .copied()
        .fold(f64::INFINITY, |m, x| if x < m { x } else { m });
    let hi = values
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, |m, x| if x > m { x } else { m });
    let span = if hi - lo == 0.0 { 1.0 } else { hi - lo };
    let field: Vec<f32> = values.iter().map(|&x| ((x - lo) / span) as f32).collect();
    drop(values);
    let field = pil::from_f32(fw, fh, &field);
    cancel.check()?;

    // 2. Scaled up, then turned into a position in the colour cycle (0-255, repeating)
    let field = pil::f32_data(&pil::resize(&field, pw, ph, Resample::Bicubic));
    let cycles = repeat
        * if matches!(style, Style::Mandala | Style::Tunnel | Style::Lava) {
            2.2
        } else {
            1.0
        };
    let phase = prng.random();
    let where_ = pil::math::cycle_position(&field, cycles, phase);
    drop(field);
    let index = pil::math::table_index(&where_);
    let part = pil::math::fraction(&where_, &index);
    drop(where_);
    cancel.check()?;

    // 3. Colour: blend between neighbouring table entries, so wide bands shade
    //    smoothly instead of in 256 visible steps
    let bands: Vec<Image> = tables
        .iter()
        .map(|t| pil::from_l(pw, ph, &pil::math::channel(t, &index, &part)))
        .collect();
    drop((index, part));
    let mut img = pil::merge("RGB", &bands);
    drop(bands);
    if look != Look::Smooth {
        // take the stair-steps off the band edges
        img = pil::gaussian_blur(&img, 0.6 * f64::from(height) / 2160.0);
    }
    cancel.check()?;

    // 4. Mirror
    if mirrored_x {
        let mut full = pil::new("RGB", pw * 2, ph, (0, 0, 0, 0));
        pil::paste(&mut full, &img, 0, 0, None);
        pil::paste(
            &mut full,
            &pil::transpose(&img, Flip::LeftRight),
            pw as i32,
            0,
            None,
        );
        img = full;
    }
    if mirror == Mirror::Xy {
        let (iw, _) = pil::size(&img);
        let mut full = pil::new("RGB", iw, ph * 2, (0, 0, 0, 0));
        pil::paste(&mut full, &img, 0, 0, None);
        pil::paste(
            &mut full,
            &pil::transpose(&img, Flip::TopBottom),
            0,
            ph as i32,
            None,
        );
        img = full;
    }
    if pil::size(&img) != (width, height) {
        // odd sizes: mirrored halves are a pixel short
        img = pil::resize(&img, width, height, Resample::Bicubic);
    }
    cancel.check()?;

    // 5. Glow and a little grain
    let small = pil::resize(&img, width / 8, height / 8, Resample::Bilinear);
    let glow = pil::resize(
        &pil::gaussian_blur(&small, 6.0 * f64::from(height) / 2160.0),
        width,
        height,
        Resample::Bicubic,
    );
    let img = pil::screen(&img, &pil::point(&glow, |v| (f64::from(v) * 0.22).trunc()));
    cancel.check()?;
    let noise = pil::convert(&pil::noise(width, height, 8.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((img, res))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_matches_colorsys() {
        // colorsys.hsv_to_rgb(0.7, 0.8, 0.9)
        let [r, g, b] = hsv_to_rgb(0.7, 0.8, 0.9);
        assert_eq!(
            [r, g, b],
            [0.323_999_999_999_999_5, 0.179_999_999_999_999_97, 0.9]
        );
        assert_eq!(hsv_to_rgb(0.5, 0.0, 0.4), [0.4, 0.4, 0.4]);
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let p = Params {
            width: 96,
            height: 54,
            seed: 7,
            grain: Grain::Flat,
            ..Params::default()
        };
        let shared = Params {
            shared: crate::palettes::shared("nebula"),
            ..p.clone()
        };
        let (a, ra) = render(&p, &Cancel::NEVER).unwrap();
        let (b, rb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!(
            (ra.style, ra.colours, ra.look, ra.mirror),
            (rb.style, rb.colours, rb.look, rb.mirror)
        );
        assert!(rb.to_string().contains(", nebula, "));
    }

    #[test]
    fn names_round_trip() {
        for &s in Style::ALL {
            assert_eq!(Style::from_name(s.name()), Some(s));
        }
        assert_eq!(Colours::from_name("random"), Some(Colours::Random));
        assert_eq!(
            Colours::from_name("fire"),
            Some(Colours::Fixed(Palette::Fire))
        );
        assert_eq!(Colours::from_name("auto"), None);
    }
}
