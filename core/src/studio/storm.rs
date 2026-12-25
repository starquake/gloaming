//! Storm: thunderclouds over a plain.

use super::light::{Eye, Ray, orb};
use super::marks::{Stroke, Strokes};
use super::maths::{
    V3, atan2, exp, fbm, fbm2, hash, mix, noise, noise2, pow, sin, sin_cos, smooth, v3,
};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "storm",
    title: "Storm",
    about: "Thunderclouds over a plain, with rain and lightning",
    style_hint: "Which weather",
    styles: &[
        Style {
            name: "supercell",
            about: "one huge turning cloud, light below its edge",
        },
        Style {
            name: "shelf",
            about: "a rolling front from one side to the other",
        },
        Style {
            name: "lightning",
            about: "night, the clouds lit from inside",
        },
        Style {
            name: "rainbow",
            about: "the rain moving off, the sun behind you",
        },
    ],
    palettes: &[
        Palette {
            name: "slate",
            colours: [
                "#0e141b", "#6f8796", "#ffe0b0", "#46586a", "#e8a860", "#4d5a34",
            ],
        },
        Palette {
            name: "bruise",
            colours: [
                "#120c22", "#7a6aa0", "#ffc9a8", "#4a3f74", "#f07a6a", "#3f4a3a",
            ],
        },
        Palette {
            name: "greenish",
            colours: [
                "#07140f", "#6f9a86", "#f6f0b4", "#335a50", "#c9d46a", "#3a5226",
            ],
        },
        Palette {
            name: "goldbreak",
            colours: [
                "#17110e", "#93886f", "#ffd27a", "#5a5048", "#ff9a3c", "#8a6a26",
            ],
        },
        Palette {
            name: "greyday",
            colours: [
                "#101113", "#8f959b", "#f6f6f2", "#565b61", "#d0d3d6", "#4a4f4c",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "clouds",
            title: "Clouds",
            hint: "How much of the sky they cover",
            min: 0.4,
            max: 1.7,
        },
        Slider {
            key: "rain",
            title: "Rain",
            hint: "How hard it falls",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "bolts",
            title: "Lightning",
            hint: "How many bolts strike",
            min: 0.0,
            max: 3.0,
        },
        Slider {
            key: "glow",
            title: "Low Light",
            hint: "How strong the light along the horizon is",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Weather {
    eye: Eye,
    cols: Colours,
    style: usize,
    sheet: i32,
    /// The storm's middle on the ground, in kilometres.
    hub: V3,
    shift: V3,
    clouds: f32,
    rain: f32,
    glow: f32,
    /// Where the low light comes from.
    sun: V3,
    bolts: Strokes,
    /// Where each bolt leaves the cloud, and how bright it is.
    flashes: Vec<(V3, f32)>,
    road: f32,
}

/// The height of the clouds' floor and top.
const FLOOR: f32 = 0.95;
const TOP: f32 = 5.2;
/// How far above the horizon the middle of the picture is.
const RISE: f32 = 0.40;

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [clouds, rain, bolts, glow] = b.sliders;
    let tan = 0.56;
    let span = b.wide * tan;
    let side = b.side();
    let (s, c) = sin_cos(b.spot(side) * tan);
    let far = 7.6;
    let hub = v3(s * far, 0.0, c * far);
    let (s, c) = sin_cos((b.spot(side) - side * 0.88) * tan);
    let sun = v3(s, 0.045, c).unit();
    let mut strokes = Vec::new();
    let mut flashes = Vec::new();
    let many = [1.4, 1.0, 3.0, 0.0][b.style] * bolts * if b.wide > 2.5 { 1.7 } else { 1.0 };
    for i in 0..many.round() as usize {
        let x = if b.style == 2 {
            b.uniform(-0.92, 0.92) * b.wide
        } else {
            b.spot(side) + b.uniform(-0.55, 0.55)
        };
        let near = if i == 0 { 1.0 } else { b.uniform(0.35, 0.8) };
        let top = b.uniform(-0.06, 0.12);
        let from = (x, top);
        let to = (x + b.uniform(-0.35, 0.35), -RISE + 0.005);
        bolt(b, &mut strokes, from, to, 0.0052 * near, near, 0);
        let (s, c) = sin_cos(x * tan);
        let away = 6.5;
        let up = away * tan * (top + RISE) + 0.15;
        flashes.push((v3(s * away, up, c * away), near));
    }
    if b.style == 2 {
        // Others that stay in the clouds.
        for _ in 0..(2.0 + 2.0 * b.wide) as usize {
            let (s, c) = sin_cos(b.uniform(-1.0, 1.0) * span);
            let away = b.uniform(5.0, 12.0);
            flashes.push((
                v3(s * away, b.uniform(1.4, 2.8), c * away),
                b.uniform(0.2, 0.75) * bolts.min(1.5),
            ));
        }
    }
    Box::new(Weather {
        eye: Eye::new(v3(0.0, 0.012, 0.0), v3(0.0, 0.012, 1.0), tan).panorama(),
        cols: b.cols,
        style: b.style,
        sheet: b.sheet(),
        hub,
        shift: v3(b.uniform(0.0, 90.0), 0.0, b.uniform(0.0, 90.0)),
        clouds,
        rain,
        glow,
        sun,
        bolts: Strokes::new(strokes, 0.10, 0.05),
        flashes,
        road: b.spot(side) * tan * 0.7,
    })
}

/// A bolt from one place to another, splitting on its way down.
fn bolt(
    b: &mut Brief,
    all: &mut Vec<Stroke>,
    from: (f32, f32),
    to: (f32, f32),
    thick: f32,
    bright: f32,
    depth: u32,
) {
    let steps = if depth == 0 { 46 } else { 18 };
    let mut at = from;
    let mut veer = 0.0f32;
    for i in 0..steps {
        let left = (steps - i) as f32;
        veer = veer * 0.6 + b.uniform(-1.0, 1.0) * 0.011;
        let next = (
            at.0 + (to.0 - at.0) / left + veer + b.uniform(-1.0, 1.0) * 0.007,
            at.1 + (to.1 - at.1) / left,
        );
        let t = i as f32 / steps as f32;
        let r = thick * (1.0 - if depth == 0 { 0.35 } else { 0.85 } * t);
        all.push(Stroke {
            a: at,
            b: next,
            ra: r,
            rb: r,
            tag: bright
                * if depth == 0 {
                    1.0
                } else {
                    0.42 * (1.0 - 0.7 * t)
                },
        });
        at = next;
        if depth < 2 && i > 3 && b.rng.random() < if depth == 0 { 0.17 } else { 0.10 } {
            let long = b.uniform(0.10, 0.34) / (depth + 1) as f32;
            let end = (
                at.0 + b.side() * b.uniform(0.35, 1.0) * long,
                (at.1 - long).max(to.1),
            );
            bolt(b, all, at, end, r * 0.45, bright * 0.7, depth + 1);
        }
    }
}

impl Weather {
    /// How thick the cloud is at `p`.
    fn cloud(&self, p: V3, octaves: u32) -> f32 {
        if p.y < 0.55 || p.y > TOP {
            return 0.0;
        }
        let q = p + self.shift;
        let body = match self.style {
            0 => {
                let d = p - self.hub;
                let r = (d.x * d.x + d.z * d.z).sqrt();
                let a = atan2(d.z, d.x);
                // Plates on one another, wider upwards, turning.
                let y = p.y - 0.10 * noise(v3(d.x * 0.8, 0.0, d.z * 0.8)) - 0.05 * sin(a * 2.0 + r);
                let plate = y * 2.7 + 0.10 * a;
                let plate = plate - plate.floor();
                let wide = 1.05
                    + 1.75 * smooth(0.75, 2.3, y)
                    + 0.34 * (1.0 - plate)
                    + 7.0 * smooth(2.7, 3.9, y);
                let wall = (wide - r) * 1.5;
                // The rest of the sky: a ragged ceiling.
                let deck =
                    smooth(2.9, 3.5, p.y) * (0.9 * noise(q * 0.33) + 0.75 * self.clouds - 0.55);
                wall.min((y - 0.80) * 9.0).max(deck)
            }
            1 => {
                // A front: its edge nearest in the middle, layered below.
                let edge = 5.2 + 0.035 * p.x * p.x + 0.55 * noise2(p.x * 0.33, 0.0, self.sheet);
                let y = p.y - 0.10 * noise2(p.x * 0.7, p.z * 0.5, self.sheet + 1);
                let plate = y * 3.4 + 0.05 * p.x;
                let plate = plate - plate.floor();
                let lip = edge + 0.75 * (y - 0.72) * (y - 0.72)
                    - 0.30 * (1.0 - plate) * smooth(2.2, 1.0, y);
                let front = (p.z - lip) * 1.25;
                let under = (y - 0.70 - 0.13 * (p.z - edge).clamp(0.0, 4.0)) * 6.0;
                let deck =
                    smooth(2.7, 3.2, p.y) * (0.8 * noise(q * 0.35) + 0.8 * self.clouds - 0.75);
                front.min(under).max(deck)
            }
            2 => {
                let base = FLOOR + 0.25 * noise2(q.x * 0.35, q.z * 0.35, self.sheet);
                let n = 0.95 * noise(v3(q.x * 0.36, q.y * 0.5, q.z * 0.36)) + 0.62 * self.clouds;
                n.min((p.y - base) * 3.5)
            }
            _ => {
                let base = 1.25;
                let n = 1.25 * noise(v3(q.x * 0.30, q.y * 0.42, q.z * 0.30)) + 0.55 * self.clouds
                    - 0.45;
                n.min((p.y - base) * 5.0) - 0.15 * (p.y - base).max(0.0)
            }
        };
        if body < -0.75 {
            return 0.0;
        }
        let near = match self.style {
            0 => {
                // Drawn out along the turning.
                let d = p - self.hub;
                let a = atan2(d.z, d.x) + p.y * 0.5;
                let (s, c) = sin_cos(a);
                let r = (d.x * d.x + d.z * d.z).sqrt();
                v3(c * 2.6 + r * 0.5, p.y * 2.9, s * 2.6 + r * 0.5) + self.shift
            }
            1 => v3(q.x * 0.85, q.y * 2.6, q.z * 1.25),
            _ => v3(q.x * 1.05, q.y * 1.5, q.z * 1.05),
        };
        (body + 0.80 * fbm(near, octaves)).clamp(0.0, 1.0)
    }

    fn sky(&self, d: V3) -> V3 {
        let c = &self.cols;
        let up = d.y.max(0.0);
        let near = d.dot(self.sun).max(0.0);
        if self.style == 2 {
            let low = exp(-up * 9.0);
            return c.deep * 0.55 + c.mist * (0.045 + 0.10 * low * self.glow);
        }
        let low = exp(-up * 7.5);
        let warm = c.accent.mix(c.light, 0.40) * (self.glow * low * (0.42 + 1.05 * pow(near, 5.0)));
        let high = c.mist * (0.30 + 0.34 * exp(-up * 3.0));
        let sun = c.light * (9.0 * orb(d, self.sun, 0.012) * self.glow);
        high + warm + if self.style == 3 { V3::ZERO } else { sun }
    }

    /// Where the rain falls: how much of it a ray goes through.
    fn curtain(&self, d: V3) -> f32 {
        let a = atan2(d.x, d.z);
        let hub = atan2(self.hub.x, self.hub.z);
        let lean = a + d.y * 0.22;
        let place = match self.style {
            0 => smooth(0.36, 0.10, (lean - hub - 0.12).abs()),
            1 => 0.45 + 0.55 * noise2(lean * 3.0, 1.0, self.sheet + 3),
            2 => smooth(0.05, 0.6, noise2(lean * 3.4, 1.0, self.sheet + 3)),
            _ => smooth(0.85, 0.15, (lean - hub).abs()) * 0.9,
        };
        let streak = 0.62
            + 0.38 * noise2(lean * 34.0, d.y * 0.9, self.sheet + 4)
            + 0.16 * noise2(lean * 120.0, d.y * 2.0, self.sheet + 5);
        (place * streak * self.rain).max(0.0)
    }

    fn ground(&self, ray: Ray, px: f32) -> V3 {
        let c = &self.cols;
        let t = -ray.o.y / ray.d.y;
        // In metres from here on.
        let p = ray.at(t) * 1000.0;
        let t = t * 1000.0;
        let wide = px * self.eye.tan * t * (1.0 + t / 12.0);
        let s = self.sheet;
        // Fields in strips, each with its crop and its rows. The camera is in
        // the middle of one: a border that runs under it would be a straight
        // line up the picture.
        let (u, v) = (p.x + 0.22 * p.z, p.z);
        let far = v / 260.0 + 0.5;
        let strip = (u / (170.0 + 90.0 * hash(far.floor() as i32, 3, s)) + 0.5).floor();
        let own = hash(strip as i32, far.floor() as i32, s);
        let crop = c
            .extra
            .mix(c.accent, 0.10 * own)
            .mix(c.deep, 0.08 * hash(strip as i32, far.floor() as i32, s + 1));
        let seen = |size: f32| smooth(size, size * 0.25, wide);
        let row = sin(u * 5.2) * seen(0.8);
        let tuft = noise2(p.x * 2.6, p.z * 1.1, s + 6) * seen(0.8)
            + 0.8 * noise2(p.x * 9.0, p.z * 3.0, s + 7) * seen(0.2);
        let wind = fbm2(p.x * 0.012, p.z * 0.007, s + 8, 4);
        let mut col = crop * (0.62 + 0.18 * row + 0.26 * tuft + 0.42 * wind);
        // A straight road to the storm.
        let (rs, rc) = sin_cos(self.road);
        let side = p.x * rc - p.z * rs + 1.2;
        let along = p.x * rs + p.z * rc;
        let on = smooth(3.4 + wide, 3.4 - wide, side.abs());
        if on > 0.0 {
            let grit = 1.0 + 0.16 * noise2(p.x * 14.0, p.z * 14.0, s + 9) * seen(0.12);
            let wet = smooth(-0.1, 0.5, fbm2(p.x * 0.5, p.z * 0.12, s + 10, 3));
            let mut road = c.mist.mix(c.deep, 0.62) * (0.55 * grit) + c.mist * (0.20 * wet);
            let dash = f32::from(u8::from((along / 9.0).fract() < 0.36));
            let line = smooth(0.09 + wide * 0.7, 0.05, side.abs()) * dash;
            let rim = smooth(0.08 + wide * 0.7, 0.03, (side.abs() - 3.05).abs());
            road = road.mix(
                c.light * 0.72,
                (line.max(rim * 0.75) * (0.14 / (0.14 + wide * 0.5))).min(1.0),
            );
            col = col.mix(road, on);
        }
        // Lit by the sky above it, by the low light, and by the bolts.
        let low = c.light * (0.42 * self.glow * smooth(-0.3, 0.9, wind + 0.25 * tuft + 0.4));
        let lamp = if self.style == 2 {
            let flash: f32 = self.flashes.iter().map(|f| f.1).sum();
            c.mist * 0.14 + c.light * (0.05 * flash.min(4.0))
        } else if self.style == 3 {
            c.light * (0.75 + 0.6 * smooth(-0.1, 0.5, wind)) + c.mist * 0.3
        } else {
            c.mist * 0.62 + low
        };
        col = col * lamp;
        let haze = 1.0 - exp(-t * 0.00022);
        let edge = self.sky(v3(ray.d.x, 0.004, ray.d.z).unit());
        col.mix(edge * if self.style == 2 { 1.0 } else { 0.55 }, haze)
    }
}

impl Stage for Weather {
    fn look(&self) -> Look {
        Look {
            exposure: [1.25, 1.2, 2.3, 1.10][self.style],
            contrast: 1.36,
            colour: 1.18,
            bloom: 0.14,
            edges: 0.40,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        // The view is moved up, not tilted, so the horizon stays straight.
        let ray = self.eye.ray(x, y + RISE);
        let d = ray.d;
        // Trees and hedges along the horizon.
        let a = atan2(d.x, d.z);
        let trees = 0.0028
            + 0.0032 * noise2(a * 60.0, 0.0, self.sheet + 11).max(0.0)
            + 0.0030
                * smooth(0.25, 0.6, noise2(a * 17.0, 0.0, self.sheet + 12))
                * (0.7 + 0.3 * noise2(a * 420.0, d.y * 400.0, self.sheet + 13));
        let mut out;
        if d.y < -0.0006 {
            out = self.ground(ray, px);
        } else {
            out = self.sky(d);
            // The clouds, from here to far away.
            let (from, to) = (
                (0.55 - ray.o.y) / d.y.max(0.004),
                (TOP - ray.o.y) / d.y.max(0.004),
            );
            let (from, to) = (from.max(1.2), to.min(19.0));
            if from < to {
                let steps = 60u8;
                let step = (to - from) / f32::from(steps);
                // Not the same start for every ray, or the steps show as bands.
                let start = 0.25 + 0.5 * hash((x / px) as i32, (y / px) as i32, 3);
                let mut left = 1.0f32;
                let mut sum = V3::ZERO;
                for i in 0..steps {
                    let t = from + (f32::from(i) + start) * step;
                    let p = ray.at(t);
                    let thick = self.cloud(p, 5);
                    if thick <= 0.005 {
                        continue;
                    }
                    let take = 1.0 - exp(-thick * step * 5.5);
                    let mut light = V3::ZERO;
                    if self.style == 2 {
                        for (at, bright) in &self.flashes {
                            let q = p - *at;
                            let near = q.dot(q);
                            light += c.light.mix(c.accent, smooth(0.2, 3.0, near) * 0.75)
                                * (bright * 0.62 * exp(-1.1 * thick) / (0.10 + near * 1.2));
                        }
                        light +=
                            c.main * 0.040 + c.mist * (0.030 * self.glow * smooth(2.0, 0.8, p.y));
                    } else {
                        // Towards the low light, and from the ground.
                        let l = if self.style == 3 {
                            v3(-0.35, 0.45, -0.85)
                        } else {
                            v3(self.sun.x * 0.9, -0.10, self.sun.z * 0.9)
                        };
                        let there = self.cloud(p + l * 0.30, 3);
                        let open = exp(-2.6 * there) * exp(-thick);
                        let near = d.dot(self.sun).max(0.0);
                        let low = smooth(3.0, 0.6, p.y);
                        let shape = 0.35 + 0.65 * smooth(0.75, 0.1, thick);
                        if self.style == 3 {
                            light +=
                                c.light * (1.35 * open) + c.main.mix(c.mist, 0.5) * (0.34 * shape);
                        } else {
                            light += c.accent.mix(c.light, 0.35)
                                * (open
                                    * self.glow
                                    * (0.10 + 1.25 * pow(near, 4.0))
                                    * (0.08 + 0.92 * low * low));
                            light += c.main * (0.21 * shape * shape * (0.30 + 0.70 * low))
                                + c.mist * (0.10 * shape * low);
                        }
                        for (at, bright) in &self.flashes {
                            let q = p - *at;
                            light +=
                                c.light * (bright * 0.30 * exp(-thick) / (0.10 + q.dot(q) * 2.0));
                        }
                    }
                    let haze = 1.0 - exp(-t * 0.026);
                    let air = self.sky(v3(d.x, d.y.min(0.10), d.z).unit())
                        * if self.style == 2 { 0.7 } else { 0.45 };
                    sum += light.mix(air, haze) * (take * left);
                    left *= 1.0 - take;
                    if left < 0.02 {
                        break;
                    }
                }
                out = out * left + sum;
            }
            // Rain between the clouds and the ground.
            let roof = match self.style {
                0 => 0.16,
                1 => 0.15,
                2 => 0.17,
                _ => 0.24,
            };
            let rain = self.curtain(d) * smooth(roof, roof * 0.55, d.y);
            let grey = c.main.mix(c.mist, 0.45) * if self.style == 2 { 0.10 } else { 0.30 };
            out = out.mix(grey, 1.0 - exp(-rain * 1.25));
            if self.style == 3 {
                // The bow stands opposite the sun, red outside.
                let back = v3(self.hub.x, -0.55, self.hub.z).unit();
                let angle = {
                    let k = d.dot(back).clamp(-1.0, 1.0);
                    atan2((1.0 - k * k).max(0.0).sqrt(), k) * 57.295_78
                };
                let bow = |at: f32, wide: f32| {
                    let band = |m: f32| {
                        let k = (angle - at - m * wide) / (wide * 0.55);
                        exp(-k * k)
                    };
                    v3(band(0.9), band(0.1), band(-0.75))
                };
                let k = 0.62 * (0.25 + 0.75 * self.rain.min(1.4)) * smooth(0.0, 0.05, d.y);
                out += bow(34.0, 1.25) * (0.42 * k)
                    + v3(1.0, 1.0, 1.0) * (0.055 * k * smooth(34.0, 30.0, angle));
                let two = bow(43.0, -1.7);
                out += two * (0.10 * k);
            }
            if d.y < trees {
                out = c.deep.mix(c.extra, 0.12) * 0.35;
                if self.style == 2 {
                    // Windows of a town far away.
                    let (i, j) = ((a * 900.0).floor(), (d.y * 900.0).floor());
                    let town = smooth(0.2, 0.7, noise2(a * 5.0, 3.0, self.sheet + 14));
                    if hash(i as i32, j as i32, self.sheet) < 0.10 * town {
                        out += c.accent.mix(c.light, 0.5) * 1.4;
                    }
                }
            }
        }
        // The bolts, and the light around them.
        if d.y > -0.004 {
            let (mut core, mut glow) = (0.0f32, 0.0f32);
            for s in self.bolts.near(x, y) {
                let (far, _) = s.to(x, y);
                core =
                    core.max(s.tag * smooth(px * 0.8, -px * 0.4, far) * (s.ra / (s.ra + px * 0.4)));
                glow = glow.max(s.tag * exp(-far.max(0.0) * 42.0) * smooth(0.10, 0.06, far));
            }
            let hide = smooth(0.36, 0.10, d.y);
            out += c.light * (core * 14.0 * mix(0.15, 1.0, hide))
                + c.light.mix(c.accent, 0.4) * (glow * glow * 0.75);
        }
        out.into()
    }
}
