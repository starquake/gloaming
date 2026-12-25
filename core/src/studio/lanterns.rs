//! Lanterns: paper lights rising over a still lake at night.

use super::light::{Eye, Ray, orb, stars, through_ball};
use super::maths::{
    V3, atan2, exp, fbm2, hash, noise, noise2, pow, sin, sin_cos, smooth, turn, v3,
};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "lanterns",
    title: "Lanterns",
    about: "Paper lanterns by the hundred, rising over a still lake at night",
    style_hint: "Where the lights are",
    styles: &[
        Style {
            name: "sky",
            about: "a stream of lanterns let go, climbing across the night",
        },
        Style {
            name: "water",
            about: "lanterns set out on the lake, drifting off",
        },
        Style {
            name: "globes",
            about: "round lampions in the colours of a fair, still low",
        },
        Style {
            name: "fireflies",
            about: "small green sparks over the reeds",
        },
    ],
    palettes: &[
        Palette {
            name: "paper",
            colours: [
                "#070b1c", "#24345c", "#cddcff", "#ff9a3c", "#ffc873", "#ff6a28",
            ],
        },
        Palette {
            name: "festival",
            colours: [
                "#0a0820", "#3a2f6a", "#e0dcff", "#ff5a4a", "#ffc23c", "#3cc8c0",
            ],
        },
        Palette {
            name: "crimson",
            colours: [
                "#0c0610", "#4a2440", "#ffdcd0", "#ff3a28", "#ff8a4a", "#ffd0a0",
            ],
        },
        Palette {
            name: "frost",
            colours: [
                "#040a16", "#1f4468", "#e8f4ff", "#8fd0ff", "#d8f0ff", "#6a8cff",
            ],
        },
        Palette {
            name: "reeds",
            colours: [
                "#04100c", "#1c4a40", "#dcffe8", "#c8f04a", "#7ae05a", "#ffe07a",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "number",
            title: "Lanterns",
            hint: "How many there are",
            min: 0.2,
            max: 2.0,
        },
        Slider {
            key: "bokeh",
            title: "Blur",
            hint: "How soft the nearest ones are",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "moon",
            title: "Moonlight",
            hint: "How bright the night is behind them",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "ripples",
            title: "Ripples",
            hint: "How much the lake moves",
            min: 0.0,
            max: 2.5,
        },
    ],
    switch: None,
    build,
};

struct Lamp {
    at: V3,
    size: f32,
    tint: V3,
    bright: f32,
    turn: (f32, f32),
    lean: f32,
}

struct Lake {
    eye: Eye,
    /// Nearest first.
    lamps: Vec<Lamp>,
    /// For each narrow strip of directions, the lamps in it.
    strips: Vec<Vec<u16>>,
    style: usize,
    cols: Colours,
    bokeh: f32,
    moon: f32,
    moon_at: V3,
    ripples: f32,
    sheet: i32,
    /// Half the angle of the whole picture.
    half: f32,
}

const STRIPS: usize = 256;

/// How often a ray is tried on its way through a lantern.
const STEPS: u8 = 22;

