//! Dunes: a sea of sand under a low sun or a bright moon.

use super::light::{Eye, Ray, Skin, Walk, block, march, mist, normal, orb, person, shadow, stars};
use super::maths::{Grid, V3, cos, exp, fbm2, hash, noise2, pow, sin_cos, smooth, turn, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "dunes",
    title: "Dunes",
    about: "A sea of sand dunes in low light: sharp crests, long shadows, wind ripples",
    style_hint: "What stands or shines over the sand",
    styles: &[
        Style {
            name: "erg",
            about: "long ridges, one behind the other, under a low sun",
        },
        Style {
            name: "star",
            about: "winds from every side: peaks with arms of sand",
        },
        Style {
            name: "moonlight",
            about: "pale sand at night, under the stars",
        },
        Style {
            name: "monolith",
            about: "a dark slab in the sand, and somebody who found it",
        },
    ],
    palettes: &[
        Palette {
            name: "sahara",
            colours: [
                "#20304f", "#e0b48a", "#ffd9a0", "#d98a4a", "#f08a3c", "#7a3b22",
            ],
        },
        Palette {
            name: "blush",
            colours: [
                "#2b2350", "#e8a7a8", "#ffd2b8", "#d07a72", "#ff8f7a", "#6d2f55",
            ],
        },
        Palette {
            name: "moon",
            colours: [
                "#070d20", "#4a6a9a", "#cfe0ff", "#a9b6c8", "#7fa6ff", "#22304f",
            ],
        },
        Palette {
            name: "mars",
            colours: [
                "#23130f", "#c98a62", "#ffc79a", "#a8502c", "#ff7a3a", "#4a1d12",
            ],
        },
        Palette {
            name: "ash",
            colours: [
                "#0d1116", "#8d9296", "#ffe6c8", "#4a4a4e", "#ff9a52", "#1c1d22",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "sun",
            title: "Sun Height",
            hint: "How high the light stands; low is long shadows",
            min: 0.4,
            max: 3.0,
        },
        Slider {
            key: "scale",
            title: "Dune Size",
            hint: "From low swells to mountains of sand",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "ripples",
            title: "Ripples",
            hint: "The marks of the wind on the sand",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "Dust in the air, paler with distance",
            min: 0.0,
            max: 2.5,
        },
    ],
    switch: None,
    build,
};

/// Dunes across the wind: how long and high, and the wind's direction.
#[derive(Clone, Copy)]
struct Wave {
    long: f32,
    high: f32,
    wind: (f32, f32),
    bend: f32,
}

/// How far up the long side the crest stands.
const CREST: f32 = 0.74;

struct Sand {
    waves: Vec<Wave>,
    size: f32,
    sheet: i32,
    /// The slow part of the ground, for walking over it.
    slow: Option<Grid<7>>,
}

impl Sand {
    /// What changes slowly over the ground: how the crests bend, the rise
    /// of the land, and how high each wave is there.
    fn slow(&self, x: f32, z: f32) -> [f32; 7] {
        let (x, z) = (x / self.size, z / self.size);
        let mut out = [0.0; 7];
        out[0] = fbm2(x * 0.006, z * 0.006, self.sheet, 3);
        out[1] = 16.0 * noise2(x * 0.0035, z * 0.0035, self.sheet + 50);
        for (i, w) in self.waves.iter().enumerate() {
            let k = 1.0 / (w.long * 3.1);
            let swell = 0.62 + 0.5 * noise2(x * k + 3.7, z * k, self.sheet + 60 + i as i32);
            out[2 + i] = w.high * swell.max(0.05);
        }
        out
    }

    /// The height, with waves shorter than `fine` left out.
    fn height(&self, x: f32, z: f32, fine: f32) -> f32 {
        self.on(self.slow(x, z), x, z, fine)
    }

    /// The same from the grid: quicker, and a little less smooth.
    fn quick(&self, x: f32, z: f32, fine: f32) -> f32 {
        let slow = self
            .slow
            .as_ref()
            .map_or_else(|| self.slow(x, z), |g| g.get(x, z));
        self.on(slow, x, z, fine)
    }

    fn on(&self, slow: [f32; 7], x: f32, z: f32, fine: f32) -> f32 {
        let (x, z) = (x / self.size, z / self.size);
        let mut h = slow[1];
        for (i, w) in self.waves.iter().enumerate() {
            if w.long * self.size < fine {
                break;
            }
            let u = (x * w.wind.1 + z * w.wind.0) / w.long + slow[0] * w.bend + i as f32 * 0.37;
            let f = u - u.floor();
            let side = if f < CREST {
                let up = f / CREST;
                up * up * (1.6 - 0.6 * up)
            } else {
                let down = (1.0 - f) / (1.0 - CREST);
                down * (0.75 + 0.25 * down)
            };
            h += slow[2 + i] * side;
        }
        h * self.size
    }

    fn top(&self) -> f32 {
        (16.0 + self.waves.iter().map(|w| w.high * 1.12).sum::<f32>()) * self.size
    }
}

struct Dunes {
    eye: Eye,
    sand: Sand,
    sun: V3,
    cols: Colours,
    night: bool,
    ripples: f32,
    haze: f32,
    ripple_way: (f32, f32),
    slab: Option<Slab>,
}

struct Slab {
    at: V3,
    turn: (f32, f32),
    size: V3,
    visitor: V3,
}

impl Slab {
    fn field(&self, p: V3) -> f32 {
        let q = p - self.at;
        let (x, z) = turn((q.x, q.z), self.turn);
        let slab = block(v3(x, q.y, z), self.size, 0.06);
        let v = p - self.visitor;
        // Only near the visitor is it worth looking closer.
        let far = (v - v3(0.0, 0.9, 0.0)).len() - 1.2;
        slab.min(if far > 1.0 { far } else { person(v) })
    }
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [sun, size, ripples, haze] = b.sliders;
    let night = b.style == 2;
    let sheet = b.sheet();
    let wind = b.uniform(-0.6, 0.6) + if b.side() > 0.0 { 1.57 } else { 0.9 };
    let mut waves: Vec<Wave> = [
        (150.0, 13.0, 0.0, 1.5),
        (64.0, 5.0, 0.3, 1.2),
        (19.0, 0.35, -0.2, 0.7),
    ]
    .into_iter()
    .map(|(long, high, off, bend)| Wave {
        long,
        high,
        wind: sin_cos(wind + off),
        bend,
    })
    .collect();
    if b.style == 1 {
        waves.insert(
            1,
            Wave {
                long: 120.0,
                high: 13.0,
                wind: sin_cos(wind + 2.1),
                bend: 0.8,
            },
        );
        waves.insert(
            2,
            Wave {
                long: 105.0,
                high: 11.0,
                wind: sin_cos(wind - 2.0),
                bend: 0.9,
            },
        );
    }
    let mut sand = Sand {
        waves,
        size,
        sheet,
        slow: None,
    };

    // Stand high, with the ground falling away ahead.
    let mut best = (f32::MIN, V3::ZERO);
    for _ in 0..80 {
        let (x, z) = (b.uniform(-400.0, 400.0), b.uniform(-400.0, 400.0));
        let h = sand.height(x, z, 0.0) + 2.6;
        let mut free = f32::MAX;
        for (i, dist) in [4.0f32, 9.0, 18.0, 35.0, 70.0].into_iter().enumerate() {
            for side in [-0.6f32, 0.0, 0.6] {
                let top = sand.height(x + side * dist, z + dist, 0.0);
                free = free.min((h - top) / (1.0 + i as f32));
            }
        }
        let score = free.min(2.2) * 10.0 + h * 0.6 / size;
        if score > best.0 {
            best = (score, v3(x, h, z));
        }
    }
    let o = best.1;
    sand.slow = Some(Grid::new((o.x, o.z), 6.0, 640, |x, z| sand.slow(x, z)));
    let eye = Eye::new(o, o + v3(0.0, -0.075, 1.0), 0.34).panorama();

    let side = b.side();
    let ahead = b.rng.random() < 0.35;
    let around = if ahead {
        b.spot(side) * eye.tan
    } else {
        side * b.uniform(1.15, 1.75)
    };
    let (s, c) = sin_cos(around);
    let up = if night { 0.19 } else { b.uniform(0.07, 0.14) } * sun;
    let sun = v3(s, up, c).unit();

    let slab = (b.style == 3).then(|| {
        let across = b.spot(-side) * eye.tan;
        let far = 95.0 * size.max(0.8);
        let (s, c) = sin_cos(across);
        // On the highest sand around there, so that it is seen.
        let mut at = (f32::MIN, 0.0, 0.0);
        for i in 0..30 {
            let d = far * (0.75 + 0.03 * i as f32);
            let (x, z) = (o.x + s * d, o.z + c * d);
            let h = sand.height(x, z, 0.0) - d * 0.05;
            if h > at.0 {
                at = (h, x, z);
            }
        }
        let ground = sand.height(at.1, at.2, 0.0);
        let half = v3(3.6, 9.5, 1.1);
        let (vx, vz) = (
            at.1 - s * 9.0 + c * 5.5 * side,
            at.2 - c * 9.0 - s * 5.5 * side,
        );
        Slab {
            at: v3(at.1, ground + 7.4, at.2),
            turn: sin_cos(b.uniform(-0.5, 0.5) + across),
            size: half,
            visitor: v3(vx, sand.height(vx, vz, 0.0) - 0.05, vz),
        }
    });
    Box::new(Dunes {
        eye,
        sand,
        sun,
        cols: b.cols,
        night,
        ripples,
        haze,
        ripple_way: sin_cos(wind + 0.25),
        slab,
    })
}

impl Dunes {
    fn sun_light(&self) -> V3 {
        if self.night {
            self.cols.light * 0.75
        } else {
            self.cols.light.mix(self.cols.accent, 0.10) * 4.6
        }
    }

    fn sky(&self, d: V3, px: f32) -> V3 {
        let c = &self.cols;
        let up = d.y.max(0.0);
        let near = d.dot(self.sun).max(0.0);
        let low = exp(-up * 6.5);
        if self.night {
            let base = c.deep.mix(c.mist * 0.5, 0.75 * low);
            let moon = orb(d, self.sun, 0.018) * 9.0;
            let halo = 0.35 * pow(near, 60.0) + 0.05 * pow(near, 6.0);
            let stars = stars(d, 0.035, 5, px * self.eye.tan) * (1.0 - low) * 3.0;
            return base * 0.55 + c.light * (moon + halo + stars);
        }
        let base = c.deep.mix(c.mist, 0.12 + 0.88 * exp(-up * 3.6));
        let warm = c.accent.mix(c.light, 0.5);
        let glow = 0.9 * pow(near, 24.0) + 0.35 * pow(near, 4.0) * low;
        let disc = orb(d, self.sun, 0.020) * 34.0;
        base * 0.85 + warm * (glow * (0.4 + 0.6 * self.haze.min(1.5))) + c.light * disc
    }

    fn shade(&self, ray: Ray, t: f32, px: f32) -> V3 {
        let c = &self.cols;
        let p = ray.at(t);
        let foot = t * self.eye.tan * px;
        let e = (foot * 0.8).max(0.05);
        let h = |x: f32, z: f32| self.sand.height(x, z, foot);
        let here = h(p.x, p.z);
        let (gx, gz) = ((h(p.x + e, p.z) - here) / e, (h(p.x, p.z + e) - here) / e);
        // Ripples: small waves that wander, away where a pixel is wider.
        let seen = smooth(0.06, 0.012, foot) * self.ripples;
        let mut n = v3(-gx, 1.0, -gz);
        if seen > 0.0 {
            let wander = fbm2(p.x * 0.22, p.z * 0.22, 31, 2) * 5.0;
            let (s, w) = self.ripple_way;
            let phase = (p.x * w + p.z * s) * 21.0 + wander * 3.0;
            let steep = (1.0 - (gx * gx + gz * gz) * 2.2).max(0.0);
            let slope =
                cos(phase) * 0.24 * seen * steep * (0.6 + 0.5 * noise2(p.x * 0.4, p.z * 0.4, 33));
            n += v3(w * slope, 0.0, s * slope);
            let grit = smooth(0.012, 0.003, foot) * 0.10;
            n.x += grit * noise2(p.x * 90.0, p.z * 90.0, 34);
            n.z += grit * noise2(p.x * 90.0, p.z * 90.0, 35);
        }
        let n = n.unit();
        let start = p + v3(0.0, 0.03 + foot, 0.0);
        let walk = Walk {
            from: 0.3 + foot,
            to: ((self.sand.top() - p.y) / self.sun.y).clamp(1.0, 420.0),
            steps: 64,
            pace: 0.75,
            near: 0.25 + foot,
        };
        let shade = shadow(start, self.sun, walk, 38.0, |q| {
            let ground = q.y - self.sand.quick(q.x, q.z, 20.0 + foot);
            self.slab
                .as_ref()
                .map_or(ground, |s| ground.min(s.field(q)))
        });
        let tone = 1.0 + 0.10 * fbm2(p.x * 0.05, p.z * 0.05, 41, 3);
        // Less strong a colour than the palette's: the light adds its own.
        let skin = c.main.mix(V3::all(c.main.luma()), 0.22) * tone;
        let l = n.dot(self.sun).max(0.0);
        // Sand throws light back towards where it came from.
        let l = l * (0.75 + 0.25 * (1.0 - ray.d.dot(self.sun)).min(1.0));
        let sky = c.deep.mix(c.mist, 0.45) * (0.55 + 0.45 * n.y);
        let bounce = c.main * c.light * (0.10 * (1.0 - n.y).max(0.0));
        let (sky, bounce) = if self.night {
            (sky * 0.22, bounce * 0.1)
        } else {
            (sky * 0.42, bounce)
        };
        let mut out = skin * (self.sun_light() * (l * shade) + sky + bounce);
        // A grain here and there catches the sun.
        let spark = smooth(0.03, 0.006, foot) * shade * l;
        if spark > 0.0 {
            let pick = hash((p.x * 60.0) as i32, (p.z * 60.0) as i32, 71);
            if pick > 0.9985 {
                out += self.sun_light() * (spark * 1.2);
            }
        }
        out
    }
}

impl Stage for Dunes {
    fn look(&self) -> Look {
        Look {
            exposure: if self.night { 1.6 } else { 0.78 },
            contrast: 1.42,
            colour: 1.22,
            bloom: 0.10,
            edges: 0.3,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let near = self.eye.tan * px * 0.5;
        let to = if ray.d.y > 0.0 {
            ((self.sand.top() - ray.o.y) / ray.d.y).clamp(0.0, 1500.0)
        } else {
            1500.0
        };
        let ground = march(
            ray,
            Walk {
                from: 0.5,
                to,
                steps: 220,
                pace: 0.8,
                near,
            },
            |p| {
                // Small dunes are left out where they are far.
                let far = (p.x - ray.o.x).abs() + (p.z - ray.o.z).abs();
                p.y - self.sand.quick(p.x, p.z, far * 0.03)
            },
        );
        let far = ground.unwrap_or(1500.0);
        let slab = self.slab.as_ref().and_then(|s| {
            march(
                ray,
                Walk {
                    from: 20.0,
                    to: far,
                    steps: 90,
                    pace: 0.95,
                    near,
                },
                |p| s.field(p),
            )
            .map(|t| (t, s))
        });
        let sky = self.sky(ray.d, px);
        let (mut c, t) = if let Some((t, s)) = slab {
            let p = ray.at(t);
            let n = normal(p, 0.02, |q| s.field(q));
            let skin = Skin {
                tint: v3(0.012, 0.012, 0.014),
                rough: 0.35,
                metal: 0.0,
            };
            let m = ray.d.mirror(n);
            let seen = if m.y > 0.0 {
                self.sky(m, 0.02)
            } else {
                self.cols.main * 0.5
            };
            let lit = skin.lit(n, self.sun, -ray.d) * self.sun_light();
            (lit + seen * skin.mirror(-n.dot(ray.d)) * 0.6, t)
        } else if let Some(t) = ground {
            (self.shade(ray, t, px), t)
        } else {
            return sky.into();
        };
        // Dust: the colour of the sky there, brighter towards the sun.
        let dust = mist(ray, t, 0.0013 * self.haze, 60.0);
        let flat = v3(ray.d.x, ray.d.y.max(0.02), ray.d.z).unit();
        c = c.mix(self.sky(flat, 0.1).map(|v| v.min(2.0)), dust);
        c.into()
    }
}
