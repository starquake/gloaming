//! Vacuum: a robot at work, the tracks it leaves, and its passenger.

use super::cat::{COATS, Cat, Pose, raised};
use super::light::{Eye, Ray, Walk, ball, bar, block, drum, egg, halo, ring, shadow};
use super::marks::{Stroke, Strokes};
use super::maths::{V3, atan2, cos, exp, fbm2, hash, noise, noise2, sin, sin_cos, smooth, v3};
use super::solid::{Around, Lamp, Matter, Solid, detail, seen};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style, Switch};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

pub(super) static SET: Set = Set {
    id: "vacuum",
    title: "Vacuum",
    about: "A robot vacuum at work, the tracks it leaves, and its passenger",
    style_hint: "Where it cleans",
    styles: &[
        Style {
            name: "carpet",
            about: "rows in a deep carpet",
        },
        Style {
            name: "boards",
            about: "a dusty floor by moonlight",
        },
        Style {
            name: "trails",
            about: "the path of its lamp, all evening long",
        },
        Style {
            name: "lost",
            about: "at floor level, among lost things",
        },
    ],
    palettes: &[
        Palette {
            name: "livingroom",
            colours: [
                "#120a0c", "#4a3a50", "#ffe6c0", "#b0384a", "#f0a040", "#3a8a94",
            ],
        },
        Palette {
            name: "nightshift",
            colours: [
                "#04060f", "#2a3a6a", "#dce8ff", "#3a7af0", "#50f0d0", "#f05a9a",
            ],
        },
        Palette {
            name: "shag",
            colours: [
                "#100a04", "#5a4420", "#fff0cc", "#d87a20", "#8a9a30", "#a04a20",
            ],
        },
        Palette {
            name: "nursery",
            colours: [
                "#0a1016", "#5a7a8a", "#fffaf0", "#7ac0c8", "#ffc060", "#f08a8a",
            ],
        },
        Palette {
            name: "penthouse",
            colours: [
                "#08070a", "#3a3440", "#f4ecff", "#8a6ab8", "#e8c878", "#5a9ad0",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "track",
            title: "Track",
            hint: "How long it has been at it",
            min: 0.2,
            max: 1.8,
        },
        Slider {
            key: "dust",
            title: "Dust",
            hint: "How much there is to clean",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "lamp",
            title: "Lamp",
            hint: "How bright its lamps are",
            min: 0.2,
            max: 2.0,
        },
        Slider {
            key: "room",
            title: "Room",
            hint: "How light it is around it",
            min: 0.2,
            max: 2.0,
        },
    ],
    switch: Some(Switch {
        key: "cat",
        off: "no-cat",
        title: "Cat",
        hint: "A cat that rides along",
    }),
    build,
};

/// How far the robot drives before it looks around again.
const STEP: f32 = 0.24;

const CARPET: usize = 0;
const BOARDS: usize = 1;
const TRAILS: usize = 2;

/// Half the width of the robot, and of what it cleans; in tenths of a
/// metre.
const R: f32 = 1.7;
const SWATH: f32 = 1.36;

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// The leg of a table or a chair, this thick.
    Leg(f32),
    Marble(usize),
    /// A wooden block with a mark on each side.
    Cube(usize),
    Coin,
    Crayon(usize),
    Fluff(i32),
    /// Another robot, further off.
    Robot,
}

impl Kind {
    fn tall(self) -> bool {
        !matches!(self, Kind::Coin | Kind::Crayon(_))
    }
}

#[derive(Clone, Copy, Debug)]
struct Thing {
    kind: Kind,
    at: V3,
    way: (f32, f32),
    size: f32,
}

struct Home {
    eye: Eye,
    style: usize,
    cols: Colours,
    /// Where the robot has been, first to last.
    path: Strokes,
    at: V3,
    way: (f32, f32),
    cat: Option<Cat>,
    things: Vec<Thing>,
    around: Around,
    lamps: Vec<Lamp>,
    moon: V3,
    dust: f32,
    lamp: f32,
    room: f32,
    focus: f32,
    side: f32,
    sheet: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Floor,
    Wall,
    Shell,
    Top,
    Rubber,
    Lit(i32),
    Lens,
    Cat,
    Thing(usize),
}

