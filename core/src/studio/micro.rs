//! Micro: old computers that never were, and the rooms they stand in.

use super::cat::{COATS, Cat, Pose, wrapped};
use super::games::{GAMES, Game};
use super::light::{Eye, Ray, Walk, ball, bar, block, drum, ring};
use super::maths::{V3, cos, exp, fbm2, hash, noise2, sin, sin_cos, smooth, v3};
use super::pixels::{Page, tube};
use super::solid::{Lamp, Matter, Solid, detail, seen};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style, Switch};

pub(super) static SET: Set = Set {
    id: "micro",
    title: "Micro",
    about: "Old computers that never were, left on for the night",
    style_hint: "Which computers, and where",
    styles: &[
        Style {
            name: "desk",
            about: "a home computer on its desk",
        },
        Style {
            name: "luggable",
            about: "one with a handle, by a window at night",
        },
        Style {
            name: "mainframe",
            about: "a room full of tapes and blinking lights",
        },
        Style {
            name: "wall",
            about: "shelves full of screens",
        },
    ],
    palettes: &[
        Palette {
            name: "beige",
            colours: [
                "#0d0b0a", "#4a4a5a", "#ffe8c4", "#8affa0", "#ff9a3c", "#6ab8ff",
            ],
        },
        Palette {
            name: "synthroom",
            colours: [
                "#0a0614", "#4a2a7a", "#ffe4f0", "#ff5ab0", "#5ae8ff", "#ffc04a",
            ],
        },
        Palette {
            name: "basement",
            colours: [
                "#060a08", "#2a4a3a", "#f0ffe0", "#ffb03a", "#6aff9a", "#e86a4a",
            ],
        },
        Palette {
            name: "bakelite",
            colours: [
                "#0c0604", "#5a3424", "#ffe0b0", "#ff8a3a", "#ffd88a", "#7ac8b0",
            ],
        },
        Palette {
            name: "cleanroom",
            colours: [
                "#070a0e", "#4a6a80", "#f4faff", "#5ac8ff", "#ff6a5a", "#a8f0d0",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "screens",
            title: "Screens",
            hint: "How bright the screens and the little lamps are",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "lamp",
            title: "Lamp",
            hint: "How bright the room is",
            min: 0.1,
            max: 2.0,
        },
        Slider {
            key: "wear",
            title: "Wear",
            hint: "How yellow the plastic has become",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "focus",
            title: "Focus",
            hint: "How soon the rest goes out of focus",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: Some(Switch {
        key: "cat",
        off: "no-cat",
        title: "Cat",
        hint: "A cat where it is warm",
    }),
    build,
};

/// From key to key on a keyboard.
/// From cabinet to cabinet in the machine room.
const WIDE: f32 = 7.4;

const KEY: f32 = 0.285;

const DESK: usize = 0;
const LUGGABLE: usize = 1;
const MAINFRAME: usize = 2;

/// Lengths are in tenths of a metre.
const PITCH: (f32, f32) = (5.4, 4.7);

/// What is on one screen.
enum Show {
    Page(Page, [V3; 10]),
    Game(Box<Game>),
    /// Snow, where nothing is received.
    Snow,
    /// A curve on a tube of one colour.
    Wave(V3, f32),
}

struct Room {
    eye: Eye,
    style: usize,
    cols: Colours,
    shows: Vec<Show>,
    means: Vec<V3>,
    cat: Option<Cat>,
    lamps: Vec<Lamp>,
    /// The main computer stands here, turned this way.
    at: V3,
    way: (f32, f32),
    screens: f32,
    lamp: f32,
    wear: f32,
    blur: f32,
    focus: f32,
    side: f32,
    sheet: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Floor,
    Wall,
    Plastic,
    /// A number: which screen; where on it, from -1 to 1.
    Glass(i32, f32, f32),
    Dark,
    /// A key: its number.
    Key(i32),
    Steel,
    Lit(i32),
    Mug,
    Red,
    Disk(i32),
    Cat,
    /// The front of a cabinet: its number, across and up.
    Front(i32, f32, f32),
    /// A reel: how far from its middle, and the way there.
    Reel(i32, f32, f32),
    Shelf,
}

fn phosphor(tint: V3, ground: V3) -> [V3; 10] {
    let dim = tint * 0.35;
    [
        ground * 0.010,
        tint,
        tint * 1.1,
        tint * 1.3,
        tint * 1.2,
        dim,
        ground * 0.030,
        tint * 0.8,
        ground * 0.02,
        ground * 0.03,
    ]
}

fn show(kind: i32, tint: V3, c: &Colours, sheet: i32, (cols, rows): (usize, usize)) -> Show {
    match kind {
        0..=3 => {
            let mut page = Page::new(cols, rows, 0);
            super::prompt::write(&mut page, kind as usize, sheet);
            Show::Page(page, phosphor(tint, tint))
        }
        4 => {
            let mut page = Page::new(cols, rows, 0);
            super::terminal::session(&mut page, sheet);
            Show::Page(page, phosphor(tint, tint))
        }
        5 | 6 => Show::Game(Box::new(Game::new(
            (sheet % 97) % GAMES,
            sheet,
            [c.light, c.main, c.accent, c.extra],
        ))),
        7 => Show::Wave(tint, (sheet % 61) as f32),
        _ => Show::Snow,
    }
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [screens, lamp, wear, focus] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet();
    let mut room = Room {
        eye: Eye::new(v3(0.0, 3.0, -14.0), v3(0.0, 2.0, 0.0), 0.3),
        style: b.style,
        cols: c,
        shows: Vec::new(),
        means: Vec::new(),
        cat: None,
        lamps: Vec::new(),
        at: V3::ZERO,
        way: (0.0, 1.0),
        screens,
        lamp,
        wear,
        blur: focus,
        focus: 14.0,
        side,
        sheet,
    };
    let coat = (hash(sheet, 1, 1) * COATS as f32) as usize % COATS;
    let mut cat = Cat::new(Pose::Loaf, wrapped(side), coat, sheet);
    let tints = [c.main, c.accent, c.extra, c.light];
    match b.style {
        DESK => {
            let far = 17.5;
            let x = b.spot(side) * far * 0.268;
            room.at = v3(x, 0.0, 0.0);
            room.way = sin_cos(side * 0.30);
            room.eye = Eye::new(v3(0.0, 4.9, -far), v3(0.0, 3.45, 0.0), 0.268);
            let kind = [0, 2, 4, 5][b.rng.randrange(4) as usize];
            room.shows.push(show(kind, c.main, &c, sheet, (44, 22)));
            room.lamps.push(Lamp {
                at: v3(x - side * 9.0, 9.5, -5.0),
                light: c.light.mix(c.accent, 0.35) * (170.0 * lamp),
                size: 1.6,
                shades: true,
            });
            // On the monitor, where the warm air comes out.
            cat.at = room.out(v3(0.35 * side, 5.55, 1.1));
            cat.size = 2.9;
            cat.way = sin_cos(std::f32::consts::PI + side * 0.45);
            cat.head = sin_cos(-side * 0.35);
        }
        LUGGABLE => {
            let far = 15.0;
            let x = b.spot(side) * far * 0.235;
            room.at = v3(x, 0.0, 0.0);
            room.way = sin_cos(side * 0.42);
            room.eye = Eye::new(v3(0.0, 4.0, -far), v3(0.0, 2.35, 0.0), 0.235);
            let kind = [0, 2, 4][b.rng.randrange(3) as usize];
            room.shows.push(show(kind, c.main, &c, sheet, (40, 18)));
            room.lamps.push(Lamp {
                at: v3(x + side * 8.0, 8.0, -6.0),
                light: c.light.mix(c.accent, 0.5) * (80.0 * lamp),
                size: 1.4,
                shades: true,
            });
            cat = Cat::new(Pose::Sit, wrapped(-side), coat, sheet);
            cat.at = v3(x - side * 5.0, 0.0, 0.6);
            cat.size = 3.1;
            // It looks out of the window.
            cat.way = sin_cos(side * 0.5);
            cat.head = sin_cos(-side * 0.6);
        }
        MAINFRAME => {
            room.eye = Eye::new(
                v3(side * 13.0, 13.5, -40.0),
                v3(-side * 1.5, 9.2, 0.0),
                0.285,
            );
            for (k, x) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
                room.lamps.push(Lamp {
                    at: v3(x * 11.0 * b.wide.min(3.0), 27.0, -13.0),
                    light: c.light.mix(c.mist, 0.3) * (620.0 * lamp),
                    size: 4.0,
                    shades: k == 1,
                });
            }
            cat = Cat::new(Pose::Sit, wrapped(side), coat, sheet);
            cat.at = v3(-side * b.uniform(0.1, 0.4) * 11.0 * b.wide, 0.0, -9.0);
            cat.size = 3.2;
            cat.way = sin_cos(0.35);
            cat.head = sin_cos(b.uniform(-0.5, 0.5));
        }
        _ => {
            let far = 25.0;
            room.eye = Eye::new(v3(side * 5.0, 9.6, -far), v3(side * 0.6, 9.4, 0.0), 0.285);
            for i in 0..24 {
                let kind = [0, 5, 4, 7, 2, 8, 6, 4, 0, 7, 5, 2][(i % 12) as usize];
                let tint = tints[(hash(i, 3, sheet) * 4.0) as usize % 4];
                room.shows.push(show(kind, tint, &c, sheet + i, (42, 18)));
            }
            room.lamps.push(Lamp {
                at: v3(-side * 14.0, 22.0, -16.0),
                light: c.light.mix(c.mist, 0.3) * (210.0 * lamp),
                size: 3.0,
                shades: true,
            });
            // On one of the shelves, before a screen.
            let i = (-side * b.wide * 0.55).round();
            cat.at = v3(i * PITCH.0 + 0.4, 2.0 * PITCH.1 - 1.98, -2.35);
            cat.size = 2.5;
            cat.way = sin_cos(std::f32::consts::PI * 0.5 * side);
            cat.head = sin_cos(side * 0.9);
        }
    }
    room.means = room.shows.iter().map(Show::mean).collect();
    // The light of the screens on what is before them.
    match b.style {
        DESK | LUGGABLE => {
            let mean = room.means[0];
            room.lamps.push(Lamp {
                at: room.out(v3(0.0, 3.0, -2.2)),
                light: (mean + c.main * 0.03) * (26.0 * screens),
                size: 1.5,
                shades: false,
            });
        }
        MAINFRAME => {}
        _ => {
            for k in 0..5 {
                let x = (k as f32 - 2.0) * 0.36 * b.wide * 7.1;
                let y = 9.4 + if k % 2 == 0 { 3.0 } else { -3.0 };
                let (i, j) = ((x / PITCH.0).round(), (y / PITCH.1).round());
                let mean = room.means[room.number(i, j) as usize];
                room.lamps.push(Lamp {
                    at: v3(i * PITCH.0, j * PITCH.1, -4.0),
                    light: mean * (30.0 * screens),
                    size: 1.0,
                    shades: false,
                });
            }
        }
    }
    let target = match b.style {
        DESK | LUGGABLE => room.at + v3(0.0, 2.8, -0.5),
        MAINFRAME => v3(0.0, 9.0, -4.0),
        _ => v3(0.0, 9.4, -2.0),
    };
    room.focus = (target - room.eye.o).len();
    room.cat = b.switch.then_some(cat);
    Box::new(room)
}

impl Show {
    /// Its light at (`x`, `y`), -1 to 1 across and up; a pixel is `wide`.
    fn light(&self, x: f32, y: f32, wide: f32, sheet: i32) -> V3 {
        let (u, v) = (0.5 + 0.5 * x, 0.5 - 0.5 * y);
        match self {
            Show::Page(page, inks) => {
                let (w, h) = page.dots();
                let (cw, ch) = (w * 1.10, h * 1.12);
                let at = (u * cw - 0.05 * w, v * ch - 0.06 * h);
                let wide = wide * 0.5 * cw;
                let light = page.light(at, wide, |n, _| inks[usize::from(n) % 10]);
                (light + inks[1] * 0.006) * tube(at, wide, 0.0)
            }
            Show::Game(game) => {
                // Upright games on a wide screen: dark to both sides.
                let u = 0.5 + (u - 0.5) * 1.45;
                game.light(u, v, wide * 0.72) + V3::all(0.006)
            }
            Show::Snow => {
                let (i, j) = ((u * 170.0) as i32, (v * 130.0) as i32);
                let see = detail(wide, 0.012);
                let grain = 0.42 + (hash(i, j, sheet) - 0.42) * see;
                let band = 1.0 + 0.5 * exp(-(v - 0.3) * (v - 0.3) * 60.0);
                V3::all(0.24 * grain * band)
            }
            Show::Wave(tint, k) => {
                let line = |f: f32, a: f32| {
                    let y0 = a * sin(x * f + k) * cos(x * 1.7 + k * 0.5);
                    let slope = 1.0 + (f * a) * (f * a) * 0.4;
                    exp(-(y - y0) * (y - y0) * 900.0 / slope)
                };
                let grid = |v: f32| {
                    let v = v * 5.0;
                    smooth(0.05, 0.0, (v - v.round()).abs()) * detail(wide, 0.03)
                };
                *tint
                    * (0.03
                        + 1.6 * line(9.0, 0.62)
                        + 0.7 * line(21.0, 0.30)
                        + 0.09 * grid(x).max(grid(y)))
            }
        }
    }

    fn mean(&self) -> V3 {
        let mut sum = V3::ZERO;
        for j in 0..12 {
            for i in 0..12 {
                let at = |k: i32| (k as f32 + 0.5) / 6.0 - 1.0;
                sum += self.light(at(i), at(j), 0.16, 1);
            }
        }
        sum * (1.0 / 144.0)
    }
}

/// A screen in its case, the glass at the origin facing -z, `a` and `b`
/// half its width and height.
fn monitor(q: V3, a: f32, b: f32, n: i32) -> (f32, What) {
    let hull = block(q - v3(0.0, 0.0, 1.9), v3(a + 0.45, b + 0.45, 2.3), 0.0);
    if hull > 0.6 {
        return (hull, What::Plastic);
    }
    let front = block(q - v3(0.0, -0.06, 0.40), v3(a + 0.36, b + 0.42, 0.46), 0.10);
    let hollow = block(q - v3(0.0, 0.0, -0.05), v3(a + 0.06, b + 0.06, 0.42), 0.22);
    // The hollow leans in towards the glass.
    let front = front.max(-hollow);
    let deep = q.z.clamp(0.7, 3.6);
    let k = 1.0 - (deep - 0.7) * 0.15;
    let back = block(
        v3(q.x / k, q.y / k, q.z - 2.2),
        v3(a + 0.16, b + 0.18, 1.5),
        0.22,
    ) * 0.56;
    // Slots for the warm air.
    let slots = if q.y > b * 0.7 && q.z > 1.2 {
        0.03 * smooth(0.2, 0.8, cos(q.z * 14.0))
    } else {
        0.0
    };
    let mut best = (front.min(back + slots), What::Plastic);
    let glass = (q - v3(0.0, 0.0, 7.10)).len() - 7.0;
    let glass = glass.max(q.x.abs() - a - 0.10).max(q.y.abs() - b - 0.10);
    if glass < best.0 {
        best = (glass, What::Glass(n, q.x / a, q.y / b));
    }
    // A knob and a little lamp below it.
    let knob = drum(
        v3(q.x - a * 0.86, q.z + 0.08, q.y + b + 0.26),
        0.075,
        0.06,
        0.02,
    );
    if knob < best.0 {
        best = (knob, What::Dark);
    }
    let lamp = ball(q - v3(a * 0.62, -b - 0.26, -0.05), 0.040);
    if lamp < best.0 {
        best = (lamp, What::Lit(0));
    }
    best
}

/// A keyboard lying at the origin, its front towards -z.
fn keys(q: V3, half: f32) -> (f32, What) {
    // It slopes up towards the back.
    let (s, c) = (0.105, 0.9945);
    let q = v3(q.x, q.y * c - q.z * s, q.z * c + q.y * s);
    let body = block(q - v3(0.0, 0.14, 0.0), v3(half, 0.17, 0.92), 0.06);
    if body > 0.35 {
        return (body, What::Plastic);
    }
    let mut best = (body, What::Plastic);
    let row = (q.z / KEY).round().clamp(-2.0, 2.0);
    let shift = row * 0.08;
    let many = ((half - 0.22) / KEY).floor();
    let col = ((q.x + shift) / KEY).round().clamp(-many, many);
    let bar = row < -1.5 && col.abs() <= 3.0;
    let (col, wide) = if bar { (0.0, 3.4 * KEY) } else { (col, 0.115) };
    let at = v3(col * KEY - if bar { 0.0 } else { shift }, 0.36, row * KEY);
    let p = q - at;
    // Narrower at the top.
    let lean = 1.0 + (p.y * 1.1).clamp(-0.1, 0.2);
    let key = block(
        v3(p.x * lean, p.y, p.z * lean),
        v3(wide, 0.10, 0.115),
        0.035,
    ) * 0.85;
    if key < best.0 {
        let own = (hash(col as i32, row as i32, 7) * 100.0) as i32;
        let end = col.abs() >= many - 0.5 || row > 1.5;
        best = (
            key,
            What::Key(if bar {
                50
            } else if end {
                100 + own
            } else {
                own
            }),
        );
    }
    best
}

impl Room {
    /// From the main computer's own space into the room.
    fn out(&self, q: V3) -> V3 {
        let (s, c) = self.way;
        self.at + v3(q.x * c + q.z * s, q.y, q.z * c - q.x * s)
    }

    fn own(&self, p: V3) -> V3 {
        let q = p - self.at;
        let (s, c) = self.way;
        v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c)
    }

    /// Which show runs on the screen at a place of the wall.
    fn number(&self, i: f32, j: f32) -> i32 {
        ((i as i32) * 5 + (j as i32) * 7 + self.sheet % 24).rem_euclid(24)
    }

    fn desk(&self, p: V3, best: &mut (f32, What)) {
        let mut add = |(d, what): (f32, What)| {
            if d < best.0 {
                *best = (d, what);
            }
        };
        add((p.y, What::Floor));
        add((8.5 - p.z, What::Wall));
        let q = self.own(p);
        let away = block(q - v3(0.0, 2.8, -0.2), v3(3.0, 2.9, 3.9), 0.0);
        if away > 0.8 {
            add((away, What::Plastic));
        } else {
            Self::computer(q, &mut add);
        }
        // A mug, a stick, disks.
        let s = self.side;
        let m = p - self.at - v3(s * 5.0, 0.0, -1.4);
        if m.len() < 3.0 {
            let mug = drum(m - v3(0.0, 0.50, 0.0), 0.42, 0.50, 0.04);
            let mug = mug.max(-drum(m - v3(0.0, 0.62, 0.0), 0.36, 0.50, 0.02));
            let handle = ring(v3(m.x - 0.46, m.z, m.y - 0.50), 0.25, 0.055);
            add((mug.min(handle.max(0.36 - m.x)), What::Mug));
            add((drum(m - v3(0.0, 0.42, 0.0), 0.37, 0.40, 0.01), What::Dark));
        } else {
            add((m.len() - 1.5, What::Mug));
        }
        let m = p - self.at - v3(-s * 4.4, 0.0, -2.9);
        if m.len() < 3.2 {
            add((
                block(m - v3(0.0, 0.22, 0.0), v3(0.62, 0.22, 0.62), 0.10),
                What::Dark,
            ));
            let tip = v3(0.12, 1.45, 0.05);
            add((bar(m, v3(0.0, 0.4, 0.0), tip, 0.075, 0.06), What::Steel));
            add((ball(m - tip, 0.21), What::Red));
            add((drum(m - v3(-0.38, 0.46, 0.38), 0.13, 0.05, 0.02), What::Red));
        } else {
            add((m.len() - 1.7, What::Dark));
        }
        let m = p - self.at - v3(s * 5.1, 0.0, -3.9);
        for k in 0..4 {
            let (sn, cs) = sin_cos(0.35 * hash(k, 3, self.sheet) * s + 0.15);
            let u = v3(
                m.x * cs - m.z * sn,
                m.y - 0.035 - 0.075 * k as f32,
                m.x * sn + m.z * cs,
            );
            add((block(u, v3(0.66, 0.030, 0.66), 0.01), What::Disk(k)));
        }
    }

    /// The home computer: a case, a monitor on it, a keyboard before it.
    fn computer(q: V3, add: &mut impl FnMut((f32, What))) {
        // The case under the monitor, two disk drives in it.
        let case = block(q - v3(0.0, 0.78, 1.4), v3(2.75, 0.62, 2.1), 0.10);
        let mut case = case;
        if case < 0.3 && q.z < 0.2 {
            for y in [0.52f32, 1.02] {
                let slot = block(q - v3(1.30, y, -0.70), v3(1.05, 0.20, 0.09), 0.03);
                case = case.max(-slot);
                add((
                    block(q - v3(1.30, y, -0.60), v3(1.02, 0.025, 0.06), 0.01),
                    What::Dark,
                ));
                add((
                    block(q - v3(2.12, y - 0.10, -0.66), v3(0.10, 0.05, 0.05), 0.02),
                    What::Lit(1),
                ));
            }
            let groove = (q.x + 1.4).abs() < 0.95 && q.y < 1.15;
            if groove {
                case += 0.035 * smooth(0.1, 0.7, cos(q.y * 26.0));
            }
        }
        add((case, What::Plastic));
        add(monitor(q - v3(0.0, 3.46, -0.55), 1.95, 1.48, 0));
        add((drum(q - v3(0.0, 1.55, 1.2), 1.1, 0.18, 0.05), What::Plastic));
        add(keys(q - v3(-0.15, 0.0, -2.75), 2.35));
    }

    fn luggable(&self, p: V3, best: &mut (f32, What)) {
        let mut add = |(d, what): (f32, What)| {
            if d < best.0 {
                *best = (d, what);
            }
        };
        add((p.y, What::Floor));
        // The window: a frame, a sill, and the night behind.
        let z = p.z - 6.0;
        let u = p.x / 5.2 + 0.31 * self.side;
        let post = v3((u - u.round()) * 5.2, 0.0, z).len() - 0.14;
        let rail = v3(0.0, p.y - 7.4, z).len() - 0.12;
        add((post.min(rail), What::Wall));
        add((
            block(v3(0.0, p.y - 0.1, z), v3(1.0, 0.35, 0.5), 0.05),
            What::Wall,
        ));
        let q = self.own(p);
        // A box with a face: a small screen left, two drives right.
        let hull = block(q - v3(0.0, 1.9, 1.6), v3(3.2, 2.4, 3.2), 0.0);
        if hull > 1.0 {
            add((hull, What::Plastic));
        } else {
            let mut case = block(q - v3(0.0, 1.72, 1.6), v3(2.75, 1.62, 2.1), 0.14);
            let face = block(q - v3(0.0, 1.72, -0.35), v3(2.55, 1.42, 0.45), 0.06);
            case = case.max(-face);
            add((case, What::Plastic));
            add((
                block(q - v3(0.0, 1.72, 0.25), v3(2.6, 1.46, 0.30), 0.02),
                What::Dark,
            ));
            let g = q - v3(-0.98, 1.80, -0.34);
            let rim =
                block(g, v3(1.36, 1.10, 0.10), 0.06).max(-block(g, v3(1.22, 0.95, 0.4), 0.10));
            add((rim, What::Plastic));
            let glass = (g - v3(0.0, 0.0, 5.02)).len() - 5.0;
            let glass = glass.max(g.x.abs() - 1.24).max(g.y.abs() - 0.97);
            add((glass, What::Glass(0, g.x / 1.20, g.y / 0.92)));
            for x in [0.98f32, 1.90] {
                let d = q - v3(x, 1.72, -0.34);
                add((
                    block(d, v3(0.40, 1.16, 0.07), 0.03).max(-block(
                        d - v3(0.0, 0.0, -0.08),
                        v3(0.07, 0.86, 0.10),
                        0.02,
                    )),
                    What::Plastic,
                ));
                add((
                    block(d - v3(0.0, 0.12, -0.10), v3(0.045, 0.26, 0.09), 0.02),
                    What::Steel,
                ));
                add((
                    block(d - v3(0.22, -0.94, -0.06), v3(0.05, 0.035, 0.04), 0.01),
                    What::Lit(1),
                ));
            }
            // Its handle on top, folded up.
            let h = v3(q.x.abs(), q.y - 3.34, q.z - 1.2);
            let top = bar(h, v3(0.0, 0.62, 0.0), v3(0.85, 0.62, 0.0), 0.13, 0.13);
            add((
                top.min(bar(
                    h,
                    v3(0.95, 0.52, 0.0),
                    v3(1.05, -0.05, 0.0),
                    0.10,
                    0.10,
                )),
                What::Dark,
            ));
        }
        // The lid is the keyboard; a curled cord joins them.
        add(keys(q - v3(0.0, 0.0, -2.45), 2.6));
        if q.z > -1.7 && q.z < -0.3 && q.x > 1.2 {
            let a = (q.z + 1.6) * 26.0;
            let (s, c) = sin_cos(a);
            let coil = v3(q.x - 2.1 - 0.12 * c, q.y - 0.24 - 0.12 * s, 0.0).len() - 0.035;
            add((coil * 0.4, What::Dark));
        }
        let m = p - self.at - v3(self.side * 4.6, 0.0, -1.6);
        if m.len() < 3.0 {
            let glass = drum(m - v3(0.0, 0.62, 0.0), 0.40, 0.62, 0.03);
            let glass = glass.max(-drum(m - v3(0.0, 0.75, 0.0), 0.36, 0.62, 0.02));
            add((glass, What::Mug));
            add((drum(m - v3(0.0, 0.42, 0.0), 0.37, 0.38, 0.01), What::Dark));
        } else {
            add((m.len() - 1.5, What::Mug));
        }
    }

    fn mainframe(&self, p: V3, best: &mut (f32, What)) {
        let mut add = |(d, what): (f32, What)| {
            if d < best.0 {
                *best = (d, what);
            }
        };
        add((p.y, What::Floor));
        add((12.0 - p.z, What::Wall));
        add((30.0 - p.y, What::Shelf));
        let i = (p.x / WIDE).round();
        let kind = self.cabinet(i as i32);
        let q = v3(p.x - i * WIDE, p.y, p.z);
        // How far the next one is, which may stand out more.
        let next = WIDE * 0.5 - q.x.abs() + 0.12;
        let body = block(q - v3(0.0, 9.0, 3.4), v3(3.62, 8.9, 3.4), 0.08);
        add((
            body.min(next.max(body - 0.5)),
            What::Front(i as i32, q.x, q.y),
        ));
        if q.z < 1.0 && kind == 0 {
            // Tape: two reels behind glass, the heads below them.
            for (k, (x, y)) in [(-1.55f32, 13.8f32), (1.55, 13.8)].into_iter().enumerate() {
                let r = v3(q.x - x, q.z + 0.32, q.y - y);
                let off = (r.x * r.x + r.z * r.z).sqrt();
                let disc =
                    drum(r, 1.42, 0.05, 0.02).min(drum(r - v3(0.0, 0.16, 0.0), 1.42, 0.04, 0.02));
                let hub = drum(r, 0.46, 0.24, 0.03);
                add((
                    disc.min(hub),
                    What::Reel(i as i32 * 2 + k as i32, off, super::maths::atan2(r.z, r.x)),
                ));
            }
            add((
                block(q - v3(0.0, 11.0, -0.16), v3(1.3, 0.62, 0.20), 0.08),
                What::Steel,
            ));
            for x in [-1.75f32, 1.75] {
                add((
                    drum(v3(q.x - x, q.z + 0.22, q.y - 11.2), 0.20, 0.20, 0.03),
                    What::Steel,
                ));
            }
            // Loops of tape in two columns.
            let frame = block(q - v3(0.0, 11.4, 0.0), v3(3.25, 4.4, 0.16), 0.05);
            let hole = block(q - v3(0.0, 11.4, 0.0), v3(3.05, 4.2, 0.4), 0.05);
            add((frame.max(-hole), What::Dark));
        } else if q.z < 1.0 && kind == 1 {
            // Switches in rows, under the lamps.
            let (u, v) = (q.x / 0.46, (q.y - 8.6) / 0.9);
            let (a, b) = (u.round().clamp(-6.0, 6.0), v.round().clamp(-1.0, 1.0));
            let s = v3(q.x - a * 0.46, q.y - 8.6 - b * 0.9, q.z);
            let up = if hash(a as i32, b as i32, self.sheet + i as i32) < 0.5 {
                0.2
            } else {
                -0.2
            };
            add((
                bar(s, V3::ZERO, v3(0.0, up, -0.34), 0.05, 0.075),
                What::Steel,
            ));
            add((
                block(q - v3(0.0, 6.9, -0.4), v3(3.3, 0.10, 0.6), 0.04),
                What::Steel,
            ));
        }
    }

    fn cabinet(&self, i: i32) -> i32 {
        [0, 1, 0, 2, 0, 1, 3, 0][((i * 3 + self.sheet % 8).rem_euclid(8)) as usize]
    }

    fn shelves(&self, p: V3, best: &mut (f32, What)) {
        let mut add = |(d, what): (f32, What)| {
            if d < best.0 {
                *best = (d, what);
            }
        };
        add((4.2 - p.z, What::Wall));
        let (i, j) = ((p.x / PITCH.0).round(), (p.y / PITCH.1).round());
        let q = v3(p.x - i * PITCH.0, p.y - j * PITCH.1, p.z);
        // Shelves with posts between them.
        let board = v3(
            0.0,
            p.y - (p.y / PITCH.1 - 0.5).round() * PITCH.1 - 0.5 * PITCH.1,
            p.z - 0.9,
        );
        add((block(board, v3(1.0, 0.09, 3.3), 0.02), What::Shelf));
        let post = v3((q.x.abs() - 0.5 * PITCH.0).abs(), 0.0, p.z + 2.0);
        add((block(post, v3(0.09, 1.0, 0.09), 0.02), What::Steel));
        let own = |k: i32| hash(i as i32 * 17 + k, j as i32, self.sheet + 30);
        let small = 0.80 + 0.20 * own(1);
        let (a, b) = (1.95 * small, 1.46 * small);
        let (s, c) = sin_cos((own(2) - 0.5) * 0.36);
        // It stands on its shelf.
        let q = v3(
            q.x + (own(3) - 0.5) * 0.5,
            q.y + 0.5 * PITCH.1 - 0.12 - b - 0.48,
            q.z + 1.4 - 0.7 * own(4),
        );
        let q = v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c);
        let near = (0.5 * PITCH.0 - (p.x - i * PITCH.0).abs()) + 0.25;
        let (d, what) = monitor(q, a, b, self.number(i, j));
        add((d.min(near.max(0.06)), what));
        if d > near.max(0.06) {
            // Only the border of its place: not a surface.
            best.0 = best.0.min(near.max(0.06));
        }
    }

    fn which(&self, p: V3) -> (f32, What) {
        let mut best = (9e9f32, What::Floor);
        match self.style {
            DESK => self.desk(p, &mut best),
            LUGGABLE => self.luggable(p, &mut best),
            MAINFRAME => self.mainframe(p, &mut best),
            _ => self.shelves(p, &mut best),
        }
        if let Some(cat) = self.cat.as_ref().filter(|cat| cat.away(p) < best.0) {
            let d = cat.field(p);
            if d < best.0 {
                best = (d, What::Cat);
            }
        }
        best
    }

    fn plastic(&self, p: V3, own: i32) -> V3 {
        // Once grey, then cream, then yellow; more where the sun came.
        let c = &self.cols;
        let old = 0.20 + 0.42 * self.wear * (0.75 + 0.5 * hash(own, 9, self.sheet));
        let new = v3(0.56, 0.55, 0.52);
        let tint = new.mix(v3(0.60, 0.42, 0.18), old.min(0.95));
        let spot = 1.0
            - 0.10
                * self.wear
                * (0.5 + fbm2(p.x * 1.1 + p.z, p.y * 1.3 + p.z, self.sheet, 4)).clamp(0.0, 1.0);
        tint.mix(c.mist, 0.06) * (spot * 0.9)
    }

    /// The front of a cabinet in the machine room.
    fn front(&self, i: i32, x: f32, y: f32, p: V3, n: V3, wide: f32) -> Matter {
        let c = &self.cols;
        let kind = self.cabinet(i);
        let body = self.plastic(p, i).mix(c.mist, 0.35) * 0.75;
        if n.z > -0.7 {
            return Matter::new(body, 0.45, 0.0, n);
        }
        let own = |a: i32, b: i32| hash(a + 90 * i, b, self.sheet + 70);
        let trim = y > 16.6;
        let mut m = Matter::new(
            if trim {
                c.turn((i.rem_euclid(3)) as usize) * 0.42
            } else {
                body
            },
            0.42,
            0.0,
            n,
        );
        let line = |d: f32, w: f32| smooth(w, w * 0.5, d.abs()) * detail(wide, w * 2.0);
        // Doors and gaps.
        let gap = line(y - 6.4, 0.04)
            .max(line(y - 16.6, 0.04))
            .max(line(x.abs() - 3.52, 0.05));
        m.skin.tint *= 1.0 - 0.8 * gap;
        let vent = y < 5.4 && y > 1.2 && x.abs() < 2.8;
        if vent {
            let k = 0.5 + 0.5 * cos(y * 21.0) * detail(wide, 0.15);
            m.skin.tint *= 0.35 + 0.65 * k;
        }
        match kind {
            0 if y > 7.2 && y < 15.6 && x.abs() < 3.05 => {
                // The dark behind the reels, tape hanging in the columns.
                let tape = line(x.abs() - 1.75, 0.03) * smooth(12.6, 12.4, y);
                m = Matter::new(V3::all(0.025) + c.accent * (0.12 * tape), 0.12, 0.0, n);
                if y < 10.0 {
                    let column = smooth(0.62, 0.60, (x.abs() - 1.75).abs());
                    m.skin.tint += V3::all(0.06 * column);
                }
            }
            1 if y > 10.6 && y < 15.8 && x.abs() < 3.1 => {
                // Lamps in rows; what they show looks like numbers.
                let (u, v) = (x / 0.40, (y - 10.95) / 0.52);
                let (a, b) = (u.round(), v.round());
                let (dx, dy) = ((u - a) * 0.40, (v - b) * 0.52);
                let r = (dx * dx + dy * dy).sqrt();
                m = Matter::new(V3::all(0.030), 0.35, 0.0, n);
                if a.abs() <= 7.0 && (0.0..=9.0).contains(&b) {
                    let on = own(a as i32, b as i32) < 0.42;
                    let tint = c.turn((b as usize / 3 + i.rem_euclid(3) as usize) % 3);
                    let dot = smooth(0.115 + wide * 0.5, 0.10 - wide * 0.5, r);
                    let halo = exp(-r * r * 60.0) * 0.18;
                    let k = if on { 3.4 } else { 0.07 };
                    m.glow = tint * ((dot + halo) * k * self.screens);
                }
            }
            2 if y > 9.0 && y < 14.8 && x.abs() < 2.9 => {
                // A small round tube and dials.
                let (u, v) = (x, y - 12.4);
                let r = (u * u + v * v).sqrt();
                if r < 1.9 {
                    let wave = 0.5 * sin(u * 4.0 + i as f32) * cos(u * 1.3);
                    let k = exp(-(v - wave) * (v - wave) * 260.0) * smooth(1.8, 1.5, r);
                    let grid = line(u - u.round(), 0.02).max(line(v - v.round(), 0.02));
                    m = Matter::new(V3::all(0.01), 0.08, 0.0, n)
                        .glowing(c.main * ((0.03 + 2.2 * k + 0.12 * grid) * self.screens));
                } else if r < 2.05 {
                    m = Matter::new(V3::all(0.5), 0.3, 1.0, n);
                }
            }
            3 if y > 7.0 && y < 16.0 => {
                // Drawers for disks, a lamp on each.
                let k = ((y - 7.0) / 1.8).floor();
                let v = y - 7.0 - k * 1.8;
                let edge =
                    line(v - 0.03, 0.05).max(line(v - 0.9, 0.03) * smooth(1.4, 1.3, x.abs()));
                m.skin.tint *= 1.0 - 0.75 * edge;
                let (dx, dy) = (x - 2.8, v - 1.3);
                let r = (dx * dx + dy * dy).sqrt();
                let on = if own(3, k as i32) < 0.7 { 2.6 } else { 0.1 };
                m.glow = c.turn((k as usize) % 3) * (smooth(0.12, 0.09, r) * on * self.screens);
            }
            _ => {}
        }
        m
    }
}

