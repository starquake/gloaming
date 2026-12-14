//! Topo: a map of an invented landscape in glowing contour lines.
//!
//! The seed makes a height for every point: a mountain range, a scatter of
//! islands or highlands all over. The picture is the map of it: a line
//! along every level, a brighter one at every fifth, coloured by how high
//! it lies, over a faint relief. Water is flat and dark with a bright
//! shore. On top comes what a map sheet has: a grid, the summits with
//! their heights, and a scale bar.
//!
//! As in [`crate::flow`], everything is drawn by hand and the arithmetic
//! keeps to what IEEE 754 defines exactly, so the same seed gives the same
//! map on every platform.

use crate::flow::{Light, pal, sin_cos};
use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, smoothstep};
use crate::pyrandom::Random;
use crate::{Cancel, RenderError};
use std::f64::consts::TAU;

/// The colour schemes, in the order the seed picks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Blue lowlands through cyan, mint, violet and pink to yellow summits.
    Neon,
    /// Dark red through orange and gold to cream.
    Ember,
    /// Navy through blue and cyan to white, like ice.
    Glacier,
    /// Teal through green and lime to pale yellow.
    Forest,
    /// Indigo through violet and magenta to pink.
    Orchid,
    /// Blue through pale blue to white on deep blue, like a blueprint.
    Blueprint,
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Neon,
        Palette::Ember,
        Palette::Glacier,
        Palette::Forest,
        Palette::Orchid,
        Palette::Blueprint,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Neon => "neon",
            Palette::Ember => "ember",
            Palette::Glacier => "glacier",
            Palette::Forest => "forest",
            Palette::Orchid => "orchid",
            Palette::Blueprint => "blueprint",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    /// The colours from the shore up to the highest summit.
    pub fn stops(self) -> &'static [&'static str] {
        match self {
            Palette::Neon => &[
                "#3c5aff", "#00beff", "#3cffc8", "#c86eff", "#ff3caa", "#ff823c", "#ffe678",
            ],
            Palette::Ember => &[
                "#a0281e", "#d8401c", "#ff6a1e", "#ff9a2e", "#ffc24a", "#ffe08a", "#fff4d0",
            ],
            Palette::Glacier => &[
                "#2a48d8", "#1e78ff", "#1fb0ff", "#4fe0ff", "#a0f0ff", "#dcfaff", "#ffffff",
            ],
            Palette::Forest => &[
                "#128a8a", "#10b090", "#1cd47c", "#58ee5c", "#a8fa58", "#dcff7a", "#fbffc0",
            ],
            Palette::Orchid => &[
                "#4428d8", "#7030f0", "#a838ff", "#e03cf0", "#ff4cc0", "#ff84c8", "#ffd0ec",
            ],
            Palette::Blueprint => &[
                "#3a6cff", "#4a84ff", "#64a0ff", "#86bcff", "#aed4ff", "#d6eaff", "#ffffff",
            ],
        }
    }

    /// The paper, the water and the shore line.
    fn ground(self) -> [&'static str; 3] {
        match self {
            Palette::Neon => ["#070814", "#060e28", "#46a0ff"],
            Palette::Ember => ["#0b0604", "#160806", "#ff7a3c"],
            Palette::Glacier => ["#040714", "#051030", "#58b4ff"],
            Palette::Forest => ["#040b0a", "#04161c", "#30c8c0"],
            Palette::Orchid => ["#0a0416", "#12082c", "#9a64ff"],
            Palette::Blueprint => ["#04102e", "#051a48", "#7ab0ff"],
        }
    }
}

/// What kind of land the map shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Terrain {
    /// A mountain range winding across the sheet, with a lower one beside it.
    #[default]
    Range,
    /// Islands in open water.
    Islands,
    /// High ground all over, cut by valleys, with a lake here and there.
    Highlands,
}

impl Terrain {
    /// Every terrain, the usual one first.
    pub const ALL: &[Terrain] = &[Terrain::Range, Terrain::Islands, Terrain::Highlands];

