//! Silk: folds of draped cloth, seen from close by.

use super::light::Skin;
use super::maths::{V3, exp, fbm2, hash, mix, noise2, pow, sin, sin_cos, smooth, turn, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::PI;

pub(super) static SET: Set = Set {
    id: "silk",
    title: "Silk",
    about: "Folds of draped cloth filling the picture, in one soft light",
    style_hint: "What the cloth is",
    styles: &[
        Style {
            name: "satin",
            about: "smooth and glossy, long lights running along the folds",
        },
        Style {
            name: "velvet",
            about: "dark where it faces you, bright along its edges",
        },
        Style {
            name: "linen",
            about: "so close that every thread shows",
        },
        Style {
            name: "foil",
            about: "liquid metal, mirroring coloured lamps",
        },
    ],
    palettes: &[
        Palette {
            name: "champagne",
            colours: [
                "#2a1c14", "#b8a08a", "#fff4e2", "#d9b48a", "#c98a6a", "#f2dcc0",
            ],
        },
        Palette {
            name: "emerald",
            colours: [
                "#03140f", "#2f6f66", "#f2ffe6", "#0f8a5a", "#1fb8a0", "#c8b45a",
            ],
        },
        Palette {
            name: "crimson",
            colours: [
                "#16040a", "#6a3a5a", "#ffe9dc", "#b3122e", "#e0483a", "#6a1a7a",
            ],
        },
        Palette {
            name: "pearl",
            colours: [
                "#3a3f4c", "#a8b4c8", "#ffffff", "#e6e2e4", "#c4cfe6", "#f0c8c4",
            ],
        },
        Palette {
            name: "sapphire",
            colours: [
                "#04060f", "#33508c", "#e6f0ff", "#1c3a8e", "#5a3ab0", "#2fa0c8",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "folds",
            title: "Folds",
            hint: "How large they are; small is crumpled",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "sheen",
            title: "Sheen",
            hint: "How much it shines",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "depth",
            title: "Depth",
            hint: "How high the folds stand",
            min: 0.4,
            max: 1.8,
        },
        Slider {
            key: "angle",
            title: "Low Light",
            hint: "How low the light comes in; low draws longer shadows",
            min: 0.4,
            max: 1.6,
        },
    ],
    switch: None,
    build,
};

struct Cloth {
    style: usize,
    cols: Colours,
    sheet: i32,
    fine: f32,
    sheen: f32,
    deep: f32,
    light: V3,
    /// The way the folds run, and those that cross them.
    ways: [(f32, f32); 2],
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [folds, sheen, depth, angle] = b.sliders;
    let way = b.side() * b.uniform(0.35, 1.05);
    let other = way + b.side() * b.uniform(0.35, 0.65);
    let (s, c) = sin_cos(way + PI * 0.5 + b.uniform(-0.5, 0.5));
    let high = 0.62 / angle;
    Box::new(Cloth {
        style: b.style,
        cols: b.cols,
        sheet: b.sheet(),
        fine: if b.style == 2 { 0.62 } else { 1.0 } / folds,
        sheen,
        deep: depth * folds * if b.style == 2 { 0.75 } else { 1.0 },
        light: v3(-c.abs(), s, high).unit(),
        ways: [sin_cos(way), sin_cos(other)],
    })
}

impl Cloth {
    /// Folds along one way: round on top, creased between.
    fn folds(&self, x: f32, y: f32, n: usize) -> f32 {
        let sheet = self.sheet + 100 * n as i32;
        let (v, u) = turn((x, y), self.ways[n]);
        let v = v + 0.75 * fbm2(u * 0.38, v * 0.30, sheet, 3);
        let mut h = 0.0;
        for (i, (f, a)) in [(0.62f32, 0.52f32), (1.45, 0.20), (3.3, 0.055)]
            .into_iter()
            .enumerate()
        {
            let k = sheet + 10 * i as i32;
            let t = v * f + 0.7 * noise2(u * f * 0.24, v * f * 0.45, k + 11);
            let r = sin(t * PI);
            let r = (r * r + 0.012).sqrt();
            // A fold comes up somewhere and dies down again.
            let alive = smooth(-0.75, 0.25, noise2(u * f * 0.30 + 7.0, t * 0.36, k + 12));
            h += a * r * (0.25 + 0.75 * alive);
        }
        h
    }

    fn height(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x * self.fine, y * self.fine);
        let low = 0.12 * noise2(x * 0.5, y * 0.5, self.sheet + 3);
        // Here one way wins, there the other; between them folds meet.
        let which = smooth(-0.25, 0.45, noise2(x * 0.55, y * 0.55, self.sheet + 4));
        mix(self.folds(x, y, 0), self.folds(x, y, 1), which) + low
    }

    /// The lamps around, for the foil.
    fn room(&self, d: V3) -> V3 {
        let c = &self.cols;
        let a = d.x * 1.9 + d.y * 0.9;
        let b = d.y * 1.7 - d.x * 0.5;
        let key = pow(d.dot(self.light).max(0.0), 26.0) * 7.0;
        let band = exp(-(a - 0.95) * (a - 0.95) * 9.0) * 1.1;
        c.deep * 0.5
            + c.main * (0.95 * smooth(-0.2, 1.0, b))
            + c.accent * (0.95 * smooth(0.0, 1.2, -a))
            + c.extra * (0.85 * smooth(0.1, 1.1, -b))
            + c.light * (key + band)
    }

    /// The threads: how high they stand here, and which one it is.
    fn weave(&self, x: f32, y: f32, period: f32) -> (f32, f32, f32) {
        let (u, v) = turn((x, y), self.ways[0]);
        let (u, v) = (u / period, v / period);
        let (i, j) = (u.floor(), v.floor());
        let (a, b) = (u - i - 0.5, v - j - 0.5);
        let over = (i as i32 + j as i32).rem_euclid(2) == 0;
        let (across, along, id) = if over { (a, b, i) } else { (b, a, j + 5000.0) };
        let round = (1.0 - 3.4 * across * across).max(0.0);
        let hump = 1.0 - 1.6 * along * along;
        (
            round * hump,
            hash(id as i32, i32::from(over), 5),
            across * if over { 1.0 } else { -1.0 },
        )
    }
}

impl Stage for Cloth {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                1 => 1.5,
                3 => 0.95,
                _ => 1.15,
            },
            contrast: 1.35,
            colour: 1.12,
            bloom: if self.style == 3 { 0.10 } else { 0.06 },
            edges: 0.30,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let here = self.height(x, y);
        let e = (px * 1.2).max(0.004);
        let (dx, dy) = (
            (self.height(x + e, y) - here) / e,
            (self.height(x, y + e) - here) / e,
        );
        let k = self.deep;
        let mut n = v3(-dx * k, -dy * k, 1.0).unit();
        let l = self.light;
        let flat = (l.x * l.x + l.y * l.y).sqrt();
        // The way to the light over the cloth: what stands in it, and how
        // deep this place lies.
        let (mut block, mut around) = (0.0f32, 0.0);
        for (i, far) in [0.05f32, 0.12, 0.24, 0.42].into_iter().enumerate() {
            let q = (x + l.x / flat * far, y + l.y / flat * far);
            let rise = (self.height(q.0, q.1) - here) * k;
            block = block.max((rise - far * l.z / flat) / (0.05 + far * 0.35));
            around += rise * [0.4, 0.3, 0.2, 0.1][i] / (0.1 + far);
        }
        for far in [-0.10f32, -0.26] {
            let q = (x + l.x / flat * far, y + l.y / flat * far);
            around += (self.height(q.0, q.1) - here) * k * 0.45 / (0.1 - far);
        }
        let lit = smooth(0.85, -0.15, block);
        let open = (0.92 - 0.55 * around).clamp(0.22, 1.0);
        let v = v3(0.0, 0.0, 1.0);
        let h = (l + v).unit();
        let tone = 0.5 + 0.5 * noise2(x * 0.33, y * 0.33, self.sheet + 8);
        let dye = c.main.mix(c.accent, 0.30 * tone);
        let fill = v3(-l.x, -l.y, 0.7).unit();
        let sky = c.mist * (0.42 * open * (0.35 + 0.65 * n.dot(fill).max(0.0)));
        let out = match self.style {
            1 => {
                // Velvet: its pile hides the light it gets from ahead.
                let edge = pow(1.0 - n.z, 1.15);
                let nap = 0.92 + 0.16 * noise2(x * 90.0, y * 90.0, 4) * smooth(0.012, 0.003, px);
                let soft = n.dot(l).max(0.0) * lit;
                dye * c.light * (soft * 0.42 * nap)
                    + dye.mix(c.light, 0.22) * (edge * (0.25 + 1.5 * lit * self.sheen) * open * nap)
                    + dye * sky * 1.2
            }
            2 => {
                let (up, id, side) = self.weave(x, y, 0.021);
                let seen = smooth(0.021, 0.006, px);
                n = (n + v3(side * 0.9 * seen, side * 0.5 * seen, 0.0)).unit();
                let thread = 1.0 - seen * (0.62 - 0.62 * up);
                let dye = dye * (0.86 + 0.28 * id) * thread;
                dye * c.light * (n.dot(l).max(0.0) * lit * 1.35)
                    + dye * sky * 1.6
                    + c.light * (0.03 * self.sheen * pow(n.dot(h).max(0.0), 12.0) * lit * up)
            }
            3 => {
                let m = (-v).mirror(n);
                let skin = Skin {
                    tint: c.light.mix(c.main, 0.35),
                    rough: 0.15,
                    metal: 1.0,
                };
                self.room(m)
                    * skin.mirror(n.z)
                    * ((0.30 + 0.70 * open) * (0.35 + 0.65 * self.sheen))
                    + c.main * c.light * (0.30 * n.dot(l).max(0.0) * lit)
            }
            _ => {
                // Satin: the threads throw the light sideways, so it runs
                // along the folds.
                let (s, co) = self.ways[0];
                let slope = v3(s, co, 0.0);
                let t = (slope - n * n.dot(slope)).unit();
                let off = t.dot(h);
                let line = (1.0 - off * off).max(0.0).sqrt();
                let gloss = 0.55 * pow(line, 160.0) + 0.22 * pow(line, 22.0);
                let gloss = gloss * smooth(-0.05, 0.45, n.dot(l)) * pow(n.dot(h).max(0.0), 3.0);
                let fine = 1.0
                    + 0.10 * smooth(0.004, 0.0015, px) * noise2(x * 700.0 * co, y * 700.0 * s, 9);
                dye * c.light * (n.dot(l).max(0.0) * lit * 0.95 * fine)
                    + c.light.mix(dye, 0.35) * (gloss * 2.1 * self.sheen * (0.12 + 0.88 * lit))
                    + dye * sky * 1.5
                    + c.extra * (0.05 * pow(1.0 - n.z, 2.0) * open)
            }
        };
        let out = out + c.deep * (0.10 * open);
        out.into()
    }
}
