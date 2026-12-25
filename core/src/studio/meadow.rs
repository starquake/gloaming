//! Meadow: grass and flowers from close by, against the light.

use super::maths::{V3, atan2, exp, hash, mix, noise2, pow, sin, sin_cos, smooth};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::{PI, TAU};

pub(super) static SET: Set = Set {
    id: "meadow",
    title: "Meadow",
    about: "Grass and flowers from close by, against a low sun",
    style_hint: "What grows there",
    styles: &[
        Style {
            name: "daisies",
            about: "summer grass with daisies in it",
        },
        Style {
            name: "poppies",
            about: "poppies, the light shining through",
        },
        Style {
            name: "wheat",
            about: "ripe ears of wheat",
        },
        Style {
            name: "lavender",
            about: "rows of lavender at dusk",
        },
    ],
    palettes: &[
        Palette {
            name: "springgreen",
            colours: [
                "#0a1f10", "#9cc88a", "#fff6c8", "#4f9a2e", "#ffffff", "#ffd23a",
            ],
        },
        Palette {
            name: "goldenhour",
            colours: [
                "#1f1206", "#e8a860", "#ffe2a0", "#a88a2c", "#ff5a34", "#ffc860",
            ],
        },
        Palette {
            name: "alpine",
            colours: [
                "#081a24", "#8ec0e0", "#ffffff", "#3f8a58", "#5a7af0", "#f6f0ff",
            ],
        },
        Palette {
            name: "heather",
            colours: [
                "#160c26", "#c08ac0", "#ffd8b8", "#5a7a58", "#8a4ad8", "#f08ab8",
            ],
        },
        Palette {
            name: "frostgrass",
            colours: [
                "#0c1a24", "#b8ccd8", "#fff0e0", "#7a9a94", "#e4f0ff", "#c8b0d8",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "grass",
            title: "Grass",
            hint: "How dense it is",
            min: 0.3,
            max: 1.8,
        },
        Slider {
            key: "flowers",
            title: "Flowers",
            hint: "How many there are",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "blur",
            title: "Blur",
            hint: "How soft everything out of focus is",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "wind",
            title: "Wind",
            hint: "How far it bends everything over",
            min: 0.0,
            max: 2.5,
        },
    ],
    switch: None,
    build,
};

/// Stems at one distance.
struct Row {
    /// How large things are here, and where the ground is.
    size: f32,
    ground: f32,
    /// How far out of focus.
    soft: f32,
    /// How much air is in between: 0 to 1.
    air: f32,
    own: i32,
}

struct Field {
    rows: Vec<Row>,
    cols: Colours,
    style: usize,
    sheet: i32,
    grass: f32,
    flowers: f32,
    wind: f32,
    suns: Vec<(f32, f32)>,
    /// Blurred lights in the air: place, size, brightness.
    motes: Vec<(f32, f32, f32, f32)>,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [grass, flowers, blur, wind] = b.sliders;
    let sheet = b.sheet();
    let mut rows = Vec::new();
    let count = 9u8;
    for i in 0..count {
        let t = f32::from(i) / f32::from(count - 1);
        // From far and small to near and large; the seventh is sharp.
        let size = 0.19 * pow(7.2, t);
        let off = (t - 0.70) / 0.70;
        rows.push(Row {
            size,
            ground: -0.34 - 0.68 * t * t - 0.10 * t,
            soft: 0.0085
                * blur
                * if off > 0.12 {
                    (off - 0.12) * 9.0
                } else {
                    (-off).max(0.0) * (1.0 - 0.45 * t)
                },
            air: pow(1.0 - t, 1.9) * 0.72,
            own: sheet + 100 * i32::from(i),
        });
    }
    let side = b.side();
    let suns = if b.wide > 2.5 {
        vec![(b.spot(side) + 0.1 * b.wide, b.uniform(0.12, 0.34))]
    } else {
        vec![(side * b.uniform(0.2, 0.55) * b.wide, b.uniform(0.14, 0.36))]
    };
    let motes = (0..(26.0 * b.wide) as usize)
        .map(|_| {
            let near = b.uniform(0.0, 1.0);
            (
                b.uniform(-b.wide, b.wide),
                b.uniform(-0.75, 0.75),
                mix(0.004, 0.030, near * near) * (0.3 + 0.7 * blur),
                b.uniform(0.25, 1.0),
            )
        })
        .collect();
    Box::new(Field {
        rows,
        cols: b.cols,
        style: b.style,
        sheet,
        grass,
        flowers,
        wind,
        suns,
        motes,
    })
}

impl Field {
    /// The low sun and the land behind, all far out of focus.
    fn behind(&self, x: f32, y: f32) -> V3 {
        let c = &self.cols;
        let near = self.near(x, y);
        let up = smooth(-0.35, 1.0, y);
        let mut out = c.mist.mix(c.light, 0.45 - 0.35 * up) * (0.40 - 0.16 * up);
        out += c.light * (0.95 * exp(-near * 3.1) + 3.2 * exp(-near * near * 95.0));
        // A line of trees, melted into the light.
        for (k, (high, fine)) in [(0.20f32, 1.1f32), (0.02, 1.9)].into_iter().enumerate() {
            let s = self.sheet + 700 + k as i32;
            let top =
                high + 0.20 * noise2(x * fine, 0.0, s) + 0.05 * noise2(x * fine * 3.4, 0.0, s);
            let on = smooth(0.10, -0.12, y - top) * [0.45, 0.62][k];
            let wood = c.main.mix(c.deep, 0.50).mix(c.mist, 0.42 - 0.12 * k as f32) * 0.42;
            out = out.mix(wood + c.light * (0.55 * exp(-near * 4.2)), on);
        }
        out
    }

    /// How far the sun is.
    fn near(&self, x: f32, y: f32) -> f32 {
        self.suns
            .iter()
            .map(|s| ((x - s.0) * (x - s.0) + (y - s.1) * (y - s.1)).sqrt())
            .fold(9.0, f32::min)
    }

    /// How far a stem at `x` has bent over sideways at `h` of its height.
    fn bent(&self, x: f32, h: f32, own: f32) -> f32 {
        let gust = 0.6 + 0.5 * noise2(x * 1.1, 0.5, self.sheet + 9);
        (self.wind * 0.26 * gust + (own - 0.5) * 0.42) * h * h
    }
}

/// How much of a place something covers whose edge is `d` away, blurred
/// over `soft`; `wide` is how wide the thing is.
fn cover(d: f32, soft: f32, wide: f32) -> f32 {
    smooth(soft, -soft, d) * (wide * 2.2 / (wide * 2.2 + soft)).min(1.0)
}

impl Field {
    /// The head of a flower at (`u`, `v`) from its stem's end, in sizes of
    /// itself: its colour and cover.
    fn head(&self, u: f32, v: f32, soft: f32, own: i32, glow: f32) -> Option<(V3, f32)> {
        let c = &self.cols;
        let pick = hash(own, 21, 1);
        match self.style {
            0 => {
                if u * u + v * v > 1.7 {
                    return None;
                }
                // A daisy, seen more or less from the side.
                let tilt = 0.34 + 0.60 * hash(own, 22, 1);
                let lean = (hash(own, 23, 1) - 0.5) * 0.7;
                let (s, co) = sin_cos(lean);
                let (u, v) = (u * co - v * s, (u * s + v * co) / tilt);
                let far = (u * u + v * v).sqrt();
                let a = atan2(v, u);
                let yellow = pick > 0.72;
                let many = if yellow { 5.0 } else { 17.0 };
                let k = a / TAU * many + pick;
                let i = k.floor();
                let off = (k - i - 0.5).abs() * 2.0;
                let long = 0.90 + 0.12 * hash(own, i as i32, 24);
                let petal = if yellow {
                    1.0 - 0.32 * off * off
                } else {
                    1.0 - 0.20 * off * off * off
                };
                let gap = if yellow {
                    0.0
                } else {
                    smooth(0.80, 1.0, off) * smooth(0.45, 0.9, far)
                };
                let d = far - long * petal;
                let on = cover(d * tilt.max(0.5), soft, 0.8)
                    * (1.0 - 0.75 * gap * smooth(0.25, 0.05, soft));
                let tint = if yellow {
                    c.extra
                } else {
                    c.accent.mix(c.light, 0.15)
                };
                let col = tint * (0.40 + 0.28 * far + glow * 0.75 - 0.12 * off);
                let heart = cover(
                    (u * u + (v - 0.10) * (v - 0.10) * 0.9).sqrt()
                        - if yellow { 0.18 } else { 0.32 },
                    soft,
                    0.3,
                );
                let dots = 0.82 + 0.25 * noise2(u * 17.0, v * 17.0, own);
                Some((
                    col.mix(
                        c.extra.mix(c.deep, 0.10) * (dots * (0.62 + 0.5 * glow)),
                        heart,
                    ),
                    on.max(heart),
                ))
            }
            1 => {
                if u.abs() > 1.35 || !(-0.75..1.35).contains(&v) {
                    return None;
                }
                // A cup of thin petals, seen from the side and a little
                // from above: the inside behind the rim, the front below it.
                let tint = if pick > 0.92 { c.extra } else { c.accent };
                let tilt = 0.16 + 0.34 * hash(own, 22, 1);
                let broad = 0.90 + 0.18 * hash(own, 23, 1);
                let frill = 0.055 * noise2(u * 4.2, 1.5, own) + 0.028 * noise2(u * 11.0, 2.5, own);
                let p = u / broad;
                let round = (1.0 - p * p).max(0.0).sqrt();
                let (rim, foot) = (0.40, -0.48);
                let front = rim - tilt * round + frill;
                let back = rim
                    + tilt * round * 1.15
                    + 0.075 * noise2(u * 3.1, 7.5, own)
                    + 0.022 * noise2(u * 13.0, 8.5, own);
                let floor = rim - (rim - foot) * pow(round, 0.62);
                let mut out: Option<(V3, f32)> = None;
                let inside = cover(
                    (v - back).max(front - 0.05 - v).max(u.abs() - broad),
                    soft,
                    0.8,
                );
                if inside > 0.0 {
                    let (a, b) = (p, (v - rim) / tilt);
                    let far = (a * a + b * b).sqrt();
                    let fold = noise2(atan2(b, a) * 7.0, far * 1.3, own + 1);
                    let col = tint * (0.24 + 0.13 * fold + 0.16 * far + 1.15 * glow);
                    let heart = smooth(0.62, 0.30, far + 0.10 * fold);
                    let dots = smooth(0.55, 0.8, hash((u * 24.0) as i32, (v * 24.0) as i32, own));
                    let dark = c.deep * 0.30 + c.main * (0.30 * dots * smooth(0.05, 0.02, soft));
                    out = Some((col.mix(dark, heart * 0.92), inside));
                }
                let cup = cover((v - front).max(floor - v), soft, 0.8);
                if cup > 0.0 {
                    // Folds run from the foot to the rim.
                    let k = (v - foot) / (front - foot).max(0.05);
                    let line = p / (0.35 + 0.65 * k.clamp(0.0, 1.0));
                    let fold = noise2(line * 6.5, k * 0.7, own + 2)
                        + 0.5 * noise2(line * 17.0, k * 0.9, own + 3);
                    // Where one petal lies over the next.
                    let seam = line - 0.62 * (hash(own, 24, 1) - 0.5) - 0.13 * k;
                    let over = smooth(0.0, 0.16, seam) * smooth(0.0, 0.4, k);
                    let col = tint
                        * ((0.17 + 0.17 * k + 0.09 * fold + 0.72 * glow) * (0.72 + 0.28 * over)
                            + 0.13 * smooth(0.10, 0.0, front - v));
                    let col = col.mix(c.deep * 0.4, smooth(0.30, -0.05, k) * 0.55);
                    out = Some(match out {
                        None => (col, cup),
                        Some((under, was)) => (under.mix(col, cup), was.max(cup)),
                    });
                }
                out
            }
            2 => {
                if u.abs() > 1.0 || !(-0.3..5.2).contains(&v) {
                    return None;
                }
                // An ear: grains one over another on both sides, with awns.
                let row = v * 1.75;
                let mut out: Option<(V3, f32)> = None;
                for k in [1.0f32, 0.0] {
                    let i = row.floor() - k;
                    if !(0.0..6.4).contains(&i) {
                        continue;
                    }
                    let base = i / 1.75;
                    let small = 1.0 - 0.055 * i;
                    for side in [-1.0f32, 1.0] {
                        let (p, q) = (
                            u - side * 0.20 * small,
                            v - base - if side > 0.0 { 0.28 } else { 0.0 },
                        );
                        let (s, co) = sin_cos(side * 0.34);
                        let (p, q) = (p * co - q * s, p * s + q * co);
                        let t = q / (0.92 * small);
                        if !(-0.1..1.1).contains(&t) {
                            continue;
                        }
                        let wide =
                            0.23 * small * (sin((t.clamp(0.0, 1.0) * 0.92 + 0.06) * PI)).max(0.0);
                        let on = cover(p.abs() - wide, soft, 0.22)
                            * smooth(-0.02 - soft, 0.02 + soft, t.min(1.0 - t));
                        if on <= 0.0 {
                            continue;
                        }
                        let ridge = (p / wide.max(0.02)).clamp(-1.0, 1.0);
                        let tint = c.main.mix(c.extra, 0.55 + 0.25 * hash(own, i as i32, 26));
                        let col = tint
                            * (0.36
                                + 0.20 * (1.0 - ridge * ridge)
                                + 0.12 * side * ridge
                                + glow * 0.9
                                - 0.16 * smooth(0.5, 0.0, t));
                        out = Some(match out {
                            None => (col, on),
                            Some((under, was)) => (under.mix(col, on), was.max(on)),
                        });
                    }
                }
                // The awns stand off, thin as hair.
                let fan = (u / (0.10 + 0.20 * v.max(0.0))) * 3.2;
                let near = (fan - fan.floor() - 0.5).abs() * (0.10 + 0.20 * v.max(0.0)) / 3.2;
                if fan.abs() < 3.2 && v > 0.5 {
                    let end = 4.9 - 0.25 * fan.abs() - 0.5 * hash(own, fan.floor() as i32, 27);
                    let on = cover(near - 0.010, soft, 0.010) * smooth(end, end - 0.5, v);
                    let col = c.extra.mix(c.light, 0.4) * (0.42 + glow * 1.3);
                    out = Some(match out {
                        None => (col, on),
                        Some((under, was)) => (under.mix(col, on * (1.0 - was)), was.max(on)),
                    });
                }
                out
            }
            _ => {
                if u.abs() > 1.1 || !(-0.9..5.4).contains(&v) {
                    return None;
                }
                // A spike: whorls of small florets, a gap under the last.
                let row = (v / 0.62).floor();
                let mut out: Option<(V3, f32)> = None;
                for k in [1.0f32, 0.0, -1.0] {
                    let i = row + k;
                    if !(-1.0..8.0).contains(&i) || (i == 0.0 && pick > 0.4) {
                        continue;
                    }
                    let small = 1.0 - 0.075 * i.max(0.0) - if i < 0.0 { 0.25 } else { 0.0 };
                    for j in 0..5u8 {
                        let n = (i as i32 + 3) * 7 + i32::from(j);
                        let at = (f32::from(j) - 2.0) * 0.23 * small;
                        let (p, q) = (
                            u - at - 0.06 * (hash(own, n, 28) - 0.5),
                            v - (i + 0.45) * 0.62 + 0.10 * at.abs()
                                - 0.16 * (hash(own, n, 29) - 0.5),
                        );
                        let r = (0.17 + 0.07 * hash(own, n, 30)) * small;
                        let far = (p * p * 1.4 + q * q * 0.62).sqrt();
                        let on = cover(far - r, soft, 0.18);
                        if on <= 0.0 {
                            continue;
                        }
                        let tint = c.accent.mix(c.extra, 0.45 * hash(own, n, 31));
                        let col = tint * (0.30 + 0.55 * smooth(-r, r, q) + glow * 0.85);
                        out = Some(match out {
                            None => (col, on),
                            Some((under, was)) => (under.mix(col, on), was.max(on)),
                        });
                    }
                }
                out
            }
        }
    }
}

impl Stage for Field {
    fn look(&self) -> Look {
        Look {
            exposure: 1.42,
            contrast: 1.48,
            colour: 1.25,
            bloom: 0.20,
            edges: 0.40,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let mut out = self.behind(x, y);
        let near = self.near(x, y);
        // Light coming through leaves near the sun.
        let glow = 0.07 + 0.95 * exp(-near * 1.6);
        let air = c.mist.mix(c.light, 0.35) * 0.34 + c.light * (0.55 * exp(-near * 2.8));
        for row in &self.rows {
            let z = row.size;
            let ground = row.ground + 0.10 * z * noise2(x * 0.8, 0.0, row.own);
            let v = (y - ground) / z;
            if v > 1.75 {
                continue;
            }
            let soft = px * 0.8 + row.soft;
            // The ground between the stems, dark and full.
            let full = smooth(
                0.42,
                -0.25,
                v + 0.10 * noise2(x / z * 4.0, 0.0, row.own + 1),
            );
            let base = c.main.mix(c.deep, 0.62) * (0.16 + 0.22 * glow);
            out = out.mix(base.mix(air, row.air), full * 0.92);
            // Blades, in two sets: many short ones, and a few tall.
            for (set, (pitch, tall, wide)) in [(0.052f32, 0.72f32, 0.0145f32), (0.17, 1.12, 0.0115)]
                .into_iter()
                .enumerate()
            {
                let s = row.own + 10 + set as i32;
                let pitch = pitch / self.grass;
                if v > tall * 1.3 {
                    continue;
                }
                let u = x / z;
                let reach =
                    (0.62 + 0.55 * self.wind * 0.26) * tall * (v / tall).clamp(0.05, 1.3) + 0.06;
                let shift = self.bent(x, (v / tall).clamp(0.0, 1.2), 0.5) * tall;
                let first = ((u - shift - reach) / pitch).floor() as i32;
                let last = ((u - shift + reach) / pitch).ceil() as i32;
                for i in first..=last {
                    let own = hash(i, 1, s);
                    let high = tall * (0.45 + 0.75 * hash(i, 2, s));
                    let h = v / high;
                    if !(-0.2..1.0).contains(&h) {
                        continue;
                    }
                    let root = (i as f32 + hash(i, 3, s)) * pitch;
                    let bend = self.bent(root * z, h.max(0.0), hash(i, 4, s)) * high * 1.6;
                    let slope = 1.0
                        + (2.0 * bend / (h.max(0.15) * high)) * (2.0 * bend / (h.max(0.15) * high));
                    let off = (u - root - bend) / slope.sqrt();
                    let w = wide
                        * (0.6 + 0.8 * own)
                        * (1.0 - h * h * h).max(0.0)
                        * (0.75 + 0.6 * (1.0 - h));
                    let on = cover((off.abs() - w) * z, soft, w * z);
                    if on <= 0.004 {
                        continue;
                    }
                    let tint = c.main.mix(
                        if self.style == 2 { c.extra } else { c.mist },
                        0.10 + 0.40 * own * own,
                    );
                    // One half of a blade is lit through, the other not.
                    let half = 0.78
                        + 0.34
                            * smooth(
                                -0.3,
                                0.3,
                                off / w.max(1e-4) * if own > 0.5 { 1.0 } else { -1.0 },
                            );
                    let deep = smooth(-0.15, 0.85, h);
                    let col = tint * ((0.035 + 0.24 * deep + 1.15 * glow * deep) * half)
                        + c.light * (0.06 * glow * deep);
                    out = out.mix(col.mix(air, row.air), on);
                }
            }
            if self.flowers <= 0.0 {
                continue;
            }
            // Flowers on their stems.
            let (pitch, tall, size) = match self.style {
                0 => (0.23f32, 1.02f32, 0.080f32),
                1 => (0.46, 1.14, 0.115),
                2 => (0.090, 1.02, 0.062),
                _ => (0.075, 0.94, 0.066),
            };
            let s = row.own + 40;
            let u = x / z;
            let pitch = pitch / self.flowers.max(0.2);
            let reach = 0.62 + 0.45 * self.wind * 0.6;
            let first = ((u - reach) / pitch).floor() as i32;
            let last = ((u + reach * 0.45) / pitch).ceil() as i32;
            for i in first..=last {
                if hash(i, 5, s) > 0.80 * self.flowers.min(1.0) + 0.05 {
                    continue;
                }
                let high = tall * (0.62 + 0.52 * hash(i, 2, s));
                let root = (i as f32 + hash(i, 3, s)) * pitch;
                let own = hash(i, 4, s);
                let h = v / high;
                let bend = |h: f32| self.bent(root * z, h, own) * high;
                if (0.0..1.0).contains(&h) {
                    let off = u - root - bend(h);
                    let w = 0.0062;
                    let on = cover((off.abs() - w) * z, soft, w * z);
                    if on > 0.004 {
                        let tint = c.main.mix(c.mist, 0.25);
                        let col = tint * (0.14 + 0.22 * h + 0.85 * glow * h);
                        out = out.mix(col.mix(air, row.air), on);
                    }
                }
                // The head follows the way the stem points.
                let top = root + bend(1.0);
                let (p, q) = (u - top, v - high);
                if p.abs() > size * 6.0 || q.abs() > size * 6.0 {
                    continue;
                }
                let lean = 2.0 * bend(1.0) / high;
                let l = 1.0 / (1.0 + lean * lean).sqrt();
                let (p, q) = ((p - q * lean) * l, (q + p * lean) * l);
                let size = size * (0.80 + 0.42 * hash(i, 6, s));
                let id = (own * 1e6) as i32;
                if let Some((col, on)) = self.head(p / size, q / size, soft / (size * z), id, glow)
                {
                    out = out.mix(col.mix(air, row.air * 0.85), on);
                }
            }
        }
        // Pollen and small flies in the light.
        for &(u, v, r, bright) in &self.motes {
            let (p, q) = (x - u, y - v);
            let far = p * p + q * q;
            if far < r * r * 1.5 {
                let far = far.sqrt();
                let lit = 0.10 + 0.9 * exp(-self.near(u, v) * 1.6);
                out += c.light
                    * (bright
                        * lit
                        * 0.42
                        * smooth(r * 1.08 + px, r * 0.86 - px, far)
                        * (0.75 + 0.4 * far / r));
            }
        }
        // The sun's veil over everything.
        out += c.light * (0.09 * exp(-near * 2.2));
        out.into()
    }
}
