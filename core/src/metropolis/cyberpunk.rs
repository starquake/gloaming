//! Metropolis as a cyberpunk city.
//!
//! The plan of the city is the one of [`super`], and what drives, flies and
//! sails in it. The buildings are drawn anew, with worn walls, signs and
//! machinery on the roofs, and the light is worked out instead of painted:
//!
//! 1. Every shape is kept in a [`List`] with its place in the city.
//! 2. What gives light puts it into a grid of the air between the
//!    buildings, where it spreads, turned back by the walls ([`Air`]).
//! 3. Every pixel is painted from the list and lit by the air in front of
//!    it, and seen through the fog between it and us, which shines with the
//!    same light.
//!
//! Along the line of sight a place moves as much along u as along v and up,
//! so in a grid with cells as high as wide the fog in front of every cell
//! is the fog in front of the next one on the diagonal, and its own.

use super::{
    City, Colours, Dice, FLOOR, Fill, Hour, Lot, Painter, Pt, TALLEST, Use, View, add, mix, scale,
    unit,
};
use crate::pil::{self, Image};
use crate::pymath::{Rgb, hexc, lerp_col, smoothstep};
use crate::{Cancel, Cancelled};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// Someone in a robe: half as wide as this, from the top to the foot.
const ROBE: [f64; 24] = [
    0.18, 0.26, 0.28, 0.24, 0.10, 0.55, 0.62, 0.60, 0.52, 0.46, 0.42, 0.40, 0.36, 0.44, 0.50, 0.54,
    0.58, 0.62, 0.66, 0.70, 0.74, 0.78, 0.82, 0.86,
];

/// The other figures the holograms show, row by row.
const FIGURES: [&[&str]; 3] = [
    &[
        "...#........#...",
        "..###......###..",
        "..####....####..",
        "..############..",
        ".##############.",
        ".###..####..###.",
        ".###..####..###.",
        ".##############.",
        ".######..######.",
        "..############..",
        "...##########...",
        "..############..",
        ".##############.",
        "################",
        "################",
        "################",
        ".##############.",
        ".###.######.###.",
    ],
    &[
        ".....##.....",
        "....####....",
        "...######...",
        "...######...",
        "..########..",
        ".##########.",
        "###.####.###",
        "##..####..##",
        "....####....",
        "...######...",
        "...######...",
        "....####....",
        "....####....",
        ".....##.....",
        "....####....",
        "...##..##...",
        "..##....##..",
        ".##......##.",
    ],
    &[
        "...########...",
        "..##########..",
        ".############.",
        ".############.",
        ".##..####..##.",
        ".#....##....#.",
        ".##..####..##.",
        ".#####..#####.",
        "..####..####..",
        "...########...",
        "...#.#..#.#...",
        "....######....",
    ],
];

/// What the walls are made of, as they look by day, and how many of a
/// hundred buildings are of it: concrete, dark glass, black steel, rust and
/// teal paint.
const MATERIALS: [(usize, Rgb); 5] = [
    (35, [0.62, 0.60, 0.56]),
    (30, [0.16, 0.22, 0.28]),
    (15, [0.18, 0.18, 0.20]),
    (10, [0.45, 0.30, 0.24]),
    (10, [0.25, 0.38, 0.40]),
];

/// Which way a surface faces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Face {
    #[default]
    Ground,
    Roof,
    /// A wall on the left, which faces along v.
    Left,
    /// A wall on the right, which faces along u.
    Right,
    /// Something in the air, or too small to have a side.
    Air,
}

/// Where a shape is: its height at its first corner, how much higher it is
/// at the far end of its second side, and which way it faces.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Depth {
    face: Face,
    z: f64,
    rise: f64,
}

impl Depth {
    pub(super) fn ground() -> Depth {
        Depth::default()
    }

    pub(super) fn flat(face: Face, z: f64) -> Depth {
        Depth { face, z, rise: 0.0 }
    }

    pub(super) fn wall(face: Face, z0: f64, z1: f64) -> Depth {
        Depth {
            face,
            z: z0,
            rise: z1 - z0,
        }
    }
}

/// One shape: a parallelogram as `Canvas::para` works it out.
#[derive(Clone, Copy, Debug)]
struct Quad {
    p: Pt,
    na: Pt,
    wa: f64,
    nb: Pt,
    wb: f64,
    /// The pixels it can touch: x from, x to, y from, y to.
    span: [u32; 4],
    from: [f32; 3],
    to: [f32; 3],
    /// How strongly it shines; 0 for a surface.
    power: f32,
    alpha: f32,
    wet: f32,
    depth: Depth,
    /// Up in the air, where wet ground does not mirror it.
    aloft: bool,
}

/// The largest screen: the building it is on, by its lot, which part of it,
/// which wall, and its place there: along it, up, and how wide and high.
#[derive(Clone, Copy, Debug)]
struct Hero {
    lot: Site,
    part: usize,
    right: bool,
    place: (f64, f64, f64, f64),
}

/// What stands on a roof: one thing at most.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Crest {
    Plain,
    Crown,
    Pad,
    Greenhouse,
    /// A hologram, the first, second or third of the picture.
    Hologram(usize),
}

/// A solid part of the city, which light does not pass.
#[derive(Clone, Copy, Debug)]
struct Solid {
    u0: f64,
    v0: f64,
    u1: f64,
    v1: f64,
    z0: f64,
    z1: f64,
}

/// The shapes of a picture, from the back to the front.
#[derive(Debug)]
pub(super) struct List {
    w: u32,
    h: u32,
    step: f64,
    quads: Vec<Quad>,
    solids: Vec<Solid>,
    /// How strongly the lights drawn now shine.
    power: f64,
    pub(super) aloft: bool,
    /// How dark what the classic city draws is made: its cranes, containers
    /// and trees keep their shapes here.
    tone: f64,
    /// Where the largest screen of the picture is.
    hero: Option<Hero>,
    /// On which parts of which buildings holograms stand.
    figures: Vec<Part>,
    /// Steam: where it comes out, how high it goes and how thick it is.
    steam: Vec<([f64; 3], f64, f64)>,
    /// Added to the noise behind [`intensity`], so that every picture has a
    /// bright quarter in sight, and none only bright ones.
    lift: f64,
}

/// The corner of a lot, which names it.
type Site = (i64, i64);

/// A part of the building on a lot, counted from the ground.
type Part = (Site, usize);

fn floats(c: Rgb) -> [f32; 3] {
    c.map(|v| v as f32)
}

/// A colour as an amount of light.
fn linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| v * v)
}

impl List {
    pub(super) fn new(w: u32, h: u32, step: f64) -> List {
        List {
            w,
            h,
            step,
            quads: Vec::new(),
            solids: Vec::new(),
            power: 1.0,
            aloft: false,
            lift: 0.0,
            tone: 1.0,
            hero: None,
            figures: Vec::new(),
            steam: Vec::new(),
        }
    }

