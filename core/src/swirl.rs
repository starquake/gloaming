//! Swirl: liquid paint swirled together, edge to edge, like marbled oil paint
//! or poured acrylic in neon colours, painted with visible brush streaks.
//!
//! The picture is a field of brush strokes. Each pixel's place is carried
//! back through a swirling flow: two combs first drew the paint out into long
//! parallel curves that converge and fold back, then layers of curl noise,
//! which move the paint without squeezing it, bent it from wide S-curves to
//! small ripples, and between them vortices wound it around a centre into
//! spiral eyes. Where the place lands, a slow, nearly straight field gives
//! the coordinate across the strokes. It is cut into regions of one family
//! of colour, neighbours contrasting, each a bundle of ten to forty strokes
//! from hairlines to broad ones: shades and neighbouring hues of the family,
//! now and then a near-black stroke or one of a contrasting colour.
//!
//! A stroke is wet and rounded: darker towards its edges, with a lighter
//! ridge off its middle; some melt into the stroke beside them. Along the
//! flow a stroke drifts in colour, lightness and width, swelling, tapering
//! and now and then ending as its neighbour takes its place. Across it run
//! the bristle marks: fine streaks lighter and darker, thin lines that come
//! and go, and now and then a thread of a foreign colour. Every pixel's
//! colour is the average over the stretch of the coordinate it covers (its
//! footprint, from the differences to its neighbours), so the strokes and the
//! streaks are antialiased however tightly the flow packs them; where it
//! packs them finer than a pixel, as in an eye, the pixel takes its
//! region's colour, not a mud of all of them.
//!
//! Sizes are in units of the picture's shorter side, from the top left: the
//! same seed gives the same paint at every size of one shape, and one screen
//! shows the left half of two. As in [`crate::tangle`], the arithmetic keeps
//! to what IEEE 754 defines exactly (sines from [`crate::flow`]'s
//! polynomial, square roots, no powers), so the same seed gives the same
//! picture on every platform.

use crate::flow::sin_cos;
use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image};
use crate::pymath::{Rgb, hexc};
use crate::pyrandom::Random;
use crate::relief::{mix, place, unit};
use crate::{Cancel, Cancelled, RenderError};
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The colour schemes, in the order the seed picks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Magenta, electric blue, cyan, lime, yellow, orange and violet.
    Neon,
    /// Turquoise, coral, mango, hot pink and leaf green.
    Tropic,
    /// Reds, orange and gold, with a little deep violet.
    Ember,
    /// Deep blue, cyan, teal and sea green, with now and then white foam.
    Ocean,
    /// Magenta, violet, pink and indigo.
    Orchid,
    /// Lime, yellow and cyan, with much black between.
    Acid,
}

/// What a palette is made of.
struct Colours {
    /// The colours, and how often each comes compared with the others.
    bands: Vec<(Rgb, f64)>,
    /// The near-black of the darkest strokes.
    vein: Rgb,
    /// Extra share of strokes that are near-black, beyond the style's own.
    dark: f64,
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Neon,
        Palette::Tropic,
        Palette::Ember,
        Palette::Ocean,
        Palette::Orchid,
        Palette::Acid,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Neon => "neon",
            Palette::Tropic => "tropic",
            Palette::Ember => "ember",
            Palette::Ocean => "ocean",
            Palette::Orchid => "orchid",
            Palette::Acid => "acid",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    fn colours(self) -> Colours {
        let c = |vein: &str, dark: f64, bands: &[(&str, f64)]| Colours {
            bands: bands.iter().map(|&(h, w)| (hexc(h), w)).collect(),
            vein: hexc(vein),
            dark,
        };
        match self {
            Palette::Neon => c(
                "#06040c",
                0.0,
                &[
                    ("#ff1fb4", 1.0),
                    ("#1f4dff", 1.0),
                    ("#00e5ff", 1.0),
                    ("#8cff1a", 0.9),
                    ("#ffe81a", 0.8),
                    ("#ff6a00", 0.6),
                    ("#8a2bff", 0.6),
                ],
            ),
            Palette::Tropic => c(
                "#03080a",
                0.0,
                &[
                    ("#00d8c8", 1.0),
                    ("#ff3d2e", 1.0),
                    ("#ffa41a", 0.9),
                    ("#ff1f8e", 1.0),
                    ("#3ccf2a", 0.9),
                    ("#0a8ad8", 0.35),
                ],
            ),
            Palette::Ember => c(
                "#0a0303",
                0.0,
                &[
                    ("#ff1e1e", 1.0),
                    ("#c8082a", 0.8),
                    ("#ff5a0a", 1.0),
                    ("#ff9a14", 0.9),
                    ("#ffd21e", 0.8),
                    ("#e0105a", 0.6),
                    ("#5a1ab0", 0.2),
                ],
            ),
            Palette::Ocean => c(
                "#02060c",
                0.0,
                &[
                    ("#0a2ad8", 1.0),
                    ("#0a6aff", 1.0),
                    ("#00d0ff", 1.0),
                    ("#00a8a0", 0.9),
                    ("#1ee08a", 0.8),
                    ("#2a1aa0", 0.5),
                    ("#40ffe8", 0.12),
                ],
            ),
            Palette::Orchid => c(
                "#07030a",
                0.0,
                &[
                    ("#ff1fc8", 1.0),
                    ("#8a1eff", 1.0),
                    ("#ff6ab4", 0.9),
                    ("#3a1ad8", 0.9),
                    ("#c02aff", 0.8),
                    ("#ff2a6a", 0.6),
                ],
            ),
            Palette::Acid => c(
                "#030502",
                0.12,
                &[
                    ("#a8ff00", 1.0),
                    ("#fff200", 0.9),
                    ("#00f0ff", 0.9),
                    ("#2aff5a", 0.7),
                    ("#e0ff60", 0.4),
                ],
            ),
        }
    }
}

/// The largest channel.
fn value(c: Rgb) -> f64 {
    c[0].max(c[1]).max(c[2])
}

impl Colours {
    /// The colours of a shared palette: those too dark to show left out (or
    /// brightened, if few are left), the dark ones raised and the pale ones
    /// made more saturated so the paint stays vivid; the near-black strokes
    /// the palette's darkest hue.
    fn shared(shared: &Shared) -> Colours {
        let cols = shared.colours();
        let mut bright: Vec<Rgb> = cols.iter().copied().filter(|&c| value(c) >= 0.25).collect();
        if bright.len() < 3 {
            bright.clone_from(&cols);
        }
        let bands = bright
            .into_iter()
            .map(|c| {
                let c = if value(c) < 0.6 {
                    palettes::with_value(c, 0.6)
                } else {
                    c
                };
                // A pale colour more saturated, so it does not go chalky; a
                // grey stays grey.
                let sat = palettes::saturation(c);
                let c = if sat > 0.05 && sat < 0.66 {
                    palettes::saturate(c, 0.66 / sat).map(|v| v.max(0.0))
                } else {
                    c
                };
                (c, 1.0)
            })
            .collect();
        Colours {
            bands,
            vein: shared.night(0.035),
            dark: 0.0,
        }
    }
}