/// Strokes from place to place, each with how far along the whole it is.
fn strokes(places: &[(f32, f32)], r: f32, reach: f32) -> Strokes {
    let many = (places.len().max(2) - 1) as f32;
    let all = places
        .windows(2)
        .enumerate()
        .map(|(i, w)| Stroke {
            a: w[0],
            b: w[1],
            ra: r,
            rb: r,
            tag: i as f32 / many,
        })
        .collect();
    Strokes::new(all, reach, 1.0)
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [track, dust, lamp, room] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet();
    let mut home = Home {
        eye: Eye::new(v3(0.0, 15.5, -17.0), v3(0.0, 0.3, 0.0), 0.29),
        style: b.style,
        cols: c,
        path: strokes(&[(0.0, 0.0), (0.0, 0.1)], 1.0, 0.1),
        at: V3::ZERO,
        way: (0.0, 1.0),
        cat: None,
        things: Vec::new(),
        around: Around::new(&[], 0.0, 1.0, 1.0),
        lamps: Vec::new(),
        moon: V3::UP,
        dust,
        lamp,
        room,
        focus: 23.0,
        side,
        sheet,
    };
    // How far the floor is seen to both sides, in its middle.
    let half = 23.0 * 0.29 * b.wide;
    let main = b.spot(side) * 23.0 * 0.29;
    match b.style {
        CARPET => carpet(b, &mut home, (half, main), track),
        BOARDS | TRAILS => wander(b, &mut home, half, track),
        _ => lost(b, &mut home, track),
    }
    let toward = v3(home.way.0, 0.0, home.way.1);
    let coat = (hash(sheet, 1, 1) * COATS as f32) as usize % COATS;
    let mut cat = Cat::new(Pose::Sit, raised(side), coat, sheet);
    cat.at = home.at + v3(0.0, 0.93, 0.0) - toward * 0.25;
    cat.size = 2.7;
    cat.way = home.way;
    cat.head = sin_cos(b.uniform(-0.7, 0.7));
    home.cat = b.switch.then_some(cat);
    let (key, k) = match b.style {
        CARPET => (v3(-side * 13.0, 13.0, 7.0), 430.0),
        BOARDS => (v3(-side * 16.0, 17.0, 14.0), 230.0),
        TRAILS => (v3(-side * 14.0, 16.0, -22.0), 130.0),
        _ => (v3(-side * 14.0, 13.0, 2.0), 190.0),
    };
    let tint = if b.style == CARPET || b.style > TRAILS {
        c.light
    } else {
        c.light.mix(c.mist, 0.55)
    };
    home.moon = v3(-side * 0.62, 0.58, 0.53).unit();
    home.lamps.push(Lamp {
        at: key + v3(home.at.x * 0.7, 0.0, 0.0),
        light: tint * (k * room),
        size: 1.6,
        shades: true,
    });
    // What it throws ahead of itself.
    home.lamps.push(Lamp {
        at: home.at + toward * 2.5 + v3(0.0, 0.7, 0.0),
        light: c.accent.mix(c.light, 0.5) * (if b.style == CARPET { 1.6 } else { 2.6 } * lamp),
        size: 0.3,
        shades: false,
    });
    let places: Vec<_> = home
        .things
        .iter()
        .map(|t| {
            let r = match t.kind {
                Kind::Leg(r) => r + 0.05,
                Kind::Robot => R + 0.4,
                Kind::Crayon(_) => t.size * 1.1,
                _ => t.size * 1.5,
            };
            (t.at.x, t.at.z, r)
        })
        .collect();
    home.around = Around::new(
        &places,
        if home.things.is_empty() { 0.0 } else { 60.0 },
        1.0,
        0.8,
    );
    Box::new(home)
}

fn carpet(b: &mut Brief, home: &mut Home, (half, main): (f32, f32), track: f32) {
    // Rows, from the far end towards the eye; the robot is in the last.
    let turn = sin_cos(home.side * b.uniform(0.22, 0.42));
    let line = |x: f32, z: f32| (x * turn.1 - z * turn.0, x * turn.0 + z * turn.1);
    let end = half * 1.25 + 6.0;
    let step = 2.44;
    let here = 1.5 - 3.4 * (track - 1.0);
    let rows = 9;
    let mut places = Vec::new();
    for i in 0..=rows {
        let z = here + step * (rows - i) as f32;
        let to_right = (rows - i) % 2 == 0;
        let s = if (home.side > 0.0) == to_right {
            1.0
        } else {
            -1.0
        };
        let last = i == rows;
        let stop = if last { main * 0.8 } else { s * end };
        let count = 30;
        let own = hash(i, 7, home.sheet) * 6.0;
        for k in 0..=count {
            let t = k as f32 / count as f32;
            let x = -s * end + (stop + s * end) * t;
            let z = z + 0.10 * sin(x * 0.23 + own) + 0.05 * sin(x * 0.61 + own);
            places.push(line(x, z));
        }
    }
    finish(home, &places, SWATH, 0.5);
}

/// Puts the robot at the end of its path.
fn finish(home: &mut Home, places: &[(f32, f32)], r: f32, reach: f32) {
    let n = places.len();
    let (a, b) = (places[n - 2], places[n - 1]);
    let way = v3(b.0 - a.0, 0.0, b.1 - a.1).unit();
    home.at = v3(b.0, 0.0, b.1);
    home.way = (way.x, way.z);
    home.path = strokes(places, r, reach);
}