    /// Look how bright the quarters in sight are, and set them right.
    pub(super) fn lift(&mut self, city: &City, across: f64, down: f64) {
        let (mut most, mut bright, mut all) = (0.0f64, 0usize, 0usize);
        let mut s = 2.0;
        while s < down {
            let mut d = 2.0;
            while d < across {
                let n = mood(city, (s + d) / 2.0, (s - d) / 2.0);
                most = most.max(n);
                bright += usize::from(n > 0.62);
                all += 1;
                d += 4.0;
            }
            s += 4.0;
        }
        self.lift = (0.74 - most).max(0.0);
        if bright * 10 > all * 4 {
            self.lift = -0.05;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn add(
        &mut self,
        p: Pt,
        a: Pt,
        b: Pt,
        (na, wa): (Pt, f64),
        (nb, wb): (Pt, f64),
        fill: &Fill,
        wet: f64,
        depth: &Depth,
    ) {
        let xs = [p.0, p.0 + a.0, p.0 + b.0, p.0 + a.0 + b.0];
        let ys = [p.1, p.1 + a.1, p.1 + b.1, p.1 + a.1 + b.1];
        let low = |of: [f64; 4]| of.into_iter().fold(f64::INFINITY, f64::min) - 1.0;
        let high = |of: [f64; 4]| of.into_iter().fold(f64::NEG_INFINITY, f64::max) + 1.0;
        // Shapes well out of sight still light what is in sight.
        let far = 6.0 * self.step;
        let (w, h) = (f64::from(self.w), f64::from(self.h));
        if high(xs) < -far
            || high(ys) < -far
            || low(xs) >= w + far
            || low(ys) >= h + 30.0 * self.step
        {
            return;
        }
        let seen = high(xs) >= 0.0 && high(ys) >= 0.0 && low(xs) < w && low(ys) < h;
        if !seen && fill.emit <= 0.0 {
            return;
        }
        let span = if seen {
            [
                low(xs).max(0.0) as u32,
                (high(xs) as u32).min(self.w - 1),
                low(ys).max(0.0) as u32,
                (high(ys) as u32).min(self.h - 1),
            ]
        } else {
            [1, 0, 1, 0]
        };
        let tone = if fill.emit > 0.0 || depth.face == Face::Ground {
            1.0
        } else {
            self.tone
        };
        self.quads.push(Quad {
            p,
            na,
            wa,
            nb,
            wb,
            span,
            from: floats(scale(fill.from, tone)),
            to: floats(scale(fill.to, tone)),
            power: (fill.emit * self.power) as f32,
            alpha: fill.alpha as f32,
            wet: wet as f32,
            depth: *depth,
            aloft: self.aloft,
        });
    }
}

/// What the light is worked out from, besides the shapes.
pub(super) struct Scene<'a> {
    pub(super) city: &'a City,
    pub(super) colours: &'a Colours,
    pub(super) hour: &'a Hour,
    pub(super) glow: f64,
    pub(super) rain: f64,
    pub(super) fog: f64,
    /// The sums and the differences of the places in sight.
    pub(super) sums: (i64, i64),
    pub(super) diffs: (i64, i64),
}

/// Split `data` into chunks and work on them on all cores.
fn on_all<T: Send>(
    chunks: impl Iterator<Item = T> + Send,
    cancel: Cancel<'_>,
    work: impl Fn(usize, T) + Sync,
) -> Result<(), Cancelled> {
    let stop = AtomicBool::new(false);
    let chunks = Mutex::new(chunks.enumerate());
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let next = chunks.lock().unwrap_or_else(PoisonError::into_inner).next();
                    let Some((n, chunk)) = next else { return };
                    if cancel.check().is_err() {
                        stop.store(true, Ordering::Relaxed);
                        return;
                    }
                    work(n, chunk);
                }
            });
        }
    });
    if stop.load(Ordering::Relaxed) {
        return Err(Cancelled);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The mood of a place
// ---------------------------------------------------------------------------

/// How bright a quarter is, 0.12-1: most are dark, a few are alight.
fn intensity(city: &City, u: f64, v: f64, lift: f64) -> f64 {
    0.12 + 0.88 * smoothstep(0.46, 0.76, mood(city, u, v) + lift)
}

/// The noise behind it.
fn mood(city: &City, u: f64, v: f64) -> f64 {
    city.noise(u, v, 15.0, 71) * 0.8 + city.noise(u, v, 6.0, 72) * 0.2
}

/// The two neon colours of a quarter, by their number.
fn hues(city: &City, u: f64, v: f64, count: usize) -> (usize, usize) {
    let n = city.noise(u, v, 26.0, 73);
    // The noise keeps to the middle: spread it over the colours.
    let first = ((smoothstep(0.2, 0.8, n) * count as f64) as usize).min(count - 1);
    (first, (first + 1) % count)
}

/// The common neon of a quarter.
pub(super) fn quarter_neon(city: &City, c: &Colours, u: f64, v: f64) -> Rgb {
    c.neon[hues(city, u, v, c.neon.len()).0]
}

/// A light of the quarter: mostly its own neon, some of the second, some
/// the warm light of windows.
fn quarter_light(city: &City, c: &Colours, u: f64, v: f64, roll: f64) -> Rgb {
    let (first, second) = hues(city, u, v, c.neon.len());
    if roll < 0.6 {
        c.neon[first]
    } else if roll < 0.85 {
        c.neon[second]
    } else {
        c.windows[0]
    }
}

// ---------------------------------------------------------------------------
// The light in the air
// ---------------------------------------------------------------------------

/// Cells per step, each way and up.
const CELLS: f64 = 2.0;
/// How often the light passes from every cell to the next.
const ROUNDS: usize = 34;
/// What stays of the light on its way through a cell.
const KEEP: f32 = 0.965;
/// What a wall gives back of the light that meets it.
const BACK: f32 = 0.55;

/// Which cells there are. The view looks along the diagonal, so what it
/// shows is a band across the square of city around it: of every row only
/// the cells in the band are kept.
struct Band {
    nu: usize,
    nv: usize,
    /// The cells kept of every row.
    wide: usize,
    /// The first of them, for each row.
    first: Vec<usize>,
}

impl Band {
    /// The band of the cells `(i, j)` whose sum and whose difference
    /// `i - j` lie in these ranges, of a square of `nu` by `nv`.
    fn new(nu: usize, nv: usize, sums: (i64, i64), diffs: (i64, i64)) -> Band {
        let last = nu as i64;
        let ends: Vec<(i64, i64)> = (0..nv as i64)
            .map(|j| {
                let from = (sums.0 - j).max(diffs.0 + j).clamp(0, last - 1);
                let to = (sums.1 - j).min(diffs.1 + j).clamp(from, last - 1) + 1;
                (from, to)
            })
            .collect();
        let wide = ends.iter().map(|(a, b)| b - a).max().unwrap_or(1);
        Band {
            nu,
            nv,
            wide: wide as usize,
            // As far as the row is long enough for it.
            first: ends
                .iter()
                .map(|(a, _)| (*a).min(last - wide) as usize)
                .collect(),
        }
    }

    /// How many cells a layer has.
    fn layer(&self) -> usize {
        self.wide * self.nv
    }

    /// Where in a layer a cell is, if it is in the band.
    fn at(&self, i: usize, j: usize) -> Option<usize> {
        let first = *self.first.get(j)?;
        (i >= first && i < first + self.wide).then(|| j * self.wide + i - first)
    }

    /// Every cell of a layer, in order, by its place in the city's square.
    fn cells(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.first
            .iter()
            .enumerate()
            .flat_map(|(j, &first)| (first..first + self.wide).map(move |i| (i, j)))
    }
}

/// The air of the city, cut into cells.
struct Air {
    /// The place of the first cell.
    u0: f64,
    v0: f64,
    band: Band,
    nz: usize,
    /// 1 for air, 0 for a wall.
    open: Vec<f32>,
    /// The light there is in every cell.
    light: Vec<[f32; 3]>,
    /// The fog in front of every cell: its light, and what it lets through.
    fog: Vec<[f32; 4]>,
    /// How much of the sun reaches every cell; empty at night.
    sun: Vec<f32>,
}

impl Air {
    fn at(&self, i: usize, j: usize, k: usize) -> Option<usize> {
        let at = self.band.at(i, j)?;
        (k < self.nz).then(|| k * self.band.layer() + at)
    }

    fn cell(&self, u: f64, v: f64, z: f64) -> Option<usize> {
        let (i, j, k) = (
            ((u - self.u0) * CELLS).floor(),
            ((v - self.v0) * CELLS).floor(),
            (z * CELLS).floor(),
        );
        if i < 0.0 || j < 0.0 || k < 0.0 {
            return None;
        }
        self.at(i as usize, j as usize, k as usize)
    }

    fn new(list: &List, sc: &Scene<'_>, cancel: Cancel<'_>) -> Result<Air, Cancelled> {
        let (s, d) = (sc.sums, sc.diffs);
        let u0 = (s.0 + d.0).div_euclid(2) - 3;
        let u1 = (s.1 + d.1).div_euclid(2) + 4;
        let v0 = (s.0 - d.1).div_euclid(2) - 3;
        let v1 = (s.1 - d.0).div_euclid(2) + 4;
        let nu = ((u1 - u0) as f64 * CELLS) as usize;
        let nv = ((v1 - v0) as f64 * CELLS) as usize;
        let nz = ((TALLEST + 2.0) * CELLS) as usize;
        // The light of what stands just outside of the view falls into it.
        let cells = |(from, to): (i64, i64), first: i64| {
            let of = |x: i64| ((x - first) as f64 * CELLS) as i64;
            (of(from - 6), of(to + 7))
        };
        let band = Band::new(nu, nv, cells(s, u0 + v0), cells(d, u0 - v0));
        let count = band.layer() * nz;
        let mut air = Air {
            u0: u0 as f64,
            v0: v0 as f64,
            band,
            nz,
            open: vec![1.0; count],
            light: Vec::new(),
            fog: Vec::new(),
            sun: Vec::new(),
        };
        // The buildings, and how high the city stands around every place.
        let mut tall = vec![0.0f64; nu * nv];
        for b in &list.solids {
            let first = |x: f64, from: f64| ((x - from) * CELLS - 0.5).ceil().max(0.0) as usize;
            let (i0, i1) = (first(b.u0, air.u0), first(b.u1, air.u0).min(nu));
            let (j0, j1) = (first(b.v0, air.v0), first(b.v1, air.v0).min(nv));
            let (k0, k1) = (first(b.z0, 0.0), first(b.z1, 0.0).min(nz));
            for j in j0..j1 {
                for i in i0..i1 {
                    for k in k0..k1 {
                        if let Some(at) = air.at(i, j, k) {
                            air.open[at] = 0.0;
                        }
                    }
                    tall[j * nu + i] = tall[j * nu + i].max(b.z1);
                }
            }
        }
        let mut around = blurred(&tall, nu, nv, (2.5 * CELLS) as usize);
        for j in 0..nv {
            for i in 0..nu {
                let (u, v) = (
                    u0 + (i as f64 / CELLS) as i64,
                    v0 + (j as f64 / CELLS) as i64,
                );
                if sc.city.water(u, v) {
                    around[j * nu + i] = 0.0;
                }
            }
        }
        cancel.check()?;

        // --- What gives light ---
        let mut source = vec![[0.0f32; 3]; count];
        // The streets: the shops and lamps too small to be drawn, up to
        // where the fog ends.
        let lamp = lamps(sc.hour);
        for (n, (i, j)) in air.band.cells().enumerate() {
            let (u, v) = (
                air.u0 + (i as f64 + 0.5) / CELLS,
                air.v0 + (j as f64 + 0.5) / CELLS,
            );
            let (iu, iv) = (u.floor() as i64, v.floor() as i64);
            if !sc.city.street(iu, iv) || sc.city.water(iu, iv) {
                continue;
            }
            let level = fog_top(around[j * nu + i]);
            let roll = unit(mix(sc.city.seed ^ 0x51, iu, iv));
            let bright = intensity(sc.city, u, v, list.lift);
            let colour = linear(floats(quarter_light(sc.city, sc.colours, u, v, roll)));
            let much = (0.5 * bright * bright * lamp) as f32;
            for k in 0..nz {
                let up = (k as f64 + 0.5) / CELLS / level;
                if up >= 1.0 {
                    break;
                }
                let here = much * ((1.0 - up) * (1.0 - up)) as f32;
                let at = k * air.band.layer() + n;
                for c in 0..3 {
                    source[at][c] += colour[c] * here;
                }
            }
        }
        // Every light that is drawn.
        let size = (list.step * list.step) as f32;
        for q in &list.quads {
            if q.power <= 0.0 {
                continue;
            }
            // Its middle: half way over both of its sides.
            let (ma, mb) = (q.wa / 2.0, q.wb / 2.0);
            // na and nb are unit normals: solve for the place at (ma, mb).
            let det = q.na.0 * q.nb.1 - q.na.1 * q.nb.0;
            if det.abs() < 1e-6 {
                continue;
            }
            let x = q.p.0 + (ma * q.nb.1 - mb * q.na.1) / det;
            let y = q.p.1 + (mb * q.na.0 - ma * q.nb.0) / det;
            let area = ((q.wa * q.wb / det).abs() as f32) / size;
            let rise = q.depth.rise;
            // A tall one is shared out over its height.
            let parts = ((rise * CELLS).ceil() as usize).max(1);
            let much = q.power * q.alpha * area * lamp as f32 * 5.0 / parts as f32;
            let colour = linear([0, 1, 2].map(|c| (q.from[c] + q.to[c]) / 2.0));
            for part in 0..parts {
                let t = (part as f64 + 0.5) / parts as f64 - 0.5;
                let z = q.depth.z + rise * (0.5 + t);
                let y = y - rise * t * list.step;
                let place = place(x, y, z, list.step);
                let (u, v, z) = in_front(place, q.depth.face, 0.3);
                if let Some(at) = air.cell(u, v, z)
                    && air.open[at] > 0.0
                {
                    for c in 0..3 {
                        source[at][c] += colour[c] * much;
                    }
                }
            }
        }
        // Steam comes out warm and lit from below.
        for (at, _, dense) in &list.steam {
            let colour = linear(floats(quarter_light(
                sc.city, sc.colours, at[0], at[1], 0.0,
            )));
            if let Some(at) = air.cell(at[0], at[1], at[2])
                && air.open[at] > 0.0
            {
                for c in 0..3 {
                    source[at][c] += colour[c] * (0.22 * dense * lamp) as f32;
                }
            }
        }
        cancel.check()?;
        air.spread(&source, cancel)?;
        if sc.hour.day > 0.0 {
            air.shine(sunward(sc.hour.sun));
        }
        air.settle(sc, &around, &list.steam);
        cancel.check()?;
        Ok(air)
    }

    /// The light passes from cell to cell. Every round works from the last
    /// one, so the order in which the cells are done does not matter.
    fn spread(&mut self, source: &[[f32; 3]], cancel: Cancel<'_>) -> Result<(), Cancelled> {
        let (band, nz) = (&self.band, self.nz);
        let layer = band.layer();
        let mut now = source.to_vec();
        let mut next = vec![[0.0f32; 3]; now.len()];
        let open = &self.open;
        for _ in 0..ROUNDS {
            let was = &now;
            on_all(next.chunks_mut(layer), cancel, |k, out| {
                for (n, (i, j)) in band.cells().enumerate() {
                    let at = k * layer + n;
                    if open[at] == 0.0 {
                        out[n] = [0.0; 3];
                        continue;
                    }
                    let mut sum = [0.0f32; 3];
                    let mut walls = 0.0f32;
                    let mut from = |m: Option<usize>| {
                        if let Some(m) = m {
                            walls += 1.0 - open[m];
                            for c in 0..3 {
                                sum[c] += was[m][c];
                            }
                        }
                    };
                    let beside = |n: usize| k * layer + n;
                    let first = i == band.first[j];
                    let last = i + 1 == band.first[j] + band.wide;
                    from((!first).then(|| at - 1));
                    from((!last).then(|| at + 1));
                    from(j.checked_sub(1).and_then(|j| band.at(i, j)).map(beside));
                    from(band.at(i, j + 1).map(beside));
                    from((k > 0).then(|| at - layer));
                    from((k + 1 < nz).then(|| at + layer));
                    // The ground is a wall too.
                    if k == 0 {
                        walls += 1.0;
                    }
                    for c in 0..3 {
                        out[n][c] =
                            source[at][c] + KEEP * (sum[c] + BACK * walls * was[at][c]) / 6.0;
                    }
                }
            })?;
            std::mem::swap(&mut now, &mut next);
        }
        self.light = now;
        Ok(())
    }

    /// Where the sun shines, from the top down: a cell has what the place
    /// above it towards the sun has.
    fn shine(&mut self, (u, v, z): (f64, f64, f64)) {
        let (band, nz) = (&self.band, self.nz);
        let (du, dv) = ((u / z) as f32, (v / z) as f32);
        self.sun = vec![1.0; self.open.len()];
        let layer = band.layer();
        // Between the cells of a layer: how much of it is air, and how much
        // sun that air has. Past the band nothing stands. What is wall does
        // not count as shade, or the shade would creep out of every wall.
        let between = |sun: &[f32], open: &[f32], x: f32, y: f32| {
            if x < 0.0 || y < 0.0 {
                return (1.0, 1.0);
            }
            let (i, j) = (x as usize, y as usize);
            let (fx, fy) = (x - i as f32, y - j as f32);
            let (mut air, mut lit) = (0.0f32, 0.0f32);
            for (n, w) in [
                (band.at(i, j), (1.0 - fx) * (1.0 - fy)),
                (band.at(i + 1, j), fx * (1.0 - fy)),
                (band.at(i, j + 1), (1.0 - fx) * fy),
                (band.at(i + 1, j + 1), fx * fy),
            ] {
                let (open, sun) = n.map_or((1.0, 1.0), |n| (open[n], sun[n]));
                air += w * open;
                lit += w * open * sun;
            }
            (air, if air > 0.0 { lit / air } else { 0.0 })
        };
        let passes = |air: f32| ((air - 0.35) / 0.3).clamp(0.0, 1.0);
        for k in (0..nz - 1).rev() {
            let (below, above) = self.sun.split_at_mut((k + 1) * layer);
            let above = &above[..layer];
            let here = &self.open[k * layer..(k + 1) * layer];
            let over = &self.open[(k + 1) * layer..(k + 2) * layer];
            for (at, (i, j)) in band.cells().enumerate() {
                if here[at] == 0.0 {
                    below[k * layer + at] = 0.0;
                    continue;
                }
                let (x, y) = (i as f32, j as f32);
                let (air, sun) = between(above, over, x + du, y + dv);
                let (half, _) = between(here, here, x + du * 0.5, y + dv * 0.5);
                below[k * layer + at] = sun * passes(air) * passes(half);
            }
        }
    }

    /// The fog in front of every cell, from the top down.
    fn settle(&mut self, sc: &Scene<'_>, around: &[f64], steam: &[([f64; 3], f64, f64)]) {
        let layer = self.band.layer();
        let thick = 0.13 * (1.0 + 0.9 * sc.fog + 0.35 * sc.rain);
        // By day the smog has the sky and the sun in it.
        let day = sc.hour.day as f32;
        let (sky, sun) = daylight(sc.hour, sc.rain);
        // Thin at noon, thicker and orange when the sun is low.
        let warm = sc.hour.warm;
        let smog = 1.0 - day * (0.67 - 0.385 * warm as f32);
        let amber = linear(floats(lerp_col(
            lerp_col([0.80, 0.78, 0.72], [0.95, 0.52, 0.28], warm),
            sc.colours.neon[0],
            0.08,
        )));
        self.fog = vec![[0.0, 0.0, 0.0, 1.0]; self.light.len()];
        let mut more = vec![0.0f32; self.light.len()];
        for ([u, v, z], high, dense) in steam {
            let steps = (high * CELLS) as usize;
            for n in 0..steps {
                let t = n as f64 / steps as f64;
                // It leans with the wind, spreads and thins out.
                let (u, v) = (u + 0.5 * t * high * 0.4, v - 0.2 * t * high * 0.4);
                let r = 0.3 + 0.5 * t;
                for (du, dv, part) in [
                    (0.0, 0.0, 1.0),
                    (r, 0.0, 0.45),
                    (-r, 0.0, 0.45),
                    (0.0, r, 0.45),
                    (0.0, -r, 0.45),
                ] {
                    if let Some(at) = self.cell(u + du, v + dv, z + n as f64 / CELLS) {
                        more[at] += (dense * part * (1.0 - t)) as f32;
                    }
                }
            }
        }
        for k in (0..self.nz).rev() {
            for (n, (i, j)) in self.band.cells().enumerate() {
                let at = k * layer + n;
                let front = self
                    .at(i + 1, j + 1, k + 1)
                    .map_or([0.0, 0.0, 0.0, 1.0], |front| self.fog[front]);
                let z = (k as f64 + 0.5) / CELLS;
                let level = fog_top(around[j * self.band.nu + i]);
                let low = 1.0 - smoothstep(0.25 * level, 1.25 * level, z);
                let dense = ((thick * (low + 0.045)) as f32 * smog + more[at]).min(0.9);
                let through = 1.0 - dense * 0.35;
                let mut l = self.light[at];
                if day > 0.0 {
                    for c in 0..3 {
                        l[c] += day * amber[c] * (sky[c] + 0.13 * sun[c] * self.sun[at]);
                    }
                }
                self.fog[at] = [
                    l[0] * dense + through * front[0],
                    l[1] * dense + through * front[1],
                    l[2] * dense + through * front[2],
                    through * front[3],
                ];
            }
        }
    }

    /// The light and the fog at a place, between the cells around it that
    /// are air.
    fn look(&self, (u, v, z): (f64, f64, f64)) -> Option<Seen> {
        let x = (((u - self.u0) * CELLS - 0.5).max(0.0) as f32).min(self.band.nu as f32 - 1.001);
        let y = (((v - self.v0) * CELLS - 0.5).max(0.0) as f32).min(self.band.nv as f32 - 1.001);
        let k = ((z * CELLS - 0.5).max(0.0) as f32).min(self.nz as f32 - 1.001);
        let (i0, j0, k0) = (x as usize, y as usize, k as usize);
        let (fx, fy, fk) = (x - i0 as f32, y - j0 as f32, k - k0 as f32);
        let mut light = [0.0f32; 3];
        let mut fog = [0.0f32; 4];
        let mut all = 0.0f32;
        let mut sun = 0.0f32;
        for (dk, wk) in [(0, 1.0 - fk), (1, fk)] {
            for (dj, wj) in [(0, 1.0 - fy), (1, fy)] {
                for (di, wi) in [(0, 1.0 - fx), (1, fx)] {
                    let Some(at) = self.at(i0 + di, j0 + dj, k0 + dk) else {
                        continue;
                    };
                    let part = wk * wj * wi * self.open[at];
                    if part > 0.0 {
                        all += part;
                        sun += part * self.sun.get(at).copied().unwrap_or(0.0);
                        for c in 0..3 {
                            light[c] += part * self.light[at][c];
                        }
                        for c in 0..4 {
                            fog[c] += part * self.fog[at][c];
                        }
                    }
                }
            }
        }
        (all > 1e-3).then(|| Seen {
            light: light.map(|v| v / all),
            fog: fog.map(|v| v / all),
            sun: sun / all,
        })
    }

    /// [`Air::look`], and in a gap too narrow for a cell the first air
    /// towards us, of whose light only a part falls in.
    fn seen_from(&self, (u, v, z): (f64, f64, f64)) -> Seen {
        for n in 0..12 {
            let on = f64::from(n) / CELLS;
            if let Some(mut seen) = self.look((u + on, v + on, z + on)) {
                let part = 1.0 / (1.0 + 1.2 * n as f32);
                seen.light = seen.light.map(|l| l * part);
                seen.sun *= part;
                return seen;
            }
        }
        Seen {
            light: [0.0; 3],
            fog: [0.0, 0.0, 0.0, 1.0],
            sun: 0.0,
        }
    }
}

/// What the air at a place has: its light, the fog before it, and the sun.
struct Seen {
    light: [f32; 3],
    fog: [f32; 4],
    sun: f32,
}

/// The evening sky in the water: away from the sun, and towards it.
const EVENING: [[f32; 3]; 2] = [[0.03, 0.055, 0.17], [0.46, 0.22, 0.11]];

/// What is left of the lights in the small hours, when shops and signs are
/// switched off.
fn asleep(hour: &Hour) -> f64 {
    1.0 - 0.4 * hour.deep
}

/// How strongly the lamps shine into the streets: before it is dark they
/// are on already.
fn lamps(hour: &Hour) -> f64 {
    (hour.lamp * hour.lamp).max(0.4 * hour.warm) * asleep(hour)
}

/// The way to the sun: it comes up on the left and goes down on the right.
fn sunward(sun: f64) -> (f64, f64, f64) {
    let high = 0.3 + 2.6 * sun * (1.0 - sun);
    // Never straight ahead of both walls: one of them is always in shade.
    let (u, v) = (-0.6 + 2.6 * sun, 0.95 - 2.6 * sun);
    (u, v, high)
}

/// The light of the sky and that of the sun, which is weak behind rain.
fn daylight(hour: &Hour, rain: f64) -> ([f32; 3], [f32; 3]) {
    let warm = hour.warm;
    let sky = lerp_col([0.09, 0.13, 0.25], [0.13, 0.12, 0.36], warm);
    let sun = lerp_col([3.6, 3.0, 2.25], [4.6, 2.0, 0.7], warm);
    // Not `scale`, which ends at 1: the sun is brighter than any surface.
    let through = (1.0 - (0.75 * rain).min(0.85)) as f32;
    (floats(sky), floats(sun).map(|v| v * through))
}

/// Up to where the fog stands where the city is so high.
fn fog_top(around: f64) -> f64 {
    1.6 + 0.8 * around
}

/// The place in the city behind a pixel, for the height it is at.
fn place(x: f64, y: f64, z: f64, step: f64) -> (f64, f64, f64) {
    let d = x / step;
    let s = 2.0 * (y / step + z);
    ((s + d) / 2.0, (s - d) / 2.0, z)
}

/// The air in front of a surface.
fn in_front((u, v, z): (f64, f64, f64), face: Face, by: f64) -> (f64, f64, f64) {
    match face {
        Face::Ground | Face::Roof => (u, v, z + by),
        Face::Left => (u, v + by, z),
        Face::Right => (u + by, v, z),
        Face::Air => (u, v, z),
    }
}

/// The mean of a map over a square around every place, twice.
fn blurred(map: &[f64], w: usize, h: usize, radius: usize) -> Vec<f64> {
    let mut now = map.to_vec();
    for _ in 0..2 {
        for (len, lines, step, stride) in [(w, h, 1, w), (h, w, w, 1)] {
            let was = now.clone();
            for line in 0..lines {
                let at = |n: usize| was[line * stride + n * step];
                let mut sum: f64 = (0..=radius.min(len - 1)).map(at).sum();
                for n in 0..len {
                    now[line * stride + n * step] = sum / (2 * radius + 1) as f64;
                    if n + radius + 1 < len {
                        sum += at(n + radius + 1);
                    }
                    if n >= radius {
                        sum -= at(n - radius);
                    }
                }
            }
        }
    }
    now
}

// ---------------------------------------------------------------------------
// The picture
// ---------------------------------------------------------------------------

/// Rows of the picture painted at a time.
const BAND: usize = 24;

/// What is known of a pixel while its band is painted.
#[derive(Clone, Copy)]
struct Pixel {
    colour: [f32; 3],
    shine: [f32; 3],
    z: f32,
    wet: f32,
    face: Face,
    /// How much of what shines here is up in the air.
    aloft: f32,
}

/// Paint one shape onto a band that starts at row `top`.
fn paint(band: &mut [Pixel], w: usize, top: usize, q: &Quad, day: f32) {
    let rows = band.len() / w;
    let y0 = (q.span[2] as usize).max(top);
    let y1 = (q.span[3] as usize).min(top + rows - 1);
    let (from, to) = (q.from, q.to);
    let light = q.power > 0.0;
    // By day a window is glass with the sky in it, and a light in the air
    // is hardly there.
    let wall = matches!(q.depth.face, Face::Left | Face::Right);
    let alpha = if light && !wall {
        q.alpha * (1.0 - 0.8 * day)
    } else {
        q.alpha
    };
    let glass = [0.17, 0.24, 0.31];
    for y in y0..=y1 {
        let qy = y as f64 + 0.5 - q.p.1;
        for x in q.span[0] as usize..=q.span[1] as usize {
            let qx = x as f64 + 0.5 - q.p.0;
            let sa = qx * q.na.0 + qy * q.na.1;
            let ca = (sa + 0.5).clamp(0.0, 1.0) + (q.wa - sa + 0.5).clamp(0.0, 1.0) - 1.0;
            if ca <= 0.0 {
                continue;
            }
            let sb = qx * q.nb.0 + qy * q.nb.1;
            let cb = (sb + 0.5).clamp(0.0, 1.0) + (q.wb - sb + 0.5).clamp(0.0, 1.0) - 1.0;
            if cb <= 0.0 {
                continue;
            }
            let shape = (ca * cb) as f32;
            let cover = shape * alpha;
            let t = (sa / q.wa).clamp(0.0, 1.0);
            let px = &mut band[(y - top) * w + x];
            for c in 0..3 {
                let col = from[c] + (to[c] - from[c]) * t as f32;
                if light {
                    // Behind the light it is dark glass.
                    let dark = col * 0.12;
                    let clear = if wall { glass[c] } else { col };
                    let behind = dark + (clear - dark) * day;
                    px.colour[c] += (behind - px.colour[c]) * cover;
                    px.shine[c] += (col * col * q.power - px.shine[c]) * cover;
                } else {
                    px.colour[c] += (col - px.colour[c]) * cover;
                    px.shine[c] -= px.shine[c] * cover;
                }
            }
            px.wet += (q.wet - px.wet) * cover;
            let aloft = if q.aloft { 1.0 } else { 0.0 };
            px.aloft += (aloft - px.aloft) * shape;
            if shape >= 0.5 && q.alpha > 0.5 {
                px.z = (q.depth.z + q.depth.rise * t) as f32;
                px.face = q.depth.face;
            }
        }
    }
}

/// Paint the list. Returns the picture and, beside it, what gives light.
pub(super) fn render(
    list: &List,
    sc: &Scene<'_>,
    cancel: Cancel<'_>,
) -> Result<(Image, Image), Cancelled> {
    let air = Air::new(list, sc, cancel)?;
    let (w, h) = (list.w as usize, list.h as usize);
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); h.div_ceil(BAND)];
    for (n, q) in list.quads.iter().enumerate() {
        if q.span[0] <= q.span[1] && q.span[2] <= q.span[3] {
            for bin in &mut bins[q.span[2] as usize / BAND..=q.span[3] as usize / BAND] {
                bin.push(n as u32);
            }
        }
    }
    let mut seen = vec![[0.0f32; 3]; w * h];
    let mut lit = vec![[0.0f32; 3]; w * h];
    let mut wets = vec![0.0f32; w * h];
    let day = sc.hour.day as f32;
    let warm = (sc.hour.warm * sc.hour.day) as f32;
    // Signs and windows show by day too, and more in the evening.
    let lamp =
        ((sc.hour.lamp * sc.hour.lamp).max(0.3 + 0.4 * sc.hour.warm) * asleep(sc.hour)) as f32;
    let ground = floats(sc.colours.ground);
    let (sky, sun_light) = daylight(sc.hour, sc.rain);
    let way = {
        let (u, v, z) = sunward(sc.hour.sun);
        let long = (u * u + v * v + z * z).sqrt();
        ((u / long) as f32, (v / long) as f32, (z / long) as f32)
    };
    let step = list.step;
    let shade = |x: usize, y: usize, px: &Pixel| -> ([f32; 3], [f32; 3], f32) {
        let at = place(x as f64 + 0.5, y as f64 + 0.5, f64::from(px.z), step);
        let Seen { light, fog, sun } = air.seen_from(in_front(at, px.face, 0.3));
        // Without any light: the walls are darker the deeper they stand.
        let dim = match px.face {
            Face::Left | Face::Right => 0.3 + 0.7 * smoothstep(0.0, 5.0, f64::from(px.z)) as f32,
            Face::Ground => 0.45,
            Face::Roof | Face::Air => 1.0,
        };
        // By day: the sky, less of it down in the streets, and the sun.
        let facing = match px.face {
            Face::Left => way.1.max(0.0),
            Face::Right => way.0.max(0.0),
            Face::Ground | Face::Roof => way.2,
            Face::Air => 0.6,
        };
        let deep = 0.45 + 0.55 * smoothstep(0.0, 6.0, f64::from(px.z)) as f32;
        // How it takes the light around it.
        let takes = match px.face {
            Face::Roof => 0.45,
            Face::Ground => 0.8,
            _ => 1.0,
        };
        // Nor is what lies flat as white by day as it is there: what is grey
        // in a colour is its least part, so a blue one stays as it is.
        let white = px.colour[0].min(px.colour[1]).min(px.colour[2]);
        let most = match px.face {
            Face::Left | Face::Right => 1.0,
            Face::Ground => 0.52,
            Face::Roof | Face::Air => 0.42,
        };
        let grey = if white <= most {
            1.0
        } else {
            1.0 - (white - most) * 0.88 * day / white
        };
        // Water has the evening sky in it, brightest on the side of the sun.
        // It mirrors more than a street does, which tells them apart.
        let water = if px.face == Face::Ground {
            ((px.wet - 0.55) / 0.25).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mirrored = 0.62 * warm * water;
        let toward = 0.65 * x as f64 / w as f64 + 0.35 * (1.0 - y as f64 / h as f64);
        let toward = smoothstep(0.2, 1.0, toward) as f32;
        let mut out = [0.0; 3];
        let mut own = [0.0; 3];
        for c in 0..3 {
            let lit = sky[c] * deep + sun_light[c] * facing * sun;
            // The streets of the classic day are brighter than these are.
            let lit = if px.face == Face::Ground {
                0.4 * lit
            } else {
                lit
            };
            let paint = px.colour[c] * grey;
            let base = paint * paint * (dim + (lit - dim) * day) * (1.0 - 0.2 * warm);
            let above = EVENING[0][c] + (EVENING[1][c] - EVENING[0][c]) * toward;
            let base = base + (above * (0.35 + 0.65 * sun) - base) * mirrored;
            let back = (0.16 + 0.7 * px.colour[c]) * takes;
            own[c] = px.shine[c] * lamp * fog[3];
            // Thick lit fog does not go to white.
            let mist = fog[c] / (1.0 + 0.9 * fog[c]);
            out[c] = (base + light[c] * back) * fog[3] + own[c] + mist;
        }
        let wet = if px.aloft > 0.02 {
            // Not mirrored, which `mirror` knows by this.
            -1.0
        } else if px.wet > 0.0 {
            // Puddles, not a mirror.
            let pool =
                sc.city.noise(at.0, at.1, 0.9, 74) * 0.6 + sc.city.noise(at.0, at.1, 0.3, 75) * 0.4;
            px.wet * (0.25 + 0.75 * smoothstep(0.35, 0.65, pool) as f32) * fog[3]
        } else {
            0.0
        };
        (out, own, wet)
    };
    {
        let quads = &list.quads;
        let bins = &bins;
        let chunks = seen
            .chunks_mut(w * BAND)
            .zip(lit.chunks_mut(w * BAND))
            .zip(wets.chunks_mut(w * BAND));
        on_all(chunks, cancel, |n, ((seen, lit), wets)| {
            let mut band = vec![
                Pixel {
                    colour: ground,
                    shine: [0.0; 3],
                    z: 0.0,
                    wet: 0.0,
                    face: Face::Ground,
                    aloft: 0.0,
                };
                seen.len()
            ];
            let top = n * BAND;
            for &q in &bins[n] {
                paint(&mut band, w, top, &quads[q as usize], day);
            }
            for (at, px) in band.iter().enumerate() {
                (seen[at], lit[at], wets[at]) = shade(at % w, top + at / w, px);
            }
        })?;
    }
    drop(bins);
    let so = step / super::STEP;
    mirror(&mut seen, &lit, &wets, w, so, sc.rain);
    cancel.check()?;
    bloom(&mut seen, &lit, w, h, so, sc.glow, cancel)?;

    if sc.rain > 0.0 {
        streaks(&mut seen, w, h, so, sc.city.seed, sc.rain);
    }

    // --- To the eye: bright lights go to white, the darkest to black. ---------
    let mut bytes = vec![0u8; w * h * 3];
    let mut glows = vec![0u8; w * h * 3];
    let chunks = bytes
        .chunks_mut(w * BAND * 3)
        .zip(glows.chunks_mut(w * BAND * 3));
    on_all(chunks, cancel, |n, (bytes, glows)| {
        for at in 0..bytes.len() / 3 {
            let px = seen[n * BAND * w + at];
            let over = px.iter().map(|v| (v - 1.0).max(0.0)).sum::<f32>() * 0.3;
            for c in 0..3 {
                let v = px[c] + over;
                let v = v * (1.0 + v / 5.0) / (1.0 + v);
                // Twice the middle, as the curve halves it.
                let v = ((v * 1.45).sqrt() - 0.02) / 0.98;
                bytes[at * 3 + c] = (v * 255.0).clamp(0.0, 255.0).round_ties_even() as u8;
                let l = lit[n * BAND * w + at][c].min(1.0).sqrt();
                glows[at * 3 + c] = (l * 255.0).round_ties_even() as u8;
            }
        }
    })?;
    Ok((
        pil::from_bytes("RGB", list.w, list.h, &bytes),
        pil::from_bytes("RGB", list.w, list.h, &glows),
    ))
}