/// The height and the half width of a lantern of size 1 at height `h`
/// (0 at the opening to 1 at the top).
fn outline(style: usize, h: f32) -> f32 {
    match style {
        2 => (1.0 - (2.0 * h - 1.0) * (2.0 * h - 1.0)).max(0.0).sqrt() * 0.52,
        1 => 0.40,
        _ => {
            // Narrow below, wide and round above.
            let top = smooth(1.0, 0.72, h).sqrt();
            (0.27 + 0.15 * smooth(0.0, 0.7, h)) * top
        }
    }
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [count, bokeh, moon, ripples] = b.sliders;
    let eye = Eye::new(v3(0.0, 1.7, 0.0), v3(0.0, 1.7 + 0.085, 1.0), 0.36).panorama();
    let half = b.wide * eye.tan;
    let side = b.side();
    let style = b.style;
    let mut lamps: Vec<Lamp> = Vec::new();
    let most = match style {
        3 => 170.0,
        1 => 190.0,
        _ => 260.0,
    } * count
        * (b.wide / 3.5).clamp(0.35, 1.2);
    // The stream: from low on one side to high on the other.
    let bow = b.uniform(-0.25, 0.25);
    for i in 0..most as usize {
        let u = b.uniform(-1.0, 1.0);
        let near = b.rng.random() as f32;
        let far = match style {
            1 => 5.5 + 80.0 * near * near,
            3 => 2.5 + 15.0 * near,
            _ => 7.0 + 120.0 * near.sqrt(),
        };
        let v = (b.uniform(-1.0, 1.0) + b.uniform(-1.0, 1.0) + b.uniform(-1.0, 1.0)) / 3.0;
        // On the water they follow the current, winding to the far shore.
        let u = if style == 1 && i % 5 != 0 {
            let bend = sin(near * 7.0 + bow * 12.0) * (0.75 - 0.35 * near);
            (bend + u * (0.10 + 0.16 * near)).clamp(-1.0, 1.0)
        } else {
            u
        };
        let around = u * half * 1.05;
        let (s, c) = sin_cos(around);
        let high = match style {
            1 => 0.20,
            3 => 0.35 + 1.6 * (v.abs() + 0.3 * near) * far * 0.09,
            _ => {
                let t = u * side * 0.5 + 0.5;
                let line = 0.04 + 0.36 * t + bow * (t - t * t);
                let spread = 0.12 + 0.16 * t;
                (1.7 + (line + v * spread) * far).max(1.0 + 0.03 * far)
            }
        };
        let size = match style {
            3 => 0.016 + 0.040 * near * b.rng.random() as f32,
            1 => b.uniform(0.34, 0.46),
            2 => b.uniform(0.8, 1.3),
            _ => b.uniform(0.95, 1.25),
        };
        let at = v3(s * far, high, c * far);
        if style == 1 && lamps.iter().any(|l| (l.at - at).len() < 0.9) {
            continue;
        }
        let tint = match (style, i % 7) {
            (2, k) => b.cols.turn(k % 3),
            (_, 0) => b.cols.extra,
            (_, 1 | 2) => b.cols.accent,
            _ => b.cols.main,
        };
        lamps.push(Lamp {
            at,
            size,
            tint,
            bright: b.uniform(0.55, 1.25),
            turn: sin_cos(b.uniform(0.0, 1.57)),
            lean: b.uniform(-0.10, 0.10),
        });
    }
    // One close by, for size and depth.
    if style != 3 && style != 1 && b.wide > 1.0 {
        let around = b.spot(-side) * eye.tan * b.uniform(0.8, 1.2);
        let (s, c) = sin_cos(around);
        lamps.push(Lamp {
            at: v3(s * 4.4, 2.0 + b.uniform(0.6, 1.0), c * 4.4),
            size: 1.0,
            tint: b.cols.main,
            bright: 1.0,
            turn: sin_cos(0.5),
            lean: 0.07,
        });
    }
    let flat = |l: &Lamp| (l.at.x * l.at.x + l.at.z * l.at.z).sqrt();
    lamps.sort_by(|a, b| flat(a).total_cmp(&flat(b)));
    let mut strips = vec![Vec::new(); STRIPS];
    for (i, l) in lamps.iter().enumerate() {
        let a = atan2(l.at.x, l.at.z);
        let w = l.size * 1.4 / flat(l).max(0.5) + 0.02;
        let to =
            |a: f32| ((a / (half * 1.1) * 0.5 + 0.5) * STRIPS as f32).clamp(0.0, 255.0) as usize;
        for strip in &mut strips[to(a - w)..=to(a + w)] {
            strip.push(i as u16);
        }
    }
    let (s, c) = sin_cos(b.spot(-side) * eye.tan * b.uniform(0.75, 1.0));
    Box::new(Lake {
        eye,
        lamps,
        strips,
        style,
        cols: b.cols,
        bokeh,
        moon,
        moon_at: v3(s, b.uniform(0.24, 0.32), c).unit(),
        ripples,
        sheet: b.sheet(),
        half: half * 1.1,
    })
}

impl Lake {
    fn sky(&self, d: V3, px: f32) -> V3 {
        let c = &self.cols;
        let up = d.y.max(0.0);
        let low = exp(-up * 7.0);
        let near = d.dot(self.moon_at).max(0.0);
        let night = 0.35 + 0.65 * self.moon;
        let base = c.deep.mix(c.mist, 0.06 + 0.50 * low) * (0.55 * night);
        let cloud = fbm2(atan2(d.x, d.z) * 2.2, d.y * 11.0, self.sheet, 4);
        let cloud = smooth(-0.05, 0.6, cloud) * smooth(0.02, 0.2, d.y);
        let disc = orb(d, self.moon_at, 0.015) * 5.0 * self.moon;
        let halo = (0.30 * pow(near, 260.0) + 0.07 * pow(near, 14.0)) * self.moon;
        let stars = stars(d, 0.045, self.sheet, px * self.eye.tan) * (1.0 - low);
        base.mix(c.mist * (0.12 * night), cloud * 0.6)
            + c.light * ((disc + stars * 1.6) * (1.0 - 0.85 * cloud) + halo)
    }

