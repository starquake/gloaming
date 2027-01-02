//! Lasers: a show, an optical table, a guarded corridor, a sky of light.

use super::light::{Eye, Ray, Skin, Walk, bar, block, drum, march, normal};
use super::maths::{V3, cos, exp, fbm, fbm2, hash, mix, noise2, sin, sin_cos, smin, smooth, v3};
use super::solid::{Around, detail};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "lasers",
    title: "Lasers",
    about: "Laser light in mist: a show, an optical table, a guarded corridor",
    style_hint: "Where the light is",
    styles: &[
        Style {
            name: "show",
            about: "fans of light over a crowd",
        },
        Style {
            name: "table",
            about: "beams between mirrors on an optical table",
        },
        Style {
            name: "corridor",
            about: "beams across a corridor, guarding something",
        },
        Style {
            name: "overhead",
            about: "a sheet of light overhead, cutting through smoke",
        },
    ],
    palettes: &[
        Palette {
            name: "argon",
            colours: [
                "#03060c", "#16324a", "#d8fff4", "#17e88f", "#1fa8ff", "#c8ff3a",
            ],
        },
        Palette {
            name: "ruby",
            colours: [
                "#0a0306", "#3a1420", "#ffe0dc", "#ff1f3a", "#ff7a1f", "#ff3ab0",
            ],
        },
        Palette {
            name: "krypton",
            colours: [
                "#05030f", "#2a1c5a", "#f0e4ff", "#8a3aff", "#ff2fd0", "#27d8ff",
            ],
        },
        Palette {
            name: "helium",
            colours: [
                "#070707", "#33302c", "#fff2d8", "#ffb01f", "#ff4a1a", "#fff07a",
            ],
        },
        Palette {
            name: "whitelight",
            colours: [
                "#04050a", "#26304a", "#f4f8ff", "#ff2a4a", "#2aff7a", "#3a7aff",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "beams",
            title: "Beams",
            hint: "How many there are",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "power",
            title: "Power",
            hint: "How bright they are",
            min: 0.3,
            max: 2.0,
        },
        Slider {
            key: "smoke",
            title: "Smoke",
            hint: "How uneven the air is that shows them",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "spread",
            title: "Spread",
            hint: "How far they fan out",
            min: 0.4,
            max: 1.6,
        },
    ],
    switch: None,
    build,
};

const SHOW: usize = 0;
const TABLE: usize = 1;
const CORRIDOR: usize = 2;

/// A beam from one place to another.
#[derive(Clone, Copy, Debug)]
struct Beam {
    a: V3,
    /// A unit direction and a length.
    d: V3,
    long: f32,
    light: V3,
    /// Half its width.
    wide: f32,
}

/// Something on the table.
#[derive(Clone, Copy, Debug)]
struct Mount {
    at: V3,
    /// The way its glass faces, across the table.
    way: (f32, f32),
    /// 0 a mirror, 1 a lens, 2 a cube, 3 the laser itself.
    kind: u8,
}

struct Hall {
    eye: Eye,
    style: usize,
    cols: Colours,
    beams: Vec<Beam>,
    mounts: Vec<Mount>,
    around: Around,
    /// Where the light of the show comes from.
    sources: Vec<(V3, V3)>,
    power: f32,
    smoke: f32,
    spread: f32,
    gem: V3,
    wide: f32,
    sheet: i32,
}

fn beam(a: V3, b: V3, light: V3, wide: f32) -> Beam {
    let d = b - a;
    let long = d.len();
    Beam {
        a,
        d: d * (1.0 / long.max(1e-6)),
        long,
        light,
        wide,
    }
}