/// Wet ground: the lights above it run down it.
fn mirror(seen: &mut [[f32; 3]], lit: &[[f32; 3]], wets: &[f32], w: usize, so: f64, rain: f64) {
    let keep = (1.0 - 1.0 / (11.0 * so)) as f32;
    let much = (0.36 + 0.35 * rain) as f32;
    let mut trail = vec![[0.0f32; 3]; w];
    let mut shine = vec![[0.0f32; 3]; w];
    let soft = ((1.6 * so) as usize).max(1);
    for ((row, lit), wets) in seen.chunks_mut(w).zip(lit.chunks(w)).zip(wets.chunks(w)) {
        for ((t, l), wet) in trail.iter_mut().zip(lit).zip(wets) {
            for c in 0..3 {
                let here = if *wet < 0.0 { 0.0 } else { l[c].min(2.0) };
                t[c] = (t[c] * keep).max(here);
            }
        }
        if wets.iter().all(|&v| v <= 0.0) {
            continue;
        }
        // The water is never still: a little blurred across.
        let mut sum = [0.0f32; 3];
        for x in 0..w + soft {
            if x < w {
                for c in 0..3 {
                    sum[c] += trail[x][c];
                }
            }
            if x > 2 * soft {
                for c in 0..3 {
                    sum[c] -= trail[x - 2 * soft - 1][c];
                }
            }
            if x >= soft {
                shine[x - soft] = sum.map(|v| v.max(0.0) / (2 * soft + 1) as f32);
            }
        }
        for x in 0..w {
            if wets[x] > 0.0 {
                for c in 0..3 {
                    row[x][c] += shine[x][c] * wets[x] * much;
                }
            }
        }
    }
}

