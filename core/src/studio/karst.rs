//! Karst: towers of rock in the morning mist.

use super::light::{Eye, Ray, Walk, march, mist, normal, open_sky, orb, shadow};
use super::maths::{V3, atan2, exp, fbm, fbm2, mix, noise, noise2, pow, sin_cos, smax, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "karst",
    title: "Karst",
    about: "Towers of rock standing in layers of morning mist",
    style_hint: "The land they stand in",
    styles: &[
        Style {
            name: "river",
            about: "green limestone towers along a quiet river",
        },
        Style {
            name: "mesa",
            about: "banded red tables of rock in the desert",
        },
        Style {
            name: "stacks",
            about: "needles in the surf, the sea around them",
        },
        Style {
            name: "floating",
            about: "mountains that let go of the ground",
        },
    ],
    palettes: &[
        Palette {
            name: "jade",
            colours: [
                "#1a3a44", "#cfe0d4", "#ffe4b8", "#8a9284", "#3f7048", "#ffb070",
            ],
        },
        Palette {
            name: "ink",
            colours: [
                "#23282e", "#d8dad8", "#f4f0e8", "#6d7072", "#3c4442", "#c8c4bc",
            ],
        },
        Palette {
            name: "peach",
            colours: [
                "#3c3560", "#f4c4b0", "#ffd8a8", "#a87468", "#6a6a58", "#ff8a6a",
            ],
        },
        Palette {
            name: "storm",
            colours: [
                "#121c28", "#6d8494", "#e4ecf4", "#59626a", "#32483c", "#9ab8c8",
            ],
        },
        Palette {
            name: "canyon",
            colours: [
                "#2c3a5c", "#e8b890", "#ffd49a", "#b85c34", "#7a7a44", "#ff9a5a",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "mist",
            title: "Mist",
            hint: "From a clear morning to peaks over a white sea",
            min: 0.0,
            max: 2.5,
        },
        Slider {
            key: "height",
            title: "Height",
            hint: "How tall the towers are",
            min: 0.5,
            max: 1.8,
        },
        Slider {
            key: "sun",
            title: "Sun Height",
            hint: "How high the light stands",
            min: 0.4,
            max: 3.0,
        },
        Slider {
            key: "green",
            title: "Growth",
            hint: "How much grows on the rock",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Tower {
    x: f32,
    z: f32,
    /// Its height at the foot; above 0 only when it floats.
    foot: f32,
    wide: f32,
    high: f32,
    /// How far it hangs down below its foot.
    hang: f32,
    drift: V3,
}

struct Land {
    eye: Eye,
    towers: Vec<Tower>,
    style: usize,
    sun: V3,
    cols: Colours,
    mist: f32,
    green: f32,
    sheet: i32,
    birds: Vec<(f32, f32, f32, f32)>,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [mist, height, sun, green] = b.sliders;
    let style = b.style;
    let high = match style {
        2 => 26.0,
        3 => 150.0,
        _ => 70.0,
    };
    let o = v3(0.0, high, 0.0);
    let eye = Eye::new(
        o,
        o + v3(0.0, if style == 3 { 0.03 } else { 0.045 }, 1.0),
        0.30,
    )
    .panorama();
    let half = b.wide * eye.tan;
    let side = b.side();
    let mut towers: Vec<Tower> = Vec::new();
    let count = match style {
        1 => 34.0,
        2 | 3 => 30.0,
        _ => 85.0,
    } * (b.wide / 3.5).clamp(0.45, 1.2);
    let least = if style == 2 { 260.0 } else { 480.0 };
    for i in 0..count as usize {
        let (around, far, tall) = match i {
            0 => (
                b.spot(side) * eye.tan * b.uniform(0.9, 1.1),
                least * 1.35,
                1.0,
            ),
            1 => (
                b.spot(side) * eye.tan * b.uniform(0.75, 0.9) + side * 0.17,
                least * 1.8,
                0.72,
            ),
            2 => (
                b.spot(-side) * eye.tan * b.uniform(0.85, 1.2),
                least * 2.4,
                0.85,
            ),
            _ => {
                let u = b.rng.random() as f32;
                let far = least * (1.6 + 9.0 * u * u.sqrt());
                (b.uniform(-1.1, 1.1) * half, far, b.uniform(0.45, 1.0))
            }
        };
        let (s, c) = sin_cos(around);
        let (x, z) = (s * far, c * far);
        let wide = match style {
            1 => b.uniform(80.0, 170.0),
            2 => b.uniform(16.0, 34.0),
            3 => b.uniform(45.0, 95.0),
            _ => b.uniform(34.0, 72.0),
        } * if i > 12 { 1.2 } else { 1.0 };
        if towers.iter().any(|t| {
            ((t.x - x) * (t.x - x) + (t.z - z) * (t.z - z)).sqrt() < (t.wide + wide) * 0.75
        }) {
            continue;
        }
        let high = match style {
            1 => 210.0,
            2 => 150.0,
            3 => 75.0,
            _ => 300.0,
        } * tall
            * height;
        let foot = if style == 3 {
            150.0 + far * b.uniform(-0.07, 0.17)
        } else {
            0.0
        };
        towers.push(Tower {
            x,
            z,
            foot,
            wide,
            high,
            hang: wide * b.uniform(1.6, 2.6),
            drift: v3(
                b.uniform(0.0, 90.0),
                b.uniform(0.0, 90.0),
                b.uniform(0.0, 90.0),
            ),
        });
    }
    let around = if b.rng.random() < 0.5 {
        b.spot(-side) * eye.tan
    } else {
        -side * b.uniform(1.2, 1.8)
    };
    let (s, c) = sin_cos(around);
    let sun = v3(s, b.uniform(0.13, 0.20) * sun, c).unit();
    // A few birds, not far from the first tower.
    let (bx, by) = (
        b.spot(side) - side * b.uniform(0.5, 0.75),
        b.uniform(0.25, 0.6),
    );
    let birds = (0..b.rng.randint(4, 9))
        .map(|_| {
            (
                bx + b.uniform(-0.16, 0.16),
                by + b.uniform(-0.10, 0.10),
                b.uniform(0.007, 0.013),
                b.uniform(-0.3, 0.6),
            )
        })
        .collect();
    Box::new(Land {
        eye,
        towers,
        style,
        sun,
        cols: b.cols,
        mist,
        green,
        sheet: b.sheet(),
        birds,
    })
}

struct Near {
    at: [u8; 20],
    n: usize,
}

impl Tower {
    fn field(&self, p: V3, style: usize, fine: bool) -> f32 {
        let q = v3(p.x - self.x, p.y - self.foot, p.z - self.z);
        let r = (q.x * q.x + q.z * q.z).sqrt();
        let up = q.y >= 0.0;
        if style == 1 {
            return self.table(q, r, fine);
        }
        let (h, wide, sharp, slope) = if up {
            let h = q.y / self.high;
            let (lean, sharp) = if style == 3 {
                (1.0, 2.0f32)
            } else {
                (1.12 - 0.42 * h.min(1.0), 5.0)
            };
            (h, self.wide * lean, sharp, sharp / self.high)
        } else {
            let h = -q.y / self.hang;
            (
                h,
                self.wide * (1.0 - 0.45 * h.min(1.0)),
                1.6,
                1.6 / self.hang,
            )
        };
        let rise = pow(h.min(3.0), sharp);
        let f = (r / wide) * (r / wide) + rise - 1.0;
        let g = 2.0 * r / (wide * wide);
        let k = if h > 1e-3 { rise / h * slope } else { 0.0 };
        let d = f / (g * g + k * k).sqrt().max(0.5 / wide);
        if d > self.wide * 0.45 {
            return d - self.wide * 0.32;
        }
        let s = q + self.drift;
        // Large lobes, flutes down the sides, then cracks.
        let w = self.wide;
        let lobes = noise(v3(s.x, s.y * 0.35, s.z) * (1.3 / w)) * w * 0.26;
        let flutes = noise(v3(s.x, s.y * 0.13, s.z) * (4.2 / w)) * w * 0.13;
        let mut d = d - lobes - flutes;
        if fine && d < w * 0.3 {
            d -= fbm(v3(s.x, s.y * 0.45, s.z) * (11.0 / w), 3) * w * 0.075;
        }
        d
    }
}

impl Tower {
    /// A table of rock: a cliff over a slope of rubble, level on top.
    fn table(&self, q: V3, r: f32, fine: bool) -> f32 {
        let w = self.wide;
        let h = (q.y / self.high).clamp(0.0, 1.2);
        let foot = (0.52 - h).max(0.0);
        let edge = w * (1.0 + 0.10 * (1.0 - h) + 1.5 * foot * foot);
        let side = (r - edge) * mix(1.0, 0.70, (foot * 3.0).min(1.0));
        let top = q.y - self.high;
        let far = side.max(top);
        if far > w * 0.5 {
            return far - w * 0.34;
        }
        let s = q + self.drift;
        let lobes = noise(v3(s.x, s.y * 0.25, s.z) * (1.5 / w)) * w * 0.26
            + noise(v3(s.x, s.y * 0.1, s.z) * (4.6 / w)) * w * 0.07 * smooth(0.35, 0.55, h);
        // Harder and softer layers.
        let layers = noise2(q.y * 0.10, 0.5, self.drift.x as i32) * 3.2;
        let mut d = smax(side - lobes - layers, top - 2.0 * noise(s * 0.02), 3.0);
        if fine && d < w * 0.2 {
            d -= fbm(v3(s.x, s.y * 0.5, s.z) * (13.0 / w), 3) * w * 0.035;
        }
        d
    }
}

impl Land {
    fn near(&self, ray: Ray, to: f32) -> Near {
        let mut near = Near { at: [0; 20], n: 0 };
        let flat = (ray.d.x * ray.d.x + ray.d.z * ray.d.z).sqrt().max(1e-6);
        let (dx, dz) = (ray.d.x / flat, ray.d.z / flat);
        for (i, t) in self.towers.iter().enumerate() {
            let (x, z) = (t.x - ray.o.x, t.z - ray.o.z);
            let along = x * dx + z * dz;
            let reach = t.wide * if self.style == 1 { 2.0 } else { 1.75 };
            if along < -reach || along - reach > to * flat {
                continue;
            }
            let off = (x * dz - z * dx).abs();
            if off > reach {
                continue;
            }
            // Over it, or under one that floats.
            let y = |a: f32| ray.o.y + ray.d.y / flat * a;
            let (a, b) = (y((along - reach).max(0.0)), y(along + reach));
            let low = if t.foot > 0.0 {
                t.foot - t.hang * 1.25
            } else {
                -9.0
            };
            if a.min(b) > t.foot + t.high * 1.2 || a.max(b) < low {
                continue;
            }
            if near.n < near.at.len() {
                near.at[near.n] = i as u8;
                near.n += 1;
            }
        }
        near
    }

    fn rock(&self, near: &Near, p: V3, fine: bool) -> f32 {
        let mut d = 200.0f32;
        for &i in &near.at[..near.n] {
            d = d.min(self.towers[usize::from(i)].field(p, self.style, fine));
        }
        d
    }

    /// Low wooded land, or desert floor; nothing but sea or air elsewhere.
    fn ground(&self, x: f32, z: f32) -> f32 {
        match self.style {
            0 => {
                // The river winds through the middle.
                let bend = 180.0 * noise2(z * 0.0011, 0.5, self.sheet + 1);
                let river = smooth(60.0, 330.0, (x - bend - self.eye.o.x).abs());
                -7.0 + river * (14.0 + 22.0 * fbm2(x * 0.0045, z * 0.0045, self.sheet, 3))
            }
            1 => 9.0 * fbm2(x * 0.004, z * 0.004, self.sheet, 3),
            _ => -50.0,
        }
    }

    fn sky(&self, d: V3) -> V3 {
        let c = &self.cols;
        let up = d.y.max(0.0);
        let near = d.dot(self.sun).max(0.0);
        let base = c.deep.mix(c.mist, 0.25 + 0.75 * exp(-up * 3.0));
        // Thin cloud, drawn out along the horizon.
        let a = atan2(d.x, d.z);
        let veil = fbm2(a * 2.4, up * 13.0, self.sheet + 11, 5);
        let veil = smooth(0.0, 0.7, veil + 0.1) * smooth(0.0, 0.25, up) * 0.45;
        let glow = 0.75 * pow(near, 40.0) + 0.45 * pow(near, 5.0);
        let warm = c.light.mix(c.extra, 0.45);
        let disc = orb(d, self.sun, 0.017) * 14.0;
        (base * 0.85).mix(c.mist.mix(warm, 0.4) * 1.05, veil) + warm * glow + c.light * disc
    }

    fn shade(&self, p: V3, t: f32, n: V3, near: &Near, bare: bool) -> V3 {
        let c = &self.cols;
        let from = p + n * (0.6 + t * 0.0006);
        let toward = Ray {
            o: from,
            d: self.sun,
        };
        let block = self.near(toward, 900.0);
        let lit = n.dot(self.sun);
        let open = if lit > 0.0 && block.n > 0 {
            shadow(
                from,
                self.sun,
                Walk {
                    from: 2.0,
                    to: 900.0,
                    steps: 48,
                    pace: 0.8,
                    near: 1.5,
                },
                16.0,
                |q| self.rock(&block, q, false),
            )
        } else {
            1.0
        };
        let corner = open_sky(p, n, 16.0, |q| self.rock(near, q, true));
        // Growth holds on where it is not too steep, and in the cracks.
        let patch = fbm(p * 0.035, 3);
        let leaf = noise(p * 0.45);
        let hold = match self.style {
            1 => smooth(0.75, 0.95, n.y) * 0.5,
            _ => smooth(0.05, 0.55, n.y + 0.55 * patch + 0.12 * leaf),
        };
        let green = (hold * self.green).min(1.0) * if bare { 0.0 } else { 1.0 };
        let stone = if self.style == 1 {
            let band = 0.5 + 0.5 * noise2(p.y * 0.16 + 0.6 * patch, 0.5, 3);
            c.main.mix(c.extra.mix(c.mist, 0.4), band * 0.55)
        } else {
            let stain = 0.5 + 0.5 * fbm(v3(p.x * 0.09, p.y * 0.012, p.z * 0.09), 3);
            c.main * (0.55 + 0.75 * stain)
        };
        let leaves = c.accent * (0.55 + 0.35 * leaf + 0.3 * noise(p * 1.3));
        let skin = stone.mix(leaves, green);
        let warm = c.light.mix(c.extra, 0.2);
        let sky = c.deep.mix(c.mist, 0.6) * (0.5 + 0.5 * n.y) * corner;
        let around = c.mist * (0.12 * corner * (1.0 - n.y));
        let soft = mix(lit, 0.5 + 0.5 * lit, 0.25 * green).max(0.0);
        skin * (warm * (4.2 * soft * open) + sky * 0.62 + around)
    }

    fn sea(&self, ray: Ray, p: V3, t: f32, px: f32) -> V3 {
        let c = &self.cols;
        let foot = t * self.eye.tan * px / (-ray.d.y).max(0.03);
        let calm = if self.style == 0 { 0.35 } else { 1.0 };
        let mut slope = (0.0, 0.0);
        for (k, (fine, high)) in [(0.03f32, 0.05f32), (0.11, 0.06), (0.4, 0.06), (1.4, 0.05)]
            .into_iter()
            .enumerate()
        {
            let k = self.sheet + 20 + 2 * k as i32;
            let seen = high * calm * (0.25 + 0.75 * smooth(0.8, 0.2, foot * fine));
            slope.0 += seen * noise2(p.x * fine, p.z * fine * 1.3, k);
            slope.1 += seen * noise2(p.x * fine, p.z * fine * 1.3, k + 1);
        }
        let n = v3(slope.0, 1.0, slope.1).unit();
        let mut d = ray.d.mirror(n);
        d.y = d.y.max(0.004);
        let up = Ray { o: p, d: d.unit() };
        let near = self.near(up, 1500.0);
        let walk = Walk {
            from: 0.5,
            to: 1500.0,
            steps: 60,
            pace: 0.85,
            near: self.eye.tan * px * 2.0,
        };
        let seen = if near.n > 0 {
            march(up, walk, |q| self.rock(&near, q, false))
        } else {
            None
        };
        let seen = match seen {
            Some(t) => {
                let q = up.at(t);
                let n = normal(q, 1.0, |s| self.rock(&near, s, false));
                let lit = n.dot(self.sun).max(0.0);
                let stone = c.main.mix(c.accent, 0.5 * self.green.min(1.0));
                let rock = stone * (c.light * (2.2 * lit) + c.mist * 0.45);
                rock.mix(self.veil(up.d), self.haze(up, t))
            }
            None => self.sky(up.d).map(|v| v.min(5.0)),
        };
        let f = 1.0 - (-ray.d.dot(n)).clamp(0.0, 1.0);
        let share = 0.03 + 0.97 * f * f * f * f * f;
        let deep = c.deep.mix(c.accent, 0.25) * 0.35;
        let mut out = deep.mix(seen, share.max(0.12));
        if self.style == 2 {
            // Foam around the rocks and on the crests.
            let around = self.near(Ray { o: p, d: V3::UP }, 1.0);
            let shore = self.rock(&around, p + v3(0.0, 2.0, 0.0), false);
            let lace = fbm2(p.x * 0.16, p.z * 0.16, self.sheet + 40, 4);
            let ring = smooth(16.0, 1.0, shore + 9.0 * lace);
            let crest = smooth(0.30, 0.55, fbm2(p.x * 0.05, p.z * 0.09, self.sheet + 41, 4));
            let foam = ring.max(crest * 0.35) * (0.7 + 0.5 * lace);
            let light = c.light * (1.6 * self.sun.y.max(0.1) + 0.5) + c.mist * 0.35;
            out = out.mix(light * 0.8, foam.clamp(0.0, 0.9));
        }
        out
    }

    /// How much mist there is up to a place: some everywhere, more low
    /// down, in banks.
    fn haze(&self, ray: Ray, t: f32) -> f32 {
        let p = ray.at(t);
        let bank = 1.0 + 0.95 * fbm(v3(p.x * 0.0022, p.y * 0.008, p.z * 0.0022), 3);
        let low = mist(ray, t, 0.0034 * self.mist * bank.max(0.1), 30.0);
        let all = mist(ray, t, 0.00030 * (0.35 + 0.65 * self.mist), 420.0);
        1.0 - (1.0 - low) * (1.0 - all)
    }

    fn veil(&self, d: V3) -> V3 {
        let c = &self.cols;
        let near = d.dot(self.sun).max(0.0);
        let warm = c.light.mix(c.extra, 0.45);
        c.mist * 0.95 + warm * (0.38 * pow(near, 5.0) + 0.05)
    }

    /// The top of the clouds far below, for mountains that float.
    fn clouds(&self, ray: Ray, x: f32, y: f32, px: f32) -> V3 {
        let c = &self.cols;
        let t = (ray.o.y + 90.0) / -ray.d.y;
        let p = ray.at(t);
        let h = |x: f32, z: f32| fbm2(x * 0.0021, z * 0.0021, self.sheet + 60, 5);
        let e = 24.0;
        let here = h(p.x, p.z);
        // Lit where they rise towards the sun.
        let slope = (here - h(p.x + self.sun.x * e, p.z + self.sun.z * e)) * 3.2;
        let lit = (0.45 - slope).clamp(0.0, 1.0);
        let tops = smooth(-0.35, 0.45, here);
        let warm = c.light.mix(c.extra, 0.3);
        let cloud = c.deep.mix(c.mist, 0.35 + 0.65 * tops) * 0.75 + warm * (lit * tops * 1.1);
        let veil = 1.0 - exp(-t * 0.00033 * (0.4 + 0.6 * self.mist));
        let out = cloud.mix(self.veil(ray.d), veil);
        out.mix(c.deep * 0.2, self.birds(x, y, px) * 0.85)
    }

    fn birds(&self, x: f32, y: f32, px: f32) -> f32 {
        let mut cover = 0.0f32;
        for &(bx, by, size, lift) in &self.birds {
            let (u, v) = ((x - bx) / size, (y - by) / size);
            if u.abs() > 1.2 || v.abs() > 1.2 {
                continue;
            }
            // Two wings, bent at the middle.
            let a = u.abs();
            let wing = lift * a * (1.6 - a) + 0.15 * u;
            let w = 0.16 * (1.0 - a).max(0.0) + 0.02;
            let soft = px / size;
            let end = smooth(1.0 + soft, 1.0, a);
            cover = cover.max(smooth(w + soft, w, (v - wing).abs()) * end);
        }
        cover
    }
}

impl Stage for Land {
    fn look(&self) -> Look {
        Look {
            exposure: 1.12,
            contrast: 1.52,
            colour: 1.2,
            bloom: 0.12,
            edges: 0.28,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let far = 7000.0;
        let land = self.style < 2;
        let floor = if ray.d.y < 0.0 && self.style != 3 {
            (-ray.o.y / ray.d.y).min(far)
        } else {
            far
        };
        let near = self.near(ray, floor);
        let mut hit = None;
        if near.n > 0 || (land && ray.d.y < 0.03) {
            let walk = Walk {
                from: 60.0,
                to: floor,
                steps: 170,
                pace: 0.82,
                near: self.eye.tan * px * 0.6,
            };
            hit = march(ray, walk, |p| {
                let d = self.rock(&near, p, true);
                if land && p.y < 40.0 {
                    d.min((p.y - self.ground(p.x, p.z)) * 0.8)
                } else {
                    d
                }
            });
        }
        let veil = self.veil(ray.d);
        let mut out = if let Some(t) = hit {
            let p = ray.at(t);
            let e = (t * self.eye.tan * px).max(0.25);
            let rock = self.rock(&near, p, true);
            let low = land && p.y - self.ground(p.x, p.z) < rock;
            let n = if low {
                let h = |x: f32, z: f32| {
                    // Tree tops, or stones.
                    let rough = if self.style == 0 { 3.0 } else { 0.4 };
                    self.ground(x, z) + rough * noise2(x * 0.16, z * 0.16, 9)
                };
                let here = h(p.x, p.z);
                let e = e.max(1.0);
                v3(here - h(p.x + e, p.z), e, here - h(p.x, p.z + e)).unit()
            } else {
                normal(p, e, |q| self.rock(&near, q, true))
            };
            self.shade(p, t, n, &near, false)
                .mix(veil, self.haze(ray, t))
        } else if floor < far {
            let c = self.sea(ray, ray.at(floor), floor, px);
            c.mix(veil, self.haze(ray, floor))
        } else {
            if self.style == 3 && ray.d.y < -0.004 {
                return self.clouds(ray, x, y, px).into();
            }
            let sky = self.sky(ray.d);
            // The mist reaches a little above the horizon, or, below
            // mountains that float, all the way down.
            let low = smooth(0.10, -0.02, ray.d.y) * (0.35 + 0.45 * self.mist).min(1.0);
            let bank = 0.75
                + 0.45
                    * fbm2(
                        atan2(ray.d.x, ray.d.z) * 4.0,
                        ray.d.y * 22.0,
                        self.sheet + 13,
                        4,
                    );
            sky.mix(veil, (low * bank).clamp(0.0, 1.0))
        };
        let birds = self.birds(x, y, px);
        if birds > 0.0 && hit.is_none() {
            out = out.mix(self.cols.deep * 0.2, birds * 0.85);
        }
        out.into()
    }
}