/// Height of the beams over the table.
const LEVEL: f32 = 0.62;
/// Half the width of the corridor, and its height.
const HALF: f32 = 2.1;
const HIGH: f32 = 3.4;

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [many, power, smoke, spread] = b.sliders;
    let c = b.cols;
    let side = b.side();
    let mut hall = Hall {
        eye: Eye::new(v3(0.0, 1.7, -9.0), v3(0.0, 2.9, 0.0), 0.42),
        style: b.style,
        cols: c,
        beams: Vec::new(),
        mounts: Vec::new(),
        around: Around::new(&[], 0.0, 1.0, 1.0),
        sources: Vec::new(),
        power,
        smoke,
        spread,
        gem: V3::ZERO,
        wide: b.wide,
        sheet: b.sheet(),
    };
    match b.style {
        SHOW => show(b, &mut hall, many),
        TABLE => table(b, &mut hall, many),
        CORRIDOR => {
            hall.eye = Eye::new(v3(0.55 * side, 1.35, -5.4), v3(0.0, 1.45, 6.0), 0.40);
            hall.gem = v3(0.0, 1.40, 8.6);
            let count = (26.0 * many) as i32;
            for i in 0..count {
                let z = -1.6 + 9.4 * (i as f32 + b.uniform(0.0, 0.8)) / count as f32;
                let lean = b.uniform(-1.3, 1.3) * hall.spread;
                let (y0, y1) = (b.uniform(0.12, HIGH - 0.3), b.uniform(0.12, HIGH - 0.3));
                let light = c
                    .main
                    .mix(c.accent, f32::from(u8::from(b.rng.random() < 0.22)));
                hall.beams.push(beam(
                    v3(-HALF, y0, z - lean),
                    v3(HALF, y1, z + lean),
                    light,
                    0.0075,
                ));
            }
        }
        _ => {
            hall.eye = Eye::new(v3(0.0, 1.6, -9.0), v3(0.0, 2.35, 0.0), 0.44).panorama();
            let main = b.spot(side) * 9.0 * 0.44 * 1.6;
            hall.sources.push((v3(main, 3.05, 17.0), c.main));
            if b.wide > 2.5 || b.rng.random() < 0.5 {
                let x = -main - side * b.uniform(2.0, 4.0);
                hall.sources.push((v3(x, 3.25, 19.0), c.accent));
            }
            for (at, light) in hall.sources.clone() {
                let count = (13.0 * many) as i32;
                for i in 0..count {
                    let a = (i as f32 + 0.5) / count as f32 * 2.0 - 1.0;
                    let (s, k) = sin_cos(a * 0.95 * spread);
                    let to = at + v3(s, -0.012, -k) * 46.0;
                    hall.beams.push(beam(at, to, light, 0.014));
                }
            }
        }
    }
    Box::new(hall)
}

fn show(b: &mut Brief, hall: &mut Hall, many: f32) {
    let c = b.cols;
    let half = 24.0 * 0.42 * b.wide;
    let heads = ((b.wide * 2.6).round() as i32).max(3);
    let step = 2.0 * half / heads as f32;
    let way = b.uniform(-0.25, 0.25);
    let count = (9.0 * many).round().max(2.0) as i32;
    for i in 0..heads {
        let x = (i as f32 + 0.5) * step - half;
        // Pairs on both sides of the middle mirror each other.
        let mirror = if x < 0.0 { -1.0 } else { 1.0 };
        let row = (i - heads / 2).abs() % 2;
        let y = if row == 0 { 0.9 } else { 6.6 };
        let at = v3(x, y, 15.0);
        let light = if row == 0 { c.main } else { c.accent };
        hall.sources.push((at, light));
        let open = (0.50 + 0.22 * hash(row, 1, hall.sheet)) * hall.spread;
        let aim = mirror * (way + 0.25 * f32::from(u8::from(row == 0)));
        for k in 0..count {
            let a = aim + open * ((k as f32 + 0.5) / count as f32 * 2.0 - 1.0);
            let (s, u) = sin_cos(a);
            let lift = if row == 0 { u } else { -0.32 * u };
            let d = v3(s, lift, -0.62 - 0.2 * u).unit();
            let last = k == 0 || k + 1 == count;
            let light = if last { light.mix(c.extra, 0.7) } else { light };
            hall.beams.push(beam(at, at + d * 38.0, light, 0.022));
        }
    }
}