/// Falling rain: every drop a thin line with the light of what is around
/// it.
fn streaks(seen: &mut [[f32; 3]], w: usize, h: usize, so: f64, seed: u64, rain: f64) {
    // The light around: means over large tiles.
    let tile = ((40.0 * so) as usize).max(2);
    let (tw, th) = (w.div_ceil(tile), h.div_ceil(tile));
    let mut around = vec![[0.0f32; 4]; tw * th];
    for (y, row) in seen.chunks(w).enumerate() {
        for (x, px) in row.iter().enumerate() {
            let sum = &mut around[y / tile * tw + x / tile];
            for c in 0..3 {
                sum[c] += px[c].min(1.5);
            }
            sum[3] += 1.0;
        }
    }
    let drops = (2600.0 * w as f64 / h as f64 * (0.4 + 0.6 * rain)) as i64;
    for k in 0..drops {
        let mut dice = Dice::at(seed, k, 0, 136);
        let (x, y) = (
            dice.between(-0.02, 1.06) * w as f64,
            dice.between(-0.06, 1.0) * h as f64,
        );
        // One in five falls close to us.
        let near = k % 5 == 0;
        let (long, wide, much) = if near {
            (dice.between(40.0, 80.0), dice.between(1.0, 1.6), 0.55)
        } else {
            (dice.between(12.0, 34.0), dice.between(0.6, 1.0), 0.8)
        };
        let (long, wide) = (long * so, (wide * so).max(0.5));
        let much = (much * dice.between(0.4, 1.0) * rain.min(1.6)) as f32 * wide.min(1.0) as f32;
        for n in 0..long as usize {
            let row = y + n as f64;
            if row < 0.0 || row >= h as f64 {
                continue;
            }
            let row = row as usize;
            // Fainter towards its ends.
            let t = n as f64 / long;
            let fade = (4.0 * t * (1.0 - t)) as f32;
            let mid = x - 0.16 * n as f64;
            let from = (mid - wide / 2.0).floor().max(0.0) as usize;
            let to = (mid + wide / 2.0).ceil().max(0.0) as usize;
            for at in from..to.min(w) {
                let (a, b) = (at as f64, at as f64 + 1.0);
                let part = ((mid + wide / 2.0).min(b) - (mid - wide / 2.0).max(a)).max(0.0) as f32;
                let light = around[row / tile * tw + at / tile];
                for c in 0..3 {
                    let glow = 0.75 * light[c] / light[3] + 0.012;
                    seen[row * w + at][c] += glow * much * fade * part;
                }
            }
        }
    }
}

/// The glow around what shines: a tight one, and a wide one around the
/// brightest.
fn bloom(
    seen: &mut [[f32; 3]],
    lit: &[[f32; 3]],
    w: usize,
    h: usize,
    so: f64,
    glow: f64,
    cancel: Cancel<'_>,
) -> Result<(), Cancelled> {
    if glow <= 0.0 {
        return Ok(());
    }
    // At a size where the tight one is a pixel or two.
    let by = ((1.5 * so) as usize).max(1);
    let (sw, sh) = (w.div_ceil(by), h.div_ceil(by));
    let small = |from: f32| {
        let mut out = vec![[0.0f32; 3]; sw * sh];
        for (y, row) in lit.chunks(w).enumerate() {
            for (x, px) in row.iter().enumerate() {
                let o = &mut out[(y / by) * sw + x / by];
                let top = px[0].max(px[1]).max(px[2]);
                let part = if from > 0.0 {
                    ((top - from) / from).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                for c in 0..3 {
                    o[c] += px[c].min(3.0) * part;
                }
            }
        }
        let each = 1.0 / (by * by) as f32;
        for px in &mut out {
            *px = px.map(|v| v * each);
        }
        out
    };
    let size = |radius: f64| ((radius * so / by as f64).round() as usize).max(1);
    let tight = soft(small(0.0), sw, sh, size(1.6));
    cancel.check()?;
    let wide = soft(small(0.7), sw, sh, size(9.0));
    cancel.check()?;
    let (a, b) = ((0.35 * glow) as f32, (1.1 * glow) as f32);
    on_all(seen.chunks_mut(w * BAND), cancel, |n, rows| {
        for (at, px) in rows.iter_mut().enumerate() {
            let (x, y) = (at % w, n * BAND + at / w);
            let fx = ((x as f32 + 0.5) / by as f32 - 0.5).clamp(0.0, sw as f32 - 1.001);
            let fy = ((y as f32 + 0.5) / by as f32 - 0.5).clamp(0.0, sh as f32 - 1.001);
            let (i, j) = (fx.max(0.0) as usize, fy.max(0.0) as usize);
            let (tx, ty) = (fx - i as f32, fy - j as f32);
            let (i1, j1) = ((i + 1).min(sw - 1), (j + 1).min(sh - 1));
            for c in 0..3 {
                let of = |m: &[[f32; 3]]| {
                    let up = m[j * sw + i][c] * (1.0 - tx) + m[j * sw + i1][c] * tx;
                    let down = m[j1 * sw + i][c] * (1.0 - tx) + m[j1 * sw + i1][c] * tx;
                    up * (1.0 - ty) + down * ty
                };
                px[c] += of(&tight) * a + of(&wide) * b;
            }
        }
    })
}

/// Three box blurs, which come close to a Gaussian.
fn soft(mut now: Vec<[f32; 3]>, w: usize, h: usize, radius: usize) -> Vec<[f32; 3]> {
    let each = 1.0 / (2 * radius + 1) as f32;
    let mut out = vec![[0.0f32; 3]; now.len()];
    for _ in 0..3 {
        for y in 0..h {
            let row = &now[y * w..(y + 1) * w];
            let mut sum = [0.0f32; 3];
            for x in 0..w + radius {
                if x < w {
                    for c in 0..3 {
                        sum[c] += row[x][c];
                    }
                }
                if x > 2 * radius {
                    for c in 0..3 {
                        sum[c] -= row[x - 2 * radius - 1][c];
                    }
                }
                if x >= radius {
                    out[y * w + x - radius] = sum.map(|v| v.max(0.0) * each);
                }
            }
        }
        std::mem::swap(&mut now, &mut out);
        // Down the columns, a whole row at a time.
        let mut sums = vec![[0.0f32; 3]; w];
        for y in 0..h + radius {
            if y < h {
                for (s, v) in sums.iter_mut().zip(&now[y * w..(y + 1) * w]) {
                    for c in 0..3 {
                        s[c] += v[c];
                    }
                }
            }
            if y > 2 * radius {
                let old = y - 2 * radius - 1;
                for (s, v) in sums.iter_mut().zip(&now[old * w..(old + 1) * w]) {
                    for c in 0..3 {
                        s[c] -= v[c];
                    }
                }
            }
            if y >= radius {
                let to = y - radius;
                for (o, s) in out[to * w..(to + 1) * w].iter_mut().zip(&sums) {
                    *o = s.map(|v| v.max(0.0) * each);
                }
            }
        }
        std::mem::swap(&mut now, &mut out);
    }
    now
}

// ---------------------------------------------------------------------------
// The buildings
// ---------------------------------------------------------------------------

/// An upright rectangle to draw on: a wall, or a sign that stands out from
/// one. Places on it are so far along it and so high.
#[derive(Clone, Copy)]
struct Plane {
    u: f64,
    v: f64,
    /// Along u, away from the corner nearest to us, or along v.
    along_u: bool,
    /// Which way along that is.
    way: f64,
    len: f64,
    z0: f64,
    z1: f64,
    face: Face,
}

impl Plane {
    fn at(&self, view: View, s: f64, z: f64) -> Pt {
        if self.along_u {
            view.at(self.u + self.way * s, self.v, z)
        } else {
            view.at(self.u, self.v + self.way * s, z)
        }
    }

    fn side(&self, view: View, n: f64) -> Pt {
        if self.along_u {
            view.along_u(self.way * n)
        } else {
            view.along_v(self.way * n)
        }
    }
}

/// A part of a building.
#[derive(Clone, Copy, Debug)]
struct Mass {
    u0: f64,
    v0: f64,
    u1: f64,
    v1: f64,
    z0: f64,
    z1: f64,
}

/// What the front of a building is like.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Front {
    /// Homes: windows in short runs, each with its own light.
    Homes,
    /// Offices: bands of glass, parts of them alight.
    Offices,
    /// Panels, hardly a window.
    Blind,
}

/// What all the fronts of a building share.
struct Look {
    front: Front,
    wall: [Rgb; 2],
    roof: Rgb,
    /// The share of the windows alight.
    lit: f64,
    /// The light of most of its windows.
    light: Rgb,
    /// How bright its lamps are.
    dim: f64,
    /// How much of the sky its walls mirror.
    sky: f64,
    /// The neon of its quarter, the common one first.
    neon: [Rgb; 2],
    bright: f64,
}

/// The light of a lamp turned down: a warm one goes to orange, not to
/// olive, and a cold one stays as it is.
fn dimmed(c: Rgb, k: f64) -> Rgb {
    let warm = (c[0] - c[2]).clamp(0.0, 1.0);
    let low = (1.0 - k).clamp(0.0, 1.0) * warm;
    [c[0], c[1] * (1.0 - 0.3 * low), c[2] * (1.0 - 0.25 * low)]
}

/// A colour nearer to its own grey.
fn duller(c: Rgb, by: f64) -> Rgb {
    let grey = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    lerp_col(c, [grey; 3], by)
}