    /// The name `--terrain` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Terrain::Range => "range",
            Terrain::Islands => "islands",
            Terrain::Highlands => "highlands",
        }
    }

    /// The terrain called `name` (see [`Terrain::name`]).
    pub fn from_name(name: &str) -> Option<Terrain> {
        Self::ALL.iter().copied().find(|t| t.name() == name)
    }
}

/// The range of [`Params::lines`].
pub const LINES: (f64, f64) = (0.5, 2.0);
/// The range of [`Params::relief`].
pub const RELIEF: (f64, f64) = (0.4, 2.0);
/// The range of [`Params::glow`].
pub const GLOW: (f64, f64) = (0.0, 1.5);

/// What to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the picture scale with it.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same map.
    pub seed: i64,
    /// `None`: the seed picks.
    pub palette: Option<Palette>,
    /// A shared palette, used instead of `palette` when set. The seed
    /// still makes its own pick first, so nothing else changes.
    pub shared: Option<&'static Shared>,
    /// The kind of land.
    pub terrain: Terrain,
    /// How many contour lines, as a share of the usual number ([`LINES`]).
    pub lines: f64,
    /// How rough the land is: low gives broad smooth hills, high a maze of
    /// ridges ([`RELIEF`]).
    pub relief: f64,
    /// Strength of the glow around the lines ([`GLOW`]).
    pub glow: f64,
    /// Whether the map has its sheet: the grid, the summits with their
    /// heights and the scale bar.
    pub sheet: bool,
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
            terrain: Terrain::Range,
            lines: 1.0,
            relief: 1.0,
            glow: 1.0,
            sheet: true,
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
    /// How many summits are marked (also counted without the sheet).
    pub peaks: usize,
    /// The height of the highest point, in metres.
    pub summit: u32,
}

impl std::fmt::Display for Summary {
    /// `neon, 9 peaks, highest 4334 m`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, {} peaks, highest {} m",
            self.shared.map_or(self.palette.name(), |s| s.name),
            self.peaks,
            self.summit
        )
    }
}

/// The paper, the water and the shore line for a shared palette: night
/// tinted with it, deeper water, and the low end of the palette lit up.
fn shared_ground(shared: &Shared) -> [Rgb; 3] {
    let shore = palettes::with_value(shared.ascent(0.6)[0], 1.0);
    [
        shared.night(0.06),
        shared.night(0.16),
        palettes::scale(shore, 0.9),
    ]
}

/// The palette a seed picks when none is set: the first choice the picture
/// makes.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

// ---------------------------------------------------------------------------
// The land
// ---------------------------------------------------------------------------

/// Heights below this share of the highest are under water.
const WATER: f64 = 0.085;
/// The highest point's share of the scale; a little room is left above it.
const TOP: f64 = 0.985;

/// The invented land: a height for every point, in map units (the sheet is
/// 2 units high, whatever its size in pixels).
struct Land {
    perm: Vec<usize>,
    grad: Vec<(f64, f64)>,
    terrain: Terrain,
    /// How fine the ridges are.
    rough: f64,
    /// Phases of the waves the ranges wind along.
    phase: [f64; 5],
    /// Where in the noise this land lies.
    origin: (f64, f64),
}

impl Land {
    fn new(rng: &mut Random, terrain: Terrain, relief: f64) -> Land {
        let mut perm: Vec<usize> = (0..256).collect();
        rng.shuffle(&mut perm);
        perm.extend_from_within(..);
        let grad = (0..256)
            .map(|_| {
                let (s, c) = sin_cos(rng.uniform(0.0, TAU));
                (c, s)
            })
            .collect();
        let phase = std::array::from_fn(|_| rng.uniform(0.0, TAU));
        let origin = (rng.uniform(0.0, 200.0), rng.uniform(0.0, 200.0));
        Land {
            perm,
            grad,
            terrain,
            rough: 0.45 + 0.55 * relief,
            phase,
            origin,
        }
    }