/// How the paint flows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// Thick paint swirled together: bundles of brush strokes in long
    /// sweeping curves, folds and a few spiral eyes, with bristle streaks
    /// everywhere.
    #[default]
    Paint,
    /// The same flow in satin: strokes that melt softly into each other,
    /// low contrast, hardly any black.
    Silk,
    /// Bundles of bright strokes with broad, faintly streaked black between
    /// them.
    Ink,
    /// More turbulence: more, tighter spiral eyes and folds.
    Storm,
}

impl Style {
    /// Every style, the usual one first.
    pub const ALL: &[Style] = &[Style::Paint, Style::Silk, Style::Ink, Style::Storm];

    /// The name `--style` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Style::Paint => "paint",
            Style::Silk => "silk",
            Style::Ink => "ink",
            Style::Storm => "storm",
        }
    }

    /// The style called `name` (see [`Style::name`]).
    pub fn from_name(name: &str) -> Option<Style> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }

    /// How its paint flows and looks.
    fn look(self) -> Look {
        let paint = Look {
            cells: 3.5,
            meander: 0.45,
            strokes: (10, 40),
            combs: [(0.5, 0.14), (0.35, 0.12)],
            curls: [(0.45, 0.6, 12), (1.6, 0.04, 3), (5.0, 0.0, 1)],
            twirls: &[(1.0, 0.6, 3.6), (0.45, 0.4, 2.4)],
            black: 0.0,
            dark: 0.17,
            contrast: 0.06,
            depth: (0.4, 0.85),
            soft: 0.3,
            light: (0.5, 1.1),
            drift: 1.0,
            taper: 0.9,
            ridge: 0.25,
            streak: 1.0,
            lines: 1.0,
            threads: 1.0,
        };
        match self {
            Style::Paint => paint,
            Style::Silk => Look {
                dark: 0.0,
                contrast: 0.02,
                depth: (0.06, 0.2),
                soft: 0.92,
                light: (0.72, 1.05),
                drift: 0.7,
                ridge: 0.18,
                streak: 0.5,
                lines: 0.3,
                threads: 0.25,
                ..paint
            },
            Style::Ink => Look {
                black: 0.42,
                dark: 0.06,
                contrast: 0.07,
                depth: (0.3, 0.7),
                light: (0.65, 1.12),
                streak: 1.4,
                lines: 1.5,
                threads: 1.2,
                ..paint
            },
            Style::Storm => Look {
                cells: 3.8,
                combs: [(0.75, 0.34), (0.5, 0.26)],
                curls: [(0.55, 1.0, 14), (1.9, 0.12, 4), (5.0, 0.0, 1)],
                twirls: &[(0.8, 0.65, 4.4), (0.42, 0.5, 3.0)],
                ..paint
            },
        }
    }
}

/// How a style flows and looks; sizes in units of the picture's shorter
/// side.
#[derive(Clone, Copy)]
struct Look {
    /// Regions of one family of colour per unit, across the flow.
    cells: f64,
    /// How far the regions meander before the flow moves them, in regions.
    meander: f64,
    /// The fewest and most strokes in a region.
    strokes: (u32, u32),
    /// The combs drawn through the paint first: how many waves per unit
    /// along the bands, and how far they move the paint (units).
    combs: [(f64, f64); 2],
    /// The curl noise, from the widest: its scale (features per unit), how
    /// far it moves the paint (units) and in how many steps.
    curls: [(f64, f64, u32); 3],
    /// The vortices, layer by layer from the widest: the size of a layer's
    /// cells (units), the chance of a vortex in one, and the most it turns
    /// at its centre (in half turns).
    twirls: &'static [(f64, f64, f64)],
    /// The share of regions that are near-black.
    black: f64,
    /// The share of near-black strokes in a coloured region.
    dark: f64,
    /// The share of strokes in a contrasting colour.
    contrast: f64,
    /// How much a stroke darkens towards its edges: least and most.
    depth: (f64, f64),
    /// The share of strokes that melt into the one before.
    soft: f64,
    /// The lightness of the strokes of a family: darkest and lightest.
    light: (f64, f64),
    /// How much a stroke's colour and lightness drift along it.
    drift: f64,
    /// How much a stroke's width drifts along it (1: down to nothing).
    taper: f64,
    /// How bright the lighter ridge of a stroke is.
    ridge: f64,
    /// How strong the streaks, the lines and the threads of another colour
    /// are, at the usual detail.
    streak: f64,
    lines: f64,
    threads: f64,
}

/// The range of [`Params::turbulence`].
pub const TURBULENCE: (f64, f64) = (0.4, 2.0);
/// The range of [`Params::detail`].
pub const DETAIL: (f64, f64) = (0.0, 2.0);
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
    /// How the paint flows.
    pub style: Style,
    /// How much the flow folds and winds, as a share of the usual
    /// ([`TURBULENCE`]).
    pub turbulence: f64,
    /// How strong and fine the streaks are, as a share of the usual
    /// ([`DETAIL`]).
    pub detail: f64,
    /// How vivid and bright the paint is ([`GLOW`]).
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
            style: Style::Paint,
            turbulence: 1.0,
            detail: 1.0,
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
    /// The style drawn.
    pub style: Style,
    /// How many spiral eyes have their centre in the picture.
    pub eyes: usize,
}

impl std::fmt::Display for Summary {
    /// `neon, paint, 5 eyes`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, {}, {} {}",
            self.shared.map_or(self.palette.name(), |s| s.name),
            self.style.name(),
            self.eyes,
            if self.eyes == 1 { "eye" } else { "eyes" }
        )
    }
}

/// The palette a seed picks when none is set: the first choice the picture
/// makes.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

// ---------------------------------------------------------------------------
// Noise
// ---------------------------------------------------------------------------

/// Gradient noise on a lattice of 256 by 256, from a seed.
struct Noise {
    perm: [u8; 512],
    grad: [(f64, f64); 256],
}

/// The smooth step of the noise, and its slope.
fn fade(t: f64) -> (f64, f64) {
    (
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0),
        30.0 * t * t * (t * (t - 2.0) + 1.0),
    )
}

impl Noise {
    fn new(seed: u64) -> Noise {
        let mut order: [u8; 256] = std::array::from_fn(|i| i as u8);
        for i in (1..256).rev() {
            let j = (unit(seed, i as u64) * (i + 1) as f64) as usize;
            order.swap(i, j.min(i));
        }
        let perm = std::array::from_fn(|i| order[i & 255]);
        let grad = std::array::from_fn(|i| {
            let (s, c) = sin_cos(TAU * unit(seed ^ 0x6a4d, i as u64));
            (c, s)
        });
        Noise { perm, grad }
    }

    fn at(&self, ix: i64, iy: i64) -> (f64, f64) {
        let a = self.perm[(ix & 255) as usize] as usize;
        self.grad[self.perm[a + (iy & 255) as usize] as usize]
    }