fn wander(b: &mut Brief, home: &mut Home, half: f32, track: f32) {
    let sheet = home.sheet;
    // Legs of a table and chairs, which it has to go round.
    let trails = home.style == TRAILS;
    let sets = if trails {
        0
    } else {
        (0.3 + b.wide * 0.55).max(1.0) as i32
    };
    for i in 0..sets {
        let x = ((i as f32 + 0.5) / sets as f32 * 2.0 - 1.0) * half * 0.9 + b.uniform(-1.0, 1.0);
        let z = b.uniform(3.0, 5.5);
        let (s, k) = sin_cos(b.uniform(-0.5, 0.5));
        let (w, d) = (b.uniform(2.4, 3.6), b.uniform(2.2, 3.0));
        for (u, v) in [(-w, -d), (w, -d), (w, d), (-w, d)] {
            home.things.push(Thing {
                kind: Kind::Leg(0.24),
                at: v3(x + u * k - v * s, 0.0, z + u * s + v * k),
                way: (0.0, 1.0),
                size: 0.24,
            });
        }
    }
    let legs: Vec<(f32, f32)> = home.things.iter().map(|t| (t.at.x, t.at.z)).collect();
    // Room to turn: nearer to the eye less of the floor is seen.
    let free = |x: f32, z: f32| {
        let seen = half * (1.0 + z * 0.032);
        z > -5.2
            && z < 9.5
            && x.abs() < seen + 1.0
            && legs
                .iter()
                .all(|l| (l.0 - x) * (l.0 - x) + (l.1 - z) * (l.1 - z) > (R + 0.34) * (R + 0.34))
    };
    let (mut x, mut z) = (b.spot(home.side) * 4.0, -2.5);
    for k in 0..200 {
        if free(x, z) {
            break;
        }
        x = (hash(k, 1, sheet) * 2.0 - 1.0) * half * 0.8;
        z = hash(k, 2, sheet) * 6.0 - 4.0;
    }
    let mut a = b.uniform(0.0, TAU);
    let mut places = vec![(x, z)];
    // First a spiral, then straight on until something is in the way.
    let mut curl = 1.0f32;
    let long = (if trails { 620.0 } else { 300.0 } + 210.0 * b.wide) * track;
    let mut k = 0;
    while places.len() < long as usize || !shown(x, z, half) {
        k += 1;
        if k > 9000 {
            break;
        }
        let (s, c) = sin_cos(a);
        let (u, v) = (x + s * STEP, z + c * STEP);
        if free(u, v) {
            (x, z) = (u, v);
            places.push((x, z));
            if curl > 0.055 {
                a += curl * STEP * 1.4;
                curl *= if trails { 0.990 } else { 0.9955 };
            } else {
                a += 0.018 * sin(k as f32 * 0.02);
            }
        } else {
            // Turns on the spot, to where there is room ahead.
            curl = if hash(k, 4, sheet) < 0.10 { 0.9 } else { 0.0 };
            let mut best = (0.0, a + 2.5);
            for i in 0..18 {
                let way = hash(k, 20 + i, sheet) * TAU;
                let (s, c) = sin_cos(way);
                let mut run = 0.0f32;
                while run < 16.0 && free(x + s * (run + 0.3), z + c * (run + 0.3)) {
                    run += 0.3;
                }
                let worth = run * (0.4 + 0.6 * hash(k, 50 + i, sheet));
                if worth > best.0 {
                    best = (worth, way);
                }
            }
            a = best.1;
        }
    }
    let r = if trails { 0.0 } else { SWATH };
    finish(home, &places, r, if trails { 1.3 } else { 0.4 });
    if !trails {
        let many = (5.0 + 10.0 * home.dust) as i32;
        for i in 0..many {
            let (x, z) = (
                (hash(i, 11, sheet) * 2.0 - 1.0) * half * 1.1,
                hash(i, 12, sheet) * 14.0 - 5.0,
            );
            let swept = home.path.near(x, z).any(|s| s.to(x, z).0 < 0.3);
            if !swept && (x - home.at.x).abs() + (z - home.at.z).abs() > 3.0 {
                home.things.push(Thing {
                    kind: Kind::Fluff(sheet % 999 + i),
                    at: v3(x, 0.12, z),
                    way: (0.0, 1.0),
                    size: 0.16 + 0.24 * hash(i, 13, sheet),
                });
            }
        }
    }
}

/// Whether a place is well in the picture.
fn shown(x: f32, z: f32, half: f32) -> bool {
    x.abs() < half * 0.78 && x.abs() > half * 0.12 && (-3.6..4.2).contains(&z)
}

