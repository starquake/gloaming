//! Cats: at the window, over the roofs, asleep and in porcelain.

use super::cat::{COATS, Cat, Pose, around, hanging, wrapped};
use super::light::{Eye, Ray, Walk, ball, bar, block, drum, orb, stars};
use super::marks::cell;
use super::maths::{V3, cos, exp, fbm2, hash, mix, noise2, sin, sin_cos, smooth, v3};
use super::solid::{Around, Lamp, Matter, Solid, detail, seen};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::{PI, TAU};

pub(super) static SET: Set = Set {
    id: "cats",
    title: "Cats",
    about: "Cats at a window, over the roofs, asleep, or in porcelain",
    style_hint: "Where the cats are",
    styles: &[
        Style {
            name: "window",
            about: "on the sill, watching a city in the rain",
        },
        Style {
            name: "rooftops",
            about: "on the ridges, before a large moon",
        },
        Style {
            name: "asleep",
            about: "curled up on cushions, from above",
        },
        Style {
            name: "porcelain",
            about: "glazed, in rows on a dark mirror",
        },
    ],
    palettes: &[
        Palette {
            name: "tealight",
            colours: [
                "#070a14", "#31506e", "#ffd9a0", "#d9823b", "#ff9d42", "#4fc3e8",
            ],
        },
        Palette {
            name: "catnip",
            colours: [
                "#06120e", "#2f6a5c", "#f4ffd8", "#5fae6a", "#ffd45a", "#8af0c0",
            ],
        },
        Palette {
            name: "plum",
            colours: [
                "#0f0616", "#5a3a78", "#ffd8ec", "#a04a8c", "#ff8ab0", "#ffc861",
            ],
        },
        Palette {
            name: "marmalade",
            colours: [
                "#170a05", "#8a4a2c", "#ffe9c4", "#d8602a", "#ffb347", "#f46a6a",
            ],
        },
        Palette {
            name: "witchinghour",
            colours: [
                "#04060f", "#27356a", "#dfe8ff", "#3d56b8", "#ffd86a", "#a47bff",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "cats",
            title: "Cats",
            hint: "How many there are",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "lights",
            title: "Lights",
            hint: "How bright the lamps and the city are",
            min: 0.2,
            max: 2.0,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "How thick the air is; rain on the window",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "moon",
            title: "Moon",
            hint: "How large the moon is, and the pool of light",
            min: 0.4,
            max: 1.8,
        },
    ],
    switch: None,
    build,
};

const WINDOW: usize = 0;
const ROOFS: usize = 1;
const ASLEEP: usize = 2;
const PORCELAIN: usize = 3;

/// A thing beside the cats.
#[derive(Clone, Copy, Debug)]
enum Thing {
    /// A pot with leaves.
    Plant(V3, f32, i32),
    /// Books on top of each other.
    Books(V3, i32),
    Mug(V3),
    /// A cushion: where, how wide, which.
    Cushion(V3, f32, i32),
    Wool(V3, f32, i32),
}

struct Room {
    eye: Eye,
    style: usize,
    cols: Colours,
    cats: Vec<Cat>,
    things: Vec<Thing>,
    lamps: Vec<Lamp>,
    /// The cats, then the things.
    around: Around,
    lights: f32,
    haze: f32,
    moon: V3,
    moon_size: f32,
    sheet: i32,
}

/// What a place belongs to.
#[derive(Clone, Copy, Debug)]
enum What {
    Cat(usize),
    Thing(usize),
    Floor,
    Frame,
    Roof,
    Chimney,
}

fn cat(b: &mut Brief, at: V3, size: f32, way: f32, pose: Pose) -> Cat {
    let side = b.side();
    let look = b.uniform(-0.75, 0.75);
    let long = b.uniform(0.75, 1.15);
    let coat = b.rng.randrange(COATS as i64) as usize;
    let tail = match pose {
        Pose::Sit if b.style == WINDOW || b.style == ROOFS => hanging(side, long),
        Pose::Curl => around(),
        _ => wrapped(side),
    };
    let mut cat = Cat::new(pose, tail, coat, b.sheet());
    (cat.at, cat.size) = (at, size);
    (cat.way, cat.head) = (sin_cos(way), sin_cos(look));
    cat
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [many, lights, haze, moon] = b.sliders;
    let c = b.cols;
    let mut room = Room {
        eye: Eye::new(v3(0.0, 1.15, -4.6), v3(0.0, 1.22, 0.0), 0.36),
        style: b.style,
        cols: c,
        cats: Vec::new(),
        things: Vec::new(),
        lamps: Vec::new(),
        around: Around::new(&[], 0.0, 1.0, 1.0),
        lights,
        haze,
        moon: V3::UP,
        moon_size: 0.0,
        sheet: b.sheet(),
    };
    let side = b.side();
    match b.style {
        WINDOW => {
            let half = 4.6 * 0.36 * b.wide;
            let main = b.spot(side) * 1.6;
            let first = cat(b, v3(main, 0.0, 0.0), 1.18, 0.0, Pose::Sit);
            room.cats.push(first);
            // Along the sill, never on top of each other.
            let mut taken = vec![(main, 0.55)];
            let free = |taken: &[(f32, f32)], x: f32, r: f32| {
                taken.iter().all(|t| (t.0 - x).abs() > t.1 + r)
            };
            let more = (many * half * 0.55 - 0.4).round().max(0.0) as usize;
            for _ in 0..more {
                for _ in 0..12 {
                    let x = b.uniform(-half, half) * 0.92;
                    if free(&taken, x, 0.42) {
                        let pose = if b.rng.random() < 0.6 {
                            Pose::Sit
                        } else {
                            Pose::Loaf
                        };
                        let way = if pose == Pose::Sit {
                            b.uniform(-0.6, 0.6)
                        } else {
                            b.side() * b.uniform(1.2, 1.9)
                        };
                        let size = b.uniform(0.86, 1.08);
                        let next = cat(b, v3(x, 0.0, 0.02), size, way, pose);
                        room.cats.push(next);
                        taken.push((x, 0.45));
                        break;
                    }
                }
            }
            for i in 0..(half * 1.6) as i32 {
                let x = b.uniform(-half, half) * 1.05;
                let (kind, sheet) = (b.rng.randrange(3), b.sheet());
                let r = if kind == 1 { 0.38 } else { 0.26 };
                if !free(&taken, x, r) {
                    continue;
                }
                taken.push((x, r));
                room.things.push(match kind {
                    0 => Thing::Plant(v3(x, 0.0, 0.0), 0.8 + 0.3 * hash(i, 1, sheet), sheet),
                    1 => Thing::Books(v3(x, 0.0, 0.0), sheet),
                    _ => Thing::Mug(v3(x, 0.0, -0.05)),
                });
            }
            room.moon = v3(main * 0.12 - side * 0.30, 0.26, 1.0).unit();
            room.moon_size = 0.055 * moon;
            // A lamp somewhere in the room, and the city from outside.
            room.lamps.push(Lamp {
                at: v3(main + side * 3.0, 2.6, -3.4),
                light: c.light.mix(c.accent, 0.4) * (3.2 * lights),
                size: 0.5,
                shades: false,
            });
            room.lamps.push(Lamp {
                at: v3(main - side * 2.6, 2.6, 3.2),
                light: c.mist.mix(c.extra, 0.35) * (26.0 * lights),
                size: 0.9,
                shades: true,
            });
        }
        ROOFS => {
            room.eye = Eye::new(v3(0.0, 0.10, -9.5), v3(0.0, 1.90, 0.0), 0.27).panorama();
            let half = 9.5 * 0.27 * b.wide;
            let main = b.spot(side) * 9.5 * 0.27;
            room.moon = room.eye.ray(b.spot(side) + side * 0.06, 0.02).d;
            room.moon_size = 0.150 * moon;
            let count = (many * (1.0 + 0.55 * half)).round().max(1.0) as usize;
            let mut taken: Vec<f32> = Vec::new();
            for i in 0..count {
                for _ in 0..12 {
                    let x = if i == 0 {
                        main
                    } else {
                        b.uniform(-half, half) * 0.95
                    };
                    let near = |x: f32| chimney(x, room.sheet).0.abs() < 0.52;
                    let x = if i == 0 && near(x) { x + 1.0 } else { x };
                    if near(x) || taken.iter().any(|t| (t - x).abs() < 0.8) {
                        continue;
                    }
                    taken.push(x);
                    let pose = if i > 0 && b.rng.random() < 0.3 {
                        Pose::Loaf
                    } else {
                        Pose::Sit
                    };
                    let way = if pose == Pose::Loaf {
                        b.side() * PI * 0.5
                    } else {
                        b.uniform(-1.2, 1.2)
                    };
                    let size = b.uniform(0.85, 1.12) * if i == 0 { 1.45 } else { 1.0 };
                    let at = v3(x, ridge(x, room.sheet) + 0.02, 0.0);
                    let next = cat(b, at, size, way, pose);
                    room.cats.push(next);
                    break;
                }
            }
            room.lamps.push(Lamp {
                at: room.moon * 60.0,
                light: c.light * (5200.0 * lights),
                size: 6.0,
                shades: true,
            });
        }
        ASLEEP => {
            room.eye = Eye::new(v3(0.0, 7.6, -4.4), v3(0.0, 0.0, 0.1), 0.30);
            let half = 8.8 * 0.30;
            let step = 1.72f32;
            let rows = (half / step).ceil() as i32 + 1;
            let cols = (half * b.wide / step).ceil() as i32 + 1;
            for j in -rows..=rows {
                for i in -cols..=cols {
                    let off = 0.5 * (j.rem_euclid(2)) as f32;
                    let x = (i as f32 + off + b.uniform(-0.12, 0.12)) * step;
                    let z = (j as f32 * 0.92 + b.uniform(-0.12, 0.12)) * step;
                    let r = b.uniform(0.62, 0.78);
                    let sheet = b.sheet();
                    room.things.push(Thing::Cushion(v3(x, 0.0, z), r, sheet));
                    let way = b.uniform(0.0, TAU);
                    let size = b.uniform(0.98, 1.16);
                    let pose = if b.rng.random() < 0.12 {
                        Pose::Loaf
                    } else {
                        Pose::Curl
                    };
                    let next = cat(b, v3(x, 0.20, z), size, way, pose);
                    if b.rng.random() < 0.62 * f64::from(many) {
                        room.cats.push(next);
                    } else if b.rng.random() < 0.5 {
                        let r = b.uniform(0.15, 0.22);
                        room.things.push(Thing::Wool(v3(x, 0.24 + r, z), r, sheet));
                    }
                }
            }
            room.lamps.push(Lamp {
                at: v3(-side * 5.0, 5.4, 5.5),
                light: c.light * (150.0 * lights),
                size: 0.7,
                shades: true,
            });
            room.lamps.push(Lamp {
                at: v3(side * 6.0, 6.0, -3.0),
                light: c.mist * (40.0 * lights),
                size: 1.5,
                shades: false,
            });
        }
        _ => {
            room.eye = Eye::new(v3(0.0, 1.62, -5.2), v3(0.0, 0.50, 0.0), 0.235);
            let half = 5.2 * 0.235 * b.wide;
            let step = 1.15 / many.clamp(0.55, 1.45);
            for j in 0..7 {
                let z = j as f32 * step * 1.25 - 0.6;
                let reach = half * (1.0 + (z + 0.6) / 6.0) + step;
                let count = (reach / step) as i32 + 1;
                for i in -count..=count {
                    let x = (i as f32 + 0.5 * (j % 2) as f32) * step;
                    let way = PI + 0.10 * x / (1.0 + half) + b.uniform(-0.04, 0.04);
                    let mut next = cat(b, v3(x, 0.0, z), 0.92, way, Pose::Sit);
                    next.head = if b.rng.random() < 0.16 {
                        sin_cos(b.uniform(-0.9, 0.9))
                    } else {
                        (0.0, 1.0)
                    };
                    next.coat = b.rng.randrange(12) as usize;
                    room.cats.push(next);
                }
            }
            for (x, light) in [(-side, c.light), (side, c.accent)] {
                room.lamps.push(Lamp {
                    at: v3(x * (2.5 + half * 0.5), 5.0, -4.5),
                    light: light * (30.0 * lights),
                    size: 0.9,
                    shades: true,
                });
            }
        }
    }
    let cats = room.cats.iter().map(|c| (c.at.x, c.at.z, 0.55 * c.size));
    let things = room.things.iter().map(Thing::place);
    let all: Vec<_> = cats.chain(things).collect();
    let top = match b.style {
        ASLEEP => 0.85,
        ROOFS => 2.6,
        _ => 1.45,
    };
    room.around = Around::new(&all, top, 0.3, 0.35);
    Box::new(room)
}

/// The width of one house of the near roofs.
const HOUSE: f32 = 4.4;

/// How high the ridge is at `x`.
fn ridge(x: f32, sheet: i32) -> f32 {
    let house = (x / HOUSE).floor() as i32;
    0.9 * hash(house, 3, sheet)
}

/// How far `x` is from the chimney of its house, and how high that is.
fn chimney(x: f32, sheet: i32) -> (f32, f32) {
    let house = (x / HOUSE).floor();
    let i = house as i32;
    let at = (house + 0.12 + 0.76 * f32::from(u8::from(hash(i, 5, sheet) > 0.5))) * HOUSE;
    (x - at, 0.55 + 0.5 * hash(i, 7, sheet))
}

impl Thing {
    /// Where it stands, and how far it reaches.
    fn place(&self) -> (f32, f32, f32) {
        match *self {
            Thing::Plant(at, size, _) => (at.x, at.z, 0.75 * size),
            Thing::Books(at, _) => (at.x, at.z, 0.45),
            Thing::Mug(at) => (at.x, at.z, 0.25),
            Thing::Cushion(at, r, _) | Thing::Wool(at, r, _) => (at.x, at.z, r + 0.05),
        }
    }

    fn field(&self, p: V3) -> f32 {
        match *self {
            Thing::Plant(at, size, sheet) => {
                let q = (p - at) * (1.0 / size);
                let around = ball(q - v3(0.0, 0.5, 0.0), 0.75);
                if around > 0.3 {
                    return around * size;
                }
                let r = 0.15 + 0.16 * q.y;
                let mut d = drum(q - v3(0.0, 0.16, 0.0), r, 0.16, 0.02) * 0.9;
                for i in 0..11 {
                    let a = i as f32 * 2.4 + hash(i, 1, sheet);
                    let (s, c) = sin_cos(a);
                    let lean = 0.12 + 0.34 * hash(i, 2, sheet);
                    let high = 0.62 + 0.45 * hash(i, 3, sheet);
                    let mid = v3(s * lean * 0.5, 0.30 + (high - 0.30) * 0.65, c * lean * 0.3);
                    let tip = v3(s * lean * 1.5, high, c * lean * 0.7);
                    let leaf = bar(q, v3(0.0, 0.26, 0.0), mid, 0.012, 0.036);
                    d = d.min(leaf.min(bar(q, mid, tip, 0.036, 0.004)));
                }
                d * size
            }
            Thing::Books(at, sheet) => {
                let q = p - at;
                let mut d = 9.0f32;
                let mut y = 0.0;
                for i in 0..4 {
                    let thick = 0.045 + 0.035 * hash(i, 1, sheet);
                    let long = 0.24 + 0.09 * hash(i, 2, sheet);
                    let off = 0.06 * (hash(i, 3, sheet) - 0.5);
                    let c = v3(off, y + thick, 0.0);
                    d = d.min(block(q - c, v3(long, thick, 0.19), 0.012));
                    y += 2.0 * thick;
                }
                d
            }
            Thing::Mug(at) => {
                let q = p - at - v3(0.0, 0.14, 0.0);
                let cup = drum(q, 0.115, 0.14, 0.015);
                let inside = drum(q - v3(0.0, 0.05, 0.0), 0.095, 0.14, 0.01);
                let h = v3(q.y, q.z, q.x - 0.12);
                let handle = super::light::ring(h, 0.075, 0.016);
                cup.max(-inside).min(handle)
            }
            Thing::Cushion(at, r, _) => {
                let q = p - at;
                if q.y > 0.6 {
                    return q.y - 0.35;
                }
                let body = super::light::egg(q - v3(0.0, 0.13, 0.0), v3(r, 0.17, r));
                let dent = ball(q - v3(0.0, 1.32, 0.0), 1.10);
                super::maths::smax(body, -dent, 0.08)
            }
            Thing::Wool(at, r, _) => ball(p - at, r),
        }
    }
}

impl Room {
    fn which(&self, p: V3) -> (f32, What) {
        let mut best = match self.style {
            WINDOW => Self::window(p),
            ROOFS => self.roofs(p),
            _ => (p.y, What::Floor),
        };
        let (near, rest) = self.around.near(p);
        for &n in near {
            let n = usize::from(n);
            if self.cats.get(n).is_some_and(|cat| cat.away(p) > best.0) {
                continue;
            }
            let (d, what) = match n.checked_sub(self.cats.len()) {
                None => (self.cats[n].field(p), What::Cat(n)),
                Some(i) => (self.things[i].field(p), What::Thing(i)),
            };
            if d < best.0 {
                best = (d, what);
            }
        }
        best.0 = best.0.min(rest);
        best
    }

    fn window(p: V3) -> (f32, What) {
        // The sill with its rounded front, the wall under it, the bars.
        let sill = block(p - v3(0.0, -0.06, -0.02), v3(60.0, 0.06, 0.42), 0.03);
        let wall = block(p - v3(0.0, -2.1, 0.12), v3(60.0, 2.0, 0.30), 0.0);
        let step = 2.3;
        let x = p.x - ((p.x / step).round()) * step;
        let post = block(v3(x, p.y, p.z - 0.36), v3(0.045, 9.0, 0.05), 0.012);
        let rail = block(p - v3(0.0, 2.25, 0.36), v3(60.0, 0.04, 0.05), 0.012);
        let foot = block(p - v3(0.0, 0.05, 0.36), v3(60.0, 0.07, 0.07), 0.015);
        (sill.min(wall).min(post).min(rail).min(foot), What::Frame)
    }

    fn roofs(&self, p: V3) -> (f32, What) {
        // The nearest house and the one beside it.
        let mut best = (9.0f32, What::Roof);
        let here = (p.x / HOUSE).floor();
        let side = if p.x / HOUSE - here > 0.5 { 1.0 } else { -1.0 };
        for house in [here, here + side] {
            let mid = (house + 0.5) * HOUSE;
            let top = ridge(mid, self.sheet);
            let q = v3(p.x - mid, p.y - top, p.z);
            // Two slopes, tiles in rows, capped along the ridge.
            let down = q.z.abs() * 0.85 + q.y * 0.53;
            let row = down * 0.0 + (q.z.abs() * 0.53 - q.y * 0.85) * 4.6;
            let half_row = 0.5 * f32::from(u8::from((row.floor() as i32).rem_euclid(2) == 0));
            let tile = q.x * 3.6 + half_row;
            let bump = 0.030 * (row - row.floor()) + 0.016 * cos(tile * TAU).max(-0.4);
            let slope = q.y * 0.85 + q.z.abs() * 0.53 - bump;
            let ends = q.x.abs() - HOUSE * 0.5 + 0.03;
            let d = slope.max(ends) * 0.8;
            if d < best.0 {
                best = (d, What::Roof);
            }
            let cap = (q.x * 1.8 - (q.x * 1.8).floor()) * 0.02;
            let cap = bar(
                q,
                v3(-HOUSE * 0.5 + 0.1, -0.05, 0.0),
                v3(HOUSE * 0.5 - 0.1, -0.05, 0.0),
                0.075,
                0.075,
            ) - cap;
            if cap < best.0 {
                best = (cap * 0.9, What::Roof);
            }
            let (dx, high) = chimney(mid, self.sheet);
            let q = v3(q.x + dx, q.y, q.z - 0.05);
            let stack = block(q - v3(0.0, 0.0, 0.0), v3(0.26, high, 0.22), 0.01);
            let lip = block(q - v3(0.0, high, 0.0), v3(0.31, 0.05, 0.27), 0.01);
            let pots = drum(
                v3(q.x.abs() - 0.12, q.y - high - 0.16, q.z),
                0.075 - 0.02 * (q.y - high),
                0.13,
                0.01,
            );
            let d = stack.min(lip).min(pots);
            if d < best.0 {
                best = (d * 0.95, What::Chimney);
            }
            // An aerial on some.
            if hash(house as i32, 11, self.sheet) > 0.45 {
                let a = v3(q.x - 0.2, q.y - high, q.z);
                let mast = bar(a, V3::ZERO, v3(0.0, 1.25, 0.0), 0.014, 0.010);
                let mut d = mast;
                for (y, w) in [(1.18, 0.20), (1.04, 0.28), (0.90, 0.36)] {
                    d = d.min(bar(a, v3(-w, y, 0.0), v3(w, y, 0.0), 0.009, 0.009));
                }
                if d < best.0 {
                    best = (d, What::Chimney);
                }
            }
        }
        best
    }

    /// The far city through the window: discs of light out of focus.
    fn city(&self, u: f32, v: f32) -> V3 {
        let c = &self.cols;
        let mut sky = c.mist.mix(c.deep, smooth(-0.05, 0.75, v)) * 0.36;
        sky += c.main * (0.16 * exp(-(v + 0.05).max(0.0) * 7.0));
        // Towers, soft at their edges, dark against it.
        for (k, (fine, high)) in [(5.0f32, 0.34f32), (3.2, 0.24)].into_iter().enumerate() {
            let k = k as i32;
            let x = u * fine + 3.7 * k as f32;
            let (i, f) = (x.floor(), x - x.floor());
            let top = |i: f32| high * (0.25 + 0.9 * hash(i as i32, k, self.sheet));
            let y = mix(top(i), top(i + 1.0), smooth(0.86, 1.0, f));
            sky = sky.mix(
                c.deep.mix(c.mist, 0.35 - 0.2 * k as f32) * 0.5,
                0.85 * smooth(0.02, -0.02, v - y + 0.10),
            );
        }
        let mut sum = V3::ZERO;
        for (k, (fine, size, share)) in [
            (9.0f32, 0.44f32, 0.55f32),
            (6.0, 0.46, 0.45),
            (3.6, 0.42, 0.30),
        ]
        .into_iter()
        .enumerate()
        {
            let k = k as i32;
            let (x, y) = (u * fine + 11.3 * k as f32, v * fine + 0.31 * k as f32);
            let (i, j) = (x.floor(), y.floor());
            for dj in -1i8..=1 {
                for di in -1i8..=1 {
                    let (a, b) = (i + f32::from(di), j + f32::from(dj));
                    let (h, l) = (a as i32, b as i32);
                    // Fewer the higher up.
                    let up = (b + 0.5) / fine;
                    let odds = share * smooth(0.34, -0.12, up);
                    if hash(h, l, self.sheet + k) > odds {
                        continue;
                    }
                    let at = (
                        a + 0.2 + 0.6 * hash(h, l, self.sheet + 7 + k),
                        b + 0.2 + 0.6 * hash(h, l, self.sheet + 17 + k),
                    );
                    let r = size * (0.7 + 0.5 * hash(h, l, self.sheet + 27 + k));
                    let off = ((x - at.0) * (x - at.0) + (y - at.1) * (y - at.1)).sqrt() / r;
                    // Brighter at the rim, as through a lens.
                    let disc = smooth(1.0, 0.90, off) * (0.55 + 0.45 * off * off);
                    let pick = hash(h, l, self.sheet + 37 + k);
                    let tint = if pick < 0.40 {
                        c.accent
                    } else if pick < 0.62 {
                        c.light
                    } else if pick < 0.84 {
                        c.extra
                    } else {
                        c.main
                    };
                    let bright = 0.35 + 1.1 * hash(h, l, self.sheet + 47 + k);
                    sum += tint * (disc * bright * 0.55);
                }
            }
        }
        sky + sum * self.lights
    }

    fn night(&self, d: V3) -> V3 {
        let c = &self.cols;
        let up = d.y;
        let mut sky = c.mist.mix(c.deep, smooth(-0.02, 0.55, up)) * 0.40;
        let off = (d - self.moon).len() / self.moon_size;
        let around = exp(-(off - 1.0).max(0.0) * 0.55) * (0.6 + 0.6 * self.haze);
        sky += c.light.mix(c.mist, 0.5) * (0.42 * around * self.lights);
        sky += c.light * (exp(-(off - 1.0).max(0.0) * 3.5) * 0.35 * self.lights);
        let star = stars(d, 0.05, self.sheet, 0.0012);
        sky += c.light * (star * 1.6 * smooth(1.0, 2.2, off));
        let disc = orb(d, self.moon, self.moon_size);
        if disc > 0.0 {
            // Seas and a few rays.
            let q = (d - self.moon) * (1.0 / self.moon_size);
            let sea = smooth(-0.15, 0.35, fbm2(q.x * 1.5 + 9.0, q.y * 1.5, self.sheet, 5));
            let spots = 0.92 + 0.16 * fbm2(q.x * 7.0, q.y * 7.0, self.sheet + 5, 3);
            sky += c.light * (disc * (1.7 - 0.85 * sea) * spots * (0.5 + 0.5 * self.lights));
        }
        // Clouds in long bands.
        let (x, y) = (d.x / (d.z.max(0.2)), up);
        let cloud = smooth(0.05, 0.6, fbm2(x * 1.4, y * 9.0, self.sheet + 31, 5));
        let lit = c.mist * 0.24 + c.light * (0.55 * exp(-off * 0.45) * self.lights);
        sky = sky.mix(lit, cloud * 0.55 * smooth(0.0, 0.1, up));
        // Roofs further off, paler the further.
        for k in 0..3i32 {
            let fine = 5.5 - 1.4 * k as f32;
            let x = x * fine + 5.1 * k as f32;
            let (i, f) = (x.floor(), x - x.floor());
            let house = hash(i as i32, k, self.sheet + 41);
            let gable = if house > 0.45 {
                (0.5 - (f - 0.5).abs()) * 0.55
            } else {
                0.16
            };
            let stack = f32::from(u8::from((f - 0.25 - 0.4 * house).abs() < 0.05)) * 0.34;
            let top = (gable.max(stack) + 0.6 * house) / fine * 0.45 + 0.025 - 0.030 * k as f32;
            if up < top {
                let far = 0.55 - 0.16 * k as f32;
                sky = c.deep.mix(c.mist, far) * (0.20 + 0.10 * self.haze * far);
                // Windows with someone up late.
                let (u, v) = (f * 6.0, (up - top) * fine * 7.0);
                let (a, b) = (u.floor(), v.floor());
                let lit = hash(i as i32 * 9 + a as i32, b as i32, self.sheet + 50 + k);
                let (fu, fv) = (u - a, v - b);
                let pane = fu > 0.28 && fu < 0.72 && fv > 0.2 && fv < 0.75;
                if lit > 0.86 && pane && b < -2.0 {
                    sky += c.accent * (0.9 * self.lights);
                }
            }
        }
        sky
    }
}

impl Solid for Room {
    fn field(&self, p: V3) -> f32 {
        self.which(p).0
    }

    fn matter(&self, p: V3, n: V3, d: V3, wide: f32) -> Matter {
        let c = &self.cols;
        // Light caught in the hairs around the edge.
        let edge = 1.0 - n.dot(-d).clamp(0.0, 1.0);
        match self.which(p).1 {
            What::Cat(i) => {
                let cat = &self.cats[i];
                if self.style == PORCELAIN {
                    return self.glaze(cat, p, n);
                }
                if let Some(open) = cat.eye(p) {
                    let tint = c.accent.mix(c.light, 0.3);
                    return Matter::new(tint * (0.1 + 0.9 * open), 0.05, 0.0, n)
                        .glowing(tint * (0.8 * open));
                }
                let hairs = v3(
                    noise2(p.x * 90.0, p.y * 60.0, 1),
                    noise2(p.y * 90.0, p.z * 60.0, 2),
                    noise2(p.z * 90.0, p.x * 60.0, 3),
                );
                let rough = 0.22 * detail(wide, 0.012);
                let n = (n + hairs * rough).unit();
                let fur = cat.fur(p, c.main.mix(c.light, 0.5), detail(wide, 0.02 * cat.size));
                let rim = match self.style {
                    WINDOW => c.mist.mix(c.extra, 0.4) * 1.5,
                    ROOFS => c.light * (1.5 * n.dot(self.moon).max(0.0) + 0.1),
                    _ => c.light * 0.25,
                };
                let rim = rim * (edge * edge * edge * self.lights * (0.12 + fur.luma()));
                Matter::new(fur, 0.86, 0.0, n).glowing(rim)
            }
            What::Thing(i) => self.thing(i, p, n, wide),
            What::Floor if self.style == PORCELAIN => Matter::new(c.deep * 0.5, 0.06, 0.0, n),
            What::Floor => {
                // A woven rug: rings and points around the middle.
                let (x, z) = (p.x, p.z);
                let far = (x * x + z * z).sqrt();
                let turn = super::maths::atan2(z, x);
                let band = (far * 1.1).floor();
                let zig = cos(turn * (12.0 + 6.0 * band)) * 0.10;
                let k = far * 1.1 - band + zig;
                let tint = c.round(0.27 * band + 0.1).mix(c.deep, 0.55);
                let tint = tint.mix(c.light, 0.45 * smooth(0.06, 0.03, (k - 0.5).abs()));
                let knot = 0.8 + 0.3 * detail(wide, 0.025) * noise2(x * 40.0, z * 40.0, self.sheet);
                Matter::new(tint * (0.55 * knot), 0.95, 0.0, n)
            }
            What::Frame => {
                let grain = 0.9 + 0.12 * noise2(p.x * 3.0, (p.y + p.z) * 40.0, self.sheet);
                Matter::new(c.light.mix(c.mist, 0.35) * (0.42 * grain), 0.42, 0.0, n)
            }
            What::Roof => {
                let tone = 0.7 + 0.5 * noise2(p.x * 3.6, p.z * 5.0, self.sheet);
                let tint = c.deep.mix(c.main, 0.35).mix(c.mist, 0.12);
                Matter::new(tint * (0.55 * tone), 0.55, 0.0, n)
            }
            What::Chimney => {
                let (row, x) = (p.y * 11.0, p.x * 5.0 + p.z * 5.0);
                let shift = 0.5 * f32::from(u8::from((row.floor() as i32) % 2 == 0));
                let (a, b) = (row - row.floor(), x + shift - (x + shift).floor());
                let gap = smooth(0.0, 0.12, a.min(1.0 - a)) * smooth(0.0, 0.08, b.min(1.0 - b));
                let tint = c.main.mix(c.deep, 0.5) * (0.25 + 0.35 * gap);
                Matter::new(tint, 0.9, 0.0, n)
            }
        }
    }

    fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    fn fill(&self, n: V3) -> V3 {
        let c = &self.cols;
        match self.style {
            WINDOW => {
                let out = 0.5 + 0.5 * n.z;
                c.mist * (0.10 + 0.55 * out * self.lights) + c.light * (0.05 * (1.0 - out))
            }
            ROOFS => {
                c.mist * (0.30 + 0.30 * n.y.max(0.0))
                    + c.light * (0.22 * n.dot(self.moon).max(0.0) * self.lights)
            }
            ASLEEP => c.light.mix(c.mist, 0.6) * (0.16 + 0.16 * n.y),
            _ => self.softbox(n) * 0.5 + c.mist * 0.05,
        }
    }

    fn sky(&self, ray: Ray) -> V3 {
        match self.style {
            WINDOW => self.glass(ray),
            ROOFS => self.night(ray.d),
            ASLEEP => V3::ZERO,
            _ => self.softbox(ray.d),
        }
    }

    fn walk(&self) -> Walk {
        Walk {
            from: match self.style {
                WINDOW => 2.5,
                ROOFS => 6.0,
                ASLEEP => 5.5,
                _ => 3.0,
            },
            to: match self.style {
                WINDOW => 9.5,
                ASLEEP => 16.0,
                _ => 18.0,
            },
            steps: 110,
            pace: 0.86,
            near: 0.0,
        }
    }

    fn corner(&self) -> f32 {
        0.22
    }

    fn air(&self, ray: Ray, t: f32, behind: V3) -> V3 {
        let c = &self.cols;
        match self.style {
            ROOFS if t < 17.9 => behind.mix(c.mist * 0.22, (0.05 * self.haze).min(1.0)),
            PORCELAIN => {
                let far = smooth(5.0, 14.0, t) * (0.35 + 0.45 * self.haze).min(1.0);
                let back = self.softbox(ray.d) * 0.35 + c.mist * (0.10 * self.haze);
                behind.mix(back, far)
            }
            _ => behind,
        }
    }
}

impl Room {
    /// Large soft lights around the porcelain.
    fn softbox(&self, d: V3) -> V3 {
        let c = &self.cols;
        let high = smooth(0.35, 0.75, d.y) * smooth(0.98, 0.80, d.y);
        let bars = smooth(0.15, 0.55, cos(super::maths::atan2(d.x, -d.z) * 5.0));
        c.light * (1.5 * high * bars * self.lights)
            + c.mist * (0.10 + 0.22 * smooth(0.55, 0.0, d.y.abs()))
            + c.deep * 0.4
    }

    fn glaze(&self, cat: &Cat, p: V3, n: V3) -> Matter {
        let c = &self.cols;
        if let Some(open) = cat.eye(p) {
            let tint = if cat.coat == 0 { c.extra } else { c.deep * 0.3 };
            return Matter::new(tint * open, 0.05, 0.0, n)
                .glowing(tint * (3.0 * open * f32::from(u8::from(cat.coat == 0)) * self.lights));
        }
        let q = p - cat.at;
        // A collar, and gold on some.
        let collar = (q.y - 0.665 * cat.size).abs() < 0.024 * cat.size;
        match cat.coat {
            _ if collar => Matter::new(v3(0.95, 0.66, 0.28), 0.22, 1.0, n),
            1 => Matter::new(v3(0.95, 0.68, 0.30), 0.18, 1.0, n),
            0 | 2 => Matter::new(c.deep * 0.6 + V3::all(0.006), 0.08, 0.0, n),
            3 | 4 => Matter::new(c.main * 0.8, 0.10, 0.0, n),
            5 => Matter::new(c.extra * 0.7, 0.10, 0.0, n),
            _ => {
                // White, some with flowers painted on.
                let cell = cell(q.x * 5.0 + q.z * 3.0, q.y * 5.0, cat.sheet, 0.8);
                let turn = 0.16 + 0.05 * cos(9.0 * (q.x + q.y) * TAU);
                let flower = cat.coat > 8 && cell.far < turn && cell.own > 0.55;
                let tint = if flower { c.main } else { V3::all(0.72) };
                Matter::new(tint, 0.10, 0.0, n)
            }
        }
    }

    fn thing(&self, i: usize, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        match self.things[i] {
            Thing::Plant(at, size, sheet) => {
                if p.y - at.y < 0.33 * size && (p.x - at.x).abs() < 0.24 * size {
                    Matter::new(c.turn(sheet as usize) * 0.5, 0.5, 0.0, n)
                } else {
                    let leaf = v3(0.05, 0.16, 0.06).mix(c.main * 0.3, 0.2);
                    Matter::new(leaf, 0.45, 0.0, n).glowing(leaf * (0.25 * n.z.abs()))
                }
            }
            Thing::Books(at, sheet) => {
                let mut y = at.y;
                let mut tint = c.main;
                for k in 0..4 {
                    let thick = 0.045 + 0.035 * hash(k, 1, sheet);
                    if p.y >= y - 0.005 {
                        tint = c.round(hash(k, 9, sheet));
                    }
                    y += 2.0 * thick;
                }
                Matter::new(tint.mix(c.deep, 0.35) * 0.7, 0.6, 0.0, n)
            }
            Thing::Mug(_) => Matter::new(c.accent * 0.6 + V3::all(0.05), 0.16, 0.0, n),
            Thing::Cushion(at, r, sheet) => {
                let (x, z) = ((p.x - at.x) / r, (p.z - at.z) / r);
                let far = (x * x + z * z).sqrt();
                let turn = super::maths::atan2(z, x);
                let base = c.round(hash(sheet, 1, 0)).mix(V3::all(0.5), 0.15);
                let other = c.round(hash(sheet, 2, 0) + 0.37).mix(V3::all(0.7), 0.3);
                let mark = match sheet % 4 {
                    0 => smooth(-0.1, 0.1, cos(far * 26.0)),
                    1 => smooth(-0.1, 0.1, cos(turn * 12.0)),
                    2 => smooth(-0.1, 0.1, cos(x * 22.0)),
                    _ => 0.0,
                };
                let weave = noise2(p.x * 70.0, p.z * 70.0, sheet);
                let weave = 0.86 + 0.2 * detail(wide, 0.014) * weave;
                Matter::new(base.mix(other, mark * 0.8) * (0.6 * weave), 0.92, 0.0, n)
            }
            Thing::Wool(at, r, sheet) => {
                let q = (p - at) * (1.0 / r);
                let k = (sheet % 3) as f32;
                let thread =
                    cos((q.x * (1.0 + k) + q.y * 2.0 + q.z * (2.0 - k)) * 24.0
                        + 3.0 * sin(q.z * 3.0));
                let tint = c.round(hash(sheet, 5, 0));
                let n = (n + v3(q.y, -q.x, q.z) * (0.35 * thread)).unit();
                Matter::new(tint * (0.55 + 0.25 * thread), 0.85, 0.0, n)
            }
        }
    }

    /// The city through a pane with rain on it.
    fn glass(&self, ray: Ray) -> V3 {
        let d = ray.d;
        if d.z < 0.05 {
            // The room, seen only in what mirrors it.
            return self.cols.light * (0.05 + 0.10 * smooth(0.2, 0.9, d.y)) + self.cols.deep * 0.3;
        }
        let (mut u, mut v) = (d.x / d.z, d.y / d.z);
        let t = (0.35 - ray.o.z) / d.z;
        let (x, y) = (ray.o.x + d.x * t, ray.o.y + d.y * t);
        let mut shade = 1.0;
        for (k, (fine, many)) in [(5.0f32, 0.42f32), (13.0, 0.5)].into_iter().enumerate() {
            let drop = cell(x * fine, y * fine, self.sheet + 60 + k as i32 * 5, 0.7);
            if drop.own > many * self.haze {
                continue;
            }
            let r = 0.10 + 0.22 * drop.own / many.max(0.01);
            let off = drop.far / r;
            if off < 1.0 {
                // A small lens: the world upside down in it.
                let (px, py) = (x * fine - drop.at.0, y * fine - drop.at.1);
                let bend = (0.5 + off * off) * 0.9 / r;
                u -= px * bend * 0.55;
                v = 0.14 - py * bend * 0.45;
                shade = mix(1.25, 0.45, off * off * off);
            }
        }
        let mut light = self.city(u, v) * shade;
        let moon = orb(v3(u, v, 1.0).unit(), self.moon, self.moon_size);
        let off = (v3(u, v, 1.0).unit() - self.moon).len() / self.moon_size;
        light += self.cols.light * (moon * 1.5 + 0.12 * exp(-off * 0.5)) * self.lights;
        light
    }
}

impl Stage for Room {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                WINDOW => 1.25,
                ROOFS => 1.35,
                ASLEEP => 1.55,
                _ => 1.05,
            },
            bloom: 0.10,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let near = self.eye.tan * px * 0.5;
        let (t, light) = seen(self, ray, near, true);
        let blur = if self.style == PORCELAIN {
            0.010 * smooth(0.0, 6.0, (t - 5.3).abs())
        } else {
            0.0
        };
        Shot { light, blur }
    }
}