    /// The noise at `(x, y)`, about -0.7 to 0.7, and its slope in x and y.
    fn eval(&self, x: f64, y: f64) -> (f64, f64, f64) {
        let (fx, fy) = (x.floor(), y.floor());
        let (ix, iy) = (fx as i64, fy as i64);
        let (x, y) = (x - fx, y - fy);
        let g00 = self.at(ix, iy);
        let g10 = self.at(ix + 1, iy);
        let g01 = self.at(ix, iy + 1);
        let g11 = self.at(ix + 1, iy + 1);
        let a = g00.0 * x + g00.1 * y;
        let b = g10.0 * (x - 1.0) + g10.1 * y;
        let c = g01.0 * x + g01.1 * (y - 1.0);
        let d = g11.0 * (x - 1.0) + g11.1 * (y - 1.0);
        let (u, du) = fade(x);
        let (v, dv) = fade(y);
        let k = a - b - c + d;
        let n = a + u * (b - a) + v * (c - a) + u * v * k;
        let kx = g00.0 - g10.0 - g01.0 + g11.0;
        let ky = g00.1 - g10.1 - g01.1 + g11.1;
        let nx =
            g00.0 + u * (g10.0 - g00.0) + v * (g01.0 - g00.0) + u * v * kx + du * (b - a + v * k);
        let ny =
            g00.1 + u * (g10.1 - g00.1) + v * (g01.1 - g00.1) + u * v * ky + dv * (c - a + u * k);
        (n, nx, ny)
    }

    /// The noise at `(x, y)` alone.
    fn value(&self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (x.floor(), y.floor());
        let (ix, iy) = (fx as i64, fy as i64);
        let (x, y) = (x - fx, y - fy);
        let g00 = self.at(ix, iy);
        let g10 = self.at(ix + 1, iy);
        let g01 = self.at(ix, iy + 1);
        let g11 = self.at(ix + 1, iy + 1);
        let a = g00.0 * x + g00.1 * y;
        let b = g10.0 * (x - 1.0) + g10.1 * y;
        let c = g01.0 * x + g01.1 * (y - 1.0);
        let d = g11.0 * (x - 1.0) + g11.1 * (y - 1.0);
        let u = fade(x).0;
        let v = fade(y).0;
        a + u * (b - a) + v * (c - a) + u * v * (a - b - c + d)
    }
}

/// A turned, scaled and shifted frame for one layer of noise, so no two
/// layers line up and none lines up with the picture's axes.
#[derive(Clone, Copy)]
struct Frame2 {
    scale: f64,
    cos: f64,
    sin: f64,
    off: (f64, f64),
}

impl Frame2 {
    fn new(id: u64, scale: f64) -> Frame2 {
        let (sin, cos) = sin_cos(TAU * unit(id, 1));
        Frame2 {
            scale,
            cos,
            sin,
            off: (unit(id, 2) * 256.0, unit(id, 3) * 256.0),
        }
    }

    /// `(x, y)` in the frame.
    fn map(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.scale * (self.cos * x - self.sin * y) + self.off.0,
            self.scale * (self.sin * x + self.cos * y) + self.off.1,
        )
    }

    /// A direction `(x, y)` in the frame back in the picture (unscaled).
    fn back(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.cos * x + self.sin * y, -self.sin * x + self.cos * y)
    }
}

// ---------------------------------------------------------------------------
// The flow
// ---------------------------------------------------------------------------

/// One layer of curl noise: it moves the paint along the lines of equal
/// noise, so it neither gathers nor thins it.
struct Curl {
    frames: [Frame2; 2],
    /// How far a step moves the paint, in units.
    reach: f64,
    steps: u32,
}

/// A comb drawn through the paint: it moves the paint across the bands by
/// an amount that changes smoothly along them, so straight bands are drawn
/// out into long parallel curves and folds. A shear, so it neither gathers
/// nor thins the paint.
struct Comb {
    /// The way it moves the paint.
    dir: (f64, f64),
    /// Waves per unit along the way it changes.
    freq: f64,
    reach: f64,
    off: f64,
}

impl Comb {
    fn apply(&self, noise: &Noise, q: (f64, f64)) -> (f64, f64) {
        let along = -q.0 * self.dir.1 + q.1 * self.dir.0;
        let x = along * self.freq + self.off;
        let n = noise.value(x, self.off * 0.37 + 0.5);
        (
            q.0 + self.dir.0 * self.reach * n,
            q.1 + self.dir.1 * self.reach * n,
        )
    }
}

/// One layer of vortices: at most one in each cell of a turned grid, all
/// inside their cells, so they never overlap.
struct Twirls {
    frame: Frame2,
    id: u64,
    chance: f64,
    /// The most a vortex turns at its centre, in radians.
    turn: f64,
}

/// A vortex: its centre (units), its radius squared and how much it turns
/// at the centre.
#[derive(Clone, Copy)]
struct Vortex {
    centre: (f64, f64),
    r2: f64,
    turn: f64,
}

impl Twirls {
    /// The vortex of the cell `(k, j)` of the layer, if it has one.
    fn vortex(&self, k: i64, j: i64) -> Option<Vortex> {
        let id = place(self.id, k, j);
        if unit(id, 1) >= self.chance {
            return None;
        }
        // The radius, in cells, and the centre where it fits in the cell.
        let r = 0.22 + 0.26 * unit(id, 2);
        let room = 0.5 - r;
        let cx = k as f64 + 0.5 + (unit(id, 3) * 2.0 - 1.0) * room;
        let cy = j as f64 + 0.5 + (unit(id, 4) * 2.0 - 1.0) * room;
        // Back to the picture.
        let f = &self.frame;
        let (x, y) = ((cx - f.off.0) / f.scale, (cy - f.off.1) / f.scale);
        let centre = (f.cos * x + f.sin * y, -f.sin * x + f.cos * y);
        let radius = r / f.scale;
        let way = if unit(id, 5) < 0.5 { 1.0 } else { -1.0 };
        let how = 0.35 + 0.65 * unit(id, 6);
        Some(Vortex {
            centre,
            r2: radius * radius,
            turn: way * self.turn * how,
        })
    }

    fn apply(&self, q: (f64, f64)) -> (f64, f64) {
        let (gx, gy) = self.frame.map(q);
        let Some(v) = self.vortex(gx.floor() as i64, gy.floor() as i64) else {
            return q;
        };
        let (dx, dy) = (q.0 - v.centre.0, q.1 - v.centre.1);
        let d2 = dx * dx + dy * dy;
        if d2 >= v.r2 {
            return q;
        }
        let t = 1.0 - d2 / v.r2;
        let (s, c) = sin_cos(v.turn * t * t * t);
        (v.centre.0 + c * dx - s * dy, v.centre.1 + s * dx + c * dy)
    }
}

/// One step of the way from a pixel back to where its paint came from.
enum Warp {
    Curl(Curl),
    Comb(Comb),
    Twirls(Twirls),
}

/// What the field gives for a point: the coordinate across the strokes,
/// the coordinate along them, and a slow change in how strongly the paint
/// is streaked.
#[derive(Clone, Copy, Default)]
struct Sample {
    s: f64,
    u: f64,
    m: f64,
}

// ---------------------------------------------------------------------------
// The strokes
// ---------------------------------------------------------------------------

/// Regions laid out across the flow before they repeat: far more than a
/// picture shows. A region spans about one unit of the coordinate across
/// the strokes.
const CELLS: usize = 4096;