fn lost(b: &mut Brief, home: &mut Home, track: f32) {
    let tan = 0.24;
    let side = home.side;
    home.eye = Eye::new(v3(0.0, 1.15, -13.0), v3(0.0, 2.05, 4.0), tan);
    let x = b.spot(side) * 14.5 * tan * 1.05;
    let from = (x + side * 5.0, 30.0 * track.max(0.4));
    // It came round a bend, straight at the eye.
    let places: Vec<(f32, f32)> = (0..=40)
        .map(|k| {
            let t = k as f32 / 40.0;
            let u = 1.0 - t;
            (from.0 * u * u + x * (1.0 - u * u), 1.6 + (from.1 - 1.6) * u)
        })
        .collect();
    finish(home, &places, SWATH, 0.4);
    let turn = (home.eye.o.x - x) * 0.05 - side * 0.30;
    home.way = {
        let (s, c) = sin_cos(turn);
        (s, -c)
    };
    home.focus = 14.4;
    let half = 14.0 * tan * b.wide;
    let count = (5.0 + 3.0 * b.wide) as i32;
    let mut taken = vec![(x, 1.6, 2.6)];
    for i in 0..count * 3 {
        let own = |k: i32| hash(i, 40 + k, home.sheet);
        let z = -6.6 + 15.0 * own(1) * own(1);
        let reach = half * (z + 13.0) / 14.0;
        let px = (own(2) * 2.0 - 1.0) * reach * 0.98;
        let kind = match i % 7 {
            0 | 5 => Kind::Marble(i as usize),
            1 => Kind::Cube(i as usize),
            2 => Kind::Coin,
            3 => Kind::Crayon(i as usize),
            _ => Kind::Fluff(home.sheet % 999 + i),
        };
        let fluff = matches!(kind, Kind::Fluff(_));
        if fluff && own(6) > 0.55 * home.dust {
            continue;
        }
        let size = match kind {
            Kind::Marble(_) => 0.28 + 0.14 * own(3),
            Kind::Cube(_) => 0.50,
            Kind::Coin => 0.42,
            Kind::Crayon(_) => 0.95,
            _ => 0.30 + 0.35 * own(3),
        };
        let clear = taken.iter().all(|t: &(f32, f32, f32)| {
            (t.0 - px) * (t.0 - px) + (t.1 - z) * (t.1 - z) > (t.2 + size) * (t.2 + size)
        });
        // Nothing tall between the eye and the robot.
        let line = (z + 13.0) / 14.6;
        let hides = z < 1.6 && kind.tall() && (px - x * line).abs() < 2.5 * line;
        if hides || !clear || taken.len() as i32 > count + 1 {
            continue;
        }
        taken.push((px, z, size));
        let y = match kind {
            Kind::Marble(_) | Kind::Cube(_) => size,
            Kind::Coin => 0.045,
            Kind::Crayon(_) => 0.14,
            _ => size * 0.62,
        };
        home.things.push(Thing {
            kind,
            at: v3(px, y, z),
            way: sin_cos(own(4) * TAU),
            size,
        });
    }
    // Legs of whatever stands over them.
    for i in 0..(2.0 + b.wide) as i32 {
        let z = 9.0 + 7.0 * hash(i, 60, home.sheet);
        let reach = (z + 13.0) * tan * b.wide;
        let px = ((i as f32 + 0.5) / (2.0 + b.wide).floor() * 2.0 - 1.0) * reach;
        home.things.push(Thing {
            kind: Kind::Leg(0.30),
            at: v3(px, 0.0, z),
            way: (0.0, 1.0),
            size: 0.3,
        });
    }
    if b.wide > 2.5 {
        home.things.push(Thing {
            kind: Kind::Robot,
            at: v3(-x * 1.2, 0.0, 8.0),
            way: sin_cos(2.4 * side),
            size: 1.0,
        });
    }
}

/// The robot, its middle at the origin, on its way along z.
fn robot(q: V3) -> (f32, What) {
    let far = drum(q - v3(0.0, 0.55, 0.0), R + 0.12, 0.65, 0.0);
    if far > 0.4 {
        return (far, What::Shell);
    }
    let mut best = (9e9f32, What::Shell);
    let mut add = |d: f32, what: What| {
        if d < best.0 {
            best = (d, what);
        }
    };
    let body = drum(q - v3(0.0, 0.52, 0.0), R - 0.05, 0.34, 0.07);
    let r = (q.x * q.x + q.z * q.z).sqrt();
    let groove = 0.018 * smooth(0.03, 0.01, (r - 1.42).abs()) * smooth(0.6, 0.8, q.y);
    add(
        body + groove,
        if q.y > 0.80 && r < 1.42 {
            What::Top
        } else {
            What::Shell
        },
    );
    // The bumper in front, a gap behind it.
    add(
        drum(q - v3(0.0, 0.47, 0.0), R + 0.03, 0.22, 0.06).max(-q.z + 0.12),
        What::Rubber,
    );
    let strip = drum(q - v3(0.0, 0.54, 0.0), R + 0.045, 0.075, 0.02)
        .max(q.x.abs() - 0.62)
        .max(-q.z);
    add(strip, What::Lens);
    for x in [-0.88f32, 0.88] {
        let lamp = q - v3(x, 0.50, 1.47);
        add(egg(lamp, v3(0.17, 0.085, 0.10)), What::Lit(0));
    }
    // The tower with its turning eye.
    add(
        drum(q - v3(0.0, 0.94, -0.62), 0.46, 0.13, 0.04),
        What::Shell,
    );
    add(
        drum(q - v3(0.0, 0.95, -0.62), 0.43, 0.06, 0.01) - 0.035,
        What::Lens,
    );
    add(ring(q - v3(0.0, 0.865, 0.72), 0.23, 0.022), What::Lit(1));
    // The brush that reaches into corners.
    let hub = v3(1.18, 0.07, 1.10);
    let b = q - hub;
    if b.len() < 1.4 {
        for k in 0..3 {
            let (s, c) = sin_cos(k as f32 * 2.094 + 0.4);
            add(
                bar(b, V3::ZERO, v3(0.95 * s, -0.03, 0.95 * c), 0.035, 0.015),
                What::Rubber,
            );
        }
    }
    best
}

