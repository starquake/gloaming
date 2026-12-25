//! Ice: a frozen lake with its cracks and bubbles, frost, and a cave.

use super::light::{Eye, Ray, Walk, march, normal, open_sky, orb};
use super::marks::{Stroke, Strokes, cell};
use super::maths::{V3, exp, fbm, fbm2, hash, mix, noise, noise2, pow, sin_cos, smin, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::PI;

pub(super) static SET: Set = Set {
    id: "ice",
    title: "Ice",
    about: "Clear lake ice with its cracks and bubbles, frost, and the inside of a glacier",
    style_hint: "Which ice",
    styles: &[
        Style {
            name: "lake",
            about: "a frozen lake to the horizon, cracks going down into the dark",
        },
        Style {
            name: "bubbles",
            about: "looking down through clear ice at stacks of trapped bubbles",
        },
        Style {
            name: "frost",
            about: "frost ferns on a window, lights behind it",
        },
        Style {
            name: "cave",
            about: "a cave under a glacier, daylight coming through the ice",
        },
    ],
    palettes: &[
        Palette {
            name: "baikal",
            colours: [
                "#02161f", "#9cc4d8", "#fff3dd", "#1c9aa8", "#0c4f7c", "#d8f4f4",
            ],
        },
        Palette {
            name: "black",
            colours: [
                "#030507", "#77889a", "#f4f7ff", "#1d3644", "#33566a", "#dfe9f2",
            ],
        },
        Palette {
            name: "glacier",
            colours: [
                "#02102e", "#a8c8ee", "#ffffff", "#1f6fe0", "#36b4e6", "#e2f0ff",
            ],
        },
        Palette {
            name: "dawn",
            colours: [
                "#160f2e", "#f0a8b4", "#ffe0c0", "#6a6cc4", "#c86a9c", "#ffe9ee",
            ],
        },
        Palette {
            name: "jade",
            colours: [
                "#021a14", "#a9cfc0", "#f6ffe8", "#1f9a72", "#5fc49a", "#eafff2",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "cracks",
            title: "Cracks",
            hint: "How many there are",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "bubbles",
            title: "Bubbles",
            hint: "How many are caught in the ice",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "clear",
            title: "Clearness",
            hint: "How deep you can see into it",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "snow",
            title: "Snow",
            hint: "How much snow or frost lies on it",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Lake {
    eye: Eye,
    cols: Colours,
    sheet: i32,
    sun: V3,
    cracks: f32,
    bubbles: f32,
    clear: f32,
    snow: f32,
    down: bool,
}

struct Frost {
    cols: Colours,
    ferns: Strokes,
    lamps: Vec<(f32, f32, f32, V3)>,
    snow: f32,
    clear: f32,
    cracks: f32,
    sheet: i32,
}

struct Cave {
    eye: Eye,
    cols: Colours,
    sheet: i32,
    /// The ways out to daylight: direction and bend.
    ways: Vec<(V3, V3)>,
    clear: f32,
    snow: f32,
    cracks: f32,
    bubbles: f32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [cracks, bubbles, clear, snow] = b.sliders;
    let sheet = b.sheet();
    match b.style {
        2 => frost(b, sheet),
        3 => {
            let side = b.side();
            let tan = 0.62;
            let mut ways = Vec::new();
            let sides: &[f32] = if b.wide > 2.5 { &[-1.0, 1.0] } else { &[1.0] };
            for s in sides {
                let (sn, cs) = sin_cos(b.spot(side * s) * tan);
                let aim = v3(sn, b.uniform(0.02, 0.12), cs).unit();
                ways.push((
                    aim,
                    v3(b.side() * b.uniform(0.2, 0.5), b.uniform(0.0, 0.2), 0.0),
                ));
            }
            Box::new(Cave {
                eye: Eye::new(V3::ZERO, v3(0.0, 0.02, 1.0), tan).panorama(),
                cols: b.cols,
                sheet,
                ways,
                clear,
                snow,
                cracks,
                bubbles,
            })
        }
        style => {
            let down = style == 1;
            let eye = if down {
                Eye::new(v3(0.0, 1.5, 0.0), v3(0.0, 0.0, 0.55), 0.50)
            } else {
                Eye::new(v3(0.0, 0.72, 0.0), v3(0.0, 0.72, 1.0), 0.52).panorama()
            };
            let (s, c) = sin_cos(b.spot(1.0) * 0.52 * b.side());
            Box::new(Lake {
                eye,
                cols: b.cols,
                sheet,
                sun: v3(s, b.uniform(0.10, 0.20), c).unit(),
                cracks: if down { 0.75 * cracks } else { cracks },
                bubbles: if down { 1.3 * bubbles } else { 0.45 * bubbles },
                clear,
                snow,
                down,
            })
        }
    }
}

/// The straight ways of cracks, bent a little.
fn bend(x: f32, z: f32, sheet: i32) -> (f32, f32) {
    (
        x + 0.30 * fbm2(x * 0.9, z * 0.9, sheet + 20, 3) + 0.03 * noise2(x * 9.0, z * 9.0, sheet),
        z + 0.30 * fbm2(x * 0.9, z * 0.9, sheet + 30, 3)
            + 0.03 * noise2(x * 9.0, z * 9.0, sheet + 1),
    )
}

impl Lake {
    fn sky(&self, d: V3) -> V3 {
        let c = &self.cols;
        let up = d.y.max(0.0);
        let low = exp(-up * 5.0);
        let near = d.dot(self.sun).max(0.0);
        let sky = c.accent.mix(c.mist, 0.35 + 0.65 * low) * (0.55 + 0.55 * low);
        let veil = fbm2(
            d.x * 3.0 / (up + 0.25),
            5.0 / (up + 0.25),
            self.sheet + 60,
            4,
        );
        sky + c.mist * (0.20 * smooth(0.0, 0.6, veil) * up.min(0.3) * 3.0)
            + c.light * (0.55 * pow(near, 7.0) * low + 0.5 * pow(near, 120.0))
    }

    /// Snowy hills along the horizon; `None` above them.
    fn hills(&self, d: V3) -> Option<V3> {
        let c = &self.cols;
        let a = super::maths::atan2(d.x, d.z);
        for (k, (high, fine)) in [(0.040f32, 3.0f32), (0.085, 1.7)].into_iter().enumerate() {
            let s = self.sheet + 70 + 5 * k as i32;
            let ridge = |a: f32| {
                let n = fbm2(a * fine, 0.3, s, 6);
                high * (0.62 + 0.75 * n + 0.25 * (1.0 - noise2(a * fine * 4.0, 1.0, s + 9).abs()))
            };
            let top = ridge(a);
            if d.y < top {
                let slope = (ridge(a + 0.006) - ridge(a - 0.006)) / 0.012;
                let down = (top - d.y) / high;
                let face = fbm2(a * 60.0, d.y * 200.0 + a * 24.0, s + 3, 4);
                let sunny = smooth(
                    -0.5,
                    0.6,
                    slope * if self.sun.x > d.x { 1.0 } else { -1.0 } * 1.6 + face,
                );
                let snow = c.extra.mix(c.mist, 0.4) * (0.22 + 0.55 * sunny);
                let rock = c.deep.mix(c.accent, 0.3);
                let land = rock.mix(snow, smooth(1.05, 0.35, down + 0.5 * face) * 0.85 + 0.1);
                let haze = [0.42, 0.66][k] + 0.25 * smooth(0.3, 1.0, down);
                return Some(land.mix(self.sky(v3(d.x, 0.02, d.z).unit()), haze.min(0.92)));
            }
        }
        None
    }

    /// Down through the ice from `p`, along `d` inside it.
    fn inside(&self, p: V3, d: V3, px: f32) -> V3 {
        let c = &self.cols;
        let reach = 1.1 * self.clear;
        let slant = 1.0 / (-d.y).max(0.2);
        // What the ice itself scatters back, the more the deeper it goes.
        let cloud = 0.5 + 0.5 * fbm2(p.x * 0.7, p.z * 0.7, self.sheet + 40, 4);
        let mut out = c.deep * 0.30 + c.main * (0.055 + 0.17 * cloud) * (0.6 + 0.4 / self.clear);
        let light = c.light.mix(c.extra, 0.6);
        // Sheets of cracks, the finer the shallower. A ray crosses one
        // where the cell it is in changes on the way down.
        let mut veil = 0.0f32;
        for (k, (size, deep, much)) in [
            (2.3f32, 0.85f32, 0.55f32),
            (0.95, 0.42, 0.50),
            (0.34, 0.12, 0.38),
        ]
        .into_iter()
        .enumerate()
        {
            let s = self.sheet + 100 + 50 * k as i32;
            let deep = deep * self.clear.sqrt();
            let q = p + d * (deep * slant);
            // They lean, each its own way.
            let lean = 0.22 * deep;
            let (ax, az) = bend(p.x, p.z, s);
            let (bx, bz) = bend(q.x + lean, q.z - lean * 0.6, s);
            let (a, b) = (
                cell(ax / size, az / size, s, 0.95),
                cell(bx / size, bz / size, s, 0.95),
            );
            if a.at == b.at {
                continue;
            }
            let share = [0.80, 0.60, 0.40][k] * self.cracks;
            let border = a.own + b.own;
            if border - border.floor() > share {
                continue;
            }
            let to = |x: f32, z: f32| {
                let (x, z) = (x / size, z / size);
                let (u, v) = (x - a.at.0, z - a.at.1);
                let (m, n) = (x - b.at.0, z - b.at.1);
                u * u + v * v - m * m - n * n
            };
            let (f, g) = (to(ax, az), to(bx, bz));
            let t = (f / (f - g)).clamp(0.0, 1.0);
            // Its face: cloudy in places, with curved lines where it grew.
            let at = p + d * (t * deep * slant);
            let face = fbm(v3(at.x * 3.0, at.y * 5.0, at.z * 3.0), 4);
            let grown = noise(v3(at.x * 7.0, at.y * 60.0 + face * 5.0, at.z * 7.0));
            let glow = smooth(-0.55, 0.65, face + 0.25 * grown) * exp(-t * 1.9);
            let glow = glow * smooth(1.0, 0.7, t);
            veil += much * glow * (1.0 - veil).max(0.0);
        }
        out = out.mix(light.mix(c.main, 0.45) * 0.62, veil.min(0.85));
        // Bubbles in stacks: flat discs, one under the other.
        if self.bubbles > 0.0 {
            let mut cover = 0.0f32;
            for k in 0..9u8 {
                let deep = (0.03 + 0.085 * f32::from(k)) * self.clear.sqrt();
                let q = p + d * (deep * slant);
                for (size, share, n) in [(0.40f32, 0.75f32, 0), (0.17, 0.55, 1), (0.075, 0.30, 2)] {
                    let s = self.sheet + 400 + n;
                    let place = smooth(-0.35, 0.45, noise2(q.x * 0.9, q.z * 0.9, s + 10));
                    let cl = cell(q.x / size, q.z / size, s, 0.55);
                    let i = (cl.own * 9973.0) as i32;
                    if cl.own > share * place * self.bubbles || hash(i, i32::from(k), s) > 0.72 {
                        continue;
                    }
                    let wide = 0.14 + 0.26 * hash(i, i32::from(k), s + 1);
                    let wob = 1.0 + 0.12 * noise2(q.x / size * 5.0, q.z / size * 5.0, i);
                    let r = cl.far * wob - wide;
                    let soft = px / size + 0.012;
                    let disc = smooth(soft, -soft, r);
                    if disc <= 0.0 {
                        continue;
                    }
                    let rim = smooth(-0.10, 0.0, r);
                    let shine = 0.42 + 0.50 * rim + 0.16 * (cl.at.0 * size - q.x) / (wide * size);
                    let fade = exp(-deep * 2.1 / self.clear.sqrt());
                    let white = light.mix(c.main, 1.0 - fade) * (shine * (0.15 + 0.85 * fade));
                    let on = disc * (0.42 + 0.45 * rim) * (1.0 - cover);
                    out = out.mix(white, on);
                    cover += on * 0.55;
                }
            }
        }
        out.mix(
            c.deep.mix(c.main, 0.25) * 0.5,
            smooth(0.0, 3.0, reach * 0.4) * 0.15,
        )
    }
}

impl Stage for Lake {
    fn look(&self) -> Look {
        Look {
            exposure: if self.down { 1.75 } else { 1.35 },
            contrast: 1.38,
            colour: 1.22,
            bloom: 0.10,
            edges: 0.40,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        // The view is moved down, not tilted, so the horizon stays straight.
        let ray = self.eye.ray(x, if self.down { y } else { y - 0.40 });
        let d = ray.d;
        if d.y > -0.002 {
            let sky = self.sky(d) + c.light * (12.0 * orb(d, self.sun, 0.017));
            return self.hills(d).unwrap_or(sky).into();
        }
        let t = -ray.o.y / d.y;
        let p = ray.at(t);
        let wide = px * self.eye.tan * t;
        let seen = smooth(0.05, 0.004, wide);
        // The surface: nearly flat, scratched.
        let e = 0.02f32.max(wide * 2.0);
        let rise = |x: f32, z: f32| {
            0.012 * fbm2(x * 1.6, z * 1.6, self.sheet + 5, 3)
                + 0.0016 * seen * noise2(x * 24.0, z * 24.0, self.sheet + 6)
        };
        let h = rise(p.x, p.z);
        let n = v3(
            (h - rise(p.x + e, p.z)) / e,
            1.0,
            (h - rise(p.x, p.z + e)) / e,
        )
        .unit();
        let cosine = (-d.dot(n)).clamp(0.0, 1.0);
        // Bent towards straight down as light enters.
        let k = 1.0 / 1.31;
        let inner =
            d * k + n * (k * cosine - (1.0 - k * k * (1.0 - cosine * cosine)).max(0.0).sqrt());
        let mut out = self.inside(p, inner.unit(), wide);
        // The cracks where they reach the surface: thin bright lines.
        let light = c.light.mix(c.extra, 0.5);
        for (k, size) in [2.3f32, 0.95, 0.34].into_iter().enumerate() {
            let s = self.sheet + 100 + 50 * k as i32;
            let (u, v) = bend(p.x, p.z, s);
            let cl = cell(u / size, v / size, s, 0.95);
            if cl.border > [0.80, 0.60, 0.40][k] * self.cracks {
                continue;
            }
            let thick =
                [0.011, 0.0055, 0.0022][k] * (0.35 + 1.3 * hash((cl.border * 999.0) as i32, 1, s));
            let thick = thick * (0.7 + 0.6 * noise2(p.x * 11.0, p.z * 11.0, s + 3));
            let line = smooth(thick + wide * 0.8, thick * 0.4 - wide * 0.4, cl.edge * size);
            let line = line * (thick / (thick + wide * 0.5)).min(1.0);
            out = out.mix(light * 0.80, line * 0.85);
        }
        // What it mirrors: the sky, and the sun as a long smear.
        let r = d.mirror(n);
        let r = v3(r.x, r.y.abs().max(0.004), r.z).unit();
        let f = 1.0 - cosine;
        let f = 0.03 + 0.97 * f * f * f * f * f;
        let glint = pow(r.dot(self.sun).max(0.0), 380.0) * 5.0;
        let image = self.hills(r).unwrap_or_else(|| self.sky(r));
        out = out * (1.0 - f) + (image + c.light * glint) * (f * 0.92);
        // Snow blown into streaks, sparkling.
        if self.snow > 0.0 && !self.down {
            let (u, v) = (p.x * 0.55 + p.z * 0.16, p.z * 0.30 - p.x * 0.10);
            let drift = fbm2(u * 1.3, v * 1.3, self.sheet + 80, 5)
                + 0.28 * noise2(u * 14.0, v * 5.0, self.sheet + 85) * seen;
            let edge = 0.62 - 0.36 * self.snow;
            let lie = smooth(edge, edge + 0.30, drift);
            let fine = 0.90 + 0.14 * noise2(p.x * 60.0, p.z * 40.0, self.sheet + 86) * seen;
            let glow = 0.42 + 0.50 * self.sun.y.max(0.0) + 0.35 * smooth(edge, edge + 0.5, drift);
            let white = (c.extra.mix(c.mist, 0.25) * 0.55 + c.light * 0.35) * (glow * fine);
            out = out.mix(white, lie * 0.88);
        }
        if self.down {
            // A dusting of rime, in stars.
            let dust = smooth(
                0.52,
                0.95,
                fbm2(p.x * 1.1, p.z * 1.1, self.sheet + 87, 3) * 0.5
                    + 0.5
                    + 0.40 * fbm2(p.x * 27.0, p.z * 27.0, self.sheet + 88, 4) * seen,
            );
            out = out.mix(light * 0.62, (dust * 0.42 * self.snow).min(0.8));
        }
        let far = if self.down {
            0.0
        } else {
            1.0 - exp(-t * 0.020)
        };
        let out = out.mix(self.sky(v3(d.x, 0.01, d.z).unit()), far);
        out.into()
    }
}

/// Ferns growing from the edges and from scratches of a window.
fn frost(b: &mut Brief, sheet: i32) -> Box<dyn Stage> {
    let [cracks, bubbles, clear, snow] = b.sliders;
    let wide = b.wide;
    let mut all: Vec<Stroke> = Vec::new();
    let many = (13.0 * (wide + 1.0) * (0.35 + 0.65 * snow)).round() as usize;
    for _ in 0..many {
        // Most start low, some at the sides and the top.
        let pick = b.rng.random();
        let (mut at, mut way) = if pick < 0.72 {
            (
                (b.uniform(-wide, wide), -1.08),
                PI * 0.5 + b.uniform(-0.75, 0.75),
            )
        } else if pick < 0.90 {
            let s = b.side();
            (
                (s * (wide + 0.05), b.uniform(-1.0, 0.7)),
                if s > 0.0 { PI } else { 0.0 } + b.uniform(-0.6, 0.6),
            )
        } else {
            (
                (b.uniform(-wide, wide), 1.06),
                -PI * 0.5 + b.uniform(-0.7, 0.7),
            )
        };
        let long = b.uniform(0.40, 1.70) * (0.55 + 0.45 * snow.min(1.4));
        let curl = b.uniform(-1.5, 1.5);
        let steps = (long * 26.0) as usize + 8;
        let step = long / steps as f32;
        let leaf = b.uniform(0.13, 0.36) * long.min(1.0);
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            way += curl * step * (0.3 + 2.2 * t);
            let (s, c) = sin_cos(way);
            let to = (at.0 + c * step, at.1 + s * step);
            let thick = 0.0050 * (1.0 - 0.8 * t);
            all.push(Stroke {
                a: at,
                b: to,
                ra: thick,
                rb: thick * 0.97,
                tag: 1.0,
            });
            for side in [-1.0f32, 1.0] {
                let long = leaf
                    * pow((1.0 - t).max(0.0), 0.75)
                    * smooth(-0.05, 0.16, t)
                    * b.uniform(0.72, 1.1);
                feather(
                    &mut all,
                    to,
                    way + side * 0.80,
                    -side * 0.35,
                    long,
                    thick * 0.6,
                    2,
                    b,
                );
            }
            at = to;
        }
    }
    let mut lamps = Vec::new();
    for _ in 0..(5.0 * (wide + 1.0) * (0.3 + bubbles * 0.7)) as usize {
        let k = b.rng.choice_index(4);
        lamps.push((
            b.uniform(-wide, wide),
            b.uniform(-0.75, 0.35),
            b.uniform(0.05, 0.13),
            b.cols.turn(k) * b.uniform(0.5, 1.5),
        ));
    }
    Box::new(Frost {
        cols: b.cols,
        ferns: Strokes::new(all, 0.012, 0.02),
        lamps,
        snow,
        clear,
        cracks,
        sheet,
    })
}

/// A side branch, with smaller ones on it.
#[allow(clippy::too_many_arguments)]
fn feather(
    all: &mut Vec<Stroke>,
    from: (f32, f32),
    mut way: f32,
    curl: f32,
    long: f32,
    thick: f32,
    depth: u32,
    b: &mut Brief,
) {
    if long < 0.007 {
        return;
    }
    let steps = ((long / 0.013) as usize).clamp(1, 12);
    let step = long / steps as f32;
    let mut at = from;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        way += curl * step * 3.0;
        let (s, c) = sin_cos(way);
        let to = (at.0 + c * step, at.1 + s * step);
        let r = thick * (1.0 - 0.75 * t);
        all.push(Stroke {
            a: at,
            b: to,
            ra: r,
            rb: r * 0.8,
            tag: 0.5 + 0.25 * depth as f32,
        });
        if depth > 1 {
            for side in [-1.0f32, 1.0] {
                let long = long * 0.30 * (1.0 - t) * b.uniform(0.6, 1.1);
                feather(
                    all,
                    to,
                    way + side * 0.95,
                    0.0,
                    long,
                    thick * 0.6,
                    depth - 1,
                    b,
                );
            }
        }
        at = to;
    }
}

impl Stage for Frost {
    fn look(&self) -> Look {
        Look {
            exposure: 1.25,
            contrast: 1.30,
            colour: 1.25,
            bloom: 0.14,
            edges: 0.40,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        // Outside: a dim morning, lamps far out of focus.
        let up = y * 0.5 + 0.5;
        let cloud = fbm2(x * 0.6, y * 0.9, self.sheet, 3);
        let mut out = c.accent.mix(
            c.mist,
            smooth(0.75, 0.25, (up - 0.42).abs() * 1.4 + 0.25 * cloud),
        ) * (0.05 + 0.12 * smooth(0.9, 0.0, (up - 0.42).abs()));
        out = out.mix(c.deep, smooth(0.36, 0.10, up + 0.06 * cloud) * 0.75);
        out += c.light.mix(c.accent, 0.35) * (0.20 * exp(-(y + 0.12) * (y + 0.12) * 14.0));
        for &(u, v, r, col) in &self.lamps {
            let (p, q) = (x - u, y - v);
            let far = (p * p + q * q).sqrt();
            if far < r * 1.2 {
                let rim = 0.75 + 0.5 * smooth(r * 0.7, r, far);
                out += col.mix(c.light, 0.25) * (0.55 * rim * smooth(r * 1.08, r * 0.94, far));
            }
        }
        // The glass fogs up between the ferns.
        let (mut thick, mut slope, mut fog) = (0.0f32, 0.0f32, 0.0f32);
        for s in self.ferns.near(x, y) {
            let (d, along) = s.to(x, y);
            let line = smooth(px * 0.7, -px * 0.7, d) * ((s.ra + px * 0.2) / (s.ra + px * 0.8));
            if line * s.tag > thick {
                thick = line * s.tag;
                let (u, v) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
                let side = (x - s.a.0) * v - (y - s.a.1) * u;
                slope = if side > 0.0 { 1.0 } else { -1.0 } * (0.6 + 0.4 * along);
            }
            fog = fog.max(smooth(0.012, 0.0, d));
        }
        let breath = 0.5 + 0.5 * fbm2(x * 2.2, y * 2.2, self.sheet + 7, 5);
        let low = smooth(0.9, -1.0, y + 0.5 * (breath - 0.5));
        let grain = 0.5 + 0.5 * noise2(x * 190.0, y * 190.0, self.sheet + 8);
        let haze = (0.03 + 0.20 * low * breath) * self.snow / self.clear.max(0.5) + 0.10 * fog;
        let white = c.extra * 0.42 + c.light * 0.20;
        out = out.mix(
            white * (0.40 + 0.35 * low),
            (haze * (0.78 + 0.35 * grain)).clamp(0.0, 0.85),
        );
        // Fine cracks between the crystals.
        let (u, v) = bend(x * 1.6, y * 1.6, self.sheet + 11);
        let cl = cell(u * 1.6, v * 1.6, self.sheet + 11, 0.95);
        let fine = smooth(0.006 + px * 2.6, 0.0, cl.edge)
            * self.cracks
            * 0.22
            * low
            * f32::from(u8::from(cl.border < 0.5));
        out = out.mix(white * 1.5, fine.min(0.6));
        // Lit from behind, one side of every needle brighter.
        let glow = 0.75 + 0.65 * exp(-(y + 0.2) * (y + 0.2) * 3.0);
        let crystal = (white * (1.35 + 0.95 * slope) + c.light * (0.35 * thick)) * glow;
        out.mix(crystal, (thick * 0.92).min(1.0)).into()
    }
}

impl Cave {
    /// How far the ice is from `p`; the cave is a hall around the origin
    /// with a tunnel for every way out.
    fn field(&self, p: V3, fine: bool) -> f32 {
        let mut open = 9.0f32;
        for (aim, bend) in &self.ways {
            let along = p.dot(*aim).max(0.0);
            let k = along * along * 0.030;
            let axis = *aim * along + *bend * k;
            let q = p - axis;
            let r = v3(q.x, q.y * 1.12, q.z).len();
            let wide = 1.55 - 0.055 * along.min(9.0);
            open = smin(open, r - wide, 0.5);
        }
        let big = 0.42 * fbm(p * 0.62 + V3::all((self.sheet % 97) as f32), 2);
        let mut d = -(open + big);
        // A flat floor of ice.
        d = smin(d, p.y + 0.92, 0.30);
        if fine {
            d -= self.scallops(p);
        }
        d
    }

    /// The hollows wind and water leave, sharp between.
    fn scallops(&self, p: V3) -> f32 {
        let q = v3(p.x + 0.3 * noise(p * 0.9), p.y * 1.25, p.z * 0.8);
        // Two flat cuts through the same pattern, blended by which way the
        // wall faces, would show a seam; cells in space do not.
        let cup = |q: V3, s: i32| {
            let (i, j, l) = (q.x.floor(), q.y.floor(), q.z.floor());
            let mut best = 9.0f32;
            for a in -1i8..=1 {
                for b in -1i8..=1 {
                    for c in -1i8..=1 {
                        let (u, v, w) = (i + f32::from(a), j + f32::from(b), l + f32::from(c));
                        let (iu, iv, iw) = (u as i32, v as i32, w as i32 + s);
                        let at = v3(
                            u + 0.15 + 0.7 * hash(iu, iv, iw),
                            v + 0.15 + 0.7 * hash(iu + 31, iv, iw),
                            w + 0.15 + 0.7 * hash(iu, iv + 57, iw),
                        );
                        let e = q - at;
                        best = best.min(e.dot(e));
                    }
                }
            }
            best
        };
        0.24 * cup(q * 1.35, self.sheet % 5000).min(1.0)
    }
}

impl Stage for Cave {
    fn look(&self) -> Look {
        Look {
            exposure: 1.5,
            contrast: 1.35,
            colour: 1.25,
            bloom: 0.20,
            edges: 0.40,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let ray = self.eye.ray(x, y);
        let walk = Walk {
            from: 0.05,
            to: 15.0,
            steps: 80,
            pace: 0.8,
            near: 0.0012f32.max(px * 0.4),
        };
        let day = |d: V3| {
            let near = self.ways.iter().map(|w| w.0.dot(d)).fold(-1.0f32, f32::max);
            c.light * (1.9 + 1.6 * pow(near.max(0.0), 40.0)) + c.mist * 0.8
        };
        let wall = |ray: Ray| -> Option<(V3, V3, f32)> {
            let t = march(ray, walk, |p| self.field(p, true))?;
            let p = ray.at(t);
            let n = normal(p, 0.012 + 0.002 * t, |p| self.field(p, true));
            Some((p, n, t))
        };
        let shade = |p: V3, n: V3, t: f32, ray: Ray| -> V3 {
            // How near the daylight is.
            let out = self.ways.iter().map(|w| w.0.dot(p)).fold(0.0f32, f32::max);
            let near = smooth(0.0, 13.0, out);
            let to = self
                .ways
                .iter()
                .map(|w| (w.0 * 13.0 + w.1 * 4.0 - p).unit())
                .max_by(|a, b| n.dot(*a).total_cmp(&n.dot(*b)))
                .unwrap_or(V3::UP);
            // Light that has gone through ice turns blue, then dark.
            let thick = 0.5 + 0.5 * fbm(p * 0.55 + V3::all(9.0), 3);
            let thick = (thick * 1.5 + 0.35 * n.y.min(0.0)).clamp(0.0, 1.4) / self.clear.sqrt();
            let through = c.light.mix(c.extra, 0.6) * exp(-3.4 * thick)
                + c.accent * (0.95 * exp(-1.5 * thick))
                + c.main * (0.80 * exp(-0.55 * thick));
            let above = smooth(-0.7, 0.9, p.y);
            let side = 0.5 + 0.5 * n.dot(to);
            let side = 0.30 + 0.95 * side * side;
            let mut col = through * ((0.12 + 0.55 * above + 0.95 * near * near) * side);
            let open = open_sky(p, n, 0.35, |p| self.field(p, true));
            col *= 0.12 + 0.88 * open * open;
            // Layers of old dust, and bubbles frozen into bands.
            let band = noise(v3(p.x * 0.7, p.y * 6.0 + 2.0 * noise(p * 0.8), p.z * 0.7));
            col *= 1.0 - 0.35 * self.bubbles.min(1.6) * smooth(0.25, 0.7, band);
            // Old cracks, healed white.
            let q = p + v3(noise(p * 1.1), noise(p * 1.1 + V3::all(5.0)), 0.0) * 0.5;
            let vein = fbm(v3(q.x * 0.8, q.y * 0.8, q.z * 0.45) + V3::all(31.0), 3).abs();
            let line = smooth(0.012 * self.cracks + px * t * 0.5, 0.0, vein);
            col = col.mix(
                c.extra * (0.35 + 0.8 * near),
                line * 0.16 * self.cracks.min(2.0),
            );
            let gloss = pow((ray.d.mirror(n)).dot(to).max(0.0), 40.0);
            col += c.light * (n.dot(to).max(0.0) * 0.45 * near + gloss * (0.25 + 1.6 * near));
            // Snow blown in over the floor.
            let lie = smooth(0.72, 0.95, n.y)
                * smooth(
                    1.02 - 0.45 * self.snow,
                    1.25 - 0.45 * self.snow,
                    0.5 + 0.5 * fbm2(p.x * 1.4, p.z * 1.4, self.sheet + 3, 4) + 0.35 * near,
                );
            col.mix((c.extra * 0.4 + c.light * 0.45) * (0.20 + 0.9 * near), lie)
        };
        let Some((p, n, t)) = wall(ray) else {
            return day(ray.d).into();
        };
        let mut out = shade(p, n, t, ray);
        // The floor shines like wet glass.
        let k = 1.0 - (-ray.d.dot(n)).clamp(0.0, 1.0);
        let f = 0.03 + 0.80 * k * k * k * k * k;
        if n.y > 0.7 && p.y < -0.6 {
            let rn = v3(n.x * 0.35, 1.0, n.z * 0.35).unit();
            let back = Ray {
                o: p + n * 0.03,
                d: ray.d.mirror(rn),
            };
            let seen = match wall(back) {
                Some((q, m, s)) => shade(q, m, s, back),
                None => day(back.d),
            };
            out = out.mix(seen, (f + 0.12).min(0.8));
        } else {
            out += c.accent.mix(c.light, 0.4) * (f * 0.25);
        }
        let haze = 1.0 - exp(-mix(0.010, 0.05, smooth(4.0, 13.0, t)) * t);
        out.mix(day(ray.d) * 0.75, haze).into()
    }
}
