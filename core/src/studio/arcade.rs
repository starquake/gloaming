//! Arcade: machines in the dark, playing invented games.

use super::games::{GAMES, Game, NAMES, sign};
use super::light::{Eye, Ray, Walk, ball, bar, block, drum, ring};
use super::maths::{V3, atan2, cos, exp, fbm2, hash, noise2, sin, sin_cos, smooth, v3};
use super::pixels::Page;
use super::solid::{Around, Lamp, Matter, Solid, detail, seen};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "arcade",
    title: "Arcade",
    about: "Arcade machines and pinball in the dark, playing invented games",
    style_hint: "Where the machines stand",
    styles: &[
        Style {
            name: "aisle",
            about: "between two rows of machines",
        },
        Style {
            name: "row",
            about: "a row of them against the wall",
        },
        Style {
            name: "alone",
            about: "one machine left on in an empty hall",
        },
        Style {
            name: "pinball",
            about: "over the playfield of a pinball table",
        },
    ],
    palettes: &[
        Palette {
            name: "tokens",
            colours: [
                "#07040f", "#2a1c52", "#ffe9c8", "#ff3d7f", "#ffc02e", "#23d5ff",
            ],
        },
        Palette {
            name: "highscore",
            colours: [
                "#030a0c", "#12404a", "#e8fff2", "#1fe07a", "#ff5a3c", "#f8e33a",
            ],
        },
        Palette {
            name: "boardwalk",
            colours: [
                "#0b0508", "#4a2030", "#fff0d4", "#ff7a2a", "#2ad0b8", "#ff4f9a",
            ],
        },
        Palette {
            name: "attractmode",
            colours: [
                "#03040f", "#1a2a78", "#eaf0ff", "#3f6bff", "#ff38c8", "#5affe0",
            ],
        },
        Palette {
            name: "laundromat",
            colours: [
                "#0a0b0a", "#3c4a40", "#f6ffe6", "#e8482f", "#f2c84a", "#4fb7a0",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "screens",
            title: "Screens",
            hint: "How bright the screens are",
            min: 0.4,
            max: 2.0,
        },
        Slider {
            key: "neon",
            title: "Neon",
            hint: "How bright the tubes and the lamps are",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "polish",
            title: "Polish",
            hint: "How well the floor mirrors",
            min: 0.0,
            max: 1.6,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "How thick the air is",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

const AISLE: usize = 0;
const ROW: usize = 1;
const PINBALL: usize = 3;

/// From one machine to the next.
const STEP: f32 = 0.86;
/// Half the width of a machine.
const HALF: f32 = 0.34;
/// Half the width of the aisle, up to the machines.
const AWAY: f32 = 1.25;
const ROOF: f32 = 2.75;

/// The outline of a machine from the side: (forward, up).
const SIDE: [(f32, f32); 10] = [
    (0.36, 0.0),
    (0.36, 0.72),
    (0.50, 0.86),
    (0.47, 0.96),
    (0.20, 1.06),
    (0.10, 1.52),
    (0.32, 1.62),
    (0.32, 1.86),
    (-0.34, 1.86),
    (-0.40, 0.0),
];

/// Something on the playfield.
#[derive(Clone, Copy, Debug)]
enum Part {
    Bumper(V3, usize),
    /// A post with a rubber ring.
    Post(V3),
    /// A ball of steel.
    Ball(V3),
    /// A guide from one place to another.
    Rail(V3, V3),
    /// A flipper: where it turns, where its tip is.
    Flipper(V3, V3),
    /// A target standing up.
    Target(V3, (f32, f32), usize),
}

struct Hall {
    eye: Eye,
    style: usize,
    cols: Colours,
    /// One for every machine that can be told apart.
    games: Vec<Game>,
    means: Vec<V3>,
    names: Vec<Page>,
    lamps: Vec<Lamp>,
    parts: Vec<Part>,
    around: Around,
    screens: f32,
    neon: f32,
    polish: f32,
    haze: f32,
    sheet: i32,
}

/// What a place belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Floor,
    Roof,
    Wall,
    /// Its number, the place in its own space.
    Machine(i32, V3),
    Knob(i32, V3),
    Tube(usize),
    Part(usize),
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [screens, neon, polish, haze] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet();
    let bright = [c.main, c.accent, c.extra, c.light].map(|v| v.mix(V3::all(v.luma()), 0.05));
    let mut games = Vec::new();
    let mut names = Vec::new();
    let first = b.rng.randrange(i64::from(GAMES)) as i32;
    for i in 0..14 {
        let turn = b.rng.randrange(4) as usize;
        let colours = std::array::from_fn(|k| bright[(k + turn) % 4]);
        games.push(Game::new((first + i * 5) % GAMES, b.sheet(), colours));
        let name = NAMES[(first + i) as usize % NAMES.len()];
        let mut page = Page::new(name.len(), 1, 0);
        page.write(0, 0, name, 1);
        names.push(page);
    }
    let means = games.iter().map(Game::mean).collect();
    let mut hall = Hall {
        eye: Eye::new(v3(0.0, 1.5, -3.0), v3(0.0, 1.2, 5.0), 0.42),
        style: b.style,
        cols: c,
        games,
        means,
        names,
        lamps: Vec::new(),
        parts: Vec::new(),
        around: Around::new(&[], 0.0, 1.0, 1.0),
        screens,
        neon,
        polish,
        haze,
        sheet,
    };
    match b.style {
        AISLE => {
            let x = side * b.uniform(0.25, 0.6);
            hall.eye = Eye::new(v3(x, 1.42, -1.2), v3(-0.2 * x, 1.12, 6.0), 0.46);
            for i in 0..3 {
                let z = 1.6 + 3.4 * i as f32;
                hall.lamps.push(Lamp {
                    at: v3(0.0, 2.3, z),
                    light: c.main.mix(c.extra, i as f32 * 0.5) * (1.3 * neon),
                    size: 0.5,
                    shades: i == 0,
                });
            }
        }
        ROW => {
            // At a slant for one screen, further back for two.
            let half = 3.1 * 0.36 * b.wide;
            let slant = if b.wide < 2.5 { side * 1.5 } else { 0.0 };
            hall.eye = Eye::new(v3(slant, 1.30, 3.6), v3(-slant * 0.2, 1.05, 0.0), 0.36);
            for (k, x) in [-0.6f32, 0.6].into_iter().enumerate() {
                hall.lamps.push(Lamp {
                    at: v3(x * half * 1.4, 2.4, 1.6),
                    light: [c.main, c.extra][k] * (1.9 * neon) + c.light * 0.5,
                    size: 0.5,
                    shades: true,
                });
            }
        }
        PINBALL => pinball(b, &mut hall, side),
        _ => {
            hall.eye = Eye::new(v3(0.0, 1.15, 5.2), v3(0.0, 1.25, 0.0), 0.30);
            hall.lamps.push(Lamp {
                at: v3(side * 3.2, 2.6, 2.2),
                // Never quite dark, or nothing is left of the machine.
                light: c.mist * (0.9 + 1.5 * neon) + c.light * (0.15 + 0.25 * neon),
                size: 0.6,
                shades: true,
            });
        }
    }
    if b.style != PINBALL {
        // The light of the screens on what is before them.
        let places: Vec<(V3, i32)> = match b.style {
            AISLE => (0..4)
                .flat_map(|i| {
                    let z = STEP * (2.0 * i as f32 + 1.0);
                    [-1.0f32, 1.0].map(|s| (v3(s * (AWAY - 0.15), 1.1, z), i))
                })
                .collect(),
            ROW => (-2..=2)
                .map(|i| (v3(1.7 * i as f32, 1.2, 0.75), i))
                .collect(),
            _ => vec![(v3(hall.alone(b.wide, side), 1.25, 0.8), 0)],
        };
        for (at, i) in places {
            let mean = hall.means[(i.rem_euclid(14)) as usize];
            let alone = if b.style == 2 { 7.0 } else { 1.0 };
            hall.lamps.push(Lamp {
                at,
                light: (mean.mix(c.light * mean.luma(), 0.3) + c.main * 0.02)
                    * (1.9 * alone * screens),
                size: 0.3,
                shades: false,
            });
        }
    }
    if b.style == 2 {
        let x = hall.alone(b.wide, side);
        hall.eye = Eye::new(v3(0.0, 1.75, 5.2), v3(0.0, 0.84, 0.0), 0.265);
        hall.around = Around::new(&[(x, 0.0, 0.0)], 0.0, 1.0, 0.0);
    }
    Box::new(hall)
}

fn pinball(b: &mut Brief, hall: &mut Hall, side: f32) {
    let c = b.cols;
    hall.eye = Eye::new(v3(0.0, 4.4, -5.0), v3(0.0, 0.0, 0.15), 0.27);
    let half = 6.4 * 0.27 * b.wide;
    let mut taken: Vec<(f32, f32, f32)> = Vec::new();
    let place = |b: &mut Brief, taken: &mut Vec<(f32, f32, f32)>, r: f32, top: f32| {
        for _ in 0..40 {
            let (x, z) = (b.uniform(-half, half) * 0.96, b.uniform(-1.5, 2.3));
            let far = |t: &(f32, f32, f32)| {
                ((t.0 - x) * (t.0 - x) + (t.1 - z) * (t.1 - z)).sqrt() > t.2 + r
            };
            if z < top && taken.iter().all(far) {
                taken.push((x, z, r));
                return Some(v3(x, 0.0, z));
            }
        }
        None
    };
    // Flippers at the bottom, one pair to every screen's width.
    let pairs = (b.wide / 1.9).round().max(1.0) as i32;
    for i in 0..pairs {
        let x = (i as f32 + 0.5) * 2.0 * half / pairs as f32 - half + side * 0.2;
        for s in [-1.0f32, 1.0] {
            let up = if b.rng.random() < 0.35 { 0.28 } else { -0.20 };
            let pivot = v3(x + s * 0.78, 0.0, -1.15);
            let tip = pivot + v3(-s * 0.52, 0.0, up);
            hall.parts.push(Part::Flipper(pivot, tip));
            let wall = v3(x + s * 1.25, 0.0, -0.75);
            hall.parts
                .push(Part::Rail(pivot + v3(s * 0.12, 0.0, 0.06), wall));
            hall.parts.push(Part::Rail(wall, v3(wall.x, 0.0, 0.15)));
            taken.push((pivot.x, -1.0, 0.62));
            taken.push((wall.x, -0.4, 0.5));
        }
        taken.push((x, -1.2, 0.5));
    }
    for k in 0..(3.0 + 2.2 * b.wide) as usize {
        if let Some(at) = place(b, &mut taken, 0.42, 9.0) {
            hall.parts.push(Part::Bumper(at, k));
            if k < 6 {
                hall.lamps.push(Lamp {
                    at: at + v3(0.0, 0.42, 0.0),
                    light: c.turn(k) * (0.42 * hall.neon),
                    size: 0.15,
                    shades: false,
                });
            }
        }
    }
    for _ in 0..(2.0 + b.wide) as i32 {
        if let Some(at) = place(b, &mut taken, 0.16, 9.0) {
            hall.parts.push(Part::Ball(at));
        }
    }
    for k in 0..(4.0 + 3.0 * b.wide) as usize {
        if let Some(at) = place(b, &mut taken, 0.22, 9.0) {
            let way = sin_cos(b.uniform(-0.9, 0.9));
            hall.parts.push(Part::Target(at, way, k));
        }
    }
    for _ in 0..(6.0 + 5.0 * b.wide) as i32 {
        if let Some(at) = place(b, &mut taken, 0.10, 9.0) {
            hall.parts.push(Part::Post(at));
        }
    }
    let places: Vec<_> = hall
        .parts
        .iter()
        .map(|p| match *p {
            Part::Bumper(at, _) => (at.x, at.z, 0.34),
            Part::Post(at) | Part::Ball(at) => (at.x, at.z, 0.13),
            Part::Target(at, ..) => (at.x, at.z, 0.16),
            Part::Rail(a, b) | Part::Flipper(a, b) => {
                let m = (a + b) * 0.5;
                (m.x, m.z, (a - b).len() * 0.5 + 0.10)
            }
        })
        .collect();
    hall.around = Around::new(&places, 0.55, 0.12, 0.15);
    hall.lamps.push(Lamp {
        at: v3(side * 3.0, 4.6, 2.5),
        light: c.light * 11.0,
        size: 0.5,
        shades: true,
    });
}

/// The distance to the outline of a machine, seen from the side.
fn profile(z: f32, y: f32) -> f32 {
    let (mut near, mut inside) = (9e9f32, false);
    let mut b = SIDE[SIDE.len() - 1];
    for a in SIDE {
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let (wx, wy) = (z - a.0, y - a.1);
        let k = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        let (dx, dy) = (wx - ex * k, wy - ey * k);
        near = near.min(dx * dx + dy * dy);
        if (a.1 > y) != (b.1 > y) && z < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        b = a;
    }
    if inside { -near.sqrt() } else { near.sqrt() }
}

/// Of a machine at the origin facing z; and whether it is a stick or a
/// button.
fn machine(q: V3) -> (f32, bool) {
    let away = block(q - v3(0.0, 0.93, 0.04), v3(HALF, 0.95, 0.48), 0.0);
    if away > 0.12 {
        return (away, false);
    }
    let flat = profile(q.z, q.y);
    // The sides stand out a little from the middle.
    let sides = flat.max((q.x.abs() - HALF + 0.016).abs() - 0.016);
    let middle = (flat + 0.035).max(q.x.abs() - HALF + 0.02);
    let mut best = (sides.min(middle), false);
    if q.y > 0.85 && q.y < 1.25 && q.z > 0.1 {
        // The panel's slope: from (0.47, 0.96) back to (0.20, 1.06).
        let up = |z: f32| 0.925 + (0.47 - z) * 0.37;
        let stick = v3(-0.14, up(0.34), 0.34);
        let mut d = bar(q, stick, stick + v3(0.01, 0.085, 0.0), 0.008, 0.008);
        d = d.min(ball(q - stick - v3(0.01, 0.10, 0.0), 0.024));
        for (x, z) in [(0.06f32, 0.33f32), (0.13, 0.35), (0.20, 0.35)] {
            d = d.min(drum(q - v3(x, up(z), z), 0.021, 0.018, 0.004));
        }
        if d < best.0 {
            best = (d, true);
        }
    }
    best
}

impl Hall {
    /// Where the lonely machine stands across the hall.
    fn alone(&self, wide: f32, side: f32) -> f32 {
        let _ = self;
        if wide > 2.5 {
            side * wide * 0.5 * 5.2 * 0.265
        } else {
            side * 0.24 * (wide - 0.4) * 5.2 * 0.265
        }
    }

    /// The machine nearest to `p`: its number, and `p` as it sees it.
    fn nearest(&self, p: V3) -> (i32, V3) {
        match self.style {
            AISLE => {
                let s = if p.x < 0.0 { -1.0 } else { 1.0 };
                let i = (p.z / STEP).round().clamp(-2.0, 24.0);
                // They face the middle.
                let q = v3(s * (p.z - i * STEP), p.y, AWAY + 0.45 - s * p.x);
                (i as i32 * 2 + i32::from(s > 0.0), q)
            }
            ROW => {
                let i = (p.x / STEP).round();
                (i as i32, v3(p.x - i * STEP, p.y, p.z))
            }
            _ => {
                let q = p - v3(self.around_x(), 0.0, 0.0);
                let (s, c) = sin_cos(-0.42 * self.around_x().signum());
                (0, v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c))
            }
        }
    }

    fn around_x(&self) -> f32 {
        self.around.corner().0
    }

    fn which(&self, p: V3) -> (f32, What) {
        let mut best = (p.y, What::Floor);
        if self.style == PINBALL {
            let (near, rest) = self.around.near(p);
            for &i in near {
                let i = usize::from(i);
                let d = part(self.parts[i], p);
                if d < best.0 {
                    best = (d, What::Part(i));
                }
            }
            best.0 = best.0.min(rest);
            return best;
        }
        let mut add = |d: f32, what: What| {
            if d < best.0 {
                best = (d, what);
            }
        };
        let (i, q) = self.nearest(p);
        let (d, knob) = machine(q);
        add(
            d,
            if knob {
                What::Knob(i, q)
            } else {
                What::Machine(i, q)
            },
        );
        match self.style {
            AISLE => {
                add(ROOF - p.y, What::Roof);
                add(AWAY + 1.0 - p.x.abs(), What::Wall);
                add(21.5 - p.z, What::Wall);
                for (k, x) in [-0.55f32, 0.55].into_iter().enumerate() {
                    let z = ((p.z - 1.6) / 3.4).round().clamp(0.0, 5.0) * 3.4 + 1.6;
                    let a = v3(x, ROOF - 0.12, z - 1.25);
                    add(
                        bar(p, a, a + v3(0.0, 0.0, 2.5), 0.022, 0.022),
                        What::Tube(k),
                    );
                }
            }
            ROW => {
                add(p.z + 0.48, What::Wall);
                // Neon on the wall: long waves of tube.
                if p.z < 0.2 && p.y > 1.7 {
                    for k in 0..3usize {
                        let y = 2.18 + 0.14 * k as f32 + 0.10 * sin(p.x * (1.1 + 0.2 * k as f32));
                        let d = v3(0.0, p.y - y, p.z + 0.40).len() - 0.016;
                        add(d * 0.95, What::Tube(k));
                    }
                }
            }
            _ => add(p.z + 9.0, What::Wall),
        }
        best
    }

    fn cabinet(&self, i: i32, q: V3, n: V3, d: V3, wide: f32) -> Matter {
        let c = &self.cols;
        let k = i.rem_euclid(14) as usize;
        let own = |n| hash(i, n, self.sheet);
        let (a, b) = (c.turn(k), c.turn(k + 1 + (own(1) * 2.0) as usize));
        let body = c.deep * 0.5 + V3::all(0.012);
        if q.x.abs() > HALF - 0.034 {
            // The outside, but for the strip along its edge.
            if q.x.abs() > HALF - 0.012 && profile(q.z, q.y) < -0.016 {
                // The side: stripes swept over it.
                let u = q.z * 1.5 + 0.4 * sin(q.y * 3.0 + own(2) * 6.0) - q.y * 0.55;
                let band = u * 5.0 - (u * 5.0).floor();
                let on = u > -0.75 && u < 0.05;
                let tint = if !on {
                    body.mix(a, 0.10)
                } else if band < 0.62 {
                    a.mix(b, (u + 0.75) * 1.25)
                } else {
                    body
                };
                return Matter::new(tint * 0.55, 0.35, 0.0, n);
            }
            // The trim along its edge.
            return Matter::new(b * 0.6, 0.3, 0.0, n).glowing(b * (0.28 * self.neon));
        }
        // The glass over it.
        if q.y > 1.60 && q.z > 0.24 {
            let (u, v) = ((q.x + 0.31) / 0.62, (1.835 - q.y) / 0.20);
            let page = &self.names[k];
            let (w, h) = page.dots();
            let size = (0.60 / w).min(0.13 / h);
            let at = (w * 0.5 - q.x / size, (1.735 - q.y) / size + h * 0.5);
            let word = page
                .light(at, wide / size, |_, ink| V3::all(f32::from(u8::from(ink))))
                .x;
            let back = sign(u, v, k as i32, a * 0.8, b * 0.35);
            let glow = back.mix(c.light * 1.6, word);
            return Matter::new(V3::all(0.02), 0.12, 0.0, n)
                .glowing(glow * (1.25 * self.neon.max(0.25)));
        }
        // The screen, leaning back between (0.20, 1.06) and (0.10, 1.52).
        if q.y > 1.06 && q.y < 1.56 && q.z > 0.0 {
            let (u, v) = ((0.245 - q.x) / 0.49, (1.525 - q.y) / 0.445);
            let curve = 0.05;
            let (x, y) = (u - 0.5, v - 0.5);
            let (u, v) = (
                0.5 + x * (1.0 + curve * y * y * 4.0),
                0.5 + y * (1.0 + curve * x * x * 4.0),
            );
            let slant = n.dot(-d).abs().max(0.25);
            let light = self.games[k].light(u, v, wide / slant / 0.49);
            return Matter::new(V3::all(0.006), 0.06, 0.0, n).glowing(light * (2.1 * self.screens));
        }
        if q.y > 0.86 && q.y < 1.08 && q.z > 0.14 {
            // The panel under the stick.
            let line = smooth(0.012, 0.006, (q.z - 0.41 - 0.02 * sin(q.x * 14.0)).abs());
            return Matter::new(body.mix(a, 0.25 + 0.6 * line), 0.3, 0.0, n);
        }
        if q.z > 0.27 && q.y < 0.70 && q.y > 0.12 {
            // The door, with two lit slots for coins.
            let door = (q.x.abs() - 0.15).max((q.y - 0.42).abs() - 0.20);
            for x in [-0.06f32, 0.06] {
                let slot = (q.x - x).abs().max((q.y - 0.52).abs() * 0.7);
                if slot < 0.022 {
                    let on = smooth(0.006, 0.010, (q.x - x).abs());
                    return Matter::new(V3::all(0.02), 0.3, 0.0, n)
                        .glowing(c.main.mix(c.accent, 0.4) * (0.9 * on * self.neon));
                }
            }
            let edge = smooth(0.008, 0.003, door.abs());
            let metal = if door < 0.0 { 0.10 } else { 0.03 };
            return Matter::new(V3::all(metal * (1.0 - 0.8 * edge)), 0.45, 0.0, n);
        }
        Matter::new(body, 0.5, 0.0, n)
    }

    fn floor(&self, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        if self.style == PINBALL {
            return self.playfield(p, n, wide);
        }
        if self.style == 2 {
            // Worn boards of a hall, wet or waxed.
            let tile = (p.x * 1.6, p.z * 1.6);
            let (fx, fz) = (tile.0 - tile.0.round(), tile.1 - tile.1.round());
            let gap = smooth(0.012, 0.004, (0.5 - fx.abs()).min(0.5 - fz.abs()));
            let wear = 0.5 + 0.5 * fbm2(p.x * 1.3, p.z * 1.3, self.sheet, 4);
            let tint = c.mist.mix(V3::all(0.15), 0.5) * (0.20 * (0.5 + wear) * (1.0 - 0.7 * gap));
            let rough = (0.42 - 0.30 * self.polish.min(1.0) + 0.16 * wear).clamp(0.05, 0.9);
            return Matter::new(tint, rough, 0.0, n);
        }
        // A carpet from under black light: dots, rings, squiggles.
        let mut glow = V3::ZERO;
        for k in 0..3 {
            let fine = [1.1f32, 1.7, 2.6][k as usize];
            let (x, z) = (p.x * fine + 7.3 * k as f32, p.z * fine);
            let (i, j) = (x.floor(), z.floor());
            let own = |m| hash(i as i32, j as i32, self.sheet + 10 * k + m);
            if own(0) > 0.62 {
                continue;
            }
            let (u, v) = (x - i - 0.35 - 0.3 * own(1), z - j - 0.35 - 0.3 * own(2));
            let (s, t) = sin_cos(own(3) * TAU);
            let (u, v) = (u * t - v * s, u * s + v * t);
            let r = (u * u + v * v).sqrt();
            let d = match (own(4) * 4.0) as i32 {
                0 => r - 0.09,
                1 => (r - 0.17).abs() - 0.028,
                2 => (v - 0.06 * sin(u * 30.0)).abs().max(u.abs() - 0.26) - 0.022,
                _ => ((u.abs() * 0.87 + v * 0.5).max(-v) - 0.10).abs() - 0.024,
            };
            let ink = smooth(wide * fine + 0.004, -wide * fine, d);
            glow = glow.mix(c.turn((own(5) * 3.0) as usize), ink);
        }
        let pile = 0.75 + 0.5 * noise2(p.x * 160.0, p.z * 160.0, 3) * detail(wide, 0.006);
        let rough = (0.75 - 0.52 * self.polish).clamp(0.10, 0.95);
        Matter::new((c.deep * 0.8 + glow * 0.35) * pile, rough, 0.0, n)
            .glowing(glow * (0.045 * self.neon * pile))
    }

    /// The painted wood of the pinball table, with lamps under it.
    fn playfield(&self, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        // Great sweeping shapes in a few inks, outlined.
        let warp = 0.7 * noise2(p.x * 0.45, p.z * 0.45, self.sheet);
        let field = fbm2(p.x * 0.42 + warp, p.z * 0.42, self.sheet + 5, 2) * 5.0 + p.x * 0.25;
        let (i, f) = (field.floor(), field - field.floor());
        let pick = c.turn((hash(i as i32, 3, self.sheet) * 3.0) as usize);
        let tint = c
            .deep
            .mix(pick, 0.30 + 0.30 * hash(i as i32, 4, self.sheet));
        let line = smooth(0.055, 0.035, f.min(1.0 - f));
        let mut tint = tint.mix(c.light * 0.9, line);
        // Rays around every bumper.
        for part in &self.parts {
            if let Part::Bumper(at, k) = *part {
                let (x, z) = (p.x - at.x, p.z - at.z);
                let r = (x * x + z * z).sqrt();
                if r < 0.55 {
                    let ray = smooth(-0.1, 0.1, cos(atan2(z, x) * 12.0));
                    let ink = c.turn(k).mix(c.deep, 0.75 * ray);
                    let on = smooth(0.50, 0.49, r);
                    tint = tint
                        .mix(ink, on)
                        .mix(c.light, smooth(0.02, 0.01, (r - 0.50).abs()));
                }
            }
        }
        // Lamps in the wood, in rows that curve towards the flippers.
        let (u, v) = (p.x * 2.1 + 0.5 * sin(p.z * 1.4), p.z * 2.9);
        let (i, j) = (u.round(), v.round());
        let (x, z) = (u - i, v - j);
        let own = |m| hash(i as i32, j as i32, self.sheet + m);
        let mut glow = V3::ZERO;
        if own(20) < 0.34 && (i as i32).rem_euclid(3) != 1 {
            let d = if own(21) < 0.5 {
                (x * x + z * z).sqrt() - 0.21
            } else {
                // An arrowhead pointing up the table.
                (x.abs() * 0.9 + z * 0.45 - 0.13).max(-z - 0.26)
            };
            let on = smooth(wide * 2.5, -wide * 2.5, d);
            let edge = smooth(0.045, 0.025, d.abs());
            let ink = c.turn((own(22) * 4.0) as usize);
            tint = tint.mix(ink * 0.5, on).mix(V3::all(0.7), edge * 0.8);
            let lit = if own(23) < 0.6 { 1.0 } else { 0.06 };
            glow = ink * (on * lit * self.neon * 1.1);
        }
        let rough = (0.34 - 0.20 * self.polish).clamp(0.04, 0.9);
        Matter::new(tint * 0.42, rough, 0.0, n).glowing(glow)
    }

    fn piece(&self, i: usize, p: V3, n: V3) -> Matter {
        let c = &self.cols;
        let steel = Matter::new(v3(0.86, 0.87, 0.90), 0.10, 1.0, n);
        match self.parts[i] {
            Part::Bumper(at, k) => {
                let tint = c.turn(k);
                let y = p.y;
                let (x, z) = (p.x - at.x, p.z - at.z);
                let r = (x * x + z * z).sqrt();
                if y > 0.40 {
                    // The cap: a star on it, lit from below.
                    let a = atan2(z, x);
                    let star = r - 0.10 - 0.07 * cos(a * 5.0 + k as f32);
                    let on = smooth(0.012, -0.004, star.abs() - 0.012);
                    let cap = tint.mix(c.light, 0.85 * on);
                    let lit = 0.55 + 0.9 * exp(-r * r * 30.0);
                    Matter::new(cap * 0.5, 0.12, 0.0, n).glowing(cap * (lit * self.neon * 0.8))
                } else if (0.12..0.20).contains(&y) && r > 0.24 {
                    steel
                } else {
                    Matter::new(V3::all(0.6), 0.3, 0.0, n).glowing(tint * (0.55 * self.neon))
                }
            }
            Part::Post(at) => {
                if (p.y - at.y - 0.13).abs() < 0.022 {
                    Matter::new(V3::all(0.75), 0.6, 0.0, n)
                } else {
                    Matter::new(c.accent * 0.7, 0.10, 0.0, n).glowing(c.accent * (0.12 * self.neon))
                }
            }
            Part::Ball(_) => Matter::new(v3(0.94, 0.95, 0.97), 0.02, 1.0, n),
            Part::Rail(..) => steel,
            Part::Flipper(..) => {
                if n.y > 0.6 {
                    Matter::new(V3::all(0.78), 0.2, 0.0, n)
                } else {
                    Matter::new(c.main * 0.8, 0.5, 0.0, n)
                }
            }
            Part::Target(_, _, k) => {
                let tint = c.turn(k + 1);
                Matter::new(tint * 0.7, 0.2, 0.0, n).glowing(tint * (0.16 * self.neon))
            }
        }
    }
}

fn part(part: Part, p: V3) -> f32 {
    match part {
        Part::Bumper(at, _) => {
            let q = p - at;
            let foot = drum(q - v3(0.0, 0.05, 0.0), 0.23, 0.05, 0.02);
            let body = drum(q - v3(0.0, 0.22, 0.0), 0.165, 0.18, 0.02);
            let skirt = ring(q - v3(0.0, 0.16, 0.0), 0.265, 0.018);
            let cap = drum(q - v3(0.0, 0.43, 0.0), 0.285, 0.035, 0.03);
            foot.min(body).min(skirt).min(cap)
        }
        Part::Post(at) => {
            let q = p - at;
            let post = drum(q - v3(0.0, 0.11, 0.0), 0.026, 0.11, 0.012);
            post.min(ring(q - v3(0.0, 0.13, 0.0), 0.032, 0.018))
        }
        Part::Ball(at) => ball(p - at - v3(0.0, 0.115, 0.0), 0.115),
        Part::Rail(a, b) => {
            let up = v3(0.0, 0.17, 0.0);
            let wire = bar(p, a + up, b + up, 0.018, 0.018);
            let legs = bar(p, a, a + up, 0.014, 0.014).min(bar(p, b, b + up, 0.014, 0.014));
            wire.min(legs)
        }
        Part::Flipper(a, b) => {
            // Flat on top, round at both ends.
            let q = v3(p.x, 0.0, p.z);
            let flat = bar(q, a, b, 0.085, 0.045) + 0.012;
            let high = (p.y - 0.13).abs() - 0.055 + 0.012;
            let out = (flat.max(0.0) * flat.max(0.0) + high.max(0.0) * high.max(0.0)).sqrt();
            out + flat.max(high).min(0.0) - 0.012
        }
        Part::Target(at, (s, c), _) => {
            let q = p - at;
            let q = v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c);
            block(q - v3(0.0, 0.12, 0.0), v3(0.11, 0.12, 0.018), 0.012)
        }
    }
}