    /// The far shore: hills, and trees along the water.
    fn shore(&self, d: V3) -> f32 {
        let a = atan2(d.x, d.z);
        let hills = 0.045 + 0.030 * fbm2(a * 2.1, 0.5, self.sheet + 5, 3);
        let trees = 0.020
            + 0.008 * noise2(a * 60.0, 0.5, self.sheet + 6)
            + 0.005 * noise2(a * 190.0, 0.5, self.sheet + 7);
        hills.max(trees)
    }

    /// The nearest lamp a ray meets before `to`, with its light there.
    fn lamp(&self, ray: Ray, to: f32) -> Option<(f32, V3)> {
        let a = atan2(ray.d.x, ray.d.z);
        let strip = ((a / self.half * 0.5 + 0.5) * STRIPS as f32).clamp(0.0, 255.0) as usize;
        for &i in &self.strips[strip] {
            let l = &self.lamps[usize::from(i)];
            let Some((t0, t1)) = through_ball(ray, l.at, l.size * 0.75) else {
                continue;
            };
            if t0 < 0.0 || t0 > to {
                continue;
            }
            if self.style == 3 {
                let m = (t0 + t1) * 0.5;
                let off = (ray.at(m) - l.at).len() / l.size;
                if off < 0.7 {
                    return Some((
                        t0,
                        l.tint.mix(self.cols.light, 0.4) * (60.0 * l.bright * l.bright),
                    ));
                }
                continue;
            }
            if let Some((t, c)) = self.paper(l, ray, t0, t1) {
                return Some((t, c));
            }
        }
        None
    }

    fn paper(&self, l: &Lamp, ray: Ray, from: f32, to: f32) -> Option<(f32, V3)> {
        let k = 1.0 / l.size;
        let own = |p: V3| {
            let q = (p - l.at) * k;
            let (x, z) = turn((q.x + q.y * l.lean, q.z), l.turn);
            v3(x, q.y + 0.5, z)
        };
        let square = self.style == 1;
        let across = |q: V3| {
            if square {
                q.x.abs().max(q.z.abs())
            } else {
                // Not quite round: paper between four wires.
                let r = (q.x * q.x + q.z * q.z).sqrt();
                r * (1.0 + 0.03 * (q.x * q.z).abs() / (r * r).max(1e-6))
            }
        };
        let inside = |q: V3| (0.0..=1.0).contains(&q.y) && across(q) < outline(self.style, q.y);
        let step = (to - from) / f32::from(STEPS);
        let mut t = from;
        for _ in 0..STEPS {
            t += step;
            if !inside(own(ray.at(t))) {
                continue;
            }
            // Halve the step to the paper.
            let (mut a, mut b) = (t - step, t);
            for _ in 0..7 {
                let m = (a + b) * 0.5;
                if inside(own(ray.at(m))) {
                    b = m;
                } else {
                    a = m;
                }
            }
            let q = own(ray.at(b));
            let c = &self.cols;
            if q.y < 0.012 && ray.d.y > 0.0 {
                // Into the open end, at the flame itself.
                let r = (q.x * q.x + q.z * q.z).sqrt();
                return Some((
                    b,
                    l.tint.mix(c.light, 0.6) * (3.0 + 22.0 * exp(-r * r * 260.0)),
                ));
            }
            // The flame stands low: brightest there, warm and dim above.
            let up = q.y;
            let fire = exp(-(up - 0.16) * (up - 0.16) * 7.0);
            let around = atan2(q.x, q.z);
            let ribs = if square {
                smooth(0.035, 0.018, 0.40 - (q.x.abs().min(q.z.abs()))).max(smooth(
                    0.03,
                    0.012,
                    up.min(1.0 - up),
                ))
            } else if self.style == 2 {
                let f = up * 11.0;
                smooth(0.10, 0.03, (f - f.round_ties_even()).abs()) * 0.7
            } else {
                let f = around * 4.0 / TAU;
                smooth(0.05, 0.02, (f - f.round_ties_even()).abs()) * 0.55
            };
            let fold = 1.0 + 0.10 * noise(q * 9.0) + 0.05 * noise(q * 31.0);
            let hoop = smooth(0.03, 0.012, up);
            let tone = l.tint.mix(c.light, 0.35 * fire);
            let bright = l.bright * (0.30 + 2.3 * fire) * fold;
            return Some((b, tone * (bright * (1.0 - 0.75 * ribs.max(hoop)))));
        }
        None
    }

