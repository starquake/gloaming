//! Outpost: people and their machines on a world without air.

use super::light::{Eye, Ray, Walk, ball, bar, block, drum, egg, ring, stars};
use super::marks::cell;
use super::maths::{
    Grid, V3, atan2, cos, exp, fbm, fbm2, hash, noise2, sin, sin_cos, smin, smooth, v3,
};
use super::solid::{Around, Lamp, Matter, Solid, detail, seen};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style, Switch};
use std::f32::consts::{PI, TAU};

pub(super) static SET: Set = Set {
    id: "outpost",
    title: "Outpost",
    about: "A base, a lander, a rover or a field of dishes on an airless world",
    style_hint: "What has been built there",
    styles: &[
        Style {
            name: "base",
            about: "domes with their lights on",
        },
        Style {
            name: "lander",
            about: "a craft that has just come down",
        },
        Style {
            name: "rover",
            about: "a rover and the tracks it left",
        },
        Style {
            name: "listening",
            about: "dishes, all turned to the same place",
        },
    ],
    palettes: &[
        Palette {
            name: "regolith",
            colours: [
                "#020204", "#2c3c58", "#fff6e8", "#a8a49c", "#ffb04a", "#4a90e0",
            ],
        },
        Palette {
            name: "rustworld",
            colours: [
                "#0a0403", "#a0583a", "#ffe6c8", "#b0582e", "#5ad0e0", "#e0b080",
            ],
        },
        Palette {
            name: "farside",
            colours: [
                "#010208", "#1c2a58", "#dce8ff", "#7f88a4", "#ff6a3a", "#9a7af0",
            ],
        },
        Palette {
            name: "sulphur",
            colours: [
                "#070602", "#6a5a20", "#fff4c0", "#c8b04a", "#ff5a3a", "#d8884a",
            ],
        },
        Palette {
            name: "icemoon",
            colours: [
                "#02070b", "#2a5a70", "#f2fbff", "#a4c4d0", "#ffc24a", "#d8a070",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "craters",
            title: "Craters",
            hint: "How rough the ground is",
            min: 0.2,
            max: 1.8,
        },
        Slider {
            key: "lamps",
            title: "Lamps",
            hint: "How bright the lights of the outpost are",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "world",
            title: "World",
            hint: "How large the world in the sky is",
            min: 0.0,
            max: 1.8,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "How much dust hangs over the horizon",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: Some(Switch {
        key: "astronaut",
        off: "no-astronaut",
        title: "Astronaut",
        hint: "Someone out for a walk",
    }),
    build,
};

const BASE: usize = 0;
const LANDER: usize = 1;
const ROVER: usize = 2;

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// A dome of glass, this wide.
    Dome(f32),
    /// A long round hut.
    Hut(f32),
    Mast,
    Lander,
    Rover,
    /// A dish turned to a direction.
    Dish(V3),
    /// Panels turned to the sun.
    Panels,
    Rock(f32, i32),
    Walker,
}

#[derive(Clone, Copy, Debug)]
struct Thing {
    kind: Kind,
    at: V3,
    way: (f32, f32),
}

/// What a surface is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Ground,
    Rock,
    Glass,
    Frame,
    White,
    Dark,
    Foil,
    Steel,
    Window,
    Solar,
    Red,
    Visor,
}

struct World {
    eye: Eye,
    style: usize,
    cols: Colours,
    land: Grid<1>,
    things: Vec<Thing>,
    around: Around,
    lamps: Vec<Lamp>,
    sun: V3,
    /// The world in the sky: where, how large as an angle.
    planet: V3,
    planet_size: f32,
    rings: bool,
    power: f32,
    haze: f32,
    craters: f32,
    /// Where the rover came from.
    track: Option<(V3, f32)>,
    sheet: i32,
}

/// The height of the ground, `rough` as the slider says.
fn land(x: f32, z: f32, sheet: i32, rough: f32) -> f32 {
    let far = smooth(18.0, 70.0, z);
    let mut h = 0.55 * fbm2(x * 0.05, z * 0.05, sheet, 4)
        + far * 9.0 * fbm2(x * 0.018, z * 0.018, sheet + 9, 5).max(-0.1);
    // Bowls with raised rims, large and small.
    for (k, (fine, deep)) in [(0.055f32, 1.5f32), (0.16, 0.50), (0.47, 0.17)]
        .into_iter()
        .enumerate()
    {
        let at = cell(x * fine, z * fine, sheet + 20 + 5 * k as i32, 0.8);
        if at.own > 0.35 + 0.35 * rough {
            continue;
        }
        let r = 0.18 + 0.26 * (at.own * 7.0 - (at.own * 7.0).floor());
        let q = at.far / r;
        let bowl = if q < 1.0 { q * q - 1.0 } else { 0.0 };
        let rim = 0.38 * exp(-(q - 1.0) * (q - 1.0) * if q < 1.0 { 30.0 } else { 7.0 });
        h += (bowl * smooth(1.0, 0.5, q).max(0.6) + rim) * deep * r * 2.4 * rough;
    }
    h
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [craters, lamps, world, haze] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet() % 90_000;
    let tan = 0.30;
    let high = match b.style {
        BASE => 2.9,
        ROVER => 1.7,
        _ => 2.1,
    };
    let eye = Eye::new(v3(0.0, high, -16.0), v3(0.0, high + 1.55, 0.0), tan).panorama();
    let mut things = Vec::new();
    let mut track = None;
    let mut flats: Vec<(f32, f32, f32)> = Vec::new();
    // A place on the ground, by the angle and the distance from the eye.
    let place = |x: f32, dist: f32| {
        let (s, k) = sin_cos(x * tan);
        (s * dist, k * dist - 16.0)
    };
    let main = b.spot(side);
    let mut put = |things: &mut Vec<Thing>, kind: Kind, (x, z): (f32, f32), r: f32, a: f32| {
        if r > 0.0 {
            flats.push((x, z, r));
        }
        things.push(Thing {
            kind,
            at: v3(x, 0.0, z),
            way: sin_cos(a),
        });
    };
    match b.style {
        BASE => {
            let size = 3.0f32.min(1.5 * b.wide);
            put(
                &mut things,
                Kind::Dome(size),
                place(main, 23.0),
                size + 1.6,
                0.0,
            );
            let count = (1.6 + 1.6 * b.wide) as i32;
            for i in 0..count {
                let s = if i % 2 == 0 { -side } else { side };
                let x = main + s * (0.34 + 0.42 * (i / 2) as f32 + b.uniform(0.0, 0.12));
                let dist = b.uniform(20.5, 27.0);
                let a = b.uniform(-0.5, 0.5) + PI * 0.5;
                if b.rng.random() < 0.42 {
                    let r = b.uniform(0.9, 1.7);
                    put(&mut things, Kind::Dome(r), place(x, dist), r + 0.9, 0.0);
                } else {
                    let long = b.uniform(1.3, 2.0);
                    put(&mut things, Kind::Hut(long), place(x, dist), long + 1.0, a);
                }
            }
            let x = main - side * b.uniform(0.18, 0.26);
            put(&mut things, Kind::Mast, place(x, 26.5), 0.8, 0.0);
            for i in 0..3 {
                let x = main + side * (0.36 + 0.13 * i as f32);
                put(
                    &mut things,
                    Kind::Panels,
                    place(x, 17.6 + 0.4 * i as f32),
                    0.8,
                    0.0,
                );
            }
        }
        LANDER => {
            put(
                &mut things,
                Kind::Lander,
                place(main, 15.5),
                3.6,
                b.uniform(0.0, TAU),
            );
            let x = main - side * b.uniform(0.62, 0.80);
            put(&mut things, Kind::Panels, place(x, 13.0), 0.8, 0.0);
            if b.wide > 2.5 {
                put(
                    &mut things,
                    Kind::Dish(v3(0.2, 0.8, 0.5).unit()),
                    place(-main, 34.0),
                    1.5,
                    0.0,
                );
            }
        }
        ROVER => {
            let a = side * b.uniform(0.7, 1.15) + PI;
            let at = place(main * 0.9, 10.6);
            put(&mut things, Kind::Rover, at, 1.6, a);
            track = Some((v3(at.0, 0.0, at.1), a));
            let x = -main * b.uniform(0.7, 1.1);
            put(&mut things, Kind::Lander, place(x, 62.0), 5.0, 1.0);
        }
        _ => {
            let aim = v3(
                side * b.uniform(0.25, 0.6),
                b.uniform(0.65, 0.95),
                b.uniform(-0.55, -0.1),
            );
            let count = (3.0 + 2.6 * b.wide.min(7.0)) as i32;
            for i in 0..count {
                let x = main + side * 0.62 * b.wide.min(1.8) * (i as f32 / 3.0 - 0.18);
                let x = if x.abs() > b.wide {
                    x - 2.0 * x.signum() * b.wide * 0.98
                } else {
                    x
                };
                let dist = 17.0 + 7.5 * i as f32;
                put(
                    &mut things,
                    Kind::Dish(aim.unit()),
                    place(x, dist),
                    2.0,
                    0.0,
                );
            }
            put(
                &mut things,
                Kind::Hut(1.4),
                place(main - side * 0.42, 21.0),
                2.0,
                PI * 0.5,
            );
        }
    }
    // Rocks lying about; none where something was built.
    let rocks = (26.0 + 18.0 * b.wide) as i32;
    for _ in 0..rocks {
        let near = b.uniform(0.0, 1.0);
        let (x, z) = place(b.uniform(-b.wide, b.wide) * 1.05, 6.5 + 26.0 * near * near);
        let size = b.uniform(0.06, 0.24) * (1.0 + near);
        let kind = Kind::Rock(size, b.sheet() % 9000);
        let free = flats
            .iter()
            .all(|f| ((f.0 - x) * (f.0 - x) + (f.1 - z) * (f.1 - z)).sqrt() > f.2 * 0.8 + size);
        if free {
            things.push(Thing {
                kind,
                at: v3(x, 0.0, z),
                way: (0.0, 1.0),
            });
        }
    }
    let (x, z) = place(
        main - side * b.uniform(0.30, 0.42) * b.wide.min(1.8),
        match b.style {
            BASE => 14.5,
            LANDER => 11.5,
            _ => 13.5,
        },
    );
    let turn = b.uniform(-0.8, 0.8);
    if b.switch {
        things.push(Thing {
            kind: Kind::Walker,
            at: v3(x, 0.0, z),
            way: sin_cos(turn),
        });
    }
    let level: Vec<(f32, f32, f32, f32)> = flats
        .iter()
        .map(|&(x, z, r)| (x, z, r, land(x, z, sheet, craters * 0.3)))
        .collect();
    let ground = move |x: f32, z: f32| {
        let mut h = land(x, z, sheet, craters);
        for &(u, v, r, flat) in &level {
            let far = ((x - u) * (x - u) + (z - v) * (z - v)).sqrt() / r;
            h += (flat - h) * smooth(1.35, 0.75, far);
        }
        h
    };
    let grid = Grid::new((0.0, 34.0), 0.125, 1000, |x, z| [ground(x, z)]);
    for t in &mut things {
        t.at.y = grid.get(t.at.x, t.at.z)[0];
    }
    let places: Vec<_> = things
        .iter()
        .map(|t| (t.at.x, t.at.z, t.kind.reach()))
        .collect();
    let mut list = Vec::new();
    // Low from one side: long shadows.
    let sun = v3(-side * 0.86, b.uniform(0.20, 0.34), b.uniform(-0.45, 0.20)).unit();
    list.push(Lamp {
        at: sun * 400.0,
        light: c.light * (3.4 * 160_000.0),
        size: 2.2,
        shades: true,
    });
    for t in things.iter().filter(|t| !matches!(t.kind, Kind::Rock(..))) {
        let (up, k) = match t.kind {
            Kind::Dome(r) => (0.5 * r, 2.2 * r),
            Kind::Hut(_) => (0.8, 0.9),
            Kind::Lander => (0.9, 2.2),
            Kind::Rover => (1.3, 0.5),
            _ => continue,
        };
        if list.len() < 6 {
            let toward = v3(-t.at.x, 0.0, -16.0 - t.at.z).unit() * t.kind.reach();
            list.push(Lamp {
                at: t.at + v3(0.0, up, 0.0) + toward,
                light: c.accent.mix(c.light, 0.3) * (k * lamps),
                size: 0.5,
                shades: false,
            });
        }
    }
    let up = 0.52 + 0.10 * b.uniform(0.0, 1.0);
    let over = if b.wide > 2.5 {
        -main * 0.8
    } else {
        -main * 1.7
    };
    Box::new(World {
        planet: eye.ray(over, up).d,
        planet_size: 0.095 * world,
        rings: b.rng.random() < 0.4,
        eye,
        style: b.style,
        cols: c,
        land: grid,
        around: Around::new(&places, 9.0, 1.0, 1.0),
        things,
        lamps: list,
        sun,
        power: lamps,
        haze,
        craters,
        track,
        sheet,
    })
}

impl Kind {
    /// How far it reaches from its middle.
    fn reach(self) -> f32 {
        match self {
            Kind::Dome(r) => r + 0.5,
            Kind::Hut(long) => long + 0.9,
            Kind::Mast => 0.6,
            Kind::Lander => 2.5,
            Kind::Rover => 1.35,
            Kind::Dish(_) => 2.2,
            Kind::Panels => 0.95,
            Kind::Rock(size, _) => size * 1.5,
            Kind::Walker => 0.5,
        }
    }

    /// A ball around it: the height of its middle, and its radius.
    fn ball(self) -> (f32, f32) {
        match self {
            Kind::Dome(r) => (0.2, r * 1.06 + 0.65),
            Kind::Hut(long) => (0.7, (long * long + 0.8 * 0.8).sqrt() + 0.15),
            Kind::Mast => (3.1, 3.15),
            Kind::Lander => (2.1, 2.85),
            Kind::Rover => (0.9, 1.75),
            Kind::Dish(_) => (2.2, 2.75),
            Kind::Panels => (0.5, 1.05),
            Kind::Rock(size, _) => (0.0, size * 1.75),
            Kind::Walker => (0.9, 1.0),
        }
    }

    /// The distance to it from `q`, in its own space.
    fn field(self, q: V3) -> (f32, What) {
        let mut best = (9e9f32, What::Dark);
        let mut add = |d: f32, what: What| {
            if d < best.0 {
                best = (d, what);
            }
        };
        match self {
            Kind::Dome(r) => {
                let k = 1.0 / r;
                let p = q * k;
                let shell = ball(p, 1.0);
                // Ribs: meridians and circles.
                let turn = atan2(p.z, p.x) * 14.0 / TAU;
                let flat = (p.x * p.x + p.z * p.z).sqrt();
                let meridian = (turn - turn.round()).abs() * TAU / 14.0 * flat;
                let level = atan2(p.y, flat) / 0.314;
                let circle = (level - level.round()).abs() * 0.314;
                let rib = meridian.min(circle) - 0.016;
                add((shell - 0.012).max(rib) * r * 0.8, What::Frame);
                add(shell * r, What::Glass);
                add(drum(q, r * 1.06, 0.20, 0.03), What::White);
                // Its door, towards the eye.
                let lock = drum(v3(q.y - 0.42, q.z + r, q.x), 0.52, 0.55, 0.05);
                add(lock, What::White);
                let port = drum(v3(q.y - 0.50, q.z + r + 0.55, q.x), 0.20, 0.03, 0.01);
                add(port, What::Window);
            }
            Kind::Hut(long) => {
                let p = v3(q.y - 0.72, q.z, q.x);
                let ribs = 0.025 * smooth(0.2, 0.8, cos(q.z * 9.0));
                add(drum(p, 0.74, long, 0.25) - ribs, What::White);
                for i in [-1.0f32, 0.0, 1.0] {
                    let w = v3((q.x.abs() - 0.66).abs(), q.y - 0.95, q.z - i * long * 0.55);
                    add(block(w, v3(0.05, 0.13, 0.17), 0.05), What::Window);
                }
                add(
                    block(
                        v3(q.x.abs() - 0.45, q.y - 0.1, q.z.abs() - long * 0.6),
                        v3(0.08, 0.25, 0.10),
                        0.01,
                    ),
                    What::Dark,
                );
            }
            Kind::Mast => {
                add(bar(q, V3::ZERO, v3(0.0, 6.0, 0.0), 0.06, 0.03), What::Steel);
                for (y, r) in [(3.4f32, 0.35f32), (4.6, 0.25)] {
                    add(ring(q - v3(0.0, y, 0.0), r, 0.02), What::Steel);
                    add(
                        bar(q, v3(-r, y, 0.0), v3(r, y, 0.0), 0.015, 0.015),
                        What::Steel,
                    );
                }
                add(ball(q - v3(0.0, 6.05, 0.0), 0.09), What::Red);
            }
            Kind::Lander => {
                // Eight sides wrapped in foil, on four legs.
                let turn = atan2(q.z, q.x) * 8.0 / TAU;
                let edge = cos((turn - turn.round()) * TAU / 8.0);
                let r = (q.x * q.x + q.z * q.z).sqrt() * edge;
                let crease = 0.012 * noise2(turn * 5.0, q.y * 9.0, 3);
                let body = (r - 1.30).max((q.y - 1.55).abs() - 0.52) - crease;
                add(body, What::Foil);
                add(
                    drum(
                        q - v3(0.0, 0.78, 0.0),
                        0.28 + 0.35 * (0.95 - q.y),
                        0.24,
                        0.01,
                    ) * 0.8,
                    What::Dark,
                );
                let top = q - v3(0.0, 2.75, 0.0);
                let cabin = egg(top, v3(0.98, 0.82, 0.90)).max(top.y - 0.55);
                add(
                    smin(cabin, drum(top + v3(0.0, 0.42, 0.0), 0.92, 0.26, 0.08), 0.1),
                    What::White,
                );
                for s in [-0.36f32, 0.36] {
                    let w = v3(top.x - s, top.y - 0.14, top.z + 0.74);
                    add(block(w, v3(0.17, 0.15, 0.10), 0.03), What::Window);
                }
                add(
                    drum(top - v3(0.0, 0.62, 0.0), 0.32, 0.12, 0.02),
                    What::Steel,
                );
                add(
                    bar(top, v3(0.5, 0.4, 0.0), v3(0.75, 1.5, 0.1), 0.018, 0.010),
                    What::Steel,
                );
                add(
                    egg(top - v3(-0.62, 0.72, 0.1), v3(0.24, 0.10, 0.24)),
                    What::White,
                );
                let m = v3(q.x.abs(), q.y, q.z.abs());
                let foot = v3(1.62, 0.06, 1.62);
                add(bar(m, v3(0.86, 1.75, 0.86), foot, 0.055, 0.04), What::Foil);
                add(
                    bar(m, v3(1.15, 1.08, 0.45), v3(1.45, 0.52, 1.45), 0.03, 0.03),
                    What::Steel,
                );
                add(
                    bar(m, v3(0.45, 1.08, 1.15), v3(1.45, 0.52, 1.45), 0.03, 0.03),
                    What::Steel,
                );
                add(egg(m - foot, v3(0.34, 0.07, 0.34)), What::Foil);
                // The ladder on one of them.
                let rung = q.y - (q.y / 0.24).round() * 0.24;
                let l = v3(q.x, rung, q.z + 1.34);
                if q.y > 0.3 && q.y < 1.9 {
                    add(
                        bar(l, v3(-0.18, 0.0, 0.0), v3(0.18, 0.0, 0.0), 0.016, 0.016),
                        What::Steel,
                    );
                }
                add(
                    bar(
                        v3(q.x.abs(), q.y, q.z),
                        v3(0.18, 0.25, -1.34),
                        v3(0.18, 2.1, -1.34),
                        0.018,
                        0.018,
                    ),
                    What::Steel,
                );
            }
            Kind::Rover => {
                let m = v3(q.x.abs(), q.y, q.z);
                for z in [-0.82f32, 0.0, 0.82] {
                    let w = v3(q.y - 0.27, m.x - 0.74, q.z - z);
                    let tread = 0.010 * cos(atan2(w.z, w.x) * 22.0);
                    add(drum(w, 0.27 + tread, 0.13, 0.03), What::Dark);
                    add(drum(w - v3(0.0, 0.10, 0.0), 0.13, 0.05, 0.01), What::Steel);
                }
                add(
                    bar(m, v3(0.60, 0.30, 0.82), v3(0.52, 0.66, 0.35), 0.030, 0.030),
                    What::Steel,
                );
                add(
                    bar(
                        m,
                        v3(0.60, 0.30, -0.82),
                        v3(0.52, 0.66, -0.35),
                        0.030,
                        0.030,
                    ),
                    What::Steel,
                );
                add(
                    block(q - v3(0.0, 0.76, 0.0), v3(0.48, 0.15, 0.74), 0.03),
                    What::White,
                );
                add(
                    block(q - v3(0.0, 0.93, -0.18), v3(0.68, 0.015, 0.62), 0.005),
                    What::Solar,
                );
                add(
                    block(q - v3(0.0, 0.62, 0.72), v3(0.30, 0.10, 0.10), 0.02),
                    What::Foil,
                );
                add(
                    bar(q, v3(0.26, 0.9, 0.58), v3(0.26, 1.62, 0.58), 0.035, 0.028),
                    What::White,
                );
                add(
                    block(q - v3(0.26, 1.72, 0.60), v3(0.19, 0.09, 0.09), 0.025),
                    What::White,
                );
                for x in [0.16f32, 0.36] {
                    add(
                        drum(v3(q.x - x, q.z - 0.69, q.y - 1.72), 0.052, 0.035, 0.008),
                        What::Window,
                    );
                }
                // A dish on its back, and an arm in front.
                let d = q - v3(-0.30, 1.30, -0.45);
                let bowl = (ball(d - v3(0.0, 0.42, 0.0), 0.44).abs() - 0.012).max(d.y - 0.16);
                add(bowl, What::White);
                add(
                    bar(
                        q,
                        v3(-0.30, 0.9, -0.45),
                        v3(-0.30, 1.32, -0.45),
                        0.022,
                        0.022,
                    ),
                    What::Steel,
                );
                add(
                    bar(
                        q,
                        v3(-0.22, 0.74, 0.74),
                        v3(-0.30, 0.98, 1.12),
                        0.028,
                        0.028,
                    ),
                    What::Steel,
                );
                add(
                    bar(
                        q,
                        v3(-0.30, 0.98, 1.12),
                        v3(-0.26, 0.44, 1.30),
                        0.026,
                        0.026,
                    ),
                    What::Steel,
                );
                add(
                    drum(q - v3(-0.26, 0.40, 1.30), 0.07, 0.07, 0.01),
                    What::Foil,
                );
            }
            Kind::Dish(aim) => {
                let hub = v3(0.0, 2.35, 0.0);
                let d = q - hub;
                let along = d.dot(aim);
                let off = (d.dot(d) - along * along).max(0.0).sqrt();
                // A bowl: part of a sphere of twice its radius.
                let deep = ((off * off + (along - 4.0) * (along - 4.0)).sqrt() - 3.6).abs() - 0.03;
                add(deep.max(off - 1.95).max(along - 2.0), What::White);
                add((deep - 0.05).max(off - 0.4).max(along - 2.0), What::Steel);
                add((d - aim * 2.0).len() - 0.13, What::Steel);
                let side = V3::UP.cross(aim).unit();
                let up = aim.cross(side);
                for k in 0..3 {
                    let (s, c) = sin_cos(k as f32 * TAU / 3.0);
                    let rim = aim * 0.90 + (side * s + up * c) * 1.72;
                    add(bar(d, rim, aim * 2.0, 0.022, 0.022), What::Steel);
                }
                add(bar(q, V3::ZERO, hub, 0.30, 0.20), What::White);
                add(drum(q, 0.95, 0.22, 0.03), What::Dark);
            }
            Kind::Panels => {
                let p = q - v3(0.0, 0.62, 0.0);
                let tilt = v3(p.x, p.y * 0.72 - p.z * 0.69, p.y * 0.69 + p.z * 0.72);
                add(block(tilt, v3(0.80, 0.022, 0.46), 0.008), What::Solar);
                add(
                    bar(q, V3::ZERO, v3(0.0, 0.60, 0.0), 0.035, 0.03),
                    What::Steel,
                );
            }
            Kind::Rock(size, sheet) => {
                let p = q * (1.0 / size);
                let own = |k| 0.75 + 0.5 * hash(sheet, k, 1);
                let lump = egg(p - v3(0.0, 0.1, 0.0), v3(own(1), 0.62 * own(2), own(3)));
                let rough = 0.16 * super::maths::noise(p * 2.1 + V3::all(sheet as f32 * 0.31));
                add((lump + rough) * size * 0.8, What::Rock);
            }
            Kind::Walker => {
                // In mid stride.
                let m = v3(q.x.abs(), q.y, q.z);
                let step = q.z * q.x.signum();
                let leg = bar(
                    v3(m.x, q.y, step),
                    v3(0.11, 0.80, 0.0),
                    v3(0.13, 0.10, 0.17),
                    0.105,
                    0.085,
                );
                let foot = block(
                    v3(m.x - 0.13, q.y - 0.06, step - 0.22),
                    v3(0.075, 0.06, 0.15),
                    0.04,
                );
                let body = egg(q - v3(0.0, 1.08, 0.0), v3(0.24, 0.34, 0.19));
                let arm = bar(
                    v3(m.x, q.y, -step),
                    v3(0.27, 1.28, 0.0),
                    v3(0.36, 0.86, 0.16),
                    0.085,
                    0.07,
                );
                let suit = smin(smin(leg, body, 0.08), arm, 0.05).min(foot);
                add(suit, What::White);
                add(
                    block(q - v3(0.0, 1.16, -0.27), v3(0.21, 0.30, 0.12), 0.05),
                    What::White,
                );
                add(ball(q - v3(0.0, 1.62, 0.02), 0.19), What::White);
                add(
                    egg(q - v3(0.0, 1.63, 0.09), v3(0.15, 0.13, 0.135)),
                    What::Visor,
                );
            }
        }
        best
    }
}

impl World {
    fn which(&self, p: V3) -> (f32, What, usize) {
        let mut best = (9e9f32, What::Ground, 0);
        if p.y < 12.0 {
            let h = self.land.get(p.x, p.z)[0];
            // Slopes are gentle near by, steeper far off.
            best.0 = (p.y - h) * if p.z > 20.0 { 0.62 } else { 0.72 };
        } else {
            best.0 = p.y - 11.0;
        }
        let (near, rest) = self.around.near(p);
        for &i in near {
            let i = usize::from(i);
            let t = &self.things[i];
            let q = p - t.at;
            // Within a ball; that is enough from outside it.
            let (high, reach) = t.kind.ball();
            let away = (q - v3(0.0, high, 0.0)).len() - reach;
            if away > 0.25 {
                best.0 = best.0.min(away);
                continue;
            }
            let (d, what) = t.kind.field(t.own(q));
            if d < best.0 {
                best = (d, what, i);
            }
        }
        best.0 = best.0.min(rest);
        best
    }

    /// How deep in one of the rover's tracks a place is, and the mark of
    /// the treads there.
    fn track(&self, p: V3) -> (f32, f32) {
        let Some((at, a)) = self.track else {
            return (0.0, 0.0);
        };
        let (s, c) = sin_cos(a);
        let (x, z) = (p.x - at.x, p.z - at.z);
        let (across, along) = (x * c - z * s, -(x * s + z * c));
        if along < -0.6 {
            return (0.0, 0.0);
        }
        // It came round in a long bend.
        let bend = across - 0.030 * along * along + 0.0006 * along * along * along;
        let slope = 0.060 * along - 0.0018 * along * along;
        let off = bend / (1.0 + slope * slope).sqrt();
        let w = (off.abs() - 0.74).abs();
        let deep = smooth(0.16, 0.12, w) * smooth(46.0, 20.0, along);
        (deep, cos(along * 34.0) * smooth(0.15, 0.10, w))
    }

    fn planet(&self, d: V3) -> Option<V3> {
        let c = &self.cols;
        if self.planet_size < 0.002 {
            return None;
        }
        // On a plane across the view, the planet a ball of radius 1.
        let side = V3::UP.cross(self.planet).unit();
        let up = self.planet.cross(side);
        let k = 1.0 / (self.planet_size * d.dot(self.planet).max(0.05));
        let (x, y) = (d.dot(side) * k, d.dot(up) * k);
        let r2 = x * x + y * y;
        let sun = v3(self.sun.dot(side), self.sun.dot(up), -0.35).unit();
        let mut out = None;
        if r2 < 1.0 {
            let n = v3(x, y, -(1.0 - r2).sqrt());
            let day = smooth(-0.10, 0.35, n.dot(sun));
            let q = v3(n.x * 0.94 + n.y * 0.34, n.y * 0.94 - n.x * 0.34, n.z);
            let bands = self.rings;
            let tint = if bands {
                let w = q.y * 7.0
                    + 0.6
                        * fbm(
                            v3(q.x * 2.0, q.y * 7.0, q.z * 2.0) + V3::all(self.drift()),
                            3,
                        );
                c.extra
                    .mix(c.light, 0.35 + 0.35 * sin(w))
                    .mix(c.main, 0.3 + 0.3 * sin(w * 2.3))
            } else {
                let q = q * 1.9 + V3::all(self.drift());
                let land = fbm(q, 5);
                let sea = c.extra * 0.42;
                let ground = c.main.mix(c.extra, 0.25) * 0.55;
                let cloud = smooth(0.02, 0.42, fbm(q * 1.4 + v3(0.0, 9.0, fbm(q, 2)), 5));
                sea.mix(ground, smooth(0.04, 0.10, land))
                    .mix(c.light * 0.95, cloud * 0.9)
            };
            let rim = 1.0 - (1.0 - r2).sqrt();
            let air = c.extra.mix(c.light, 0.35) * (0.8 * rim * rim * rim);
            out = Some((tint * 1.15 + air) * (day * 0.95) + c.deep * 0.25);
        } else {
            let far = r2.sqrt() - 1.0;
            let toward = (x * sun.x + y * sun.y) / r2.sqrt();
            let glow = c.extra * (0.34 * exp(-far * 22.0) * smooth(-0.4, 0.8, toward));
            if glow.max() > 0.002 {
                out = Some(glow);
            }
        }
        if self.rings {
            // Rings, tilted; in front below, behind above.
            let (u, v) = (x * 0.94 + y * 0.34, (y * 0.94 - x * 0.34) * 4.2);
            let r = (u * u + v * v).sqrt();
            if (1.35..2.25).contains(&r) && (v < 0.0 || r2 > 1.0) {
                let gaps = 0.55 + 0.45 * noise2(r * 26.0, 0.5, self.sheet);
                let edge = smooth(1.35, 1.42, r) * smooth(2.25, 2.12, r);
                let gap = 1.0 - 0.85 * smooth(0.035, 0.015, (r - 1.92).abs());
                let on = gaps * edge * gap;
                let ring = c.light.mix(c.main, 0.4) * 0.55;
                out = Some(out.unwrap_or(c.deep * 0.3).mix(ring, 0.85 * on));
            }
        }
        out
    }

    fn drift(&self) -> f32 {
        (self.sheet % 61) as f32 * 0.7
    }
}

impl Thing {
    /// `q` from its middle, as it stands.
    fn own(&self, q: V3) -> V3 {
        let (s, c) = self.way;
        v3(q.x * c - q.z * s, q.y, q.x * s + q.z * c)
    }
}

impl Solid for World {
    fn field(&self, p: V3) -> f32 {
        self.which(p).0
    }

    fn matter(&self, p: V3, n: V3, d: V3, wide: f32) -> Matter {
        let c = &self.cols;
        let (_, what, i) = self.which(p);
        let white = c.light.mix(V3::all(0.75), 0.6) * 0.72;
        match what {
            What::Ground | What::Rock => {
                // Grains and pebbles, as far as they can be seen.
                let mut n = n;
                let mut tone = 0.86 + 0.22 * fbm2(p.x * 0.35, p.z * 0.35, self.sheet + 40, 4);
                for (fine, k) in [(3.0f32, 0.10f32), (9.0, 0.13), (27.0, 0.15)] {
                    let see = detail(wide, 0.6 / fine) * k * (0.4 + 0.6 * self.craters);
                    if see > 0.004 {
                        let (a, b) = (p.x * fine, p.z * fine + p.y * fine);
                        let sheet = self.sheet + (fine * 10.0) as i32;
                        n += v3(noise2(a, b, sheet), 0.0, noise2(a, b, sheet + 1)) * (see * 2.2);
                    }
                }
                let (deep, tread) = self.track(p);
                if what == What::Ground && deep > 0.0 {
                    tone *= 1.0 - 0.28 * deep;
                    let see = detail(wide, 0.09);
                    n += v3(0.0, 0.0, 1.0) * (0.30 * tread * see);
                }
                let tint = c.main * (0.36 * tone);
                Matter::new(tint, 0.95, 0.0, n.unit())
            }
            What::Glass => {
                // The light inside, gardens or bunks behind the panes.
                let t = &self.things[i];
                let q = p - t.at + d * 0.5;
                let green = smooth(0.0, 0.3, fbm2(q.x * 2.3, q.y * 3.0 + q.z, self.sheet, 3));
                let inside =
                    c.accent.mix(c.light, 0.35) * (0.45 + 0.75 * smooth(2.0, 0.0, p.y - t.at.y));
                let glow = inside.mix(c.accent * 0.18, 0.55 * green);
                Matter::new(c.deep * 0.4 + V3::all(0.01), 0.06, 0.0, n)
                    .glowing(glow * (0.85 * self.power))
            }
            What::Frame => Matter::new(white * 0.8, 0.45, 0.0, n),
            What::White => {
                let seam = 0.94 + 0.06 * smooth(-0.2, 0.2, cos(p.y * 14.0));
                Matter::new(white * seam, 0.50, 0.0, n)
            }
            What::Dark => Matter::new(V3::all(0.035), 0.55, 0.0, n),
            What::Foil => {
                let k = detail(wide, 0.05);
                let crinkle = v3(
                    noise2(p.x * 13.0 + p.z * 7.0, p.y * 13.0, 5),
                    noise2(p.y * 15.0, p.x * 12.0 - p.z * 8.0, 6),
                    noise2(p.z * 14.0, p.y * 11.0 + p.x * 5.0, 7),
                );
                let gold = v3(0.95, 0.62, 0.24).mix(c.accent, 0.25);
                Matter::new(gold, 0.26, 1.0, (n + crinkle * (0.45 * k)).unit())
            }
            What::Steel => Matter::new(V3::all(0.62), 0.35, 1.0, n),
            What::Window => Matter::new(V3::all(0.02), 0.05, 0.0, n)
                .glowing(c.accent.mix(c.light, 0.3) * (2.0 * self.power)),
            What::Solar => {
                let t = &self.things[i];
                let q = t.own(p - t.at);
                let line = |v: f32| smooth(0.10, 0.04, (v - v.round()).abs());
                let grid = line(q.x * 7.0).max(line(q.z * 7.0)) * detail(wide, 0.03);
                let cell = c.extra * 0.07 + v3(0.004, 0.006, 0.02);
                Matter::new(cell.mix(V3::all(0.45), 0.6 * grid), 0.12, 0.0, n)
            }
            What::Red => Matter::new(V3::all(0.02), 0.3, 0.0, n)
                .glowing(v3(1.0, 0.05, 0.02) * (7.0 * self.power)),
            What::Visor => Matter::new(v3(0.95, 0.70, 0.35), 0.05, 1.0, n),
        }
    }

    fn lamps(&self) -> &[Lamp] {
        &self.lamps
    }

    fn fill(&self, n: V3) -> V3 {
        let c = &self.cols;
        // Light the ground throws back, and a little of the planet.
        let below = c.main * (0.16 * (0.5 - 0.5 * n.y));
        let planet = c.extra * (0.05 * n.dot(self.planet).max(0.0) * self.planet_size * 10.0);
        let sun = smooth(0.985, 0.998, n.dot(self.sun));
        below + planet + c.mist * (0.012 + 0.03 * self.haze) + c.light * (6.0 * sun)
    }

    fn sky(&self, ray: Ray) -> V3 {
        let c = &self.cols;
        let d = ray.d;
        let px = self.eye.tan * 0.0009;
        let dust = exp(-d.y.max(0.0) * 9.0) * 0.40 + exp(-d.y.max(0.0) * 2.2) * 0.13;
        let toward = 0.5 + 0.5 * d.dot(self.sun);
        let air = c.mist * (dust * self.haze * (0.30 + 0.9 * toward * toward));
        if let Some(planet) = self.planet(d) {
            return planet + air;
        }
        let band = fbm2(
            d.x * 3.0 + d.y * 2.0,
            d.y * 5.0 - d.x * 2.0,
            self.sheet + 70,
            4,
        );
        let milky = c.mist.mix(c.extra, 0.4) * (0.030 * smooth(0.0, 0.7, band));
        let star = stars(d, 0.05 + 0.06 * smooth(0.0, 0.7, band), self.sheet, px);
        c.deep * 0.4 + milky + c.light * (star * 1.6) + air
    }

    fn walk(&self) -> Walk {
        Walk {
            from: 3.0,
            to: 95.0,
            steps: 150,
            pace: 0.95,
            near: 0.0,
        }
    }

    fn corner(&self) -> f32 {
        0.35
    }

    fn air(&self, ray: Ray, t: f32, behind: V3) -> V3 {
        if t > 94.0 {
            return behind;
        }
        let toward = 0.5 + 0.5 * ray.d.dot(self.sun);
        let veil = 1.0 - exp(-t * 0.0075 * self.haze);
        behind.mix(self.cols.mist * (0.16 + 0.42 * toward * toward), veil)
    }
}

impl Stage for World {
    fn look(&self) -> Look {
        Look {
            exposure: 1.15,
            contrast: 1.3,
            bloom: 0.09,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let _ = self.style;
        seen(self, ray, self.eye.tan * px * 0.5, true).1.into()
    }
}