impl Thing {
    fn own(&self, p: V3) -> V3 {
        let q = p - self.at;
        let (s, c) = self.way;
        v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c)
    }

    fn field(&self, p: V3) -> f32 {
        let q = self.own(p);
        match self.kind {
            Kind::Leg(r) => {
                let taper = r * (0.75 + 0.05 * q.y.clamp(0.0, 12.0));
                (q.x * q.x + q.z * q.z).sqrt() - taper
            }
            Kind::Marble(_) => ball(q, self.size),
            Kind::Cube(_) => block(q, V3::all(self.size), 0.06),
            Kind::Coin => drum(q, self.size, 0.045, 0.015),
            Kind::Crayon(_) => {
                let body = bar(q, v3(-0.95, 0.0, 0.0), v3(0.62, 0.0, 0.0), 0.14, 0.14);
                body.min(bar(q, v3(0.62, 0.0, 0.0), v3(0.95, 0.0, 0.0), 0.12, 0.025))
            }
            Kind::Fluff(k) => {
                let p = q * (1.0 / self.size);
                let puff = egg(p, v3(1.0, 0.62, 0.85));
                (puff + 0.22 * noise(p * 1.9 + V3::all(k as f32 * 0.7)) + 0.07 * noise(p * 8.0))
                    * self.size
                    * 0.6
            }
            Kind::Robot => robot(q).0,
        }
    }
}

