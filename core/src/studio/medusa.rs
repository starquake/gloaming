//! Medusa: jellyfish drifting in deep water.

use super::light::{Eye, Ray, through_ball};
use super::maths::{
    Turn, V3, atan2, cos, exp, hash, noise, noise2, pow, sin, sin_cos, smooth, turn, v3,
};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "medusa",
    title: "Medusa",
    about: "Jellyfish glowing in deep water, under what is left of the daylight",
    style_hint: "The kind of jellyfish",
    styles: &[
        Style {
            name: "moon",
            about: "wide pale bells with four rings and a short fringe",
        },
        Style {
            name: "nettle",
            about: "striped bells with frilled arms and very long threads",
        },
        Style {
            name: "comb",
            about: "glass eggs with rows of running lights",
        },
        Style {
            name: "lantern",
            about: "small round bells, each with a bright light inside",
        },
    ],
    palettes: &[
        Palette {
            name: "fathom",
            colours: [
                "#020817", "#0b4a78", "#a8e4ff", "#5ab8ff", "#8a7cff", "#ffffff",
            ],
        },
        Palette {
            name: "neon",
            colours: [
                "#060318", "#1a3a80", "#9af0ff", "#28e8e0", "#ff4fc0", "#ffd0f4",
            ],
        },
        Palette {
            name: "amber",
            colours: [
                "#04101a", "#0f4a5c", "#d8f4e8", "#ffa84a", "#ff6a4a", "#ffe8b8",
            ],
        },
        Palette {
            name: "jade",
            colours: [
                "#02110f", "#0e5a4e", "#d0ffe8", "#48e0a0", "#3aa8d8", "#f4ffd8",
            ],
        },
        Palette {
            name: "pearl",
            colours: [
                "#0a0d12", "#3a4a58", "#f0f6ff", "#c8d2dc", "#e8c0b0", "#ffffff",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "swarm",
            title: "Swarm",
            hint: "How many there are",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "depth",
            title: "Depth",
            hint: "How deep down; less light from above",
            min: 0.4,
            max: 2.0,
        },
        Slider {
            key: "glow",
            title: "Glow",
            hint: "Their own light",
            min: 0.2,
            max: 2.0,
        },
        Slider {
            key: "current",
            title: "Current",
            hint: "How far it pulls their threads aside",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Jelly {
    at: V3,
    turn: Turn,
    size: f32,
    /// Length of the threads, in sizes of the bell.
    long: f32,
    phase: f32,
    /// How far the bell is closed, 0-1.
    beat: f32,
    ribs: f32,
    tone: f32,
    pull: (f32, f32),
}

struct Sea {
    eye: Eye,
    jellies: Vec<Jelly>,
    style: usize,
    cols: Colours,
    glow: f32,
    deep: f32,
    lean: f32,
    sheet: i32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [swarm, depth, glow, current] = b.sliders;
    let eye = Eye::new(V3::ZERO, v3(0.0, 0.10, 1.0), 0.40).panorama();
    let side = b.side();
    let flow = b.side() * b.uniform(0.3, 0.9) * current;
    let mut jellies: Vec<Jelly> = Vec::new();
    let small = b.style == 3;
    let count = ((if small { 34.0 } else { 15.0 }) * swarm * b.wide.max(0.7).sqrt()) as usize;
    // A slanting stream across the whole picture.
    let slope = b.side() * b.uniform(0.15, 0.40);
    for i in 0..count.max(1) {
        let (x, y, far) = match i {
            0 => (
                b.spot(side) * b.uniform(0.86, 1.08),
                b.uniform(0.12, 0.34),
                b.uniform(4.6, 5.4),
            ),
            1 if b.wide > 1.0 => (
                b.spot(-side) * b.uniform(0.80, 1.15),
                b.uniform(-0.1, 0.55),
                b.uniform(7.5, 9.5),
            ),
            _ => {
                let u = b.uniform(-1.0, 1.0);
                let x = u * b.wide * 1.05;
                let v = b.uniform(-1.0, 1.0);
                (
                    x,
                    slope * u * 1.6 + v * v * v * 0.9 + 0.1,
                    b.uniform(9.0, 30.0),
                )
            }
        };
        let far = if small && i < 2 { far * 0.8 } else { far };
        let dir = eye.ray(x, y).d;
        let at = dir * far;
        // Not into one another.
        let size = b.uniform(0.75, 1.15) * if small { 0.55 } else { 1.0 };
        let hides = |j: &Jelly| {
            // Seen from here, bells do not cover one another.
            let apart = (j.at.unit() - dir).len();
            apart < (j.size / j.at.len() + size / far) * 0.95
        };
        if jellies
            .iter()
            .any(|j| (j.at - at).len() < (j.size + size) * 1.25 || hides(j))
        {
            continue;
        }
        let tip = flow * 0.35 + b.uniform(-0.35, 0.35);
        jellies.push(Jelly {
            at,
            turn: Turn::new(b.uniform(-0.45, 0.25), b.uniform(0.0, TAU), -tip),
            size,
            long: match b.style {
                0 => b.uniform(0.8, 1.3),
                1 => b.uniform(3.6, 5.6),
                2 => 0.0,
                _ => b.uniform(1.6, 2.8),
            },
            phase: b.uniform(0.0, TAU),
            beat: b.uniform(0.0, 1.0),
            ribs: f32::from(b.rng.randint(6, 10) as u8) * 2.0,
            tone: b.uniform(0.0, 1.0),
            pull: (flow * 0.10, b.uniform(-0.05, 0.05)),
        });
    }
    Box::new(Sea {
        eye,
        jellies,
        style: b.style,
        cols: b.cols,
        glow,
        deep: depth,
        lean: b.uniform(-0.35, 0.35),
        sheet: b.sheet(),
    })
}

impl Jelly {
    /// Light given off and light held back at `q`, in the bell's own
    /// measure (radius 1, opening down), and the distance to walk on.
    fn matter(&self, q: V3, sea: &Sea) -> (V3, f32, f32) {
        let c = &sea.cols;
        let own = c.main.mix(c.accent, self.tone);
        let r = (q.x * q.x + q.z * q.z).sqrt();
        let angle = atan2(q.z, q.x);
        let mut light = V3::ZERO;
        let mut thick = 0.0;
        let mut next = f32::MAX;

        // --- The bell: a shell, open below, its rim in folds ----------
        let (flat, drop) = match sea.style {
            0 => (0.62 + 0.18 * self.beat, -0.12),
            1 => (0.86 + 0.16 * self.beat, -0.36),
            2 => (1.35, -2.0),
            _ => (1.0, -0.48),
        };
        let wide = match sea.style {
            2 => 0.62,
            _ => 1.0,
        };
        let folds = sin(angle * self.ribs * 0.5 + self.phase);
        let e = v3(q.x / wide, q.y / flat, q.z / wide);
        let k = e.len();
        let low = smooth(0.35, drop, q.y);
        let shell_r = 1.0 + 0.045 * folds * low - 0.10 * self.beat * low;
        let shell = (k - shell_r) * wide.min(flat);
        let rim = drop + 0.05 * sin(angle * self.ribs + self.phase * 2.0);
        let above = q.y - rim;
        let bell = if above > 0.0 {
            shell.abs()
        } else {
            // Below the rim: the distance to its edge.
            let edge = r - wide * (1.0 - (rim / flat) * (rim / flat)).max(0.05).sqrt();
            (edge * edge + above * above).sqrt()
        };
        next = next.min(bell);
        let skin = exp(-bell * bell * 1100.0) + 0.10 * exp(-bell * bell * 70.0);
        if skin > 0.002 {
            let rib = pow(0.5 + 0.5 * cos(angle * self.ribs), 6.0);
            let top = smooth(-0.3, 0.9, q.y / flat);
            let tint = match sea.style {
                1 => own.mix(c.extra, 0.25 + 0.6 * rib),
                _ => own.mix(c.extra, 0.25 * rib + 0.15),
            };
            let edge = exp(-above * above * 60.0);
            light += tint
                * (skin
                    * if sea.style == 2 {
                        0.50 + 0.8 * edge
                    } else {
                        0.42 + 0.9 * rib * (1.0 - 0.5 * top) + 2.2 * edge
                    });
            thick += skin * 1.1;
        }
        if shell < 0.0 && above > -0.1 {
            // Its flesh, faintly lit, and what it carries inside.
            let soft = smooth(0.0, 0.3, -shell);
            let flesh = if sea.style == 2 { 0.075 } else { 0.045 };
            light += own * (flesh * soft);
            thick += 0.09 * soft;
        }
        match sea.style {
            0 => {
                // Four rings under the top.
                let (ax, az) = (q.x.abs() - 0.29, q.z.abs() - 0.29);
                let ring = (ax * ax + az * az).sqrt() - 0.185;
                let d = (ring * ring + (q.y - 0.22 * flat) * (q.y - 0.22 * flat)).sqrt();
                next = next.min(d);
                light += c.accent.mix(c.extra, 0.35) * (3.2 * exp(-d * d * 420.0));
                thick += 0.8 * exp(-d * d * 420.0);
            }
            2 => {
                // Eight rows of combs, running with colour.
                let row = angle * 8.0 / TAU;
                let off = (row - row.round_ties_even()).abs() * r * 0.785;
                let d = (off * off + shell * shell).sqrt();
                next = next.min(d);
                let run = q.y * 1.3 + self.phase + (row.round_ties_even()) * 0.13;
                let beat = 0.55 + 0.45 * sin(q.y * 46.0 + self.phase * 3.0);
                light += c.round(run) * (13.0 * beat * exp(-d * d * 1300.0));
                // Two bright threads of gut in the middle.
                let core = (r * r + 0.02 * q.y * q.y).sqrt();
                light += c.extra * (0.7 * exp(-core * core * 90.0) * smooth(1.2, 0.2, q.y.abs()));
            }
            3 => {
                let d = (q - v3(0.0, 0.12, 0.0)).len();
                next = next.min((d - 0.1).max(0.03));
                light += c.extra * (5.0 * exp(-d * d * 60.0)) + own * (1.2 * exp(-d * d * 9.0));
            }
            _ => {}
        }

        // --- What hangs down -------------------------------------------
        if self.long > 0.0 && q.y < rim + 0.3 {
            let down = (rim - q.y).max(0.0);
            // All pulled aside, further the lower.
            let sway = down * down * 0.055;
            let wave = |a: f32| {
                let s = sin(down * 1.7 - self.phase + a * 1.3) * 0.07 * down.min(1.6);
                let t = cos(down * 1.3 + self.phase + a * 0.9) * 0.07 * down.min(1.6);
                (s + self.pull.0 * sway * 9.0, t + self.pull.1 * sway * 9.0)
            };
            let n = if sea.style == 0 { 56.0 } else { self.ribs };
            // Each thread keeps to its own place around the rim.
            let (wx, wz) = wave(0.0);
            let (px, pz) = (q.x - wx, q.z - wz);
            let a = atan2(pz, px) * n / TAU;
            let id = a.round_ties_even();
            let near = (px * px + pz * pz).sqrt();
            let own_len =
                self.long * (0.55 + 0.45 * hash(id as i32, 5, (self.phase * 100.0) as i32));
            let lap = 0.90 - 0.25 * smooth(0.0, 2.5, down)
                + 0.10 * sin(down * 2.1 + id * 2.4) * down.min(1.0);
            let aside = ((a - id) * TAU / n + 0.05 * sin(down * 3.0 + id)) * near;
            let away = near - lap * (0.95 - 0.10 * self.beat);
            let d = (aside * aside + away * away).sqrt();
            let left = own_len - down;
            if left > 0.0 {
                next = next.min(d.max(0.012));
                let w = 0.011 * (0.35 + 0.65 * (left / own_len));
                let k = exp(-(d * d) / (2.0 * w * w)) + 0.05 * exp(-d * d * 160.0);
                let bead = 0.75 + 0.45 * sin(down * 42.0 + id);
                let strong = if sea.style == 0 { 1.3 } else { 3.0 };
                light += own.mix(c.extra, 0.45) * (k * bead * strong);
                thick += k * 0.5;
            } else {
                next = next.min((d * d + left * left).sqrt());
            }
            // Frilled arms from the middle.
            if sea.style != 2 {
                let arm_len = self.long * if sea.style == 1 { 0.62 } else { 0.8 };
                let left = arm_len - down;
                let from = q.y - 0.25;
                if from < 0.0 {
                    let (sx, sz) = wave(2.0);
                    let (ax, az) = (q.x - sx, q.z - sz);
                    let turn_by = down * 0.9 + self.phase;
                    let (s, co) = sin_cos(turn_by);
                    let (ax, az) = turn((ax, az), (s, co));
                    let sprung = 0.17 + 0.05 * sin(down * 2.7);
                    let (bx, bz) = (ax.abs() - sprung, az.abs() - sprung);
                    let core = (bx * bx + bz * bz).sqrt();
                    let ruffle = 0.10
                        * smooth(0.0, 0.5, down)
                        * (0.6 + 0.6 * noise(v3(ax * 9.0, q.y * 6.5, az * 9.0)));
                    let d = (core - ruffle * smooth(0.0, 0.6, left)).abs() + 0.4 * (-left).max(0.0);
                    next = next.min((d * 0.6).max(0.018));
                    let k = exp(-d * d * 900.0);
                    let lace = 0.6 + 0.5 * noise(v3(ax * 22.0, q.y * 20.0, az * 22.0));
                    light += own.mix(c.light, 0.45) * (k * lace * 1.5);
                    thick += k * 0.55;
                }
            }
        }
        (light, thick, next)
    }

    /// Adds what the ray sees of it; `clear` is what still comes through.
    fn along(&self, ray: Ray, sea: &Sea, px: f32, light: &mut V3, clear: &mut f32) {
        // A ball around the bell and its threads.
        let low = self.long;
        let mid = v3(self.pull.0 * low * low * 0.25, -low * 0.5, 0.0);
        let centre = self.at + self.turn.of(mid) * self.size;
        let reach = (1.25 + low * 0.55) * self.size;
        let Some((a, b)) = through_ball(ray, centre, reach) else {
            return;
        };
        if b < 0.0 {
            return;
        }
        let k = 1.0 / self.size;
        let o = self.turn.back(ray.o - self.at) * k;
        let d = self.turn.back(ray.d);
        // Closer: the standing cylinder around them.
        let (mut t, mut end) = (a.max(0.0) * k, b * k);
        let wide = 1.25 + self.pull.0.abs() * low * low * 0.5;
        let aa = d.x * d.x + d.z * d.z;
        let bb = o.x * d.x + o.z * d.z;
        let cc = o.x * o.x + o.z * o.z - wide * wide;
        let h = bb * bb - aa * cc;
        if h <= 0.0 {
            return;
        }
        t = t.max((-bb - h.sqrt()) / aa.max(1e-9));
        end = end.min((-bb + h.sqrt()) / aa.max(1e-9));
        let least = (px * sea.eye.tan * t * 1.2).clamp(0.010, 0.30);
        let glow = sea.glow;
        for _ in 0..90 {
            if t > end || *clear < 0.02 {
                break;
            }
            let (l, thick, next) = self.matter(o + d * t, sea);
            let step = (next * 0.62).clamp(least, 0.30);
            *light += l * (step * *clear * glow * 2.6);
            *clear *= exp(-thick * step * 2.4);
            t += step;
        }
    }
}

impl Sea {
    fn water(&self, d: V3) -> V3 {
        let c = &self.cols;
        let up = smooth(-0.55, 0.75, d.y);
        let day = 1.0 / self.deep;
        let base = c.deep.mix(c.mist, up * up * 0.9 * day.min(1.4));
        // Shafts of light from the surface, fanning out from above.
        let y = (1.25 - d.y).max(0.05);
        let a = atan2(d.x, d.z);
        let fan = (a - self.lean) / y;
        let fan = fan + 0.10 * noise2(fan * 3.1, 0.7, self.sheet + 3);
        let shafts = 0.55
            + 0.30 * noise2(fan * 9.0, 0.3, self.sheet)
            + 0.28 * noise2(fan * 23.0, d.y * 0.8, self.sheet + 1)
            + 0.16 * noise2(fan * 57.0, d.y * 1.5, self.sheet + 2);
        let near = exp(-(a - self.lean) * (a - self.lean) * 1.8);
        let ray = pow(shafts.clamp(0.0, 1.5), 2.4) * up * up * (0.35 + 0.65 * near);
        base * 0.8 + c.mist.mix(c.light, 0.35) * (ray * 0.42 * day)
    }

    /// Specks drifting in the light.
    fn snow(&self, d: V3, px: f32) -> V3 {
        let mut sum = 0.0;
        for (k, (fine, size)) in [(3.5f32, 0.0085f32), (11.0, 0.0030), (26.0, 0.0012)]
            .into_iter()
            .enumerate()
        {
            let (u, v) = (atan2(d.x, d.z) * fine, d.y * fine);
            let (i, j) = (u.floor(), v.floor());
            let (a, b, c) = (i as i32, j as i32, self.sheet + 40 + k as i32);
            if hash(a, b, c) > 0.38 {
                continue;
            }
            let (x, y) = (
                0.15 + 0.7 * hash(a, b, c + 9),
                0.15 + 0.7 * hash(a, b, c + 19),
            );
            let off = ((u - i - x) * (u - i - x) + (v - j - y) * (v - j - y)).sqrt() / fine;
            let size = size.max(px * self.eye.tan * 0.5);
            let q = off / size;
            sum += exp(-q * q) * hash(a, b, c + 29) * [0.045, 0.10, 0.22][k];
        }
        self.cols.light * sum
    }
}

impl Stage for Sea {
    fn look(&self) -> Look {
        Look {
            exposure: 0.95,
            contrast: 1.30,
            colour: 1.22,
            bloom: 0.20,
            edges: 0.45,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let behind = self.water(ray.d);
        let mut out = V3::ZERO;
        let mut clear = 1.0;
        // They stand apart, so nearest first by their middles will do.
        let mut order = [(f32::MAX, 0usize); 16];
        let mut n = 0;
        for (i, j) in self.jellies.iter().enumerate() {
            let reach = (1.25 + j.long * 1.05) * j.size;
            if n < order.len() && through_ball(ray, j.at, reach).is_some_and(|(_, b)| b > 0.0) {
                order[n] = (j.at.dot(ray.d), i);
                n += 1;
            }
        }
        order[..n].sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(far, i) in &order[..n] {
            let mut light = V3::ZERO;
            let mut own = 1.0;
            self.jellies[i].along(ray, self, px, &mut light, &mut own);
            // The water between takes their light and adds its own.
            let veil = 1.0 - exp(-far.max(0.0) * 0.045 * (0.6 + 0.4 * self.deep));
            let day = behind * (0.35 * (1.0 - own));
            out += (light + day).mix(behind * (1.0 - own), veil) * clear;
            clear *= own;
        }
        (out + (behind + self.snow(ray.d, px)) * clear).into()
    }
}