impl Solid for Room {
    fn field(&self, p: V3) -> f32 {
        self.which(p).0
    }

    fn matter(&self, p: V3, n: V3, d: V3, wide: f32) -> Matter {
        let c = &self.cols;
        match self.which(p).1 {
            What::Floor if self.style == MAINFRAME => {
                let (u, v) = (p.x / 6.0, p.z / 6.0);
                let gap = (0.5 - (u - u.round()).abs()).min(0.5 - (v - v.round()).abs());
                let line = smooth(0.012, 0.004, gap) * detail(wide, 0.08);
                let own = 0.9 + 0.14 * hash(u.round() as i32, v.round() as i32, self.sheet);
                let speck = 1.0 + 0.10 * noise2(p.x * 6.0, p.z * 6.0, 4) * detail(wide, 0.2);
                let tint =
                    c.mist.mix(V3::all(0.45), 0.5) * (0.42 * own * speck * (1.0 - 0.6 * line));
                Matter::new(tint, 0.22, 0.0, n)
            }
            What::Floor => {
                // A wooden top.
                let v = p.z * 0.55 + 0.05 * p.x;
                let ring = fbm2(p.x * 0.16, v * 1.4, self.sheet, 4) * 7.0;
                let grain = 0.75
                    + 0.25 * cos(ring * 6.0)
                    + 0.16 * noise2(p.x * 0.9, p.z * 14.0, 5) * detail(wide, 0.1);
                let wood = v3(0.26, 0.125, 0.055).mix(c.accent * 0.25, 0.25);
                let tint = if self.style == LUGGABLE {
                    wood * 0.45
                } else {
                    wood
                };
                Matter::new(tint * grain, 0.40, 0.0, n)
            }
            What::Wall => {
                if self.style == LUGGABLE {
                    return Matter::new(c.mist * 0.16 + c.deep * 0.4, 0.5, 0.0, n);
                }
                let paint = c.mist.mix(c.deep, 0.35) * 0.62;
                if self.style == DESK {
                    // Paper with a pattern of its time.
                    let (u, v) = (p.x / 1.9, p.y / 1.9);
                    let odd = (u.floor() + v.floor()).rem_euclid(2.0);
                    let (a, b) = (u - u.floor() - 0.5, v - v.floor() - 0.5);
                    let r = (a * a + b * b).sqrt();
                    let ring =
                        smooth(0.40, 0.385, r) - smooth(0.27, 0.255, r) + smooth(0.13, 0.115, r);
                    let ink = paint.mix(if odd > 0.5 { c.accent } else { c.main }, 0.16);
                    return Matter::new(paint.mix(ink, ring) * 0.8, 0.85, 0.0, n);
                }
                Matter::new(paint, 0.8, 0.0, n)
            }
            What::Plastic => Matter::new(
                self.plastic(p, (p.x / PITCH.0).round() as i32),
                0.42,
                0.0,
                n,
            ),
            What::Glass(i, x, y) => {
                let slant = n.dot(-d).abs().max(0.3);
                let half = if self.style == LUGGABLE { 1.2 } else { 1.8 };
                let edge = smooth(1.03, 0.97, x.abs()) * smooth(1.04, 0.97, y.abs());
                let light = self.shows[i as usize % self.shows.len()].light(
                    x,
                    y,
                    wide / slant / half,
                    self.sheet + i,
                );
                let k = if self.style == DESK || self.style == LUGGABLE {
                    1.6
                } else {
                    1.25
                };
                Matter::new(V3::all(0.008), 0.05, 0.0, n).glowing(light * (edge * k * self.screens))
            }
            What::Dark => Matter::new(V3::all(0.022), 0.45, 0.0, n),
            What::Key(k) => {
                let pale = self.plastic(p, 3) * 0.95;
                let tint = if k == 50 || k < 100 {
                    pale
                } else {
                    pale * 0.42
                };
                let tint = if k == 103 || k == 117 {
                    c.extra * 0.5
                } else {
                    tint
                };
                // A letter on each, as a small dark mark.
                let mark = n.y > 0.8 && k < 50;
                let see = detail(wide, 0.05);
                let ink = if mark {
                    0.35 * see * smooth(0.1, 0.4, noise2(p.x * 16.0, p.z * 16.0, k))
                } else {
                    0.0
                };
                Matter::new(tint * (1.0 - ink), 0.5, 0.0, n)
            }
            What::Steel => Matter::new(V3::all(0.60), 0.32, 1.0, n),
            What::Lit(k) => {
                let tint = if k == 0 { c.main } else { v3(1.0, 0.10, 0.04) };
                Matter::new(V3::all(0.02), 0.3, 0.0, n).glowing(tint * (5.0 * self.screens))
            }
            What::Mug => {
                if self.style == LUGGABLE {
                    return Matter::new(V3::all(0.10), 0.06, 0.0, n);
                }
                let band = smooth(0.02, 0.0, (p.y - 0.62).abs() - 0.10);
                Matter::new(V3::all(0.62).mix(c.extra * 0.8, band), 0.18, 0.0, n)
            }
            What::Red => Matter::new(c.extra.mix(v3(0.75, 0.04, 0.03), 0.6), 0.14, 0.0, n),
            What::Disk(k) => {
                let label = n.y > 0.7 && k == 3 && p.z > self.at.z - 3.75;
                let tint = if label {
                    c.accent.mix(c.light, 0.6) * 0.8
                } else {
                    V3::all(0.02) + c.turn(k as usize) * 0.03
                };
                Matter::new(tint, 0.35, 0.0, n)
            }
            What::Cat => {
                let cat = self.cat.as_ref().expect("only where there is a cat");
                if let Some(k) = cat.eye(p) {
                    let green = v3(0.55, 0.62, 0.10);
                    return Matter::new(green * k + V3::all(0.004), 0.08, 0.0, n);
                }
                Matter::new(cat.fur(p, c.mist, detail(wide, 0.03)), 0.85, 0.0, n)
            }
            What::Front(i, x, y) => self.front(i, x, y, p, n, wide),
            What::Reel(k, off, a) => {
                let turn = a + hash(k, 5, self.sheet) * 6.0;
                let full = 0.75 + 0.5 * hash(k, 6, self.sheet);
                let window = cos(turn * 3.0) > 0.45 && off > 0.55 && off < 1.28;
                if off < 0.45 {
                    Matter::new(c.turn(k.rem_euclid(3) as usize) * 0.6, 0.3, 0.0, n)
                } else if window {
                    // The tape wound on it is seen through the holes.
                    let brown = if off < full {
                        v3(0.10, 0.05, 0.03)
                    } else {
                        V3::all(0.015)
                    };
                    Matter::new(brown, 0.25, 0.0, n)
                } else {
                    Matter::new(V3::all(0.70), 0.26, 1.0, n)
                }
            }
            What::Shelf if self.style == MAINFRAME => {
                // Panels of light in the ceiling.
                let (u, v) = (p.x / 11.0, p.z / 9.0);
                let on = (u - u.round()).abs() < 0.32 && (v - v.round()).abs() < 0.24;
                let glow = if on {
                    c.light * (1.5 * self.lamp)
                } else {
                    V3::ZERO
                };
                Matter::new(c.mist * 0.3, 0.8, 0.0, n).glowing(glow)
            }
            What::Shelf => {
                let grain = 0.8 + 0.3 * noise2(p.x * 0.7, p.z * 9.0 + p.y * 30.0, 8);
                Matter::new(v3(0.12, 0.075, 0.05) * grain, 0.5, 0.0, n)
            }
        }
    }

    fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    fn fill(&self, n: V3) -> V3 {
        let c = &self.cols;
        let base = match self.style {
            MAINFRAME => 0.42,
            LUGGABLE => 0.10,
            DESK => 0.13,
            _ => 0.16,
        };
        let up = 0.6 + 0.4 * n.y;
        let room = c.mist.mix(c.light, 0.25) * (base * up * (0.25 + 0.75 * self.lamp));
        if self.style == LUGGABLE {
            // The night comes in by the window.
            return room + c.extra.mix(c.mist, 0.5) * (0.16 * n.z.max(0.0));
        }
        room
    }

    fn sky(&self, ray: Ray) -> V3 {
        let c = &self.cols;
        if self.style != LUGGABLE {
            return c.deep * 0.3;
        }
        // Lights of a city far below, out of focus.
        let (x, y) = (ray.d.x / ray.d.z.max(0.1), ray.d.y / ray.d.z.max(0.1));
        let up = y + 0.02;
        let mut light =
            c.deep * 0.5 + c.mist * (0.10 + 0.22 * exp(-(up + 0.02) * (up + 0.02) * 46.0));
        for k in 0..4 {
            let fine = 9.0 + 5.0 * k as f32;
            let (u, v) = (x * fine + k as f32 * 3.7, y * fine * 1.15);
            let (i, j) = (u.floor(), v.floor());
            for b in -1i8..=1 {
                for a in -1i8..=1 {
                    let (i, j) = (i + f32::from(a), j + f32::from(b));
                    let own = |n| hash(i as i32, j as i32, self.sheet + 10 * k + n);
                    // Fewer the higher.
                    let high = j / fine / 1.15;
                    if own(0) > 0.62 * smooth(0.16, -0.10, high) {
                        continue;
                    }
                    let (du, dv) = (u - i - own(1), v - j - own(2));
                    let r = (du * du + dv * dv).sqrt();
                    let size = 0.26 + 0.20 * own(3);
                    let disc =
                        smooth(size, size * 0.86, r) * (0.55 + 0.45 * smooth(0.4, 1.0, r / size));
                    let tint = c.turn((own(4) * 4.0) as usize).mix(c.light, 0.25);
                    light += tint * (0.24 * disc * (0.4 + own(5)));
                }
            }
        }
        light
    }

    fn walk(&self) -> Walk {
        let (from, to) = match self.style {
            DESK | LUGGABLE => (7.0, 42.0),
            MAINFRAME => (12.0, 90.0),
            _ => (14.0, 45.0),
        };
        Walk {
            from,
            to,
            steps: 130,
            pace: 0.92,
            near: 0.0,
        }
    }

    fn corner(&self) -> f32 {
        if self.style == MAINFRAME { 2.0 } else { 0.8 }
    }
}

impl Stage for Room {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                DESK => 1.25,
                LUGGABLE => 1.5,
                MAINFRAME => 1.05,
                _ => 1.35,
            },
            bloom: 0.13,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let (t, light) = seen(self, ray, self.eye.tan * px * 0.5, true);
        let blur = match self.style {
            DESK | LUGGABLE => 0.010 * smooth(1.6, 9.0, (t - self.focus).abs()),
            MAINFRAME => 0.005 * smooth(6.0, 40.0, (t - self.focus).abs()),
            _ => 0.004 * smooth(2.0, 14.0, (t - self.focus).abs()),
        };
        Shot {
            light,
            blur: blur * self.blur,
        }
    }
}