    /// Gradient noise, roughly -1 to 1.
    fn noise(&self, x: f64, y: f64) -> f64 {
        let (xf, yf) = (x.floor(), y.floor());
        let (fx, fy) = (x - xf, y - yf);
        let u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
        let v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
        let xi = (xf as i64).rem_euclid(256) as usize;
        let yi = (yf as i64).rem_euclid(256) as usize;
        let p = &self.perm;
        let g = |i: usize, j: usize| self.grad[p[p[xi + i] + yi + j] & 255];
        let (g00, g10, g01, g11) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
        let a = g00.0 * fx + g00.1 * fy;
        let b = g10.0 * (fx - 1.0) + g10.1 * fy;
        let c = g01.0 * fx + g01.1 * (fy - 1.0);
        let d = g11.0 * (fx - 1.0) + g11.1 * (fy - 1.0);
        let top = a + (b - a) * u;
        let bottom = c + (d - c) * u;
        (top + (bottom - top) * v) * 1.5
    }

    /// The height at (px, py), before it is brought to the scale.
    fn height(&self, px: f64, py: f64) -> f64 {
        let (ox, oy) = self.origin;
        // The ground is pushed about a little, so nothing runs straight.
        let wx = self.noise(px * 0.7 + ox + 3.1, py * 0.7 + oy + 8.2);
        let wy = self.noise(px * 0.7 + ox + 12.5, py * 0.7 + oy + 1.9);
        let (x, y) = (px + wx * 0.35, py + wy * 0.35);
        let wave = |k: f64, n: usize| sin_cos(px * k + self.phase[n]).0;
        let big = self.noise(px * 0.9 + ox + 40.0, py * 0.9 + oy + 40.0) * 0.5 + 0.5;
        // Where the high ground is, 0-1.
        let high = match self.terrain {
            Terrain::Range => {
                let spine = 1.0 + 0.42 * wave(0.85, 0) + 0.22 * wave(1.9, 1);
                let main = bell((y - spine) * (y - spine) / 0.62);
                // The side range lies on one side of the main one or on the
                // other, and sinks away where it changes sides: jumping
                // across would cut the land along a straight line.
                let sway = wave(0.6, 2);
                let spine2 = 1.0 - 0.75 * sway.signum() * (0.72 + 0.2 * sway);
                let lift = 0.5 + 0.5 * wave(1.3, 3);
                let near = (sway.abs() / 0.3).min(1.0);
                let there = near * near * (3.0 - 2.0 * near);
                let side = 0.55 * bell((y - spine2) * (y - spine2) / 0.14) * lift * lift * there;
                main.max(side)
            }
            Terrain::Islands => {
                let m = self.noise(x * 0.62 + ox + 71.0, y * 0.62 + oy + 23.0) * 0.5
                    + self.noise(x * 1.5 + ox + 5.0, y * 1.5 + oy + 61.0) * 0.22
                    + 0.5;
                smoothstep(0.5, 0.86, m)
            }
            Terrain::Highlands => {
                let m = self.noise(x * 0.5 + ox + 71.0, y * 0.5 + oy + 23.0) * 0.5 + 0.5;
                0.45 + 0.55 * smoothstep(0.2, 0.8, m)
            }
        };
        // Sharp ridges, and soft ground between them.
        let (mut ridges, mut soft, mut total) = (0.0, 0.0, 0.0);
        let (mut a, mut f) = (0.5, 1.1 * self.rough);
        for o in 0..5 {
            let o = f64::from(o);
            let n = self.noise(x * f + ox + o * 17.3, y * f + oy + o * 9.1);
            let r = 1.0 - n.abs();
            ridges += a * r * r;
            soft += a * (n * 0.5 + 0.5);
            total += a;
            a *= 0.42;
            f *= 2.07;
        }
        let (ridges, soft) = (ridges / total, soft / total);
        (0.10 + 0.90 * high) * (0.72 * ridges + 0.28 * soft) * (0.6 + 0.6 * big) + 0.05 * soft
    }
}

/// A hill over 0: 1 there, falling off smoothly to nothing far out.
fn bell(d2: f64) -> f64 {
    let k = 1.0 + d2 / 2.0;
    1.0 / (k * k)
}