impl Solid for Hall {
    fn field(&self, p: V3) -> f32 {
        self.which(p).0
    }

    fn matter(&self, p: V3, n: V3, d: V3, wide: f32) -> Matter {
        let c = &self.cols;
        match self.which(p).1 {
            What::Floor => self.floor(p, n, wide),
            What::Roof => {
                let (fx, fz) = (p.x / 0.62, p.z / 0.62);
                let gap = (0.5 - (fx - fx.round()).abs()).min(0.5 - (fz - fz.round()).abs());
                Matter::new(c.deep * 0.8 * smooth(0.0, 0.03, gap), 0.8, 0.0, n)
            }
            What::Wall => {
                let tone = 0.8 + 0.25 * fbm2(p.x * 2.0 + p.z * 2.0, p.y * 2.0, self.sheet, 3);
                let far = self.style == AISLE && p.z > 21.0;
                let glow = if far { c.main * 0.25 } else { V3::ZERO };
                Matter::new((c.mist * 0.20 + c.deep * 0.4) * tone, 0.75, 0.0, n).glowing(glow)
            }
            What::Machine(i, q) => self.cabinet(i, q, n, d, wide),
            What::Knob(i, q) => {
                let tint = c.turn((i + (q.x * 14.0) as i32).rem_euclid(4) as usize);
                Matter::new(tint * 0.8, 0.12, 0.0, n).glowing(tint * (0.25 * self.neon))
            }
            What::Tube(k) => {
                let tint = c.turn(k);
                Matter::new(V3::all(0.1), 0.3, 0.0, n)
                    .glowing(tint.mix(V3::all(tint.max()), 0.45) * (3.4 * self.neon))
            }
            What::Part(i) => self.piece(i, p, n),
        }
    }

    fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    fn fill(&self, n: V3) -> V3 {
        let c = &self.cols;
        if self.style == PINBALL {
            // A dark room with a few signs in it.
            let sign = smooth(0.5, 0.9, cos(atan2(n.x, n.z) * 3.0 + 0.7)) * smooth(0.75, 0.35, n.y);
            let window = smooth(0.86, 0.95, n.dot(v3(-0.45, 0.80, 0.40)));
            return c.mist * (0.22 + 0.25 * n.y.max(0.0))
                + c.main * (0.35 * sign * self.neon * smooth(0.0, 0.2, n.y))
                + c.light * (0.8 * window);
        }
        c.mist * (0.05 + 0.04 * n.y) + c.main * (0.03 * self.neon)
    }

    fn sky(&self, _ray: Ray) -> V3 {
        self.cols.deep * 0.3
    }

    fn walk(&self) -> Walk {
        Walk {
            from: if self.style == PINBALL { 3.5 } else { 0.05 },
            to: match self.style {
                AISLE => 24.0,
                ROW => 16.0,
                PINBALL => 14.0,
                _ => 22.0,
            },
            steps: 110,
            pace: 0.95,
            near: 0.0,
        }
    }

    fn corner(&self) -> f32 {
        if self.style == PINBALL { 0.10 } else { 0.25 }
    }