/// One stroke of paint.
#[derive(Clone, Copy)]
struct Stroke {
    /// Where it starts across the flow, within the table, and how wide it
    /// is; and how wide the one before it is.
    lo: f64,
    width: f64,
    before: f64,
    /// Its colour, and the colour it drifts towards along its length.
    colour: Rgb,
    drift: Rgb,
    /// Which of the palette's colours it is made from (`usize::MAX`: none,
    /// a near-black stroke).
    index: usize,
    /// Which region it belongs to.
    region: u32,
    /// Where across it its lighter ridge is (0-1), and how bright.
    peak: f64,
    ridge: f64,
    /// How much it darkens towards its edges.
    depth: f64,
    /// Whether it melts into the stroke before instead of meeting it.
    soft: bool,
    /// How quickly its width drifts along it.
    wave: f64,
    id: u64,
}

/// A region of strokes of one family of colour.
#[derive(Clone, Copy)]
struct Region {
    /// The average of its strokes as they show.
    mean: Rgb,
}

/// Everything a picture is made from.
struct Scene {
    noise: Noise,
    warps: Vec<Warp>,
    /// The base of the coordinate across the strokes: its way, its meander.
    dir: (f64, f64),
    cells: f64,
    meander: [Frame2; 2],
    meander_amp: f64,
    shift: f64,
    /// The slow change in how strongly the paint is streaked.
    streaky: Frame2,
    strokes: Vec<Stroke>,
    regions: Vec<Region>,
    /// For every unit of the table, the stroke at its start.
    first: Vec<u32>,
    /// The palette's colours, as vivid as the strokes: a thread takes one.
    threads: Vec<Rgb>,
    look: Look,
    detail: f64,
    /// Width and height of the picture in units.
    width: f64,
    height: f64,
}

impl Scene {
    fn new(p: &Params, cancel: Cancel<'_>) -> Result<(Scene, Palette), Cancelled> {
        let turbulence = p.turbulence.clamp(TURBULENCE.0, TURBULENCE.1);
        let detail = p.detail.clamp(DETAIL.0, DETAIL.1);
        let glow = p.glow.clamp(GLOW.0, GLOW.1);
        let mut rng = Random::new(i128::from(p.seed));
        let r_palette = *rng.choice(Palette::ALL);
        let palette = p.palette.unwrap_or(r_palette);
        let seed = mix(rng.getrandbits(64));
        let col = p.shared.map_or_else(|| palette.colours(), Colours::shared);
        let side = f64::from(p.width.min(p.height));
        let (width, height) = (f64::from(p.width) / side, f64::from(p.height) / side);
        let look = p.style.look();
        let u = |n: u64| unit(seed, n);
        let (sin, cos) = sin_cos(TAU * u(10));

        // --- The flow, from the pixel back: the finest ripples first, the
        // combs that first drew the paint out last ------------------------
        let curl = |n: u64, (scale, reach, steps): (f64, f64, u32)| {
            Warp::Curl(Curl {
                frames: [
                    Frame2::new(mix(seed ^ (n * 2 + 100)), scale),
                    Frame2::new(mix(seed ^ (n * 2 + 101)), scale * 2.03),
                ],
                reach: reach * turbulence / f64::from(steps),
                steps,
            })
        };
        let twirls = |n: u64, &(size, chance, turn): &(f64, f64, f64)| {
            Warp::Twirls(Twirls {
                frame: Frame2::new(mix(seed ^ (n + 200)), 1.0 / size),
                id: mix(seed ^ (n + 300)),
                chance,
                turn: turn * PI * (0.5 + 0.5 * turbulence),
            })
        };
        let mut warps = Vec::new();
        if look.curls[2].1 > 0.0 {
            warps.push(curl(2, look.curls[2]));
        }
        for n in (1..look.twirls.len()).rev() {
            warps.push(twirls(n as u64, &look.twirls[n]));
        }
        warps.push(curl(1, look.curls[1]));
        warps.push(twirls(0, &look.twirls[0]));
        warps.push(curl(0, look.curls[0]));
        // The combs: across the first bands, and at a slant to them.
        for (n, &(freq, reach)) in look.combs.iter().enumerate() {
            let slant = (u(20 + n as u64) - 0.5) * if n == 0 { 0.5 } else { 1.6 };
            let (s, c) = sin_cos(slant);
            warps.push(Warp::Comb(Comb {
                dir: (cos * c - sin * s, sin * c + cos * s),
                freq,
                reach: reach * turbulence,
                off: u(30 + n as u64) * 200.0,
            }));
        }
        cancel.check()?;

        // --- The strokes ---------------------------------------------------
        let (strokes, regions, first, threads) = Self::strokes(seed, &col, &look, glow);
        Ok((
            Scene {
                noise: Noise::new(mix(seed ^ 0x401)),
                warps,
                dir: (cos, sin),
                cells: look.cells,
                meander: [
                    Frame2::new(mix(seed ^ 0x402), 0.8),
                    Frame2::new(mix(seed ^ 0x403), 1.7),
                ],
                meander_amp: look.meander,
                shift: u(11) * CELLS as f64,
                streaky: Frame2::new(mix(seed ^ 0x404), 1.6),
                strokes,
                regions,
                first,
                threads,
                look,
                detail,
                width,
                height,
            },
            palette,
        ))
    }