/// A summit to mark: where it is, in the picture's own pixels, and its
/// height in metres.
struct Peak {
    x: f64,
    y: f64,
    metres: u32,
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// The strokes of the digits 0-9, on a grid 2 wide and 4 high: which of the
/// seven segments (top, upper right, lower right, bottom, lower left,
/// upper left, middle) each has.
const DIGITS: [[bool; 7]; 10] = [
    [true, true, true, true, true, true, false],
    [false, true, true, false, false, false, false],
    [true, true, false, true, true, false, true],
    [true, true, true, true, false, false, true],
    [false, true, true, false, false, true, true],
    [true, false, true, true, false, true, true],
    [true, false, true, true, true, true, true],
    [true, true, true, false, false, false, false],
    [true, true, true, true, true, true, true],
    [true, true, true, true, false, true, true],
];

/// The ends of the seven segments on that grid.
const SEGMENTS: [[(f64, f64); 2]; 7] = [
    [(0.0, 0.0), (2.0, 0.0)],
    [(2.0, 0.0), (2.0, 2.0)],
    [(2.0, 2.0), (2.0, 4.0)],
    [(0.0, 4.0), (2.0, 4.0)],
    [(0.0, 2.0), (0.0, 4.0)],
    [(0.0, 0.0), (0.0, 2.0)],
    [(0.0, 2.0), (2.0, 2.0)],
];

/// Lines of light for the sheet, in the picture's pixels.
struct Pen<'a> {
    light: &'a mut Light,
}