fn table(b: &mut Brief, hall: &mut Hall, many: f32) {
    let c = b.cols;
    hall.eye = Eye::new(v3(0.0, 6.4, -9.6), v3(0.0, 0.0, 0.9), 0.24);
    let (across, deep) = (11.5 * 0.24 * b.wide, 3.4);
    // Every beam wanders over the table from mirror to mirror; where two
    // cross they pass through each other.
    let paths = ((1.3 + 0.55 * b.wide) * many).round().max(1.0) as i32;
    let mut taken: Vec<(f32, f32)> = Vec::new();
    for i in 0..paths {
        let light = [c.main, c.accent, c.extra][(i % 3) as usize];
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let z = b.uniform(-deep * 0.7, deep);
        let mut at = v3(side * (across + 1.4), LEVEL, z);
        let mut way = v3(-side, 0.0, 0.0);
        let turns = (b.rng.randint(4, 7) as f32 * (0.6 + 0.4 * hall.spread)) as i32;
        for turn in 0..turns {
            // Along the holes: one way, then the other.
            let mut to = at;
            for _ in 0..20 {
                to = if way.x == 0.0 {
                    v3(at.x, LEVEL, b.uniform(-deep * 0.8, deep * 1.2))
                } else {
                    let x = b.uniform(-across, across) * 0.92;
                    v3(x, LEVEL, at.z)
                };
                let free = taken
                    .iter()
                    .all(|t| (t.0 - to.x).abs().max((t.1 - to.z).abs()) > 0.62);
                if free && (to - at).len() > 0.9 {
                    break;
                }
            }
            hall.beams.push(beam(at, to, light, 0.0085));
            let ahead = (to - at).unit();
            let next = if ahead.x == 0.0 {
                v3(b.side(), 0.0, 0.0)
            } else {
                v3(0.0, 0.0, b.side())
            };
            taken.push((to.x, to.z));
            let n = (next - ahead).unit();
            let kind = u8::from(turn + 1 < turns && b.rng.random() < 0.28) * 2;
            hall.mounts.push(Mount {
                at: v3(to.x, 0.0, to.z),
                way: (n.x, n.z),
                kind,
            });
            // A lens on the way now and then.
            let mid = (at + to) * 0.5;
            if (to - at).len() > 2.2 && b.rng.random() < 0.55 {
                hall.mounts.push(Mount {
                    at: v3(mid.x, 0.0, mid.z),
                    way: (ahead.x, ahead.z),
                    kind: 1,
                });
                taken.push((mid.x, mid.z));
            }
            if kind == 2 {
                // Half of it goes straight on.
                hall.beams
                    .push(beam(to, to + ahead * 30.0, light * 0.45, 0.007));
            }
            (at, way) = (to, next);
        }
        hall.beams.push(beam(at, at + way * 30.0, light, 0.0085));
    }
    let places: Vec<_> = hall.mounts.iter().map(|m| (m.at.x, m.at.z, 0.42)).collect();
    hall.around = Around::new(&places, 1.0, 0.5, 0.5);
}

impl Beam {
    /// How near a ray comes to it before `t`: the distance, and where along
    /// the ray and along the beam.
    fn near(&self, ray: Ray, t: f32) -> (f32, f32, f32) {
        let w = ray.o - self.a;
        let b = ray.d.dot(self.d);
        let (d, e) = (ray.d.dot(w), self.d.dot(w));
        let under = (1.0 - b * b).max(1e-6);
        let along = ((e - b * d) / under).clamp(0.0, self.long);
        // A ray that hits something right where it starts can have a `t`
        // a hair under zero, and `clamp` refuses a range that is upside down.
        let s = (along * b - d).clamp(0.0, t.max(0.0));
        let along = (e + s * b).clamp(0.0, self.long);
        let off = ray.at(s) - (self.a + self.d * along);
        (off.len(), s, along)
    }

    /// The light it leaves in the air along a ray.
    fn seen(&self, ray: Ray, t: f32, px: f32) -> (V3, V3) {
        let (off, s, along) = self.near(ray, t);
        // Never thinner than a pixel, but then paler.
        let wide = self.wide.max(0.8 * px * s);
        let thin = self.wide / wide;
        let q = off / wide;
        let core = if q < 4.0 { exp(-q * q) * thin } else { 0.0 };
        let halo = self.wide * self.wide / (off * off + 14.0 * self.wide * self.wide);
        // Longer in it when looking along it.
        let slant = 1.0
            / (1.0 - ray.d.dot(self.d) * ray.d.dot(self.d))
                .max(0.03)
                .sqrt();
        let white = self.light.mix(V3::all(self.light.max()), 0.55);
        let at = self.a + self.d * along;
        (
            (white * (core * 1.5) + self.light * (halo * 1.7 + core * 0.7)) * slant.min(2.5),
            at,
        )
    }

    /// The light it throws on a place with normal `n`.
    fn on(&self, p: V3, n: V3) -> V3 {
        let along = (p - self.a).dot(self.d).clamp(0.0, self.long);
        let to = self.a + self.d * along - p;
        let far = to.dot(to);
        let l = n.dot(to) / far.sqrt().max(1e-4);
        self.light * ((0.25 + 0.75 * l.max(0.0)) * self.wide / (far + 0.02))
    }
}

impl Hall {
    /// The beams along a ray up to `t`.
    fn beams(&self, ray: Ray, t: f32, px: f32) -> V3 {
        let mut sum = V3::ZERO;
        for b in &self.beams {
            let (light, at) = b.seen(ray, t, px);
            if light.max() < 0.002 {
                continue;
            }
            let puff = if self.style == TABLE {
                1.0
            } else {
                let q = v3(at.x * 0.9, at.y * 1.3, at.z * 0.9);
                (1.0 + 0.85 * self.smoke * fbm(q + V3::all((self.sheet % 53) as f32), 2)).max(0.1)
            };
            sum += light * puff;
        }
        sum * self.power
    }

    fn lit(&self, p: V3, n: V3) -> V3 {
        let mut sum = V3::ZERO;
        for b in &self.beams {
            sum += b.on(p, n);
        }
        sum * self.power
    }

