//! Flow: thousands of fine glowing lines following an invisible, smooth field
//! of currents.
//!
//! A field of directions is made from value noise. Lines start all over the
//! picture (and a little beyond it) and follow the field; where the currents
//! meet they bunch together into bright bands, and where they part the
//! picture stays dark. The lines are added up as light, then softened by a
//! curve, so bands turn creamy white instead of clipping, and a bloom makes
//! them glow.
//!
//! Everything is drawn by hand on a buffer of numbers, without cairo, and
//! the arithmetic uses only the operations IEEE 754 defines exactly (no
//! `sin`, `exp` or `pow` from the system's maths library), so the same
//! seed gives the same lines on every platform.

use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc};
use crate::pyrandom::Random;
use crate::{Cancel, RenderError};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The colour schemes, in the order the seed picks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Violet, magenta, orange and cream, with streaks of teal and blue.
    Ember,
    /// Ice blue, cyan and white.
    Frost,
    /// Teal and green with a touch of violet, like the northern lights.
    Aurora,
    /// Amber, gold and pale cream.
    Gold,
    /// Magenta, violet and pink.
    Orchid,
    /// Soft pink, peach, lemon, mint and sky blue.
    Pastel,
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Ember,
        Palette::Frost,
        Palette::Aurora,
        Palette::Gold,
        Palette::Orchid,
        Palette::Pastel,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Ember => "ember",
            Palette::Frost => "frost",
            Palette::Aurora => "aurora",
            Palette::Gold => "gold",
            Palette::Orchid => "orchid",
            Palette::Pastel => "pastel",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    /// The colours along the palette; a line takes its colour from where
    /// it is in the picture, somewhere along these.
    pub fn stops(self) -> &'static [&'static str] {
        match self {
            Palette::Ember => &[
                "#2b1bd6", "#8a2be2", "#ff2d95", "#ff7a45", "#ffd166", "#25f0e6", "#1e7bff",
            ],
            Palette::Frost => &[
                "#2440d8", "#1e6bff", "#1fa2ff", "#3fe6ff", "#c8f6ff", "#5fd0ff", "#2f7bff",
            ],
            Palette::Aurora => &[
                "#2a5fd8", "#1596c8", "#12cfa8", "#2ef08a", "#a8ff6a", "#1ee0b8", "#6a5cff",
            ],
            Palette::Gold => &[
                "#8a3210", "#c4581a", "#f08a2a", "#ffb547", "#ffd98a", "#fff0c8", "#e0902e",
            ],
            Palette::Orchid => &[
                "#4b1fd6", "#8a2be2", "#c03cff", "#ff3df0", "#ff5fae", "#ffa6e0", "#6a3dff",
            ],
            Palette::Pastel => &[
                "#7f9cff", "#b88cff", "#ff8fcf", "#ffb08a", "#ffe88a", "#8affc8", "#8acfff",
            ],
        }
    }

    /// The background behind the lines: top and bottom.
    fn background(self) -> [&'static str; 2] {
        match self {
            Palette::Ember => ["#080517", "#0e050f"],
            Palette::Frost => ["#030718", "#050a12"],
            Palette::Aurora => ["#030b16", "#04100f"],
            Palette::Gold => ["#0b0604", "#080403"],
            Palette::Orchid => ["#0a0418", "#120410"],
            Palette::Pastel => ["#0a0a18", "#0d0812"],
        }
    }
}

/// What the currents do: the shape of the invisible field the lines follow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// Winding currents that meet in bright bands and part into dark calm.
    #[default]
    Currents,
    /// Lines that keep to their own level, like the grain of wood or the
    /// contours of a map: closed loops and islands, nothing runs together.
    Marble,
    /// Whirlpools: the lines spiral in towards a few bright eyes.
    Vortex,
    /// Long streams all running the same way, rippling like hair in the wind.
    Streams,
    /// Poles like those of magnets: lines burst out of some and arc over
    /// into others.
    Magnet,
}

impl Pattern {
    /// Every pattern, the usual one first.
    pub const ALL: &[Pattern] = &[
        Pattern::Currents,
        Pattern::Marble,
        Pattern::Vortex,
        Pattern::Streams,
        Pattern::Magnet,
    ];