impl Pen<'_> {
    fn line(&mut self, a: (f64, f64), b: (f64, f64), width: f64, alpha: f64, col: Rgb) {
        self.light.segment(a, b, width, (alpha, alpha), col);
    }

    /// A number, its top left at (x, y), with digits `size` high; the width
    /// it took.
    fn number(&mut self, n: u32, (x, y): (f64, f64), size: f64, width: f64, col: Rgb) -> f64 {
        let u = size / 4.0;
        let text = n.to_string();
        let mut at = x;
        for (i, ch) in text.chars().enumerate() {
            // A little room before each group of three, as in "4 334".
            if i > 0 && (text.len() - i).is_multiple_of(3) {
                at += 0.7 * u;
            }
            let digit = ch.to_digit(10).unwrap_or(0) as usize;
            // A one is a single stroke: it takes less room.
            let (shift, advance) = if digit == 1 { (-1.3, 2.0) } else { (0.0, 3.3) };
            let left = at + shift * u;
            for (on, [a, b]) in DIGITS[digit].iter().zip(SEGMENTS) {
                if *on {
                    // Each stroke a touch longer, so the corners close.
                    let (ex, ey) = if (a.1 - b.1).abs() < 0.5 {
                        (0.12, 0.0)
                    } else {
                        (0.0, 0.12)
                    };
                    self.line(
                        (left + (a.0 - ex) * u, y + (a.1 - ey) * u),
                        (left + (b.0 + ex) * u, y + (b.1 + ey) * u),
                        width,
                        1.0,
                        col,
                    );
                }
            }
            at += advance * u;
        }
        at - x
    }

    /// A filled triangle pointing up, its middle at (x, y).
    fn summit(&mut self, (x, y): (f64, f64), r: f64, col: Rgb) {
        let (top, bottom) = (y - r, y + 0.7 * r);
        let mut row = top.floor();
        while row < bottom {
            let t = ((row + 0.5 - top) / (bottom - top)).clamp(0.0, 1.0);
            let half = 0.9 * r * t;
            if half > 0.0 {
                self.line((x - half, row + 0.5), (x + half, row + 0.5), 1.0, 1.0, col);
            }
            row += 1.0;
        }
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
/// The land is the one of the full size, with the same heights and
/// summits, drawn smaller; the glow and the grain are made at the small
/// size. For previews.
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
#[allow(clippy::too_many_lines)]
fn render_at(
    p: &Params,
    out_w: u32,
    out_h: u32,
    cancel: Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    let (wf, hf) = (f64::from(p.width), f64::from(p.height));
    let (w, h) = (out_w as usize, out_h as usize);
    // Map units per pixel of the picture drawn: the sheet is 2 units high.
    let (ux, uy) = (2.0 * wf / hf / f64::from(out_w), 2.0 / f64::from(out_h));
    // Pixels of the picture drawn per pixel of a 1080 high one.
    let so = f64::from(out_h) / 1080.0;
    let lines = p.lines.clamp(LINES.0, LINES.1);
    let relief = p.relief.clamp(RELIEF.0, RELIEF.1);
    let glow = p.glow.clamp(GLOW.0, GLOW.1);

    let mut rng = Random::new(i128::from(p.seed));
    let r_palette = *rng.choice(Palette::ALL);
    let palette = p.palette.unwrap_or(r_palette);
    let (stops, ordered, [paper, water, shore]): (Vec<Rgb>, bool, [Rgb; 3]) = match p.shared {
        // Low to high: the palette up to its lightest colour, then paler.
        Some(shared) => (shared.ascent(0.6), shared.ordered, shared_ground(shared)),
        None => (
            palette.stops().iter().map(|c| hexc(c)).collect(),
            true,
            palette.ground().map(hexc),
        ),
    };
    let land = Land::new(&mut rng, p.terrain, relief);
    let max_metres = rng.uniform(2400.0, 4800.0);

    // --- The lowest and highest points and the summits, from a coarse look
    // at the land that is the same for every size of the picture -----------
    let aspect = wf / hf;
    let rows = 135usize;
    let cols = ((rows as f64) * aspect).round().max(2.0) as usize;
    let cell = 2.0 / rows as f64;
    let mut coarse = Vec::with_capacity(cols * rows);
    for j in 0..rows {
        for i in 0..cols {
            coarse.push(land.height((i as f64 + 0.5) * cell, (j as f64 + 0.5) * cell));
        }
    }
    let lo = coarse.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = coarse.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (hi - lo).max(1e-9);
    let level = |v: f64| (v - lo) / span * TOP;
    cancel.check()?;

    let mut found: Vec<(f64, usize, usize)> = Vec::new();
    for j in 3..rows.saturating_sub(3) {
        for i in 3..cols.saturating_sub(3) {
            let v = coarse[j * cols + i];
            if level(v) < 0.5 {
                continue;
            }
            let highest =
                (j - 2..=j + 2).all(|jj| (i - 2..=i + 2).all(|ii| coarse[jj * cols + ii] <= v));
            if highest {
                found.push((v, i, j));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    // In 1080-high pixels, as the sketch of the sheet is.
    let sheet_w = 1080.0 * aspect;
    let most = (2.6 * aspect).round().max(1.0) as usize;
    let mut peaks: Vec<Peak> = Vec::new();
    for (v, i, j) in found {
        let (x, y) = ((i as f64 + 0.5) * 8.0, (j as f64 + 0.5) * 8.0);
        // Not at the edges, and not on the seam between two screens.
        let seam = aspect >= 3.0 && (x - sheet_w / 2.0).abs() < 190.0;
        if seam || x < 120.0 || x > sheet_w - 300.0 || !(80.0..=1000.0).contains(&y) {
            continue;
        }
        let apart = peaks.iter().all(|q| {
            let (dx, dy) = (x - q.x, y - q.y);
            dx * dx + dy * dy > 330.0 * 330.0
        });
        if apart {
            peaks.push(Peak {
                x,
                y,
                metres: (level(v) * max_metres).round_ties_even() as u32,
            });
        }
        if peaks.len() >= most {
            break;
        }
    }
    let summit = (TOP * max_metres).round_ties_even() as u32;

    // --- The height of every pixel ------------------------------------------
    let mut height = vec![0f32; w * h];
    for y in 0..h {
        if y % 32 == 0 {
            cancel.check()?;
        }
        let py = (y as f64 + 0.5) * uy;
        for x in 0..w {
            height[y * w + x] = level(land.height((x as f64 + 0.5) * ux, py)) as f32;
        }
    }

    // --- The map: relief, water and contour lines ---------------------------
    // 44 levels at the usual number, every fifth an index contour.
    let levels = (44.0 * lines / 5.0).round().max(1.0) * 5.0;
    let thin_w = 1.0 * so;
    let index_w = 2.1 * so;
    let shore_w = 2.0 * so;
    // A line `width` wide, `d` pixels from its middle: how much of the
    // pixel it covers.
    let cover = |width: f64, d: f64| {
        if width >= 1.0 {
            (width / 2.0 + 0.5 - d).clamp(0.0, 1.0)
        } else {
            width * (1.0 - d).max(0.0)
        }
    };
    let mut base = Vec::with_capacity(w * h * 3);
    let mut glowing = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        if y % 64 == 0 {
            cancel.check()?;
        }
        let (ya, yb) = (y.saturating_sub(1), (y + 1).min(h - 1));
        for x in 0..w {
            let (xa, xb) = (x.saturating_sub(1), (x + 1).min(w - 1));
            let n = f64::from(height[y * w + x]);
            // The slope, in levels of the scale per pixel.
            let gx = f64::from(height[y * w + xb] - height[y * w + xa]) / (xb - xa).max(1) as f64;
            let gy = f64::from(height[yb * w + x] - height[ya * w + x]) / (yb - ya).max(1) as f64;
            let slope = (gx * gx + gy * gy).sqrt();
            let t = ((n - WATER) / (TOP - WATER)).clamp(0.0, 1.0);
            let col = if ordered {
                pal(&stops, t)
            } else {
                palettes::along(&stops, t, false)
            };

            let (mut thin, mut index) = (0.0, 0.0);
            if n > WATER && slope > 1e-9 {
                let per_px = slope * levels;
                let v = n * levels;
                let d = (v - v.round_ties_even()).abs() / per_px;
                // Lines closer together than they are wide would run into
                // one another: there only the index contours stay.
                let room = 1.0 / (per_px * thin_w.max(0.35));
                thin = cover(thin_w, d) * ((room - 1.6) / 2.0).clamp(0.0, 1.0);
                let v5 = v / 5.0;
                let d5 = (v5 - v5.round_ties_even()).abs() / (per_px / 5.0);
                index = cover(index_w, d5);
            }
            let edge = if slope > 1e-9 {
                cover(shore_w, (n - WATER).abs() / slope)
            } else {
                0.0
            };

            // Light from the north-west on the slopes, faintly.
            let lit = (0.5 - (gx + gy) * f64::from(out_h) * 0.075).clamp(0.0, 1.0);
            let ground: Rgb = if n > WATER {
                std::array::from_fn(|c| paper[c] + col[c] * 0.08 * (0.24 + 1.5 * lit))
            } else {
                water
            };
            for c in 0..3 {
                let line = (col[c] * thin * 0.5)
                    .max(col[c] * index)
                    .max(shore[c] * edge);
                base.push((255.0 * ground[c].min(1.0)).round_ties_even() as u8);
                glowing.push((255.0 * line.min(1.0)).round_ties_even() as u8);
            }
        }
    }
    drop(height);
    cancel.check()?;

    let lines_img = pil::from_bytes("RGB", out_w, out_h, &glowing);
    drop(glowing);
    let img = pil::screen(&pil::from_bytes("RGB", out_w, out_h, &base), &lines_img);
    drop(base);
    let (quarter_w, quarter_h) = ((out_w / 4).max(1), (out_h / 4).max(1));
    let halo = |src: &Image, radius: f64, strength: f64| {
        let small = pil::resize(src, quarter_w, quarter_h, Resample::Bilinear);
        let wide = pil::resize(
            &pil::gaussian_blur(&small, radius * so),
            out_w,
            out_h,
            Resample::Bicubic,
        );
        pil::point(&wide, |v| f64::from(v) * strength)
    };
    let img = if glow > 0.0 {
        let tight = halo(&lines_img, 1.2, 0.9 * glow);
        let wide = halo(&lines_img, 5.0, 0.8 * glow);
        pil::screen(&img, &pil::screen(&wide, &tight))
    } else {
        img
    };
    drop(lines_img);
    cancel.check()?;

    // --- The sheet: grid, summits and scale bar -----------------------------
    let img = if p.sheet {
        let mut light = Light::new(out_w, out_h);
        let mut pen = Pen { light: &mut light };
        // Plates of dark paper behind what is written, as (x0, y0, x1, y1).
        let mut plates: Vec<[f64; 4]> = Vec::new();
        let (sw, sh) = (f64::from(out_w), f64::from(out_h));
        let hair = so.max(0.3);
        let grid = 240.0 * so;
        let faint = hexc("#30385e");
        let cross = hexc("#6d86c8");
        let mut gx = grid / 2.0;
        while gx < sw {
            let x = gx.floor() + 0.5;
            pen.line((x, 0.0), (x, sh), hair, 0.4, faint);
            gx += grid;
        }
        let mut gy = grid / 4.0;
        while gy < sh {
            let y = gy.floor() + 0.5;
            pen.line((0.0, y), (sw, y), hair, 0.4, faint);
            let mut gx = grid / 2.0;
            while gx < sw {
                let x = gx.floor() + 0.5;
                pen.line((x - 8.0 * so, y), (x + 8.0 * so, y), hair, 1.0, cross);
                pen.line((x, y - 8.0 * so), (x, y + 8.0 * so), hair, 1.0, cross);
                gx += grid;
            }
            gy += grid;
        }
        let white = hexc("#f6f8ff");
        let pale = hexc("#b4c4ea");
        for peak in &peaks {
            let (x, y) = (peak.x * so, peak.y * so);
            pen.summit((x, y), 9.0 * so, white);
            // A leader up to the height written beside it.
            pen.line(
                (x + 11.0 * so, y - 10.0 * so),
                (x + 30.0 * so, y - 28.0 * so),
                1.5 * so,
                0.9,
                pale,
            );
            pen.line(
                (x + 30.0 * so, y - 28.0 * so),
                (x + 44.0 * so, y - 28.0 * so),
                1.5 * so,
                0.9,
                pale,
            );
            let at = (x + 54.0 * so, y - 38.0 * so);
            let size = 20.0 * so;
            let took = pen.number(peak.metres, at, size, (1.9 * so).max(0.6), white);
            plates.push([
                at.0 - 10.0 * so,
                at.1 - 10.0 * so,
                at.0 + took + 6.0 * so,
                at.1 + size + 10.0 * so,
            ]);
        }
        // The scale bar, bottom left: three stretches with a tick at each end.
        let (bx, by) = (70.0 * so, sh - 56.0 * so);
        let stretch = 120.0 * so;
        pen.line(
            (bx, by),
            (bx + 3.0 * stretch, by),
            (2.0 * so).max(0.6),
            1.0,
            pale,
        );
        for i in 0..4 {
            let x = bx + f64::from(i) * stretch;
            pen.line(
                (x, by - 7.0 * so),
                (x, by + 7.0 * so),
                (2.0 * so).max(0.6),
                1.0,
                pale,
            );
            let label = (x - 5.0 * so, by + 16.0 * so);
            pen.number(i as u32, label, 12.0 * so, (1.3 * so).max(0.5), pale);
        }
        plates.push([
            bx - 22.0 * so,
            by - 24.0 * so,
            bx + 3.0 * stretch + 26.0 * so,
            by + 40.0 * so,
        ]);

        let mut mask = vec![0u8; w * h];
        for [x0, y0, x1, y1] in plates {
            let (x0, x1) = (x0.max(0.0) as usize, (x1.max(0.0) as usize).min(w));
            let (y0, y1) = (y0.max(0.0) as usize, (y1.max(0.0) as usize).min(h));
            for row in y0..y1 {
                mask[row * w + x0.min(x1)..row * w + x1].fill(255);
            }
        }
        let mask = pil::gaussian_blur(&pil::from_l(out_w, out_h, &mask), 6.0 * so);
        let mask = pil::point(&mask, |v| f64::from(v) * 0.72);
        let dark: [u8; 3] =
            std::array::from_fn(|c| (255.0 * paper[c] * 0.8).round_ties_even() as u8);
        let plate = pil::new("RGB", out_w, out_h, (dark[0], dark[1], dark[2], 255));
        let img = pil::composite(&plate, &img, &mask);
        let over = light.image(3.0);
        let img = pil::screen(&img, &over);
        pil::screen(&img, &halo(&over, 3.0, 0.5))
    } else {
        img
    };
    cancel.check()?;

    // --- Darker towards the corners, and grain -------------------------------
    let shade = pil::resize(&pil::radial_gradient(), out_w, out_h, Resample::Bicubic);
    let shade = pil::point(&shade, |v| 255.0 - (f64::from(v) - 90.0).max(0.0) * 0.75);
    let img = pil::multiply(
        &img,
        &pil::merge("RGB", &[shade.clone(), shade.clone(), shade]),
    );
    let noise = pil::convert(&pil::noise(out_w, out_h, 14.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((
        img,
        Summary {
            palette,
            shared: p.shared,
            peaks: peaks.len(),
            summit,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(seed: i64) -> Params {
        Params {
            width: 192,
            height: 54,
            seed,
            grain: Grain::Flat,
            ..Params::default()
        }
    }

    #[test]
    fn the_seed_palette_is_the_one_rendered() {
        for seed in [1, 2, 3, 40] {
            let (_, summary) = render(&small(seed), &Cancel::NEVER).unwrap();
            assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let shared = Params {
            shared: palettes::shared("abyss"),
            ..small(3)
        };
        let (a, sa) = render(&small(3), &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!(
            (sa.palette, sa.peaks, sa.summit),
            (sb.palette, sb.peaks, sb.summit)
        );
        assert!(sb.to_string().starts_with("abyss, "));
    }

    #[test]
    fn names_round_trip() {
        for &p in Palette::ALL {
            assert_eq!(Palette::from_name(p.name()), Some(p));
        }
        for &t in Terrain::ALL {
            assert_eq!(Terrain::from_name(t.name()), Some(t));
        }
        assert_eq!(Palette::from_name("gold"), None);
        assert_eq!(Terrain::from_name("swamp"), None);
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
    fn a_draft_has_the_asked_width_and_the_same_summits() {
        let p = Params {
            width: 960,
            height: 270,
            seed: 7,
            grain: Grain::Flat,
            ..Params::default()
        };
        let (img, draft) = render_draft(&p, 240, &Cancel::NEVER).unwrap();
        assert_eq!(pil::size(&img), (240, 67));
        let (_, full) = render(&p, &Cancel::NEVER).unwrap();
        assert_eq!(draft, full);
    }

    #[test]
    fn the_same_seed_gives_the_same_picture() {
        let (a, _) = render(&small(5), &Cancel::NEVER).unwrap();
        let (b, _) = render(&small(5), &Cancel::NEVER).unwrap();
        assert_eq!(pil::bytes(&a), pil::bytes(&b));
        let (c, _) = render(&small(6), &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&c));
    }

    #[test]
    fn the_sheet_can_be_left_off() {
        let with = small(3);
        let without = Params {
            sheet: false,
            ..small(3)
        };
        let (a, sa) = render(&with, &Cancel::NEVER).unwrap();
        let (b, sb) = render(&without, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!(sa, sb);
    }
    #[test]
    fn the_land_has_no_cliffs() {
        // Two points a hair apart are at nearly the same height, whatever
        // the terrain: a jump would show as a straight cut through the
        // contour lines.
        for &terrain in Terrain::ALL {
            for seed in 1..=40_i128 {
                let mut rng = Random::new(seed);
                let land = Land::new(&mut rng, terrain, 1.0);
                for row in 0..8 {
                    let y = 0.125 + 0.25 * f64::from(row);
                    let mut before = land.height(0.0, y);
                    for step in 1..=3600 {
                        let x = f64::from(step) * 0.002;
                        let here = land.height(x, y);
                        assert!(
                            (here - before).abs() < 0.03,
                            "{terrain:?}, seed {seed}: a jump of {} at ({x}, {y})",
                            here - before
                        );
                        before = here;
                    }
                }
            }
        }
    }
}