impl Home {
    fn own(&self, p: V3) -> V3 {
        let q = p - self.at;
        let (s, c) = self.way;
        v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c)
    }

    fn which(&self, p: V3) -> (f32, What) {
        let mut best = (p.y, What::Floor);
        let mut add = |d: f32, what: What| {
            if d < best.0 {
                best = (d, what);
            }
        };
        let (d, what) = robot(self.own(p));
        add(d, what);
        if self.style > TRAILS {
            add(26.0 - p.z, What::Wall);
        }
        let (near, rest) = self.around.near(p);
        for &i in near {
            let i = usize::from(i);
            add(self.things[i].field(p), What::Thing(i));
        }
        if !self.things.is_empty() {
            best.0 = best.0.min(rest);
        }
        if let Some(cat) = self.cat.as_ref().filter(|cat| cat.away(p) < best.0) {
            let d = cat.field(p);
            if d < best.0 {
                best = (d, What::Cat);
            }
        }
        best
    }

    /// The last pass over a place: how far inside its edge, and the way it
    /// went.
    fn passed(&self, p: V3) -> Option<(f32, V3)> {
        let mut last = None;
        for s in self.path.near(p.x, p.z) {
            let (d, _) = s.to(p.x, p.z);
            if d < 0.0 {
                let way = v3(s.b.0 - s.a.0, 0.0, s.b.1 - s.a.1);
                let way = way * (1.0 / way.len().max(1e-6));
                // Beside the line it drove, not behind where it is now.
                let off = ((p.x - s.a.0) * way.z - (p.z - s.a.1) * way.x).abs();
                last = Some((SWATH - off, way));
            }
        }
        last
    }

    fn carpet(&self, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        // A woven pattern: diamonds in a lattice, with stars in them.
        let (s, k) = sin_cos(0.12 * self.side);
        let (x, z) = ((p.x * k - p.z * s) / 5.2, (p.x * s + p.z * k) / 5.2);
        let (u, v) = ((x + z) * FRAC_1_SQRT_2, (z - x) * FRAC_1_SQRT_2);
        let (i, j) = (u.floor(), v.floor());
        let (a, b) = (u - i - 0.5, v - j - 0.5);
        let edge = 0.5 - a.abs().max(b.abs());
        let r = (a * a + b * b).sqrt();
        let odd = (i + j).rem_euclid(2.0) > 0.5;
        let star = r - 0.17 - 0.07 * cos(atan2(b, a) * 8.0);
        let ground = c.main * 0.42;
        let mut tint = ground;
        let see = |d: f32| smooth(wide / 5.2, -wide / 5.2, d);
        tint = tint.mix(c.extra * 0.36, see(edge - 0.10));
        tint = tint.mix(c.light * 0.55, see((edge - 0.10).abs() - 0.012));
        tint = tint.mix(if odd { c.accent * 0.5 } else { c.light * 0.5 }, see(star));
        tint = tint.mix(c.deep * 0.8, see(r - 0.075));
        tint = tint.mix(c.light * 0.5, see((r - 0.33).abs() - 0.010));
        // Worn and old, its colours have come closer together.
        let tint = tint.mix(ground, 0.30);
        // Tufts, and the way they lie.
        let tuft = noise2(p.x * 11.0, p.z * 11.0, 3) * detail(wide, 0.12)
            + 0.7 * noise2(p.x * 27.0, p.z * 27.0, 4) * detail(wide, 0.05);
        let mut tint = tint;
        let (mut lie, mut tone) = {
            let a = 3.0 * fbm2(p.x * 0.22, p.z * 0.22, self.sheet, 3);
            (v3(sin(a), 0.0, cos(a)) * 0.35, 0.90)
        };
        let clean = self.passed(p);
        if let Some((deep, way)) = clean {
            lie = way;
            // The brush leaves fine lines, the wheels two deeper ones.
            let off = SWATH - deep;
            let lines = cos(off * 21.0) * detail(wide, 0.18);
            let wheel = smooth(0.10, 0.04, (off - 0.86).abs());
            tone = 1.0 + 0.035 * lines - 0.10 * wheel - 0.22 * smooth(0.10, 0.0, deep);
        } else {
            // Crumbs and fluff.
            for (fine, much) in [(2.3f32, 0.30f32), (4.4, 0.22)] {
                let (u, v) = (p.x * fine, p.z * fine);
                let (i, j) = (u.floor(), v.floor());
                let own = |k| hash(i as i32, j as i32, self.sheet + 20 + k + fine as i32 * 9);
                if own(0) < much * self.dust {
                    let (a, b) = (u - i - 0.3 - 0.4 * own(1), v - j - 0.3 - 0.4 * own(2));
                    let r = (a * a + b * b).sqrt() * (0.7 + 0.8 * own(3));
                    tint = tint.mix(
                        V3::all(0.42).mix(c.light * 0.6, own(4)),
                        0.8 * smooth(0.14, 0.08, r),
                    );
                }
            }
            tint = tint.mix(V3::all(0.16), 0.14 * self.dust.min(1.5));
        }
        // Pile that lies away from the eye is lighter.
        let sheen = lie.dot(v3(0.92, 0.0, 0.38));
        let tone = tone * (1.0 + 0.46 * sheen) * (1.0 + 0.34 * tuft);
        let n = (n + v3(tuft * 0.35, 0.0, tuft * 0.25) - lie * 0.24).unit();
        Matter::new(tint * tone.max(0.1), 0.95, 0.0, n)
    }

    fn boards(&self, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        let (s, k) = sin_cos(0.35 * self.side);
        let (x, z) = (p.x * k - p.z * s, p.x * s + p.z * k);
        let row = (x / 1.5).floor();
        let long = 9.0;
        let shift = hash(row as i32, 1, 9) * long;
        let piece = ((z + shift) / long).floor();
        let own = hash(row as i32, piece as i32, 11);
        let (a, b) = (x / 1.5 - row, (z + shift) / long - piece);
        let gap = (a.min(1.0 - a) * 1.5).min(b.min(1.0 - b) * long);
        let line = smooth(0.035, 0.012, gap) * detail(wide, 0.08);
        let ring = fbm2(x * 1.1 + own * 40.0, z * 0.07 + own * 9.0, 5, 3) * 3.0;
        let grain = 0.82
            + 0.20 * cos(ring * 5.0)
            + 0.14 * noise2(x * 22.0, z * 1.6, 6) * detail(wide, 0.08);
        let wood = v3(0.25, 0.12, 0.055).mix(c.main * 0.22, 0.22) * (0.75 + 0.5 * own);
        let mut tint = wood * (grain * (1.0 - 0.8 * line));
        let mut rough = 0.24;
        if self.style != TRAILS {
            // Dust on it, where it has not been yet.
            let clean = self
                .passed(p)
                .map_or(0.0, |(deep, _)| smooth(0.0, 0.10, deep));
            let fall = 0.62 + 0.45 * fbm2(p.x * 0.5, p.z * 0.5, self.sheet, 5);
            let veil = ((0.20 + 0.42 * self.dust.min(1.6)) * fall * (1.0 - clean)).clamp(0.0, 0.9);
            let speck = 0.9 + 0.3 * noise2(p.x * 30.0, p.z * 30.0, 8) * detail(wide, 0.05);
            tint = tint.mix(
                V3::all(0.30).mix(c.mist, 0.3) * speck,
                if self.dust > 0.0 { veil } else { 0.0 },
            );
            rough = 0.18 + 0.75 * (veil * 1.6).min(1.0);
        }
        let mut glow = V3::ZERO;
        if self.style == BOARDS {
            // The moon through a window with panes, and leaves before it.
            let up = 11.0 / self.moon.y;
            let q = p + self.moon * up;
            let (u, v) = (
                q.x - self.moon.x * up + 1.0 * self.side,
                q.z - self.moon.z * up - 0.4,
            );
            let (u, v) = ((u * 0.94 + v * 0.34) / 3.6, (v * 0.94 - u * 0.34) / 4.4);
            let (i, j) = (u.round(), v.round());
            let soft = 0.045;
            let pane =
                smooth(0.44, 0.44 - soft, (u - i).abs()) * smooth(0.45, 0.45 - soft, (v - j).abs());
            let inside = (i.abs() <= 1.0) && (j.abs() <= 1.0);
            if inside && pane > 0.0 {
                let leaf = smooth(0.05, 0.30, fbm2(u * 2.1 + 5.0, v * 2.1, self.sheet + 3, 4));
                let walk = Walk {
                    from: 0.03,
                    to: 12.0,
                    steps: 40,
                    pace: 0.95,
                    near: 0.01,
                };
                let open = shadow(p + n * 0.02, self.moon, walk, 22.0, |q| self.field(q));
                let light = c.light.mix(c.mist, 0.30) * (2.0 * self.room);
                glow = tint * light * (pane * open * (1.0 - 0.75 * leaf));
            }
        }
        if self.style == TRAILS {
            // Where its lamp went by, on an open shutter.
            for s in self.path.near(p.x, p.z) {
                let (d, _) = s.to(p.x, p.z);
                let t = s.tag;
                let tint = if t < 0.5 {
                    c.extra.mix(c.main, t * 2.0)
                } else {
                    c.main.mix(c.accent, t * 2.0 - 1.0)
                };
                let core = smooth(0.050 + wide, 0.024, d);
                let near = exp(-d * d * 9.0) * 0.055 * smooth(1.3, 0.6, d);
                let k = (core * 1.5 + near) * (0.35 + 0.65 * t) * self.lamp;
                let light = tint.mix(c.light, 0.35 * core) * k;
                // The brightest, not their sum: they overlap end to end.
                glow = v3(
                    glow.x.max(light.x),
                    glow.y.max(light.y),
                    glow.z.max(light.z),
                );
            }
        }
        Matter::new(tint, rough, 0.0, n).glowing(glow)
    }

    fn thing(&self, i: usize, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        let t = &self.things[i];
        let q = t.own(p);
        match t.kind {
            Kind::Leg(_) => Matter::new(v3(0.16, 0.085, 0.045), 0.35, 0.0, n),
            Kind::Marble(k) => {
                let swirl = sin(q.x / t.size * 4.0 + 3.0 * noise(q * (2.0 / t.size)));
                let tint = c.turn(k).mix(c.light, 0.5 + 0.5 * smooth(0.1, 0.5, swirl));
                Matter::new(tint * 0.7, 0.03, 0.0, n)
            }
            Kind::Cube(k) => {
                // A mark painted on each side.
                let (u, v, m) = if q.x.abs() > t.size * 0.94 {
                    (q.z, q.y, 0)
                } else if q.y.abs() > t.size * 0.94 {
                    (q.x, q.z, 1)
                } else {
                    (q.x, q.y, 2)
                };
                let (u, v) = (u / t.size, v / t.size);
                let r = (u * u + v * v).sqrt();
                let mark = match (k + m) % 3 {
                    0 => (r - 0.45).abs() - 0.10,
                    1 => r - 0.32 - 0.14 * cos(atan2(v, u) * 5.0),
                    _ => (u.abs() * 0.87 + v * 0.5).max(-v) - 0.34,
                };
                let ink = c.turn(k + m) * 0.75;
                let frame = smooth(0.80, 0.84, u.abs().max(v.abs()));
                let wood = v3(0.62, 0.44, 0.26);
                let on = smooth(0.02, -0.02, mark).max(frame);
                Matter::new(wood.mix(ink, on), 0.45, 0.0, n)
            }
            Kind::Coin => {
                let r = (q.x * q.x + q.z * q.z).sqrt() / t.size;
                let bump = 0.25
                    * noise2(q.x * 14.0, q.z * 14.0, 3)
                    * smooth(0.85, 0.75, r)
                    * detail(wide, 0.06);
                Matter::new(
                    v3(0.85, 0.62, 0.30),
                    0.28,
                    1.0,
                    (n + v3(bump, 0.0, bump)).unit(),
                )
            }
            Kind::Crayon(k) => {
                let wrap = q.x < 0.48 && q.x > -0.85;
                let tint = c.turn(k) * if wrap { 0.55 } else { 0.8 };
                let band = smooth(0.03, 0.01, ((q.x + 0.18).abs() - 0.5).abs());
                Matter::new(tint.mix(V3::all(0.03), 0.8 * band), 0.5, 0.0, n)
            }
            Kind::Fluff(_) => {
                let strand = 0.8 + 0.5 * noise(p * 22.0) * detail(wide, 0.05);
                Matter::new(V3::all(0.55).mix(c.light, 0.25) * strand, 1.0, 0.0, n)
            }
            Kind::Robot => self.shell(robot(q).1, n),
        }
    }

    fn shell(&self, what: What, n: V3) -> Matter {
        let c = &self.cols;
        match what {
            What::Top => {
                // Brushed: its shine runs around.
                Matter::new(V3::all(0.055) + c.deep * 0.4, 0.22, 0.0, n)
            }
            What::Rubber => Matter::new(V3::all(0.040), 0.45, 0.0, n),
            What::Lens => Matter::new(V3::all(0.010), 0.05, 0.0, n),
            What::Lit(0) => Matter::new(V3::all(0.1), 0.2, 0.0, n)
                .glowing(c.light.mix(c.accent, 0.25) * (4.5 * self.lamp)),
            What::Lit(_) => {
                Matter::new(V3::all(0.05), 0.2, 0.0, n).glowing(c.accent * (3.0 * self.lamp))
            }
            _ => Matter::new(V3::all(0.68).mix(c.light, 0.3) * 0.8, 0.24, 0.0, n),
        }
    }
}