    // --- The show ----------------------------------------------------------

    /// The people in front, dark against the light: how much of one is at
    /// a place of the picture.
    fn crowd(&self, x: f32, y: f32, px: f32) -> f32 {
        let mut most = 0.0f32;
        for row in 0..3i32 {
            let size = [0.115f32, 0.155, 0.21][row as usize];
            let base = [-0.60f32, -0.74, -0.92][row as usize];
            let u = x / (size * 1.55) + 0.37 * row as f32;
            for i in [u.floor() as i32, u.floor() as i32 - 1, u.floor() as i32 + 1] {
                let at = |k| hash(i, row * 9 + k, self.sheet);
                if at(0) < 0.12 {
                    continue;
                }
                let cx = (i as f32 + 0.5 - 0.37 * row as f32 + 0.35 * (at(1) - 0.5)) * size * 1.55;
                let cy = base + 0.30 * size * (at(2) - 0.3);
                let q = v3((x - cx) / size, (y - cy) / size, 0.0);
                let m = v3(q.x.abs(), q.y, 0.0);
                let head = v3(q.x * 1.22, q.y, 0.0).len() - 0.40;
                let head = if at(8) < 0.45 {
                    // Hair down to the shoulders.
                    smin(
                        head,
                        bar(m, v3(0.16, 0.0, 0.0), v3(0.24, -0.62, 0.0), 0.26, 0.20),
                        0.1,
                    )
                } else {
                    head
                };
                let neck = bar(q, v3(0.0, -0.2, 0.0), v3(0.0, -0.8, 0.0), 0.17, 0.20);
                let slope = bar(m, v3(0.0, -0.80, 0.0), v3(0.62, -1.08, 0.0), 0.16, 0.24);
                let body = block(q - v3(0.0, -5.0, 0.0), v3(0.80, 4.0, 1.0), 0.0);
                let mut d = smin(head.min(neck), slope.min(body), 0.18);
                if at(3) > 0.52 {
                    // An arm in the air, or two.
                    for s in [-1.0f32, 1.0] {
                        if s > 0.0 && at(4) > 0.55 {
                            continue;
                        }
                        let up = 0.7 + 0.8 * at(5);
                        let elbow = v3(s * (1.00 + 0.25 * at(6)), -0.25 - 0.3 * at(9), 0.0);
                        let hand = v3(s * (0.62 + 0.75 * at(7)), up, 0.0);
                        let arm = bar(q, v3(s * 0.66, -1.05, 0.0), elbow, 0.22, 0.15);
                        let arm = smin(arm, bar(q, elbow, hand, 0.15, 0.10), 0.08);
                        let palm = super::light::egg(
                            q - hand - v3(0.02 * s, 0.13, 0.0),
                            v3(0.12, 0.18, 0.12),
                        );
                        d = smin(d, smin(arm, palm, 0.06), 0.06);
                    }
                }
                most = most.max(smooth(px / size, -px / size, d));
            }
        }
        most
    }

    fn show(&self, x: f32, y: f32, px: f32) -> V3 {
        let c = &self.cols;
        let ray = self.eye.ray(x, y);
        let near = self.eye.tan * px;
        let far = 40.0;
        let mut light = c.deep * 0.35;
        // The rig: a truss, screens between the lamps.
        let t = (15.6 - ray.o.z) / ray.d.z;
        let p = ray.at(t);
        let screen = smooth(0.05, 0.0, (p.y - 3.7).abs() - 1.75);
        let half = 24.0 * 0.42 * self.wide * 0.86;
        let inside = screen * smooth(0.05, 0.0, p.x.abs() - half);
        if inside > 0.0 {
            // Bars of light on it, in dots.
            let (u, v) = (p.x * 7.0, p.y * 7.0);
            let wave = fbm2(u.floor() * 0.055, v.floor() * 0.11, self.sheet + 3, 3);
            let k = smooth(0.15, 0.6, sin(wave * 7.0 + u.floor() * 0.12).abs());
            let (fu, fv) = (u - u.floor() - 0.5, v - v.floor() - 0.5);
            let round = smooth(0.42, 0.30, (fu * fu + fv * fv).sqrt());
            let round = mix(0.5, round, detail(near * t * 7.0, 1.0));
            let tint = c.mist.mix(c.main, 0.5 + 0.5 * wave);
            light += tint * (inside * k * round * 0.13 * self.power);
        }
        for y in [0.35f32, 7.3] {
            let (u, v) = (p.x * 1.6 - (p.x * 1.6).floor(), (p.y - y) / 0.32);
            if v.abs() < 1.0 {
                let web = ((u * 2.0 - 1.0).abs() * 2.0 - 1.0 - v)
                    .abs()
                    .min(1.0 - v.abs());
                light = light.mix(c.deep * 0.2, 0.8 * smooth(0.22, 0.12, web));
            }
        }
        for &(at, tint) in &self.sources {
            let off = (ray.d - (at - ray.o).unit()).len();
            light += (tint.mix(V3::all(1.0), 0.6) * (0.00016 / (off * off + 0.00004))
                + tint * (0.0010 / (off * off + 0.012)))
                * self.power;
        }
        let mist = 0.5 + 0.5 * fbm2(ray.d.x * 3.0, ray.d.y * 5.0, self.sheet, 4);
        light += c.mist * (0.10 * mist * (0.4 + 0.6 * self.smoke));
        light += self.beams(ray, far, near);
        let dark = self.crowd(x, y, px);
        if dark > 0.0 {
            // The light of the stage along their edges.
            let edge = self.crowd(x, y + 0.012, px).min(dark);
            let rim = (dark - edge).max(0.0);
            let body = c.deep * 0.10 + c.main.mix(c.accent, 0.4) * (0.14 * rim * self.power);
            light = light.mix(body, dark);
        }
        light
    }