    /// The strokes of every region, the regions' families chosen so that
    /// neighbours differ.
    #[allow(clippy::type_complexity)]
    fn strokes(
        seed: u64,
        col: &Colours,
        look: &Look,
        glow: f64,
    ) -> (Vec<Stroke>, Vec<Region>, Vec<u32>, Vec<Rgb>) {
        let n = col.bands.len();
        let norm = |c: Rgb| palettes::with_value(c, 1.0);
        // How far apart two colours are: in hue, and a little in lightness.
        let apart = |a: usize, b: usize| {
            let (ca, cb) = (col.bands[a].0, col.bands[b].0);
            let (na, nb) = (norm(ca), norm(cb));
            (0..3).map(|k| (na[k] - nb[k]).abs()).sum::<f64>()
                + 0.5 * (palettes::luma(ca) - palettes::luma(cb)).abs()
        };
        // A palette of nearly one hue: the strokes differ more in lightness.
        let mut spread = 0.0;
        for a in 0..n {
            for b in a + 1..n {
                spread += apart(a, b);
            }
        }
        spread /= (n * (n - 1) / 2).max(1) as f64;
        let narrow = ((1.2 - spread) / 0.6).clamp(0.0, 1.0);
        let (light_lo, light_hi) = (look.light.0 - 0.28 * narrow, look.light.1);
        // The colours made as vivid as the glow asks.
        let vivid: Vec<Rgb> = col
            .bands
            .iter()
            .map(|&(c, _)| {
                let c =
                    palettes::saturate(c, 0.8 + 0.2 * glow.min(1.0) + 0.1 * (glow - 1.0).max(0.0));
                palettes::scale(c, 0.62 + 0.3 * glow).map(|v| v.clamp(0.0, 1.0))
            })
            .collect();
        // For each colour, the others from nearest to furthest.
        let order: Vec<Vec<usize>> = (0..n)
            .map(|a| {
                let mut o: Vec<usize> = (0..n).filter(|&b| b != a).collect();
                o.sort_by(|&x, &y| apart(a, x).total_cmp(&apart(a, y)));
                o
            })
            .collect();
        // A near-black stroke, tinted with the family; the higher `k`, the
        // more it shows, so black regions are faintly streaked.
        let black = |tint: Rgb, k: f64| palettes::mix(col.vein, tint, 0.04 + 0.14 * k * k);

        // A palette's own dark share counts less in a soft style.
        let dark = look.dark + col.dark * (1.0 - look.soft);
        let mut strokes: Vec<Stroke> = Vec::new();
        let mut regions: Vec<Region> = Vec::new();
        let (mut prev, mut before) = (usize::MAX, usize::MAX);
        let mut was_black = false;
        let mut lo = 0.0;
        let mut r = 0u64;
        while lo < CELLS as f64 {
            let rid = place(seed ^ 0x5e61, r as i64, 0);
            let x = |k: u64| unit(rid, k);
            let span = (0.55 + 1.0 * x(1)).min(CELLS as f64 - lo);
            let is_black = !was_black && x(2) < look.black;
            was_black = is_black;
            // The family: any colour but the last two, the further from the
            // last the likelier.
            let weights: Vec<f64> = (0..n)
                .map(|c| {
                    if c == prev || (c == before && n > 3) {
                        0.0
                    } else {
                        let d = if prev < n { apart(c, prev) } else { 1.0 };
                        col.bands[c].1 * (0.25 + d)
                    }
                })
                .collect();
            let sum: f64 = weights.iter().sum();
            let mut pick_at = x(3) * sum;
            let mut family = n - 1;
            for (c, wt) in weights.iter().enumerate() {
                if pick_at < *wt {
                    family = c;
                    break;
                }
                pick_at -= wt;
            }
            while weights[family] <= 0.0 && family > 0 {
                family -= 1;
            }
            if !is_black {
                before = prev;
                prev = family;
            }
            let base = vivid[family];
            let near = &order[family];
            let far = &near[near.len() / 2..];
            // The widths of its strokes, from hairlines to broad ones.
            let (least, most) = look.strokes;
            let count = least + (x(4) * f64::from(most - least + 1)) as u32;
            let widths: Vec<f64> = (0..count)
                .map(|i| {
                    let w = unit(rid, 100 + u64::from(i));
                    0.035 + w * w * w
                })
                .collect();
            let total: f64 = widths.iter().sum();
            let mut mean = [0.0; 3];
            let mut at = lo;
            for (i, w) in widths.iter().enumerate() {
                let width = w / total * span;
                let sid = mix(rid ^ (i as u64 + 1));
                let y = |k: u64| unit(sid, k);
                let (colour, drift, index) = if is_black {
                    let k = y(1);
                    (black(base, k), black(base, 1.0 - k), usize::MAX)
                } else if y(1) < dark {
                    let k = y(2);
                    (black(base, k), black(base, 1.0 - k), usize::MAX)
                } else if y(1) < dark + look.contrast && !far.is_empty() {
                    let c = far[(y(2) * far.len() as f64) as usize % far.len()];
                    let l = 0.85 + 0.25 * y(3);
                    let v = palettes::scale(vivid[c], l);
                    (v, palettes::scale(vivid[c], 1.9 - l), c)
                } else {
                    // A shade of the family, now and then leaning to a
                    // neighbouring hue.
                    let hue = y(2);
                    let towards = if near.is_empty() {
                        base
                    } else {
                        vivid[near[(y(3) * 2.0).min(near.len() as f64 - 1.0) as usize]]
                    };
                    let c = palettes::mix(base, towards, 0.55 * hue * hue);
                    let d = palettes::mix(base, towards, 0.35 + 0.5 * y(5));
                    // A light hue darkened turns muddy (yellow to olive):
                    // it is darkened less.
                    let lightness = |c: Rgb, t: f64| {
                        let pale = ((palettes::luma(c) - 0.4) / 0.35).clamp(0.0, 1.0);
                        let lo = light_lo + (0.8 - light_lo).max(0.0) * pale;
                        lo + (light_hi - lo) * t
                    };
                    (
                        palettes::scale(c, lightness(c, y(4))),
                        palettes::scale(d, lightness(d, y(6))),
                        family,
                    )
                };
                let depth = look.depth.0 + (look.depth.1 - look.depth.0) * y(7);
                let ridge = look.ridge * (0.4 + 0.8 * y(8));
                let shown = 1.0 - 0.42 * depth + 0.12 * ridge;
                for k in 0..3 {
                    mean[k] += colour[k].min(1.0) * shown * width;
                }
                let prev_width = strokes.last().map_or(width, |s: &Stroke| s.width);
                strokes.push(Stroke {
                    lo: at,
                    width,
                    before: prev_width,
                    colour,
                    drift,
                    index,
                    region: regions.len() as u32,
                    peak: 0.25 + 0.5 * y(9),
                    ridge,
                    depth,
                    soft: y(10) < look.soft,
                    wave: 0.5 + 1.1 * y(11),
                    id: sid,
                });
                at += width;
            }
            regions.push(Region {
                mean: mean.map(|v| v / span),
            });
            lo += span;
            r += 1;
        }
        // The first stroke's neighbour before it is the last one.
        let last_width = strokes.last().map_or(1.0, |s| s.width);
        strokes[0].before = last_width;
        // For every unit of the table, the stroke at its start.
        let mut first = Vec::with_capacity(CELLS + 1);
        let mut i = 0;
        for cell in 0..=CELLS {
            while i + 1 < strokes.len() && strokes[i + 1].lo <= cell as f64 {
                i += 1;
            }
            first.push(i as u32);
        }
        (strokes, regions, first, vivid)
    }

    /// The field at `p` (units): where its paint came from, and what that
    /// gives.
    fn field(&self, p: (f64, f64)) -> Sample {
        let mut q = p;
        for warp in &self.warps {
            match warp {
                Warp::Curl(c) => {
                    for _ in 0..c.steps {
                        let (mut vx, mut vy) = (0.0, 0.0);
                        for (i, f) in c.frames.iter().enumerate() {
                            let (x, y) = f.map(q);
                            let (_, nx, ny) = self.noise.eval(x, y);
                            let (bx, by) = f.back((ny, -nx));
                            let k = if i == 0 { 1.0 } else { 0.4 };
                            vx += bx * k;
                            vy += by * k;
                        }
                        q = (q.0 + vx * c.reach, q.1 + vy * c.reach);
                    }
                }
                Warp::Comb(c) => q = c.apply(&self.noise, q),
                Warp::Twirls(t) => q = t.apply(q),
            }
        }
        let across = q.0 * self.dir.0 + q.1 * self.dir.1;
        let along = -q.0 * self.dir.1 + q.1 * self.dir.0;
        let [a, b] = &self.meander;
        let (ax, ay) = a.map(q);
        let (bx, by) = b.map(q);
        let wander = self.noise.value(ax, ay) + 0.4 * self.noise.value(bx, by);
        let (mx, my) = self.streaky.map(q);
        Sample {
            s: self.cells * across + self.meander_amp * wander + self.shift,
            u: self.cells * along,
            m: self.noise.value(mx, my),
        }
    }

