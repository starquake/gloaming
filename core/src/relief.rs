//! Relief: abstract surfaces in three dimensions, lit like a studio render.
//!
//! The seed lays out a surface: a field of metal blocks with light coming
//! up between them, layers of cut paper, a wall of dark faceted solids,
//! slabs of cracked stone, or hexagonal tiles. The picture is that surface
//! seen from above at an angle and lit by a key light and two coloured
//! lights from the sides, with soft shadows, darker gaps, haze and blur
//! with distance, and fine grain.
//!
//! The surface is a height for every point of the ground, made of pieces
//! on a lattice. It is seen in parallel projection, so a column of the
//! picture is a straight walk over the ground from near to far, and what
//! shows in it is whatever rises above all that came before. Every piece
//! comes from a hash of the seed and its place on the lattice, and the
//! ground is laid out in units of the picture's height: a draft, one
//! screen and a spanned pair show the same surface.
//!
//! As in [`crate::topo`], everything is drawn by hand and the arithmetic
//! keeps to what IEEE 754 defines exactly (no sines, no powers), so the
//! same seed gives the same picture on every platform.

use crate::flow::pal;
use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, lerp_col, smoothstep};
use crate::pyrandom::Random;
use crate::{Cancel, Cancelled, RenderError};
use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The colour schemes, in the order the seed picks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Steel with orange light, and teal from the other side.
    Ember,
    /// Blue steel with cyan light.
    Ice,
    /// Dark violet with pink and cyan light.
    Neon,
    /// Gold with warm light.
    Gold,
    /// Dark green with mint and lime light.
    Jade,
    /// Grey with white light only.
    Mono,
}

/// What a palette is made of.
struct Colours {
    /// The dark material.
    body: Rgb,
    /// The colour of the metal.
    metal: Rgb,
    /// The key light.
    key: Rgb,
    /// The two lights from the sides.
    rims: [Rgb; 2],
    /// The light between the blocks and behind the paper.
    glow: Rgb,
    /// What the distance fades to.
    haze: Rgb,
    /// The paper, from the deepest layer to the top one.
    paper: [Rgb; 4],
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Ember,
        Palette::Ice,
        Palette::Neon,
        Palette::Gold,
        Palette::Jade,
        Palette::Mono,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Ember => "ember",
            Palette::Ice => "ice",
            Palette::Neon => "neon",
            Palette::Gold => "gold",
            Palette::Jade => "jade",
            Palette::Mono => "mono",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    fn colours(self) -> Colours {
        // The colours are written as they look; the light they stand for
        // is their square (see `seen`).
        let light = |hex: &str| hexc(hex).map(|v| v * v);
        let c = |body, metal, key, rims: [&str; 2], glow, haze, paper: [&str; 4]| Colours {
            body: light(body),
            metal: light(metal),
            key: light(key),
            rims: rims.map(light),
            glow: light(glow),
            haze: light(haze),
            paper: paper.map(light),
        };
        match self {
            Palette::Ember => c(
                "#1b1c21",
                "#b9b2ac",
                "#fff0de",
                ["#ff6a1e", "#28c8c0"],
                "#ff5a14",
                "#140a07",
                ["#2a0806", "#a8301a", "#f08a3c", "#ffe2b8"],
            ),
            Palette::Ice => c(
                "#151b26",
                "#a9b8ca",
                "#eaf4ff",
                ["#2a86ff", "#8eeaff"],
                "#22c4ff",
                "#060b16",
                ["#04102e", "#1a5ec0", "#58b4f0", "#e4f6ff"],
            ),
            Palette::Neon => c(
                "#18141f",
                "#aaa2ba",
                "#f4ecff",
                ["#ff2ca8", "#22d4ff"],
                "#ff2ca8",
                "#0b0616",
                ["#180630", "#8a28c0", "#f050c0", "#ffd8f2"],
            ),
            Palette::Gold => c(
                "#1f1a13",
                "#e2b463",
                "#fff4dc",
                ["#ffac2c", "#fff0c4"],
                "#ffa01e",
                "#100b05",
                ["#2e1a04", "#b87814", "#f0c048", "#fff4d0"],
            ),
            Palette::Jade => c(
                "#111b18",
                "#9cbaae",
                "#ecfff6",
                ["#18d48c", "#c4fa50"],
                "#20dc9c",
                "#04110d",
                ["#031c16", "#0e8060", "#48d098", "#e0ffec"],
            ),
            Palette::Mono => c(
                "#19191b",
                "#b5b5b9",
                "#ffffff",
                ["#ffffff", "#8a98b0"],
                "#eef2ff",
                "#09090b",
                ["#121214", "#5c5c64", "#b0b0b8", "#f6f6f8"],
            ),
        }
    }
}

impl Colours {
    /// A studio in a shared palette: a dark body and a metal of neutral
    /// grey leaning to the palette, a near-white key light, the palette's
    /// most colourful colour as the glow and one side light and the colour
    /// most unlike it as the other, and paper from the darkest colour to
    /// the lightest.
    fn shared(shared: &Shared) -> Colours {
        let light = |c: Rgb| c.map(|v| v * v);
        let lights = shared.lights(shared.stops.len());
        let first = lights[0];
        let distance = |c: &Rgb| (0..3).map(|k| (c[k] - first[k]).abs()).sum::<f64>();
        let other = lights
            .iter()
            .copied()
            .max_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or(first);
        // Two side lights of nearly one colour: the second one paler, so
        // the sides still differ.
        let other = if distance(&other) < 0.5 {
            palettes::mix(other, [1.0; 3], 0.75)
        } else {
            other
        };
        let by = shared.by_lightness();
        let n = by.len();
        Colours {
            body: light(shared.neutral(0.1, 0.15)),
            metal: light(shared.neutral(0.7, 0.1)),
            key: light(shared.neutral(0.95, 0.08)),
            rims: [light(first), light(other)],
            glow: light(first),
            haze: light(shared.night(0.08)),
            paper: [
                light(palettes::with_value(by[0], 0.17)),
                light(palettes::with_value(by[n / 3], 0.68)),
                light(palettes::with_value(by[2 * n / 3], 0.94)),
                light(palettes::mix(by[n - 1], [1.0; 3], 0.6)),
            ],
        }
    }
}

/// What kind of surface the picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// A field of metal blocks of all heights, with coloured light coming
    /// up from the gaps between them.
    #[default]
    Blocks,
    /// Layers of cut paper with wavy edges, each casting a soft shadow on
    /// the ones below.
    Paper,
    /// A wall of dark matte solids with flat facets, packed without gaps.
    Facets,
    /// Slabs of cracked stone, each tilted its own way, with dark gaps.
    Stone,
    /// Glossy hexagonal tiles at all heights, lit from two sides.
    Hex,
}

impl Style {
    /// Every style, the usual one first.
    pub const ALL: &[Style] = &[
        Style::Blocks,
        Style::Paper,
        Style::Facets,
        Style::Stone,
        Style::Hex,
    ];

    /// The name `--style` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Style::Blocks => "blocks",
            Style::Paper => "paper",
            Style::Facets => "facets",
            Style::Stone => "stone",
            Style::Hex => "hex",
        }
    }

    /// The style called `name` (see [`Style::name`]).
    pub fn from_name(name: &str) -> Option<Style> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }

    /// What its pieces are called, for [`Summary`].
    fn pieces(self) -> &'static str {
        match self {
            Style::Blocks => "blocks",
            Style::Paper => "layers",
            Style::Facets => "solids",
            Style::Stone => "slabs",
            Style::Hex => "tiles",
        }
    }
}

/// The range of [`Params::depth`].
pub const DEPTH: (f64, f64) = (0.4, 2.0);
/// The range of [`Params::scale`].
pub const SCALE: (f64, f64) = (0.5, 2.0);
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
    /// The kind of surface.
    pub style: Style,
    /// How far the pieces rise and sink, as a share of the usual
    /// ([`DEPTH`]).
    pub depth: f64,
    /// The size of the pieces, as a share of the usual ([`SCALE`]).
    pub scale: f64,
    /// Strength of the coloured light ([`GLOW`]).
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
            style: Style::Blocks,
            depth: 1.0,
            scale: 1.0,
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
    /// How many pieces lie in the picture: blocks, slabs, solids or tiles,
    /// or the layers of paper.
    pub pieces: usize,
}

impl std::fmt::Display for Summary {
    /// `ember, 412 blocks`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, {} {}",
            self.shared.map_or(self.palette.name(), |s| s.name),
            self.pieces,
            self.style.pieces()
        )
    }
}

/// The palette a seed picks when none is set: the first choice the picture
/// makes.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

// ---------------------------------------------------------------------------
// Numbers from places
// ---------------------------------------------------------------------------

/// A thorough mix of the bits of `z` (the finisher of splitmix64).
pub(crate) fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The number of the piece at (i, j) on the lattice; never 0.
pub(crate) fn place(seed: u64, i: i64, j: i64) -> u64 {
    let a = mix((i as u64).wrapping_add(0x9e37_79b9_7f4a_7c15));
    let b = mix((j as u64) ^ a.rotate_left(23));
    mix(seed ^ a ^ b.rotate_left(41)) | 1
}