impl Solid for Home {
    fn field(&self, p: V3) -> f32 {
        self.which(p).0
    }

    fn matter(&self, p: V3, n: V3, _d: V3, wide: f32) -> Matter {
        let c = &self.cols;
        match self.which(p).1 {
            What::Floor if self.style == CARPET => self.carpet(p, n, wide),
            What::Floor => self.boards(p, n, wide),
            What::Wall => {
                let board = smooth(1.05, 1.0, p.y);
                let paint = c.mist.mix(c.main, 0.2) * 0.35;
                Matter::new(paint.mix(V3::all(0.45), board), 0.7, 0.0, n)
            }
            What::Cat => {
                let cat = self.cat.as_ref().expect("only where there is a cat");
                if let Some(k) = cat.eye(p) {
                    let green = v3(0.60, 0.62, 0.12);
                    return Matter::new(green * k + V3::all(0.004), 0.08, 0.0, n);
                }
                Matter::new(cat.fur(p, c.mist, detail(wide, 0.03)), 0.85, 0.0, n)
            }
            What::Thing(i) => self.thing(i, p, n, wide),
            what => self.shell(what, n),
        }
    }

    fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    fn fill(&self, n: V3) -> V3 {
        let c = &self.cols;
        let k = match self.style {
            CARPET => 0.34,
            BOARDS => 0.17,
            TRAILS => 0.09,
            _ => 0.30,
        };
        let window = smooth(0.80, 0.93, n.dot(v3(-self.side * 0.5, 0.75, 0.42).unit()));
        c.mist.mix(c.light, 0.35) * (k * self.room * (0.65 + 0.35 * n.y))
            + c.light * (window * 0.9 * k * self.room)
    }