    /// The stroke whose nominal place holds `s`, and the table's offset
    /// there.
    fn stroke_at(&self, s: f64) -> (usize, f64) {
        let c = s.floor();
        let cm = (c as i64).rem_euclid(CELLS as i64);
        let base = c - cm as f64;
        let mut i = self.first[cm as usize] as usize;
        while i + 1 < self.strokes.len() && self.strokes[i + 1].lo + base <= s {
            i += 1;
        }
        (i, base)
    }

    /// The stroke after `i` (with offset `base`).
    fn next(&self, i: usize, base: f64) -> (usize, f64) {
        if i + 1 < self.strokes.len() {
            (i + 1, base)
        } else {
            (0, base + CELLS as f64)
        }
    }

    /// The stroke before `i` (with offset `base`).
    fn prev(&self, i: usize, base: f64) -> (usize, f64) {
        if i > 0 {
            (i - 1, base)
        } else {
            (self.strokes.len() - 1, base - CELLS as f64)
        }
    }

    /// Where stroke `i` starts at `u` along the flow: its start drifts
    /// into the stroke before or itself, at most halfway, so strokes swell,
    /// taper and now and then end.
    fn start(&self, i: usize, base: f64, u: f64) -> f64 {
        let st = &self.strokes[i];
        let n = self
            .noise
            .value(u * st.wave, (st.id >> 40) as f64 * 0.0173 + 0.5);
        let t = (0.5 + 1.5 * n).clamp(0.0, 1.0);
        let k = self.look.taper;
        st.lo + base + k * (t * 0.5 * (st.before + st.width) - 0.5 * st.before)
    }

    /// The colour of a pixel at `smp`, covering `fw` of the coordinate
    /// across the strokes.
    fn colour(&self, smp: Sample, fw: f64) -> Rgb {
        let fw = fw.max(1e-9);
        let (a, b) = (smp.s - 0.5 * fw, smp.s + 0.5 * fw);
        // Where the strokes are finer than the pixel by far, the pixel takes
        // the colour of its region's family as it shows.
        let far = ((fw - 0.12) / 0.25).clamp(0.0, 1.0);
        let near = if far < 1.0 {
            self.strokes_over(a, b, fw, smp)
        } else {
            [0.0; 3]
        };
        if far <= 0.0 {
            return near;
        }
        let (i, base) = self.stroke_at(a);
        let mut j = (i, base);
        let mut sum = [0.0; 3];
        let mut covered = 0.0;
        let mut region = self.strokes[i].region;
        let mut from = a;
        // The regions the pixel spans, each by its share.
        for _ in 0..1024 {
            let (k, kb) = self.next(j.0, j.1);
            let end = self.strokes[k].lo + kb;
            if self.strokes[k].region != region || end >= b {
                let to = end.min(b);
                let r = &self.regions[region as usize];
                add(&mut sum, r.mean, to - from);
                covered += to - from;
                from = to;
                region = self.strokes[k].region;
                if end >= b {
                    break;
                }
            }
            j = (k, kb);
        }
        let mean = sum.map(|v| v / covered.max(1e-12));
        let (c, _) = self.stroke_at(smp.s);
        let own = self.regions[self.strokes[c].region as usize].mean;
        let wide = palettes::mix(mean, own, 0.6);
        palettes::mix(near, wide, far)
    }

    /// The average colour of the strokes over `a` to `b`.
    fn strokes_over(&self, a: f64, b: f64, fw: f64, smp: Sample) -> Rgb {
        let (i, base) = self.stroke_at(a);
        let (mut i, mut base) = self.prev(i, base);
        let mut lo = self.start(i, base, smp.u);
        let mut sum = [0.0; 3];
        let mut covered = 0.0;
        for _ in 0..96 {
            if lo >= b {
                break;
            }
            let (j, next_base) = self.next(i, base);
            let hi = self.start(j, next_base, smp.u);
            let (c0, c1) = (a.max(lo), b.min(hi));
            if c1 > c0 {
                let c = self.paint((i, base), (j, next_base), lo, hi, (c0, c1), fw, smp);
                add(&mut sum, c, c1 - c0);
                covered += c1 - c0;
            }
            (i, base, lo) = (j, next_base, hi);
        }
        if covered <= 0.0 {
            return self.strokes[i].colour;
        }
        sum.map(|v| v / covered)
    }