impl Painter<'_> {
    fn list(&mut self) -> &mut List {
        self.canvas.list.get_or_insert_with(|| List::new(1, 1, 1.0))
    }

    /// How strongly the lights drawn from now on shine.
    fn power(&mut self, power: f64) {
        self.list().power = power;
    }

    /// A rectangle on an upright plane.
    fn patch(&mut self, on: &Plane, s0: f64, s1: f64, z0: f64, z1: f64, fill: &Fill) {
        self.canvas.depth = Depth::wall(on.face, z0, z1);
        let view = self.view;
        self.canvas.para(
            on.at(view, s0, z0),
            on.side(view, s1 - s0),
            view.up(z1 - z0),
            fill,
        );
    }

    /// A light as neon has it: white hot along its middle.
    #[allow(clippy::too_many_arguments)]
    fn tube_light(&mut self, on: &Plane, s0: f64, s1: f64, z0: f64, z1: f64, c: Rgb, power: f64) {
        self.power(power * 1.8);
        self.patch(on, s0, s1, z0, z1, &Fill::light(c, 0.95));
        self.power(power * 3.4);
        let core = Fill::light(lerp_col(c, [1.0; 3], 0.45), 0.9);
        let (ds, dz) = ((s1 - s0) / 3.0, (z1 - z0) / 3.0);
        if s1 - s0 > z1 - z0 {
            self.patch(on, s0, s1, z0 + dz, z1 - dz, &core);
        } else {
            self.patch(on, s0 + ds, s1 - ds, z0, z1, &core);
        }
        self.power(1.0);
    }

    /// A sign of an alphabet nobody reads: three columns and four rows, of
    /// which a little over half is there.
    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, dice: &mut Dice, on: &Plane, s: f64, z: f64, wide: f64, high: f64, c: Rgb) {
        let (cw, ch) = (wide / 3.0, high / 4.0);
        let fill = Fill::light(c, 0.95);
        for row in 0..4 {
            // Neighbours in a row are one stroke.
            let bits: [bool; 3] = std::array::from_fn(|_| dice.roll() < 0.58);
            let mut col = 0;
            while col < 3 {
                if !bits[col] {
                    col += 1;
                    continue;
                }
                let from = col;
                while col < 3 && bits[col] {
                    col += 1;
                }
                self.patch(
                    on,
                    s + from as f64 * cw,
                    s + col as f64 * cw,
                    z + (f64::from(row) + 0.14) * ch,
                    z + (f64::from(row) + 0.86) * ch,
                    &fill,
                );
            }
        }
    }

    /// A building of the cyberpunk city.
    pub(super) fn tower(&mut self, city: &City, lot: &Lot, height: f64) {
        let c = self.colours;
        self.list().tone = 1.0;
        let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 131);
        let (lu0, lv0, lu1, lv1) = (lot.u0 as f64, lot.v0 as f64, lot.u1 as f64, lot.v1 as f64);
        self.canvas.mirrors = 0.3;
        self.ground(
            lu0,
            lv0,
            lu1,
            lv1,
            &Fill::flat(add(c.ground, c.wall[0], 0.55)),
        );
        self.canvas.mirrors = 0.0;
        let (cu, cv) = ((lu0 + lu1) / 2.0, (lv0 + lv1) / 2.0);
        let lift = self.list().lift;
        let bright = intensity(city, cu, cv, lift);
        let (first, second) = hues(city, cu, cv, c.neon.len());
        let front = match dice.roll() {
            r if height < 1.6 => {
                if r < 0.7 {
                    Front::Homes
                } else {
                    Front::Blind
                }
            }
            r if r < 0.4 => Front::Homes,
            r if r < 0.75 => Front::Offices,
            _ => Front::Blind,
        };
        let hours = {
            let mut own = Dice::at(city.seed, lot.u0, lot.v0, 32);
            self.hour
                .awake(front != Front::Homes, own.between(-0.9, 0.9))
        };
        // Most have the common light of the city, each a little paler; a
        // few have the neon of the quarter, more of them where it is bright.
        let sum = |c: &Rgb| c[0] + c[1] + c[2];
        let palest = c
            .windows
            .iter()
            .copied()
            .fold(c.windows[0], |a, b| if sum(&b) > sum(&a) { b } else { a });
        let neon_lit = dice.roll() < if bright > 0.6 { 0.15 } else { 0.03 };
        let (pale, own_dim) = (dice.roll(), dice.between(0.55, 1.0));
        let light = if neon_lit {
            c.neon[first]
        } else if pale > 0.85 {
            dice.pick(&c.windows)
        } else {
            lerp_col(c.windows[0], palest, pale * 0.7)
        };
        // The walls: dark and dull at night, each building its own shade.
        let day = self.hour.day;
        let own = dice.between(0.75, 1.25);
        let (stuff, glassy) = {
            let mut roll = dice.below(100);
            let mut found = (MATERIALS[0].1, false);
            for (n, (share, colour)) in MATERIALS.into_iter().enumerate() {
                if roll < share {
                    found = (colour, n == 1);
                    break;
                }
                roll -= share;
            }
            found
        };
        let wall = [0, 1].map(|n| {
            let side = if n == 0 { 0.72 } else { 1.0 };
            let night = scale(duller(c.wall[n], 0.35), 0.66 * own * side);
            lerp_col(night, scale(stuff, 0.7 * own + 0.25), day)
        });
        let roof = lerp_col(
            scale(duller(c.roof, 0.35), 0.62 * own),
            scale([0.31, 0.31, 0.32], 0.7 + 0.3 * own),
            day,
        );
        let mut look = Look {
            front,
            wall,
            roof,
            lit: (self.lights / 0.55
                * dice.between(0.2, 0.46)
                * (0.08 + 1.3 * bright * bright)
                * hours
                * (1.0 - 0.85 * day))
                .clamp(0.0, 0.6),
            dim: own_dim,
            sky: if glassy { day } else { 0.0 },
            light,
            neon: [c.neon[first], c.neon[second]],
            bright,
        };
        let masses = shape(city, lot, height);
        let top = masses.iter().map(|m| m.z1).fold(0.0, f64::max);
        for (n, m) in masses.iter().enumerate() {
            let covered = masses
                .iter()
                .skip(n + 1)
                .find(|o| (o.z0 - m.z1).abs() < 0.01)
                .copied();
            let hero = self
                .list()
                .hero
                .filter(|h| h.lot == (lot.u0, lot.v0) && h.part == n);
            // Nothing else on the wall around the largest screen.
            look.bright = if hero.is_some() { 0.0 } else { bright };
            let figure = self
                .list()
                .figures
                .iter()
                .position(|f| *f == ((lot.u0, lot.v0), n));
            self.mass(&mut dice, &look, m, covered.as_ref(), top, figure);
            if let Some(hero) = hero {
                let walls = walls(m);
                self.eye(
                    &mut dice,
                    &look,
                    &walls[usize::from(hero.right)],
                    hero.place,
                );
            }
        }
        look.bright = bright;
        self.stalls(&mut dice, city, &look, lot);
        self.list().tone = 0.42 + 0.58 * day;
    }

    /// A market along the street before a building: stalls under awnings.
    fn stalls(&mut self, dice: &mut Dice, city: &City, look: &Look, lot: &Lot) {
        if look.bright < 0.5 {
            return;
        }
        for along_u in [false, true] {
            let (beside, from, to) = if along_u {
                ((lot.u0, lot.v1), lot.u0, lot.u1)
            } else {
                ((lot.u1, lot.v0), lot.v0, lot.v1)
            };
            let street = city.street(beside.0, beside.1) && !city.water(beside.0, beside.1);
            if !street || dice.roll() > 0.55 {
                continue;
            }
            let mut s = from as f64 + 0.15;
            while s < to as f64 - 0.35 {
                let long = dice.between(0.16, 0.26);
                if dice.roll() < 0.7 {
                    let light = if dice.roll() < 0.6 {
                        look.light
                    } else {
                        dice.pick(&look.neon)
                    };
                    let cloth = scale(duller(dice.pick(&look.neon), 0.2), 0.34);
                    let (u0, v0, u1, v1) = if along_u {
                        (s, lot.v1 as f64 - 0.04, s + long, lot.v1 as f64 + 0.12)
                    } else {
                        (lot.u1 as f64 - 0.04, s, lot.u1 as f64 + 0.12, s + long)
                    };
                    self.power(dice.between(0.45, 0.8));
                    self.boxed(
                        u0,
                        v0,
                        u1,
                        v1,
                        0.0,
                        0.13,
                        &[
                            Fill::light(light, 0.95),
                            Fill::light(light, 0.95),
                            Fill::flat(cloth),
                        ],
                    );
                    self.power(1.0);
                }
                s += long + 0.05;
            }
        }
    }

    /// What hangs over the two streets at the back of a block: bridges
    /// between the towers on both sides, and cables with lanterns between
    /// the lower ones.
    pub(super) fn spans(&mut self, city: &City, bi: i64, bj: i64) {
        let (pi, pj) = city.every;
        let here = city.lots(bi, bj);
        for along_u in [true, false] {
            let line = if along_u { bi * pi } else { bj * pj };
            if along_u && city.tube(line) {
                continue;
            }
            let there = if along_u {
                city.lots(bi - 1, bj)
            } else {
                city.lots(bi, bj - 1)
            };
            for back in &there {
                let Use::Building(back_high) = back.what else {
                    continue;
                };
                if (if along_u { back.u1 } else { back.v1 }) != line {
                    continue;
                }
                for front in &here {
                    let Use::Building(front_high) = front.what else {
                        continue;
                    };
                    if (if along_u { front.u0 } else { front.v0 }) != line + 1 {
                        continue;
                    }
                    let (from, to) = if along_u {
                        (back.v0.max(front.v0), back.v1.min(front.v1))
                    } else {
                        (back.u0.max(front.u0), back.u1.min(front.u1))
                    };
                    if to <= from {
                        continue;
                    }
                    let tops = [
                        shape(city, back, back_high)[0].z1,
                        shape(city, front, front_high)[0].z1,
                    ];
                    let mut dice =
                        Dice::at(city.seed, front.u0 * 2 + i64::from(along_u), front.v0, 133);
                    self.span(
                        &mut dice,
                        city,
                        along_u,
                        line,
                        (from as f64, to as f64),
                        tops,
                    );
                }
            }
        }
    }

    fn span(
        &mut self,
        dice: &mut Dice,
        city: &City,
        along_u: bool,
        line: i64,
        (from, to): (f64, f64),
        tops: [f64; 2],
    ) {
        let c = self.colours;
        let so = self.so;
        let view = self.view;
        let day = self.hour.day;
        let low = tops[0].min(tops[1]);
        let (a, b) = (line as f64 - 0.13, line as f64 + 1.13);
        let mid = |s: f64| if along_u { (a, s) } else { (s, a) };
        let (mu, mv) = mid((from + to) / 2.0);
        let lift = self.list().lift;
        let bright = intensity(city, mu, mv, lift);
        let (first, second) = hues(city, mu, mv, c.neon.len());
        // From here a bridge between two towers hides behind the one in
        // front, so most land on the roof of a lower one there.
        let lands = tops[0] > tops[1] + 0.5 && tops[1] > 0.7;
        if (lands || low > 1.8) && dice.roll() < 0.3 + 0.3 * bright {
            let steel = lerp_col(scale(duller(c.wall[1], 0.35), 0.8), c.wall[1], day);
            let wide = 0.26;
            let (s, mut z) = if lands {
                (dice.between(from + 0.2, to - 0.5), tops[1] + 0.02)
            } else {
                let high = dice.between(1.0, (low - 0.4).min(7.0));
                (to - 0.42, (high / FLOOR).round() * FLOOR)
            };
            for _ in 0..=dice.below(2) {
                if z > tops[0] - 0.3 || (!lands && z > low - 0.3) {
                    break;
                }
                let ((u0, v0), (u1, v1)) = if along_u {
                    ((a, s), (b, s + wide))
                } else {
                    ((s, a), (s + wide, b))
                };
                self.boxed(
                    u0,
                    v0,
                    u1,
                    v1,
                    z,
                    z + 0.24,
                    &[
                        Fill::flat(scale(steel, 0.8)),
                        Fill::flat(steel),
                        Fill::flat(scale(steel, 0.9)),
                    ],
                );
                // Glass along the side we see, with people's light behind it.
                let side = Plane {
                    u: if along_u { a } else { s + wide },
                    v: if along_u { s + wide } else { a },
                    along_u,
                    way: 1.0,
                    len: b - a,
                    z0: z,
                    z1: z + 0.24,
                    face: if along_u { Face::Left } else { Face::Right },
                };
                let panes = 7;
                let each = side.len / f64::from(panes);
                self.power(dice.between(0.5, 0.95));
                for n in 0..panes {
                    let at = f64::from(n) * each;
                    let glass = Fill::light(c.windows[0], 0.92);
                    self.patch(
                        &side,
                        at + 0.02,
                        at + each - 0.02,
                        z + 0.08,
                        z + 0.18,
                        &glass,
                    );
                }
                self.power(1.0);
                if bright > 0.4 && dice.roll() < 0.6 {
                    let neon = c.neon[if dice.roll() < 0.7 { first } else { second }];
                    self.tube_light(&side, 0.0, side.len, z, z + 0.035, neon, 0.7);
                }
                if lands {
                    break;
                }
                z += dice.between(0.8, 2.2);
            }
        } else if bright > 0.35 && dice.roll() < 0.75 {
            // Cables, each hanging through in the middle.
            let dark = Fill::flat(scale(c.wall[1], 0.7));
            for _ in 0..=dice.below(3) {
                let (s0, s1) = (
                    dice.between(from + 0.15, to - 0.15),
                    dice.between(-0.3, 0.3),
                );
                let z0 = (tops[0] - 0.08).min(dice.between(0.7, 2.6));
                let z1 = (tops[1] - 0.08).min(dice.between(0.7, 2.6));
                let sag = dice.between(0.12, 0.3);
                let lanterns = dice.roll() < 0.65;
                let light = dice.pick(&[c.neon[first], c.neon[second], c.windows[0]]);
                let at = |t: f64| {
                    let (x, s) = (a + (b - a) * t, s0 + s1 * t);
                    let z = z0 + (z1 - z0) * t - 4.0 * sag * t * (1.0 - t);
                    if along_u { (x, s, z) } else { (s, x, z) }
                };
                let parts = 8;
                for n in 0..parts {
                    let (p, q) = (
                        at(f64::from(n) / f64::from(parts)),
                        at(f64::from(n + 1) / f64::from(parts)),
                    );
                    self.canvas.depth = Depth::flat(Face::Air, (p.2 + q.2) / 2.0);
                    self.canvas.line(
                        view.at(p.0, p.1, p.2),
                        view.at(q.0, q.1, q.2),
                        (0.6 * so).max(0.4),
                        &dark,
                    );
                    if lanterns && n > 0 {
                        self.power(1.6);
                        let (x, y) = view.at(p.0, p.1, p.2 - 0.05);
                        self.canvas.dot((x, y), 2.6 * so, &Fill::light(light, 0.95));
                        self.power(1.0);
                    }
                }
            }
        }
    }

    /// An airship that is one long screen.
    pub(super) fn advert(
        &mut self,
        dice: &mut Dice,
        city: &City,
        (u, v, z): (f64, f64, f64),
        (len, wide, high): (f64, f64, f64),
    ) {
        let so = self.so;
        let view = self.view;
        let c = self.colours;
        let hull = lerp_col(hexc("#1c1f28"), hexc("#565c6c"), self.hour.day);
        // Over which place in the picture it hangs.
        let (first, second) = hues(city, u - z, v - z, c.neon.len());
        self.list().tone = 1.0;
        // Fins, the hull with a narrower nose, and the cabin under it.
        let sides = |k: f64| {
            [
                Fill::flat(scale(hull, 0.7 * k)),
                Fill::flat(scale(hull, 1.1 * k)),
                Fill::flat(scale(hull, 1.35 * k)),
            ]
        };
        self.boxed(
            u - 0.35,
            v + 0.4,
            u,
            v + 0.5,
            z,
            z + high + 0.25,
            &sides(0.8),
        );
        self.boxed(u + 1.2, v + 0.3, u + 2.0, v + 0.6, z - 0.2, z, &sides(0.7));
        self.boxed(u, v, u + len, v + wide, z, z + high, &sides(1.0));
        self.boxed(
            u + len,
            v + 0.18,
            u + len + 0.4,
            v + wide - 0.18,
            z + 0.15,
            z + high - 0.15,
            &sides(1.0),
        );
        let look = Look {
            front: Front::Blind,
            wall: [hull, hull],
            roof: hull,
            lit: 0.0,
            dim: 1.0,
            sky: 0.0,
            light: c.windows[0],
            neon: [c.neon[first], c.neon[second]],
            bright: 1.0,
        };
        let side = Plane {
            u,
            v: v + wide,
            along_u: true,
            way: 1.0,
            len,
            z0: z,
            z1: z + high,
            face: Face::Left,
        };
        self.billboard(dice, &look, &side, (0.2, z + 0.1, len - 0.4, high - 0.2));
        for (du, dz, colour) in [
            (-0.3, high + 0.25, "#ff3838"),
            (len + 0.4, high / 2.0, "#fff4dc"),
        ] {
            self.canvas.depth = Depth::flat(Face::Air, z);
            self.canvas.dot(
                view.at(u + du, v + wide / 2.0, z + dz),
                2.6 * so,
                &Fill::light(hexc(colour), 0.95),
            );
        }
        self.list().tone = 0.42 + 0.58 * self.hour.day;
    }

    /// One part of a building, with everything on it.
    #[allow(clippy::too_many_arguments)]
    fn mass(
        &mut self,
        dice: &mut Dice,
        look: &Look,
        m: &Mass,
        on_top: Option<&Mass>,
        top: f64,
        figure: Option<usize>,
    ) {
        let so = self.so;
        let view = self.view;
        self.list().solids.push(Solid {
            u0: m.u0,
            v0: m.v0,
            u1: m.u1,
            v1: m.v1,
            z0: m.z0,
            z1: m.z1,
        });
        let tall = m.z1 - m.z0;
        let [left, right] = walls(m);
        let highest = (m.z1 - top).abs() < 0.01;
        let least = (m.u1 - m.u0).min(m.v1 - m.v0);
        let crest = {
            let quiet = if look.bright < 0.35 { 0.1 } else { 1.0 };
            let roll = dice.roll();
            let shares = [
                (Crest::Crown, 0.07, highest && top > 5.0),
                (
                    Crest::Pad,
                    0.09,
                    on_top.is_none() && least > 1.15 && m.z1 > 5.0,
                ),
                (
                    Crest::Greenhouse,
                    0.035,
                    on_top.is_none() && least > 0.8 && m.z1 < 5.0,
                ),
            ];
            let mut sum = 0.0;
            let mut found = Crest::Plain;
            for (crest, share, fits) in shares {
                if fits {
                    if (sum..sum + share * quiet).contains(&roll) {
                        found = crest;
                    }
                    sum += share * quiet;
                }
            }
            figure.map_or(found, Crest::Hologram)
        };
        // The walls reach a little over each other and the roof, or what is
        // behind would show through along the edges.
        let over = 0.8 / view.step;
        let shaded = |w: Rgb| {
            // Glass has the smog in it below and the sky above.
            let below = lerp_col(scale(w, 0.9), [0.42, 0.36, 0.30], 0.3 * look.sky);
            Fill::shade(
                below,
                lerp_col(scale(w, 1.08), [0.42, 0.52, 0.68], 0.55 * look.sky),
            )
        };
        self.patch(
            &left,
            -over,
            left.len,
            m.z0,
            m.z1 + over,
            &shaded(look.wall[0]),
        );
        self.patch(
            &right,
            0.0,
            right.len,
            m.z0,
            m.z1 + over,
            &shaded(look.wall[1]),
        );
        for (plane, n) in [(left, 0), (right, 1)] {
            self.front(dice, look, &plane, look.wall[n], n == 1);
        }
        // Shops along the street.
        if m.z0 < 0.01 && dice.roll() < 0.25 + 0.5 * look.bright {
            for plane in [left, right] {
                let mut s = 0.06;
                while s < plane.len - 0.2 {
                    let wide = dice.between(0.25, 0.7).min(plane.len - s - 0.06);
                    if dice.roll() < 0.75 {
                        let colour = if dice.roll() < 0.5 {
                            look.light
                        } else {
                            dice.pick(&look.neon)
                        };
                        self.power(dice.between(0.6, 1.1));
                        self.patch(&plane, s, s + wide, 0.03, 0.19, &Fill::light(colour, 0.92));
                        self.power(1.0);
                    }
                    s += wide + 0.06;
                }
            }
        }
        self.top(dice, look, m, on_top, top, crest);
        // The corner nearest to us catches a little light.
        let catch = add(look.wall[1], look.neon[0], 0.1);
        self.canvas.depth = Depth::flat(Face::Air, m.z0 + tall * 0.7);
        self.canvas.line(
            view.at(m.u1, m.v1, m.z0 + tall * 0.4),
            view.at(m.u1, m.v1, m.z1),
            (0.55 * so).max(0.4),
            &Fill {
                alpha: 0.5,
                ..Fill::flat(catch)
            },
        );
        let crowned = crest == Crest::Crown;
        if crowned {
            // A band of neon around the crown.
            let neon = dice.pick(&look.neon);
            for plane in [left, right] {
                self.tube_light(&plane, 0.0, plane.len, m.z1 - 0.1, m.z1 - 0.03, neon, 1.0);
            }
        }
        if tall > 3.0 && !crowned && dice.roll() < 0.05 {
            let neon = look.neon[0];
            self.tube_light(&right, 0.02, 0.07, m.z0 + 0.3, m.z1 - 0.1, neon, 1.0);
        }
        self.signs(dice, look, m, &left, &right);
        self.fittings(dice, look, m, &left, &right);
        if let Crest::Hologram(n) = crest {
            self.hologram(dice, look, m, n);
        }
    }

    /// A figure of light over a roof, turned to us: rows of it, one over the
    /// other. `n` is the how manieth of the picture it is.
    fn hologram(&mut self, dice: &mut Dice, look: &Look, m: &Mass, n: usize) {
        let so = self.so;
        let view = self.view;
        let (cu, cv) = ((m.u0 + m.u1) / 2.0, (m.v0 + m.v1) / 2.0);
        let colour = lerp_col(look.neon[n % 2], [1.0; 3], 0.2);
        let foot = m.z1 + 0.4;
        // The ring it comes from, and its beam.
        self.canvas.depth = Depth::flat(Face::Roof, m.z1);
        self.power(1.6);
        for (r, fill) in [
            (0.24, Fill::light(colour, 0.9)),
            (0.17, Fill::flat(scale(look.roof, 0.8))),
        ] {
            self.canvas.para(
                view.at(cu - r, cv - r, m.z1),
                view.along_u(2.0 * r),
                view.along_v(2.0 * r),
                &fill,
            );
        }
        self.canvas.depth = Depth::flat(Face::Air, m.z1 + 0.3);
        self.power(0.5);
        for d in [-0.17, 0.17] {
            self.canvas.line(
                view.at(cu + d, cv - d, m.z1),
                view.at(cu + 1.6 * d, cv - 1.6 * d, foot),
                (0.6 * so).max(0.4),
                &Fill::light(colour, 0.35),
            );
        }
        // Which figure: another one for each of the picture's.
        let first = dice.below(1 << 16);
        let kind = (self.list().figures.first().map_or(first, |f| {
            (f.0.0.rem_euclid(97) + f.0.1.rem_euclid(89)) as usize
        }) + n)
            % (FIGURES.len() + 1);
        // Runs of light: from, to and how high over the foot.
        let mut runs: Vec<(f64, f64, f64)> = Vec::new();
        let line = 0.066;
        if let Some(rows) = FIGURES.get(kind) {
            let cell = 0.132;
            let count = rows.len();
            for (r, row) in rows.iter().enumerate() {
                let z = (count - 1 - r) as f64 * cell;
                let half = row.len() as f64 / 2.0;
                let mut from = None;
                for (at, on) in row.bytes().map(|b| b == b'#').chain([false]).enumerate() {
                    match (on, from) {
                        (true, None) => from = Some(at),
                        (false, Some(start)) => {
                            let (a, b) = (start as f64 - half, at as f64 - half);
                            runs.push((a * cell, b * cell, z));
                            runs.push((a * cell, b * cell, z + line));
                            from = None;
                        }
                        _ => {}
                    }
                }
            }
        } else {
            let slices = 48;
            for n in 0..slices {
                // Between the numbers of the figure, from the foot up.
                let t = 23.0 * (1.0 - f64::from(n) / f64::from(slices - 1));
                let at = (t as usize).min(22);
                let half = ROBE[at] + (ROBE[at + 1] - ROBE[at]) * (t - at as f64);
                runs.push((-0.62 * half, 0.62 * half, f64::from(n) * line));
            }
        }
        let tall = line * 0.72 * view.step;
        for (a, b, up) in runs {
            let z = foot + up;
            let (x, y) = view.at(cu, cv, z);
            let (from, to) = (x + a * view.step, x + b * view.step);
            self.canvas.depth = Depth::flat(Face::Air, z);
            self.power(0.95);
            self.canvas.para(
                (from, y - tall),
                (to - from, 0.0),
                (0.0, tall),
                &Fill::light(colour, 0.42),
            );
            // Its rim is brighter, as of a shell of light.
            let rim = (0.045 * view.step).min((to - from) / 2.0);
            for x in [from, to - rim] {
                self.canvas.para(
                    (x, y - tall),
                    (rim, 0.0),
                    (0.0, tall),
                    &Fill::light(colour, 0.5),
                );
            }
        }
        self.power(1.0);
    }

    /// The front of a building on one of its walls.
    fn front(&mut self, dice: &mut Dice, look: &Look, on: &Plane, wall: Rgb, right: bool) {
        let so = self.so;
        let floors = ((on.z1 - on.z0) / FLOOR).round() as usize;
        let side = if right { 1.0 } else { 0.8 };
        // By day the glass has the sky in it.
        let day = self.hour.day;
        let glass = lerp_col(
            add(scale(wall, 0.75), [0.5, 0.6, 0.8], 0.02),
            [0.15, 0.21, 0.28],
            day,
        );
        let dark = Fill::flat(scale(wall, 0.62));
        let pale = Fill::flat(scale(wall, 1.3));
        let thin = (0.5 * so).max(0.4) / self.view.step;
        // Dirt that ran down from the roof.
        for _ in 0..(on.len * 1.5) as usize {
            let s = dice.between(0.0, on.len - 0.1);
            let long = (on.z1 - on.z0) * dice.between(0.15, 0.6);
            let streak = Fill {
                alpha: 0.3,
                ..Fill::flat(scale(wall, 0.55))
            };
            let wide = dice.between(0.04, 0.12);
            self.patch(on, s, s + wide, on.z1 - long, on.z1, &streak);
        }
        match look.front {
            Front::Homes => {
                let cols = ((on.len * 4.0).round() as usize).max(1);
                let wide = on.len / cols as f64;
                for f in 0..floors {
                    let z = on.z0 + (f as f64 + 0.28) * FLOOR;
                    let mut col = 0;
                    while col < cols {
                        let run = (1 + dice.below(3)).min(cols - col);
                        let on_now = dice.roll() < look.lit;
                        let r = dice.roll();
                        let k = if dice.roll() < 0.05 {
                            1.1
                        } else {
                            (0.2 + 0.6 * r * r) * look.dim
                        };
                        let colour = match dice.roll() {
                            r if r < 0.75 => look.light,
                            r if r < 0.95 => dice.pick(&self.colours.windows),
                            _ => look.neon[0],
                        };
                        for n in col..col + run {
                            let s = (n as f64 + 0.24) * wide;
                            let (s1, z1) = (s + wide * 0.52, z + FLOOR * 0.47);
                            if on_now {
                                // Brighter near the ceiling, where the lamp is.
                                self.power(k * side);
                                let colour = dimmed(colour, k);
                                let fill = Fill {
                                    from: scale(colour, 0.6),
                                    to: colour,
                                    emit: 1.0,
                                    alpha: 0.95,
                                };
                                self.patch(on, s, s1, z, z1, &fill);
                                // A blind, half down.
                                if dice.roll() < 0.3 {
                                    let from = z + FLOOR * 0.47 * dice.between(0.3, 0.7);
                                    self.power(k * side * 0.35);
                                    self.patch(on, s, s1, from, z1, &Fill::light(colour, 0.95));
                                }
                                self.power(1.0);
                            } else {
                                self.patch(on, s, s1, z, z1, &Fill::flat(glass));
                            }
                        }
                        col += run;
                    }
                }
            }
            Front::Offices => {
                let cols = ((on.len * 5.0).round() as usize).max(1);
                let wide = on.len / cols as f64;
                let machine = 8 + dice.below(5);
                for f in 0..floors {
                    let z = on.z0 + (f as f64 + 0.25) * FLOOR;
                    if f % machine == machine - 1 {
                        // A floor of machines: louvres.
                        self.patch(on, 0.05, on.len - 0.05, z, z + FLOOR * 0.6, &dark);
                        continue;
                    }
                    self.patch(
                        on,
                        0.04,
                        on.len - 0.04,
                        z,
                        z + FLOOR * 0.55,
                        &Fill::flat(glass),
                    );
                    let whole = dice.roll() < 0.4 * look.lit;
                    let mut col = 0;
                    while col < cols {
                        let run = (2 + dice.below(5)).min(cols - col);
                        let k = dice.between(0.22, 0.6) * side * look.dim;
                        if whole || dice.roll() < look.lit * 0.9 {
                            self.power(k);
                            let light = dimmed(look.light, k);
                            let fill = Fill {
                                from: scale(light, 0.7),
                                to: light,
                                emit: 1.0,
                                alpha: 0.95,
                            };
                            self.patch(
                                on,
                                (col as f64 * wide).max(0.04),
                                ((col + run) as f64 * wide).min(on.len - 0.04),
                                z,
                                z + FLOOR * 0.55,
                                &fill,
                            );
                            self.power(1.0);
                        }
                        col += run;
                    }
                }
                let frame = Fill::flat(scale(wall, 0.8));
                for col in 1..cols {
                    let s = col as f64 * wide;
                    self.patch(on, s - thin, s + thin, on.z0, on.z1, &frame);
                }
            }
            Front::Blind => {
                let every = 3 + dice.below(3);
                for f in (every..floors).step_by(every) {
                    let z = on.z0 + f as f64 * FLOOR;
                    self.patch(on, 0.0, on.len, z - 2.0 * thin, z, &dark);
                    self.patch(on, 0.0, on.len, z, z + thin, &pale);
                }
                let panels = (on.len * 1.5).round() as usize;
                for n in 1..panels {
                    let s = on.len * n as f64 / panels as f64;
                    self.patch(on, s - thin, s + thin, on.z0, on.z1, &dark);
                }
                // A few rooms in it, side by side.
                let cols = ((on.len * 4.0).round() as usize).max(1);
                let wide = on.len / cols as f64;
                for _ in 0..=dice.below(3) {
                    if floors == 0 {
                        break;
                    }
                    let f = dice.below(floors);
                    let run = (3 + dice.below(6)).min(cols);
                    let from = dice.below(cols - run + 1);
                    let k = dice.between(0.3, 0.9) * side;
                    let z = on.z0 + (f as f64 + 0.3) * FLOOR;
                    self.power(k);
                    for col in from..from + run {
                        let s = (col as f64 + 0.22) * wide;
                        let fill = Fill::light(dimmed(look.light, k), 0.95);
                        self.patch(on, s, s + wide * 0.56, z, z + FLOOR * 0.42, &fill);
                    }
                    self.power(1.0);
                }
            }
        }
    }

    /// What is bolted onto the walls: a lift that climbs outside, a band of
    /// running news, pipes and coolers.
    fn fittings(&mut self, dice: &mut Dice, look: &Look, m: &Mass, left: &Plane, right: &Plane) {
        let tall = m.z1 - m.z0;
        let pick = |dice: &mut Dice| if dice.roll() < 0.5 { *left } else { *right };
        if tall > 3.5 && dice.roll() < 0.16 {
            let on = pick(dice);
            let s = on.len * dice.between(0.12, 0.8);
            let track = Fill::flat(scale(look.wall[1], 0.45));
            self.patch(&on, s, s + 0.13, m.z0, m.z1, &track);
            for rail in [s, s + 0.115] {
                let steel = Fill::flat(scale(look.wall[1], 1.7));
                self.patch(&on, rail, rail + 0.015, m.z0, m.z1, &steel);
            }
            for _ in 0..=dice.below(2) {
                // The car, and the light it leaves on its rails.
                let z = dice.between(m.z0 + 0.6, m.z1 - 0.4);
                self.power(0.5);
                let wake = Fill {
                    from: scale(look.neon[1], 0.05),
                    to: look.neon[1],
                    emit: 1.0,
                    alpha: 0.6,
                };
                // Shaded upwards: `patch` goes from its first side to its last.
                for n in 0..6 {
                    let part = f64::from(n) / 6.0;
                    let fill = Fill {
                        alpha: 0.55 * part,
                        from: wake.to,
                        ..wake
                    };
                    let low = z - 0.6 * (1.0 - part);
                    self.patch(&on, s + 0.03, s + 0.1, low, low + 0.1, &fill);
                }
                self.power(2.2);
                self.patch(
                    &on,
                    s + 0.01,
                    s + 0.12,
                    z,
                    z + 0.17,
                    &Fill::light(look.light, 0.95),
                );
                self.power(1.0);
            }
        }
        if tall > 2.0 && look.bright > 0.4 && dice.roll() < 0.14 {
            // News around both walls.
            let z = m.z0 + ((tall * dice.between(0.3, 0.85)) / FLOOR).round() * FLOOR;
            let colour = dice.pick(&look.neon);
            for on in [left, right] {
                let high = 0.2;
                self.patch(
                    on,
                    0.0,
                    on.len,
                    z,
                    z + high,
                    &Fill::flat(scale(colour, 0.06)),
                );
                self.power(2.0);
                let mut s = 0.04;
                while s < on.len - 0.13 {
                    if dice.roll() < 0.85 {
                        self.glyph(dice, on, s, z + 0.035, 0.09, high - 0.07, colour);
                    }
                    s += 0.115;
                }
                self.power(1.0);
            }
        }
        if look.front == Front::Offices {
            return;
        }
        for on in [left, right] {
            // Pipes down the wall.
            for _ in 0..dice.below(3) {
                let s = dice.between(0.05, on.len - 0.08);
                let from = m.z0 + tall * dice.between(0.0, 0.4);
                let shade = look.wall[usize::from(on.face == Face::Right)];
                self.patch(on, s, s + 0.03, from, m.z1, &Fill::flat(scale(shade, 1.45)));
                self.patch(on, s - 0.02, s, from, m.z1, &Fill::flat(scale(shade, 0.5)));
            }
            // Coolers, each over the shadow it throws.
            let count = (on.len * tall * dice.between(0.3, 1.6)) as usize;
            for _ in 0..count.min(40) {
                let floors = ((tall / FLOOR) as usize).max(1);
                let z = m.z0 + dice.below(floors) as f64 * FLOOR + 0.01;
                let s = dice.between(0.03, on.len - 0.1);
                let shade = look.wall[usize::from(on.face == Face::Right)];
                self.patch(on, s, s + 0.07, z - 0.03, z, &Fill::flat(scale(shade, 0.4)));
                self.patch(on, s, s + 0.07, z, z + 0.05, &Fill::flat(scale(shade, 1.9)));
            }
        }
    }

    /// Choose where the largest screen goes: high on a wide wall in a bright
    /// quarter that nothing stands before.
    pub(super) fn choose(&mut self, city: &City, blocks: &[(i64, i64)], across: f64, down: f64) {
        let lift = self.list().lift;
        let mut parts: Vec<(Site, usize, Mass)> = Vec::new();
        for &(bi, bj) in blocks {
            for lot in city.lots(bi, bj) {
                if let Use::Building(height) = lot.what {
                    for (n, m) in shape(city, &lot, height).into_iter().enumerate() {
                        parts.push(((lot.u0, lot.v0), n, m));
                    }
                }
            }
        }
        // Is there a clear view of a place on a wall?
        let clear = |u: f64, v: f64, z: f64| {
            parts.iter().all(|(_, _, m)| {
                // The line of sight goes up by as much as it goes along u and v.
                let from = (m.u0 - u).max(m.v0 - v).max(m.z0 - z).max(0.02);
                let to = (m.u1 - u).min(m.v1 - v).min(m.z1 - z);
                from >= to
            })
        };
        let mut best: Option<(f64, Hero)> = None;
        for (lot, part, m) in &parts {
            let bright = intensity(city, (m.u0 + m.u1) / 2.0, (m.v0 + m.v1) / 2.0, lift);
            for right in [false, true] {
                let len = if right { m.v1 - m.v0 } else { m.u1 - m.u0 };
                let wide = (len - 0.24).min(2.5);
                let high = (wide * 1.75).min(m.z1 - m.z0 - 0.5);
                if wide < 1.2 || high < wide * 1.1 {
                    continue;
                }
                let (s, z) = ((len - wide) / 2.0, m.z1 - high - 0.3);
                let at = |along: f64, up: f64| {
                    let (a, z) = (s + wide * along, z + high * up);
                    if right {
                        (m.u1 + 0.02, m.v1 - a, z)
                    } else {
                        (m.u1 - a, m.v1 + 0.02, z)
                    }
                };
                let (u, v, mid) = at(0.5, 0.5);
                let (x, y) = ((u - v) / across, ((u + v) / 2.0 - mid) / (down / 2.0));
                if !(0.12..0.88).contains(&x) || !(0.16..0.8).contains(&y) {
                    continue;
                }
                let mut seen = 0;
                for along in [0.05, 0.35, 0.65, 0.95] {
                    for up in [0.05, 0.35, 0.65, 0.95] {
                        let (u, v, z) = at(along, up);
                        seen += i32::from(clear(u, v, z));
                    }
                }
                if seen < 15 {
                    continue;
                }
                // Wide first; then high up, and where it is bright.
                let score = 2.0 * wide.min(2.2) + 1.6 * bright + 0.12 * z.min(8.0);
                if best.is_none_or(|(most, _)| score > most) {
                    let hero = Hero {
                        lot: *lot,
                        part: *part,
                        right,
                        place: (s, z, wide, high),
                    };
                    best = Some((score, hero));
                }
            }
        }
        let hero = best.map(|(_, hero)| hero);
        // The holograms: three at most, well apart, on roofs of middling
        // height in the bright quarters.
        let mut fits: Vec<(f64, (f64, f64), Part)> = Vec::new();
        for (n, (lot, part, m)) in parts.iter().enumerate() {
            let covered = parts
                .get(n + 1)
                .is_some_and(|(other, _, o)| other == lot && (o.z0 - m.z1).abs() < 0.01);
            let least = (m.u1 - m.u0).min(m.v1 - m.v0);
            let (u, v) = ((m.u0 + m.u1) / 2.0, (m.v0 + m.v1) / 2.0);
            let (x, y) = (
                (u - v) / across,
                ((u + v) / 2.0 - m.z1 - 1.5) / (down / 2.0),
            );
            if covered
                || least < 0.6
                || !(1.4..8.0).contains(&m.z1)
                || !(0.05..0.95).contains(&x)
                || !(0.08..0.92).contains(&y)
                || hero.is_some_and(|h| h.lot == *lot)
                || !(clear(u, v, m.z1 + 0.3) && clear(u, v, m.z1 + 1.4))
            {
                continue;
            }
            let bright = intensity(city, u, v, lift);
            if bright > 0.5 {
                let roll = Dice::at(city.seed, lot.0, lot.1, 137).roll();
                fits.push((bright + roll, (x * across, y * down / 2.0), (*lot, *part)));
            }
        }
        fits.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut chosen: Vec<((f64, f64), Part)> = Vec::new();
        for (_, at, part) in fits {
            let apart = |o: &(f64, f64)| (o.0 - at.0) * (o.0 - at.0) + (o.1 - at.1) * (o.1 - at.1);
            if chosen.len() < 3 && chosen.iter().all(|(o, _)| apart(o) > 90.0) {
                chosen.push((at, part));
            }
        }
        let list = self.list();
        list.hero = hero;
        list.figures = chosen.into_iter().map(|(_, id)| id).collect();
    }

    /// The largest screen: an eye that looks over the city, and what it has
    /// to say.
    fn eye(
        &mut self,
        dice: &mut Dice,
        look: &Look,
        on: &Plane,
        (s, z, wide, high): (f64, f64, f64, f64),
    ) {
        let [one, two] = look.neon;
        let frame = Fill::flat(scale(look.wall[0], 0.35));
        self.patch(
            on,
            s - 0.07,
            s + wide + 0.07,
            z - 0.07,
            z + high + 0.07,
            &frame,
        );
        self.power(1.0);
        let back = Fill {
            from: scale(one, 0.3),
            to: scale(one, 0.22),
            emit: 1.0,
            alpha: 0.98,
        };
        self.patch(on, s, s + wide, z, z + high, &back);
        let (cs, cz) = (s + wide / 2.0, z + high * 0.63);
        // Rows of light, as wide as the eye is there.
        let (half, tall) = (wide * 0.44, (wide * 0.27).min(high * 0.28));
        let rows = 31;
        let pale = lerp_col(one, [1.0; 3], 0.55);
        let each = 2.0 * tall / f64::from(rows);
        let round = |r: f64, dz: f64| (r * r - dz * dz).max(0.0).sqrt();
        for n in 0..rows {
            let dz = -tall + (f64::from(n) + 0.5) * each;
            let t = dz / tall;
            let lid = half * (1.0 - t * t);
            let (z0, z1) = (cz + dz - each * 0.4, cz + dz + each * 0.4);
            let row = |painter: &mut Self, w: f64, power: f64, colour: Rgb| {
                let w = w.min(lid);
                if w > 0.01 {
                    painter.power(power);
                    let fill = Fill::light(colour, 0.96);
                    painter.patch(on, cs - w, cs + w, z0, z1, &fill);
                }
            };
            row(self, lid, 0.6, pale);
            row(self, round(tall * 0.86, dz), 0.03, two);
            row(self, round(tall * 0.8, dz), 0.85, two);
            row(self, round(tall * 0.58, dz), 0.3, two);
            row(self, round(tall * 0.34, dz), 0.004, one);
            // The light in it.
            let up = dz - tall * 0.3;
            let glint = round(tall * 0.13, up);
            if glint > 0.0 {
                self.power(1.2);
                let at = cs + tall * 0.22;
                self.patch(
                    on,
                    at - glint,
                    at + glint,
                    z0,
                    z1,
                    &Fill::light([1.0; 3], 0.96),
                );
            }
        }
        // The lids: a line over it, and one under it.
        self.power(1.0);
        for way in [-1.0, 1.0] {
            let bits = 14;
            for n in 0..bits {
                let a = -1.0 + 2.0 * f64::from(n) / f64::from(bits);
                let mid = a + 1.0 / f64::from(bits);
                let at = cz + way * tall * ((1.0 - mid * mid) + 0.16);
                let from = cs + a * half * 1.02;
                let to = from + 2.05 * half / f64::from(bits);
                self.patch(on, from, to, at - 0.02, at + 0.02, &Fill::light(one, 0.95));
            }
        }
        // What it says: a line in large, and one in small.
        for (count, low, size, power, colour) in [
            (6, 0.13, 0.13, 1.1, lerp_col(one, [1.0; 3], 0.6)),
            (13, 0.045, 0.055, 0.8, two),
        ] {
            let each = wide * 0.88 / f64::from(count);
            self.power(power);
            for n in 0..count {
                let at = s + wide * 0.06 + f64::from(n) * each;
                self.glyph(
                    dice,
                    on,
                    at,
                    z + high * low,
                    each * 0.74,
                    high * size,
                    colour,
                );
            }
        }
        self.power(1.0);
        let line = Fill {
            alpha: 0.2,
            ..Fill::flat([0.0; 3])
        };
        let mut y = z;
        while y < z + high {
            self.patch(on, s, s + wide, y, y + 0.02, &line);
            y += 0.06;
        }
    }

    /// The trails of what drove by, along a step of a street.
    pub(super) fn trails(&mut self, city: &City, i: i64, j: i64, along_u: bool) {
        let c = self.colours;
        let (u, v) = (i as f64, j as f64);
        let lift = self.list().lift;
        let bright = intensity(city, u + 0.5, v + 0.5, lift);
        if bright < 0.4 || self.hour.day > 0.6 {
            return;
        }
        let mut dice = Dice::at(city.seed, i, j, 134);
        let view = self.view;
        self.canvas.depth = Depth::flat(Face::Air, 0.05);
        self.power(0.5 + 0.6 * bright);
        for (side, colour) in [
            (0.24, hexc("#ff3838")),
            (0.32, hexc("#ff3838")),
            (0.68, lerp_col(c.windows[0], [1.0; 3], 0.4)),
            (0.76, lerp_col(c.windows[0], [1.0; 3], 0.4)),
        ] {
            if dice.roll() > 0.35 + 0.45 * bright {
                continue;
            }
            let (from, to) = (dice.between(0.0, 0.3), dice.between(0.7, 1.0));
            let (at, long, wide) = if along_u {
                (
                    view.at(u + from, v + side, 0.05),
                    view.along_u(to - from),
                    view.along_v(0.028),
                )
            } else {
                (
                    view.at(u + side, v + from, 0.05),
                    view.along_v(to - from),
                    view.along_u(0.028),
                )
            };
            self.canvas.para(at, long, wide, &Fill::light(colour, 0.6));
        }
        self.power(1.0);
    }

    /// Gas burning off over a chimney of a plant.
    pub(super) fn flare(&mut self, city: &City, lot: &Lot) {
        let view = self.view;
        // The first chimney, as `plant` has it.
        let mut plant = Dice::at(city.seed, lot.u0, lot.v0, 27);
        let (u, v) = (
            lot.u0 as f64 + 0.64,
            lot.v0 as f64 + (lot.v1 - lot.v0) as f64 * 0.72 + 0.14,
        );
        let foot = plant.between(2.2, 3.2);
        let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 135);
        let high = dice.between(0.7, 1.0);
        let parts = 9;
        for n in 0..parts {
            let t = f64::from(n) / f64::from(parts);
            let z = foot + 0.04 + high * t;
            // Wide a little over its foot, and torn away by the wind.
            let wide = 0.13 * (0.6 + 1.6 * t) * (1.0 - t).max(0.12);
            let (x, y) = view.at(u + 0.22 * t * t, v - 0.22 * t * t, z);
            let colour = lerp_col([1.0, 0.86, 0.6], [1.0, 0.36, 0.08], t);
            self.canvas.depth = Depth::flat(Face::Air, z);
            self.power(3.4 * (1.0 - 0.6 * t));
            let (w, h) = (wide * view.step, high / f64::from(parts) * view.step * 1.15);
            self.canvas.para(
                (x - w, y - h),
                (2.0 * w, 0.0),
                (0.0, h),
                &Fill::light(colour, 0.85),
            );
        }
        self.power(1.0);
    }

    /// The signs on a part of a building.
    fn signs(&mut self, dice: &mut Dice, look: &Look, m: &Mass, left: &Plane, right: &Plane) {
        let tall = m.z1 - m.z0;
        let chance = 0.03 + 0.45 * look.bright * look.bright;
        // A blade that stands out from the wall on the right.
        if tall > 1.3 && dice.roll() < chance {
            let big = tall > 5.0 && dice.roll() < 0.4;
            let wide: f64 = if big { 0.42 } else { 0.24 };
            let each = wide * 1.25;
            let most = ((tall - 0.4) / each)
                .floor()
                .min(if big { 9.0 } else { 12.0 });
            let count = (most * dice.between(0.55, 1.0)).floor().max(2.0) as usize;
            let long = count as f64 * each + 0.08;
            let z1 = m.z1 - dice.between(0.1, (tall - long).max(0.12));
            let z0 = (z1 - long).max(m.z0 + 0.05);
            let blade = Plane {
                u: m.u1,
                v: m.v1 - dice.between(0.1, 0.8) * (m.v1 - m.v0),
                along_u: true,
                way: 1.0,
                len: wide,
                z0,
                z1,
                face: Face::Left,
            };
            let colour = if dice.roll() < 0.7 {
                look.neon[0]
            } else {
                look.neon[1]
            };
            self.patch(
                &blade,
                0.0,
                wide + 0.03,
                z0,
                z1,
                &Fill::flat(scale(colour, 0.14)),
            );
            self.power(2.5);
            let text = lerp_col(colour, [1.0; 3], 0.25);
            for n in 0..count {
                let z = z0 + 0.04 + n as f64 * each;
                self.glyph(
                    dice,
                    &blade,
                    0.05,
                    z + each * 0.1,
                    wide - 0.07,
                    each * 0.8,
                    text,
                );
            }
            self.power(1.0);
            self.tube_light(&blade, wide, wide + 0.035, z0, z1, colour, 1.0);
        }
        // A billboard high on a wall.
        let wants = match look.front {
            Front::Blind => 1.6,
            _ => 0.35,
        };
        if tall > 2.5 && dice.roll() < chance * wants {
            let on = if dice.roll() < 0.5 { left } else { right };
            if on.len > 0.7 {
                let wide = (on.len * dice.between(0.6, 0.88)).min(2.4);
                let high = (wide * dice.between(0.5, 0.95)).min(tall * 0.45);
                let s = dice.between(0.05, (on.len - wide - 0.05).max(0.06));
                let z = m.z0 + (tall - high - 0.15) * dice.between(0.55, 1.0);
                self.billboard(dice, look, on, (s, z, wide, high));
            }
        }
    }

    /// A screen: a scene of a few blocks of light, and writing under it.
    fn billboard(
        &mut self,
        dice: &mut Dice,
        look: &Look,
        on: &Plane,
        (s, z, wide, high): (f64, f64, f64, f64),
    ) {
        let frame = Fill::flat(scale(look.wall[0], 0.4));
        self.patch(
            on,
            s - 0.05,
            s + wide + 0.05,
            z - 0.05,
            z + high + 0.05,
            &frame,
        );
        let (one, two) = if dice.roll() < 0.5 {
            (look.neon[0], look.neon[1])
        } else {
            (look.neon[1], look.neon[0])
        };
        let back = Fill {
            from: scale(one, 0.75),
            to: scale(two, 0.35),
            emit: 1.0,
            alpha: 0.96,
        };
        self.power(0.55);
        self.patch(on, s, s + wide, z, z + high, &back);
        // A shape that could be a face, a bottle or a ship.
        let mid = s + wide * dice.between(0.3, 0.7);
        let rows = 7;
        let mut half = wide * dice.between(0.05, 0.14);
        for row in 0..rows {
            let y = z + high * (0.32 + 0.6 * f64::from(row) / f64::from(rows));
            half = (half + wide * dice.between(-0.05, 0.06)).clamp(wide * 0.03, wide * 0.22);
            self.power(if row % 3 == 2 { 0.7 } else { 1.3 });
            self.patch(
                on,
                (mid - half).max(s),
                (mid + half).min(s + wide),
                y,
                y + high * 0.6 / f64::from(rows),
                &Fill::light(lerp_col(two, [1.0; 3], 0.4), 0.9),
            );
        }
        self.power(1.5);
        let count = ((wide / (high * 0.24)) as usize).clamp(2, 9);
        let each = (wide - 0.1) / count as f64;
        for n in 0..count {
            if dice.roll() < 0.85 {
                let at = s + 0.05 + n as f64 * each;
                self.glyph(
                    dice,
                    on,
                    at,
                    z + high * 0.06,
                    each * 0.78,
                    high * 0.2,
                    [1.0; 3],
                );
            }
        }
        self.power(1.0);
        // The rows of the screen.
        let line = Fill {
            alpha: 0.22,
            ..Fill::flat([0.0; 3])
        };
        let mut y = z;
        while y < z + high {
            self.patch(on, s, s + wide, y, y + 0.018, &line);
            y += 0.055;
        }
    }

    /// A small box on a roof.
    #[allow(clippy::too_many_arguments)]
    fn unit(&mut self, u: f64, v: f64, z: f64, wide: f64, deep: f64, high: f64, look: &Look) {
        let k = 1.25;
        self.boxed(
            u,
            v,
            u + wide,
            v + deep,
            z,
            z + high,
            &[
                Fill::flat(scale(look.wall[0], k)),
                Fill::flat(scale(look.wall[1], k)),
                Fill::flat(scale(look.roof, 1.5)),
            ],
        );
    }

    /// The roof of a part and what stands on it. `on_top` is the part that
    /// goes on from here.
    #[allow(clippy::too_many_arguments)]
    fn top(
        &mut self,
        dice: &mut Dice,
        look: &Look,
        m: &Mass,
        on_top: Option<&Mass>,
        top: f64,
        crest: Crest,
    ) {
        let so = self.so;
        let view = self.view;
        let (wide, deep) = (m.u1 - m.u0, m.v1 - m.v0);
        let slab = |painter: &mut Self, by: f64, colour: Rgb| {
            painter.canvas.depth = Depth::flat(Face::Roof, m.z1);
            painter.canvas.para(
                view.at(m.u0 + by, m.v0 + by, m.z1),
                view.along_u(wide - 2.0 * by),
                view.along_v(deep - 2.0 * by),
                &Fill::flat(colour),
            );
        };
        // The rim, and the roof a little lower inside it.
        slab(self, 0.0, scale(look.roof, 1.45));
        slab(self, 0.045, scale(look.roof, 0.85));
        if wide.min(deep) < 0.35 {
            return;
        }
        if crest == Crest::Pad {
            self.pad(dice, look, m);
            return;
        }
        if crest == Crest::Greenhouse {
            self.greenhouse(dice, look, m);
            return;
        }
        if dice.roll() < 0.12 + 0.2 * look.bright {
            let at = [
                dice.between(m.u0 + 0.2, m.u1 - 0.1),
                dice.between(m.v0 + 0.2, m.v1 - 0.1),
                m.z1 + 0.3,
            ];
            let (high, dense) = (dice.between(2.0, 4.0), dice.between(0.4, 0.8));
            self.list().steam.push((at, high, dense));
        }
        // Everything stands clear of the part that goes on.
        let free = |u: f64, v: f64, w: f64, d: f64| {
            on_top.is_none_or(|o| {
                u + w < o.u0 - 0.02 || u > o.u1 + 0.02 || v + d < o.v0 - 0.02 || v > o.v1 + 0.02
            })
        };
        let mut things: Vec<(f64, f64, f64, f64, f64)> = Vec::new();
        for _ in 0..2 + ((wide * deep) * dice.between(1.0, 3.0)) as usize {
            let (w, d) = (dice.between(0.12, 0.3), dice.between(0.12, 0.3));
            if w + 0.16 > wide || d + 0.16 > deep {
                continue;
            }
            let u = dice.between(m.u0 + 0.08, m.u1 - 0.08 - w);
            let v = dice.between(m.v0 + 0.08, m.v1 - 0.08 - d);
            let high = dice.between(0.05, 0.14);
            let clear = things.iter().all(|t| {
                u + w + 0.03 < t.0
                    || u > t.0 + t.2 + 0.03
                    || v + d + 0.03 < t.1
                    || v > t.1 + t.3 + 0.03
            });
            if clear && free(u, v, w, d) {
                things.push((u, v, w, d, high));
            }
        }
        things.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        // Pipes between them.
        for pair in things.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let pipe = Fill::flat(scale(look.roof, 1.9));
            let (au, av) = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
            let (bu, bv) = (b.0 + b.2 / 2.0, b.1 + b.3 / 2.0);
            if on_top.is_some() {
                break;
            }
            self.canvas.depth = Depth::flat(Face::Roof, m.z1);
            let wide = (0.9 * so).max(0.4);
            self.canvas
                .line(view.at(au, av, m.z1), view.at(bu, av, m.z1), wide, &pipe);
            self.canvas
                .line(view.at(bu, av, m.z1), view.at(bu, bv, m.z1), wide, &pipe);
        }
        for (u, v, w, d, high) in things {
            if dice.roll() < 0.08 {
                // A skylight.
                self.canvas.depth = Depth::flat(Face::Roof, m.z1);
                self.power(0.5);
                self.canvas.para(
                    view.at(u, v, m.z1),
                    view.along_u(w),
                    view.along_v(d),
                    &Fill::light(look.light, 0.9),
                );
                self.power(1.0);
                continue;
            }
            self.unit(u, v, m.z1, w, d, high, look);
            if w > 0.2 && d > 0.2 {
                // A fan in its top.
                self.canvas.depth = Depth::flat(Face::Roof, m.z1 + high);
                self.canvas.para(
                    view.at(u + w * 0.22, v + d * 0.22, m.z1 + high),
                    view.along_u(w * 0.56),
                    view.along_v(d * 0.56),
                    &Fill::flat(scale(look.roof, 0.6)),
                );
            }
        }
        if on_top.is_some() || (m.z1 - top).abs() > 0.01 {
            return;
        }
        if m.z1 > 5.0 && dice.roll() < 0.4 {
            // Masts, close together.
            let (cu, cv) = (dice.between(m.u0, m.u1), dice.between(m.v0, m.v1));
            let (cu, cv) = (lean(cu, m.u0, m.u1), lean(cv, m.v0, m.v1));
            let steel = Fill::flat(scale(look.wall[1], 1.7));
            let mut highest = (cu, cv, 0.0);
            for _ in 0..2 + dice.below(4) {
                let (u, v) = (
                    (cu + dice.between(-0.12, 0.12)).clamp(m.u0, m.u1),
                    (cv + dice.between(-0.12, 0.12)).clamp(m.v0, m.v1),
                );
                let high = dice.between(0.3, 1.5);
                self.canvas.depth = Depth::flat(Face::Air, m.z1 + high / 2.0);
                self.canvas.line(
                    view.at(u, v, m.z1),
                    view.at(u, v, m.z1 + high),
                    (0.8 * so).max(0.4),
                    &steel,
                );
                if high > highest.2 {
                    highest = (u, v, high);
                }
            }
            if m.z1 > 7.0 {
                self.canvas.depth = Depth::flat(Face::Air, m.z1 + highest.2);
                self.canvas.dot(
                    view.at(highest.0, highest.1, m.z1 + highest.2),
                    2.4 * so,
                    &Fill::light(hexc("#ff3838"), 0.95),
                );
            }
        }
    }
}

