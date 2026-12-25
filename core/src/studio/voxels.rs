//! Voxels: games of eight bits that never were, built out of blocks.

use super::light::{Eye, Ray, stars};
use super::maths::{V3, exp, fbm2, hash, mix, sin, smooth, v3};
use super::pixels::Critter;
use super::solid::detail;
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "voxels",
    title: "Voxels",
    about: "Worlds of old games that never were, built out of blocks",
    style_hint: "Which game it is",
    styles: &[
        Style {
            name: "hills",
            about: "run and jump over green hills",
        },
        Style {
            name: "dungeon",
            about: "rooms under the ground, by torchlight",
        },
        Style {
            name: "swarm",
            about: "creatures coming down in rows",
        },
        Style {
            name: "highway",
            about: "a road into the setting sun",
        },
    ],
    palettes: &[
        Palette {
            name: "overworld",
            colours: [
                "#1a3a78", "#8fc4f0", "#fff4d8", "#4fae3c", "#ffb82e", "#e8503a",
            ],
        },
        Palette {
            name: "bonusstage",
            colours: [
                "#2a1048", "#d880c8", "#ffeef6", "#28b8a8", "#ffd23c", "#ff4f8f",
            ],
        },
        Palette {
            name: "handheld",
            colours: [
                "#0f2a14", "#7f9a30", "#e6f2a8", "#4a8a2c", "#c8e04a", "#8a5a2a",
            ],
        },
        Palette {
            name: "lavalevel",
            colours: [
                "#160408", "#a83a28", "#ffe2b8", "#6a4a58", "#ff7a1c", "#ffd23a",
            ],
        },
        Palette {
            name: "icelevel",
            colours: [
                "#061a38", "#7ab0e0", "#f2faff", "#a4d0e8", "#5ae0e8", "#c060e8",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "blocks",
            title: "Blocks",
            hint: "How large the blocks are",
            min: 0.6,
            max: 1.6,
        },
        Slider {
            key: "life",
            title: "Life",
            hint: "How much lives and lies about",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "lamps",
            title: "Lamps",
            hint: "How bright what glows is",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "How soon the distance fades",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

const HILLS: usize = 0;
const DUNGEON: usize = 1;
const SWARM: usize = 2;

/// What a block is made of; 0 is air.
type Kind = u8;
const GRASS: Kind = 1;
const EARTH: Kind = 2;
const STONE: Kind = 3;
const LEAF: Kind = 4;
const WOOD: Kind = 5;
const BRICK: Kind = 6;
const WATER: Kind = 7;
const CLOUD: Kind = 8;
const DARK: Kind = 9;
const PALE: Kind = 10;
const TAR: Kind = 11;
const RED: Kind = 12;
const GOLD: Kind = 13;
const GLOSS: Kind = 14;
/// From here on they glow: four colours, one after the other.
const LIT: Kind = 20;
/// These glow too, but are too many to light what is around them.
const PANE: Kind = 24;
const KINDS: usize = 28;

/// Blocks to one cell of the lattice of light.
const COARSE: usize = 4;

struct Blocks {
    w: usize,
    h: usize,
    d: usize,
    at: Vec<Kind>,
}

impl Blocks {
    fn new(w: usize, h: usize, d: usize) -> Blocks {
        Blocks {
            w,
            h,
            d,
            at: vec![0; w * h * d],
        }
    }

    fn get(&self, x: i32, y: i32, z: i32) -> Kind {
        if x < 0 || y < 0 || z < 0 {
            return 0;
        }
        let (x, y, z) = (x as usize, y as usize, z as usize);
        if x >= self.w || y >= self.h || z >= self.d {
            return 0;
        }
        self.at[(y * self.d + z) * self.w + x]
    }

    fn put(&mut self, x: i32, y: i32, z: i32, kind: Kind) {
        if x < 0 || y < 0 || z < 0 {
            return;
        }
        let (x, y, z) = (x as usize, y as usize, z as usize);
        if x < self.w && y < self.h && z < self.d {
            self.at[(y * self.d + z) * self.w + x] = kind;
        }
    }

    fn fill(&mut self, from: [i32; 3], size: [i32; 3], kind: Kind) {
        for y in from[1]..from[1] + size[1] {
            for z in from[2]..from[2] + size[2] {
                for x in from[0]..from[0] + size[0] {
                    self.put(x, y, z, kind);
                }
            }
        }
    }

    /// Round, with radii `r`.
    fn lump(&mut self, at: [i32; 3], r: [f32; 3], kind: Kind, sheet: i32) {
        let reach = r.map(|r| r.ceil() as i32);
        for y in -reach[1]..=reach[1] {
            for z in -reach[2]..=reach[2] {
                for x in -reach[0]..=reach[0] {
                    let (a, b, c) = (x as f32 / r[0], y as f32 / r[1], z as f32 / r[2]);
                    if a * a + b * b + c * c < 0.86 + 0.28 * hash(x + 60 * y, z, sheet) {
                        self.put(at[0] + x, at[1] + y, at[2] + z, kind);
                    }
                }
            }
        }
    }

    /// A creature standing upright, `at` its left foot, `scale` blocks to a
    /// dot.
    fn critter(&mut self, sort: i32, at: [i32; 3], scale: i32, deep: i32, kind: Kind) {
        let critter = Critter::new(sort);
        for v in 0..critter.h {
            for u in 0..critter.w {
                let kind = match critter.at(u, v) {
                    0 => continue,
                    1 => kind,
                    _ => PALE,
                };
                let from = [
                    at[0] + u * scale,
                    at[1] + (critter.h - 1 - v) * scale,
                    at[2],
                ];
                self.fill(from, [scale, scale, deep], kind);
            }
        }
    }

    /// The first block along a ray, and the side it is entered by.
    fn trace(&self, ray: Ray, from: f32, to: f32) -> Option<Hit> {
        let o = [ray.o.x, ray.o.y, ray.o.z];
        let d = [ray.d.x, ray.d.y, ray.d.z];
        let size = [self.w as f32, self.h as f32, self.d as f32];
        let (mut t, mut end, mut axis) = (from, to, 1);
        for k in 0..3 {
            if d[k].abs() < 1e-7 {
                if o[k] < 0.0 || o[k] >= size[k] {
                    return None;
                }
                continue;
            }
            let (a, b) = (-o[k] / d[k], (size[k] - o[k]) / d[k]);
            if a.min(b) > t {
                (t, axis) = (a.min(b), k);
            }
            end = end.min(a.max(b));
        }
        if t >= end {
            return None;
        }
        let p = ray.at(t + 1e-3);
        let mut cell = [p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32];
        let step = d.map(|d| if d > 0.0 { 1 } else { -1 });
        let mut next = [0.0f32; 3];
        let pace: [f32; 3] = std::array::from_fn(|k| 1.0 / d[k].abs().max(1e-7));
        for k in 0..3 {
            let edge = cell[k] as f32 + if d[k] > 0.0 { 1.0 } else { 0.0 };
            next[k] = if d[k].abs() < 1e-7 {
                9e9
            } else {
                (edge - o[k]) / d[k]
            };
        }
        while t < end {
            let kind = self.get(cell[0], cell[1], cell[2]);
            if kind != 0 {
                return Some(Hit {
                    t,
                    cell,
                    axis,
                    side: -step[axis],
                    kind,
                });
            }
            axis = if next[0] < next[1] {
                if next[0] < next[2] { 0 } else { 2 }
            } else if next[1] < next[2] {
                1
            } else {
                2
            };
            t = next[axis];
            next[axis] += pace[axis];
            cell[axis] += step[axis];
        }
        None
    }

    /// How open the corners of a side are, at `p` on it.
    fn open(&self, hit: &Hit, p: V3) -> f32 {
        let (u, v) = [(1, 2), (0, 2), (0, 1)][hit.axis];
        let q = [p.x, p.y, p.z];
        let (a, b) = (q[u] - hit.cell[u] as f32, q[v] - hit.cell[v] as f32);
        let full = |i: i32, j: i32| {
            let mut c = hit.cell;
            c[hit.axis] += hit.side;
            c[u] += i;
            c[v] += j;
            let kind = self.get(c[0], c[1], c[2]);
            kind != 0 && kind < LIT
        };
        let corner = |i: i32, j: i32| {
            let (s, t) = (full(i, 0), full(0, j));
            if s && t {
                return 0.25;
            }
            let c = full(i, j);
            1.0 - 0.25 * f32::from(u8::from(s) + u8::from(t) + u8::from(c))
        };
        mix(
            mix(corner(-1, -1), corner(1, -1), a),
            mix(corner(-1, 1), corner(1, 1), a),
            b,
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    t: f32,
    cell: [i32; 3],
    axis: usize,
    side: i32,
    kind: Kind,
}

struct World {
    eye: Eye,
    style: usize,
    cols: Colours,
    blocks: Blocks,
    tints: [V3; KINDS],
    /// The light of what glows, on a lattice.
    glow: Vec<V3>,
    sun: V3,
    sunlight: V3,
    fill: V3,
    haze: f32,
    /// A dot of the sun, the stars and the clouds, as an angle.
    dot: f32,
    sheet: i32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [scale, life, lamps, haze] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet();
    let mut tints = [V3::ZERO; KINDS];
    let grass = c.main;
    let mut set = |k: Kind, v: V3| tints[k as usize] = v;
    set(GRASS, grass * 0.75);
    set(EARTH, c.extra.mix(v3(0.22, 0.12, 0.06), 0.72) * 0.75);
    set(STONE, c.mist.mix(V3::all(0.30), 0.65) * 0.75);
    set(LEAF, grass.mix(c.deep, 0.30) * 0.75);
    set(WOOD, c.accent.mix(v3(0.16, 0.08, 0.04), 0.78));
    set(BRICK, c.extra.mix(c.light, 0.08) * 0.75);
    set(WATER, c.mist.mix(c.deep, 0.45) * 0.55);
    set(CLOUD, c.light * 0.95);
    set(DARK, c.deep * 0.5 + V3::all(0.012));
    set(PALE, c.light * 0.85);
    set(TAR, c.deep * 0.25 + V3::all(0.030));
    set(RED, c.extra * 0.85);
    set(GOLD, c.accent * 0.80);
    set(GLOSS, c.deep * 0.35 + V3::all(0.006));
    for k in 0..4 {
        set(LIT + k, c.turn(k as usize) * 2.6 * lamps);
        set(PANE + k, c.turn(k as usize) * 1.5 * lamps);
    }
    set(LIT + 3, c.light * 2.6 * lamps);
    let make = match b.style {
        HILLS => hills,
        DUNGEON => dungeon,
        SWARM => swarm,
        _ => highway,
    };
    let (blocks, eye) = make(b, side, sheet, 1.0 / scale, life);
    let (sun, sunlight, fill) = match b.style {
        HILLS => (
            v3(-side * 0.62, 0.62, -0.42).unit(),
            c.light * 3.1,
            c.mist * 0.42 + c.deep * 0.25,
        ),
        DUNGEON => (
            v3(-side * 0.35, 0.86, 0.36).unit(),
            c.mist.mix(c.light, 0.3) * 0.20,
            c.mist * 0.05 + c.deep * 0.05,
        ),
        SWARM => (
            v3(-side * 0.55, 0.52, -0.62).unit(),
            c.light * 0.9,
            c.mist * 0.10 + c.deep * 0.10,
        ),
        _ => (
            v3(side * 0.22, 0.20, 0.95).unit(),
            c.accent.mix(c.light, 0.4) * 1.5,
            c.mist * 0.24 + c.deep * 0.35,
        ),
    };
    let glow = shine(&blocks, &tints);
    Box::new(World {
        dot: eye.tan / 75.0,
        eye,
        style: b.style,
        cols: c,
        blocks,
        tints,
        glow,
        sun,
        sunlight,
        fill,
        haze,
        sheet,
    })
}

/// The light of all that glows, on a lattice of cells.
fn shine(blocks: &Blocks, tints: &[V3; KINDS]) -> Vec<V3> {
    const REACH: i32 = 9;
    let (w, h, d) = (
        blocks.w / COARSE + 1,
        blocks.h / COARSE + 1,
        blocks.d / COARSE + 1,
    );
    let mut from = vec![V3::ZERO; w * h * d];
    for y in 0..blocks.h {
        for z in 0..blocks.d {
            let row = &blocks.at[(y * blocks.d + z) * blocks.w..][..blocks.w];
            for (x, &kind) in row.iter().enumerate() {
                if (LIT..PANE).contains(&kind) {
                    let i = (y / COARSE * d + z / COARSE) * w + x / COARSE;
                    from[i] += tints[kind as usize];
                }
            }
        }
    }
    let mut out = vec![V3::ZERO; w * h * d];
    for (i, &light) in from.iter().enumerate() {
        if light.max() <= 0.0 {
            continue;
        }
        let (x, z, y) = ((i % w) as i32, (i / w % d) as i32, (i / w / d) as i32);
        for b in -REACH..=REACH {
            for c in -REACH..=REACH {
                for a in -REACH..=REACH {
                    let (u, v, n) = (x + a, y + b, z + c);
                    let within = (0..w as i32).contains(&u)
                        && (0..h as i32).contains(&v)
                        && (0..d as i32).contains(&n);
                    let far = (a * a + b * b + c * c) as f32;
                    let edge = 1.0 - far / (REACH * REACH) as f32;
                    if within && edge > 0.0 {
                        let k = edge * edge * 0.030 / (far + 0.6);
                        out[(v as usize * d + n as usize) * w + u as usize] += light * k;
                    }
                }
            }
        }
    }
    out
}

/// A tree on the ground at `y`.
fn tree(w: &mut Blocks, [x, y, z]: [i32; 3], own: f32, sheet: i32) {
    let high = 5 + (own * 6.0) as i32;
    w.fill([x, y, z], [2, high + 2, 2], WOOD);
    let r = 3.6 + 2.4 * own;
    w.lump([x + 1, y + high + 3, z + 1], [r, r * 0.8, r], LEAF, sheet);
    for i in 0..4 {
        let own = |k| (hash(i, k, sheet) * 7.0) as i32 - 3;
        w.put(
            x + own(1),
            y + high + 2 + own(2).abs(),
            z - r as i32 + 1,
            RED,
        );
    }
}

/// A gem hanging in the air.
fn gem(w: &mut Blocks, [x, y, z]: [i32; 3], kind: Kind) {
    for j in -2i32..=2 {
        for i in -2i32..=2 {
            if i.abs() + j.abs() <= 2 {
                w.put(x + i, y + j, z, kind);
            }
        }
    }
}

fn hills(b: &mut Brief, side: f32, sheet: i32, scale: f32, life: f32) -> (Blocks, Eye) {
    let tan = 0.27;
    let across = ((2.0 * 300.0 * tan * b.wide + 60.0) * scale.max(0.8)).clamp(120.0, 1000.0) as i32;
    let (w, h, d) = (across, 84, 150);
    let mut at = Blocks::new(w as usize, h as usize, d as usize);
    let own = |i: i32, k: i32| hash(i, k, sheet);
    // Along the front they play; behind it the hills rise.
    let seg = |x: i32| x.div_euclid(18);
    let front = |x: i32| {
        let i = seg(x);
        if own(i, 0) < 0.16 && own(i - 1, 0) >= 0.16 {
            4
        } else {
            10 + (own(i / 2, 1) * 3.0) as i32 * 4
        }
    };
    let ground = |x: i32, z: i32| {
        if z < 24 {
            return front(x);
        }
        let up = smooth(24.0, 120.0, z as f32);
        let hill = 0.5 + 0.9 * fbm2(x as f32 * 0.014, z as f32 * 0.020, sheet, 3);
        let y = 9.0 + 6.0 * up + (10.0 + 40.0 * up) * hill.max(0.0);
        ((y / 3.0) as i32 * 3).clamp(3, h - 20)
    };
    for x in 0..w {
        for z in 0..d {
            let top = ground(x, z);
            for y in 0..top {
                let deep = top - y;
                let edge = if z < 24 { 2 } else { 4 } + i32::from(hash(x, z / 2, sheet + 1) < 0.4);
                let kind = if deep <= edge {
                    GRASS
                } else if deep < 9 + (4.0 * hash(x / 3, z / 3, sheet + 2)) as i32 {
                    EARTH
                } else {
                    STONE
                };
                at.put(x, y, z, kind);
            }
            for y in top..7 {
                at.put(x, y, z, WATER);
            }
            if top > 7 && hash(x, z, sheet + 3) < 0.016 * life {
                let flower = [RED, GOLD, PALE][(hash(x, z, sheet + 4) * 3.0) as usize % 3];
                at.put(x, top, z, LEAF);
                at.put(x, top + 1, z, flower);
            }
        }
    }
    // Gems and bones in the cut face of the ground.
    for i in 0..w / 9 {
        let (x, y) = (
            i * 9 + (own(i, 5) * 7.0) as i32,
            1 + (own(i, 6) * 7.0) as i32,
        );
        if y + 5 < front(x) && own(i, 7) < 0.30 + 0.25 * life {
            let kind = LIT + (own(i, 8) * 3.0) as Kind;
            at.fill([x, y, 0], [2, 2, 1], kind);
        }
    }
    for i in 0..w * 3 / 20 {
        let (x, z) = (
            (own(i, 10) * w as f32) as i32,
            28 + (own(i, 11) * (d - 40) as f32) as i32,
        );
        let y = ground(x, z);
        if y > 8 && own(i, 12) < 0.75 {
            tree(&mut at, [x, y, z], own(i, 13), sheet + i);
        }
    }
    // Ledges in the air with gems over them, and those who live there.
    let mut x = 14;
    let mut i = 0;
    while x < w - 30 {
        let long = 3 + (own(i, 20) * 4.0) as i32;
        let y = 27 + (own(i, 21) * 3.0) as i32 * 7;
        for k in 0..long {
            let box_kind = if own(i * 9 + k, 22) < 0.30 {
                GOLD
            } else {
                BRICK
            };
            at.fill([x + k * 5, y, 9], [5, 5, 5], box_kind);
            if box_kind == GOLD {
                // A mark on it that glows.
                at.fill([x + k * 5 + 2, y + 2, 9], [1, 2, 1], LIT + 3);
                at.put(x + k * 5 + 2, y + 1, 9, LIT + 3);
            } else {
                at.fill([x + k * 5 + 4, y, 9], [1, 5, 1], EARTH);
                at.fill([x + k * 5, y + 2, 9], [5, 1, 1], EARTH);
            }
            if own(i * 9 + k, 23) < 0.35 * life + 0.15 {
                gem(&mut at, [x + k * 5 + 2, y + 10, 11], LIT + 1);
            }
        }
        if own(i, 24) < 0.5 * life {
            let kind = [RED, GOLD, PALE][(own(i, 25) * 3.0) as usize % 3];
            let foot = x + long * 5 + 6;
            let y = front(foot).max(front(foot + 10));
            if front(foot) > 7 && front(foot + 10) > 7 {
                at.critter(sheet % 97 + i * 13, [foot, y, 8], 1, 4, kind);
            }
        }
        x += long * 5 + 14 + (own(i, 26) * 22.0) as i32;
        i += 1;
    }
    // A castle on the hills.
    let x = (w as f32 * (0.5 + 0.12 * side)) as i32;
    let z = 92;
    let y = ground(x, z).max(ground(x + 26, z)).min(48);
    at.fill([x - 2, 0, z - 2], [34, y, 20], STONE);
    at.fill([x, y, z], [30, 10, 14], PALE);
    for (i, (u, high)) in [(-3, 20), (11, 28), (25, 17)].into_iter().enumerate() {
        at.fill([x + u, y, z - 2], [8, high, 8], PALE);
        for k in 0..4 {
            at.fill([x + u + k * 2 + k / 2, y + high, z - 2], [1, 2, 8], PALE);
        }
        at.fill([x + u + 3, y + high - 7, z - 2], [2, 4, 1], LIT + 1);
        at.fill([x + u + 4, y + high, z + 1], [1, 7, 1], WOOD);
        at.fill([x + u + 5, y + high + 4, z + 1], [5 - i as i32, 3, 1], RED);
    }
    at.fill([x + 13, y, z - 2], [4, 6, 1], DARK);
    // Clouds.
    for i in 0..w / 34 {
        let (x, y, z) = (
            (own(i, 30) * w as f32) as i32,
            62 + (own(i, 31) * 14.0) as i32,
            50 + (own(i, 32) * 90.0) as i32,
        );
        let r = 6.0 + 6.0 * own(i, 33);
        for k in -1..=1 {
            let r = r * if k == 0 { 1.0 } else { 0.7 };
            let u = x + (k as f32 * r * 1.3) as i32;
            at.lump([u, y, z], [r, 2.6 + 0.12 * r, r * 0.6], CLOUD, sheet + i);
        }
    }
    let mid = w as f32 * 0.5;
    let from = v3(
        mid - side * 34.0 * scale,
        40.0 + 14.0 * scale,
        -128.0 * scale,
    );
    (at, Eye::new(from, v3(mid, 30.0, 30.0), tan))
}

fn dungeon(b: &mut Brief, side: f32, sheet: i32, scale: f32, life: f32) -> (Blocks, Eye) {
    const CELL: i32 = 12;
    const HIGH: i32 = 9;
    let tan = 0.27;
    let nx = (((2.0 * 250.0 * tan * b.wide + 70.0) * scale.max(0.8)) as i32 / CELL).clamp(14, 90);
    let nz = 20;
    let mut at = Blocks::new((nx * CELL) as usize, 26, (nz * CELL) as usize);
    let own = |i: i32, k: i32| hash(i, k, sheet);
    let mut plan = vec![false; (nx * nz) as usize];
    let mut pools = Vec::new();
    let mut last: Option<(i32, i32)> = None;
    for n in 0..nx * 2 {
        let (w, d) = (2 + (own(n, 1) * 3.0) as i32, 2 + (own(n, 2) * 2.4) as i32);
        let x = 1 + ((n as f32 / 2.0 + 3.0 * own(n, 3) - 1.5).max(0.0) as i32).min(nx - w - 2);
        let z = 1 + (own(n, 4) * (nz - d - 2) as f32) as i32;
        for j in z..z + d {
            for i in x..x + w {
                plan[(j * nx + i) as usize] = true;
            }
        }
        if own(n, 5) < 0.4 {
            pools.push((x, z, w, d, n));
        }
        // A passage from the room before.
        let (u, v) = (x + w / 2, z + d / 2);
        if let Some((mut i, mut j)) = last {
            while i != u {
                plan[(j * nx + i) as usize] = true;
                i += (u - i).signum();
            }
            while j != v {
                plan[(j * nx + i) as usize] = true;
                j += (v - j).signum();
            }
        }
        last = Some((u, v));
    }
    let open = |i: i32, j: i32| i >= 0 && j >= 0 && i < nx && j < nz && plan[(j * nx + i) as usize];
    for z in 0..nz * CELL {
        for x in 0..nx * CELL {
            let (i, j) = (x / CELL, z / CELL);
            if open(i, j) {
                // Flags, some of them worn down.
                let shift = z / 6 % 2 * 3;
                let (u, v) = ((x + shift) / 6, z / 6);
                let joint = (x + shift) % 6 == 0 || z % 6 == 0;
                let worn = hash(u, v, sheet + 1);
                at.put(x, 0, z, if joint { DARK } else { STONE });
                if worn > 0.07 && !(joint && worn < 0.45) {
                    at.put(x, 1, z, STONE);
                }
            } else {
                let near = (-1..=1).any(|a| (-1..=1).any(|b| open(i + a, j + b)));
                let top = if near { HIGH } else { HIGH - 2 };
                for y in 0..top {
                    let shift = (y / 3 % 2) * 3;
                    let joint = y % 3 == 0 || (x + z + shift) % 6 == 0;
                    let kind = if !near || y == top - 1 {
                        DARK
                    } else if joint {
                        STONE
                    } else {
                        BRICK
                    };
                    at.put(x, y, z, kind);
                }
            }
        }
    }
    for &(x, z, w, d, n) in &pools {
        let (x0, z0) = (x * CELL + 5, z * CELL + 5);
        let (w, d) = (w * CELL - 10, d * CELL - 10);
        let hot = own(n, 6) < 0.6;
        for v in 0..d {
            for u in 0..w {
                let kind = if hot {
                    // Crusts on what is molten.
                    if hash(u / 2, v / 2, sheet + n) < 0.25 {
                        DARK
                    } else {
                        LIT + 1
                    }
                } else {
                    WATER
                };
                at.put(x0 + u, 1, z0 + v, 0);
                at.put(x0 + u, 0, z0 + v, kind);
            }
        }
        // A bridge over it.
        at.fill([x0 - 1, 1, z0 + d / 2 - 2], [w + 2, 1, 4], WOOD);
    }
    for j in 0..nz {
        for i in 0..nx {
            let n = j * nx + i;
            let (x, z) = (i * CELL, j * CELL);
            if !open(i, j) {
                continue;
            }
            // Torches on the walls behind.
            if !open(i, j + 1) && own(n, 10) < 0.42 {
                at.fill([x + 5, 5, z + CELL - 1], [1, 2, 1], WOOD);
                at.fill([x + 5, 7, z + CELL - 1], [1, 2, 1], LIT + 1);
                at.put(x + 5, 9, z + CELL - 1, LIT + 3);
            }
            let wet = at.get(x + 6, 1, z + 6) == 0;
            if wet {
                continue;
            }
            let pick = own(n, 11);
            let k = 0.06 * life;
            if pick < k {
                // A chest, open.
                at.fill([x + 3, 2, z + 5], [6, 3, 4], WOOD);
                at.fill([x + 4, 4, z + 6], [4, 1, 2], LIT + 1);
                at.fill([x + 3, 5, z + 8], [6, 3, 1], WOOD);
                at.put(x + 5, 3, z + 4, GOLD);
            } else if pick < 2.6 * k {
                let kind = [GRASS, RED, LIT + 2, PALE][(own(n, 12) * 4.0) as usize % 4];
                at.critter(sheet % 89 + n, [x + 1, 2, z + 5], 1, 3, kind);
            } else if pick < 3.4 * k {
                for v in 0..5 {
                    let (a, b) = ((own(n, 20 + v) * 9.0) as i32, (own(n, 30 + v) * 9.0) as i32);
                    at.fill([x + 1 + a, 2, z + 1 + b], [1, 1, 1], GOLD);
                }
            } else if pick > 0.90 {
                // A column.
                at.fill([x + 4, 2, z + 4], [4, HIGH + 1, 4], PALE);
                at.fill([x + 3, 2, z + 3], [6, 1, 6], STONE);
                at.fill([x + 3, HIGH + 2, z + 3], [6, 2, 6], STONE);
            }
        }
    }
    let mid = v3((nx * CELL) as f32 * 0.5, 2.0, (nz * CELL) as f32 * 0.42);
    let from = mid + v3(-side * 62.0, 128.0, -120.0) * scale;
    (at, Eye::new(from, mid, tan))
}

fn swarm(b: &mut Brief, side: f32, sheet: i32, scale: f32, life: f32) -> (Blocks, Eye) {
    let tan = 0.32;
    let w = ((2.0 * 210.0 * tan * b.wide + 60.0) * scale.max(0.8)).clamp(140.0, 1000.0) as i32;
    let (h, d) = (118, 110);
    let mut at = Blocks::new(w as usize, h as usize, d as usize);
    let own = |i: i32, k: i32| hash(i, k, sheet);
    // A polished floor with lines of light.
    for z in 0..d {
        for x in 0..w {
            let line = (x - w / 2).rem_euclid(16) == 0 || z % 16 == 0;
            at.put(x, 0, z, if line { PANE + 2 } else { GLOSS });
        }
    }
    let count = (w / 17).max(3);
    let from = (w - count * 17) / 2;
    for j in 0..5 {
        for i in 0..count {
            let n = j * 200 + i;
            if own(n, 1) < 0.30 - 0.16 * life {
                continue;
            }
            let kind = LIT + [2, 0, 0, 1, 1][j as usize] as Kind;
            let up = (sin(i as f32 * 0.7 + j as f32) * 1.6) as i32;
            let place = [from + i * 17 + 3, 38 + j * 14 + up, 34 + j * 9];
            at.critter(sheet % 97 + (j + 1) / 2 * 31, place, 1, 4, kind);
            // One that has been hit.
            if own(n, 2) < 0.05 {
                for k in 0..26 {
                    let r = |m| (own(n * 40 + k, m) * 15.0) as i32 - 7;
                    let [x, y, z] = place;
                    at.put(x + 5 + r(3), y + 4 + r(4), z + r(5) / 2, LIT + 3);
                }
            } else if own(n, 6) < 0.10 * life {
                let y = 10 + (own(n, 7) * 18.0) as i32;
                at.fill([place[0] + 5, y, place[2]], [1, 7, 1], LIT + 1);
            }
        }
    }
    // Shelters, worn away.
    for i in 0..(w / 46).max(1) {
        let x = i * 46 + 14 + (w % 46) / 2;
        for v in 0..12 {
            for u in 0..18 {
                let arch = v < 5 && (6..12).contains(&u);
                let cut = v > 9 && !(2..16).contains(&u);
                if !arch && !cut && hash(x + u, v, sheet + 8) > 0.16 {
                    at.fill([x + u, 1 + v, 22], [1, 1, 4], GRASS);
                }
            }
        }
    }
    // Whoever holds them off.
    let ships = ((b.wide / 1.9).round() as i32).max(1);
    for i in 0..ships {
        let x = w * (2 * i + 1) / (2 * ships) + (side * 14.0) as i32;
        for (y, half) in [(3, 7), (4, 7), (5, 6), (6, 2), (7, 1), (8, 0)] {
            at.fill([x - half, y, 4], [2 * half + 1, 1, 7], PALE);
        }
        at.fill([x - 7, 3, 3], [2, 2, 1], LIT);
        at.fill([x + 6, 3, 3], [2, 2, 1], LIT);
        at.fill([x, 16, 8], [1, 9, 1], LIT + 3);
        at.fill([x, 34, 14], [1, 9, 1], LIT + 3);
    }
    let mid = w as f32 * 0.5;
    let from = v3(mid - side * 46.0 * scale, 17.0, -104.0 * scale);
    (at, Eye::new(from, v3(mid, 50.0, 40.0), tan))
}

fn highway(b: &mut Brief, side: f32, sheet: i32, scale: f32, life: f32) -> (Blocks, Eye) {
    let tan = 0.36;
    let w = ((2.0 * 230.0 * tan * b.wide + 120.0) * scale.max(0.8)).clamp(240.0, 900.0) as i32;
    let (h, d) = (110, 380);
    let mut at = Blocks::new(w as usize, h as usize, d as usize);
    let own = |i: i32, k: i32| hash(i, k, sheet);
    let mid = |z: i32| {
        let far = z as f32 / d as f32;
        w as f32 * 0.5 + side * 46.0 * far * far
    };
    for z in 0..d {
        let m = mid(z) as i32;
        for x in 0..w {
            let u = x - m;
            let kind = match u.abs() {
                0..=22 => {
                    let lane = (u.abs() == 7 || u.abs() == 8) && z % 18 < 9;
                    let edge = u.abs() == 21;
                    if lane || edge { PALE } else { TAR }
                }
                23..=25 => {
                    if z / 6 % 2 == 0 {
                        RED
                    } else {
                        PALE
                    }
                }
                _ => GRASS,
            };
            at.put(x, 0, z, kind);
            if (23..=25).contains(&u.abs()) {
                at.put(x, 1, z, kind);
            }
        }
    }
    // Houses on both sides, higher further out.
    let mut n = 0;
    for s in [-1i32, 1] {
        for row in 0..((w / 2 - 50) / 30).max(1) {
            let mut z = 40 + (own(row, 3) * 20.0) as i32 + row * 8;
            while z < d - 26 {
                n += 1;
                let (long, high) = (
                    16 + (own(n, 4) * 14.0) as i32,
                    12 + (own(n, 5) * own(n, 6) * (54.0 + 22.0 * row as f32)) as i32,
                );
                let (deep, m) = (20 + (own(n, 7) * 6.0) as i32, mid(z) as i32);
                let x = m + s * (54 + row * 30);
                let x = if s < 0 { x - deep } else { x };
                let body = [DARK, STONE, DARK, BRICK][(own(n, 8) * 4.0) as usize % 4];
                let high = high.min(h - 14);
                at.fill([x, 0, z], [deep, high, long], body);
                at.fill([x + 2, high, z + 2], [deep - 4, 2, long - 4], body);
                let lit = PANE + (own(n, 9) * 4.0) as Kind;
                for y in (4..high - 2).step_by(4) {
                    for k in (2..long.max(deep) - 2).step_by(3) {
                        let on = |q| hash(n * 7 + q, y * 64 + k, sheet) < 0.36;
                        if k < deep - 2 {
                            let kind = if on(1) { lit } else { TAR };
                            at.fill([x + k, y, z], [2, 2, 1], kind);
                        }
                        if k < long - 2 {
                            let kind = if on(2) { lit } else { TAR };
                            let face = if s < 0 { x + deep - 1 } else { x };
                            at.fill([face, y, z + k], [1, 2, 2], kind);
                        }
                    }
                }
                if own(n, 10) < 0.35 {
                    at.fill([x + deep / 2, high, z + long / 2], [1, 10, 1], TAR);
                    at.put(x + deep / 2, high + 10, z + long / 2, LIT);
                }
                z += long + 3 + (own(n, 11) * 16.0) as i32;
            }
        }
        // Palms and lamps along the road.
        for k in 0..d / 44 {
            let z = k * 44 + 14;
            let x = mid(z) as i32 + s * 32;
            for y in 1..24 {
                let bend = (y * y) / 170 * s;
                at.fill([x + bend, y, z], [2, 1, 2], WOOD);
            }
            let top = [x + 3 * s, 24, z];
            for a in 0..8 {
                let (sn, cs) = super::maths::sin_cos(a as f32 * 0.785 + own(k, 12));
                for r in 0..11 {
                    let drop = (r * r) as f32 * 0.075;
                    let (u, v) = (r as f32 * cs, r as f32 * sn);
                    let y = top[1] + 2 - drop as i32;
                    at.fill([top[0] + u as i32, y, top[2] + v as i32], [2, 1, 1], LEAF);
                }
            }
            let z = z + 22;
            let x = mid(z) as i32 + s * 28;
            at.fill([x, 1, z], [1, 22, 1], TAR);
            at.fill([x - if s > 0 { 7 } else { 0 }, 23, z], [8, 1, 1], TAR);
            at.fill([x - 6 * s - 1, 22, z], [3, 1, 2], LIT + 1);
        }
    }
    // The cars.
    let count = (1.0 + 4.5 * life) as i32;
    for i in 0..count {
        let z = 24 + 46 * i + (own(i, 20) * 16.0) as i32;
        let lane = [-15, 0, 15][(own(i, 21) * 3.0) as usize % 3];
        let oncoming = lane < 0;
        let x = mid(z) as i32 + lane - 5;
        let body = [RED, GOLD, PALE, GRASS][((own(i, 22) * 4.0) as usize + i as usize) % 4];
        at.fill([x, 2, z], [11, 4, 21], body);
        at.fill([x + 1, 6, z + 5], [9, 3, 10], DARK);
        at.fill([x + 1, 9, z + 6], [9, 1, 8], body);
        for (u, v) in [(0, 3), (9, 3), (0, 14), (9, 14)] {
            at.fill([x + u, 1, z + v], [2, 3, 4], TAR);
        }
        let lamp = if oncoming { LIT + 3 } else { LIT + 2 };
        at.fill([x + 1, 4, z - 1], [3, 1, 1], lamp);
        at.fill([x + 7, 4, z - 1], [3, 1, 1], lamp);
        at.fill([x + 4, 3, z - 1], [3, 1, 1], PALE);
    }
    let x = mid(0);
    let from = v3(x + side * 11.0, 11.0 + 9.0 * scale, -34.0 * scale);
    (at, Eye::new(from, v3(x + side * 5.0, 24.0, 110.0), tan))
}

impl World {
    /// The light of what glows at a place.
    fn glow(&self, p: V3) -> V3 {
        let at = &self.blocks;
        let (w, h, d) = (at.w / COARSE + 1, at.h / COARSE + 1, at.d / COARSE + 1);
        let f = |v: f32, n: usize| {
            let v = (v / COARSE as f32 - 0.5).clamp(0.0, n as f32 - 1.001);
            (v as usize, v - v.floor())
        };
        let ((x, a), (y, b), (z, c)) = (f(p.x, w), f(p.y, h), f(p.z, d));
        let one = |y: usize, z: usize| {
            let i = (y.min(h - 1) * d + z.min(d - 1)) * w + x;
            self.glow[i].mix(self.glow[i + 1], a)
        };
        let two = |y: usize| one(y, z).mix(one(y, z + 1), c);
        two(y).mix(two(y + 1), b)
    }

    fn sky(&self, d: V3) -> V3 {
        let c = &self.cols;
        // In dots, as large as the sky of a small screen had them.
        let k = self.dot;
        let snap = |v: f32| ((v / k).floor() + 0.5) * k;
        let (x, y) = (snap(d.x / d.z.max(0.2)), snap(d.y));
        match self.style {
            HILLS => {
                let up = ((y * 9.0).floor() / 9.0 + 0.06).clamp(0.0, 1.0);
                c.mist
                    .mix(c.light, 0.40 - 1.2 * up.min(0.33))
                    .mix(c.deep, 0.55 * up)
                    * 0.95
            }
            DUNGEON => V3::ZERO,
            SWARM => {
                let star = stars(d, 0.10, self.sheet, 0.0011);
                let cloud = fbm2(x * 3.0, y * 3.0, self.sheet, 4).max(0.0);
                let steps = (cloud * 7.0).floor() / 7.0;
                c.deep * 0.25 + c.mist * (0.22 * steps) + c.light * (star * 1.2)
            }
            _ => {
                let up = ((y + 0.02) * 22.0).floor() / 22.0;
                let k = up.clamp(0.0, 0.6);
                let sky = c.accent.mix(c.extra, smooth(0.0, 0.18, k)) * 0.9;
                let sky = sky.mix(c.mist * 0.7, smooth(0.10, 0.34, k));
                let sky = sky.mix(c.deep * 0.8, smooth(0.28, 0.60, k));
                // The sun, in stripes.
                let at = (x - self.sun.x * 0.75, y - 0.13);
                let r = (at.0 * at.0 + at.1 * at.1).sqrt();
                let line = ((y * 75.0).rem_euclid(3.0)) < 3.0 - smooth(0.12, -0.12, at.1) * 2.4;
                if r < 0.17 && line {
                    return c.light.mix(c.accent, smooth(0.14, -0.10, at.1)) * 1.7;
                }
                let star = stars(d, 0.05 * smooth(0.2, 0.5, k), self.sheet, 0.0011);
                sky + c.light * star
            }
        }
    }

    fn far(&self, t: f32, d: V3, light: V3) -> V3 {
        let c = &self.cols;
        let (thick, tint) = match self.style {
            HILLS => (0.0008, c.mist.mix(c.light, 0.25) * 0.9),
            DUNGEON => (0.0014, c.mist * 0.07),
            SWARM => (0.0012, c.mist * 0.10),
            _ => (
                0.0019,
                c.accent.mix(c.extra, 0.5) * (0.30 + 0.40 * smooth(0.5, 1.0, d.dot(self.sun))),
            ),
        };
        light.mix(tint, 1.0 - exp(-t * thick * self.haze))
    }

    fn look(&self, ray: Ray, from: f32, px: f32, again: bool) -> (f32, V3) {
        let Some(hit) = self.blocks.trace(ray, from, 2000.0) else {
            return (2000.0, self.below(ray));
        };
        let p = ray.at(hit.t);
        let mut n = [0.0; 3];
        n[hit.axis] = hit.side as f32;
        let n = v3(n[0], n[1], n[2]);
        let [x, y, z] = hit.cell;
        let own = hash(x + 5 * y, z - 3 * y, self.sheet + 50);
        let mut tint = self.tints[hit.kind as usize];
        if hit.kind >= LIT {
            // Brighter in its middle.
            let q = [p.x, p.y, p.z].map(|v| v - v.floor() - 0.5);
            let off =
                q.iter().enumerate().fold(
                    0.0f32,
                    |m, (k, v)| {
                        if k == hit.axis { m } else { m.max(v.abs()) }
                    },
                );
            let edge = 1.0 - 0.45 * smooth(0.30, 0.5, off) * detail(px * hit.t, 0.5);
            return (
                hit.t,
                self.far(hit.t, ray.d, tint * (edge * (0.85 + 0.3 * own))),
            );
        }
        tint *= 0.84 + 0.32 * own;
        // The edges of a block catch or lose the light.
        let see = detail(px * hit.t, 0.30);
        let q = [p.x, p.y, p.z].map(|v| v - v.floor());
        let mut lean = V3::ZERO;
        if see > 0.0 {
            let bend = |v: f32| smooth(0.90, 1.0, v) - smooth(0.10, 0.0, v);
            let k = [bend(q[0]), bend(q[1]), bend(q[2])];
            let mut k = k;
            k[hit.axis] = 0.0;
            lean = v3(k[0], k[1], k[2]) * (0.55 * see);
        }
        let m = (n + lean).unit();
        let open = self.blocks.open(&hit, p);
        let above = p + n * 0.01;
        let sun = n.dot(self.sun).max(0.0);
        let mut light = self.fill * (0.62 + 0.38 * m.y) + self.glow(p + n * 2.0) * 1.0;
        light *= open * open;
        if sun > 0.0 {
            let clear = !again
                || self
                    .blocks
                    .trace(
                        Ray {
                            o: above,
                            d: self.sun,
                        },
                        0.0,
                        400.0,
                    )
                    .is_none();
            if clear {
                light += self.sunlight * m.dot(self.sun).max(0.0);
            }
        }
        let mut out = tint * light;
        // Water and polished stone mirror.
        let shine = match hit.kind {
            WATER => 0.55,
            GLOSS => 0.42,
            TAR => 0.10,
            _ => 0.0,
        };
        if shine > 0.0 && again && hit.axis == 1 {
            let c = 1.0 - ray.d.dot(n).abs();
            let k = shine * (0.10 + 0.90 * c * c * c);
            let wave = if hit.kind == WATER {
                v3(sin(p.z * 2.1 + p.x), 0.0, sin(p.x * 1.7 - p.z)) * 0.02
            } else {
                V3::ZERO
            };
            let d = (ray.d.mirror(n) + wave).unit();
            out = out.mix(self.look(Ray { o: above, d }, 0.0, px, false).1, k);
        }
        (hit.t, self.far(hit.t, ray.d, out))
    }

    /// Where no block is: the ground beyond them, or the sky.
    fn below(&self, ray: Ray) -> V3 {
        if ray.d.y > -1e-3 {
            return self.sky(ray.d);
        }
        let t = -ray.o.y / ray.d.y;
        let tint = match self.style {
            HILLS => self.tints[WATER as usize],
            DUNGEON => self.tints[DARK as usize],
            SWARM => self.tints[GLOSS as usize],
            _ => self.tints[GRASS as usize],
        };
        let light = self.fill + self.sunlight * (self.sun.y * 0.6);
        self.far(t, ray.d, tint * light)
    }
}

impl Stage for World {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                HILLS => 0.95,
                DUNGEON => 1.6,
                SWARM => 1.1,
                _ => 1.15,
            },
            bloom: match self.style {
                HILLS => 0.05,
                _ => 0.14,
            },
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let (t, light) = World::look(self, ray, 0.0, self.eye.tan * px, true);
        let _ = t;
        light.into()
    }
}
