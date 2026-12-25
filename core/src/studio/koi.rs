//! Koi: fish in a pond, seen from above.

use super::marks::cell;
use super::maths::{V3, atan2, exp, fbm2, hash, noise2, pow, sin, sin_cos, smooth, turn, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::{PI, TAU};

pub(super) static SET: Set = Set {
    id: "koi",
    title: "Koi",
    about: "Fish in a clear pond seen from above, among lily pads",
    style_hint: "What the pond holds",
    styles: &[
        Style {
            name: "koi",
            about: "large patterned koi, slow in the sun",
        },
        Style {
            name: "shoal",
            about: "many small fish turning together",
        },
        Style {
            name: "lotus",
            about: "pads and flowers over most of the water",
        },
        Style {
            name: "moon",
            about: "night, the moon on the water, pale fish",
        },
    ],
    palettes: &[
        Palette {
            name: "jadepond",
            colours: [
                "#04201c", "#2f7f70", "#fff2d0", "#ff5a26", "#fff6ea", "#4f9a48",
            ],
        },
        Palette {
            name: "ink",
            colours: [
                "#06080c", "#3a4654", "#f2f4f6", "#e23a2a", "#f4f1ea", "#39443f",
            ],
        },
        Palette {
            name: "tea",
            colours: [
                "#1c1206", "#7a6134", "#ffeec4", "#f08a24", "#fff4dc", "#7f8a3a",
            ],
        },
        Palette {
            name: "turquoise",
            colours: [
                "#03303f", "#2ab0b8", "#ffffff", "#ff7a3c", "#ffffff", "#2f9a6a",
            ],
        },
        Palette {
            name: "violetpond",
            colours: [
                "#120a2a", "#5a4a9c", "#ffd8e6", "#ff6a8a", "#ffeef6", "#3f6a7c",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "fish",
            title: "Fish",
            hint: "How many there are",
            min: 0.2,
            max: 2.5,
        },
        Slider {
            key: "ripples",
            title: "Ripples",
            hint: "How much the water moves",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "clear",
            title: "Clearness",
            hint: "How well you see the bottom",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "pads",
            title: "Lily Pads",
            hint: "How many float on the water",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

/// The spine of a fish is followed at this many places.
const SPINE: usize = 14;

struct Fish {
    /// From the nose to where the tail begins.
    spine: [(f32, f32); SPINE],
    long: f32,
    /// How deep it swims: 0 at the surface to 1 at the bottom.
    deep: f32,
    /// How it is patterned: its two colours, how much of each, and where.
    coat: (V3, V3, f32),
    dark: f32,
    own: i32,
    beat: f32,
}

struct Pad {
    at: (f32, f32),
    r: f32,
    turn: (f32, f32),
    own: i32,
    /// A flower stands on it.
    flower: bool,
}

struct Pond {
    fish: Vec<Fish>,
    pads: Vec<Pad>,
    /// Rings on the water: where, how wide.
    rings: Vec<(f32, f32, f32)>,
    moon: Option<(f32, f32)>,
    cols: Colours,
    sheet: i32,
    ripples: f32,
    clear: f32,
    light: (f32, f32),
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [fish, ripples, clear, pads] = b.sliders;
    let wide = b.wide;
    let area = wide.max(0.5);
    let style = b.style;
    let sheet = b.sheet();
    let mut shoal = Vec::new();
    let (many, least, most) = match style {
        1 => (34.0, 0.16, 0.26),
        2 => (3.2, 0.42, 0.62),
        3 => (4.0, 0.55, 0.90),
        _ => (5.4, 0.60, 1.05),
    };
    let many = (many * area * fish).round().max(1.0) as usize;
    // They swim round something, all much the same way.
    let hub = (b.side() * wide * 0.5, b.uniform(-0.3, 0.3));
    let round = b.side();
    for _ in 0..many {
        let long = b.uniform(least, most) * if wide < 0.8 { 0.7 } else { 1.0 };
        let mut best = (-9.0f32, (0.0, 0.0));
        for _ in 0..10 {
            let at = (b.uniform(-wide, wide), b.uniform(-0.95, 0.95));
            let apart = shoal
                .iter()
                .map(|f: &Fish| {
                    let m = f.spine[SPINE / 2];
                    let (dx, dy) = (m.0 - at.0, m.1 - at.1);
                    (dx * dx + dy * dy).sqrt() - 0.5 * f.long
                })
                .fold(9.0, f32::min);
            if apart > best.0 {
                best = (apart, at);
            }
        }
        let at = best.1;
        let (dx, dy) = (at.0 - hub.0, at.1 - hub.1);
        let way = atan2(dy, dx)
            + round * PI * 0.5
            + if style == 1 {
                0.8 * noise2(at.0 * 1.3, at.1 * 1.3, sheet) + b.uniform(-0.25, 0.25)
            } else {
                b.uniform(-0.8, 0.8)
            };
        // The body is a wave running back from a still head.
        let bend = b.uniform(-1.1, 1.1);
        let beat = b.uniform(0.0, TAU);
        let step = long * 0.80 / (SPINE - 1) as f32;
        let mut spine = [(0.0, 0.0); SPINE];
        let mut p = at;
        for (i, s) in spine.iter_mut().enumerate() {
            let t = i as f32 / (SPINE - 1) as f32;
            *s = p;
            let a = way + PI + bend * t + 0.62 * t * sin(beat - t * 4.2);
            let (sn, cs) = sin_cos(a);
            p = (p.0 + cs * step, p.1 + sn * step);
        }
        let c = &b.cols;
        let pick = b.rng.random() as f32;
        let coat = if style == 1 {
            (c.main.mix(c.light, 0.15 * pick), c.main, 0.1)
        } else if pick < 0.52 {
            (c.accent, c.main, b.uniform(0.35, 0.60))
        } else if pick < 0.68 {
            (c.main, c.accent, b.uniform(0.15, 0.35))
        } else if pick < 0.82 {
            (c.accent, c.deep.mix(c.mist, 0.12), b.uniform(0.35, 0.55))
        } else {
            (c.main.mix(c.light, 0.45), c.light, 0.35)
        };
        shoal.push(Fish {
            spine,
            long,
            deep: b.uniform(0.10, 0.75),
            coat,
            dark: if b.rng.random() < 0.4 { 1.0 } else { 0.0 },
            own: b.sheet(),
            beat,
        });
    }
    shoal.sort_by(|a, b| b.deep.total_cmp(&a.deep));
    let share = [1.0, 0.45, 3.6, 0.9][style];
    let mut leaves: Vec<Pad> = Vec::new();
    // In groups, thicker towards the edges.
    let groups: Vec<(f32, f32)> = (0..(2.2 * area).ceil() as usize)
        .map(|_| {
            let y = b.side() * b.uniform(0.45, 1.05);
            (b.uniform(-wide, wide) * 1.02, y)
        })
        .collect();
    for _ in 0..(14.0 * area * pads * share).round() as usize {
        let r = b.uniform(0.07, 0.21) * if style == 2 { 1.15 } else { 1.0 };
        for _ in 0..14 {
            let g = groups[b.rng.choice_index(groups.len())];
            let spread = if style == 2 { 0.85 } else { 0.42 };
            let (s, c) = sin_cos(b.uniform(0.0, TAU));
            let far = b.uniform(0.0, 1.0).sqrt() * spread;
            let at = (g.0 + c * far, g.1 + s * far);
            let free = leaves.iter().all(|p| {
                let (dx, dy) = (p.at.0 - at.0, p.at.1 - at.1);
                (dx * dx + dy * dy).sqrt() > (p.r + r) * 0.93
            });
            if free {
                leaves.push(Pad {
                    at,
                    r,
                    turn: sin_cos(b.uniform(0.0, TAU)),
                    own: b.sheet(),
                    flower: r > 0.10 && b.rng.random() < if style == 2 { 0.26 } else { 0.10 },
                });
                break;
            }
        }
    }
    let rings = (0..(2.0 * area).ceil() as usize)
        .map(|_| {
            (
                b.uniform(-wide, wide),
                b.uniform(-0.9, 0.9),
                b.uniform(0.10, 0.34),
            )
        })
        .collect();
    let moon = (style == 3).then(|| (b.spot(1.0) + 0.05, 0.30));
    Box::new(Pond {
        fish: shoal,
        pads: leaves,
        rings,
        moon,
        cols: b.cols,
        sheet,
        ripples,
        clear,
        light: (-0.52, 0.62),
    })
}

/// A fish at one place.
struct Seen {
    colour: V3,
    /// How much of it covers the place: 0 to 1.
    cover: f32,
}

impl Fish {
    /// Where (`x`, `y`) is on it: how far back from the nose (0 to 1 at the
    /// end of the spine, more in the tail), and how far to the side.
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        let mut best = (9e9f32, 0.0f32, 0.0f32);
        for i in 0..SPINE - 1 {
            let (a, b) = (self.spine[i], self.spine[i + 1]);
            let (px, py) = (x - a.0, y - a.1);
            let (bx, by) = (b.0 - a.0, b.1 - a.1);
            let l = bx * bx + by * by;
            let mut h = (px * bx + py * by) / l;
            // Beyond the nose and the tail the ends go straight on.
            if i > 0 {
                h = h.max(0.0);
            }
            if i < SPINE - 2 {
                h = h.min(1.0);
            }
            let (dx, dy) = (px - bx * h, py - by * h);
            let d = dx * dx + dy * dy;
            if d < best.0 {
                let side = (px * by - py * bx) / l.sqrt();
                best = (d, (i as f32 + h) / (SPINE - 1) as f32, side);
            }
        }
        (best.1, best.2)
    }

    /// Half its width, `t` of the way along.
    fn girth(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        // A blunt head, widest a third along, thin before the tail.
        let head = pow((t * 5.2).min(1.0), 0.55);
        let back = 1.0 - 0.80 * smooth(0.28, 1.0, t);
        self.long * 0.098 * head * back
    }

    fn near(&self, x: f32, y: f32) -> bool {
        let m = self.spine[SPINE / 2];
        let (dx, dy) = (x - m.0, y - m.1);
        dx * dx + dy * dy < self.long * self.long * 0.62
    }

    /// How dark its shadow is here.
    fn shade(&self, x: f32, y: f32) -> f32 {
        if !self.near(x, y) {
            return 0.0;
        }
        let (t, side) = self.place(x, y);
        let soft = 0.010 + 0.035 * (1.0 - self.deep);
        let wide = self.girth(t);
        let body =
            smooth(soft, -soft, side.abs() - wide) * smooth(1.35, 1.0, t) * smooth(-0.06, 0.0, t);
        body * 0.85
    }

    fn seen(&self, x: f32, y: f32, px: f32, c: &Colours) -> Option<Seen> {
        if !self.near(x, y) {
            return None;
        }
        let (t, side) = self.place(x, y);
        let l = self.long;
        let s = side.abs();
        let soft = px * 0.8;
        let wide = self.girth(t);
        let (base, spot, much) = self.coat;
        // Fins: thin, with rays, seen through.
        let mut fin = 0.0f32;
        let mut rays = 0.0f32;
        for (at, long, broad, back) in [
            (0.27f32, 0.155f32, 0.55f32, 0.55f32),
            (0.62, 0.075, 0.5, 0.8),
        ] {
            // In lengths, from where the fin joins the body.
            let (u, v) = ((t - at) * 0.8, (s - self.girth(at) * 0.72) / l);
            let flap = 0.14 * sin(self.beat + side.signum() * 0.9);
            let a = atan2(u, v.max(1e-4)) - back - flap;
            let far = (u * u + v * v).sqrt();
            let rim =
                long * (1.0 - 0.45 * (a / broad) * (a / broad)) * (1.0 + 0.04 * sin(a * 46.0));
            let on = smooth(broad + 0.05, broad - 0.05, a.abs())
                * smooth(rim + soft / l, rim - soft / l - 0.006, far)
                * smooth(-0.012, 0.0, v);
            if on > fin {
                fin = on;
                rays = sin(a * 62.0) * smooth(0.02, 0.07, far);
            }
        }
        // The tail fans out in two lobes and trails with the stroke.
        let u = (t - 0.97) * 0.8;
        if u > 0.0 {
            let sway = 0.35 * u * sin(self.beat - 4.6 - u * 9.0);
            let v = (side / l + sway) / (0.030 + 0.52 * u);
            let end = 0.25 * (0.62 + 0.38 * v.abs().min(1.0)) - 0.02 * sin(v * 19.0);
            let on = smooth(1.0 + soft / l * 8.0, 0.90, v.abs()) * smooth(end, end - 0.02, u);
            if on > fin {
                fin = on;
                rays = sin(v * 30.0) * smooth(0.0, 0.05, u);
            }
        }
        // The body.
        let body = smooth(soft, -soft, s - wide) * smooth(-0.004, 0.004, t) * smooth(1.02, 1.0, t);
        if body.max(fin) < 0.004 {
            return None;
        }
        let k = s / wide.max(1e-5);
        let (u, v) = (t * 5.0, side / l * 13.0);
        let patch = fbm2(u, v, self.own, 3) * 0.5 + 0.5;
        let edge = 0.5 + 0.55 * (0.5 - much);
        let on = smooth(edge - 0.02, edge + 0.02, patch);
        let mut tint = base.mix(spot, on);
        if self.dark > 0.0 {
            let ink = fbm2(u * 1.6 + 9.0, v * 1.4, self.own + 9, 3) * 0.5 + 0.5;
            tint = tint.mix(c.deep * 0.6, smooth(0.70, 0.73, ink));
        }
        // Scales: rows shifted by half, only on the back.
        let (p, q) = (t * l / 0.0125, side / 0.0125);
        let row = p.floor();
        let (a, b) = (p - row - 0.1, q + 0.5 * row - (q + 0.5 * row).floor() - 0.5);
        let scale = (a * a + b * b * 1.2).sqrt();
        let show = smooth(0.0065, 0.002, px)
            * smooth(0.18, 0.28, t)
            * smooth(1.0, 0.75, k)
            * smooth(1.0, 0.85, t);
        tint *= 1.0 + 0.22 * show * (0.5 - smooth(0.45, 1.05, scale));
        // Round: lighter along the back, a wet shine beside it.
        let round = (1.0 - k * k).max(0.0).sqrt();
        let wet = exp(-(k * side.signum() + 0.42) * (k * side.signum() + 0.42) * 26.0);
        let mut col = tint * (0.30 + 0.72 * round) + c.light * (0.16 * wet * smooth(0.05, 0.3, t));
        // The fin along the back.
        let ridge = smooth(0.05, 0.0, s / l / 0.10) * smooth(0.30, 0.38, t) * smooth(0.74, 0.62, t);
        col = col.mix(tint * 0.45, ridge * 0.6);
        // Eyes, and the line of the gills.
        let (e, f) = ((t - 0.085) * l * 0.8, s - self.girth(0.085) * 0.86);
        let eye = (e * e + f * f).sqrt();
        col = col.mix(
            c.deep * 0.25,
            smooth(l * 0.0105 + soft, l * 0.0105 - soft, eye),
        );
        let gill = ((t - 0.20 + 0.05 * k * k) / 0.006).abs();
        col *= 1.0 - 0.28 * smooth(1.6, 0.4, gill) * smooth(0.25, 0.6, k);
        let veil = base.mix(spot, 0.35).mix(c.light, 0.25) * (0.62 + 0.20 * rays);
        let thin = fin * (0.50 + 0.14 * rays);
        let cover = body + (1.0 - body) * thin;
        Some(Seen {
            colour: (col * body + veil * (thin * (1.0 - body))) * (1.0 / cover.max(1e-4)),
            cover,
        })
    }
}

impl Pond {
    /// How high the water stands.
    fn water(&self, x: f32, y: f32) -> f32 {
        let mut h = 0.5 * noise2(x * 2.1, y * 2.6, self.sheet + 1)
            + 0.26 * noise2(x * 4.7 + y, y * 5.3, self.sheet + 2)
            + 0.07 * noise2(x * 13.0, y * 12.0, self.sheet + 3);
        for &(u, v, r) in &self.rings {
            let (dx, dy) = (x - u, y - v);
            let far = (dx * dx + dy * dy).sqrt();
            if far < r * 1.4 {
                let near = (far - r) / (0.30 * r);
                h += 0.55 * sin((far - r) * 95.0) * exp(-near * near) * 0.35;
            }
        }
        h * self.ripples
    }

    /// The bright net the water throws on the bottom.
    fn net(&self, x: f32, y: f32) -> f32 {
        let (u, v) = (
            x * 3.1 + 0.55 * noise2(x * 1.9, y * 1.9, self.sheet + 5) * self.ripples.max(0.3),
            y * 3.1 + 0.55 * noise2(x * 1.9, y * 1.9, self.sheet + 6) * self.ripples.max(0.3),
        );
        let u = u + 0.12 * noise2(x * 9.0, y * 9.0, self.sheet + 7);
        let one = cell(u, v, self.sheet + 8, 0.9).edge;
        let two = cell(u * 1.55 + 4.0, v * 1.55, self.sheet + 11, 0.9).edge;
        let line = |e: f32| {
            let k = (1.0 - e * 2.6).max(0.0);
            k * k * k * k
        };
        line(one) * 0.75 + line(two) * 0.45
    }

    /// The bottom: rounded pebbles, moss between.
    fn bottom(&self, x: f32, y: f32) -> V3 {
        let c = &self.cols;
        let mut col = V3::ZERO;
        let mut left = 1.0f32;
        for (k, size) in [0.115f32, 0.062].into_iter().enumerate() {
            let s = self.sheet + 200 + 20 * k as i32;
            let cl = cell(x / size, y / size, s, 0.75);
            let (u, v) = (x / size - cl.at.0, y / size - cl.at.1);
            let dome = (1.0 - cl.far * cl.far * 2.4).max(0.0).sqrt();
            let on = smooth(0.03, 0.13, cl.edge) * if k == 0 && cl.own < 0.45 { 0.0 } else { 1.0 };
            let grey = c
                .mist
                .mix(c.light, 0.25 + 0.45 * hash((cl.own * 9999.0) as i32, 3, s));
            let grey = grey.mix(c.deep, 0.35 * cl.own);
            let lit = (0.40 + 0.6 * dome + 0.5 * (-u * 0.6 + v * 0.7)).max(0.05);
            let grain = 1.0 + 0.14 * noise2(x * 150.0, y * 150.0, s + 3);
            col += grey * (lit * grain * on * left);
            left *= 1.0 - on;
        }
        col += c.deep.mix(c.mist, 0.18) * (0.5 * left);
        let moss = smooth(-0.1, 0.6, fbm2(x * 1.4, y * 1.4, self.sheet + 240, 4));
        col.mix(c.extra.mix(c.deep, 0.55) * 0.5, moss * 0.55)
    }

    /// A lily pad or its flower here, with how much it covers.
    fn pad(&self, p: &Pad, x: f32, y: f32, px: f32) -> Option<(V3, f32)> {
        let c = &self.cols;
        let (dx, dy) = (x - p.at.0, y - p.at.1);
        if dx * dx + dy * dy > p.r * p.r * 1.35 {
            return None;
        }
        let (u, v) = turn((dx, dy), p.turn);
        let far = (u * u + v * v).sqrt() / p.r;
        let a = atan2(v, u);
        // The notch, from the edge almost to the middle.
        let gap = 0.10 + 0.13 * far;
        let cut = (a.abs() - gap) * far * p.r;
        let rim = 1.0 + 0.018 * sin(a * 7.0 + p.own as f32) + 0.012 * sin(a * 17.0);
        let on =
            smooth(px, -px, (far - rim) * p.r) * smooth(-px, px, cut).max(smooth(0.10, 0.05, far));
        if on <= 0.0 {
            return None;
        }
        let vein = {
            let k = a / TAU * 17.0;
            let fold = (k - k.floor() - 0.5).abs() * 2.0;
            smooth(0.90, 1.0, fold) * smooth(0.02, 0.2, far) * smooth(1.05, 0.7, far)
        };
        let own = hash(p.own, 1, 1);
        let mut tint = c
            .extra
            .mix(c.mist, 0.25 * own)
            .mix(c.light, 0.08 + 0.10 * own);
        let spot = fbm2(u / p.r * 2.5, v / p.r * 2.5, p.own, 4);
        tint *= 0.82 + 0.35 * spot;
        tint = tint.mix(
            c.main.mix(c.deep, 0.45),
            smooth(0.86, 1.0, far + 0.10 * spot) * 0.55 * own,
        );
        tint = tint.mix(c.light, vein * 0.16);
        // Slightly dished, so one side takes the light.
        let slope = (dx * self.light.0 + dy * self.light.1) / p.r;
        let lit = 0.72 - 0.38 * slope * far + 0.12 * vein;
        let curl = smooth(0.93, 0.99, far) * 0.28;
        let mut col = tint * (lit + curl);
        // Drops of water.
        let q = cell(u * 26.0, v * 26.0, p.own + 5, 0.8);
        if q.own < 0.10 {
            let r = 0.10 + 1.5 * q.own;
            let drop = smooth(r, r * 0.75, q.far);
            let glint = exp(-(q.far - 0.02) * (q.far - 0.02) * 300.0);
            col = col * (1.0 - 0.25 * drop) + c.light * (glint * 0.7 * drop);
        }
        Some((col, on))
    }

    /// A lotus: rings of petals, the inner ones smaller and higher.
    fn flower(&self, p: &Pad, x: f32, y: f32, px: f32) -> Option<(V3, f32)> {
        let c = &self.cols;
        let size = 0.62 * p.r.max(0.11);
        let (dx, dy) = (x - p.at.0 - 0.1 * size, y - p.at.1 - 0.1 * size);
        let far = (dx * dx + dy * dy).sqrt() / size;
        if far > 1.1 {
            return None;
        }
        let a = atan2(dy, dx) + hash(p.own, 5, 5) * TAU;
        let mut out: Option<(V3, f32)> = None;
        for ring in 0..4u8 {
            let k = f32::from(ring);
            let long = 1.0 - 0.21 * k;
            let many = 7.0 - k * 0.5;
            // Every ring twice: petals that lie under, and those over them.
            for half in 0..2u8 {
                let t = a / TAU * many + 0.5 * f32::from(half) + 0.31 * k;
                let i = t.floor();
                let off = (t - i - 0.5) * TAU / many;
                let (s, co) = sin_cos(off);
                let (along, side) = (far * co / long, far * s / long);
                if along <= 0.0 {
                    continue;
                }
                let wide = 0.56 * pow(along.min(1.0), 0.8) * pow((1.0 - along).max(0.0), 0.62);
                let d = (side.abs() - wide) * size * long;
                let on = smooth(px, -px, d);
                if on <= 0.0 {
                    continue;
                }
                let tip = smooth(0.25, 1.0, along);
                let petal = c.accent.mix(c.main.mix(c.light, 0.35), 0.12 + 0.62 * tip);
                let line = sin(side / wide.max(1e-3) * 11.0);
                let lit = 0.42 + 0.42 * along + 0.11 * k
                    - 0.30 * smooth(0.55, 1.0, side.abs() / wide.max(1e-3))
                    + 0.025 * line;
                let col = petal * lit;
                out = Some(match out {
                    None => (col, on),
                    Some((under, was)) => (under.mix(col, on), was.max(on)),
                });
            }
        }
        let heart = smooth(0.17, 0.14, far);
        let dots = 0.8 + 0.3 * noise2(dx / size * 26.0, dy / size * 26.0, 3);
        let gold = v3(1.0, 0.62, 0.12) * (0.75 * dots);
        out.map(|(col, on)| (col.mix(gold, heart), on))
    }
}

impl Stage for Pond {
    fn look(&self) -> Look {
        Look {
            exposure: if self.moon.is_some() { 1.5 } else { 1.6 },
            contrast: 1.32,
            colour: 1.22,
            bloom: 0.10,
            edges: 0.42,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let night = self.moon.is_some();
        let e = 0.006f32.max(px);
        let h = self.water(x, y);
        let (gx, gy) = (
            (self.water(x + e, y) - h) / e,
            (self.water(x, y + e) - h) / e,
        );
        // What lies `deep` is seen where the water bends the view to.
        let bent = |deep: f32| (x - gx * 0.0085 * deep, y - gy * 0.0085 * deep);
        let lamp = if night { 0.42 } else { 1.0 };
        let (bx, by) = bent(1.0);
        let net = self.net(bx, by);
        // Shadows on the bottom, from what swims and what floats.
        let mut dark = 0.0f32;
        for f in &self.fish {
            let away = 0.05 + 0.16 * (1.0 - f.deep);
            dark = dark.max(f.shade(bx + self.light.0 * -away, by + self.light.1 * away));
        }
        let float = |x: f32, y: f32, away: f32, soft: f32| {
            let (x, y) = (x - self.light.0 * away, y + self.light.1 * away);
            let mut dark = 0.0f32;
            for p in &self.pads {
                let (dx, dy) = (x - p.at.0, y - p.at.1);
                let far = (dx * dx + dy * dy).sqrt() - p.r;
                dark = dark.max(smooth(soft, -soft, far));
            }
            dark
        };
        dark = dark.max(float(bx, by, 0.20, 0.05) * 0.9);
        let sun = (1.0 - 0.72 * dark) * (0.55 + 1.15 * net);
        let mut out = self.bottom(bx, by) * c.light * (sun * 0.75 * lamp);
        // The water between: its colour, thicker where it is deeper.
        let depth = (0.62 + 0.30 * noise2(x * 0.6, y * 0.6, self.sheet + 30)) / self.clear;
        let body = c.mist.mix(c.deep, 0.55) * (0.42 * lamp);
        let through = |deep: f32| exp(-1.75 * depth * deep);
        out = out * V3::all(1.0).mix(c.mist, 0.32) * through(1.0) + body * (1.0 - through(1.0));
        for f in &self.fish {
            let (u, v) = bent(f.deep);
            if let Some(s) = f.seen(u, v, px, c) {
                let net = 0.78 + 0.42 * self.net(u, v) * (0.35 + 0.65 * f.deep);
                let shade = 1.0 - 0.62 * float(u, v, 0.20 * f.deep, 0.03);
                let lit = s.colour
                    * c.light.mix(V3::all(1.0), 0.4)
                    * (net * shade * if night { 0.62 } else { 0.92 });
                let t = through(f.deep * 0.75);
                out = out.mix(lit * t + body * (1.0 - t), s.cover);
            }
        }
        // The surface: sky, soft, in the slopes of the ripples.
        let slope = gx * self.light.0 + gy * self.light.1;
        let sky = c.mist.mix(c.light, 0.55);
        let cloud = 0.5 + 0.5 * fbm2(x * 0.7 + gx * 0.05, y * 0.7 + gy * 0.05, self.sheet + 40, 4);
        out += sky * ((0.014 + 0.020 * smooth(0.30, 0.9, cloud)) * lamp);
        out += c.light * (0.10 * smooth(1.2, 3.4, slope) * lamp);
        if let Some((mx, my)) = self.moon {
            // The moon, broken by the ripples.
            let (u, v) = (x - mx + gx * 0.0065, y - my + gy * 0.0065);
            let far = (u * u + v * v).sqrt();
            let face = 0.82 + 0.25 * fbm2(u * 7.0, v * 7.0, 5, 3);
            out += c.light * (0.95 * face * smooth(0.135, 0.125, far) + 0.13 * exp(-far * 4.5));
            let glint = smooth(
                0.985,
                1.0,
                1.0 - (gx * gx + gy * gy).sqrt() * 0.12 - (u * u * 0.9 + v * v * 0.10) * 0.8,
            );
            out += c.light * (0.05 * glint);
        }
        // Pads and flowers, on the water.
        let near = float(x, y, 0.018, 0.02);
        out *= 1.0 - 0.35 * near;
        for p in &self.pads {
            if let Some((col, on)) = self.pad(p, x, y, px) {
                out = out.mix(col * c.light * (0.62 * if night { 0.34 } else { 1.0 }), on);
            }
        }
        for p in self.pads.iter().filter(|p| p.flower) {
            let (dx, dy) = (x - p.at.0 + 0.04, y - p.at.1 + 0.05);
            let under = smooth(0.75 * p.r.max(0.11), 0.25 * p.r, (dx * dx + dy * dy).sqrt());
            out *= 1.0 - 0.42 * under;
            if let Some((col, on)) = self.flower(p, x, y, px) {
                out = out.mix(
                    col * c.light.mix(V3::all(1.0), 0.4) * if night { 0.55 } else { 1.0 },
                    on,
                );
            }
        }
        out.into()
    }
}