    // --- The table ---------------------------------------------------------

    fn mount(m: &Mount, p: V3) -> (f32, u8) {
        let q = p - m.at;
        // x along its glass, z the way it faces.
        let (x, z) = (q.x * m.way.1 - q.z * m.way.0, q.x * m.way.0 + q.z * m.way.1);
        let q = v3(x, q.y, z);
        let back = if m.kind == 0 { -0.075 } else { 0.0 };
        let foot = block(q - v3(0.0, 0.035, back), v3(0.20, 0.035, 0.11), 0.015);
        let post = drum(q - v3(0.0, 0.20, back), 0.045, 0.17, 0.008);
        let collar = drum(q - v3(0.0, 0.33, back), 0.066, 0.035, 0.008);
        let mut best = (foot.min(collar), 1);
        let mut add = |d: f32, what: u8| {
            if d < best.0 {
                best = (d, what);
            }
        };
        add(post, 2);
        let g = q - v3(0.0, LEVEL, 0.0);
        if m.kind == 2 {
            add(
                block(q - v3(0.0, LEVEL - 0.17, 0.0), v3(0.17, 0.02, 0.17), 0.008),
                1,
            );
            // Across the corner: the cube stands square to the beams.
            let k = std::f32::consts::FRAC_1_SQRT_2;
            let r = v3((g.x - g.z) * k, g.y, (g.x + g.z) * k);
            add(block(r, V3::all(0.145), 0.008), 4);
        } else {
            let flat = v3(g.x, g.z + if m.kind == 0 { 0.035 } else { 0.0 }, g.y);
            let hoop = drum(flat, 0.205, 0.035, 0.010).max(-drum(flat, 0.165, 0.2, 0.0));
            add(hoop, 1);
            add(
                drum(flat, 0.17, 0.018, 0.004),
                if m.kind == 0 { 3 } else { 4 },
            );
            if m.kind == 0 {
                // The screws it is turned with.
                let s = v3(g.x.abs() - 0.13, g.z + 0.115, g.y.abs() - 0.13);
                add(drum(s, 0.028, 0.05, 0.004), 2);
            }
        }
        best
    }

    fn things(&self, p: V3) -> (f32, u8) {
        let mut best = (p.y, 0);
        let (near, rest) = self.around.near(p);
        for &i in near {
            let d = Hall::mount(&self.mounts[usize::from(i)], p);
            if d.0 < best.0 {
                best = d;
            }
        }
        (best.0.min(rest), best.1)
    }