    /// The paint of stroke `i` (from `lo` to `hi`, the stroke after it `j`)
    /// over `span`, for a pixel covering `fw`.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &self,
        (i, _): (usize, f64),
        (j, _): (usize, f64),
        lo: f64,
        hi: f64,
        span: (f64, f64),
        fw: f64,
        smp: Sample,
    ) -> Rgb {
        let st = &self.strokes[i];
        let look = &self.look;
        let width = (hi - lo).max(1e-12);
        let s = 0.5 * (span.0 + span.1);
        let f = ((s - lo) / width).clamp(0.0, 1.0);

        // Along its length the colour drifts towards its other colour, and
        // it grows lighter and darker.
        let n1 = self.noise.value(
            smp.u * 0.7 * st.wave,
            (st.id >> 20) as f64 * 0.000_013 + 9.5,
        );
        let n2 = self.noise.value(
            smp.u * 0.45 * st.wave + 3.3,
            (st.id >> 30) as f64 * 0.000_7 + 1.5,
        );
        let lean = (0.5 + 1.6 * n2).clamp(0.0, 1.0) * 0.75 * look.drift;
        let base = palettes::mix(st.colour, st.drift, lean);
        let mut light = 1.0 + 0.5 * look.drift * n1;

        // Across it: darker towards an edge it meets, a lighter ridge off
        // the middle, wet and rounded. An edge it melts at shades less.
        let soft_lo = st.soft;
        let soft_hi = self.strokes[j].soft;
        let middle = 1.0 - (2.0 * f - 1.0).abs();
        let g = (middle / 0.8).min(1.0);
        let g = g * (2.0 - g);
        let soft = if f < 0.5 { soft_lo } else { soft_hi };
        let depth = if soft { 0.22 * st.depth } else { st.depth };
        let x = (f - st.peak) / 0.24;
        let bump = (1.0 - x * x).max(0.0);
        let shape = 1.0 - depth * (1.0 - g) + st.ridge * bump * bump;
        // A stroke much finer than the pixel shows its average.
        let whole = (width / fw).min(1.0);
        let mean = 1.0 - 0.42 * st.depth + 0.12 * st.ridge;
        light *= mean + (shape - mean) * whole;
        let mut colour = base;
        // Melting into the neighbour.
        if soft && middle < 0.5 {
            let other = if f < 0.5 {
                self.strokes[self.prev(i, 0.0).0].colour
            } else {
                self.strokes[j].colour
            };
            colour = palettes::mix(colour, other, 0.5 * (1.0 - middle / 0.5));
        }

        // The streaks, along the flow: smooth ones of three sizes, the
        // finest let go where they would be finer than a pixel.
        let detail = self.detail;
        let strength = (0.75 + 0.6 * smp.m) * detail;
        let mut streak = 0.0;
        if detail > 0.0 {
            // Sizes per unit of the picture across the flow.
            let fine = (0.8 + 0.2 * detail) / self.cells;
            for (o, &(k, amp)) in [(90.0, 0.1), (220.0, 0.09), (520.0, 0.07)]
                .iter()
                .enumerate()
            {
                let k = k * fine;
                let fade = (1.6 - 2.4 * fw * k).clamp(0.0, 1.0);
                if fade <= 0.0 {
                    continue;
                }
                let n = self
                    .noise
                    .value(s * k, smp.u * 0.6 + 37.0 * o as f64 + 11.0);
                streak += amp * fade * n * 2.0;
            }
            streak *= look.streak * strength;
            // Lines: hair-thin marks of a bristle, lighter or darker, that
            // come and go along the stroke.
            for (o, &k) in [300.0, 700.0, 1600.0].iter().enumerate() {
                let k = k * fine;
                streak += self.lines(st.id ^ o as u64, s, fw, k, smp.u) * look.lines * strength;
            }
        }
        let shade = (light * (1.0 + streak)).max(0.0);
        let mut c = colour.map(|v| v * shade);
        // A highlight goes towards white a little, not past the colour.
        let over = c.iter().copied().fold(0.0, f64::max) - 1.0;
        if over > 0.0 {
            let t = (over * 0.5).min(0.3);
            c = c.map(|v| v.min(1.0) + (1.0 - v.min(1.0)) * t);
        }
        if st.index == usize::MAX {
            return c;
        }
        // Now and then a thread of another colour.
        let (t, cover) = self.thread(st, s, fw, smp.u);
        if cover > 0.0 {
            let tc = t.map(|v| v * light.min(1.0) * (1.0 + 0.5 * streak));
            c = palettes::mix(c, tc, cover * look.threads.min(1.0));
        }
        c
    }

    /// Bristle lines at `k` per unit of the coordinate across the strokes, for a pixel at `s`
    /// covering `fw`: how much lighter or darker.
    fn lines(&self, id: u64, s: f64, fw: f64, k: f64, u: f64) -> f64 {
        let cycles = fw * k;
        let fade = (2.0 - 1.6 * cycles).clamp(0.0, 1.0);
        if fade <= 0.0 {
            return 0.0;
        }
        let (a, b) = ((s - 0.5 * fw) * k, (s + 0.5 * fw) * k);
        let mut sum = 0.0;
        let first = a.floor();
        let mut cell = first;
        while cell <= b.floor() && cell < first + 4.0 {
            let lid = place(id, cell as i64, 7);
            let x = |n: u64| unit(lid, n);
            if x(1) < 0.7 {
                let centre = cell + 0.15 + 0.7 * x(2);
                let half = 0.05 + 0.16 * x(3);
                let way = if x(4) < 0.55 { -1.0 } else { 1.0 };
                let along = self.noise.value(u * (0.5 + 0.8 * x(5)), cell * 0.731 + 5.5);
                let seen = (0.3 + 2.2 * along).clamp(0.0, 1.0);
                if seen > 0.0 {
                    let cover = overlap(a, b, centre - half, centre + half) / (b - a).max(1e-12);
                    sum += way * (0.12 + 0.22 * x(6)) * seen * cover;
                }
            }
            cell += 1.0;
        }
        sum * fade
    }

    /// A thread of another colour through `stroke` at `s`: its colour and how
    /// much of the pixel it covers.
    fn thread(&self, stroke: &Stroke, s: f64, fw: f64, u: f64) -> (Rgb, f64) {
        let k = 9.0;
        let (a, b) = ((s - 0.5 * fw) * k, (s + 0.5 * fw) * k);
        if b - a > 1.0 {
            return ([0.0; 3], 0.0);
        }
        let cell = (s * k).floor() as i64;
        let tid = place(stroke.id ^ 0x7e4d, cell, 3);
        let x = |n: u64| unit(tid, n);
        if x(1) >= 0.12 * self.look.threads {
            return ([0.0; 3], 0.0);
        }
        let n = self.threads.len();
        let mut at = (x(2) * n as f64) as usize % n;
        if at == stroke.index {
            at = (at + 1) % n;
        }
        let colour = self.threads[at];
        let centre = cell as f64 + 0.2 + 0.6 * x(3);
        let half = 0.012 + 0.035 * x(4);
        let along = self
            .noise
            .value(u * (0.4 + 0.6 * x(5)), cell as f64 * 0.517 + 71.5);
        let seen = (2.5 * along + 0.1).clamp(0.0, 1.0);
        let cover = overlap(a, b, centre - half, centre + half) / (b - a).max(1e-12);
        (colour, cover * seen)
    }

    /// How many spiral eyes have their centre in the picture.
    fn eyes(&self) -> usize {
        let mut count = 0;
        for warp in &self.warps {
            let Warp::Twirls(t) = warp else { continue };
            let step = 0.5 / t.frame.scale;
            let nx = (self.width / step).ceil().max(1.0) as i64;
            let ny = (self.height / step).ceil().max(1.0) as i64;
            let mut seen = HashSet::new();
            for i in 0..=nx {
                for j in 0..=ny {
                    let q = (
                        (i as f64 * step).min(self.width),
                        (j as f64 * step).min(self.height),
                    );
                    let (gx, gy) = t.frame.map(q);
                    let (k, l) = (gx.floor() as i64, gy.floor() as i64);
                    for dk in -1..=1 {
                        for dl in -1..=1 {
                            seen.insert((k + dk, l + dl));
                        }
                    }
                }
            }
            for (k, l) in seen {
                if let Some(v) = t.vortex(k, l) {
                    let (x, y) = v.centre;
                    if v.turn.abs() >= PI
                        && (0.0..self.width).contains(&x)
                        && (0.0..self.height).contains(&y)
                    {
                        count += 1;
                    }
                }
            }
        }
        count
    }
}

/// The length `[a, b]` and `[c, d]` share.
fn overlap(a: f64, b: f64, c: f64, d: f64) -> f64 {
    (b.min(d) - a.max(c)).max(0.0)
}

