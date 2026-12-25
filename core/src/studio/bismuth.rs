//! Bismuth: crystals that grow in steps, in all the colours of oxide.

use super::light::{Eye, Ray, Skin, Walk, block, march, normal, open_sky, shadow, through_ball};
use super::maths::{Turn, V3, fbm, noise, noise2, sin_cos, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "bismuth",
    title: "Bismuth",
    about: "Metal crystals seen up close: square stairs going down into themselves, in oxide colours",
    style_hint: "How the crystals grew",
    styles: &[
        Style {
            name: "hopper",
            about: "blocks with a stairwell in every side, grown through each other",
        },
        Style {
            name: "skyline",
            about: "tall towers side by side, like a city from above",
        },
        Style {
            name: "pyramids",
            about: "steps going up instead of down",
        },
        Style {
            name: "pyrite",
            about: "plain bright cubes in each other",
        },
    ],
    palettes: &[
        Palette {
            name: "oxide",
            colours: [
                "#0c0a14", "#40506a", "#fff2e0", "#ff4fa0", "#ffc23c", "#22b8d8",
            ],
        },
        Palette {
            name: "sunset",
            colours: [
                "#140a12", "#6a4058", "#ffe8d8", "#ff5a4a", "#ffb03a", "#8a3cc8",
            ],
        },
        Palette {
            name: "petrol",
            colours: [
                "#06121a", "#2f5f70", "#e8faff", "#18b8a8", "#3a6cf0", "#a0f0c0",
            ],
        },
        Palette {
            name: "pewter",
            colours: [
                "#0b0d11", "#4a5562", "#f4f8ff", "#8fa3ba", "#5a6e88", "#c8b8a0",
            ],
        },
        Palette {
            name: "gold",
            colours: [
                "#120c06", "#5a4a3a", "#fff4e0", "#e8a83a", "#c87a28", "#ffe0a0",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "steps",
            title: "Steps",
            hint: "How many stairs; more are finer",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "colour",
            title: "Colour",
            hint: "From bare metal to a full rainbow of oxide",
            min: 0.0,
            max: 1.6,
        },
        Slider {
            key: "crystals",
            title: "Crystals",
            hint: "How many, and how much dark is left",
            min: 0.4,
            max: 2.0,
        },
        Slider {
            key: "focus",
            title: "Blur",
            hint: "How quickly what is nearer or further goes out of focus",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Crystal {
    at: V3,
    turn: Turn,
    /// Half its size each way.
    half: V3,
    /// The ball around it.
    reach: f32,
    step: f32,
    deep: f32,
    tone: f32,
}

struct Bench {
    eye: Eye,
    crystals: Vec<Crystal>,
    style: usize,
    cols: Colours,
    colour: f32,
    focus: f32,
    sheet: i32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [steps, colour, many, focus] = b.sliders;
    let eye = Eye::new(v3(0.0, 5.2, -9.6), v3(0.0, 0.35, 0.0), 0.30);
    let half = b.wide * eye.tan * 10.8;
    let mut crystals: Vec<Crystal> = Vec::new();
    let side = b.side();
    let main = b.spot(side) / b.wide * half;
    let tries = (30.0 * b.wide.max(0.8) * many) as usize;
    for i in 0..tries {
        // One large cluster, a smaller one across, the rest strewn about.
        let (x, z, size) = match i {
            0 => (main, 0.2, b.uniform(1.65, 2.0)),
            1..=6 => {
                let (s, c) = sin_cos(b.uniform(0.0, TAU));
                let d = b.uniform(1.0, 2.6);
                (main + s * d, 0.2 + c * d * 0.8, b.uniform(0.55, 1.2))
            }
            7 => (
                -main + b.uniform(-0.8, 0.8),
                b.uniform(0.2, 1.8),
                b.uniform(1.0, 1.4),
            ),
            _ => {
                let near = if b.rng.random() < 0.55 { side } else { -side };
                let (u, v) = (b.uniform(-1.0, 1.0), b.uniform(-1.0, 1.0));
                (
                    near * main.abs() + u * u * u * half * 0.95,
                    1.6 + v * 4.6,
                    b.uniform(0.28, 0.9),
                )
            }
        };
        let tall = match b.style {
            1 => v3(0.52, b.uniform(1.0, 2.1), b.uniform(0.45, 0.6)),
            3 => V3::all(b.uniform(0.6, 0.85)),
            _ => v3(
                b.uniform(0.75, 1.0),
                b.uniform(0.7, 1.1),
                b.uniform(0.75, 1.0),
            ),
        } * (size * 0.72);
        let lean = match b.style {
            1 => 0.10,
            _ if i == 0 => 0.32,
            _ => 0.62,
        };
        let turn = Turn::new(
            b.uniform(-lean, lean),
            b.uniform(0.2, 1.4),
            b.uniform(-lean, lean),
        );
        let count = (b.uniform(6.0, 9.5) * steps).max(3.0);
        let least = tall.x.min(tall.z);
        crystals.push(Crystal {
            at: v3(x, tall.y * b.uniform(0.35, 0.85), z),
            turn,
            half: tall,
            reach: tall.len() + 0.01,
            step: least / count,
            deep: least / count * b.uniform(0.42, 0.68),
            tone: b.uniform(0.0, 1.0),
        });
    }
    Box::new(Bench {
        eye,
        crystals,
        style: b.style,
        cols: b.cols,
        colour,
        focus,
        sheet: b.sheet(),
    })
}

/// A list of the crystals a ray can meet, nearest first or not.
struct Near {
    at: [u16; 24],
    n: usize,
}

impl Crystal {
    /// The distance, and the step it stands on (for its colour).
    fn field(&self, p: V3, style: usize) -> (f32, f32) {
        let q = self.turn.back(p - self.at);
        let a = v3(q.x.abs(), q.y.abs(), q.z.abs());
        let h = self.half;
        if style == 3 {
            return (block(q, h, 0.012), 0.0);
        }
        let round = self.step * 0.10;
        // The sides: stairs go in from each. `e` is how far in from the
        // edge of that side, `out` how far off its plane.
        let out = a - h;
        let mut best = (f32::MAX, 0.0);
        let sides = [
            (
                out.x,
                (h.y - a.y).min(h.z - a.z),
                out.y.max(out.z),
                q.y * q.z,
                a.y - h.y > a.z - h.z,
            ),
            (
                out.y,
                (h.x - a.x).min(h.z - a.z),
                out.x.max(out.z),
                q.x * q.z,
                a.x - h.x > a.z - h.z,
            ),
            (
                out.z,
                (h.x - a.x).min(h.y - a.y),
                out.x.max(out.y),
                q.x * q.y,
                a.x - h.x > a.y - h.y,
            ),
        ];
        let outside = block(q, h, round);
        if outside > self.step * 2.0 {
            return (outside, 0.0);
        }
        for (off, inward, _, product, first) in sides {
            // A quarter of a step further at each corner, as a spiral.
            let corner = match (product > 0.0, first) {
                (true, true) => 0.0,
                (false, true) => 0.25,
                (true, false) => 0.5,
                (false, false) => 0.75,
            };
            let s = inward / self.step;
            let k = s.floor();
            let turn = corner * self.deep;
            let mut d = f32::MAX;
            for i in -1..=1 {
                let k = k + i as f32;
                if k < 0.0 {
                    continue;
                }
                // Step k is solid from its own edge outwards.
                let (level, across) = if style == 2 {
                    (k * self.deep, k * self.step - inward)
                } else {
                    (
                        -(k * self.deep) - turn * k.min(1.0),
                        inward - (k + 1.0) * self.step,
                    )
                };
                let u = off - level;
                let here = v3(u.max(0.0), across.max(0.0), 0.0).len() + u.max(across).min(0.0);
                if here < d {
                    d = here;
                    if d < best.0 {
                        best.1 = k + corner;
                    }
                }
            }
            if style == 2 {
                best.0 = best.0.min(d);
            } else {
                // All sides together: a place is solid when it is behind
                // the stairs of every side.
                let _ = &mut best;
                if best.0 >= f32::MAX || d > best.0 {
                    best.0 = d;
                    best.1 = k + corner;
                }
            }
        }
        if style == 2 {
            (best.0, best.1)
        } else {
            (best.0.max(outside), best.1)
        }
    }
}

impl Bench {
    fn near(&self, ray: Ray, to: f32) -> Near {
        let mut near = Near { at: [0; 24], n: 0 };
        for (i, c) in self.crystals.iter().enumerate() {
            let reach = if self.style == 2 {
                c.reach * 1.7
            } else {
                c.reach
            };
            if through_ball(ray, c.at, reach).is_some_and(|(a, b)| b > 0.0 && a < to)
                && near.n < near.at.len()
            {
                near.at[near.n] = i as u16;
                near.n += 1;
            }
        }
        near
    }

    fn field(&self, near: &Near, p: V3) -> (f32, f32, usize) {
        let mut best = (p.y, 0.0, usize::MAX);
        for i in &near.at[..near.n] {
            let i = usize::from(*i);
            let c = &self.crystals[i];
            let far = (p - c.at).len() - c.reach * if self.style == 2 { 1.7 } else { 1.0 };
            if far > best.0.min(0.3) {
                best.0 = best.0.min(far.max(0.0) + 0.02);
                continue;
            }
            let (d, step) = c.field(p, self.style);
            if d < best.0 {
                best = (d, step, i);
            }
        }
        best
    }

    /// The lamps of the bench as a mirror sees them: a wide soft one, a
    /// strip, and a dim room.
    fn room(&self, d: V3) -> V3 {
        let c = &self.cols;
        let soft = smooth(0.55, 0.92, d.dot(v3(-0.42, 0.80, -0.42).unit()));
        let strip =
            smooth(0.10, 0.02, (d.x * 0.8 + d.z * 0.2 - 0.55).abs()) * smooth(0.0, 0.4, d.y);
        let behind = smooth(0.80, 0.97, d.dot(v3(0.35, 0.42, 0.84).unit()));
        c.light * (2.6 * soft + 1.5 * strip)
            + c.mist.mix(c.light, 0.3) * (1.5 * behind)
            + c.mist.mix(c.light, 0.2) * (0.16 + 0.34 * d.y.max(0.0))
    }

    fn skin(&self, i: usize, step: f32, p: V3, facing: f32) -> Skin {
        let c = &self.cols;
        let k = &self.crystals[i];
        // The oxide is thicker step by step, and with the angle.
        let film = k.tone + step * 0.085 + 0.16 * fbm(p * 1.7, 2) + (1.0 - facing) * 0.22;
        let full = if self.style == 3 { 0.30 } else { 0.92 };
        let metal = c.main.mix(c.light, 0.55) * 0.75;
        let tint = metal.mix(c.round(film) * 0.95, (full * self.colour).min(1.0));
        Skin {
            tint,
            rough: 0.20 + 0.10 * noise(p * 5.0),
            metal: 1.0,
        }
    }

    fn seen(&self, ray: Ray, px: f32, again: bool) -> (V3, f32) {
        let floor = if ray.d.y < 0.0 {
            -ray.o.y / ray.d.y
        } else {
            60.0
        };
        let to = floor.min(60.0) + 0.05;
        let near = self.near(ray, to);
        let walk = Walk {
            from: 0.02,
            to,
            steps: if again { 150 } else { 60 },
            pace: 0.9,
            near: self.eye.tan * px * 0.5,
        };
        let t = march(ray, walk, |p| self.field(&near, p).0);
        let Some(t) = t else {
            return (self.room(ray.d) * if again { 0.15 } else { 1.0 }, 60.0);
        };
        let p = ray.at(t);
        let (_, step, i) = self.field(&near, p);
        let e = (t * self.eye.tan * px).max(0.0015);
        let n = if i == usize::MAX {
            let dust = 0.005;
            v3(
                dust * noise2(p.x * 7.0, p.z * 7.0, self.sheet),
                1.0,
                dust * noise2(p.x * 7.0, p.z * 7.0, self.sheet + 1),
            )
            .unit()
        } else {
            normal(p, e, |q| self.field(&near, q).0)
        };
        let v = -ray.d;
        let facing = n.dot(v).max(0.0);
        let skin = if i == usize::MAX {
            Skin {
                tint: self.cols.deep * 0.9,
                rough: 0.30,
                metal: 0.0,
            }
        } else {
            self.skin(i, step, p, facing)
        };
        let around = self.near(
            Ray {
                o: p + n * 0.6 - v * 0.0,
                d: V3::UP,
            },
            3.0,
        );
        let open = open_sky(p, n, 0.55, |q| {
            self.field(&around, q).0.min(self.field(&near, q).0)
        });
        let key = v3(-0.42, 0.80, -0.42).unit();
        let start = Ray {
            o: p + n * 0.012,
            d: key,
        };
        let lit = if n.dot(key) > 0.0 && again {
            let block = self.near(start, 8.0);
            let shade = shadow(
                start.o,
                key,
                Walk {
                    from: 0.02,
                    to: 6.0,
                    steps: 40,
                    pace: 0.9,
                    near: 0.02,
                },
                7.0,
                |q| self.field(&block, q).0,
            );
            skin.lit(n, key, v) * self.cols.light * (3.2 * shade)
        } else {
            V3::ZERO
        };
        let m = ray.d.mirror(n);
        let mirrored = if again && facing > 0.0 {
            self.seen(
                Ray {
                    o: p + n * 0.01,
                    d: m,
                },
                px * 4.0,
                false,
            )
            .0
        } else {
            self.room(m)
        };
        let gloss = skin.mirror(facing) * if i == usize::MAX { 1.6 } else { 1.0 };
        let c = lit
            + mirrored * gloss * (0.25 + 0.75 * open)
            + skin.tint * self.cols.mist * (0.10 * open);
        // The bench runs into the dark.
        let dark = smooth(9.0, 26.0, t);
        (c.mix(self.cols.deep * 0.10, dark), t)
    }
}

impl Stage for Bench {
    fn look(&self) -> Look {
        Look {
            exposure: 1.05,
            contrast: 1.32,
            colour: 1.22,
            bloom: 0.10,
            edges: 0.5,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let (light, t) = self.seen(ray, px, true);
        let off = (1.0 - 10.2 / t).abs();
        Shot {
            light,
            blur: ((off - 0.09).max(0.0) * 0.050 * self.focus).min(0.03),
        }
    }
}