    /// The name `--pattern` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Pattern::Currents => "currents",
            Pattern::Marble => "marble",
            Pattern::Vortex => "vortex",
            Pattern::Streams => "streams",
            Pattern::Magnet => "magnet",
        }
    }

    /// The pattern called `name` (see [`Pattern::name`]).
    pub fn from_name(name: &str) -> Option<Pattern> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }
}

/// The range of [`Params::lines`].
pub const LINES: (f64, f64) = (0.25, 2.0);
/// The range of [`Params::swirl`].
pub const SWIRL: (f64, f64) = (0.3, 2.0);
/// The range of [`Params::glow`].
pub const GLOW: (f64, f64) = (0.0, 1.5);

/// What to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the picture scale with it.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same picture.
    pub seed: i64,
    /// `None`: the seed picks.
    pub palette: Option<Palette>,
    /// A shared palette, used instead of `palette` when set. The seed
    /// still makes its own pick first, so nothing else changes.
    pub shared: Option<&'static Shared>,
    /// The shape of the field.
    pub pattern: Pattern,
    /// How many lines, as a share of the usual number ([`LINES`]).
    pub lines: f64,
    /// How much the field turns: low gives long lazy streams, high tight
    /// eddies ([`SWIRL`]).
    pub swirl: f64,
    /// Strength of the glow around the lines ([`GLOW`]).
    pub glow: f64,
    /// The film grain over the finished picture.
    pub grain: Grain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 7680,
            height: 2160,
            seed: 0,
            palette: None,
            shared: None,
            pattern: Pattern::Currents,
            lines: 1.0,
            swirl: 1.0,
            glow: 1.0,
            grain: Grain::Random,
        }
    }
}

/// What a render ended up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The palette the seed picked or the one set; not used when
    /// `shared` is there.
    pub palette: Palette,
    /// The shared palette used, if one was set.
    pub shared: Option<&'static Shared>,
    /// How many lines were drawn.
    pub lines: usize,
}

impl std::fmt::Display for Summary {
    /// `ember, 3648 lines`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.shared.map_or(self.palette.name(), |s| s.name);
        write!(f, "{name}, {} lines", self.lines)
    }
}

/// The palette a seed picks when none is set: the first choice the picture
/// makes.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

// ---------------------------------------------------------------------------
// Arithmetic that comes out the same everywhere
// ---------------------------------------------------------------------------

/// Sine and cosine of `a` from a polynomial, so they do not depend on the
/// platform's maths library. Accurate to about 1e-11, plenty for drawing.
pub(crate) fn sin_cos(a: f64) -> (f64, f64) {
    let q = (a / FRAC_PI_2).round_ties_even();
    let r = a - q * FRAC_PI_2;
    let r2 = r * r;
    let s = r
        * (1.0
            - r2 / 6.0
                * (1.0 - r2 / 20.0 * (1.0 - r2 / 42.0 * (1.0 - r2 / 72.0 * (1.0 - r2 / 110.0)))));
    let c = 1.0
        - r2 / 2.0
            * (1.0
                - r2 / 12.0
                    * (1.0
                        - r2 / 30.0 * (1.0 - r2 / 56.0 * (1.0 - r2 / 90.0 * (1.0 - r2 / 132.0)))));
    match (q as i64).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// The colour at `t` (0-1) along `stops`.
pub(crate) fn pal(stops: &[Rgb], t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0) * (stops.len() - 1) as f64;
    let i = (t as usize).min(stops.len() - 2);
    let f = t - i as f64;
    let (a, b) = (stops[i], stops[i + 1]);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * f)
}

// ---------------------------------------------------------------------------
// The field
// ---------------------------------------------------------------------------

/// Side of the square of random values the noise is made of; it repeats
/// after this many noise units, far more than any picture spans.
const GN: usize = 64;

/// The invisible currents: a direction and a colour for every point, in
/// the picture's own pixels.
struct Field {
    grid: Vec<f64>,
    /// Pixels per unit of the large waves; the small waves are finer.
    scale: f64,
    /// Turns of the angle over the range of the noise.
    turn: f64,
    /// Pixels per unit of the colour noise.
    colour_scale: f64,
    /// Where in the noise each layer starts: the seed's own part of it.
    offsets: [(f64, f64); 3],
    /// The angle the currents lean towards.
    base: f64,
    pattern: Pattern,
    /// The eyes of the whirlpools, or the poles of the magnets.
    poles: Vec<Pole>,
    /// The size of a pole's surroundings, in pixels.
    pole_reach: f64,
}