    fn air(&self, ray: Ray, t: f32, behind: V3) -> V3 {
        let c = &self.cols;
        match self.style {
            PINBALL => behind,
            AISLE => {
                let veil = 1.0 - exp(-t * 0.055 * self.haze);
                behind.mix(c.mist * 0.10 + c.main * (0.07 * self.neon), veil)
            }
            ROW => behind + c.mist * (0.012 * t * self.haze),
            _ => {
                // The screen's light standing in the mist before it.
                let at = v3(self.around_x(), 1.3, 0.55);
                let glow = super::light::halo(ray, t, at, 0.5);
                let mean = self.means[0].mix(self.cols.light * self.means[0].luma(), 0.3);
                let air = 0.35 + 0.65 * self.haze;
                let veil = 1.0 - exp(-t * 0.03 * self.haze);
                behind.mix(c.mist * 0.05, veil)
                    + mean * (0.020 * glow * glow * air * self.screens)
                    + c.main * (0.004 * glow * air)
            }
        }
    }
}

impl Stage for Hall {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                AISLE => 1.5,
                ROW => 1.45,
                PINBALL => 1.15,
                _ => 1.7,
            },
            bloom: 0.17,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let (t, light) = seen(self, ray, self.eye.tan * px * 0.5, true);
        let blur = match self.style {
            PINBALL => 0.007 * smooth(0.5, 3.5, (t - 6.6).abs()),
            _ => 0.0,
        };
        Shot { light, blur }
    }
}