    fn table(&self, ray: Ray, px: f32, again: bool) -> (V3, f32) {
        let c = &self.cols;
        let near = self.eye.tan * px * 0.5;
        let walk = Walk {
            from: if again { 6.0 } else { 0.02 },
            to: 40.0,
            steps: 90,
            pace: 0.95,
            near,
        };
        let Some(t) = march(ray, walk, |p| self.things(p).0) else {
            // The dark room, with a lamp or two in it.
            let up = smooth(0.2, 0.9, ray.d.y);
            return (
                c.mist * (0.05 + 0.25 * up) + self.beams(ray, 40.0, near),
                40.0,
            );
        };
        let p = ray.at(t);
        let n = normal(p, (near * t).max(3e-4), |q| self.things(q).0);
        let what = self.things(p).1;
        let mut n2 = n;
        let (skin, share) = match what {
            0 => {
                // Holes in a grid, and the finish of the plate.
                let (u, v) = (p.x * 4.0, p.z * 4.0);
                let (fu, fv) = (u - u.round(), v - v.round());
                let r = (fu * fu + fv * fv).sqrt();
                let hole = smooth(0.15, 0.12, r);
                let rim = smooth(0.05, 0.0, (r - 0.155).abs());
                let brush = noise2(p.x * 3.0, p.z * 170.0, self.sheet);
                n2 = (n + v3(0.0, 0.0, 0.05 * brush * detail(near * t * 2.0, 0.006))).unit();
                n2 = (n2 + v3(fu, 0.0, fv) * (rim * 3.0)).unit();
                let tint = c.mist.mix(V3::all(0.2), 0.6) * (0.42 * (1.0 - 0.94 * hole));
                (
                    Skin {
                        tint,
                        rough: 0.34,
                        metal: 0.0,
                    },
                    0.45 * (1.0 - hole),
                )
            }
            1 => (
                Skin {
                    tint: V3::all(0.035),
                    rough: 0.36,
                    metal: 0.0,
                },
                0.3,
            ),
            2 => (
                Skin {
                    tint: v3(0.62, 0.63, 0.66),
                    rough: 0.22,
                    metal: 1.0,
                },
                0.7,
            ),
            3 => (
                Skin {
                    tint: v3(0.92, 0.94, 0.96),
                    rough: 0.03,
                    metal: 1.0,
                },
                1.0,
            ),
            _ => (
                Skin {
                    tint: V3::all(0.05),
                    rough: 0.04,
                    metal: 0.0,
                },
                1.0,
            ),
        };
        let v = -ray.d;
        let lit = self.lit(p, n2);
        let mut light = skin.tint * (lit * 1.8 + c.mist * 0.25);
        if what == 4 {
            // Glass, full of what passes through it.
            light += lit * 0.10 + self.table_air(p, ray.d) * 0.6;
        }
        for (l, tint) in [
            (v3(-0.45, 0.80, 0.40), c.light * 0.95),
            (v3(0.70, 0.55, -0.2), c.mist * 1.8),
        ] {
            light += skin.lit(n2, l.unit(), v) * tint;
        }
        let share = skin.mirror(n2.dot(v)) * share;
        if again && share.max() > 0.01 {
            let d = ray.d.mirror(n2);
            let d = (d + n * (0.02 - d.dot(n)).max(0.0)).unit();
            let o = p + n * 0.004;
            light += share * self.table(Ray { o, d }, px * 3.0, false).0;
        } else {
            light += share * c.mist * 0.12;
        }
        (light + self.beams(ray, t, near), t)
    }

    /// The beams through a glass at `p`, looking on along `d`.
    fn table_air(&self, p: V3, d: V3) -> V3 {
        self.beams(Ray { o: p, d }, 0.35, 0.004)
    }

    // --- The corridor ------------------------------------------------------

