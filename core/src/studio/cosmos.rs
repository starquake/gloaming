//! Cosmos: a black hole, a galaxy, a nebula, a comet.

use super::light::{Eye, Ray, stars};
use super::maths::{Turn, hash};
use super::maths::{V3, atan2, cos, exp, fbm, fbm2, mix, noise, noise2, pow, sin_cos, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "cosmos",
    title: "Cosmos",
    about: "Deep space: a black hole, a galaxy, a nebula, a comet",
    style_hint: "What is out there",
    styles: &[
        Style {
            name: "blackhole",
            about: "a black hole bending the light of its own disc",
        },
        Style {
            name: "galaxy",
            about: "a spiral galaxy with its lanes of dust",
        },
        Style {
            name: "nebula",
            about: "clouds of gas lit by young stars",
        },
        Style {
            name: "comet",
            about: "a comet with its two tails",
        },
    ],
    palettes: &[
        Palette {
            name: "accretion",
            colours: [
                "#02030a", "#1c2c52", "#fff0d8", "#ff8a2a", "#ffc66a", "#5a8cff",
            ],
        },
        Palette {
            name: "hydrogen",
            colours: [
                "#050208", "#3a1838", "#ffeef4", "#ff4a7a", "#ffa86a", "#4ac8e8",
            ],
        },
        Palette {
            name: "oxygen",
            colours: [
                "#010709", "#0f3f4a", "#eafffb", "#2ac8b0", "#ffb35a", "#8a7aff",
            ],
        },
        Palette {
            name: "bluegiant",
            colours: [
                "#010310", "#1a2a6a", "#f0f6ff", "#4a86ff", "#9ad4ff", "#ff6ad0",
            ],
        },
        Palette {
            name: "embers",
            colours: [
                "#070202", "#4a1a10", "#ffe8c8", "#f04a1a", "#ffb040", "#c03a7a",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "stars",
            title: "Stars",
            hint: "How many there are around it",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "dust",
            title: "Dust",
            hint: "How much gas and dust there is",
            min: 0.2,
            max: 2.0,
        },
        Slider {
            key: "glow",
            title: "Glow",
            hint: "How bright it is",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "reach",
            title: "Size",
            hint: "How large it is in the picture",
            min: 0.7,
            max: 1.5,
        },
    ],
    switch: None,
    build,
};

/// Half the thickness of a galaxy.
/// The steps through a galaxy.
const STEPS: u8 = 9;

const THICK: f32 = 0.05;

const HOLE: usize = 0;
const GALAXY: usize = 1;
const NEBULA: usize = 2;

/// The nebula lies between these distances, in this many layers.
const NEAR: f32 = 2.6;
const FAR: f32 = 9.0;
const LAYERS: usize = 56;

/// A function of the place in the picture and the layer, worked out on a
/// lattice beforehand.
struct Layers {
    across: usize,
    down: usize,
    wide: f32,
    at: Vec<f32>,
}

impl Layers {
    /// Points to the height of the picture.
    const DOWN: usize = 96;
    /// A picture wider than this shows the same again, in the mirror.
    const WIDEST: f32 = 9.0;

    fn new(wide: f32, f: impl Fn(f32, f32, usize) -> f32 + Sync) -> Layers {
        let wide = wide.min(Layers::WIDEST);
        let down = Layers::DOWN + 3;
        let across = (Layers::DOWN as f32 * wide) as usize + 4;
        let mut at = vec![0.0; across * down * LAYERS];
        super::rows(&mut at, across, |n, row| {
            let (layer, j) = (n / down, n % down);
            for (i, out) in row.iter_mut().enumerate() {
                *out = f(
                    (i as f32 - 1.0) * 2.0 / Layers::DOWN as f32 - wide,
                    (j as f32 - 1.0) * 2.0 / Layers::DOWN as f32 - 1.0,
                    layer,
                );
            }
        });
        Layers {
            across,
            down,
            wide,
            at,
        }
    }

    fn at(&self, x: f32, y: f32, layer: usize) -> f32 {
        let half = Layers::DOWN as f32 * 0.5;
        // From edge to edge and back.
        let turn = (x + self.wide) / (4.0 * self.wide);
        let x = ((turn - turn.floor() - 0.5).abs() * -4.0 + 1.0) * self.wide;
        let u = ((x + self.wide) * half + 1.0).clamp(0.0, self.across as f32 - 1.01);
        let v = ((y + 1.0) * half + 1.0).clamp(0.0, self.down as f32 - 1.01);
        let (i, j) = (u as usize, v as usize);
        // Smoothly from point to point, or the lattice shows.
        let (u, v) = (u - i as f32, v - j as f32);
        let row = (layer * self.down + j) * self.across + i;
        let (a, b) = (&self.at[row..row + 2], &self.at[row + self.across..][..2]);
        mix(mix(a[0], a[1], u), mix(b[0], b[1], u), v)
    }
}

struct Space {
    eye: Eye,
    style: usize,
    cols: Colours,
    /// The place of the subject.
    at: V3,
    turn: Turn,
    many: f32,
    dust: f32,
    glow: f32,
    size: f32,
    /// Young stars in the nebula, or small galaxies far off.
    suns: Vec<(V3, V3, f32)>,
    /// The way the comet's tails go.
    away: V3,
    sheet: i32,
    drift: V3,
    /// The gas of the nebula.
    gases: Layers,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [many, dust, glow, size] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let sheet = b.sheet();
    let drift = v3(
        b.uniform(0.0, 40.0),
        b.uniform(0.0, 40.0),
        b.uniform(0.0, 40.0),
    );
    let mut space = Space {
        eye: Eye::new(V3::ZERO, v3(0.0, 0.0, 1.0), 0.42).panorama(),
        style: b.style,
        cols: c,
        at: V3::ZERO,
        turn: Turn::new(0.0, 0.0, 0.0),
        many,
        dust,
        glow,
        size,
        suns: Vec::new(),
        away: V3::UP,
        sheet: sheet % 90_000,
        drift,
        gases: Layers::new(0.0, |_, _, _| 0.0),
    };
    let spot = b.spot(side);
    let narrow = b.wide.min(1.6) / 1.6;
    match b.style {
        HOLE => {
            let far = 25.0 / (size * (0.55 + 0.45 * narrow));
            space.at = space.eye.ray(spot, b.uniform(-0.10, 0.16)).d * far;
            space.turn = Turn::new(b.uniform(0.10, 0.24), 0.0, side * b.uniform(0.06, 0.42));
        }
        GALAXY => {
            let far = 2.55 / (size * (0.6 + 0.4 * narrow));
            space.at = space.eye.ray(spot, b.uniform(-0.06, 0.10)).d * far;
            space.turn = Turn::new(
                b.side() * b.uniform(0.42, 0.95),
                0.0,
                side * b.uniform(0.2, 0.7),
            );
            for _ in 0..(5.0 + 5.0 * b.wide) as i32 {
                let (x, y) = (b.uniform(-b.wide, b.wide), b.uniform(-1.0, 1.0));
                let d = space.eye.ray(x, y).d;
                let axis = v3(b.uniform(-1.0, 1.0), b.uniform(-1.0, 1.0), 0.2).unit();
                space.suns.push((d, axis, b.uniform(0.006, 0.022)));
            }
        }
        NEBULA => {
            let count = (2.0 + 1.6 * b.wide) as i32;
            for i in 0..count {
                let (x, y) = if i == 0 {
                    (spot, b.uniform(-0.1, 0.35))
                } else {
                    (b.uniform(-b.wide, b.wide) * 0.9, b.uniform(-0.7, 0.8))
                };
                let p = space.eye.ray(x, y).d * b.uniform(4.2, 6.2);
                let tint = [c.light, c.accent, c.extra][(i % 3) as usize].mix(c.light, 0.35);
                space.suns.push((
                    p,
                    tint,
                    b.uniform(0.6, 1.2) * if i == 0 { 1.7 } else { 1.0 },
                ));
            }
        }
        _ => {
            space.at = space.eye.ray(spot, -0.34).d * 10.0;
            // The tails up and across, over the other half of the picture.
            let lean = b.uniform(0.75, 1.15);
            let (s, k) = sin_cos(lean);
            space.away = v3(-side * s, k, 0.25).unit();
        }
    }
    if b.style == NEBULA {
        let step = (FAR - NEAR) / LAYERS as f32;
        space.gases = Layers::new(b.wide, |x, y, layer| {
            space.gas(space.eye.ray(x, y).at(NEAR + step * layer as f32))
        });
    }
    Box::new(space)
}

impl Space {
    /// The stars and faint clouds behind everything.
    fn back(&self, d: V3, px: f32) -> V3 {
        let c = &self.cols;
        let q = d * 2.1 + self.drift;
        let cloud = fbm(q + V3::all(0.8 * noise(q * 1.7)), 4);
        let mut light = c.deep * 0.45;
        let veil = smooth(-0.15, 0.75, cloud);
        light += c.mist * (0.16 * veil * self.dust);
        light += c.main.mix(c.extra, smooth(-0.3, 0.4, noise(q * 0.7)))
            * (0.035 * veil * veil * self.dust);
        // More of them where the clouds are.
        let many = 0.034 * self.many * (0.5 + 1.1 * veil);
        let star = stars(d, many, self.sheet, px);
        let warm = noise(d * 90.0);
        let tint = c.light.mix(
            if warm > 0.0 { c.accent } else { c.extra },
            warm.abs() * 0.8,
        );
        light += tint * (star * 3.2);
        // A few near ones, with the cross a telescope gives them.
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (u, v) = (atan2(d.x, d.z) * 3.1, d.y * 3.1);
            let (a, b) = (u.floor() + i as f32 - 0.5, v.floor() + j as f32 - 0.5);
            let (a, b) = (a.floor(), b.floor());
            let pick = |k| hash(a as i32, b as i32, self.sheet + k);
            if pick(1) > 0.16 * self.many {
                continue;
            }
            let (x, y) = (
                (u - a - 0.2 - 0.6 * pick(2)) / 3.1,
                (v - b - 0.2 - 0.6 * pick(3)) / 3.1,
            );
            light += c.light.mix(c.extra, 0.6 * pick(4)) * (Self::spike(x, y, px) * pick(5));
        }
        light
    }

    /// A bright star, `x` and `y` from it as angles.
    fn spike(x: f32, y: f32, px: f32) -> f32 {
        let r = (x * x + y * y).sqrt();
        let w = px.max(0.0007);
        let cross = |a: f32, b: f32| exp(-(a / w) * (a / w)) * exp(-b.abs() * 60.0);
        1.6 * exp(-(r / (1.6 * w)) * (r / (1.6 * w)))
            + 0.6 * (cross(x, y) + cross(y, x))
            + 0.00002 / (r * r + 0.0001)
    }

    // --- The black hole ----------------------------------------------------

    /// The glowing gas of the disc at `p` in its plane, coming towards the
    /// eye as fast as `near` says.
    fn disc(&self, p: V3, near: f32) -> (V3, f32) {
        let c = &self.cols;
        let r = (p.x * p.x + p.z * p.z).sqrt();
        let (inner, outer) = (2.7, 6.0 + 4.5 * self.dust.sqrt());
        let edge = smooth(inner, inner + 0.5, r) * smooth(outer, outer * 0.45, r);
        if edge <= 0.0 {
            return (V3::ZERO, 0.0);
        }
        // Wound up by turning faster inside.
        let a = atan2(p.z, p.x) + 11.0 / r.sqrt();
        let (s, k) = sin_cos(a);
        let q = v3(s * 1.1, r * 2.6, k * 1.1) + self.drift;
        let bands = fbm(q, 4) * 0.7 + 0.45 * noise2(r * 7.5, 0.5, self.sheet + 3);
        let thick = edge * smooth(-0.55, 0.65, bands);
        let hot = pow(inner / r, 1.35);
        let tint = c
            .main
            .mix(c.accent, smooth(0.10, 0.55, hot))
            .mix(c.light, smooth(0.45, 1.0, hot));
        // Brighter on the side that comes towards us.
        let lean = 1.0 + 0.55 * near;
        let boost = lean * lean * lean;
        let light = tint * (hot * 2.6 * boost * thick * self.glow);
        (light, (thick * 0.85).min(0.95))
    }

    fn hole(&self, ray: Ray, px: f32) -> V3 {
        // Space around it, in its own directions, its disc lying flat.
        let mut p = self.turn.back(ray.o - self.at);
        let mut v = self.turn.back(ray.d);
        // Straight on to where the bending starts.
        let along = -p.dot(v);
        let start = along - 15.0;
        if start > 0.0 {
            p += v * start;
        }
        let h = p.cross(v);
        let h2 = h.dot(h);
        let (mut light, mut left) = (V3::ZERO, 1.0f32);
        let mut nearest = 99.0f32;
        for _ in 0..170 {
            let r2 = p.dot(p);
            let r = r2.sqrt();
            nearest = nearest.min(r);
            if r < 1.0 {
                left = 0.0;
                break;
            }
            if r > 15.5 && p.dot(v) > 0.0 {
                break;
            }
            let step = (0.085 * r).clamp(0.04, 0.9);
            // The pull on light around a mass at rest.
            let pull = -1.5 * h2 / (r2 * r2 * r);
            let next_v = v + p * (pull * step);
            let next = p + next_v * step;
            if p.y * next.y < 0.0 {
                let k = p.y / (p.y - next.y);
                let at = p.mix(next, k);
                let flow = v3(-at.z, 0.0, at.x).unit();
                let (glow, thick) = self.disc(at, -flow.dot(v.unit()));
                light += glow * left;
                left *= 1.0 - thick;
                if left < 0.02 {
                    break;
                }
            }
            (p, v) = (next, next_v);
        }
        if left > 0.02 {
            light += self.back(self.turn.of(v.unit()), px) * left;
        }
        // Light that went round it once: a thin ring.
        let ring = exp(-((nearest - 1.55) / 0.05) * ((nearest - 1.55) / 0.05));
        light += self.cols.light * (0.35 * ring * left * self.glow);
        // The glow of the whole disc in the dust around.
        let off = (ray.d - self.at.unit()).len() * self.at.len();
        light + self.cols.main * (0.045 * self.glow * left * exp(-off * 0.17))
    }

    // --- The galaxy --------------------------------------------------------

    /// Its gas at a place in its own plane: arms of stars, glowing clouds
    /// and dust.
    fn arms(&self, p: V3) -> (f32, f32, f32) {
        let r = (p.x * p.x + p.z * p.z).sqrt();
        let a = atan2(p.z, p.x) + self.drift.x;
        let wind = 2.0 * (a - 3.3 * super::maths::log2(r + 0.10));
        let q = v3(p.x * 4.2, p.y * 6.0, p.z * 4.2) + self.drift;
        let rough = fbm(q, 4);
        let fine = fbm(q * 3.1, 4);
        // Two long arms, and shorter pieces between them.
        let wave = cos(wind + 2.4 * rough) + 0.45 * cos(2.5 * wind + 3.0 * rough + 1.0);
        let arm = smooth(-0.3, 1.35, wave);
        let disc = exp(-r * 3.4) * smooth(1.45, 0.75, r);
        let clump = (0.62 + 1.1 * fine + 0.5 * rough).max(0.05);
        let stars = disc * (0.16 + 1.9 * arm * arm * arm) * clump;
        let lane = smooth(0.25, 1.0, cos(wind + 0.95 + 2.6 * rough));
        let dust = lane * smooth(-0.20, 0.30, fine) * smooth(0.02, 0.16, r) * smooth(1.15, 0.5, r);
        let nest = smooth(0.30, 0.62, fbm(q * 2.1 + V3::all(9.0), 3)) * arm * disc;
        (stars.max(0.0), dust, nest * smooth(0.08, 0.25, r))
    }

    fn galaxy(&self, ray: Ray, px: f32) -> V3 {
        let c = &self.cols;
        let mut light = self.back(ray.d, px);
        for &(at, axis, size) in &self.suns {
            // Others, much further away.
            let q = (ray.d - at) * (1.0 / size);
            let flat = q.dot(axis);
            let r = (q.dot(q) + flat * flat * 9.0).sqrt();
            if r < 5.0 {
                light += c.accent.mix(c.extra, hash((size * 1e5) as i32, 1, 1))
                    * (0.55 * exp(-r * 1.7) * self.many.min(1.0));
            }
        }
        let o = self.turn.back(ray.o - self.at);
        let d = self.turn.back(ray.d);
        // The slab it lies in.
        let (a, b) = ((-THICK - o.y) / d.y, (THICK - o.y) / d.y);
        let (a, b) = (a.min(b).max(0.0), a.max(b));
        let step = (b - a) / f32::from(STEPS);
        let mid = o + d * ((a + b) * 0.5);
        if mid.x * mid.x + mid.z * mid.z < 2.3 {
            for i in (0..STEPS).rev() {
                let p = o + d * (a + step * (f32::from(i) + 0.5));
                let (star, dust, nest) = self.arms(p);
                let flat = 1.0 - (p.y / THICK) * (p.y / THICK);
                let r = (p.x * p.x + p.z * p.z).sqrt();
                let tint = c
                    .accent
                    .mix(c.extra, smooth(0.05, 0.55, r))
                    .mix(c.light, 0.35);
                let long = step / (2.0 * THICK);
                // Behind the dust, redder and dimmer.
                let hide =
                    (4.2 * dust * flat * long * self.dust * smooth(0.6, 0.2, p.y.abs() / THICK))
                        .min(3.0);
                light = light * v3(exp(-hide), exp(-hide * 1.35), exp(-hide * 1.7));
                light += (tint * (2.3 * star) + c.main * (3.4 * nest)) * (flat * long * self.glow);
            }
        }
        // The ball of old stars in the middle.
        let b = o.dot(d);
        let off2 = (o.dot(o) - b * b).max(0.0);
        let core = exp(-off2.sqrt() * 9.0);
        let warm = c.accent.mix(c.light, 0.45 + 0.4 * core);
        light += warm * ((1.5 * core + 0.10 * exp(-off2.sqrt() * 2.6)) * self.glow);
        // Grains of it, as if some stars could be told apart.
        let r = (mid.x * mid.x + mid.z * mid.z).sqrt();
        if r < 1.5 {
            let grain = stars(ray.d * 1.31, 0.35 * exp(-r * 1.6), self.sheet + 77, px);
            light += c.light * (grain * 1.5 * self.glow);
        }
        light
    }

    // --- The nebula --------------------------------------------------------

    /// How much gas there is at a place, without its finest wisps.
    fn gas(&self, p: V3) -> f32 {
        let q = p * 0.62 + self.drift;
        let push = v3(
            noise(q * 0.9),
            noise(q * 0.9 + V3::all(5.2)),
            noise(q * 0.9 + V3::all(9.1)),
        );
        let n = fbm(q + push * 1.15, 4);
        // Hollow around the stars that blow it away.
        let mut open = 0.0;
        for &(at, _, size) in &self.suns {
            let d = p - at;
            open += 0.34 * exp(-d.dot(d) / (0.42 * size * size));
        }
        n - 0.02 - open
    }

    fn nebula(&self, ray: Ray, (x, y): (f32, f32), px: f32) -> V3 {
        let c = &self.cols;
        let step = (FAR - NEAR) / LAYERS as f32;
        let (mut light, mut left) = (V3::ZERO, 1.0f32);
        let mut before = 0.0;
        for i in 0..LAYERS {
            let coarse = self.gases.at(x, y, i);
            if coarse < -0.16 {
                before = coarse;
                continue;
            }
            let p = ray.at(NEAR + step * i as f32);
            let q = p * 3.3 + self.drift;
            // Threads: folds of the noise, not its hills.
            let wisp = 1.0 - 2.4 * fbm(q, 3).abs();
            let gas = coarse + 0.17 * (wisp - 0.45);
            let thick = (gas * 3.6).clamp(0.0, 1.0);
            if thick > 0.0 {
                let mut lit = c.mist * 0.05;
                for &(at, tint, size) in &self.suns {
                    let d = at - p;
                    let far = d.dot(d);
                    lit += tint * (0.85 * size * self.glow / (far * far * 0.9 + far * 0.5 + 0.10));
                }
                // Thin edges glow in the colours of the gas; deep inside
                // it is dark dust.
                let rim = smooth(0.85, 0.05, thick);
                let body = c
                    .main
                    .mix(c.extra, smooth(-0.30, 0.40, noise(p * 0.55 + self.drift)));
                let glow = lit * (body * (0.10 + 1.5 * rim) + c.accent * (0.55 * rim * rim));
                let hide = 1.0 - exp(-thick * step * (1.6 + 2.6 * self.dust));
                let fresh = 0.40 + 0.60 * smooth(-0.10, 0.16, gas - before);
                light += glow * (left * hide * fresh * 2.1);
                left *= 1.0 - hide;
                if left < 0.02 {
                    break;
                }
            }
            before = gas;
        }
        let mut out = light + self.back(ray.d, px) * left;
        for &(at, tint, size) in &self.suns {
            let d = at.unit();
            let (x, y) = (
                (atan2(ray.d.x, ray.d.z) - atan2(d.x, d.z)) * 0.5 / size,
                (ray.d.y - d.y) * 0.5 / size,
            );
            out += tint.mix(c.light, 0.6) * (3.0 * Self::spike(x, y, px * 1.2) * self.glow);
        }
        out
    }

    // --- The comet ---------------------------------------------------------

    fn comet(&self, ray: Ray, px: f32) -> V3 {
        let c = &self.cols;
        let mut light = self.back(ray.d, px);
        let far = self.at.len();
        // On the plane through it across the view.
        let q = ray.d * (far / ray.d.dot(self.at.unit())) - self.at;
        let ahead = self.at.unit();
        let flat = (self.away - ahead * self.away.dot(ahead)).unit();
        let across = ahead.cross(flat);
        let (u, v) = (q.dot(flat) / self.size, q.dot(across) / self.size);
        let r = (u * u + v * v).sqrt();
        // The tail of gas: straight, thin, in knots and threads.
        if u > -0.3 {
            let w = 0.055 + 0.050 * u.max(0.0);
            let k = v / w;
            let sway = 0.5 * noise2(u * 0.9, 1.5, self.sheet) * smooth(0.0, 4.0, u);
            let thread = fbm2((k + sway) * 2.1, u * 0.35, self.sheet + 5, 4);
            let body = exp(-(k + sway) * (k + sway) * 0.55);
            let fall = exp(-u.max(0.0) * 0.23) * smooth(-0.1, 0.4, u);
            let knots = 0.75 + 0.5 * noise2(u * 1.7, k * 0.6, self.sheet + 11);
            light += c.extra.mix(c.light, 0.18)
                * (0.95 * body * fall * knots * (0.45 + 1.3 * smooth(-0.35, 0.6, thread)))
                * self.glow;
            // The tail of dust: broad, curved, in bands.
            let bend = 0.060 * u.max(0.0) * u.max(0.0);
            let w = 0.10 + 0.24 * u.max(0.0);
            let k = (v - bend - 0.35 * w) / w;
            let body = exp(-k * k * if k < 0.0 { 3.4 } else { 1.1 });
            let fall = exp(-u.max(0.0) * 0.30) * smooth(-0.1, 0.5, u);
            let bands = 0.85 + 0.35 * noise2(u * 0.8 - k * 2.4, k * 1.2, self.sheet + 21);
            let grain = 0.92 + 0.2 * fbm2(u * 6.0, k * 9.0, self.sheet + 31, 3);
            light += c.accent.mix(c.light, 0.30)
                * (0.62 * self.dust * body * fall * bands * grain * self.glow);
        }
        // Its head.
        let bow = r * (1.0 + 0.3 * smooth(0.6, -0.6, u / r.max(1e-4)));
        light += (c.extra.mix(c.light, 0.45) * (0.55 * exp(-bow * 5.5))
            + c.light * (3.0 * exp(-bow * bow * 420.0) + 0.05 / (bow * bow + 0.03)))
            * self.glow;
        light
    }
}

impl Stage for Space {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                HOLE => 1.05,
                GALAXY => 1.2,
                NEBULA => 1.25,
                _ => 1.15,
            },
            bloom: 0.14,
            edges: 0.28,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let px = self.eye.tan * px;
        match self.style {
            HOLE => self.hole(ray, px),
            GALAXY => self.galaxy(ray, px),
            NEBULA => self.nebula(ray, (x, y), px),
            _ => self.comet(ray, px),
        }
        .into()
    }
}