/// The `n`th number between 0 and 1 that belongs to `id`.
pub(crate) fn unit(id: u64, n: u64) -> f64 {
    (mix(id.wrapping_add(n.wrapping_mul(0xd1b5_4a32_d192_ed03))) >> 11) as f64
        / 9_007_199_254_740_992.0
}

/// Gradient noise, the same everywhere for the same seed.
struct Noise {
    perm: Vec<u8>,
}

/// The eight directions a gradient can have.
const GRADS: [(f64, f64); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (-FRAC_1_SQRT_2, FRAC_1_SQRT_2),
    (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
];

impl Noise {
    fn new(rng: &mut Random) -> Noise {
        let mut perm: Vec<u8> = (0..=255).collect();
        rng.shuffle(&mut perm);
        perm.extend_from_within(..);
        Noise { perm }
    }

    /// Roughly -1 to 1.
    fn at(&self, x: f64, y: f64) -> f64 {
        let (xf, yf) = (x.floor(), y.floor());
        let (fx, fy) = (x - xf, y - yf);
        let u = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
        let v = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
        let xi = (xf as i64).rem_euclid(256) as usize;
        let yi = (yf as i64).rem_euclid(256) as usize;
        let p = &self.perm;
        let g = |i: usize, j: usize| GRADS[(p[p[xi + i] as usize + yi + j] & 7) as usize];
        let (g00, g10, g01, g11) = (g(0, 0), g(1, 0), g(0, 1), g(1, 1));
        let a = g00.0 * fx + g00.1 * fy;
        let b = g10.0 * (fx - 1.0) + g10.1 * fy;
        let c = g01.0 * fx + g01.1 * (fy - 1.0);
        let d = g11.0 * (fx - 1.0) + g11.1 * (fy - 1.0);
        let top = a + (b - a) * u;
        let bottom = c + (d - c) * u;
        (top + (bottom - top) * v) * 1.5
    }
}

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit3(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// `1 - x` to the fifth power, for the way a surface mirrors more at a
/// glancing angle.
fn fifth(x: f64) -> f64 {
    let m = (1.0 - x).clamp(0.0, 1.0);
    let m2 = m * m;
    m2 * m2 * m
}

// ---------------------------------------------------------------------------
// The surface
// ---------------------------------------------------------------------------

/// A piece of the surface: where it stands and how high.
#[derive(Clone, Copy)]
struct Piece {
    /// Its number; what else is random about it comes from this.
    id: u64,
    /// Its middle (blocks, tiles) or the point it grew from.
    x: f64,
    y: f64,
    /// Its height.
    h: f64,
    /// Stone: the slope of its top. Facets: how steeply its sides rise,
    /// and nothing.
    p: f64,
    q: f64,
}

/// The surface under one point of the ground.
#[derive(Clone, Copy)]
struct Spot {
    /// The piece this point belongs to: the one it is on, or in a gap the
    /// nearest.
    id: u64,
    /// The height of the surface here; 0 in a gap.
    z: f64,
    /// The slope of the surface here.
    gx: f64,
    gy: f64,
    /// How far inside the piece's edge; below 0 in a gap, by how far out.
    edge: f64,
    /// The direction out of the piece across its nearest edge.
    ex: f64,
    ey: f64,
    /// The height of the piece, and of the one across that edge.
    own: f64,
    other: f64,
}

/// The line halfway between a slab or solid and one of its neighbours.
#[derive(Clone, Copy, Default)]
struct Line {
    /// From the piece to the neighbour, and that length squared.
    rx: f64,
    ry: f64,
    len2: f64,
    /// Where the line lies along that direction.
    mid: f64,
    /// The neighbour's height.
    h: f64,
}

/// The lines around one slab or solid.
#[derive(Default)]
struct Ring {
    /// The piece they are around; 0 for none yet.
    id: u64,
    lines: [Line; 24],
}

/// Where on the lattice, from a piece, its `n`th neighbour of 24 is.
fn neighbour(n: usize) -> (i64, i64) {
    let n = if n < 12 { n } else { n + 1 } as i64;
    (n % 5 - 2, n / 5 - 2)
}

/// The lines halfway between `own` and its 24 neighbours, which `piece`
/// gives by where they are from it.
fn lines_around(own: &Piece, piece: impl Fn(i64, i64) -> Piece) -> [Line; 24] {
    std::array::from_fn(|n| {
        let (di, dj) = neighbour(n);
        let p = piece(di, dj);
        let (rx, ry) = (p.x - own.x, p.y - own.y);
        Line {
            rx,
            ry,
            len2: rx * rx + ry * ry,
            mid: 0.5 * ((own.x + p.x) * rx + (own.y + p.y) * ry),
            h: p.h,
        }
    })
}

/// Half of the square root of 3: the hexagons' second axis.
const HEX: f64 = 0.866_025_403_784_438_6;

/// The pieces of part of the lattice, worked out once.
struct Table {
    i0: i64,
    j0: i64,
    w: i64,
    h: i64,
    pieces: Vec<Piece>,
    /// Stone and facets: the lines around every piece.
    rings: Vec<[Line; 24]>,
}

/// Everything a picture is made from.
struct Scene {
    style: Style,
    seed: u64,
    noise: Noise,
    /// Where in the noise this surface lies.
    origin: (f64, f64),
    /// Width of the picture in units of its height.
    aspect: f64,
    /// The lattice's spacing, half the width of a gap, the greatest height
    /// and the steepest top.
    cell: f64,
    gap: f64,
    zmax: f64,
    steep: f64,
    /// The three settings.
    depth: f64,
    scale: f64,
    glow: f64,
    /// The view: sine and cosine of how far down it looks, and cosine and
    /// sine of how far the ground is turned.
    a: f64,
    b: f64,
    turn: (f64, f64),
    /// Towards the key light, the two side lights and the eye.
    key: V3,
    rims: [V3; 2],
    eye: V3,
    /// Towards the lamps a mirror shows: a white one and two coloured.
    lamps: [V3; 3],
    col: Colours,
    table: Table,
    /// Paper: how many layers.
    layers: usize,
}

impl Scene {
    fn new(p: &Params) -> (Scene, Palette) {
        let depth = p.depth.clamp(DEPTH.0, DEPTH.1);
        let scale = p.scale.clamp(SCALE.0, SCALE.1);
        let glow = p.glow.clamp(GLOW.0, GLOW.1);
        let mut rng = Random::new(i128::from(p.seed));
        let r_palette = *rng.choice(Palette::ALL);
        let palette = p.palette.unwrap_or(r_palette);
        let noise = Noise::new(&mut rng);
        let origin = (rng.uniform(0.0, 200.0), rng.uniform(0.0, 200.0));
        let seed = mix(rng.getrandbits(64));
        let aspect = f64::from(p.width) / f64::from(p.height);

        // How far down the view looks (3-4-5 and such, so no angle is
        // needed), how far the ground is turned, the lattice and the gaps.
        let (a, b, turn, cell, gap) = match p.style {
            Style::Blocks => (0.6, 0.8, (0.8, 0.6), 0.066 * scale, 0.0045 * scale),
            Style::Stone => (0.8, 0.6, (1.0, 0.0), 0.15 * scale, 0.0035 * scale),
            Style::Hex => (0.8, 0.6, (0.96, 0.28), 0.085 * scale, 0.0012 * scale),
            Style::Facets => (0.96, 0.28, (0.96, 0.28), 0.12 * scale, 0.0),
            Style::Paper => (1.0, 0.0, (1.0, 0.0), 0.1 * scale, 0.0),
        };
        let (zmax, steep) = match p.style {
            Style::Blocks => (2.6 * cell * depth, 0.0),
            Style::Stone => ((0.75 + 0.5) * cell * depth, 0.36 * depth),
            Style::Hex => (1.1 * cell * depth, 0.0),
            Style::Facets => (0.62 * cell * depth, 1.5 * depth),
            Style::Paper => (0.0, 0.0),
        };
        let (c, s) = turn;
        let world = |v: V3| unit3([c * v[0] - s * v[1], s * v[0] + c * v[1], v[2]]);
        let mut scene = Scene {
            style: p.style,
            seed,
            noise,
            origin,
            aspect,
            cell,
            gap,
            zmax,
            steep,
            depth,
            scale,
            glow,
            a,
            b,
            turn,
            key: world([-0.55, -0.25, 0.8]),
            rims: [world([-0.9, 0.3, 0.28]), world([0.75, 0.55, 0.36])],
            eye: world([0.0, -b, a]),
            lamps: [
                world([0.35, b + 0.45, a - 0.3]),
                world([-0.75, b, a]),
                world([0.75, b + 0.1, a]),
            ],
            col: p.shared.map_or_else(|| palette.colours(), Colours::shared),
            table: Table {
                i0: 0,
                j0: 0,
                w: 0,
                h: 0,
                pieces: Vec::new(),
                rings: Vec::new(),
            },
            layers: ((8.0 / scale.sqrt()).round() as usize).clamp(5, 11),
        };
        if p.style != Style::Paper {
            scene.table = scene.tabulate(aspect.min(64.0));
        }
        (scene, palette)
    }

    /// The ground under the picture's point (x, v): x across, v into the
    /// distance.
    fn ground(&self, x: f64, v: f64) -> (f64, f64) {
        let (c, s) = self.turn;
        (c * x - s * v, s * x + c * v)
    }

    /// The part of the lattice under a picture `aspect` wide, with room to
    /// spare: (i0, j0, i1, j1).
    fn reach(&self, aspect: f64) -> (i64, i64, i64, i64) {
        let near = -self.zmax * self.b / self.a;
        let far = 1.0 / self.a;
        let corners = [
            self.ground(0.0, near),
            self.ground(aspect, near),
            self.ground(0.0, far),
            self.ground(aspect, far),
        ];
        let (sx, sy) = match self.style {
            Style::Hex => (self.cell, HEX * self.cell),
            _ => (self.cell, self.cell),
        };
        let lo = |f: fn(&(f64, f64)) -> f64, by: f64| {
            (corners.iter().map(f).fold(f64::INFINITY, f64::min) / by).floor() as i64 - 4
        };
        let hi = |f: fn(&(f64, f64)) -> f64, by: f64| {
            (corners.iter().map(f).fold(f64::NEG_INFINITY, f64::max) / by).floor() as i64 + 5
        };
        (
            lo(|c| c.0, sx),
            lo(|c| c.1, sy),
            hi(|c| c.0, sx),
            hi(|c| c.1, sy),
        )
    }

    fn tabulate(&self, aspect: f64) -> Table {
        let (i0, j0, i1, j1) = self.reach(aspect);
        let (w, h) = (i1 - i0, j1 - j0);
        let mut pieces = Vec::with_capacity((w * h) as usize);
        for j in j0..j1 {
            for i in i0..i1 {
                pieces.push(self.make(i, j));
            }
        }
        let mut rings = Vec::new();
        if matches!(self.style, Style::Stone | Style::Facets) {
            let piece = |i: i64, j: i64| {
                if i >= i0 && j >= j0 && i < i1 && j < j1 {
                    pieces[((j - j0) * w + i - i0) as usize]
                } else {
                    self.make(i, j)
                }
            };
            rings.reserve(pieces.len());
            for j in j0..j1 {
                for i in i0..i1 {
                    rings.push(lines_around(&piece(i, j), |di, dj| piece(i + di, j + dj)));
                }
            }
        }
        Table {
            i0,
            j0,
            w,
            h,
            pieces,
            rings,
        }
    }

    /// The lines around the slab or solid at (i, j) of the lattice.
    fn ring(&self, (i, j): (i64, i64)) -> [Line; 24] {
        let t = &self.table;
        let (ti, tj) = (i - t.i0, j - t.j0);
        if ti >= 0 && tj >= 0 && ti < t.w && tj < t.h && !t.rings.is_empty() {
            t.rings[(tj * t.w + ti) as usize]
        } else {
            lines_around(&self.piece(i, j), |di, dj| self.piece(i + di, j + dj))
        }
    }

    /// How many pieces have their middle in the picture.
    fn count(&self) -> usize {
        if self.style == Style::Paper {
            return self.layers;
        }
        let (i0, j0, i1, j1) = self.reach(self.aspect);
        let (c, s) = self.turn;
        let (sx, sy) = match self.style {
            Style::Hex => (self.cell, HEX * self.cell),
            _ => (self.cell, self.cell),
        };
        let deep = 1.0 / self.a;
        let mut n = 0;
        for j in j0..j1 {
            // Only the part of this row of the lattice that can lie in the
            // picture: on a turned ground that is a short stretch of it,
            // and going over all of every row would take the square of
            // the picture's width.
            let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
            let rows = [j as f64 * sy, (j + 1) as f64 * sy];
            let across = rows.map(|y| [-s * y / c, (self.aspect - s * y) / c]);
            lo = lo.max(across[0][0].min(across[1][0]));
            hi = hi.min(across[0][1].max(across[1][1]));
            if s != 0.0 {
                let up = rows.map(|y| [(c * y - deep) / s, c * y / s]);
                let ends = [up[0][0], up[0][1], up[1][0], up[1][1]];
                lo = lo.max(ends.iter().copied().fold(f64::INFINITY, f64::min));
                hi = hi.min(ends.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            }
            let from = i0.max((lo / sx).floor() as i64 - 3);
            let to = i1.min((hi / sx).floor() as i64 + 4);
            for i in from..to {
                let p = self.piece(i, j);
                let (x, v) = (c * p.x + s * p.y, c * p.y - s * p.x);
                if (0.0..=self.aspect).contains(&x) && (0.0..=1.0).contains(&(v * self.a)) {
                    n += 1;
                }
            }
        }
        n
    }

    /// The piece at (i, j) of the lattice.
    fn piece(&self, i: i64, j: i64) -> Piece {
        let t = &self.table;
        let (ti, tj) = (i - t.i0, j - t.j0);
        if ti >= 0 && tj >= 0 && ti < t.w && tj < t.h {
            t.pieces[(tj * t.w + ti) as usize]
        } else {
            self.make(i, j)
        }
    }

    /// Work out the piece at (i, j).
    fn make(&self, i: i64, j: i64) -> Piece {
        let id = place(self.seed, i, j);
        let c = self.cell;
        let (ox, oy) = self.origin;
        let (fi, fj) = (i as f64, j as f64);
        match self.style {
            Style::Blocks => {
                // Heights in broad waves, with every block its own on top.
                let wave = self.noise.at(fi * 0.11 + ox, fj * 0.11 + oy) * 0.5
                    + self.noise.at(fi * 0.31 + ox + 31.0, fj * 0.31 + oy + 7.0) * 0.28;
                let t = (0.42 + wave + (unit(id, 1) - 0.5) * 0.55).clamp(0.0, 1.0);
                Piece {
                    id,
                    x: (fi + 0.5) * c,
                    y: (fj + 0.5) * c,
                    h: self.zmax * (0.06 + 0.94 * t * t),
                    p: 0.0,
                    q: 0.0,
                }
            }
            Style::Hex => {
                let x = c * (fi + if j.rem_euclid(2) == 1 { 0.5 } else { 0.0 });
                let y = HEX * c * fj;
                let wave = self.noise.at(x / c * 0.16 + ox, y / c * 0.16 + oy) * 0.55;
                let t = (0.45 + wave + (unit(id, 1) - 0.5) * 0.7).clamp(0.0, 1.0);
                Piece {
                    id,
                    x,
                    y,
                    h: self.zmax * (0.08 + 0.92 * t),
                    p: 0.0,
                    q: 0.0,
                }
            }
            Style::Stone => {
                let x = (fi + 0.5 + 0.8 * (unit(id, 2) - 0.5)) * c;
                let y = (fj + 0.5 + 0.8 * (unit(id, 3) - 0.5)) * c;
                Piece {
                    id,
                    x,
                    y,
                    h: c * self.depth * (0.3 + 0.45 * unit(id, 1)),
                    p: (unit(id, 4) - 0.5) * 0.5 * self.depth,
                    q: (unit(id, 5) - 0.5) * 0.5 * self.depth,
                }
            }
            Style::Facets => {
                let x = (fi + 0.5 + 0.62 * (unit(id, 2) - 0.5)) * c;
                let y = (fj + 0.5 + 0.62 * (unit(id, 3) - 0.5)) * c;
                Piece {
                    id,
                    x,
                    y,
                    h: c * self.depth * (0.14 + 0.48 * unit(id, 1)),
                    p: self.depth * (0.7 + 0.8 * unit(id, 4)),
                    q: 0.0,
                }
            }
            Style::Paper => Piece {
                id,
                x: 0.0,
                y: 0.0,
                h: 0.0,
                p: 0.0,
                q: 0.0,
            },
        }
    }

    /// Where on the hexagons' lattice (x, y) lies.
    fn hexagon(&self, x: f64, y: f64) -> (i64, i64) {
        let c = self.cell;
        let row = (y / (HEX * c)).floor();
        let mut best = (0, 0, f64::INFINITY);
        for j in [row as i64, row as i64 + 1] {
            let shift = if j.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
            let i = (x / c - shift).round_ties_even();
            let (dx, dy) = (x - c * (i + shift), y - HEX * c * j as f64);
            let d = dx * dx + dy * dy;
            if d < best.2 {
                best = (i as i64, j, d);
            }
        }
        (best.0, best.1)
    }

    /// The slab or solid whose middle is nearest to (x, y), and where on
    /// the lattice it is.
    fn nearest(&self, x: f64, y: f64) -> (Piece, (i64, i64)) {
        let c = self.cell;
        let (i, j) = ((x / c).floor() as i64, (y / c).floor() as i64);
        let mut own = self.piece(i, j);
        let mut near = f64::INFINITY;
        let mut at = (i, j);
        for dj in -1..=1 {
            for di in -1..=1 {
                let p = self.piece(i + di, j + dj);
                let d = (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y);
                if d < near {
                    (near, own, at) = (d, p, (i + di, j + dj));
                }
            }
        }
        (own, at)
    }

    /// The surface under (x, y) of the ground.
    fn at(&self, x: f64, y: f64, ring: &mut Ring) -> Spot {
        let c = self.cell;
        match self.style {
            Style::Blocks => {
                let (u, v) = (x / c, y / c);
                let (i, j) = (u.floor(), v.floor());
                let (qx, qy) = (u - i - 0.5, v - j - 0.5);
                let (ex, ey, m) = if qx.abs() > qy.abs() {
                    (qx.signum(), 0.0, qx.abs())
                } else {
                    (0.0, qy.signum(), qy.abs())
                };
                let own = self.piece(i as i64, j as i64);
                let other = self.piece((i + ex) as i64, (j + ey) as i64);
                self.spot(&own, other.h, (0.5 - m) * c, (ex, ey), own.h, (0.0, 0.0))
            }
            Style::Hex => {
                let (i, j) = self.hexagon(x, y);
                let own = self.piece(i, j);
                let (qx, qy) = (x - own.x, y - own.y);
                let d = [qx, 0.5 * qx + HEX * qy, 0.5 * qx - HEX * qy];
                let k = if d[0].abs() >= d[1].abs() && d[0].abs() >= d[2].abs() {
                    0
                } else if d[1].abs() >= d[2].abs() {
                    1
                } else {
                    2
                };
                let sign = d[k].signum();
                let (ex, ey) = [(1.0, 0.0), (0.5, HEX), (0.5, -HEX)][k];
                let (ex, ey) = (ex * sign, ey * sign);
                let (ni, nj) = self.hexagon(own.x + ex * c, own.y + ey * c);
                let other = self.piece(ni, nj);
                self.spot(
                    &own,
                    other.h,
                    0.5 * c - d[k].abs(),
                    (ex, ey),
                    own.h,
                    (0.0, 0.0),
                )
            }
            Style::Stone | Style::Facets => {
                let (own, at) = self.nearest(x, y);
                // The nearest of the lines halfway to its neighbours, which
                // are kept from one spot to the next: most spots are on the
                // piece the one before was on.
                if ring.id != own.id {
                    ring.id = own.id;
                    ring.lines = self.ring(at);
                }
                let mut edge2 = f64::INFINITY;
                let mut across = &ring.lines[0];
                for line in &ring.lines {
                    let along = line.mid - x * line.rx - y * line.ry;
                    let d2 = along * along / line.len2;
                    if d2 < edge2 {
                        edge2 = d2;
                        across = line;
                    }
                }
                let len = across.len2.sqrt();
                let (ex, ey) = (across.rx / len, across.ry / len);
                let edge = edge2.sqrt();
                if self.style == Style::Stone {
                    let z = (own.h + own.p * (x - own.x) + own.q * (y - own.y)).max(0.03 * c);
                    self.spot(&own, across.h, edge, (ex, ey), z, (own.p, own.q))
                } else {
                    // A roof over the piece: up from every edge, flat on top.
                    let up = own.p * edge;
                    let (z, slope) = if up < own.h {
                        (up, (-own.p * ex, -own.p * ey))
                    } else {
                        (own.h, (0.0, 0.0))
                    };
                    self.spot(&own, across.h, edge, (ex, ey), z, slope)
                }
            }
            Style::Paper => Spot {
                id: 1,
                z: 0.0,
                gx: 0.0,
                gy: 0.0,
                edge: 1.0,
                ex: 1.0,
                ey: 0.0,
                own: 0.0,
                other: 0.0,
            },
        }
    }

    /// A spot `inside` the outline of `own` (before the gap is taken off),
    /// at height `z` if it is on the piece.
    fn spot(
        &self,
        own: &Piece,
        other: f64,
        inside: f64,
        (ex, ey): (f64, f64),
        z: f64,
        (gx, gy): (f64, f64),
    ) -> Spot {
        let edge = inside - self.gap;
        let on = edge >= 0.0;
        Spot {
            id: own.id,
            z: if on { z } else { 0.0 },
            gx: if on { gx } else { 0.0 },
            gy: if on { gy } else { 0.0 },
            edge,
            ex,
            ey,
            own: own.h,
            other,
        }
    }

    /// How much of the key light reaches the point (x, y, z) on or beside
    /// the piece `own`: 0 in full shadow, 1 in the open, between them at a
    /// shadow's edge, which is `soft` wide at the least.
    fn sunlit(&self, x: f64, y: f64, z: f64, own: u64, soft: f64) -> f64 {
        let l = self.key;
        let c = self.cell;
        if self.style == Style::Blocks {
            return self.sunlit_blocks(x, y, z, own, soft);
        }
        let reach = (self.zmax - z) / l[2];
        let mut lit = 1.0f64;
        if self.style == Style::Hex {
            // From tile to tile: out of each through the nearest of its
            // six sides ahead.
            let (i, j) = self.hexagon(x, y);
            let mut mid = self.piece(i, j);
            for _ in 0..24 {
                let (qx, qy) = (x - mid.x, y - mid.y);
                let mut out = (f64::INFINITY, 0.0, 0.0);
                for (ex, ey) in [(1.0, 0.0), (0.5, HEX), (0.5, -HEX)] {
                    let d = l[0] * ex + l[1] * ey;
                    if d != 0.0 {
                        let sign = d.signum();
                        let t = (sign * 0.5 * c - (qx * ex + qy * ey)) / d;
                        if t < out.0 {
                            out = (t, sign * ex, sign * ey);
                        }
                    }
                }
                if out.0 > reach {
                    break;
                }
                let (ni, nj) = self.hexagon(mid.x + out.1 * c, mid.y + out.2 * c);
                mid = self.piece(ni, nj);
                if mid.id != own {
                    let t = out.0.max(0.0);
                    let clear = z + l[2] * t - mid.h;
                    if clear < 0.0 {
                        return 0.0;
                    }
                    lit = lit.min(clear / (t / 14.0 + soft));
                }
            }
            return lit.clamp(0.0, 1.0);
        }
        // Stone and facets, from piece to piece: out of each across the
        // first of the lines around it that the ray comes to.
        let (mut piece, mut at) = self.nearest(x, y);
        let mut t = 0.0f64;
        for _ in 0..24 {
            let ring = self.ring(at);
            let mut out = (f64::INFINITY, 0);
            for (n, line) in ring.iter().enumerate() {
                let d = l[0] * line.rx + l[1] * line.ry;
                if d > 0.0 {
                    let te = (line.mid - x * line.rx - y * line.ry) / d;
                    if te < out.0 {
                        out = (te, n);
                    }
                }
            }
            let leave = out.0.min(reach);
            if self.style == Style::Facets {
                // Over this solid the ray has to clear a roof of flat
                // sides, each rising from one of the lines around it, and
                // the flat top. How far it is above each is a straight
                // line in time; it is above the roof by the greatest of
                // them, which is lowest where a falling one meets a rising
                // one. That moment is found by halving.
                let (from, to) = (t.max(40.0 * soft), leave);
                if from < to {
                    let mut over = [(z - piece.h, l[2]); 25];
                    for (line, slot) in ring.iter().zip(&mut over) {
                        let len = line.len2.sqrt();
                        let inside = (line.mid - x * line.rx - y * line.ry) / len;
                        let going = (l[0] * line.rx + l[1] * line.ry) / len;
                        *slot = (z - piece.p * inside, l[2] + piece.p * going);
                    }
                    let above = |at: f64| {
                        let mut most = (f64::NEG_INFINITY, 0.0);
                        for &(start, rate) in &over {
                            let v = start + rate * at;
                            if v > most.0 {
                                most = (v, rate);
                            }
                        }
                        most
                    };
                    let (mut lo, mut hi) = (from, to);
                    for _ in 0..10 {
                        let mid = 0.5 * (lo + hi);
                        if above(mid).1 > 0.0 {
                            hi = mid;
                        } else {
                            lo = mid;
                        }
                    }
                    let lowest = 0.5 * (lo + hi);
                    let clear = above(lowest).0;
                    if clear < 0.0 {
                        return 0.0;
                    }
                    lit = lit.min(clear / (lowest / 14.0 + soft));
                }
            }
            if out.0 > reach {
                break;
            }
            let (di, dj) = neighbour(out.1);
            at = (at.0 + di, at.1 + dj);
            piece = self.piece(at.0, at.1);
            t = out.0.max(0.0);
            if self.style == Style::Stone && piece.id != own {
                // The gaps are too narrow to matter to a shadow.
                let (px, py) = (x + l[0] * t, y + l[1] * t);
                let top = piece.h + piece.p * (px - piece.x) + piece.q * (py - piece.y);
                let clear = z + l[2] * t - top.max(0.03 * c);
                if clear < 0.0 {
                    return 0.0;
                }
                lit = lit.min(clear / (t / 14.0 + soft));
            }
        }
        lit.clamp(0.0, 1.0)
    }

    /// [`Scene::sunlit`] for the blocks, whose lattice a ray can be walked
    /// through exactly, block by block.
    fn sunlit_blocks(&self, x: f64, y: f64, z: f64, own: u64, soft: f64) -> f64 {
        let l = self.key;
        let c = self.cell;
        let reach = (self.zmax - z) / l[2];
        let (mut i, mut j) = ((x / c).floor(), (y / c).floor());
        // When the ray comes to the next line of the lattice, each way,
        // and how long it takes from one to the next.
        let line = |at: f64, cell: f64, dir: f64| {
            if dir > 0.0 {
                ((cell + 1.0) * c - at) / dir
            } else if dir < 0.0 {
                (cell * c - at) / dir
            } else {
                f64::INFINITY
            }
        };
        let (mut tx, mut ty) = (line(x, i, l[0]), line(y, j, l[1]));
        let (dx, dy) = (c / l[0].abs(), c / l[1].abs());
        // Between which times the ray is over a stretch from `lo` to `hi`.
        let over = |at: f64, dir: f64, lo: f64, hi: f64| {
            if dir == 0.0 {
                if at > lo && at < hi {
                    (f64::NEG_INFINITY, f64::INFINITY)
                } else {
                    (f64::INFINITY, f64::NEG_INFINITY)
                }
            } else {
                let (a, b) = ((lo - at) / dir, (hi - at) / dir);
                (a.min(b), a.max(b))
            }
        };
        let mut lit = 1.0f64;
        let mut t = 0.0;
        for _ in 0..64 {
            if t > reach {
                break;
            }
            let block = self.piece(i as i64, j as i64);
            if block.id != own {
                let (x0, x1) = over(x, l[0], i * c + self.gap, (i + 1.0) * c - self.gap);
                let (y0, y1) = over(y, l[1], j * c + self.gap, (j + 1.0) * c - self.gap);
                let (enter, leave) = (x0.max(y0).max(0.0), x1.min(y1));
                if enter < leave {
                    let clear = z + l[2] * enter - block.h;
                    if clear < 0.0 {
                        return 0.0;
                    }
                    lit = lit.min(clear / (enter / 14.0 + soft));
                }
            }
            if tx < ty {
                t = tx;
                tx += dx;
                i += l[0].signum();
            } else {
                t = ty;
                ty += dy;
                j += l[1].signum();
            }
        }
        lit.clamp(0.0, 1.0)
    }

    /// How much of the key light reaches what was hit.
    fn sun(&self, hit: &Hit, px: f64) -> f64 {
        let spot = &hit.spot;
        if spot.edge < 0.0 {
            // The bottom of a gap.
            0.0
        } else if hit.wall {
            if spot.ex * self.key[0] + spot.ey * self.key[1] <= 0.0 {
                return 0.0;
            }
            // From just outside the wall.
            let out = spot.edge + 0.1 * self.gap;
            self.sunlit(
                hit.x + spot.ex * out,
                hit.y + spot.ey * out,
                hit.z,
                spot.id,
                1.3 * px,
            )
        } else if self.key[2] - spot.gx * self.key[0] - spot.gy * self.key[1] <= 0.0 {
            0.0
        } else {
            self.sunlit(hit.x, hit.y, hit.z, spot.id, 1.3 * px)
        }
    }

    /// The light a surface sends to the eye from a light towards `l`:
    /// (how much of its own colour, how much mirrored).
    fn lobe(&self, n: V3, l: V3, rough: f64) -> (f64, f64) {
        let nl = dot(n, l);
        if nl <= 0.0 {
            return (0.0, 0.0);
        }
        let v = self.eye;
        let h = unit3([l[0] + v[0], l[1] + v[1], l[2] + v[2]]);
        let nh = dot(n, h).max(0.0);
        let a2 = rough * rough * rough * rough;
        let d = nh * nh * (a2 - 1.0) + 1.0;
        let shine = a2 / (PI * d * d);
        let nv = dot(n, v).max(0.2);
        (nl, shine * nl / (4.0 * nv * nl.max(0.2)))
    }

    /// How much of the sky the taller pieces around the top of a block,
    /// tile or slab take away at (x, y, z) on it, 0-1. Every side counts,
    /// each by how far off it is and how high the piece across it rises:
    /// with only the nearest, the top would show a crease wherever
    /// another side becomes the nearest. `pad` is added to each distance.
    fn walled(&self, x: f64, y: f64, z: f64, pad: f64) -> f64 {
        let c = self.cell;
        let mut sum = 0.0;
        let mut side = |inside: f64, h: f64| {
            let up = (h - z).max(0.0);
            let d = (inside - self.gap).max(0.0) + pad;
            sum += up * up / (up * up + 6.0 * d * d);
        };
        match self.style {
            Style::Blocks => {
                let (i, j) = ((x / c).floor(), (y / c).floor());
                let (qx, qy) = (x / c - i - 0.5, y / c - j - 0.5);
                for (ex, ey) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let other = self.piece((i + ex) as i64, (j + ey) as i64);
                    side((0.5 - qx * ex - qy * ey) * c, other.h);
                }
            }
            Style::Hex => {
                let (i, j) = self.hexagon(x, y);
                let own = self.piece(i, j);
                let (qx, qy) = (x - own.x, y - own.y);
                for (ex, ey) in [(1.0, 0.0), (0.5, HEX), (0.5, -HEX)] {
                    for sign in [1.0, -1.0] {
                        let (ex, ey) = (ex * sign, ey * sign);
                        let (ni, nj) = self.hexagon(own.x + ex * c, own.y + ey * c);
                        side(0.5 * c - qx * ex - qy * ey, self.piece(ni, nj).h);
                    }
                }
            }
            Style::Stone => {
                let (_, at) = self.nearest(x, y);
                for line in &self.ring(at) {
                    let along = line.mid - x * line.rx - y * line.ry;
                    side(along / line.len2.sqrt(), line.h);
                }
            }
            Style::Facets | Style::Paper => {}
        }
        sum.sqrt().min(1.0)
    }

    /// How wide the rounded rim of a piece's top is.
    fn bevel(&self) -> f64 {
        let c = self.cell;
        match self.style {
            Style::Blocks => 0.035 * c,
            Style::Hex => 0.07 * c,
            Style::Stone => 0.03 * c,
            Style::Facets | Style::Paper => 0.0,
        }
    }

    /// The colour of the surface at (x, y, z), on `spot`: its light, and
    /// the part of it that glows.
    fn shade(&self, hit: &Hit, sun: f64, px: f64) -> (Rgb, Rgb) {
        let Hit {
            x,
            y,
            z,
            wall,
            spot,
            ..
        } = *hit;
        let c = self.cell;
        // A wave finer than a few pixels is left out: it would only
        // flicker.
        let fine = |wave: f64| smoothstep(1.6, 3.2, wave / px);
        let col = &self.col;
        let floor = spot.edge < 0.0;
        let tint = unit(spot.id, 7);
        let (ox, oy) = self.origin;

        // --- Which way the surface faces --------------------------------
        let bevel = self.bevel();
        let mut n: V3 = if wall {
            let up = if bevel > 0.0 {
                let t = (1.0 - (spot.z - z) / bevel).clamp(0.0, 1.0);
                t * t
            } else {
                0.0
            };
            [spot.ex, spot.ey, up]
        } else if floor {
            [0.0, 0.0, 1.0]
        } else {
            let out = if bevel > 0.0 {
                let t = (1.0 - spot.edge / bevel).clamp(0.0, 1.0);
                t * t * 0.9
            } else {
                0.0
            };
            [-spot.gx + spot.ex * out, -spot.gy + spot.ey * out, 1.0]
        };
        let mut rough = 0.5;
        let mut metal = 0.0;
        let mut base = col.body;
        let mut mirror: Rgb = [0.04; 3];
        let mut lamp_gain = 1.0;
        match self.style {
            Style::Blocks => {
                metal = 1.0;
                lamp_gain = 1.5;
                rough = if wall { 0.34 } else { 0.27 };
                let shade = 0.82 + 0.3 * tint;
                mirror = col.metal.map(|m| m * shade);
                if !wall && !floor {
                    // Brushed: fine scratches along one side of the block,
                    // and no top quite level.
                    let along = unit(spot.id, 8) < 0.5;
                    let (s, t) = if along { (x, y) } else { (y, x) };
                    let k = unit(spot.id, 9) * 40.0;
                    let scratch = fine(c / 26.0) * self.noise.at(s / c * 26.0 + k, t / c * 0.9 + k)
                        + fine(c / 70.0) * self.noise.at(s / c * 70.0 + k, t / c * 1.6 + k)
                        + 0.6 * fine(c / 170.0) * self.noise.at(s / c * 170.0 + k, t / c * 3.0 + k);
                    let lean = (
                        (unit(spot.id, 10) - 0.5) * 0.16,
                        (unit(spot.id, 11) - 0.5) * 0.16,
                    );
                    if along {
                        n[0] += scratch * 0.05;
                    } else {
                        n[1] += scratch * 0.05;
                    }
                    n[0] += lean.0;
                    n[1] += lean.1;
                }
                if floor {
                    metal = 0.0;
                    base = [0.01; 3];
                }
            }
            Style::Hex => {
                rough = 0.2;
                mirror = [0.2; 3];
                lamp_gain = 1.2;
                base = lerp_col(col.body, col.metal, 0.01 + 0.03 * tint);
                if floor {
                    base = [0.004; 3];
                }
            }
            Style::Facets => {
                rough = 0.5;
                mirror = [0.05; 3];
                lamp_gain = 0.6;
                base = lerp_col(col.body, col.metal, 0.03 + 0.06 * tint);
            }
            Style::Stone => {
                rough = 0.72;
                mirror = [0.03; 3];
                // Mottled, with a grain that also roughens the top.
                let f = 1.0 / c;
                let m = self.noise.at(x * f * 2.3 + ox, y * f * 2.3 + oy) * 0.5
                    + self.noise.at(x * f * 9.0 + ox, y * f * 9.0 + oy) * 0.3;
                base = lerp_col(col.body, col.metal, (0.1 + 0.1 * tint + 0.09 * m).max(0.0));
                if !floor {
                    let e = 0.004 * c;
                    let (mid, small) = (fine(c / 19.0), fine(c / 55.0));
                    let bump = |px: f64, py: f64| {
                        self.noise.at(px * f * 6.0 + oy, py * f * 6.0 + ox) * 0.6
                            + self.noise.at(px * f * 19.0 + oy, py * f * 19.0 + ox) * 0.3 * mid
                            + self.noise.at(px * f * 55.0 + oy, py * f * 55.0 + ox) * 0.12 * small
                    };
                    // A wall is roughened along and up it.
                    let (px, py) = if wall {
                        (x * spot.ey - y * spot.ex, z + unit(spot.id, 12))
                    } else {
                        (x, y)
                    };
                    let here = bump(px, py);
                    let dx = (bump(px + e, py) - here) / e * c;
                    let dy = (bump(px, py + e) - here) / e * c;
                    if wall {
                        n[2] -= dy * 0.045;
                        n[0] -= dx * 0.045 * spot.ey;
                        n[1] += dx * 0.045 * spot.ex;
                    } else {
                        n[0] -= dx * 0.045;
                        n[1] -= dy * 0.045;
                    }
                }
                if floor {
                    base = [0.003; 3];
                }
            }
            Style::Paper => {}
        }
        // The stone's grain is too fine for the coloured lights: they
        // would speckle it.
        let smooth = if self.style == Style::Stone && !floor {
            if wall {
                [spot.ex, spot.ey, 0.0]
            } else {
                unit3([-spot.gx, -spot.gy, 1.0])
            }
        } else {
            unit3(n)
        };
        let n = unit3(n);

        // --- How open the spot is to the sky ----------------------------
        let wide = 2.0 * self.gap;
        let open = if floor {
            let d = -spot.edge;
            let near = spot.own / (spot.own * spot.own + d * d + 1e-12).sqrt();
            let rest = (wide - d).max(0.0);
            let far = spot.other / (spot.other * spot.other + rest * rest + 1e-12).sqrt();
            1.0 - 0.5 * (near + far)
        } else if wall {
            let up = (spot.other - z).max(0.0);
            let reach = wide + 0.2 * c;
            0.3 + 0.7 * (1.0 - up / (up * up + reach * reach).sqrt())
        } else if self.style == Style::Facets {
            let up = (spot.other - z).max(0.0);
            let d = spot.edge + wide + 0.08 * c;
            let side = 1.0 - 0.55 * up / (up * up + 6.0 * d * d).sqrt();
            // The grooves between the solids are the darkest.
            side * (0.35 + 0.65 * smoothstep(0.0, 0.3 * c, spot.edge))
        } else {
            1.0 - 0.55 * self.walled(x, y, z, wide + 0.08 * c)
        };

        // --- The lights -------------------------------------------------
        // The key light is a little uneven over the ground, as from a
        // lamp with something in front of it.
        let (gx, gy) = (x * 0.9 + ox, y * 0.9 + oy);
        let uneven = 0.78 + 0.3 * self.noise.at(gx, gy);
        let (kd, ks) = self.lobe(n, self.key, rough);
        let key_gain = uneven
            * sun
            * match self.style {
                Style::Facets => 5.0,
                Style::Hex => 1.6,
                _ => 2.3,
            };
        let rim_gain = match self.style {
            Style::Blocks => 0.9,
            Style::Hex => 2.6,
            Style::Facets => 2.0,
            _ => 0.7,
        } * self.glow;
        let mut diffuse: Rgb = [0.0; 3];
        let mut shine: Rgb = [0.0; 3];
        for k in 0..3 {
            diffuse[k] += col.key[k] * kd * key_gain;
            shine[k] += col.key[k] * ks * key_gain;
        }
        for (r, l) in self.rims.iter().enumerate() {
            let (d, s) = self.lobe(smooth, *l, rough);
            // A side light comes in low: what stands in the way is what
            // closes the sky.
            let gain = rim_gain * (0.25 + 0.75 * open);
            for k in 0..3 {
                diffuse[k] += col.rims[r][k] * d * gain;
                shine[k] += col.rims[r][k] * s * gain;
            }
        }
        // What a mirror would show: a dark room with three lamps behind
        // the surface, a white one and the two coloured ones beside it.
        // They are not quite in the same place for every part of the
        // ground, as lamps that are near would not be.
        let v = self.eye;
        let nv = dot(n, v);
        let back = [
            2.0 * nv * n[0] - v[0],
            2.0 * nv * n[1] - v[1],
            2.0 * nv * n[2] - v[2],
        ];
        let sway = [
            0.34 * self.noise.at(gx * 1.3 + 70.0, gy * 1.3 + 3.0),
            0.34 * self.noise.at(gx * 1.3 + 11.0, gy * 1.3 + 90.0),
        ];
        let wide = 0.5 * rough;
        // How bright the white lamp and the coloured ones are, and how far
        // the coloured ones spread.
        let (white, coloured, spread) = match self.style {
            Style::Hex => (0.3, 2.6, 0.2),
            _ => (1.0, 1.3, 0.0),
        };
        // The tiles have each coloured lamp over its own parts of the
        // ground, and neither over the rest.
        let part = self.noise.at(gx * 1.1 + 23.0, gy * 1.1 + 57.0);
        let over = match self.style {
            Style::Hex => [
                1.0,
                smoothstep(-0.15, 0.5, part),
                smoothstep(-0.15, 0.5, -part),
            ],
            _ => [1.0; 3],
        };
        let mut lamps: Rgb = [0.0; 3];
        for (n_lamp, lamp) in self.lamps.iter().enumerate() {
            let d =
                back[0] * (lamp[0] + sway[0]) + back[1] * (lamp[1] + sway[1]) + back[2] * lamp[2];
            let (colour, gain, lo) = match n_lamp {
                0 => (col.key, white, 0.9),
                r => (col.rims[r - 1], coloured * self.glow, 0.8 - spread),
            };
            let patch = smoothstep(lo - wide, 0.985, d);
            for k in 0..3 {
                lamps[k] += colour[k] * gain * patch * patch * over[n_lamp];
            }
        }
        let fresnel = fifth(nv.max(0.0));
        let sky_up = 0.5 + 0.5 * n[2];
        let shut = 0.25 + 0.75 * open;
        let mut out: Rgb = [0.0; 3];
        let mut glowing: Rgb = [0.0; 3];
        for k in 0..3 {
            let ambient = (col.haze[k] * 1.5 + col.key[k] * 0.05) * sky_up * open;
            let room = col.haze[k] * 1.2 + col.key[k] * 0.02;
            let f = mirror[k] + (1.0 - mirror[k]) * fresnel;
            let matte = base[k] * (1.0 - metal) * (diffuse[k] + ambient);
            out[k] = matte + f * (shine[k] + (room + lamps[k] * lamp_gain) * shut);
        }

        // --- The light from the gaps (blocks) ---------------------------
        if self.style == Style::Blocks {
            let g = 2.4 * self.glow;
            if floor {
                let mid = 0.55 + 0.45 * (-spot.edge / self.gap).min(1.0);
                for k in 0..3 {
                    glowing[k] = col.glow[k] * g * mid * (0.35 + 0.65 * open);
                    out[k] += glowing[k];
                }
            } else if wall {
                // A wall is lit from below, less the further up.
                let reach = 5.0 * self.gap;
                let lift = 0.5 * (1.0 - z / (z * z + reach * reach).sqrt());
                for k in 0..3 {
                    let add = col.glow[k] * g * lift * (0.22 + 0.5 * mirror[k]);
                    out[k] += add;
                    glowing[k] = add * 0.6;
                }
            }
        }
        (out, glowing)
    }

    // -----------------------------------------------------------------------
    // Paper
    // -----------------------------------------------------------------------

    /// The lie of the land the paper is cut along at (x, y).
    fn lie(&self, x: f64, y: f64) -> f64 {
        let f = 1.15 / self.scale;
        let (ox, oy) = self.origin;
        self.noise.at(x * f + ox, y * f + oy) * 0.62
            + self
                .noise
                .at(x * f * 2.3 + ox + 50.0, y * f * 2.3 + oy + 50.0)
                * 0.2
    }

    /// How far inside layer `k` the point (x, y) is, where the land there
    /// is `lie`; below 0 outside. Every layer has waves of its own.
    fn inside(&self, k: usize, lie: f64, x: f64, y: f64) -> f64 {
        let f = 2.9 / self.scale;
        let (ox, oy) = self.origin;
        let kf = k as f64;
        let wave = self
            .noise
            .at(x * f + ox + kf * 17.3, y * f + oy + kf * 29.1)
            * 0.13;
        let level = -0.56 + 1.12 * (kf - 0.5) / (self.layers as f64 - 1.0);
        // In units of the picture's height, more or less.
        (lie + wave - level) * self.scale / 1.3
    }

    /// How far (x, y) is inside the edge of layer `k`, as a distance: the
    /// value of `inside` over how fast it changes there. Without that a
    /// layer that only nearly comes up through the one below, staying
    /// just under it over a wide patch, would count as an edge close by
    /// and cast a shadow with nothing there. Only told apart within
    /// `within` of the edge; further off it is the plain value.
    fn edge(&self, k: usize, lie: f64, x: f64, y: f64, within: f64) -> f64 {
        let d = self.inside(k, lie, x, y);
        if d.abs() >= 3.0 * within {
            return d;
        }
        let e = 0.0015;
        let dx = self.inside(k, self.lie(x + e, y), x + e, y) - d;
        let dy = self.inside(k, self.lie(x, y + e), x, y + e) - d;
        // A slope of more than 3 would bring a spot outside those bounds
        // within them, and make a step where the plain value takes over.
        let slope = ((dx * dx + dy * dy).sqrt() / e).clamp(1e-6, 3.0);
        d / slope
    }

    /// The colour of the paper at (x, y), y down from the top: its light,
    /// the part that glows, and how far below the top layer it is (0-1).
    fn paper(&self, x: f64, y: f64) -> (Rgb, Rgb, f64) {
        let top = self.layers - 1;
        let lie = self.lie(x, y);
        let mut k = top;
        let mut own = 1.0;
        while k > 0 {
            own = self.inside(k, lie, x, y);
            if own >= 0.0 {
                break;
            }
            k -= 1;
        }
        let deep = (top - k) as f64 / top as f64;
        // The light comes from the upper left; a layer above shades what
        // lies down and to the right of its edge.
        let (lx, ly) = (-0.6, -0.8);
        let apart = 0.011 * self.depth;
        let mut lit = 1.0;
        for j in k + 1..=top {
            let up = (j - k) as f64;
            let off = apart * up * 1.15;
            let (sx, sy) = (x + lx * off, y + ly * off);
            let soft = 0.0015 + 0.45 * off;
            let d = self.edge(j, self.lie(sx, sy), sx, sy, soft);
            lit *= 1.0 - 0.62 * smoothstep(-soft, soft, d);
            if j == k + 1 {
                // And it is dim all along the foot of the layer above.
                let foot = apart * 2.5;
                let near = self.edge(j, lie, x, y, foot);
                lit *= 1.0 - 0.3 * smoothstep(-foot, 0.0, near);
            }
        }
        let t = 1.0 - deep;
        let mut colour = pal(&self.col.paper, t * t * (3.0 - 2.0 * t) * 0.999);
        // The fibres of the paper.
        let grain = self.noise.at(x * 310.0, y * 310.0) * 0.5 + self.noise.at(x * 90.0, y * 37.0);
        let wash = 0.94
            + 0.1
                * self
                    .noise
                    .at(x * 0.8 + self.origin.1, y * 0.8 + self.origin.0);
        // The cut edge catches the light where it faces it.
        let mut edge = 0.0;
        if k > 0 && own < 0.004 {
            let e = 0.0015;
            let dx = self.inside(k, self.lie(x + e, y), x + e, y) - own;
            let dy = self.inside(k, self.lie(x, y + e), x, y + e) - own;
            let len = (dx * dx + dy * dy).sqrt().max(1e-9);
            // Out of the layer is down the slope.
            let facing = -(dx * lx + dy * ly) / len;
            edge = facing * (1.0 - own / 0.004) * 0.16;
        }
        let light = (wash * (1.0 + 0.022 * grain) + edge) * (0.2 + 0.8 * lit);
        // The light behind the paper: the bottom shines, and less of it
        // reaches each layer above.
        let behind = self.glow * deep * deep * deep;
        let mut glowing = [0.0; 3];
        for c in 0..3 {
            glowing[c] = self.col.glow[c] * behind * if k == 0 { 0.75 } else { 0.3 };
            colour[c] = colour[c] * light + glowing[c] * (0.35 + 0.65 * lit);
        }
        (colour, glowing, deep)
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Bytes kept per pixel while drawing: the colour, the part that glows, and
/// how blurred it is to be.
const KEPT: usize = 7;
/// Columns drawn at a time by one thread.
const BAND: usize = 8;

/// What shows in one sample of the picture: a point of the surface.
#[derive(Clone, Copy)]
struct Hit {
    /// Where on the ground, and how high.
    x: f64,
    y: f64,
    z: f64,
    /// How far from the eye.
    far: f64,
    /// Whether it is the side of a piece and not its top.
    wall: bool,
    spot: Spot,
}

/// The picture's size and how finely it is sampled.
#[derive(Clone, Copy)]
struct Frame {
    w: usize,
    h: usize,
    /// Samples per pixel, each way.
    fine: usize,
}

/// A colour for the screen from light: bright light rolls off instead of
/// clipping, and the result is as the eye expects it (gamma 2).
fn seen(light: f64) -> f64 {
    let x = light.max(0.0);
    (x * (1.0 + x / 9.0) / (1.0 + x)).min(1.0).sqrt()
}

impl Scene {
    /// Draw column `col` of the picture into `out` (top to bottom, [`KEPT`]
    /// bytes a pixel), with `sum` to add up in.
    fn column(
        &self,
        fr: Frame,
        col: usize,
        out: &mut [u8],
        sum: &mut [[f64; KEPT]],
        hits: &mut [Option<Hit>],
    ) {
        let fine = fr.fine;
        let rows = fr.h * fine;
        sum.fill([0.0; KEPT]);
        for sub in 0..fine {
            let x = (col as f64 + (sub as f64 + 0.5) / fine as f64) * self.aspect / fr.w as f64;
            if self.style == Style::Paper {
                for r in 0..rows {
                    let y = (r as f64 + 0.5) / rows as f64;
                    let (colour, glowing, deep) = self.paper(x, y);
                    let px = &mut sum[r / fine];
                    for c in 0..3 {
                        px[c] += seen(colour[c]);
                        px[3 + c] += seen(glowing[c]);
                    }
                    px[6] += 0.3 * deep;
                }
                continue;
            }
            let (a, b) = (self.a, self.b);
            // One step into the distance for every row of samples.
            let dv = 1.0 / (rows as f64 * a);
            let near = -self.zmax * b / a;
            let steps = ((1.0 / a - near) / dv).ceil() as usize + 1;
            let wall_from = dv * (a / b + 1.1 * self.steep) * 1.01;
            let seen_here = &mut hits[sub * rows..(sub + 1) * rows];
            let mut ring = Ring::default();
            let mut next = 0usize;
            let mut last = None;
            for i in 0..steps {
                if next >= rows {
                    break;
                }
                let v = near + i as f64 * dv;
                let (gx, gy) = self.ground(x, v);
                let spot = self.at(gx, gy, &mut ring);
                let top = (v * a + spot.z * b) * rows as f64;
                while next < rows && next as f64 + 0.5 <= top {
                    let s = (next as f64 + 0.5) / rows as f64;
                    let z = ((s - v * a) / b).clamp(0.0, spot.z);
                    let hit = Hit {
                        x: gx,
                        y: gy,
                        z,
                        far: v * b - z * a,
                        wall: spot.z - z > wall_from,
                        spot,
                    };
                    seen_here[next] = Some(hit);
                    last = Some(hit);
                    next += 1;
                }
            }
            // Rows the walk did not reach (only when a size is extreme)
            // show what the last one did.
            for slot in &mut seen_here[next..] {
                *slot = last;
            }
        }
        if self.style != Style::Paper {
            let px = 1.0 / fr.h as f64;
            let focus = 0.4 * self.b / self.a;
            let bevel = self.bevel();
            for (row, total) in sum.iter_mut().enumerate() {
                // The samples of this pixel, piece by piece: one piece is
                // lit the same all over a pixel.
                let first = (fr.h - 1 - row) * fine;
                let mut done = [false; 16];
                for n in 0..fine * fine {
                    if done[n] {
                        continue;
                    }
                    let Some(hit) = hits[(n / fine) * rows + first + n % fine] else {
                        continue;
                    };
                    let mut same = [0usize; 16];
                    let mut count = 0;
                    for m in n..fine * fine {
                        if let Some(other) = hits[(m / fine) * rows + first + m % fine]
                            && !done[m]
                            && other.spot.id == hit.spot.id
                            && other.wall == hit.wall
                            && (other.spot.edge < 0.0) == (hit.spot.edge < 0.0)
                            // The rim of a top faces another way than the
                            // rest of it: one sample of either would paint
                            // the whole pixel wrong, a dot here and there
                            // along the edge.
                            && (other.wall
                                || (other.spot.edge < bevel) == (hit.spot.edge < bevel))
                            && (self.style != Style::Facets
                                || (other.spot.gx.to_bits() == hit.spot.gx.to_bits()
                                    && other.spot.gy.to_bits() == hit.spot.gy.to_bits()))
                        {
                            done[m] = true;
                            same[count] = m;
                            count += 1;
                        }
                    }
                    let of = |m: usize| hits[(m / fine) * rows + first + m % fine].unwrap_or(hit);
                    let mid = of(same[count / 2]);
                    let sun = self.sun(&mid, px);
                    // Haze and blur grow with the distance.
                    let haze = 0.55 * smoothstep(0.25, 1.5, mid.far);
                    let weight = count as f64;
                    // Across the rim of a top the facing turns within a
                    // pixel, and with it what the metal mirrors: there
                    // every sample is lit by itself.
                    let rim = !mid.wall && (0.0..bevel).contains(&mid.spot.edge);
                    let (each, share) = if rim { (count, 1.0) } else { (1, weight) };
                    for &m in &same[..each] {
                        let at = if rim { of(m) } else { mid };
                        let (mut colour, glowing) = self.shade(&at, sun, px);
                        for c in 0..3 {
                            colour[c] += (self.col.haze[c] * 1.6 - colour[c]) * haze;
                            total[c] += seen(colour[c]) * share;
                            total[3 + c] += seen(glowing[c]) * share;
                        }
                    }
                    total[6] += ((mid.far - focus).abs() * 0.95).min(1.0) * weight;
                }
            }
        }
        let each = 255.0 / (fine * fine) as f64;
        for (row, (px, bytes)) in sum.iter().zip(out.as_chunks_mut::<KEPT>().0).enumerate() {
            // A slow change of colour would show as steps, 256 levels
            // being few: each pixel is rounded up or down by chance, and
            // the steps dissolve.
            let chance = place(0x5eed, col as i64, row as i64);
            for (n, (v, byte)) in px.iter().zip(bytes).enumerate() {
                let nudge = if n < 3 {
                    unit(chance, n as u64) - 0.5
                } else {
                    0.0
                };
                *byte = (v * each + nudge).round_ties_even().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Draw all columns on all cores: the picture column by column.
    fn draw(&self, fr: Frame, cancel: Cancel<'_>) -> Result<Vec<u8>, Cancelled> {
        let column = fr.h * KEPT;
        let mut out = vec![0u8; column * fr.w];
        let stop = AtomicBool::new(false);
        let bands = Mutex::new(out.chunks_mut(column * BAND).enumerate());
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut sum = vec![[0.0; KEPT]; fr.h];
                    let mut hits = vec![None; fr.h * fr.fine * fr.fine];
                    loop {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let Some((i, chunk)) =
                            bands.lock().unwrap_or_else(PoisonError::into_inner).next()
                        else {
                            return;
                        };
                        if cancel.check().is_err() {
                            stop.store(true, Ordering::Relaxed);
                            return;
                        }
                        for (n, one) in chunk.chunks_exact_mut(column).enumerate() {
                            self.column(fr, i * BAND + n, one, &mut sum, &mut hits);
                        }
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
/// The surface is the one of the full size, piece for piece, drawn smaller;
/// the blur and the grain are made at the small size. For previews.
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
    let (scene, palette) = Scene::new(p);
    cancel.check()?;
    let summary = Summary {
        palette,
        shared: p.shared,
        style: p.style,
        pieces: scene.count(),
    };
    cancel.check()?;
    let (w, h) = (out_w as usize, out_h as usize);
    // A small picture can afford more samples, and needs them.
    let fine = if h >= 1600 { 2 } else { 3 };
    let kept = scene.draw(Frame { w, h, fine }, cancel)?;

    // From columns to rows, and apart: colour, glow and blur.
    let mut colour = vec![0u8; w * h * 3];
    let mut glowing = vec![0u8; w * h * 3];
    let mut blur = vec![0u8; w * h];
    for (x, column) in kept.chunks_exact(h * KEPT).enumerate() {
        for (y, px) in column.as_chunks::<KEPT>().0.iter().enumerate() {
            let at = y * w + x;
            colour[at * 3..at * 3 + 3].copy_from_slice(&px[..3]);
            glowing[at * 3..at * 3 + 3].copy_from_slice(&px[3..6]);
            blur[at] = px[6];
        }
    }
    drop(kept);
    cancel.check()?;

    let so = f64::from(out_h) / 1080.0;
    let img = pil::from_bytes("RGB", out_w, out_h, &colour);
    drop(colour);
    // --- Out of focus where it is far from the middle distance ------------
    let (quarter_w, quarter_h) = ((out_w / 4).max(1), (out_h / 4).max(1));
    let soft = |src: &Image, radius: f64| {
        let small = pil::resize(src, quarter_w, quarter_h, Resample::Bilinear);
        pil::resize(
            &pil::gaussian_blur(&small, radius * so / 4.0),
            out_w,
            out_h,
            Resample::Bicubic,
        )
    };
    let blur = pil::from_l(out_w, out_h, &blur);
    let blur = pil::gaussian_blur(&blur, 1.5 * so);
    let a_little = pil::gaussian_blur(&img, 1.6 * so);
    let img = pil::composite(
        &a_little,
        &img,
        &pil::point(&blur, |v| (f64::from(v) - 40.0) * 3.2),
    );
    drop(a_little);
    let a_lot = soft(&img, 5.0);
    let img = pil::composite(
        &a_lot,
        &img,
        &pil::point(&blur, |v| (f64::from(v) - 120.0) * 2.6),
    );
    drop(a_lot);
    cancel.check()?;

    // --- The glow spreads ---------------------------------------------------
    let glow_img = pil::from_bytes("RGB", out_w, out_h, &glowing);
    drop(glowing);
    let tight = pil::point(&soft(&glow_img, 5.0), |v| f64::from(v) * 0.55);
    let wide = pil::point(&soft(&glow_img, 22.0), |v| f64::from(v) * 0.7);
    let img = pil::screen(&img, &pil::screen(&wide, &tight));
    drop(glow_img);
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
            let (_, summary) = render(&small(seed, Style::Blocks), &Cancel::NEVER).unwrap();
            assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let shared = Params {
            shared: palettes::shared("copper"),
            ..small(3, Style::Blocks)
        };
        let (a, sa) = render(&small(3, Style::Blocks), &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!((sa.palette, sa.pieces), (sb.palette, sb.pieces));
        assert!(sb.to_string().starts_with("copper, "));
    }

    #[test]
    fn names_round_trip() {
        for &p in Palette::ALL {
            assert_eq!(Palette::from_name(p.name()), Some(p));
        }
        for &s in Style::ALL {
            assert_eq!(Style::from_name(s.name()), Some(s));
        }
        assert_eq!(Palette::from_name("rust"), None);
        assert_eq!(Style::from_name("bricks"), None);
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
    fn a_draft_has_the_asked_width_and_the_same_pieces() {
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
            assert!(full.pieces > 3, "{style:?}: {full}");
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
    fn a_summary_names_its_pieces() {
        let summary = Summary {
            palette: Palette::Ember,
            shared: None,
            style: Style::Hex,
            pieces: 357,
        };
        assert_eq!(summary.to_string(), "ember, 357 tiles");
    }

    /// The short way to the pieces is the long way: the table holds what
    /// working a piece out gives, also beyond its edges.
    #[test]
    fn the_table_holds_what_is_worked_out() {
        for &style in Style::ALL {
            if style == Style::Paper {
                continue;
            }
            let (scene, _) = Scene::new(&small(3, style));
            let t = &scene.table;
            assert!(!t.pieces.is_empty());
            for (i, j) in [
                (t.i0, t.j0),
                (t.i0 + t.w - 1, t.j0 + t.h - 1),
                (t.i0 - 3, t.j0 + 1),
                (t.i0 + t.w + 2, t.j0 + t.h + 2),
            ] {
                let (a, b) = (scene.piece(i, j), scene.make(i, j));
                assert_eq!((a.id, a.x, a.y, a.h), (b.id, b.x, b.y, b.h));
            }
        }
    }

    /// A point just above a block is in the light unless something taller
    /// stands between it and the lamp: over the tallest block of all
    /// nothing does.
    #[test]
    fn the_top_of_the_tallest_block_is_lit() {
        let (scene, _) = Scene::new(&small(3, Style::Blocks));
        let tallest = scene
            .table
            .pieces
            .iter()
            .copied()
            .max_by(|a, b| a.h.total_cmp(&b.h))
            .unwrap();
        let lit = scene.sunlit(tallest.x, tallest.y, tallest.h, tallest.id, 1e-4);
        assert!((lit - 1.0).abs() < 1e-12, "{lit}");
        // And at the bottom of the gap beside a block it is dark.
        let low = scene.sunlit(
            tallest.x + 0.5 * scene.cell,
            tallest.y + 0.5 * scene.cell,
            0.0,
            0,
            1e-4,
        );
        assert!(low < 1e-12, "{low}");
    }
}