/// A point the field of [`Pattern::Vortex`] or [`Pattern::Magnet`] turns on.
struct Pole {
    x: f64,
    y: f64,
    /// Vortex: which way and how strongly it spins. Magnet: its charge;
    /// lines leave a positive pole and end in a negative one.
    strength: f64,
    /// Vortex: how strongly the lines are drawn inwards.
    pull: f64,
}

impl Field {
    fn new(
        rng: &mut Random,
        s: f64,
        swirl: f64,
        pattern: Pattern,
        seed: i64,
        size: (f64, f64),
    ) -> Field {
        let grid = (0..GN * GN).map(|_| rng.random()).collect();
        let mut offset = || (rng.uniform(0.0, GN as f64), rng.uniform(0.0, GN as f64));
        let offsets = [offset(), offset(), offset()];
        let base = rng.uniform(-0.35, 0.35);
        // High swirl: smaller waves that turn further; low: wide, gentle ones.
        Field {
            grid,
            scale: 620.0 * s / swirl,
            turn: 1.7 * (0.75 + 0.25 * swirl),
            colour_scale: 1100.0 * s,
            offsets,
            base,
            pattern,
            poles: Self::poles(pattern, seed, s, swirl, size),
            pole_reach: 420.0 * s / swirl,
        }
    }

    /// Where the poles are: one to a cell of a loose grid over the picture,
    /// anywhere in its cell. They come from random numbers of their own, so
    /// the other patterns draw the same lines whether or not poles exist.
    fn poles(pattern: Pattern, seed: i64, s: f64, swirl: f64, (w, h): (f64, f64)) -> Vec<Pole> {
        if !matches!(pattern, Pattern::Vortex | Pattern::Magnet) {
            return Vec::new();
        }
        let mut rng = Random::new(i128::from(seed) ^ 0x5eed_f10e);
        let spacing = 760.0 * s / swirl.sqrt();
        let cols = (w / spacing).round().max(2.0) as usize;
        let rows = (h / spacing).round().max(1.0) as usize;
        let mut poles = Vec::with_capacity(cols * rows);
        let mut sign = if rng.random() < 0.5 { 1.0 } else { -1.0 };
        for j in 0..rows {
            for i in 0..cols {
                let x = (i as f64 + rng.uniform(0.15, 0.85)) / cols as f64 * w;
                let y = (j as f64 + rng.uniform(0.2, 0.8)) / rows as f64 * h;
                let strength = sign * rng.uniform(0.6, 1.4);
                let pull = rng.uniform(0.18, 0.45);
                // Magnets alternate; whirlpools turn either way.
                sign = match pattern {
                    Pattern::Magnet => -sign,
                    _ => {
                        if rng.random() < 0.5 {
                            1.0
                        } else {
                            -1.0
                        }
                    }
                };
                poles.push(Pole {
                    x,
                    y,
                    strength,
                    pull,
                });
            }
        }
        poles
    }

