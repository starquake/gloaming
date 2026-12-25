//! Reliquary: glowing lattices hanging over black water in a dark hall.

use super::light::{
    Eye, Ray, Skin, Walk, ball, block, halo, march, mist, normal, open_sky, person, through_ball,
};
use super::maths::{
    Turn, V3, atan2, exp, fbm, fbm2, hash, noise, noise2, sin, sin_cos, smax, smooth, v3,
};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style, Switch};
use std::f32::consts::TAU;

pub(super) static SET: Set = Set {
    id: "reliquary",
    title: "Reliquary",
    about: "Lattices no hand could carve, lit from within, over black water in a dark hall",
    style_hint: "The lattice they are made of",
    styles: &[
        Style {
            name: "gyroid",
            about: "one endless wall that winds through itself",
        },
        Style {
            name: "honeycomb",
            about: "round chambers joined by round doors",
        },
        Style {
            name: "diamond",
            about: "slanted tunnels, crossing like the atoms of a diamond",
        },
        Style {
            name: "cubes",
            about: "the winding wall cut to cubes, one tilted in the other",
        },
    ],
    palettes: &[
        Palette {
            name: "ember",
            colours: [
                "#0a1418", "#4f7f8c", "#bfe6ff", "#e0a040", "#ff7a1e", "#ffd28a",
            ],
        },
        Palette {
            name: "glacier",
            colours: [
                "#060d18", "#3a6aa0", "#ffe2c0", "#a9c4d6", "#28b4ff", "#c8f4ff",
            ],
        },
        Palette {
            name: "orchid",
            colours: [
                "#0e0818", "#5a4a9a", "#bcd0ff", "#8a7a9c", "#ff2f8e", "#ffb0dc",
            ],
        },
        Palette {
            name: "verdigris",
            colours: [
                "#07130f", "#4a8a78", "#ffe0b0", "#8cae9a", "#3cff9e", "#d6ffd0",
            ],
        },
        Palette {
            name: "bone",
            colours: [
                "#0f0d0b", "#8a7c6a", "#dfe8ff", "#e6dcc8", "#ff4a22", "#ffc890",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "lattice",
            title: "Lattice",
            hint: "The size of its openings; small is lace",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "heat",
            title: "Heat",
            hint: "How bright it glows inside",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "mist",
            title: "Mist",
            hint: "How thick the air in the hall is",
            min: 0.0,
            max: 2.5,
        },
        Slider {
            key: "ripples",
            title: "Ripples",
            hint: "From a black mirror to troubled water",
            min: 0.0,
            max: 2.5,
        },
    ],
    switch: Some(Switch {
        key: "person",
        off: "no-person",
        title: "Person",
        hint: "Someone by the water, to show how large it is",
    }),
    build,
};

struct Relic {
    at: V3,
    size: f32,
    turn: Turn,
    /// Openings per unit of length.
    fine: f32,
    drift: V3,
}

struct Hall {
    eye: Eye,
    relics: Vec<Relic>,
    style: usize,
    cols: Colours,
    heat: f32,
    mist: f32,
    ripples: f32,
    visitor: Option<V3>,
    /// Of the round hall.
    wide: f32,
    sheet: i32,
}

/// What a ray meets.
enum Hit {
    Relic(usize),
    Wall,
    Visitor(V3),
    Water,
    Dark,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [lattice, heat, mist, ripples] = b.sliders;
    let side = b.side();
    let eye = Eye::new(v3(0.0, 3.1, -27.0), v3(0.0, 4.6, 0.0), 0.34).panorama();
    let mut relics = Vec::new();
    let add = |b: &mut Brief, x: f32, y: f32, z: f32, size: f32| {
        let turn = Turn::new(
            b.uniform(0.0, TAU),
            b.uniform(0.0, TAU),
            b.uniform(0.0, TAU),
        );
        let drift = v3(
            b.uniform(0.0, 9.0),
            b.uniform(0.0, 9.0),
            b.uniform(0.0, 9.0),
        );
        Relic {
            at: v3(x, y, z),
            size,
            turn,
            fine: b.uniform(7.2, 9.6) / size / lattice,
            drift,
        }
    };
    let unit = 27.0 * eye.tan;
    // The places on a panorama, by the angle and the distance.
    let place = |x: f32, dist: f32| {
        let (s, c) = sin_cos(x * eye.tan);
        (s * dist, c * dist - 27.0)
    };
    let main = place(b.spot(side), 27.0);
    // As large as fits a narrow picture.
    let fits = (b.wide * unit * 0.66).min(6.3);
    let size = fits * b.uniform(0.88, 1.0);
    let y = size + b.uniform(0.7, 1.2);
    relics.push(add(b, main.0, y, main.1, size));
    let others = if b.wide > 1.3 { b.rng.randint(1, 3) } else { 1 };
    for i in 0..others {
        let far = b.uniform(9.0, 20.0) + 5.0 * i as f32;
        // To the other side, smaller and higher the further it is.
        let across = match i {
            0 => b.spot(-side) * b.uniform(0.85, 1.12),
            1 => b.spot(side) + side * b.wide * 0.30,
            _ => b.spot(-side) - side * b.wide * 0.30,
        };
        let small = size * b.uniform(0.36, 0.56);
        let high = small + b.uniform(1.2, 5.0);
        let (x, z) = place(across, 27.0 + far);
        relics.push(add(b, x, high, z, small));
    }
    let (x, z) = place(
        b.spot(side) - side * b.uniform(0.40, 0.62) * (b.wide * 0.5).min(1.0),
        b.uniform(20.0, 23.0),
    );
    let visitor = b.switch.then_some(v3(x, 0.0, z));
    Box::new(Hall {
        eye,
        relics,
        style: b.style,
        cols: b.cols,
        heat,
        mist,
        ripples,
        visitor,
        wide: 24.0 + 15.0 * b.wide,
        sheet: b.sheet(),
    })
}

impl Relic {
    /// The distance to the lattice (not quite: see the pace).
    fn field(&self, p: V3, style: usize) -> f32 {
        let q = p - self.at;
        let body = if style == 3 {
            let a = self.turn.back(q);
            block(a, V3::all(self.size * 0.66), self.size * 0.03)
        } else {
            ball(q, self.size)
        };
        if body > self.size * 0.12 {
            return body;
        }
        let k = self.fine;
        let g = self.turn.back(q) * k + self.drift;
        let ((sx, cx), (sy, cy), (sz, cz)) = (sin_cos(g.x), sin_cos(g.y), sin_cos(g.z));
        let (wave, slope) = match style {
            1 => (cx + cy + cz, 1.75),
            2 => (
                (sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz) * 1.4,
                1.75,
            ),
            _ => (sx * cy + sy * cz + sz * cx, 1.55),
        };
        // Thin inside, thicker at the skin.
        let out = q.len() / self.size;
        let thick = 0.16 + 0.34 * smooth(0.45, 1.0, out);
        let wall = (wave.abs() - thick) / (slope * k);
        // Hollow in the middle, where the light is.
        let core = self.size * 0.30 - q.len();
        smax(smax(body, wall, 0.02 * self.size), core, 0.06 * self.size)
    }
}

impl Hall {
    fn hit(&self, ray: Ray, px: f32, water: bool) -> (f32, Hit) {
        let near = self.eye.tan * px * 0.5;
        let mut best = (400.0, Hit::Dark);
        if water && ray.d.y < 0.0 {
            best = (-ray.o.y / ray.d.y, Hit::Water);
        }
        // The round wall behind.
        let (ox, oz) = (ray.o.x, ray.o.z + 6.0);
        let a = ray.d.x * ray.d.x + ray.d.z * ray.d.z;
        let half = ox * ray.d.x + oz * ray.d.z;
        let under = half * half - a * (ox * ox + oz * oz - self.wide * self.wide);
        if under > 0.0 && a > 1e-9 {
            let t = (-half + under.sqrt()) / a;
            if t > 0.0 && t < best.0 {
                best = (t, Hit::Wall);
            }
        }
        for (i, r) in self.relics.iter().enumerate() {
            let reach = if self.style == 3 { 1.16 } else { 1.0 } * r.size;
            let Some((a, b)) = through_ball(ray, r.at, reach) else {
                continue;
            };
            if b < 0.0 || a > best.0 {
                continue;
            }
            let walk = Walk {
                from: a.max(0.01),
                to: b.min(best.0),
                steps: 130,
                pace: 0.72,
                near,
            };
            if let Some(t) = march(ray, walk, |p| r.field(p, self.style)) {
                best = (t, Hit::Relic(i));
            }
        }
        if let Some(at) = self.visitor
            && let Some((a, b)) = through_ball(ray, at + v3(0.0, 0.9, 0.0), 1.1)
            && b > 0.0
            && a < best.0
        {
            let walk = Walk {
                from: a.max(0.01),
                to: b,
                steps: 40,
                pace: 1.0,
                near,
            };
            if let Some(t) = march(ray, walk, |p| person(p - at)) {
                best = (t, Hit::Visitor(at));
            }
        }
        best
    }

    /// The light of the relics on an open place, with normal `n`.
    fn warm(&self, p: V3, n: V3) -> V3 {
        let mut sum = V3::ZERO;
        for r in &self.relics {
            let to = r.at - p;
            let d2 = to.dot(to);
            let l = n.dot(to * (1.0 / d2.sqrt())).max(0.0);
            // Through the holes it falls in patches.
            let dir = r.turn.back(to) * (2.3 * r.fine * r.size / d2.sqrt());
            let patch = 0.55 + 0.45 * noise(dir);
            let tint = self.cols.accent;
            sum += tint.mix(V3::all(tint.luma()), 0.55)
                * (0.6 * l * patch * r.size * r.size * 5.0 / (d2 + 1.0));
        }
        sum * self.heat
    }

    fn wall(&self, p: V3) -> V3 {
        let c = &self.cols;
        let angle = atan2(p.x, p.z + 6.0) * self.wide;
        // Cast concrete: lifts, panels, stains running down.
        let lift = p.y / 2.6;
        let panel = angle / 5.2;
        let line = |v: f32, w: f32| {
            let f = (v - v.floor() - 0.5).abs();
            smooth(0.5 - w, 0.5, f)
        };
        let seam = line(lift, 0.02).max(line(panel, 0.01));
        let tone = 0.55
            + 0.18 * fbm2(angle * 0.35, p.y * 0.35, self.sheet, 4)
            + 0.10 * noise2(angle * 1.3, p.y * 0.12, self.sheet + 9)
            + 0.16 * hash(lift.floor() as i32, panel.floor() as i32, self.sheet);
        let skin = c.mist.mix(V3::all(0.4), 0.4) * (0.34 * tone.max(0.1) * (1.0 - 0.6 * seam));
        let n = v3(-p.x, 0.0, -p.z - 6.0).unit();
        // Daylight from an opening high above.
        let high = c.light * (0.05 + 0.34 * smooth(4.0, 26.0, p.y));
        skin * (high + self.warm(p, n))
    }

    fn relic(&self, i: usize, ray: Ray, p: V3) -> V3 {
        let c = &self.cols;
        let r = &self.relics[i];
        let n = normal(p, r.size * 0.004, |q| r.field(q, self.style));
        let v = -ray.d;
        let q = p - r.at;
        let out = q.len() / r.size;
        let skin = Skin {
            tint: c.main.mix(V3::all(c.main.max()), 0.15),
            rough: 0.34,
            metal: 1.0,
        };
        // From above, a cold shaft; it does not reach far in.
        let open = open_sky(p, n, r.size * 0.22, |s| r.field(s, self.style));
        let down = v3(0.18, 1.0, -0.22).unit();
        let skinny = smooth(0.62, 0.98, out);
        let cold = skin.lit(n, down, v)
            * c.light.mix(V3::all(c.light.luma()), 0.5)
            * (10.0 * open * skinny);
        // From the core: walls facing it glow, and what is near it.
        let to = -q * (1.0 / (out * r.size).max(1e-3));
        let facing = 0.30 + 0.70 * n.dot(to).max(0.0);
        let near = 1.0 / (0.10 + out * out * 1.9);
        let hot = c.accent.mix(c.extra, smooth(0.75, 0.25, out));
        let inner = hot * (self.heat * near * facing * (1.25 - 1.13 * skinny) * 1.7);
        let bounced = skin.lit(n, to, v) * hot * (self.heat * near * 2.5 * open);
        // The hall, mirrored dimly.
        let m = ray.d.mirror(n);
        let hall = c.mist * (0.10 + 0.22 * smooth(-0.2, 0.9, m.y))
            + c.light * (0.9 * smooth(0.93, 0.995, m.dot(v3(-0.45, 0.75, -0.48))));
        cold + inner * (c.main * 0.6 + V3::all(0.25))
            + bounced
            + hall * skin.mirror(n.dot(v)) * open
    }

    /// The light along a ray up to `t`: mist lit from above and by the
    /// relics.
    fn air(&self, ray: Ray, t: f32, behind: V3) -> V3 {
        let c = &self.cols;
        let thick = 0.010 * self.mist;
        let veil = mist(ray, t, thick, 14.0);
        let mut out = behind.mix(c.mist * 0.05 + c.deep * 0.25, veil);
        for r in &self.relics {
            // A shaft of light on each: a cone from above, cut at the relic.
            let wide = r.size * 0.95;
            let (ox, oz) = (ray.o.x - r.at.x, ray.o.z - r.at.z);
            let a = (ray.d.x * ray.d.x + ray.d.z * ray.d.z).max(1e-6);
            let m = -(ox * ray.d.x + oz * ray.d.z) / a;
            if m > 0.0 {
                let (x, z) = (ox + ray.d.x * m, oz + ray.d.z * m);
                let off = (x * x + z * z).sqrt();
                let y = ray.o.y + ray.d.y * m;
                let w = wide * (0.72 + 0.05 * (y - r.at.y).max(0.0));
                let in_shaft = (1.0 - (off / w) * (off / w)).max(0.0);
                let above = smooth(r.at.y - r.size * 0.3, r.at.y + r.size * 0.9, y);
                let below = 0.28 * smooth(-2.0, r.at.y, y);
                let reach = smooth(m - w, m + w, t);
                let dust = 0.8 + 0.35 * fbm(v3(ray.d.x, y * 0.03, ray.d.z) * 9.0, 2);
                let k = in_shaft.sqrt() * w * thick * reach * dust * (above + below);
                out += c.light * (k * 1.15);
            }
            // The glow around it, and its burning heart.
            let halo = halo(ray, t, r.at, r.size * 0.85);
            let halo = halo * halo * r.size * r.size;
            out += c.accent * (halo * self.heat * thick * 0.75);
            let heart = halo_core(ray, t, r);
            out += c.extra * (heart * self.heat * 5.0);
        }
        out
    }

    fn seen(&self, ray: Ray, px: f32, water: bool) -> V3 {
        let (t, hit) = self.hit(ray, px, water);
        let p = ray.at(t);
        let c = match hit {
            Hit::Relic(i) => self.relic(i, ray, p),
            Hit::Wall => self.wall(p),
            Hit::Visitor(at) => {
                let n = normal(p, 0.01, |q| person(q - at));
                self.warm(p, n) * 0.05 + self.cols.light * (0.012 * n.y.max(0.0))
            }
            Hit::Water => self.water(ray, p, t, px),
            Hit::Dark => V3::ZERO,
        };
        self.air(ray, t, c)
    }

    fn water(&self, ray: Ray, p: V3, t: f32, px: f32) -> V3 {
        let mut slope = (0.0, 0.0);
        // Rings under each relic, and a breath of wind.
        for r in &self.relics {
            let (x, z) = (p.x - r.at.x, p.z - r.at.z);
            let d = (x * x + z * z).sqrt().max(0.05);
            let fade = exp(-d * 0.16) * smooth(0.0, 1.0, d);
            let s = sin(d * 5.2) * 0.020 * fade;
            slope = (slope.0 + s * x / d, slope.1 + s * z / d);
        }
        let foot = t * self.eye.tan * px;
        for (k, (fine, high)) in [(0.35f32, 0.006f32), (1.3, 0.007), (4.1, 0.006)]
            .into_iter()
            .enumerate()
        {
            let seen = smooth(0.6, 0.15, foot * fine) * high;
            slope.0 += seen * noise2(p.x * fine, p.z * fine * 1.4, self.sheet + 20 + k as i32);
            slope.1 += seen * noise2(p.x * fine, p.z * fine * 1.4, self.sheet + 30 + k as i32);
        }
        let k = self.ripples;
        let n = v3(slope.0 * k, 1.0, slope.1 * k).unit();
        let mut d = ray.d.mirror(n);
        d.y = d.y.max(0.002);
        let up = Ray { o: p, d: d.unit() };
        let c = (-ray.d.dot(n)).clamp(0.0, 1.0);
        let f = 1.0 - c;
        let share = 0.10 + 0.90 * f * f * f;
        self.seen(up, px * 2.0, false) * share + self.cols.deep * 0.02
    }
}

/// The bright middle of a relic, as far as nothing stands before it.
fn halo_core(ray: Ray, t: f32, r: &Relic) -> f32 {
    let q = r.at - ray.o;
    let m = q.dot(ray.d);
    if m < 0.0 || t < m - r.size * 0.3 {
        return 0.0;
    }
    let off2 = (q - ray.d * m).dot(q - ray.d * m) / (r.size * r.size);
    exp(-off2 * 38.0) + 0.16 * exp(-off2 * 7.0)
}

impl Stage for Hall {
    fn look(&self) -> Look {
        Look {
            exposure: 1.35,
            contrast: 1.28,
            colour: 1.25,
            bloom: 0.16,
            edges: 0.45,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        self.seen(self.eye.ray(x, y), px, true).into()
    }
}