fn add(sum: &mut Rgb, c: Rgb, w: f64) {
    for k in 0..3 {
        sum[k] += c[k] * w;
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Rows drawn at a time by one thread.
const BAND: usize = 16;

/// The picture's size.
#[derive(Clone, Copy)]
struct Frame {
    w: usize,
    h: usize,
    /// Pixels per unit.
    k: f64,
}

impl Scene {
    /// Draw rows `row0..row0 + rows` into `out` (3 bytes a pixel).
    fn rows(&self, fr: Frame, row0: usize, out: &mut [u8], field: &mut Vec<Sample>) {
        let rows = out.len() / (fr.w * 3);
        let (w, k) = (fr.w, fr.k);
        // The field at every pixel of the rows and one around them, for the
        // differences to the neighbours.
        let fw_ = w + 2;
        field.clear();
        for r in 0..rows + 2 {
            let y = (row0 as f64 + r as f64 - 0.5) / k;
            for x in 0..fw_ {
                field.push(self.field(((x as f64 - 0.5) / k, y)));
            }
        }
        for r in 0..rows {
            for x in 0..w {
                let at = (r + 1) * fw_ + x + 1;
                let c = field[at];
                let (l, rt) = (field[at - 1].s, field[at + 1].s);
                let (up, dn) = (field[at - fw_].s, field[at + fw_].s);
                // The footprint: how far the band coordinate runs across
                // the pixel, either way, folds included.
                let fx = 0.5 * ((rt - c.s).abs() + (c.s - l).abs());
                let fy = 0.5 * ((dn - c.s).abs() + (c.s - up).abs());
                let colour = self.colour(c, fx + fy);
                let (x_, y_) = (x, row0 + r);
                let chance = place(0x5e1f, x_ as i64, y_ as i64);
                let px = &mut out[(r * w + x) * 3..(r * w + x) * 3 + 3];
                for (ch, (byte, v)) in px.iter_mut().zip(colour).enumerate() {
                    let nudge = unit(chance, ch as u64) - 0.5;
                    *byte = (v * 255.0 + nudge).round_ties_even().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    /// Draw all rows on all cores.
    fn draw(&self, fr: Frame, cancel: Cancel<'_>) -> Result<Vec<u8>, Cancelled> {
        let mut out = vec![0u8; fr.w * fr.h * 3];
        let stop = AtomicBool::new(false);
        let bands = Mutex::new(out.chunks_mut(fr.w * BAND * 3).enumerate());
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut field = Vec::new();
                    loop {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let Some((b, chunk)) =
                            bands.lock().unwrap_or_else(PoisonError::into_inner).next()
                        else {
                            return;
                        };
                        if cancel.check().is_err() {
                            stop.store(true, Ordering::Relaxed);
                            return;
                        }
                        self.rows(fr, b * BAND, chunk, &mut field);
                    }
                });
            }
        });
        if stop.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        cancel.check()?;
        Ok(out)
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
/// The paint is that of the full size, drawn smaller; the grain is made at
/// the small size. For previews.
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
    cancel.check()?;
    let (scene, palette) = Scene::new(p, cancel)?;
    let summary = Summary {
        palette,
        shared: p.shared,
        style: p.style,
        eyes: scene.eyes(),
    };
    cancel.check()?;
    let (w, h) = (out_w as usize, out_h as usize);
    let colour = scene.draw(
        Frame {
            w,
            h,
            k: f64::from(out_h) / scene.height,
        },
        cancel,
    )?;
    drop(scene);
    let img = pil::from_bytes("RGB", out_w, out_h, &colour);
    drop(colour);
    cancel.check()?;
    let noise = pil::convert(&pil::noise(out_w, out_h, 14.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((img, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(seed: i64, style: Style) -> Params {
        Params {
            width: 192,
            height: 54,
            seed,
            style,
            grain: Grain::Flat,
            ..Params::default()
        }
    }

    #[test]
    fn the_seed_palette_is_the_one_rendered() {
        for seed in [1, 2, 3, 40] {
            let (_, summary) = render(&small(seed, Style::Paint), &Cancel::NEVER).unwrap();
            assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let shared = Params {
            shared: palettes::shared("viridis"),
            ..small(3, Style::Paint)
        };
        let (a, sa) = render(&small(3, Style::Paint), &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!((sa.palette, sa.eyes), (sb.palette, sb.eyes));
        assert!(sb.to_string().starts_with("viridis, "));
    }

    #[test]
    fn names_round_trip() {
        for &p in Palette::ALL {
            assert_eq!(Palette::from_name(p.name()), Some(p));
        }
        for &s in Style::ALL {
            assert_eq!(Style::from_name(s.name()), Some(s));
        }
        assert_eq!(Palette::from_name("lagoon"), None);
        assert_eq!(Style::from_name("worms"), None);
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
    fn a_draft_has_the_asked_width_and_the_same_eyes() {
        for &style in Style::ALL {
            let p = Params {
                width: 960,
                height: 270,
                ..small(7, style)
            };
            let (img, draft) = render_draft(&p, 240, &Cancel::NEVER).unwrap();
            assert_eq!(pil::size(&img), (240, 67));
            let (_, full) = render(&p, &Cancel::NEVER).unwrap();
            assert_eq!(draft, full);
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_picture() {
        for &style in Style::ALL {
            let (a, _) = render(&small(5, style), &Cancel::NEVER).unwrap();
            let (b, _) = render(&small(5, style), &Cancel::NEVER).unwrap();
            assert_eq!(pil::bytes(&a), pil::bytes(&b));
            let (c, _) = render(&small(6, style), &Cancel::NEVER).unwrap();
            assert_ne!(pil::bytes(&a), pil::bytes(&c));
        }
    }

    #[test]
    fn a_summary_names_its_eyes() {
        let mut summary = Summary {
            palette: Palette::Ember,
            shared: None,
            style: Style::Storm,
            eyes: 7,
        };
        assert_eq!(summary.to_string(), "ember, storm, 7 eyes");
        summary.eyes = 1;
        assert_eq!(summary.to_string(), "ember, storm, 1 eye");
    }

    /// The noise's slope is the slope of its values.
    #[test]
    fn the_noise_slope_is_right() {
        let noise = Noise::new(99);
        let e = 1e-6;
        for i in 0..200 {
            let (x, y) = (f64::from(i) * 0.173 - 7.0, f64::from(i) * 0.311 + 3.0);
            let (n, nx, ny) = noise.eval(x, y);
            assert!((n - noise.value(x, y)).abs() < 1e-12);
            let dx = (noise.value(x + e, y) - noise.value(x - e, y)) / (2.0 * e);
            let dy = (noise.value(x, y + e) - noise.value(x, y - e)) / (2.0 * e);
            assert!((dx - nx).abs() < 1e-5 && (dy - ny).abs() < 1e-5, "{i}");
        }
    }

    /// Strokes follow each other without gaps, every region holds as many
    /// as its style asks, and however their widths drift along the flow,
    /// two strokes never cross.
    #[test]
    fn strokes_follow_each_other() {
        for &style in Style::ALL {
            for palette in Palette::ALL {
                let p = Params {
                    palette: Some(*palette),
                    ..small(8, style)
                };
                let (scene, _) = Scene::new(&p, Cancel::NEVER).unwrap();
                let strokes = &scene.strokes;
                let (least, most) = style.look().strokes;
                let mut count = 1;
                for w in strokes.windows(2) {
                    assert!((w[0].lo + w[0].width - w[1].lo).abs() < 1e-9);
                    assert!(w[1].width > 0.0);
                    if w[1].region == w[0].region {
                        count += 1;
                    } else {
                        assert_eq!(w[1].region, w[0].region + 1);
                        if w[1].lo < CELLS as f64 - 2.0 {
                            assert!((least..=most).contains(&count), "{style:?}: {count}");
                        }
                        count = 1;
                    }
                }
                for k in 0..2000 {
                    let u = f64::from(k) * 0.37 - 300.0;
                    let i = (k as usize * 37) % (strokes.len() - 1);
                    assert!(scene.start(i, 0.0, u) <= scene.start(i + 1, 0.0, u) + 1e-12);
                }
                let (i, base) = scene.stroke_at(1234.567);
                assert!(strokes[i].lo + base <= 1234.567);
                let (j, nb) = scene.next(i, base);
                assert!(strokes[j].lo + nb > 1234.567);
            }
        }
    }
}