impl Painter<'_> {
    /// A pad for what flies: lights around it, and now and then a car on it.
    fn pad(&mut self, dice: &mut Dice, look: &Look, m: &Mass) {
        let so = self.so;
        let view = self.view;
        let half = ((m.u1 - m.u0).min(m.v1 - m.v0) / 2.0 - 0.15).min(0.75);
        let (cu, cv) = ((m.u0 + m.u1) / 2.0, (m.v0 + m.v1) / 2.0);
        let z = m.z1 + 0.12;
        let deck = scale(look.roof, 1.15);
        self.boxed(
            cu - half,
            cv - half,
            cu + half,
            cv + half,
            m.z1,
            z,
            &[
                Fill::flat(scale(look.wall[0], 0.9)),
                Fill::flat(scale(look.wall[1], 1.2)),
                Fill::flat(deck),
            ],
        );
        self.canvas.depth = Depth::flat(Face::Roof, z);
        let colour = look.neon[usize::from(dice.roll() < 0.4)];
        // A ring of eight sides.
        let (r, cut) = (half * 0.72, half * 0.3);
        let corners = [
            (r, -cut),
            (r, cut),
            (cut, r),
            (-cut, r),
            (-r, cut),
            (-r, -cut),
            (-cut, -r),
            (cut, -r),
        ];
        self.power(1.0);
        for n in 0..8 {
            let (a, b) = (corners[n], corners[(n + 1) % 8]);
            self.canvas.line(
                view.at(cu + a.0, cv + a.1, z),
                view.at(cu + b.0, cv + b.1, z),
                (1.5 * so).max(0.5),
                &Fill::light(colour, 0.92),
            );
        }
        // The mark in it, and the lamps at its corners.
        self.power(0.8);
        for (u0, v0, w, d) in [
            (-0.34, -0.34, 0.68, 0.12),
            (-0.34, -0.1, 0.12, 0.44),
            (0.0, -0.1, 0.34, 0.12),
            (0.22, 0.02, 0.12, 0.32),
        ] {
            self.canvas.para(
                view.at(cu + u0 * r, cv + v0 * r, z),
                view.along_u(w * r),
                view.along_v(d * r),
                &Fill::light(look.light, 0.8),
            );
        }
        self.power(2.0);
        for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let at = view.at(cu + u * half * 0.92, cv + v * half * 0.92, z + 0.03);
            self.canvas
                .dot(at, 2.4 * so, &Fill::light(look.light, 0.95));
        }
        self.power(1.0);
        if dice.roll() < 0.6 {
            let body = scale(duller(dice.pick(&look.neon), 0.3), 0.3);
            let (u, v) = (cu - 0.2, cv - 0.1);
            self.boxed(
                u,
                v,
                u + 0.42,
                v + 0.2,
                z + 0.03,
                z + 0.11,
                &[
                    Fill::flat(scale(body, 0.8)),
                    Fill::flat(body),
                    Fill::flat(scale(body, 1.4)),
                ],
            );
            self.boxed(
                u + 0.1,
                v + 0.03,
                u + 0.3,
                v + 0.17,
                z + 0.11,
                z + 0.17,
                &[
                    Fill::light(look.light, 0.6),
                    Fill::flat(scale(body, 0.5)),
                    Fill::flat(scale(body, 0.7)),
                ],
            );
        }
    }

    /// Food under grow lights: glass, and rows of green or of the quarter's
    /// colour in it.
    fn greenhouse(&mut self, dice: &mut Dice, look: &Look, m: &Mass) {
        let (u0, v0, u1, v1) = (m.u0 + 0.12, m.v0 + 0.12, m.u1 - 0.12, m.v1 - 0.12);
        let colour = look.neon[usize::from(dice.roll() < 0.3)];
        let rows = (((v1 - v0) / 0.15) as usize).max(1);
        let each = (v1 - v0) / rows as f64;
        for n in 0..rows {
            let v = v0 + n as f64 * each;
            self.power(dice.between(0.12, 0.36));
            let soft = |by: f64| Fill {
                from: scale(colour, by),
                to: colour,
                emit: 1.0,
                alpha: 0.9,
            };
            self.boxed(
                u0,
                v,
                u1,
                v + each * 0.72,
                m.z1,
                m.z1 + 0.13,
                &[soft(0.6), soft(0.7), soft(0.8)],
            );
            self.power(1.0);
            // The frames of the glass.
            let frame = Fill::flat(scale(look.roof, 0.7));
            let bars = ((u1 - u0) / 0.14) as usize;
            self.canvas.depth = Depth::flat(Face::Roof, m.z1 + 0.13);
            let view = self.view;
            for bar in 1..bars {
                let u = u0 + (u1 - u0) * bar as f64 / bars as f64;
                self.canvas.para(
                    view.at(u - 0.012, v, m.z1 + 0.13),
                    view.along_u(0.024),
                    view.along_v(each * 0.72),
                    &frame,
                );
            }
        }
    }
}