    fn sky(&self, _ray: Ray) -> V3 {
        self.cols.mist * (0.08 * self.room)
    }

    fn walk(&self) -> Walk {
        let low = self.style > TRAILS;
        Walk {
            from: if low { 4.0 } else { 12.0 },
            to: if low { 60.0 } else { 55.0 },
            steps: 120,
            pace: 0.93,
            near: 0.0,
        }
    }

    fn corner(&self) -> f32 {
        0.7
    }

    fn air(&self, ray: Ray, t: f32, behind: V3) -> V3 {
        if self.style < TRAILS {
            return behind;
        }
        // Light in the air around its lamps.
        let toward = v3(self.way.0, 0.0, self.way.1);
        let glow = halo(ray, t, self.at + toward * 2.0 + v3(0.0, 0.6, 0.0), 0.35);
        let k = if self.style == TRAILS { 0.006 } else { 0.022 };
        behind + self.cols.accent.mix(self.cols.light, 0.5) * (glow * k * self.lamp)
    }
}

impl Stage for Home {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                CARPET => 1.15,
                BOARDS => 1.35,
                TRAILS => 1.4,
                _ => 1.25,
            },
            bloom: if self.style == TRAILS { 0.22 } else { 0.10 },
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let (t, light) = seen(self, ray, self.eye.tan * px * 0.5, true);
        let far = (t - self.focus).abs();
        let blur = if self.style > TRAILS {
            0.013 * smooth(1.6, 12.0, far)
        } else {
            0.003 * smooth(4.0, 14.0, far)
        };
        Shot { light, blur }
    }
}
