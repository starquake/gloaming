//! Paradox: stairs and bridges with three directions called down.

use super::light::{Ray, ball, bar, block, normal, open_sky, stars};
use super::maths::{V3, fbm, hash, noise, sin, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "paradox",
    title: "Paradox",
    about: "A plaster labyrinth of stairs and arches where three ways are down at once",
    style_hint: "What it is built of, and when",
    styles: &[
        Style {
            name: "plaster",
            about: "smooth walls in a clear afternoon",
        },
        Style {
            name: "night",
            about: "windows lit, the moon out",
        },
        Style {
            name: "garden",
            about: "trees and hedges on every level, whichever way that is",
        },
        Style {
            name: "stone",
            about: "old rough blocks, worn at the edges",
        },
    ],
    palettes: &[
        Palette {
            name: "terracotta",
            colours: [
                "#23495a", "#a8d0cc", "#fff0d4", "#e8946a", "#f8e4c8", "#2f8c8c",
            ],
        },
        Palette {
            name: "sorbet",
            colours: [
                "#6a5a9c", "#f4d0dc", "#fff4e8", "#f4a4b4", "#fce8d8", "#7cc0c8",
            ],
        },
        Palette {
            name: "indigo",
            colours: [
                "#141c44", "#4c5c9c", "#ffe4c0", "#6c78b8", "#d8b890", "#f0a050",
            ],
        },
        Palette {
            name: "chalk",
            colours: [
                "#5c6470", "#d4d8dc", "#ffffff", "#e8e8e4", "#f8f4ec", "#8c949c",
            ],
        },
        Palette {
            name: "olive",
            colours: [
                "#1c3830", "#a4c0a0", "#fff4d8", "#8ca47c", "#e4dcb8", "#d87c4c",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "density",
            title: "Density",
            hint: "How much is built, and how much sky is left",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "scale",
            title: "Size",
            hint: "From a far city to a few rooms close by",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "shadow",
            title: "Shadow",
            hint: "How deep the shadows are",
            min: 0.2,
            max: 1.8,
        },
        Slider {
            key: "green",
            title: "Growth",
            hint: "Trees and hedges",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

/// What stands in a cell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Block,
    Window,
    Door,
    Arch,
    Stairs,
    Column,
    Roof,
    Dome,
    Tree,
    Hedge,
}

#[derive(Clone, Copy)]
struct Cell {
    part: Part,
    /// Which axis is up, and which way it faces.
    up: u8,
    face: u8,
}

const SIDE: i32 = 96;
const STEPS: f32 = 6.0;

struct Maze {
    cells: Vec<Option<Cell>>,
    /// How many cells half the picture's height shows.
    scale: f32,
    style: usize,
    cols: Colours,
    shadow: f32,
    sun: V3,
    sheet: i32,
}

/// The way the picture is looked at: along the diagonal of a cube, from
/// where all three axes look alike.
const ACROSS: V3 = v3(0.707_106_77, 0.0, -0.707_106_77);
const UPWARD: V3 = v3(-0.408_248_3, 0.816_496_6, -0.408_248_3);
const TOWARD: V3 = v3(0.577_350_26, 0.577_350_26, 0.577_350_26);

type At = (i32, i32, i32);

/// A cell or a step in the world for one where `up` is up.
fn world(up: u8, (x, y, z): At) -> At {
    match up {
        0 => (x, y, z),
        1 => (y, z, x),
        _ => (z, x, y),
    }
}

/// The other way: a point of a cell as if y were up.
fn upright(up: u8, p: V3) -> V3 {
    match up {
        0 => p,
        1 => v3(p.z, p.x, p.y),
        _ => v3(p.y, p.z, p.x),
    }
}

struct Site<'a, 'b> {
    b: &'a mut Brief,
    cells: &'b mut Vec<Option<Cell>>,
    kept: Vec<bool>,
    green: f32,
}

fn index((x, y, z): At) -> Option<usize> {
    let all = 0..SIDE;
    (all.contains(&x) && all.contains(&y) && all.contains(&z))
        .then(|| ((x * SIDE + y) * SIDE + z) as usize)
}

fn add(a: At, b: At, k: i32) -> At {
    (a.0 + b.0 * k, a.1 + b.1 * k, a.2 + b.2 * k)
}

const WAYS: [At; 4] = [(1, 0, 0), (0, 0, 1), (-1, 0, 0), (0, 0, -1)];

impl Site<'_, '_> {
    fn free(&self, at: At) -> bool {
        index(at).is_some_and(|i| self.cells[i].is_none() && !self.kept[i])
    }

    fn put(&mut self, at: At, part: Part, up: u8, face: usize) -> bool {
        let Some(i) = index(at).filter(|_| self.free(at)) else {
            return false;
        };
        self.cells[i] = Some(Cell {
            part,
            up,
            face: face as u8,
        });
        true
    }

    fn keep(&mut self, at: At) {
        if let Some(i) = index(at) {
            self.kept[i] = true;
        }
    }

    fn chance(&mut self, p: f32) -> bool {
        (self.b.rng.random() as f32) < p
    }

    /// A tower from `at` upwards, with a door and a roof.
    fn tower(&mut self, at: At, up: u8, face: usize) {
        let rise = world(up, (0, 1, 0));
        let tall = self.b.rng.randint(1, 4) as i32;
        for i in 0..tall {
            let part = if i == 0 {
                Part::Door
            } else if self.chance(0.7) {
                Part::Window
            } else {
                Part::Block
            };
            if !self.put(add(at, rise, i), part, up, face) {
                return;
            }
        }
        let part = if self.chance(0.5) {
            Part::Roof
        } else {
            Part::Dome
        };
        self.put(add(at, rise, tall), part, up, face);
    }

    /// What holds a path up: a pier going down until it meets something.
    fn pier(&mut self, at: At, up: u8, face: usize, deep: i32) {
        let rise = world(up, (0, 1, 0));
        let thin = self.chance(0.4);
        for i in 1..=deep {
            let part = if thin {
                Part::Column
            } else if self.chance(0.35) {
                Part::Window
            } else {
                Part::Block
            };
            if !self.put(add(at, rise, -i), part, up, face) {
                return;
            }
        }
    }

    fn path(&mut self, mut at: At, up: u8) {
        let rise = world(up, (0, 1, 0));
        let mut face = self.b.rng.choice_index(4);
        let legs = self.b.rng.randint(3, 6);
        for leg in 0..legs {
            let way = world(up, WAYS[face]);
            let long = self.b.rng.randint(1, 4) as i32;
            for i in 0..long {
                let part = if i % 2 == 1 { Part::Arch } else { Part::Block };
                if !self.put(at, part, up, face) {
                    return;
                }
                self.keep(add(at, rise, 1));
                if part == Part::Block && self.chance(0.6) {
                    let deep = self.b.rng.randint(1, 6) as i32;
                    self.pier(at, up, face, deep);
                }
                if self.chance(0.13 * self.green) {
                    // On the path's own top, in the room kept for walking.
                    if let Some(i) = index(add(at, rise, 1)) {
                        self.kept[i] = false;
                    }
                    let part = if self.chance(0.6) {
                        Part::Tree
                    } else {
                        Part::Hedge
                    };
                    self.put(add(at, rise, 1), part, up, face);
                }
                at = add(at, way, 1);
            }
            if leg + 1 == legs {
                self.put(at, Part::Block, up, face);
                self.tower(add(at, rise, 1), up, (face + 2) % 4);
                self.pier(at, up, face, 3);
                return;
            }
            // Up or down a flight, then on, maybe round a corner.
            let flight = self.b.rng.randint(1, 3) as i32;
            if self.chance(0.6) {
                for _ in 0..flight {
                    at = add(at, rise, 1);
                    if !self.put(at, Part::Stairs, up, face) {
                        return;
                    }
                    self.keep(add(at, rise, 1));
                    self.put(add(at, rise, -1), Part::Block, up, face);
                    at = add(at, way, 1);
                }
            } else {
                for _ in 0..flight {
                    if !self.put(at, Part::Stairs, up, (face + 2) % 4) {
                        return;
                    }
                    self.keep(add(at, rise, 1));
                    self.put(add(at, rise, -1), Part::Block, up, face);
                    at = add(add(at, rise, -1), way, 1);
                }
            }
            if self.chance(0.65) {
                // A landing to turn on.
                if !self.put(at, Part::Block, up, face) {
                    return;
                }
                self.keep(add(at, rise, 1));
                self.pier(at, up, face, 2);
                face = (face + if self.chance(0.5) { 1 } else { 3 }) % 4;
                at = add(at, world(up, WAYS[face]), 1);
            }
        }
    }
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [density, size, shadow, green] = b.sliders;
    let green = green * if b.style == 2 { 3.6 } else { 1.0 };
    let scale = 4.3 / size;
    let side = b.side();
    let paths = (22.0 * density * (b.wide / 3.5).clamp(0.35, 1.3) / size.clamp(0.7, 1.4)) as usize;
    let sheet = b.sheet();
    let sun = v3(0.50, 0.80, 0.10).unit();
    let mut cells = vec![None; (SIDE * SIDE * SIDE) as usize];
    let spots = [b.spot(side), b.spot(-side)];
    let wide = b.wide;
    let (style, cols) = (b.style, b.cols);
    let mut site = Site {
        b,
        kept: vec![false; cells.len()],
        cells: &mut cells,
        green,
    };
    for i in 0..paths.max(3) {
        // Around the middles of the screens, thinner towards the edges.
        let near = spots[usize::from(i % 5 > 2)];
        let g = |b: &mut Brief| (b.uniform(-1.0, 1.0) + b.uniform(-1.0, 1.0)) * 0.5;
        let u = (near + g(site.b) * wide.min(2.4) * 0.50) * scale;
        let v = (g(site.b) * 1.0 - 0.12) * scale;
        let w = site.b.uniform(-7.0, 7.0);
        let p = ACROSS * u + UPWARD * v + TOWARD * w + V3::all(SIDE as f32 * 0.5);
        let at = (p.x as i32, p.y as i32, p.z as i32);
        site.path(at, (i % 3) as u8);
    }
    Box::new(Maze {
        cells,
        scale,
        style,
        cols,
        shadow,
        sun,
        sheet,
    })
}

/// Half a cell.
const H: f32 = 0.5;

impl Cell {
    /// The distance to what stands in the cell, from a point in it (its
    /// middle at 0, half a unit to each side).
    fn field(self, p: V3) -> f32 {
        let q = upright(self.up, p);
        // Face along +x.
        let q = match self.face {
            0 => q,
            1 => v3(q.z, q.y, -q.x),
            2 => v3(-q.x, q.y, -q.z),
            _ => v3(-q.z, q.y, q.x),
        };
        let cube = block(q, V3::all(H), 0.006);
        // A thin ledge along the top.
        let ledge = |q: V3| block(q - v3(0.0, 0.46, 0.0), v3(0.5, 0.04, 0.5), 0.006);
        let body = |q: V3| block(q - v3(0.0, -0.04, 0.0), v3(0.47, 0.46, 0.47), 0.004);
        match self.part {
            Part::Block => body(q).min(ledge(q)),
            Part::Window => {
                let (a, b) = (q.x.abs(), q.z.abs());
                // The same on all four sides.
                let (across, deep) = if a > b { (b, a) } else { (a, b) };
                let hole = arch(across, q.y + 0.02, 0.11, 0.12);
                let cut = hole.max(0.36 - deep);
                let sill = block(
                    v3(across, q.y + 0.17, deep - 0.48),
                    v3(0.15, 0.018, 0.035),
                    0.004,
                );
                body(q).max(-cut).min(sill)
            }
            Part::Door => {
                let hole = arch(q.z.abs(), q.y + 0.18, 0.13, 0.20);
                let cut = hole.max(0.30 - q.x);
                body(q).max(-cut)
            }
            Part::Arch => {
                let hole = arch(q.x.abs(), q.y + 0.10, 0.36, 0.40);
                body(q).max(-hole).min(ledge(q))
            }
            Part::Stairs => {
                // Rising along x, with a wall on either side.
                let s = ((q.x + H) * STEPS).floor().clamp(0.0, STEPS - 1.0);
                let mut d = f32::MAX;
                for k in [s - 1.0, s, s + 1.0, s + 2.0] {
                    if (0.0..STEPS).contains(&k) {
                        let from = k / STEPS - H;
                        let top = (k + 1.0) / STEPS - H;
                        let mid = (from + H) * 0.5;
                        let half = (H - from) * 0.5;
                        let high = (top + H) * 0.5;
                        d = d.min(block(
                            v3(q.x - mid, q.y + H - high, q.z),
                            v3(half, high, 0.44),
                            0.003,
                        ));
                    }
                }
                let rail = (q.y - q.x - 0.24) * 0.707;
                let wall = rail
                    .max((q.z.abs() - 0.465).abs() - 0.035)
                    .max(q.x.abs() - H)
                    .max(q.y - 0.62)
                    .max(-q.y - H);
                d.min(wall)
            }
            Part::Column => {
                let r = (q.x * q.x + q.z * q.z).sqrt();
                let shaft = (r - 0.17 + 0.012 * q.y).max(q.y.abs() - H);
                let top = block(q - v3(0.0, 0.44, 0.0), v3(0.27, 0.06, 0.27), 0.01);
                let foot = block(q + v3(0.0, 0.46, 0.0), v3(0.25, 0.04, 0.25), 0.01);
                shaft.min(top).min(foot)
            }
            Part::Roof => {
                // Four slopes to a point.
                let a = q.x.abs().max(q.z.abs());
                let slope = (a - 0.50 + (q.y + H) * 0.62) * 0.85;
                slope.max(-q.y - H)
            }
            Part::Dome => {
                let drum = ((q.x * q.x + q.z * q.z).sqrt() - 0.43)
                    .max(q.y + 0.38)
                    .max(-q.y - H);
                let dome = ball(q + v3(0.0, 0.38, 0.0), 0.40).max(-q.y - 0.38);
                let tip = bar(q, v3(0.0, 0.0, 0.0), v3(0.0, 0.16, 0.0), 0.022, 0.006);
                drum.min(dome).min(tip)
            }
            Part::Tree => {
                let trunk = bar(q, v3(0.0, -0.5, 0.0), v3(0.0, -0.2, 0.0), 0.028, 0.02);
                let crown = v3(q.x, (q.y + 0.02) * 0.62, q.z).len() - 0.20
                    + 0.022 * sin(q.x * 38.0) * sin(q.y * 31.0) * sin(q.z * 36.0);
                trunk.min(crown * 0.7)
            }
            Part::Hedge => {
                let d = block(q + v3(0.0, 0.40, 0.0), v3(0.40, 0.10, 0.09), 0.05);
                d + 0.010 * sin(q.x * 44.0) * sin(q.y * 41.0) * sin(q.z * 40.0)
            }
        }
        .max(if matches!(self.part, Part::Stairs) {
            -1.0
        } else {
            cube - 0.02
        })
    }
}

/// A round-headed opening: half its width `w`, `h` from its middle to
/// where the round part begins.
fn arch(across: f32, y: f32, w: f32, h: f32) -> f32 {
    if y > h - w {
        let y = y - (h - w);
        (across * across + y * y).sqrt() - w
    } else {
        (across - w).max(-y - h - 0.2)
    }
}

impl Maze {
    fn cell(&self, at: At) -> Option<Cell> {
        index(at).and_then(|i| self.cells[i])
    }

    /// The first thing a ray meets within `to`: how far, and which cell.
    fn trace(&self, ray: Ray, to: f32, near: f32) -> Option<(f32, At)> {
        let mut t = 0.0;
        let p = ray.at(1e-4);
        let mut at = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        let far = |o: f32, d: f32| if d.abs() < 1e-7 { 1e9 } else { 1.0 / d * o };
        while t < to {
            let next = |a: i32, o: f32, d: f32| {
                let edge = if d > 0.0 { a + 1 } else { a } as f32;
                far(edge - o, d).max(0.0)
            };
            let ex = if ray.d.x.abs() < 1e-7 {
                1e9
            } else {
                next(at.0, ray.o.x, ray.d.x)
            };
            let ey = if ray.d.y.abs() < 1e-7 {
                1e9
            } else {
                next(at.1, ray.o.y, ray.d.y)
            };
            let ez = if ray.d.z.abs() < 1e-7 {
                1e9
            } else {
                next(at.2, ray.o.z, ray.d.z)
            };
            let end = ex.min(ey).min(ez);
            if let Some(cell) = self.cell(at) {
                let mid = v3(at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
                let mut s = t;
                for _ in 0..48 {
                    let d = cell.field(ray.at(s) - mid);
                    if d < near {
                        return Some((s, at));
                    }
                    s += d.max(near);
                    if s > end {
                        break;
                    }
                }
            }
            t = end;
            if ex <= ey && ex <= ez {
                at.0 += if ray.d.x > 0.0 { 1 } else { -1 };
            } else if ey <= ez {
                at.1 += if ray.d.y > 0.0 { 1 } else { -1 };
            } else {
                at.2 += if ray.d.z > 0.0 { 1 } else { -1 };
            }
        }
        None
    }

    /// The distance to anything in the cells around `p`.
    fn around(&self, p: V3) -> f32 {
        let q = p - V3::all(0.5);
        let (x, y, z) = (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
        let mut d = 0.6f32;
        for i in 0..8 {
            let at = (x + (i & 1), y + ((i >> 1) & 1), z + (i >> 2));
            if let Some(c) = self.cell(at) {
                let mid = v3(at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
                d = d.min(c.field(p - mid));
            }
        }
        d
    }

    fn sky(&self, x: f32, y: f32) -> V3 {
        let c = &self.cols;
        let t = 0.5 + 0.5 * y;
        if self.style == 1 {
            let base = c.deep.mix(c.mist, 0.10 + 0.25 * (1.0 - t));
            let stars = stars(v3(x * 0.4, y * 0.4, 1.0).unit(), 0.03, self.sheet, 0.0011);
            return base * 0.32 + c.light * (stars * 0.7 * t);
        }
        // Lighter below, as if there were mist down there.
        c.mist
            .mix(c.light, 0.35 * (1.0 - t))
            .mix(c.deep, 0.42 * t * t)
            * 0.95
    }
}

impl Stage for Maze {
    fn look(&self) -> Look {
        Look {
            exposure: if self.style == 1 { 1.25 } else { 0.72 },
            contrast: 1.34,
            colour: 1.22,
            bloom: if self.style == 1 { 0.16 } else { 0.05 },
            edges: 0.25,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let night = self.style == 1;
        let o = ACROSS * (x * self.scale) + UPWARD * (y * self.scale) + V3::all(SIDE as f32 * 0.5);
        let ray = Ray {
            o: o + TOWARD * 26.0,
            d: -TOWARD,
        };
        let foot = px * self.scale;
        let sky = self.sky(x, y);
        let Some((t, at)) = self.trace(ray, 54.0, (foot * 0.3).max(0.0008)) else {
            return sky.into();
        };
        let p = ray.at(t);
        let mid = v3(at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        let Some(cell) = self.cell(at) else {
            return sky.into();
        };
        let e = (foot * 0.5).max(0.0012);
        let n = normal(p, e, |q| cell.field(q - mid));
        let q = upright(cell.up, p - mid);
        let own = upright(cell.up, n);
        let open = open_sky(p, n, 0.55, |q| self.around(q));
        let lit = n.dot(self.sun).max(0.0);
        let sunny = if lit > 0.0 {
            let from = Ray {
                o: p + n * 0.012,
                d: self.sun,
            };
            if self.trace(from, 14.0, 0.0015).is_some() {
                0.0
            } else {
                1.0
            }
        } else {
            0.0
        };
        // --- What it is made of --------------------------------------------
        let walk = smooth(0.75, 0.95, own.y);
        let tint = hash(at.0 / 3, at.1 / 3, at.2 / 3 + self.sheet % 999);
        let mut wall = c.main.mix(c.accent, 0.12 + 0.30 * tint);
        let leaf = c.main.mix(v3(0.10, 0.22, 0.07), 0.72).mix(c.extra, 0.12);
        let mut glow = V3::ZERO;
        match cell.part {
            Part::Tree | Part::Hedge => {
                wall = if cell.part == Part::Tree && q.y < -0.24 && q.x.abs() < 0.05 {
                    c.main * 0.35
                } else {
                    leaf * (0.75 + 0.35 * noise(p * 23.0))
                };
            }
            Part::Roof | Part::Dome => wall = c.extra.mix(c.main, 0.12),
            Part::Window | Part::Door => {
                // Inside the opening it is dark, or lit at night.
                let deep = if cell.part == Part::Door {
                    let f = [q.x, q.z, -q.x, -q.z][usize::from(cell.face)];
                    f < 0.40 && q.y.abs() < 0.42 && open < 0.86
                } else {
                    q.x.abs().max(q.z.abs()) < 0.44 && q.y.abs() < 0.30
                };
                if deep {
                    wall = c.extra * 0.45;
                    if night && hash(at.0, at.1 + 7, at.2) < 0.72 {
                        glow = c.light.mix(v3(1.0, 0.45, 0.12), 0.62) * 2.6;
                    } else if night {
                        glow = V3::ZERO;
                    }
                }
            }
            _ => {}
        }
        if !matches!(
            cell.part,
            Part::Tree | Part::Hedge | Part::Roof | Part::Dome
        ) {
            wall = wall.mix(c.accent, walk * 0.75);
            if cell.part == Part::Stairs {
                wall = wall.mix(c.accent, 0.35);
            }
        }
        if self.style == 3 {
            // Courses of blocks, spots and wear.
            let (u, v) = (q.x + q.z, q.y);
            let row = (v * 5.0).floor();
            let a = u * 3.3 + row * 0.5;
            let joint = smooth(0.035, 0.012, ((v * 5.0) - row - 0.5).abs() * -0.2 + 0.1)
                .max(smooth(0.05, 0.02, 0.5 - (a - a.floor() - 0.5).abs()) * (1.0 - walk));
            let block_tone = hash(a.floor() as i32 + at.0 * 7, row as i32 + at.1 * 9, at.2);
            wall = wall.mix(V3::all(wall.luma()), 0.35)
                * ((0.86 + 0.13 * block_tone + 0.10 * fbm(p * 5.0, 4)) * (1.0 - 0.28 * joint));
        } else {
            wall *= 0.97 + 0.06 * fbm(p * 1.3, 3);
        }
        // --- Light -----------------------------------------------------------
        let deep = 0.40 / self.shadow.max(0.2);
        let (sun, fill) = if night {
            (c.mist.mix(c.light, 0.4) * 0.34, c.mist * 0.05)
        } else {
            (
                c.light * 3.4,
                c.mist.mix(c.deep, 0.45 - 0.25 * n.y) * deep.min(1.6),
            )
        };
        // Sunny walls light those near them.
        let bounce = wall * c.light * if night { 0.01 } else { 0.16 } * open;
        let mut out =
            wall * (sun * (lit * sunny) + fill * (0.35 + 0.65 * open) * open + bounce) + glow;
        // A little further into the air with every step away.
        let far = smooth(17.0, 44.0, t);
        out = out.mix(sky, far * if night { 0.55 } else { 0.72 });
        out.into()
    }
}