    /// Smooth value noise, 0-1.
    fn noise(&self, x: f64, y: f64) -> f64 {
        let (xf, yf) = (x.floor(), y.floor());
        let (fx, fy) = (x - xf, y - yf);
        let fx = fx * fx * (3.0 - 2.0 * fx);
        let fy = fy * fy * (3.0 - 2.0 * fy);
        let n = GN as i64;
        let (xi, yi) = (xf as i64, yf as i64);
        let (a, b) = (xi.rem_euclid(n) as usize, (xi + 1).rem_euclid(n) as usize);
        let r0 = yi.rem_euclid(n) as usize * GN;
        let r1 = (yi + 1).rem_euclid(n) as usize * GN;
        let g = &self.grid;
        let top = g[r0 + a] + (g[r0 + b] - g[r0 + a]) * fx;
        let bottom = g[r1 + a] + (g[r1 + b] - g[r1 + a]) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// The two layers of noise the currents are made of, 0-1.45.
    fn waves(&self, x: f64, y: f64) -> f64 {
        let [(ax, ay), (bx, by), _] = self.offsets;
        let k = self.scale;
        self.noise(x / k + ax, y / k + ay)
            + 0.45 * self.noise(x / (k * 0.42) + bx, y / (k * 0.42) + by)
    }

    /// The winding currents at (x, y), as a unit vector.
    fn currents(&self, x: f64, y: f64) -> (f64, f64) {
        let (s, c) = sin_cos(self.base + (self.waves(x, y) / 1.45 - 0.5) * TAU * self.turn);
        (c, s)
    }

    /// The direction of the current at (x, y), as a unit vector.
    fn direction(&self, x: f64, y: f64) -> (f64, f64) {
        match self.pattern {
            Pattern::Currents => self.currents(x, y),
            Pattern::Marble => {
                // Along the level of the noise: across its slope.
                let e = self.scale * 0.01;
                let gx = self.waves(x + e, y) - self.waves(x - e, y);
                let gy = self.waves(x, y + e) - self.waves(x, y - e);
                unit(gy, -gx).unwrap_or((1.0, 0.0))
            }
            Pattern::Streams => {
                // One way for all, pushed sideways by the noise.
                let side = (self.waves(x, y) / 1.45 - 0.5) * 2.6 * self.turn;
                let (s, c) = sin_cos(self.base * 1.6);
                let (dx, dy) = unit(1.0, side).unwrap_or((1.0, 0.0));
                (dx * c - dy * s, dx * s + dy * c)
            }
            Pattern::Vortex => {
                let (mut vx, mut vy) = (0.0, 0.0);
                for p in &self.poles {
                    let (rx, ry) = ((x - p.x) / self.pole_reach, (y - p.y) / self.pole_reach);
                    let r2 = rx * rx + ry * ry;
                    let w = 1.0 / (r2 + 0.06);
                    let inv = 1.0 / (r2.sqrt() + 1e-9);
                    let (ux, uy) = (rx * inv, ry * inv);
                    // Around the eye, and a little towards it
                    vx += w * (-uy * p.strength - ux * p.pull);
                    vy += w * (ux * p.strength - uy * p.pull);
                }
                let (cx, cy) = self.currents(x, y);
                unit(vx + 0.55 * cx, vy + 0.55 * cy).unwrap_or((cx, cy))
            }
            Pattern::Magnet => {
                let (mut vx, mut vy) = (0.0, 0.0);
                for p in &self.poles {
                    let (rx, ry) = ((x - p.x) / self.pole_reach, (y - p.y) / self.pole_reach);
                    let r2 = rx * rx + ry * ry;
                    let w = p.strength / ((r2 + 0.02) * (r2.sqrt() + 1e-9));
                    vx += w * rx;
                    vy += w * ry;
                }
                let (cx, cy) = self.currents(x, y);
                unit(vx + 0.25 * cx, vy + 0.25 * cy).unwrap_or((cx, cy))
            }
        }
    }

    /// Whether a line that has reached (x, y) has arrived: in the eye of a
    /// whirlpool or on a pole that takes lines in, where it would only
    /// circle on the spot.
    fn arrived(&self, x: f64, y: f64, near: f64) -> bool {
        self.poles.iter().any(|p| {
            let takes = match self.pattern {
                Pattern::Magnet => p.strength < 0.0,
                _ => true,
            };
            let (rx, ry) = (x - p.x, y - p.y);
            takes && rx * rx + ry * ry < near * near
        })
    }

    /// Where along the palette the colour at (x, y) lies, around 0.5.
    fn tone(&self, x: f64, y: f64) -> f64 {
        let (cx, cy) = self.offsets[2];
        let k = self.colour_scale;
        (self.noise(x / k + cx, y / k + cy) - 0.5) * 1.4 + 0.5
    }
}

/// (x, y) as a unit vector; `None` when it has no direction.
fn unit(x: f64, y: f64) -> Option<(f64, f64)> {
    let len = (x * x + y * y).sqrt();
    (len > 1e-12).then(|| (x / len, y / len))
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// One line before it is traced: where it starts and how it looks.
struct Line {
    x: f64,
    y: f64,
    steps: usize,
    width: f64,
    alpha: f64,
    jitter: f64,
}

/// Light added up per pixel and channel, in units of 1/[`ONE`].
const ONE: f64 = 2048.0;

/// Red, green and blue light per pixel, added up.
pub(crate) struct Light {
    w: usize,
    h: usize,
    px: Vec<u16>,
}

impl Light {
    pub(crate) fn new(w: u32, h: u32) -> Light {
        let (w, h) = (w as usize, h as usize);
        Light {
            w,
            h,
            px: vec![0; w * h * 3],
        }
    }

    /// Add a straight piece of line from `a` to `b`, `width` pixels wide,
    /// its strength going from `a0` to `a1`. A pixel belongs to the piece
    /// if it lies across from it, start included and end not, so the pieces
    /// of a line meet without overlapping.
    pub(crate) fn segment(
        &mut self,
        a: (f64, f64),
        b: (f64, f64),
        width: f64,
        (a0, a1): (f64, f64),
        col: Rgb,
    ) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        if len2 < 1e-12 {
            return;
        }
        let inv_len = 1.0 / len2.sqrt();
        let half = width / 2.0;
        let reach = if width >= 1.0 { half + 0.5 } else { 1.0 };
        let (wf, hf) = (self.w as f64, self.h as f64);
        let x0 = (a.0.min(b.0) - reach).floor().max(0.0);
        let x1 = (a.0.max(b.0) + reach).ceil().min(wf);
        let y0 = (a.1.min(b.1) - reach).floor().max(0.0);
        let y1 = (a.1.max(b.1) + reach).ceil().min(hf);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let gain = [col[0] * ONE, col[1] * ONE, col[2] * ONE];
        for y in y0 as usize..y1 as usize {
            let py = y as f64 + 0.5 - a.1;
            let row = y * self.w;
            for x in x0 as usize..x1 as usize {
                let px = x as f64 + 0.5 - a.0;
                let t = (px * dx + py * dy) / len2;
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let d = (px * dy - py * dx).abs() * inv_len;
                let cover = if width >= 1.0 {
                    (half + 0.5 - d).clamp(0.0, 1.0)
                } else {
                    width * (1.0 - d).max(0.0)
                };
                if cover <= 0.0 {
                    continue;
                }
                let k = (a0 + (a1 - a0) * t) * cover;
                let i = (row + x) * 3;
                for c in 0..3 {
                    let add = (gain[c] * k).round_ties_even() as u16;
                    self.px[i + c] = self.px[i + c].saturating_add(add);
                }
            }
        }
    }

    /// The light as an RGB picture: added light runs through a soft curve,
    /// so a single line shows its colour and many together turn white
    /// without clipping.
    pub(crate) fn image(&self, exposure: f64) -> Image {
        let lut: Vec<u8> = (0..=u16::MAX)
            .map(|v| {
                let x = f64::from(v) / ONE * exposure;
                // 1 - e^-x, with e^x from its series so it is the same everywhere
                let e = 1.0 + x + x * x / 2.0 + x * x * x / 6.0;
                (255.0 * (1.0 - 1.0 / e)).round_ties_even() as u8
            })
            .collect();
        let data: Vec<u8> = self.px.iter().map(|&v| lut[v as usize]).collect();
        pil::from_bytes("RGB", self.w as u32, self.h as u32, &data)
    }
}

/// Render a picture. Returns the image and what it contains.
///
/// # Errors
///
/// [`RenderError::Cancelled`] if `cancel` was set, [`RenderError::TooSmall`]
/// below 4 pixels a side.
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<(Image, Summary), RenderError> {
    crate::check_size(p.width, p.height)?;
    render_at(p, p.width, p.height, *cancel)
}

/// Render a quick, smaller copy of the picture `p` describes, `width` pixels
/// wide (never larger than the picture itself).
///
/// The field and the lines are laid out for the full size, with the same
/// random numbers, and drawn smaller, so the draft shows the same currents;
/// the glow and the grain are made at the small size. For previews.
///
/// # Errors
///
/// As [`render`].
pub fn render_draft(
    p: &Params,
    width: u32,
    cancel: &Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    crate::check_size(p.width, p.height)?;
    let width = width.clamp(4, p.width);
    let height = ((u64::from(p.height) * u64::from(width)) / u64::from(p.width)).max(4) as u32;
    render_at(p, width, height.min(p.height), *cancel)
}

/// The picture `p`, drawn on `out_w` x `out_h` pixels.
fn render_at(
    p: &Params,
    out_w: u32,
    out_h: u32,
    cancel: Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    let (wf, hf) = (f64::from(p.width), f64::from(p.height));
    let (kx, ky) = (f64::from(out_w) / wf, f64::from(out_h) / hf);
    let s = hf / 1080.0;
    let lines = p.lines.clamp(LINES.0, LINES.1);
    let swirl = p.swirl.clamp(SWIRL.0, SWIRL.1);
    let glow = p.glow.clamp(GLOW.0, GLOW.1);

    let mut rng = Random::new(i128::from(p.seed));
    let r_palette = *rng.choice(Palette::ALL);
    let palette = p.palette.unwrap_or(r_palette);
    let (stops, ordered): (Vec<Rgb>, bool) = match p.shared {
        Some(shared) => (shared.colours(), shared.ordered),
        None => (palette.stops().iter().map(|c| hexc(c)).collect(), true),
    };
    let field = Field::new(&mut rng, s, swirl, p.pattern, p.seed, (wf, hf));

    // --- Where the lines start: a jittered grid over the picture and a
    // margin around it, so lines flow in from beyond the edges ---------------
    let (mx, my) = (300.0 * s, 200.0 * s);
    let (span_x, span_y) = (wf + 2.0 * mx, hf + 2.0 * my);
    let unit = 1080.0 * s;
    let wanted = (650.0 * lines * span_x * span_y / (unit * unit)).max(1.0);
    let cell = (span_x * span_y / wanted).sqrt();
    let cols = (span_x / cell).round().max(1.0) as usize;
    let rows = (span_y / cell).round().max(1.0) as usize;
    let mut starts: Vec<Line> = Vec::with_capacity(cols * rows);
    for i in 0..cols {
        for j in 0..rows {
            let x = (i as f64 + rng.random()) / cols as f64 * span_x - mx;
            let y = (j as f64 + rng.random()) / rows as f64 * span_y - my;
            let steps = rng.randint(140, 420) as usize;
            let thick = rng.random() < 0.15;
            let (width, alpha) = if thick {
                (rng.uniform(2.2, 3.4), rng.uniform(0.18, 0.36))
            } else {
                (rng.uniform(0.9, 1.6), rng.uniform(0.3, 0.7))
            };
            let jitter = rng.uniform(-0.09, 0.09);
            starts.push(Line {
                x,
                y,
                steps,
                width: width * s,
                alpha,
                jitter,
            });
        }
    }
    cancel.check()?;

    // --- Trace and draw them -----------------------------------------------
    let step = 5.0 * s;
    // Lines as long as a few waves of the field: with tighter waves, lines
    // as long as the usual ones would all run together into a few threads.
    let reach = (1.0 / swirl).min(1.5);
    let (lo_x, hi_x, lo_y, hi_y) = (-400.0 * s, wf + 400.0 * s, -300.0 * s, hf + 300.0 * s);
    let mut light = Light::new(out_w, out_h);
    let k_width = kx.midpoint(ky);
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for (n, line) in starts.iter().enumerate() {
        if n % 64 == 0 {
            cancel.check()?;
        }
        let (mut x, mut y) = (line.x, line.y);
        pts.clear();
        pts.push((x, y));
        for _ in 0..(line.steps as f64 * reach) as usize {
            let (dx, dy) = field.direction(x, y);
            x += dx * step;
            y += dy * step;
            pts.push((x, y));
            if x < lo_x || x > hi_x || y < lo_y || y > hi_y || field.arrived(x, y, 7.0 * s) {
                break;
            }
        }
        let m = pts.len();
        if m < 2 {
            continue;
        }
        // Faint at both ends, full strength along most of the middle
        let strength = |i: usize| {
            let u = i as f64 / (m - 1) as f64;
            line.alpha * (sin_cos(PI * u).0 * 1.6).clamp(0.0, 1.0)
        };
        let width = line.width * k_width;
        let mut a0 = strength(0);
        for i in 0..m - 1 {
            let (p0, p1) = (pts[i], pts[i + 1]);
            let a1 = strength(i + 1);
            let t = field.tone(p0.0, p0.1) + line.jitter;
            let col = if ordered {
                pal(&stops, t)
            } else {
                palettes::along(&stops, t, false)
            };
            light.segment(
                (p0.0 * kx, p0.1 * ky),
                (p1.0 * kx, p1.1 * ky),
                width,
                (a0, a1),
                col,
            );
            a0 = a1;
        }
    }
    cancel.check()?;

    // --- Light, background and glow ----------------------------------------
    let lines_img = light.image(1.15);
    drop(light);
    let [top, bottom] = match p.shared {
        // Night tinted with the palette, a little lighter at the top.
        Some(shared) => [shared.night(0.07), shared.night(0.045)],
        None => palette.background().map(hexc),
    };
    let (w, h) = (out_w as usize, out_h as usize);
    let mut bg = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let v = y as f64 / (h.max(2) - 1) as f64;
        let px: [u8; 3] = std::array::from_fn(|c| {
            (255.0 * (top[c] + (bottom[c] - top[c]) * v)).round_ties_even() as u8
        });
        for _ in 0..w {
            bg.extend_from_slice(&px);
        }
    }
    let img = pil::screen(&pil::from_bytes("RGB", out_w, out_h, &bg), &lines_img);
    drop(bg);
    cancel.check()?;