/// The two walls of a part of a building that we see, the left one first.
fn walls(m: &Mass) -> [Plane; 2] {
    let left = Plane {
        u: m.u1,
        v: m.v1,
        along_u: true,
        way: -1.0,
        len: m.u1 - m.u0,
        z0: m.z0,
        z1: m.z1,
        face: Face::Left,
    };
    let right = Plane {
        along_u: false,
        len: m.v1 - m.v0,
        face: Face::Right,
        ..left
    };
    [left, right]
}

/// The parts of the building on a lot.
fn shape(city: &City, lot: &Lot, height: f64) -> Vec<Mass> {
    let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 132);
    masses(
        &mut dice,
        (lot.u0 as f64, lot.v0 as f64, lot.u1 as f64, lot.v1 as f64),
        height,
    )
}

/// A place on a roof, kept off its edge.
fn lean(x: f64, from: f64, to: f64) -> f64 {
    from + (to - from) * (0.25 + 0.5 * (x - from) / (to - from).max(1e-6))
}

/// The parts a building on a lot is made of, in the order they are drawn.
fn masses(dice: &mut Dice, (lu0, lv0, lu1, lv1): (f64, f64, f64, f64), height: f64) -> Vec<Mass> {
    let inset = 0.12;
    let base = Mass {
        u0: lu0 + inset,
        v0: lv0 + inset,
        u1: lu1 - inset,
        v1: lv1 - inset,
        z0: 0.0,
        z1: (height / FLOOR).round().max(1.0) * FLOOR,
    };
    let whole = |z: f64| (z / FLOOR).round().max(1.0) * FLOOR;
    let (wide, deep) = (base.u1 - base.u0, base.v1 - base.v0);
    let roll = dice.roll();
    if wide.min(deep) > 2.2 && height > 2.0 && dice.roll() < 0.4 {
        // The seat of a company: a pyramid of many steps, cut off at the top.
        let high = whole(height.clamp(3.0, 9.0) * 1.15);
        let steps = 7 + dice.below(4);
        let end = dice.between(0.26, 0.4);
        let mut parts = Vec::new();
        let mut z0 = 0.0;
        for n in 0..steps {
            let t = n as f64 / steps as f64;
            let z1 = whole(high * (n + 1) as f64 / steps as f64);
            let (du, dv) = (wide * (1.0 - end) * t / 2.0, deep * (1.0 - end) * t / 2.0);
            if z1 > z0 {
                parts.push(Mass {
                    u0: base.u0 + du,
                    v0: base.v0 + dv,
                    u1: base.u1 - du,
                    v1: base.v1 - dv,
                    z0,
                    z1,
                });
            }
            z0 = z1;
        }
        return parts;
    }
    if height > 5.0 && wide.max(deep) > 1.7 && roll < 0.12 {
        // Two towers on one foot.
        let foot = Mass {
            z1: whole(dice.between(0.6, 1.4)),
            ..base
        };
        let other = whole(foot.z1 + (base.z1 - foot.z1) * dice.between(0.6, 0.92));
        let (a, b) = if dice.roll() < 0.5 {
            (base.z1, other)
        } else {
            (other, base.z1)
        };
        let gap = 0.42;
        let (one, two) = if wide > deep {
            (
                Mass {
                    u1: base.u0 + wide * gap,
                    ..base
                },
                Mass {
                    u0: base.u1 - wide * gap,
                    ..base
                },
            )
        } else {
            (
                Mass {
                    v1: base.v0 + deep * gap,
                    ..base
                },
                Mass {
                    v0: base.v1 - deep * gap,
                    ..base
                },
            )
        };
        return vec![
            foot,
            Mass {
                z0: foot.z1,
                z1: a,
                ..one
            },
            Mass {
                z0: foot.z1,
                z1: b,
                ..two
            },
        ];
    }
    if height > 4.0 && wide.min(deep) > 0.9 && roll < 0.45 {
        // A tower at the back of a low part.
        let foot = Mass {
            z1: whole(dice.between(0.6, 1.8)),
            ..base
        };
        let (a, b) = (dice.between(0.62, 0.85), dice.between(0.62, 0.85));
        let tower = Mass {
            u1: base.u0 + wide * a,
            v1: base.v0 + deep * b,
            z0: foot.z1,
            ..base
        };
        return vec![foot, tower];
    }
    if height > 5.0 && roll < 0.8 {
        // Set back from the street once or twice, more in front than behind.
        let mut parts = Vec::new();
        let mut now = base;
        for _ in 0..=dice.below(2) {
            let z1 = whole(now.z0 + (base.z1 - now.z0) * dice.between(0.35, 0.65));
            if z1 >= base.z1 - FLOOR {
                break;
            }
            parts.push(Mass { z1, ..now });
            let take = |dice: &mut Dice, len: f64| {
                (len * dice.between(0.12, 0.3), len * dice.between(0.0, 0.08))
            };
            let (u, v) = (take(dice, now.u1 - now.u0), take(dice, now.v1 - now.v0));
            now = Mass {
                u0: now.u0 + u.1,
                v0: now.v0 + v.1,
                u1: now.u1 - u.0,
                v1: now.v1 - v.0,
                z0: z1,
                z1: base.z1,
            };
        }
        parts.push(now);
        return parts;
    }
    vec![base]
}