    fn above(&self, ray: Ray, px: f32) -> (V3, f32) {
        if let Some((t, c)) = self.lamp(ray, 400.0) {
            let haze = 1.0 - exp(-t * 0.0035);
            return (c.mix(self.cols.mist * 0.15, haze), t);
        }
        let shore = self.shore(ray.d);
        if ray.d.y < shore {
            let deep = self.cols.deep.mix(self.cols.mist, 0.12) * (0.10 + 0.22 * self.moon);
            let mist = exp(-ray.d.y.max(0.0) * 75.0);
            let near = self.cols.mist * (0.16 * (0.35 + 0.65 * self.moon));
            return (deep.mix(near, mist * 0.75), 300.0);
        }
        (self.sky(ray.d, px), 300.0)
    }

    /// Reeds before the water, for the fireflies.
    fn reeds(&self, x: f32, y: f32, px: f32) -> f32 {
        let mut cover: f32 = 0.0;
        for (k, (fine, high)) in [(9.0f32, 0.95f32), (15.0, 0.60), (23.0, 0.34)]
            .into_iter()
            .enumerate()
        {
            for near in -1..=1 {
                let i = (x * fine).floor() + near as f32;
                let id = i as i32;
                let s = self.sheet + 80 + k as i32;
                let clump = smooth(-0.35, 0.5, noise2(i / fine * 1.1, 0.7, s));
                let tall = high * clump * (0.5 + 0.9 * hash(id, 1, s));
                let up = y + 1.0;
                if up > tall {
                    continue;
                }
                let bend = (hash(id, 2, s) - 0.5) * 0.35;
                let at = (i + hash(id, 3, s)) / fine + bend * up * up / high;
                let w = 0.0042 * (1.0 - up / tall).max(0.0) + 0.0008;
                cover = cover.max(smooth(w + px, w, (x - at).abs()));
            }
        }
        cover
    }
}

impl Stage for Lake {
    fn look(&self) -> Look {
        Look {
            exposure: 1.0,
            contrast: 1.28,
            colour: 1.22,
            bloom: 0.24,
            edges: 0.4,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let reeds = if self.style == 3 {
            self.reeds(x, y, px)
        } else {
            0.0
        };
        let (mut c, t);
        if ray.d.y >= 0.0 {
            (c, t) = self.above(ray, px);
        } else {
            let far = -ray.o.y / ray.d.y;
            if let Some((near, light)) = self.lamp(ray, far) {
                (c, t) = (light, near);
            } else {
                let p = ray.at(far);
                let foot = far * self.eye.tan * px / (-ray.d.y).max(0.02);
                let mut slope = (0.0, 0.0);
                for (k, (fine, high)) in [(0.5f32, 0.008f32), (2.2, 0.014), (7.0, 0.014)]
                    .into_iter()
                    .enumerate()
                {
                    let k = self.sheet + 20 + 2 * k as i32;
                    let seen = high * (0.35 + 0.65 * smooth(0.9, 0.2, foot * fine));
                    slope.0 += seen * 0.6 * noise2(p.x * fine, p.z * fine, k);
                    slope.1 += seen * noise2(p.x * fine, p.z * fine, k + 1);
                }
                let n = v3(slope.0 * self.ripples, 1.0, slope.1 * self.ripples).unit();
                let mut d = ray.d.mirror(n);
                d.y = d.y.max(0.001);
                let (up, _) = self.above(Ray { o: p, d: d.unit() }, px * 3.0);
                let f = 1.0 - (-ray.d.dot(n)).clamp(0.0, 1.0);
                let share = 0.06 + 0.94 * f * f * f * f;
                c = up * (share * 0.9) + self.cols.deep * 0.03;
                // Lamps on the water light it around them.
                if self.style == 1 {
                    let a = atan2(ray.d.x, ray.d.z);
                    let s = ((a / self.half * 0.5 + 0.5) * STRIPS as f32).clamp(0.0, 255.0);
                    for &i in &self.strips[s as usize] {
                        let l = &self.lamps[usize::from(i)];
                        let q = p - l.at;
                        c += l.tint * (0.030 * l.bright / (0.12 + q.dot(q)));
                    }
                }
                // Mist where the lake meets the shore.
                let haze = 1.0 - exp(-far * 0.006);
                c = c.mix(
                    self.cols.mist * (0.16 * (0.35 + 0.65 * self.moon)),
                    haze * 0.8,
                );
                t = far;
            }
        }
        // The reeds catch a little of the fireflies' light.
        let lit = self.cols.deep * 0.05 + self.cols.main * (0.035 * (1.0 + y).clamp(0.0, 1.0));
        c = c.mix(lit, reeds);
        // In focus from about 14 on.
        let off = (1.0 / t.max(0.5) - 1.0 / 14.0).max(0.0);
        Shot {
            light: c,
            blur: ((off - 0.02).max(0.0) * 0.085 * self.bokeh).min(0.03),
        }
    }
}
