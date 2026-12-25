//! Orrery: clockwork seen from close by.

use super::light::{Eye, Ray, Skin, Walk, ball, march, normal, open_sky, shadow, through_ball};
use super::maths::{Turn, V3, atan2, cos, fbm, noise2, sin, sin_cos, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub(super) static SET: Set = Set {
    id: "orrery",
    title: "Orrery",
    about: "Clockwork from close by: rings, wheels and enamel planets in shallow focus",
    style_hint: "The machine",
    styles: &[
        Style {
            name: "orrery",
            about: "planets on arms, turning about a lamp",
        },
        Style {
            name: "armillary",
            about: "rings within rings, each on its own axis",
        },
        Style {
            name: "movement",
            about: "the inside of a watch: wheels, bridges and rubies",
        },
        Style {
            name: "engine",
            about: "dark rings about a burning core",
        },
    ],
    palettes: &[
        Palette {
            name: "brass",
            colours: [
                "#0a0d1c", "#2c3658", "#fff0d8", "#d8a24a", "#2c6cb8", "#d84a3a",
            ],
        },
        Palette {
            name: "platinum",
            colours: [
                "#090b0e", "#3c4650", "#f8fbff", "#b8c4cc", "#3a7c9c", "#e8b04a",
            ],
        },
        Palette {
            name: "verdigris",
            colours: [
                "#07110f", "#28504a", "#ffeed8", "#c87a4c", "#3cb098", "#e8d090",
            ],
        },
        Palette {
            name: "rosegold",
            colours: [
                "#120a10", "#4c2c44", "#fff0ea", "#dc9078", "#8c4cb0", "#f0c878",
            ],
        },
        Palette {
            name: "midnight",
            colours: [
                "#05070f", "#1c2c5c", "#dce8ff", "#5c74b8", "#e8b85c", "#38c0e8",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "parts",
            title: "Parts",
            hint: "How many wheels and rings",
            min: 0.4,
            max: 1.8,
        },
        Slider {
            key: "focus",
            title: "Blur",
            hint: "How quickly what is nearer or further goes out of focus",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "age",
            title: "Age",
            hint: "From new and bright to dull and stained",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "lamp",
            title: "Lamp",
            hint: "The light in the middle",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

#[derive(Clone, Copy)]
enum Shape {
    /// A flat hoop: its radius, half its width and half its height.
    Hoop {
        r: f32,
        w: f32,
        h: f32,
        marks: f32,
    },
    /// A wheel: its radius, teeth, spokes, half its height.
    Wheel {
        r: f32,
        teeth: f32,
        spokes: f32,
        h: f32,
    },
    Ball {
        r: f32,
    },
    /// A round bar along its own x axis: half its length, its radius.
    Bar {
        l: f32,
        r: f32,
    },
    /// A ruby in a gold setting.
    Jewel {
        r: f32,
    },
    /// A rounded plate held by screws.
    Bridge {
        l: f32,
        w: f32,
        h: f32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stuff {
    Metal,
    Second,
    Enamel(u8),
    Ruby,
    Lamp,
}

struct Part {
    at: V3,
    turn: Turn,
    shape: Shape,
    stuff: Stuff,
    phase: f32,
}

struct Works {
    eye: Eye,
    parts: Vec<Part>,
    style: usize,
    cols: Colours,
    focus: f32,
    /// Where it is sharp.
    sharp: f32,
    age: f32,
    lamp: f32,
    lamp_at: V3,
    sheet: i32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [many, focus, age, lamp] = b.sliders;
    let side = b.side();
    let tan = 0.27;
    let style = b.style;
    let (o, to) = match style {
        2 => (v3(0.0, 9.5, -5.2), v3(0.0, 0.0, 0.2)),
        1 | 3 => (v3(0.0, 2.6, -11.0), v3(0.0, 2.3, 0.0)),
        _ => (v3(0.0, 5.4, -10.0), v3(0.0, 0.9, 0.0)),
    };
    let eye = Eye::new(o, to, tan);
    let far = (to - o).len();
    let half = b.wide * tan * far;
    let main = b.spot(side) * tan * far;
    let mut parts: Vec<Part> = Vec::new();
    let level = Turn::new(0.0, 0.0, 0.0);
    let mut put = |at: V3, turn: Turn, shape: Shape, stuff: Stuff, phase: f32| {
        parts.push(Part {
            at,
            turn,
            shape,
            stuff,
            phase,
        });
    };
    let mut lamp_at = v3(main, 1.7, 0.6);
    match style {
        0 => {
            // A column with wheels, arms going out from it, each with a
            // planet at its own height.
            let c = v3(main, 0.0, 0.6);
            put(
                c,
                Turn::new(0.0, 0.0, FRAC_PI_2),
                Shape::Bar { l: 1.45, r: 0.12 },
                Stuff::Metal,
                0.0,
            );
            put(lamp_at, level, Shape::Ball { r: 0.42 }, Stuff::Lamp, 0.0);
            let wheels = (5.0 * many).max(2.0) as usize;
            for i in 0..wheels {
                let r = 1.15 - 0.13 * i as f32;
                put(
                    c + v3(0.0, 0.16 + 0.17 * i as f32, 0.0),
                    level,
                    Shape::Wheel {
                        r: r.max(0.35),
                        teeth: (r.max(0.35) * 46.0).round_ties_even(),
                        spokes: f32::from(b.rng.randint(4, 7) as u8),
                        h: 0.045,
                    },
                    if i % 2 == 0 {
                        Stuff::Metal
                    } else {
                        Stuff::Second
                    },
                    b.uniform(0.0, TAU),
                );
            }
            // Wheels beside the column that drive them.
            for i in 0..(4.0 * many) as usize {
                let a = b.uniform(0.0, TAU);
                let r = b.uniform(0.32, 0.8);
                let (s, co) = sin_cos(a);
                let reach = 1.15 - 0.13 * i as f32 + r;
                let at = c + v3(co * reach, 0.16 + 0.17 * i as f32, s * reach);
                let shape = Shape::Wheel {
                    r,
                    teeth: (r * 46.0).round_ties_even(),
                    spokes: 5.0,
                    h: 0.045,
                };
                put(at, level, shape, Stuff::Metal, b.uniform(0.0, TAU));
                put(
                    v3(at.x, at.y * 0.5, at.z),
                    Turn::new(0.0, 0.0, FRAC_PI_2),
                    Shape::Bar {
                        l: at.y * 0.5 + 0.12,
                        r: 0.05,
                    },
                    Stuff::Second,
                    0.0,
                );
            }
            let planets = (7.0 * many).max(2.0) as usize;
            for i in 0..planets {
                let reach = 1.9 + 0.95 * i as f32;
                // Not all behind one another.
                let a = b.uniform(-0.3, 0.3) + i as f32 * 2.399_963;
                let (s, co) = sin_cos(a);
                let y = 1.38 - 0.055 * i as f32;
                let at = c + v3(co * reach, y, s * reach);
                put(
                    c + v3(co * reach * 0.5, y, s * reach * 0.5),
                    Turn::new(0.0, -a, 0.0),
                    Shape::Bar {
                        l: reach * 0.5,
                        r: 0.032,
                    },
                    Stuff::Metal,
                    0.0,
                );
                let r = b.uniform(0.14, 0.40);
                let up = at + v3(0.0, 0.30 + r, 0.0);
                put(
                    at + v3(0.0, 0.15, 0.0),
                    Turn::new(0.0, 0.0, FRAC_PI_2),
                    Shape::Bar { l: 0.17, r: 0.025 },
                    Stuff::Metal,
                    0.0,
                );
                put(
                    up,
                    Turn::new(0.4, 0.0, 0.3),
                    Shape::Ball { r },
                    Stuff::Enamel(i as u8),
                    b.uniform(0.0, 9.0),
                );
                if b.rng.random() < 0.35 {
                    put(
                        up,
                        Turn::new(b.uniform(-0.5, 0.5), 0.0, b.uniform(-0.5, 0.5)),
                        Shape::Hoop {
                            r: r * 1.75,
                            w: r * 0.28,
                            h: 0.010,
                            marks: 0.0,
                        },
                        Stuff::Metal,
                        0.0,
                    );
                }
                // Its circle on the base.
                put(
                    c + v3(0.0, 0.02, 0.0),
                    level,
                    Shape::Hoop {
                        r: reach,
                        w: 0.05,
                        h: 0.03,
                        marks: reach * 26.0,
                    },
                    if i % 2 == 0 {
                        Stuff::Metal
                    } else {
                        Stuff::Second
                    },
                    0.0,
                );
            }
        }
        1 | 3 => {
            let c = v3(main, 2.4, 0.8);
            lamp_at = c;
            put(
                c,
                level,
                Shape::Ball {
                    r: if style == 3 { 0.62 } else { 0.40 },
                },
                if style == 3 {
                    Stuff::Lamp
                } else {
                    Stuff::Enamel(0)
                },
                2.0,
            );
            let rings = (8.0 * many).max(3.0) as usize;
            for i in 0..rings {
                let r = 0.95 + 0.42 * i as f32;
                // Each well apart from the last, and none seen edge on.
                let turn = Turn::new(
                    -(0.35 + 0.95 * (i as f32 * 0.618_034 + 0.2).fract()) + b.uniform(-0.1, 0.1),
                    b.uniform(-0.5, 0.5),
                    (i as f32 * 0.381_966).fract() * 2.4 - 1.2 + b.uniform(-0.2, 0.2),
                );
                let shape = if b.rng.random() < 0.5 {
                    Shape::Hoop {
                        r,
                        w: 0.035,
                        h: b.uniform(0.10, 0.20),
                        marks: (r * 30.0).round_ties_even(),
                    }
                } else {
                    Shape::Hoop {
                        r,
                        w: b.uniform(0.07, 0.13),
                        h: 0.03,
                        marks: (r * 30.0).round_ties_even(),
                    }
                };
                let stuff = if i % 3 == 1 {
                    Stuff::Second
                } else {
                    Stuff::Metal
                };
                put(c, turn, shape, stuff, b.uniform(0.0, TAU));
                if b.rng.random() < 0.55 {
                    let (s, co) = sin_cos(b.uniform(0.0, TAU));
                    let at = c + turn.of(v3(co * r, 0.0, s * r));
                    put(
                        at,
                        turn,
                        Shape::Ball {
                            r: b.uniform(0.09, 0.22),
                        },
                        Stuff::Enamel(i as u8),
                        1.0,
                    );
                }
            }
            // A second, smaller one on the other screen.
            if b.wide > 1.5 {
                let c = v3(b.spot(-side) * tan * far * 1.22, 1.75, 3.2);
                put(
                    c,
                    level,
                    Shape::Ball { r: 0.30 },
                    if style == 3 {
                        Stuff::Lamp
                    } else {
                        Stuff::Enamel(2)
                    },
                    0.0,
                );
                for i in 0..4u8 {
                    let r = 0.65 + 0.33 * f32::from(i);
                    let turn = Turn::new(-b.uniform(0.4, 1.2), 0.0, b.uniform(-1.2, 1.2));
                    let shape = Shape::Hoop {
                        r,
                        w: 0.03,
                        h: 0.09,
                        marks: (r * 30.0).round_ties_even(),
                    };
                    put(c, turn, shape, Stuff::Metal, 0.0);
                }
            }
        }
        _ => {
            // Wheels in three layers over the whole plate; those of one
            // layer do not touch, except where they drive each other.
            let mut set: Vec<(f32, f32, f32, usize)> = Vec::new();
            let tries = (240.0 * many) as usize;
            for i in 0..tries {
                let layer = i % 3;
                let r = match (i, layer) {
                    (0, _) => 2.3,
                    (_, 0) => b.uniform(0.7, 1.7),
                    (_, 1) => b.uniform(0.4, 1.0),
                    _ => b.uniform(0.25, 0.6),
                };
                let (x, z) = if i == 0 {
                    (main, 0.0)
                } else {
                    (b.uniform(-1.15, 1.15) * half, b.uniform(-3.8, 4.6))
                };
                let clear = set.iter().all(|s| {
                    let d = ((s.0 - x) * (s.0 - x) + (s.1 - z) * (s.1 - z)).sqrt();
                    s.3 != layer || d > s.2 + r + 0.05
                });
                if !clear || (i > 40 && set.len() > (34.0 * many * b.wide.max(0.8) / 3.5) as usize)
                {
                    continue;
                }
                set.push((x, z, r, layer));
                let y = 0.16 + 0.24 * layer as f32;
                let at = v3(x, y, z);
                put(
                    at,
                    level,
                    Shape::Wheel {
                        r,
                        teeth: (r * 52.0).round_ties_even(),
                        spokes: f32::from(b.rng.randint(4, 6) as u8),
                        h: 0.05,
                    },
                    if layer == 1 {
                        Stuff::Second
                    } else {
                        Stuff::Metal
                    },
                    b.uniform(0.0, TAU),
                );
                put(
                    at + v3(0.0, 0.07, 0.0),
                    level,
                    Shape::Jewel {
                        r: 0.085 + 0.04 * r,
                    },
                    Stuff::Ruby,
                    0.0,
                );
            }
            for _ in 0..(5.0 * many * b.wide.max(1.0) / 3.5).max(1.0) as usize {
                let at = v3(b.uniform(-1.0, 1.0) * half, 0.92, b.uniform(-2.2, 3.4));
                let shape = Shape::Bridge {
                    l: b.uniform(0.9, 1.7),
                    w: b.uniform(0.28, 0.46),
                    h: 0.07,
                };
                put(
                    at,
                    Turn::new(0.0, b.uniform(0.0, PI), 0.0),
                    shape,
                    Stuff::Metal,
                    0.0,
                );
            }
            lamp_at = v3(main, 30.0, 0.0);
        }
    }
    Box::new(Works {
        eye,
        parts,
        style,
        cols: b.cols,
        focus,
        sharp: if style == 0 { far - 0.6 } else { far - 0.9 },
        age,
        lamp,
        lamp_at,
        sheet: b.sheet(),
    })
}

/// The length of the ray's way through the slab |y| < `h`.
fn slab(o: V3, d: V3, h: f32) -> Option<(f32, f32)> {
    if d.y.abs() < 1e-6 {
        return (o.y.abs() < h).then_some((0.0, 1e4));
    }
    let (a, b) = ((-h - o.y) / d.y, (h - o.y) / d.y);
    Some((a.min(b), a.max(b)))
}

impl Part {
    fn reach(&self) -> f32 {
        match self.shape {
            Shape::Hoop { r, w, h, .. } => r + w + h + 0.02,
            Shape::Wheel { r, h, .. } => r + h + 0.09,
            Shape::Ball { r } => r + 0.01,
            Shape::Bar { l, r } => l + r,
            Shape::Jewel { r } => r * 1.8,
            Shape::Bridge { l, w, h } => l + w + h,
        }
    }

    /// Whether a ray comes near it at all before `to`.
    fn meets(&self, ray: Ray, to: f32) -> bool {
        let Some((a, b)) = through_ball(ray, self.at, self.reach()) else {
            return false;
        };
        if b < 0.0 || a > to {
            return false;
        }
        let (o, d) = (self.turn.back(ray.o - self.at), self.turn.back(ray.d));
        let (low, high, h) = match self.shape {
            Shape::Hoop { r, w, h, .. } => (r - w - 0.015, r + w + 0.015, h + 0.015),
            Shape::Wheel { r, h, .. } => (0.0, r + 0.08, h + 0.03),
            Shape::Bar { l, r } => {
                // The gap between two lines.
                let n = (d.y * d.y + d.z * d.z).sqrt();
                let off = (o.y * d.z - o.z * d.y).abs() / n.max(1e-6);
                return n < 0.02 || off < r + 0.01 || l < 0.0;
            }
            _ => return true,
        };
        let Some((s, e)) = slab(o, d, h) else {
            return false;
        };
        // How near and far from the axis it is on its way through.
        let flat = d.x * d.x + d.z * d.z;
        let r2 = |t: f32| {
            let (x, z) = (o.x + d.x * t, o.z + d.z * t);
            x * x + z * z
        };
        let mid = (-(o.x * d.x + o.z * d.z) / flat.max(1e-9)).clamp(s, e);
        r2(mid) < high * high && r2(s).max(r2(e)) > low.max(0.0) * low.max(0.0)
    }

    fn field(&self, p: V3) -> f32 {
        let q = self.turn.back(p - self.at);
        match self.shape {
            Shape::Hoop { r, w, h, .. } => {
                let a = (q.x * q.x + q.z * q.z).sqrt() - r;
                let (u, v) = (a.abs() - w + 0.008, q.y.abs() - h + 0.008);
                v3(u.max(0.0), v.max(0.0), 0.0).len() + u.max(v).min(0.0) - 0.008
            }
            Shape::Wheel {
                r,
                teeth,
                spokes,
                h,
            } => {
                let d = (q.x * q.x + q.z * q.z).sqrt();
                let flat = q.y.abs() - h;
                if d > r + 0.14 || flat > 0.12 {
                    return (d - r - 0.07).max(flat);
                }
                let a = atan2(q.z, q.x) + self.phase;
                // Teeth: a wave with its tops and bottoms cut off.
                let tooth = (sin(a * teeth) * 1.7).clamp(-1.0, 1.0) * 0.030;
                let rim_in = r - 0.10 - 0.05 * r;
                let hub = 0.10 + 0.10 * r;
                let outer = d - r - tooth;
                // Holes between the spokes.
                let k = a * spokes / TAU;
                let off = (k - k.round_ties_even()).abs() * TAU / spokes * d;
                let hole = (d - rim_in).max(hub - d).max(0.045 + 0.03 * r - off);
                let hole = hole + 0.012;
                let body = outer.max(-hole);
                // The rim stands a little higher than the spokes.
                let lift = if d > rim_in - 0.01 || d < hub {
                    0.0
                } else {
                    0.018
                };
                let (u, v) = (body + 0.006, flat + lift + 0.006);
                (v3(u.max(0.0), v.max(0.0), 0.0).len() + u.max(v).min(0.0) - 0.006) * 0.8
            }
            Shape::Ball { r } => ball(q, r),
            Shape::Bar { l, r } => {
                let c = (q.y * q.y + q.z * q.z).sqrt();
                // A collar at each end.
                let end = l - q.x.abs();
                let r = if end < 0.09 && end > 0.03 { r * 1.6 } else { r };
                (c - r).max(-end) * 0.8
            }
            Shape::Jewel { r } => {
                let d = (q.x * q.x + q.z * q.z).sqrt();
                let ring = {
                    let (u, v) = ((d - r * 1.25).abs() - r * 0.22, q.y.abs() - 0.035);
                    v3(u.max(0.0), v.max(0.0), 0.0).len() + u.max(v).min(0.0) - 0.004
                };
                let stone = v3(q.x, (q.y + 0.01) * 2.2, q.z).len() - r;
                ring.min(stone * 0.5)
            }
            Shape::Bridge { l, w, h } => {
                let x = (q.x.abs() - l).max(0.0);
                let a = (x * x + q.z * q.z).sqrt() - w;
                let (u, v) = (a + 0.02, q.y.abs() - h + 0.02);
                let body = v3(u.max(0.0), v.max(0.0), 0.0).len() + u.max(v).min(0.0) - 0.02;
                // A screw at each end, with a slot.
                let (sx, sz) = (q.x.abs() - l, q.z);
                let d = (sx * sx + sz * sz).sqrt();
                let head = (d - w * 0.42).max((q.y - h - 0.015).abs() - 0.02);
                let slot = (sx + sz * 0.6).abs() - 0.014;
                body.min(head.max(-slot))
            }
        }
    }
}

struct Near {
    at: [u16; 32],
    n: usize,
}

impl Works {
    fn near(&self, ray: Ray, to: f32) -> Near {
        let mut near = Near { at: [0; 32], n: 0 };
        for (i, p) in self.parts.iter().enumerate() {
            if near.n < near.at.len() && p.meets(ray, to) {
                near.at[near.n] = i as u16;
                near.n += 1;
            }
        }
        near
    }

    fn field(&self, near: &Near, p: V3) -> (f32, usize) {
        let mut best = (p.y, usize::MAX);
        for &i in &near.at[..near.n] {
            let i = usize::from(i);
            let d = self.parts[i].field(p);
            if d < best.0 {
                best = (d, i);
            }
        }
        best
    }

    /// What is around the machine, for its mirrors: a window, a long lamp
    /// and a dim room.
    fn room(&self, d: V3) -> V3 {
        let c = &self.cols;
        let u = d.dot(v3(-0.62, 0.55, -0.56).unit());
        let window = smooth(0.80, 0.90, u);
        let strip =
            smooth(0.09, 0.03, (d.z * 0.8 - d.x * 0.35 - 0.38).abs()) * smooth(0.25, 0.6, d.y);
        let warm = smooth(0.75, 0.98, d.dot(v3(0.85, 0.25, 0.45).unit()));
        let dim = if self.style == 3 { 0.45 } else { 1.0 };
        (c.light * (2.7 * window + 2.2 * strip) + c.main * (1.1 * warm)) * dim
            + c.mist.mix(c.light, 0.15) * (0.20 + 0.55 * (0.5 + 0.5 * d.y))
    }

    fn skin(&self, i: usize, p: V3, n: V3) -> (Skin, V3, V3) {
        let c = &self.cols;
        if i == usize::MAX {
            // The base: dark lacquer, with circles cut into it.
            let q = p - v3(self.lamp_at.x, 0.0, 0.6);
            let r = (q.x * q.x + q.z * q.z).sqrt();
            let a = atan2(q.z, q.x);
            let mut shine = 0.0;
            if self.style == 2 {
                // Pearls ground into the plate, row by row.
                let (u, v) = (p.x / 0.15, p.z / 0.15);
                let row = v.floor();
                let u = u + 0.5 * (row - 2.0 * (row * 0.5).floor());
                let (x, y) = (u - u.floor() - 0.5, v - row - 0.5);
                let a = atan2(y, x);
                shine = 0.55 + 0.24 * cos(a * 2.0 + u.floor() * 1.3 + row * 0.7);
            } else if self.style == 0 {
                let line = (r * 3.2 - (r * 3.2).round_ties_even()).abs() / 3.2;
                let tick = a * 90.0 / TAU;
                let tick = (tick - tick.round_ties_even()).abs() * r / 14.3;
                let ring = smooth(0.012, 0.006, line);
                let ticks = smooth(0.010, 0.004, tick) * smooth(0.10, 0.09, (r - 4.55).abs());
                shine = ring.max(ticks) * 0.8;
            }
            let tint = (c.deep * 0.8).mix(
                c.main * 0.55,
                shine * if self.style == 2 { 0.75 } else { 1.0 },
            );
            let metal = if self.style == 2 { 0.85 } else { shine };
            return (
                Skin {
                    tint,
                    rough: if self.style == 2 { 0.32 } else { 0.16 },
                    metal,
                },
                n,
                V3::ZERO,
            );
        }
        let part = &self.parts[i];
        let q = part.turn.back(p - part.at);
        let metal = |tint: V3, rough: f32| Skin {
            tint,
            rough,
            metal: 1.0,
        };
        let r = (q.x * q.x + q.z * q.z).sqrt();
        let a = atan2(q.z, q.x);
        match part.stuff {
            Stuff::Lamp => {
                let boil = 0.75 + 0.5 * fbm(q * 6.0, 4);
                let hot = c.light.mix(
                    c.accent.mix(c.extra, 0.5),
                    if self.style == 3 { 0.45 } else { 0.2 },
                );
                (
                    metal(V3::ZERO, 1.0),
                    n,
                    hot * (if self.style == 3 { 2.6 } else { 5.0 }
                        * self.lamp
                        * boil
                        * (0.35 + 0.65 * n.dot(self.eye.o - p).max(0.0) / (self.eye.o - p).len())),
                )
            }
            Stuff::Ruby if r < 0.5 && matches!(part.shape, Shape::Jewel { r: s } if r < s) => {
                let ruby = v3(0.62, 0.015, 0.05).mix(c.extra * 0.6, 0.35);
                let deep = 0.6 + 0.4 * cos(r * 60.0);
                (
                    Skin {
                        tint: ruby * 0.6,
                        rough: 0.06,
                        metal: 0.0,
                    },
                    n,
                    ruby * (0.20 * deep),
                )
            }
            Stuff::Enamel(k) => {
                let one = c.turn(usize::from(k) + 1);
                let two = c.turn(usize::from(k) + 2);
                // Bands, or seas and lands, under a clear coat.
                let s = q * (2.6 / part.reach());
                let w = if k % 2 == 0 {
                    0.5 + 0.5 * sin(s.y * 5.0 + 1.6 * fbm(s + V3::all(part.phase), 3))
                } else {
                    smooth(-0.05, 0.10, fbm(s * 1.2 + V3::all(part.phase), 4))
                };
                let tint = one.mix(two.mix(c.light, 0.35), 0.75 * w) * 0.62;
                (
                    Skin {
                        tint,
                        rough: 0.10,
                        metal: 0.0,
                    },
                    n,
                    V3::ZERO,
                )
            }
            _ => {
                let base = if part.stuff == Stuff::Second {
                    c.main.mix(c.light, 0.55) * 0.78
                } else {
                    c.main.mix(c.light, 0.10) * 0.92
                };
                let mut tint = if self.style == 3 {
                    base * if part.stuff == Stuff::Second {
                        0.65
                    } else {
                        0.16
                    }
                } else {
                    base
                };
                // Turned on a lathe: fine lines around, seen in the light.
                let turned = noise2(r * 95.0, i as f32, self.sheet)
                    + 0.5 * noise2(r * 230.0, i as f32, self.sheet);
                let up = part.turn.of(V3::UP);
                let out = part.turn.of(v3(q.x, 0.0, q.z).unit());
                let top = n.dot(up).abs();
                let n = match part.shape {
                    Shape::Bridge { .. } => {
                        // Stripes across, as watchmakers grind them.
                        let w = (q.x * 0.8 + q.z * 0.6) * 5.5;
                        let w = w - w.floor() - 0.5;
                        (n + part.turn.of(v3(0.8, 0.0, 0.6)) * (0.16 * w * top)).unit()
                    }
                    Shape::Ball { .. } | Shape::Bar { .. } => n,
                    _ => (n + out * (0.055 * turned * top)).unit(),
                };
                if let Shape::Hoop { marks, w, h, .. } = part.shape
                    && marks > 0.0
                {
                    // Degrees engraved, every fifth longer.
                    let k = a * marks / TAU;
                    let near = k.round_ties_even();
                    let off = (k - near).abs() * TAU / marks * r;
                    let long = if (near as i32).rem_euclid(5) == 0 {
                        0.75
                    } else {
                        0.35
                    };
                    let (along, size) = if h > w {
                        (q.y, h)
                    } else {
                        (r - part.reach(), w)
                    };
                    let depth = if h > w {
                        along / size
                    } else {
                        (along + 0.02) / size + 1.0
                    };
                    if off < 0.008 && depth < long * 2.0 - 1.0 {
                        tint *= 0.16;
                    }
                }
                let stain = smooth(0.05, 0.55, fbm(p * 2.3 + V3::all(i as f32), 4)) * self.age;
                let dull = (0.75 * stain).min(0.9);
                let patina = c.main.mix(c.accent, 0.45) * 0.22;
                (
                    metal(tint.mix(patina, dull), 0.17 + 0.05 * turned + 0.28 * dull),
                    n,
                    V3::ZERO,
                )
            }
        }
    }

    fn seen(&self, ray: Ray, px: f32, first: bool) -> (V3, f32) {
        let floor = if ray.d.y < 0.0 {
            -ray.o.y / ray.d.y
        } else {
            60.0
        };
        let to = floor.min(60.0) + 0.02;
        let near = self.near(ray, to);
        let walk = Walk {
            from: 0.015,
            to,
            steps: if first { 140 } else { 60 },
            pace: 0.92,
            near: self.eye.tan * px * 0.5,
        };
        let far = 60.0;
        let Some(t) = march(ray, walk, |p| self.field(&near, p).0) else {
            let back = self.cols.deep.mix(self.cols.mist, 0.25 + 0.3 * ray.d.y) * 0.16;
            return (if first { back } else { self.room(ray.d) }, far);
        };
        let p = ray.at(t);
        let (_, i) = self.field(&near, p);
        let e = (t * self.eye.tan * px * 0.7).max(0.0012);
        let n = if i == usize::MAX {
            V3::UP
        } else {
            normal(p, e, |q| self.parts[i].field(q))
        };
        let (skin, n, glow) = self.skin(i, p, n);
        if glow.max() > 1.0 {
            return (glow, t);
        }
        let v = -ray.d;
        let facing = n.dot(v).max(0.0);
        // What stands around, for corners and shadows.
        let close = self.near(Ray { o: p, d: n }, 0.5);
        let open = open_sky(p, n, 0.32, |q| self.field(&close, q).0);
        let mut out = glow;
        let key = v3(-0.62, 0.55, -0.56).unit();
        let at = p + n * 0.006;
        let light = |dir: V3, far: f32, sharp: f32| {
            if n.dot(dir) <= 0.0 {
                return 0.0;
            }
            let block = self.near(Ray { o: at, d: dir }, far);
            shadow(
                at,
                dir,
                Walk {
                    from: 0.012,
                    to: far,
                    steps: 36,
                    pace: 0.9,
                    near: 0.012,
                },
                sharp,
                |q| {
                    let mut d = q.y;
                    for &k in &block.at[..block.n] {
                        let part = &self.parts[usize::from(k)];
                        if part.stuff != Stuff::Lamp {
                            d = d.min(part.field(q));
                        }
                    }
                    d
                },
            )
        };
        if first {
            let dim = if self.style == 3 { 0.5 } else { 1.0 };
            out += skin.lit(n, key, v) * self.cols.light * (3.0 * dim * light(key, 5.0, 12.0));
        }
        // The lamp in the middle.
        let lit = matches!(self.style, 0 | 3);
        if lit && self.lamp > 0.0 {
            let to = self.lamp_at - p;
            let d2 = to.dot(to);
            let len = d2.sqrt();
            let dir = to * (1.0 / len);
            let shade = if first {
                light(dir, (len - 0.6).max(0.05), 9.0)
            } else {
                0.7
            };
            let tint = if self.style == 3 {
                self.cols
                    .light
                    .mix(self.cols.accent.mix(self.cols.extra, 0.5), 0.45)
            } else {
                self.cols.light.mix(self.cols.main, 0.35)
            };
            let power = if self.style == 3 { 15.0 } else { 6.0 };
            out += skin.lit(n, dir, v) * tint * (power * self.lamp * shade / (0.4 + d2));
        }
        let m = ray.d.mirror(n);
        let mirrored = if first {
            self.seen(Ray { o: at, d: m }, px * 4.0, false).0
        } else {
            self.room(m)
        };
        out += mirrored * skin.mirror(facing) * (0.30 + 0.70 * open);
        out += skin.tint * self.cols.mist * (0.16 * open);
        let dark = smooth(13.0, 30.0, t);
        (out.mix(self.cols.deep * 0.10, dark), t)
    }
}

impl Stage for Works {
    fn look(&self) -> Look {
        Look {
            exposure: 1.15,
            contrast: 1.32,
            colour: 1.18,
            bloom: if self.style == 3 { 0.13 } else { 0.07 },
            edges: 0.5,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let (light, t) = self.seen(ray, px, true);
        // By the distance ahead, not along the slanting ray.
        let k = 1.0 / (1.0 + (x * x + y * y) * self.eye.tan * self.eye.tan).sqrt();
        let off = (1.0 - self.sharp / (t * k)).abs();
        Shot {
            light,
            blur: ((off - 0.07).max(0.0) * 0.036 * self.focus).min(0.024),
        }
    }
}