    let so = f64::from(out_h) / 1080.0;
    let img = if glow > 0.0 {
        let small = pil::resize(
            &lines_img,
            (out_w / 4).max(1),
            (out_h / 4).max(1),
            Resample::Bilinear,
        );
        let wide = pil::resize(
            &pil::gaussian_blur(&small, 9.0 * so),
            out_w,
            out_h,
            Resample::Bicubic,
        );
        let tight = pil::resize(
            &pil::gaussian_blur(&small, 2.0 * so),
            out_w,
            out_h,
            Resample::Bicubic,
        );
        let wide = pil::point(&wide, |v| f64::from(v) * 0.9 * glow);
        let tight = pil::point(&tight, |v| f64::from(v) * 0.45 * glow);
        pil::screen(&img, &pil::screen(&wide, &tight))
    } else {
        img
    };
    drop(lines_img);
    cancel.check()?;

    let noise = pil::convert(&pil::noise(out_w, out_h, 14.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((
        img,
        Summary {
            palette,
            shared: p.shared,
            lines: starts.len(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_cos_is_close_to_the_library() {
        for i in -2000..2000 {
            let a = f64::from(i) * 0.0137;
            let (s, c) = sin_cos(a);
            assert!((s - a.sin()).abs() < 1e-9, "sin {a}");
            assert!((c - a.cos()).abs() < 1e-9, "cos {a}");
        }
    }

    #[test]
    fn the_seed_palette_is_the_one_rendered() {
        for seed in [1, 2, 3, 40] {
            let p = Params {
                width: 96,
                height: 54,
                seed,
                grain: Grain::Flat,
                ..Params::default()
            };
            let (_, summary) = render(&p, &Cancel::NEVER).unwrap();
            assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let p = Params {
            width: 96,
            height: 54,
            seed: 3,
            grain: Grain::Flat,
            ..Params::default()
        };
        let shared = Params {
            shared: palettes::shared("lagoon"),
            ..p.clone()
        };
        let (a, sa) = render(&p, &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!((sa.palette, sa.lines), (sb.palette, sb.lines));
        assert_eq!(sb.to_string(), format!("lagoon, {} lines", sb.lines));
    }

    #[test]
    fn palette_names_round_trip() {
        for &p in Palette::ALL {
            assert_eq!(Palette::from_name(p.name()), Some(p));
        }
        assert_eq!(Palette::from_name("neon"), None);
    }

    #[test]
    fn too_small_is_an_error() {
        let p = Params {
            width: 3,
            height: 40,
            ..Params::default()
        };
        assert!(matches!(
            render(&p, &Cancel::NEVER),
            Err(RenderError::TooSmall { .. })
        ));
    }

    #[test]
    fn a_draft_has_the_asked_width() {
        let p = Params {
            width: 960,
            height: 270,
            grain: Grain::Flat,
            ..Params::default()
        };
        let (img, _) = render_draft(&p, 240, &Cancel::NEVER).unwrap();
        assert_eq!(pil::size(&img), (240, 67));
    }
}