    fn corridor(&self, ray: Ray, px: f32, again: bool) -> V3 {
        let c = &self.cols;
        let near = self.eye.tan * px;
        // Out of the box: the nearest of its walls ahead.
        let out = |o: f32, d: f32, a: f32, b: f32| {
            if d > 1e-6 {
                (b - o) / d
            } else if d < -1e-6 {
                (a - o) / d
            } else {
                9e9
            }
        };
        let tx = out(ray.o.x, ray.d.x, -HALF, HALF);
        let ty = out(ray.o.y, ray.d.y, 0.0, HIGH);
        let tz = out(ray.o.z, ray.d.z, -12.0, 12.5);
        let mut t = tx.min(ty).min(tz);
        let plinth = |p: V3| {
            let q = p - v3(self.gem.x, 0.0, self.gem.z);
            let foot = block(q - v3(0.0, 0.48, 0.0), v3(0.32, 0.5, 0.32), 0.02);
            // A cut stone: two cones with flat faces.
            let g = (p - self.gem) * 0.52;
            let turn = super::maths::atan2(g.z, g.x) * 8.0 / TAU;
            let edge = cos((turn - turn.round()) * TAU / 8.0);
            let r = (g.x * g.x + g.z * g.z).sqrt() * edge;
            let stone = (r * 0.72 + g.y * 0.69 - 0.135)
                .max(r * 0.60 - g.y * 0.80 - 0.150)
                .max(g.y - 0.085);
            (foot, stone / 0.52)
        };
        let walk = Walk {
            from: 0.05,
            to: t,
            steps: 60,
            pace: 0.9,
            near: near * 0.5,
        };
        let far = ray.o.x + ray.d.x * ((self.gem.z - ray.o.z) / ray.d.z.max(1e-3));
        let hit = if (far - self.gem.x).abs() < 0.8 && ray.d.z > 0.0 {
            march(ray, walk, |p| {
                let (a, b) = plinth(p);
                a.min(b)
            })
        } else {
            None
        };
        let mut light;
        if let Some(s) = hit {
            t = s;
            let p = ray.at(s);
            let (foot, stone) = plinth(p);
            if stone < foot {
                let n = normal(p, 0.002, |q| plinth(q).1);
                let m = ray.d.mirror(n);
                let fire = cos(m.x * 17.0) * cos(m.y * 13.0) * cos(m.z * 15.0);
                let tint = c.accent.mix(c.extra, 0.5 + 0.5 * m.x);
                light = tint * (0.5 + 4.0 * fire.max(0.0)) + c.light * (3.0 * fire.max(0.0));
            } else {
                let n = normal(p, 0.003, |q| plinth(q).0);
                let top = c.light * (1.6 * n.y.max(0.0));
                light = V3::all(0.30) * (top + c.mist * 0.2 + self.lit(p, n) * 0.6);
            }
        } else {
            let p = ray.at(t);
            let (n, floor, u, v) = if ty <= t {
                (v3(0.0, -ray.d.y.signum(), 0.0), ray.d.y < 0.0, p.x, p.z)
            } else if tx <= t {
                (v3(-ray.d.x.signum(), 0.0, 0.0), false, p.z, p.y)
            } else {
                (v3(0.0, 0.0, -1.0), false, p.x, p.y)
            };
            // Panels, with a lit gap along the floor and the ceiling.
            let (pu, pv) = if floor { (1.05, 1.05) } else { (1.5, 1.7) };
            let (fu, fv) = (u / pu, v / pv);
            let gap = |f: f32, w: f32| smooth(w, 0.3 * w, (f - f.round()).abs());
            let seam = gap(fu, 0.012).max(gap(fv, 0.012)) * detail(near * t, 0.03);
            let tone = 0.75 + 0.35 * hash(fu.floor() as i32, fv.floor() as i32, self.sheet);
            let wear = 0.9 + 0.15 * fbm2(u * 1.7, v * 1.7, self.sheet + 4, 3);
            let skin = c.mist.mix(V3::all(0.3), 0.55) * (0.62 * tone * wear * (1.0 - 0.8 * seam));
            let spot = v3(p.x, 0.0, p.z - self.gem.z);
            let pool = 1.9 * exp(-spot.dot(spot) * 0.35) * if floor { 1.0 } else { 0.35 };
            // Lamps along the ceiling wash the walls.
            let wash = exp(-((p.z / 3.1 - (p.z / 3.1).round()) * 3.6)
                * ((p.z / 3.1 - (p.z / 3.1).round()) * 3.6));
            let wash = wash * (0.25 + 0.75 * smooth(0.0, HIGH, p.y));
            let round = c.mist * (0.25 + 1.5 * wash) + c.light * (pool + 0.10 * wash);
            light = skin * (round + self.lit(p, n) * 3.0);
            if tx <= t {
                let strip = |y: f32| 0.004 / ((p.y - y) * (p.y - y) + 0.0010);
                light += c.main.mix(c.light, 0.15)
                    * (0.10 * (strip(0.06) + strip(HIGH - 0.08)) * self.power);
            }
            if floor && again {
                let share = Skin {
                    tint: V3::ZERO,
                    rough: 0.12,
                    metal: 0.0,
                }
                .mirror(-ray.d.y);
                let wave = 0.004 * noise2(p.x * 9.0, p.z * 9.0, self.sheet);
                let m = v3(ray.d.x + wave, -ray.d.y, ray.d.z).unit();
                let o = p + v3(0.0, 0.002, 0.0);
                light += (share + V3::all(0.05)) * self.corridor(Ray { o, d: m }, px * 2.0, false);
            }
            if !floor && tx <= t {
                // Where a beam lands or starts.
                for b in &self.beams {
                    for q in [b.a, b.a + b.d * b.long] {
                        let d = p - q;
                        let far = d.dot(d);
                        if far < 0.2 {
                            light += b.light * (0.0012 / (far + 0.0004)) * self.power;
                        }
                    }
                }
            }
        }
        // The lamp over the stone, and the mist.
        let to = self.gem + v3(0.0, 0.9, 0.0) - ray.o;
        let s = to.dot(ray.d).min(t);
        let off = (ray.at(s) - self.gem - v3(0.0, 0.9, 0.0)).len();
        light += c.light * (0.030 * self.smoke / (off * off + 0.25));
        let veil = 1.0 - exp(-t * 0.022 * (0.4 + 0.6 * self.smoke));
        let light = light.mix(c.mist * 0.16 + c.main * (0.04 * self.power), veil);
        light + self.beams(ray, t, near)
    }

    // --- The sheet ---------------------------------------------------------

