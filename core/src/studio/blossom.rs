//! Blossom: flowering branches against the sky.

use super::marks::{Stroke, Strokes};
use super::maths::{V3, atan2, exp, fbm2, hash, mix, noise2, pow, sin, sin_cos, smooth, turn};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "blossom",
    title: "Blossom",
    about: "Branches against the sky, in flower, in autumn or under snow",
    style_hint: "Which season",
    styles: &[
        Style {
            name: "cherry",
            about: "spring, cherry blossom and falling petals",
        },
        Style {
            name: "maple",
            about: "autumn, maple leaves lit from behind",
        },
        Style {
            name: "snow",
            about: "winter, snow on bare branches, red berries",
        },
        Style {
            name: "magnolia",
            about: "night, magnolias and paper lamps",
        },
    ],
    palettes: &[
        Palette {
            name: "bluesky",
            colours: [
                "#2a1a1e", "#7fb8ea", "#fffaf0", "#4a3430", "#ffc4d6", "#ff7ba6",
            ],
        },
        Palette {
            name: "peach",
            colours: [
                "#2c1420", "#d8705f", "#ffe6c0", "#4a2a2c", "#fff0ea", "#f0507a",
            ],
        },
        Palette {
            name: "autumnfire",
            colours: [
                "#1f0d08", "#e6b27a", "#ffeab8", "#3a2218", "#f0641e", "#c81e1e",
            ],
        },
        Palette {
            name: "whitegrey",
            colours: [
                "#15181c", "#a9b6c2", "#ffffff", "#2e2c2c", "#f4f6fa", "#c8283a",
            ],
        },
        Palette {
            name: "nightbloom",
            colours: [
                "#050814", "#22386e", "#ffd9a0", "#2a2026", "#f6d6ec", "#c45aa8",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "bloom",
            title: "Bloom",
            hint: "How many flowers or leaves there are",
            min: 0.1,
            max: 2.0,
        },
        Slider {
            key: "branches",
            title: "Branches",
            hint: "How many reach into the picture",
            min: 0.4,
            max: 2.0,
        },
        Slider {
            key: "falling",
            title: "Falling",
            hint: "How much is in the air",
            min: 0.0,
            max: 2.5,
        },
        Slider {
            key: "blur",
            title: "Blur",
            hint: "How soft everything out of focus is",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

/// Branches at one distance, with what grows on them.
struct Tree {
    wood: Strokes,
    /// Flowers and leaves: places, as strokes without length.
    blooms: Strokes,
    soft: f32,
    /// How much air is in between: 0 to 1.
    air: f32,
}

struct Season {
    trees: Vec<Tree>,
    cols: Colours,
    style: usize,
    sheet: i32,
    bloom: f32,
    sun: (f32, f32),
    /// Lamps, or the discs of far lights: place, size, brightness.
    lamps: Vec<(f32, f32, f32, f32)>,
    /// What falls: place, size, blur, number.
    falling: Vec<(f32, f32, f32, f32, i32)>,
}

struct Grown {
    wood: Vec<Stroke>,
    blooms: Vec<Stroke>,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [bloom, branches, falling, blur] = b.sliders;
    let wide = b.wide;
    let sheet = b.sheet();
    let mut trees = Vec::new();
    let screens: &[f32] = if wide > 2.5 { &[-1.0, 1.0] } else { &[1.0] };
    let half = if wide > 2.5 { wide * 0.5 } else { wide };
    let edges: Vec<(f32, f32)> = screens
        .iter()
        .map(|s| {
            // On two screens they come in from the outer ends.
            let side = b.side();
            if wide > 2.5 {
                (s * wide * 0.5, *s)
            } else {
                (0.0, side)
            }
        })
        .collect();
    for (size, soft, air, many) in [
        (0.62f32, 0.016f32, 0.58f32, 2.2f32),
        (0.80, 0.0065, 0.26, 1.6),
        (1.0, 0.0, 0.0, 2.4),
        (2.1, 0.034, 0.0, 0.35),
    ] {
        let mut grown = Grown {
            wood: Vec::new(),
            blooms: Vec::new(),
        };
        for &(mid, side) in &edges {
            for _ in 0..(many * branches)
                .round()
                .max(if soft <= 0.0 { 1.0 } else { 0.0 }) as usize
            {
                // From the side or from above, always into the picture.
                let (at, way) = if b.rng.random() < 0.55 {
                    let y = b.uniform(-0.25, 0.95);
                    (
                        (mid + side * (half + 0.12), y),
                        if side > 0.0 { 3.05 } else { 0.09 } - side * b.uniform(-0.15, 0.50),
                    )
                } else {
                    let x = b.uniform(0.05, 1.0);
                    (
                        (mid + side * half * x, 1.14),
                        -1.57 - side * b.uniform(0.25, 0.95),
                    )
                };
                let long = b.uniform(0.75, 1.35) * size * half.min(1.5) * 0.92;
                let thick = 0.026 * size * b.uniform(0.7, 1.25);
                limb(b, &mut grown, at, way, long, thick, 0, size, bloom);
            }
        }
        let reach = 0.02 + soft;
        trees.push(Tree {
            wood: Strokes::new(grown.wood, reach, 0.05),
            blooms: Strokes::new(grown.blooms, reach, 0.05),
            soft: soft * blur,
            air,
        });
    }
    let side = b.side();
    let sun = (b.spot(side) + b.uniform(-0.2, 0.2), b.uniform(0.1, 0.55));
    let night = b.style == 3;
    let mut lamps = Vec::new();
    for _ in 0..(if night { 9.0 } else { 16.0 } * wide) as usize {
        let near = b.uniform(0.0, 1.0);
        lamps.push((
            b.uniform(-wide, wide),
            if night {
                b.uniform(-0.95, 0.35)
            } else {
                b.uniform(-1.0, 1.0)
            },
            mix(0.025, 0.095, near) * (0.35 + 0.65 * blur),
            b.uniform(0.2, 1.0),
        ));
    }
    let mut fall = Vec::new();
    for _ in 0..(30.0 * wide * falling * if b.style == 2 { 4.0 } else { 1.0 }) as usize {
        let near = b.uniform(0.0, 1.0);
        let near = near * near;
        fall.push((
            b.uniform(-wide, wide),
            b.uniform(-1.0, 1.0),
            if b.style == 2 {
                mix(0.0035, 0.012, near)
            } else {
                mix(0.014, 0.036, near)
            },
            0.020 * blur * (near - 0.25).abs(),
            b.sheet(),
        ));
    }
    Box::new(Season {
        trees,
        cols: b.cols,
        style: b.style,
        sheet,
        bloom,
        sun,
        lamps,
        falling: fall,
    })
}

/// A branch, those that leave it, and what grows on it.
#[allow(clippy::too_many_arguments)]
fn limb(
    b: &mut Brief,
    out: &mut Grown,
    from: (f32, f32),
    mut way: f32,
    long: f32,
    thick: f32,
    depth: u32,
    size: f32,
    bloom: f32,
) {
    let steps = ((long / size / 0.035) as usize).clamp(3, 48);
    let step = long / steps as f32;
    let mut at = from;
    let mut veer = 0.0f32;
    let mut side = b.side();
    let last = depth >= 2;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        // Crooked, as old wood is, and striving up again towards its end.
        veer = veer * 0.55 + b.uniform(-1.0, 1.0) * 0.17;
        let (s, c) = sin_cos(way);
        way += veer + 0.035 * t * c.signum() * if s < 0.6 { 1.0 } else { 0.0 };
        let (s, c) = sin_cos(way);
        let to = (at.0 + c * step, at.1 + s * step);
        let r = |t: f32| thick * (1.0 - 0.80 * t);
        out.wood.push(Stroke {
            a: at,
            b: to,
            ra: r(t),
            rb: r(t + 1.0 / steps as f32),
            tag: hash(i as i32, depth as i32, 7),
        });
        at = to;
        if depth < 3 && i > 1 && b.rng.random() < [0.42, 0.34, 0.20][depth as usize] {
            side = -side;
            let long = long * b.uniform(0.28, 0.55) * (1.0 - 0.45 * t);
            if long > 0.035 * size {
                let way = way + side * b.uniform(0.45, 1.0);
                limb(b, out, at, way, long, r(t) * 0.62, depth + 1, size, bloom);
            }
        }
        // Bunches along the thin wood and at its ends.
        let (share, count, wide) = match b.style {
            0 => (
                if last {
                    0.30
                } else {
                    0.10 * f32::from(u8::from(depth > 0))
                },
                4,
                0.052,
            ),
            1 => (
                if last {
                    0.42
                } else {
                    0.18 * f32::from(u8::from(depth > 0))
                },
                2,
                0.085,
            ),
            2 => (if last { 0.07 } else { 0.03 }, 3, 0.013),
            _ => (
                if i + 1 == steps && depth > 0 {
                    0.17
                } else {
                    0.004
                },
                1,
                0.150,
            ),
        };
        if b.rng.random() < f64::from(share * bloom) {
            for _ in 0..count {
                if count > 1 && b.rng.random() < 0.30 {
                    continue;
                }
                let r = wide * size * b.uniform(0.72, 1.15);
                let away = if count == 1 { 0.0 } else { wide * size * 1.1 };
                let hang = if b.style == 1 || b.style == 2 {
                    -0.6 * away
                } else {
                    0.0
                };
                let p = (
                    at.0 + b.uniform(-1.0, 1.0) * away,
                    at.1 + b.uniform(-1.0, 1.0) * away + hang,
                );
                out.blooms.push(Stroke {
                    a: p,
                    b: p,
                    ra: r,
                    rb: r,
                    tag: b.uniform(0.0, 1.0),
                });
            }
        }
    }
}

/// How much of a place something covers whose edge is `d` away.
fn cover(d: f32, soft: f32) -> f32 {
    smooth(soft, -soft, d)
}

impl Season {
    fn sky(&self, x: f32, y: f32) -> V3 {
        let c = &self.cols;
        let (dx, dy) = (x - self.sun.0, y - self.sun.1);
        let near = (dx * dx + dy * dy).sqrt();
        let up = y * 0.5 + 0.5;
        let cloud = fbm2(x * 0.55, y * 1.1, self.sheet, 4);
        if self.style == 3 {
            let mut out = c.deep.mix(c.mist, 0.75 - 0.55 * up) * 0.62;
            // A moon behind thin clouds.
            let veil = 0.75 + 0.35 * cloud;
            out += c.light.mix(c.mist, 0.35)
                * (0.95 * smooth(0.150, 0.142, near) * veil
                    + 0.24 * exp(-near * 3.4)
                    + 0.10 * exp(-near * 1.1));
            return out;
        }
        let mut out = c.mist.mix(c.light, 0.04 + 0.30 * smooth(1.0, 0.0, up)) * (0.62 + 0.06 * up);
        out = out.mix(c.light * 0.78, smooth(0.0, 0.75, cloud) * 0.45);
        out += c.light * (0.62 * exp(-near * 2.4) + 0.5 * exp(-near * near * 9.0));
        out * if self.style == 1 { 0.62 } else { 0.50 }
    }

    /// Bark: rough, darker below, lit from the sun's side.
    fn wood(&self, s: &Stroke, x: f32, y: f32, d: f32, along: f32) -> V3 {
        let c = &self.cols;
        let (u, v) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
        let l = (u * u + v * v).sqrt().max(1e-6);
        let r = mix(s.ra, s.rb, along);
        let side = ((x - s.a.0) * -v + (y - s.a.1) * u) / l / r.max(1e-6);
        // Which side of it is up.
        let up = side * if u >= 0.0 { 1.0 } else { -1.0 };
        let grain = fbm2(x * 60.0 + y * 22.0, y * 90.0, self.sheet + 3, 3);
        let round = (1.0 + d / r.max(1e-6)).clamp(0.0, 1.0);
        let lit = 0.20 + 0.42 * smooth(-0.6, 0.9, up) + 0.18 * grain;
        let col = c.main.mix(c.light, 0.10 + 0.08 * grain) * lit;
        col + c.light * (0.10 * round * round * round * smooth(0.0, 0.8, up))
    }

    /// A flower or leaf at (`u`, `v`) from its middle, in sizes of itself.
    fn bloom(&self, u: f32, v: f32, soft: f32, own: i32, lit: f32) -> Option<(V3, f32)> {
        let c = &self.cols;
        let pick = |k: i32| hash(own, k, 40);
        let (u, v) = turn((u, v), sin_cos(pick(1) * TAU));
        match self.style {
            1 => {
                // A maple leaf: seven pointed lobes with toothed edges.
                let v = v / (0.55 + 0.45 * pick(2));
                let far = (u * u + v * v).sqrt();
                if far > 1.05 {
                    return None;
                }
                let a = atan2(u, v);
                let k = a / TAU * 8.0;
                let lobe = k.round();
                let off = (k - lobe).abs() * 2.0;
                let long = [1.0f32, 0.93, 0.74, 0.46, 0.10][(lobe.abs() as usize).min(4)];
                let tooth = 0.05 * (1.0 - (far * 9.0 - (far * 9.0).floor() - 0.5).abs() * 2.0);
                // Each lobe narrows to a point.
                let edge = far / long;
                let wide = 0.95 * pow((1.0 - edge).max(0.0), 0.62)
                    + tooth * smooth(1.0, 0.7, edge)
                    + smooth(0.40, 0.22, far);
                let on = smooth(-soft * 3.0 - 0.02, soft * 3.0 + 0.02, wide - off)
                    * smooth(long + soft, long - soft, far);
                if on <= 0.0 {
                    return None;
                }
                let vein = smooth(0.10, 0.02, off * far) * smooth(0.95, 0.6, edge);
                let tint = c.accent.mix(c.extra, pick(3)).mix(c.light, 0.16 * pick(4));
                let col =
                    tint * (0.42 + 0.26 * pick(5) + 0.62 * lit - 0.10 * off) * (1.0 - 0.22 * vein)
                        + c.light * (0.10 * vein * lit);
                Some((col, on))
            }
            2 => {
                let far = (u * u + v * v).sqrt();
                let on = cover(far - 0.9, soft);
                if on <= 0.0 {
                    return None;
                }
                let round = (1.0 - far * far).max(0.0).sqrt();
                let col = c.extra * (0.22 + 0.55 * round)
                    + c.light
                        * (0.8
                            * smooth(
                                0.30,
                                0.10,
                                ((u + 0.25) * (u + 0.25) + (v - 0.3) * (v - 0.3)).sqrt(),
                            ));
                Some((col, on))
            }
            3 => {
                // A magnolia: a goblet of broad petals.
                let (u, v) = turn((u, v), sin_cos(-pick(1) * TAU + 0.5 * (pick(2) - 0.5)));
                let mut out: Option<(V3, f32)> = None;
                for (k, lean) in [-0.62f32, 0.62, -0.30, 0.34, 0.02].into_iter().enumerate() {
                    let open = 0.75 + 0.55 * pick(6);
                    let (p, q) = turn((u, v + 0.62), sin_cos(lean * open));
                    let t = q / (1.38 - 0.10 * k as f32 * 0.5);
                    if !(-0.02..=1.02).contains(&t) {
                        continue;
                    }
                    let w = 0.42
                        * pow((t * 1.02).clamp(0.0, 1.0), 0.55)
                        * pow((1.0 - t).max(0.0), 0.42)
                        * 1.35;
                    let on = cover(p.abs() - w, soft);
                    if on <= 0.0 {
                        continue;
                    }
                    let ridge = p / w.max(0.03);
                    let tint = c.accent.mix(c.extra, smooth(0.62, 0.0, t) * 0.75);
                    let line = noise2(p * 26.0, q * 2.0, own + k as i32);
                    let col = tint
                        * (0.24
                            + 0.26 * t
                            + 0.10 * k as f32 * 0.4
                            + 0.10 * (1.0 - ridge * ridge)
                            + 0.04 * line
                            + 0.42 * lit)
                        * (1.0 - 0.25 * smooth(0.75, 1.0, ridge.abs()));
                    out = Some(match out {
                        None => (col, on),
                        Some((under, was)) => (under.mix(col, on), was.max(on)),
                    });
                }
                out
            }
            _ => {
                // Five notched petals, seen more or less from the side.
                let tilt = 0.52 + 0.48 * pick(2);
                let v = v / tilt;
                let far = (u * u + v * v).sqrt();
                if far > 1.1 {
                    return None;
                }
                let a = atan2(v, u) / TAU * 5.0;
                let i = a.floor();
                let off = (a - i - 0.5).abs() * 2.0;
                let long = 0.88 + 0.14 * hash(own, i as i32, 41);
                let notch = 0.13 * smooth(0.22, 0.0, off);
                let rim = long * (1.0 - 0.42 * pow(off, 3.2)) - notch;
                let on = cover((far - rim) * tilt, soft.max(0.01));
                if on <= 0.0 {
                    return None;
                }
                let fold = noise2(a * 9.0, far * 2.0, own);
                let tint = c
                    .accent
                    .mix(c.light, 0.40 * smooth(0.2, 0.9, far) + 0.20 * pick(3))
                    .mix(c.extra, smooth(0.55, 0.05, far) * 0.90);
                let mut col =
                    tint * (0.30 + 0.24 * far + 0.08 * fold + 0.55 * lit - 0.30 * pow(off, 4.0));
                // Stamens: a star of threads with yellow ends.
                let k = atan2(v, u) / TAU * 14.0;
                let thread = (k - k.floor() - 0.5).abs() * far;
                let end = 0.36 + 0.12 * hash(own, k.floor() as i32, 42);
                col = col.mix(
                    c.light * 0.75,
                    smooth(0.045, 0.02, thread) * smooth(end, end - 0.04, far) * 0.7,
                );
                let (p, q) = ((k - k.floor() - 0.5) * far * 0.45, far - end);
                col = col.mix(
                    c.light.mix(c.extra, 0.35) * 0.85,
                    smooth(0.050, 0.030, (p * p + q * q).sqrt()),
                );
                Some((col, on))
            }
        }
    }
}

impl Stage for Season {
    fn look(&self) -> Look {
        Look {
            exposure: [1.45, 1.35, 1.40, 1.70][self.style],
            contrast: 1.50,
            colour: 1.25,
            bloom: 0.14,
            edges: 0.34,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let mut out = self.sky(x, y);
        let night = self.style == 3;
        // Far out of focus: more of the same trees, or lamps.
        if !night {
            let cloud = smooth(
                0.0,
                0.75,
                fbm2(x * 1.3 + 7.0, y * 1.3, self.sheet + 20, 3) + 0.22 * self.bloom,
            );
            let tint = match self.style {
                1 => c.accent.mix(c.extra, 0.3) * 0.55,
                2 => c.main.mix(c.mist, 0.65) * 0.55,
                _ => c.accent.mix(c.mist, 0.25) * 0.66,
            };
            out = out.mix(tint, cloud * 0.55);
        }
        for &(u, v, r, bright) in &self.lamps {
            let (p, q) = (x - u, y - v);
            let far = p * p + q * q;
            if far > r * r * 1.4 {
                continue;
            }
            let far = far.sqrt();
            let disc = smooth(r * 1.06 + px, r * 0.94 - px, far) * (0.72 + 0.35 * far / r);
            out += if night {
                c.light
                    .mix(c.extra, 0.4 * hash((bright * 999.0) as i32, 0, 1))
                    * (0.62 * bright * disc)
            } else {
                c.light.mix(c.accent, 0.4) * (0.13 * bright * disc)
            };
        }
        let (dx, dy) = (x - self.sun.0, y - self.sun.1);
        let near = (dx * dx + dy * dy).sqrt();
        let lit = if night {
            0.10 + 0.30 * exp(-near * 1.5)
        } else {
            0.35 + 0.65 * exp(-near * 1.1)
        };
        let air = self.sky(x, y);
        for tree in &self.trees {
            let soft = px * 0.75 + tree.soft;
            // The wood, and snow along its upper side.
            let (mut on, mut col, mut best) = (0.0f32, V3::ZERO, 9.0f32);
            for s in tree.wood.near(x, y) {
                let (d, along) = s.to(x, y);
                let thin = (s.ra * 2.0 / (s.ra * 2.0 + soft)).min(1.0);
                let k = cover(d, soft) * thin;
                if k > on {
                    on = k;
                }
                if d < best && k > 0.0 {
                    best = d;
                    col = self.wood(s, x, y, d, along);
                }
            }
            if on > 0.0 {
                out = out.mix(col.mix(air, tree.air), on);
            }
            if self.style == 2 {
                let mut snow = 0.0f32;
                let mut deep = 0.0f32;
                for s in tree.wood.near(x, y) {
                    let (u, v) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
                    let flat = u.abs() / (u * u + v * v).sqrt().max(1e-6);
                    let high = (0.0035 + 0.75 * s.ra.min(0.016)) * self.bloom.min(1.6) * flat;
                    let lump = 1.0 + 0.45 * noise2(x * 42.0, y * 12.0, self.sheet + 30);
                    let (d, _) = s.to(x, y - s.ra * 0.55 - high * 0.5);
                    let k = cover(d + s.ra - high * lump, soft) * smooth(0.25, 0.6, flat);
                    if k > snow {
                        snow = k;
                        deep = (-(d + s.ra - high * lump) / high.max(1e-4)).clamp(0.0, 1.0);
                    }
                }
                let white = c.light * (0.62 + 0.34 * deep) + c.mist * 0.05;
                out = out.mix(white.mix(air, tree.air * 0.8), snow);
            }
            // Flowers and leaves, each with a soft shadow on those below.
            for s in tree.blooms.near(x, y) {
                let r = s.ra;
                let (u, v) = ((x - s.a.0) / r, (y - s.a.1) / r);
                if u * u + v * v > 1.7 {
                    continue;
                }
                let shade = smooth(
                    1.25,
                    0.55,
                    ((u - 0.10) * (u - 0.10) + (v + 0.16) * (v + 0.16)).sqrt(),
                );
                out *= 1.0 - 0.26 * shade * (1.0 - tree.air);
                let own = (s.tag * 1e6) as i32;
                if let Some((col, on)) = self.bloom(u, v, soft / r, own, lit) {
                    out = out.mix(
                        col.mix(air, tree.air),
                        on * if tree.soft > 0.02 { 0.85 } else { 1.0 },
                    );
                }
            }
        }
        // Petals, leaves or snow in the air.
        for &(u, v, r, soft, own) in &self.falling {
            let (p, q) = ((x - u) / r, (y - v) / r);
            if p * p + q * q > 2.6 + 9.0 * soft / r {
                continue;
            }
            let soft = (soft + px) / r;
            if self.style == 2 {
                let far = (p * p + q * q).sqrt();
                out = out.mix(c.light * 0.95, cover(far - 0.8, soft.max(0.35)) * 0.85);
            } else if self.style == 1 {
                if let Some((col, on)) = self.bloom(p, q, soft, own, lit) {
                    out = out.mix(col, on / (1.0 + soft));
                }
            } else {
                let (p, q) = turn((p, q), sin_cos(hash(own, 1, 1) * TAU));
                let q = q / (0.28 + 0.5 * hash(own, 2, 1));
                let far = (p * p + q * q).sqrt();
                let on = cover(far - 0.85 + 0.12 * sin(p * 3.0), soft) / (1.0 + soft);
                let tint = c.accent.mix(c.extra, 0.30 * hash(own, 3, 1));
                out = out.mix(tint * (0.52 + 0.45 * lit + 0.12 * p), on);
            }
        }
        out.into()
    }
}