    /// The smoke a sheet of light cuts through at a place, looked at from
    /// `t` away.
    fn slice(&self, p: V3, at: V3, t: f32, near: f32) -> f32 {
        let (dx, dz) = (p.x - at.x, p.z - at.z);
        let far = (dx * dx + dz * dz).sqrt();
        let k = 0.42;
        // Curls: one noise pushing another about.
        let sheet = self.sheet % 5000;
        let (u, v) = (p.x * k, p.z * k);
        let push = fbm2(u * 0.8 + 3.1, v * 0.8, sheet, 3);
        let pull = fbm2(u * 0.8, v * 0.8 + 7.7, sheet + 9, 3);
        let curl = 1.5 * fbm2(u + 1.9 * push, v + 1.9 * pull, sheet + 17, 6);
        let line = 1.0 - (curl * 3.4 - (curl * 3.4).round()).abs() * 2.0;
        let fold = smooth(0.25, 1.0, line) * detail(near * t / (0.02 + near), 6.0);
        let body = smooth(-0.55, 0.65, curl);
        let smoke = mix(
            0.55,
            0.03 + 1.25 * body * body * body + 0.55 * fold * body,
            self.smoke.min(1.0),
        );
        let smoke = smoke * (1.0 + 0.4 * (self.smoke - 1.0).max(0.0) * curl);
        // Rays in it, from the lens it comes through.
        let a = super::maths::atan2(dx, -dz);
        let open = smooth(1.25 * self.spread, 0.85 * self.spread, a.abs());
        let streak = 0.75 + 0.35 * noise2(a * 60.0, 0.5, sheet + 30);
        smoke.max(0.0) * open * streak * 7.0 / (far + 3.0)
    }

    fn overhead(&self, x: f32, y: f32, px: f32) -> V3 {
        let c = &self.cols;
        let ray = self.eye.ray(x, y);
        let near = self.eye.tan * px;
        let mut light = c.deep * 0.4 + c.mist * (0.05 + 0.05 * smooth(0.3, -0.1, ray.d.y));
        for &(at, tint) in &self.sources {
            let t = (at.y - ray.o.y) / ray.d.y;
            if ray.d.y.abs() > 1e-5 && t > 0.0 && t < 90.0 {
                let p = ray.at(t);
                if p.z < at.z {
                    let k = self.slice(p, at, t, near);
                    // Seen edge on it is brighter, to a point.
                    let slant = (0.16 / ray.d.y.abs()).clamp(0.35, 2.2);
                    let tint = tint.mix(c.extra, 0.35 * smooth(6.0, 26.0, t));
                    light += tint * (1.15 * k * slant * self.power * exp(-t * 0.018));
                }
            }
            let off = (ray.d - (at - ray.o).unit()).len();
            light += (tint.mix(V3::all(1.0), 0.7) * (0.0006 / (off * off + 0.00012))
                + tint * (0.0018 / (off * off + 0.012)))
                * self.power;
        }
        light += self.beams(ray, 60.0, near) * 0.22;
        let dark = self.crowd(x, y, px);
        if dark > 0.0 {
            let edge = self.crowd(x, y + 0.014, px).min(dark);
            let rim = (dark - edge).max(0.0);
            let glow = c.main * ((0.004 + 0.20 * rim) * self.power);
            light = light.mix(c.deep * 0.08 + glow, dark);
        }
        light
    }
}

impl Stage for Hall {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                TABLE => 1.5,
                CORRIDOR => 1.35,
                _ => 1.15,
            },
            bloom: 0.20,
            colour: 1.25,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        match self.style {
            SHOW => self.show(x, y, px).into(),
            TABLE => {
                let (light, t) = self.table(self.eye.ray(x, y), px, true);
                Shot {
                    light,
                    blur: 0.0075 * smooth(0.6, 5.0, (t - 11.4).abs()),
                }
            }
            CORRIDOR => self.corridor(self.eye.ray(x, y), px, true).into(),
            _ => self.overhead(x, y, px).into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_that_ends_where_it_starts_still_meets_a_beam() {
        let b = beam(v3(0.0, 1.0, 0.0), v3(4.0, 1.0, 0.0), V3::all(1.0), 0.01);
        let ray = Ray {
            o: v3(1.0, 0.0, 0.0),
            d: v3(0.0, 1.0, 0.0),
        };
        // A hit a hair behind the start, as rounding can give.
        let (off, s, along) = b.near(ray, -6.3e-7);
        assert_eq!((s, along), (0.0, 1.0));
        assert!((off - 1.0).abs() < 1e-6);
        let (light, _) = b.seen(ray, -6.3e-7, 0.001);
        assert!(light.max().is_finite());
    }
}
