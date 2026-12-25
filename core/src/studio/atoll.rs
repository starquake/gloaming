//! Atoll: islands and reefs in a warm sea, seen from an aeroplane.

use super::light::Eye;
use super::marks::cell;
use super::maths::{V3, atan2, exp, fbm2, hash, mix, noise2, pow, sin, sin_cos, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "atoll",
    title: "Atoll",
    about: "Islands and reefs in the sea, seen from the air",
    style_hint: "Which coast",
    styles: &[
        Style {
            name: "rings",
            about: "coral rings around shallow lagoons",
        },
        Style {
            name: "sandbanks",
            about: "white banks with the tide running between them",
        },
        Style {
            name: "mangroves",
            about: "a river splitting up through a green coast",
        },
        Style {
            name: "floes",
            about: "broken ice drifting on a cold sea",
        },
    ],
    palettes: &[
        Palette {
            name: "maldives",
            colours: [
                "#03204a", "#8fd0ea", "#fff6e2", "#17b6b4", "#f6e2bc", "#2f7d43",
            ],
        },
        Palette {
            name: "reefgreen",
            colours: [
                "#022a30", "#9ad8cc", "#fffbe6", "#1fae84", "#efe0b4", "#3d7d2c",
            ],
        },
        Palette {
            name: "lowsun",
            colours: [
                "#1c1440", "#f0a08a", "#ffd9a0", "#c8708a", "#ffcf9a", "#4a4a3a",
            ],
        },
        Palette {
            name: "arctic",
            colours: [
                "#04141f", "#b4cede", "#ffffff", "#2f8fa8", "#eef6fa", "#4a6a70",
            ],
        },
        Palette {
            name: "stormsea",
            colours: [
                "#0d161c", "#8a9aa4", "#f0ece0", "#4a7c80", "#cfc6b0", "#46563f",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "land",
            title: "Land",
            hint: "How much stands above the water",
            min: 0.3,
            max: 1.8,
        },
        Slider {
            key: "clear",
            title: "Clearness",
            hint: "How deep you see into the water",
            min: 0.4,
            max: 2.0,
        },
        Slider {
            key: "clouds",
            title: "Clouds",
            hint: "How many there are, with their shadows",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "altitude",
            title: "Altitude",
            hint: "How high you fly",
            min: 0.5,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

struct Ring {
    at: (f32, f32),
    r: f32,
    /// How flat, and which way.
    flat: f32,
    turn: (f32, f32),
    own: i32,
}

struct Sea {
    eye: Eye,
    cols: Colours,
    style: usize,
    sheet: i32,
    rings: Vec<Ring>,
    land: f32,
    clear: f32,
    clouds: f32,
    sun: V3,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [land, clear, clouds, height] = b.sliders;
    let sheet = b.sheet();
    let high = 3.0 * height;
    let eye = Eye::new(v3(0.0, high, 0.0), v3(0.0, 0.0, high * 0.85), 0.50);
    let mut rings: Vec<Ring> = Vec::new();
    if b.style == 0 {
        let span = b.wide.max(1.0) * 2.4;
        for i in 0..(16.0 * b.wide.max(1.0)) as usize {
            let r = if i < 1 + usize::from(b.wide > 2.5) {
                b.uniform(0.85, 1.10)
            } else {
                b.uniform(0.18, 0.75)
            };
            for _ in 0..12 {
                let at = if i < 1 + usize::from(b.wide > 2.5) {
                    // The large ones where the screens' middles look.
                    let side = if i == 0 { 1.0 } else { -1.0 };
                    let x = b.spot(side) * 0.5 * 1.31 * 3.0;
                    (x + b.uniform(-0.2, 0.2), 2.6 + b.uniform(-0.15, 0.35))
                } else {
                    (b.uniform(-span, span), b.uniform(0.3, 9.0))
                };
                let free = rings.iter().all(|o| {
                    let (dx, dy) = (o.at.0 - at.0, o.at.1 - at.1);
                    (dx * dx + dy * dy).sqrt() > (o.r + r) * 1.18
                });
                if free {
                    rings.push(Ring {
                        at,
                        r,
                        flat: b.uniform(0.62, 1.0),
                        turn: sin_cos(b.uniform(0.0, 6.0)),
                        own: b.sheet(),
                    });
                    break;
                }
            }
        }
    }
    let (s, c) = sin_cos(b.uniform(-0.8, 0.8));
    Box::new(Sea {
        eye,
        cols: b.cols,
        style: b.style,
        sheet,
        rings,
        land,
        clear,
        clouds,
        sun: v3(s * 0.75, 0.80, c * 0.75).unit(),
    })
}

impl Sea {
    /// How high the ground is: 0 is the water's edge.
    fn ground(&self, x: f32, z: f32, octaves: u32) -> f32 {
        let s = self.sheet;
        match self.style {
            0 => {
                let far = fbm2(x * 0.35, z * 0.35, s, 3);
                let mut h = -0.62 + 0.16 * far;
                for r in &self.rings {
                    let (dx, dz) = (x - r.at.0, z - r.at.1);
                    if dx * dx + dz * dz > r.r * r.r * 5.0 {
                        continue;
                    }
                    let (u, v) = super::maths::turn((dx, dz), r.turn);
                    let v = v / r.flat;
                    let bent = 1.0
                        + 0.42 * fbm2(u / r.r * 1.1 + 9.0, v / r.r * 1.1, r.own, octaves.min(5));
                    let far = (u * u + v * v).sqrt() / (r.r * bent);
                    let a = atan2(v, u);
                    let (sn, cs) = sin_cos(a);
                    // The rim: higher in some places, open in others.
                    let rim = 0.5 + 0.5 * noise2(cs * 2.1 + 5.0, sn * 2.1, r.own + 3);
                    let isles = noise2(cs * 5.5, sn * 5.5, r.own + 4);
                    let crest = -0.035
                        + (0.085 * (rim - 0.45) + 0.055 * isles) * self.land
                        + 0.022 * (self.land - 1.0);
                    let wide = 0.10 + 0.05 * rim;
                    let d = far - 1.0;
                    let shape = if d > 0.0 {
                        // Outside it drops away.
                        crest - 0.72 * smooth(0.02, 0.36, d) - 0.05 * smooth(0.0, 0.10, d)
                    } else {
                        let floor = -0.11 - 0.09 * smooth(0.0, -0.9, d);
                        mix(crest, floor, smooth(wide * 0.5, wide * 2.4, -d))
                    };
                    let shape = shape + 0.018 * fbm2(x * 7.0, z * 7.0, r.own + 7, octaves);
                    h = h.max(shape);
                }
                h
            }
            1 => {
                // Banks drawn out by the tide.
                let w = 0.9 * fbm2(x * 0.28, z * 0.28, s + 2, 2);
                let (u, v) = (x * 0.34 + w, z * 0.80 + 1.4 * w);
                let big = fbm2(u, v, s, octaves);
                let rib = (noise2(u * 3.2 + big * 2.0, v * 2.6, s + 9)).abs();
                -0.17 + 0.34 * big + 0.13 * self.land - 0.10 * smooth(0.20, 0.0, rib)
            }
            2 => {
                let w = fbm2(x * 0.4, z * 0.4, s + 2, 3);
                // Channels: the lines where slow noise crosses zero, wide
                // ones and narrow ones branching off.
                let one = fbm2(x * 0.42 + 0.9 * w, z * 0.42 - 0.6 * w, s, octaves.min(4)).abs();
                let two = fbm2(
                    x * 1.15 + 1.1 * w,
                    z * 1.15 + 0.8 * w,
                    s + 11,
                    octaves.min(4),
                )
                .abs();
                let three = fbm2(x * 2.4 + 1.3 * w, z * 2.4 - 1.1 * w, s + 21, 3).abs();
                let coast = 0.13 * (z - 4.4) + 0.5 * w + 0.22 * (self.land - 1.0);
                let cut = (one * 1.25 - 0.10)
                    .min(two * 1.0 - 0.045)
                    .min(three * 0.60 - 0.014);
                (cut * 0.75).min(0.20 + coast * 0.25).max(-0.40)
                    + 0.012 * noise2(x * 9.0, z * 9.0, s + 5)
            }
            _ => {
                let (u, v) = (
                    x + 0.10 * fbm2(x * 1.6, z * 1.6, s + 2, 3),
                    z + 0.10 * fbm2(x * 1.6, z * 1.6, s + 3, 3),
                );
                let mut h = -0.6f32;
                let lead = smooth(
                    0.05,
                    0.40,
                    fbm2(x * 0.30, z * 0.30, s + 5, 3) + 0.24 * self.land,
                );
                for (k, fine) in [1.05f32, 2.7, 7.0].into_iter().enumerate() {
                    let cl = cell(u * fine, v * fine, s + 30 + k as i32, 0.95);
                    let gap = [0.045, 0.10, 0.20][k] + 0.10 * (1.0 - lead);
                    let share = [0.62, 0.55, 0.38][k] * (0.35 + 0.65 * lead) * self.land.min(1.4);
                    if cl.own < share {
                        h = h.max(((cl.edge - gap) / fine * 0.9).clamp(-0.10, 0.028));
                    }
                }
                h
            }
        }
    }

    fn cloud(&self, x: f32, z: f32, octaves: u32) -> f32 {
        if self.clouds <= 0.0 {
            return 0.0;
        }
        let n = fbm2(x * 0.95, z * 0.95, self.sheet + 60, octaves) * 1.25
            + 0.30 * noise2(x * 0.21, z * 0.21, self.sheet + 70);
        smooth(0.60 - 0.26 * self.clouds, 1.12 - 0.26 * self.clouds, n)
    }
}

impl Stage for Sea {
    fn look(&self) -> Look {
        Look {
            exposure: 1.32,
            contrast: 1.42,
            colour: 1.24,
            bloom: 0.10,
            edges: 0.32,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let ray = self.eye.ray(x, y);
        let d = ray.d;
        if d.y > -0.03 {
            return (c.mist.mix(c.light, 0.3)).into();
        }
        let t = -ray.o.y / d.y;
        let p = ray.at(t);
        let wide = px * self.eye.tan * t;
        let octaves = if wide < 0.004 { 7 } else { 5 };
        let h = self.ground(p.x, p.z, octaves);
        let floes = self.style == 3;
        let s = self.sheet;
        let fine = smooth(0.02, 0.003, wide);
        // Seen under clouds the sun is gone.
        let away = 0.55;
        let shade = 1.0
            - 0.62
                * self.cloud(
                    p.x + self.sun.x / self.sun.y * away,
                    p.z + self.sun.z / self.sun.y * away,
                    3,
                );
        let sun = c.light * (1.25 * shade) + c.mist * 0.22;
        // --- The water.
        let deep = (-h).max(0.0);
        let sand = c.accent * (0.86 + 0.14 * noise2(p.x * 9.0, p.z * 9.0, s + 80));
        // Corals: dark patches on the shallow bottom.
        let patch = fbm2(p.x * 4.2, p.z * 4.2, s + 82, 4);
        let head = cell(p.x * 13.0, p.z * 13.0, s + 84, 0.9);
        let coral = smooth(0.05, 0.40, patch) * 0.55
            + smooth(0.32, 0.12, head.far) * f32::from(u8::from(head.own < 0.35)) * 0.6 * fine;
        let coral = coral * smooth(0.02, 0.07, deep) * if floes { 0.0 } else { 1.0 };
        let bed = sand.mix(c.extra.mix(c.deep, 0.45), coral.min(0.85));
        // Red goes first, then green: the colour of the depth.
        let k = 5.2 / self.clear;
        let take = v3(
            1.0 + 1.6 * (1.0 - c.main.x),
            0.30 + 0.75 * (1.0 - c.main.y),
            0.26 + 0.75 * (1.0 - c.main.z),
        );
        let gone = (take * (deep * k * 1.35)).map(|v| exp(-v));
        let body = c
            .main
            .mix(c.deep, smooth(0.05, 0.50, deep / self.clear.sqrt()));
        let glow = 1.0 - exp(-deep * k * 1.5);
        let mut water = bed * gone * 0.72 + body * (0.52 * glow);
        // Waves: too small to see one by one, but they glitter.
        let swell = |x: f32, z: f32| {
            0.6 * noise2(x * 11.0 + z * 4.0, z * 17.0, s + 90)
                + 0.4 * noise2(x * 31.0, z * 47.0 + x * 9.0, s + 91)
        };
        let e = 0.006f32.max(wide);
        let (w0, w1, w2) = (swell(p.x, p.z), swell(p.x + e, p.z), swell(p.x, p.z + e));
        let calm = 0.35 + 0.65 * smooth(0.02, 0.35, deep);
        let n = v3((w0 - w1) / e, 1.0 / (0.0048 * calm), (w0 - w2) / e).unit();
        let k = (1.0 + d.dot(n)).clamp(0.0, 1.0);
        let f = 0.02 + 0.98 * k * k * k * k * k;
        let r = d.mirror(n);
        let sky = c.mist.mix(c.light, 0.25);
        let glint = pow(r.dot(self.sun).max(0.0), 90.0);
        water = water * c.light.mix(V3::all(1.0), 0.35) * (0.28 + 0.92 * shade);
        water = water * (1.0 - f) + sky * (f * 0.8) + c.light * (glint * 1.0 * shade);
        water *= 1.0 + 0.055 * w0 * fine;
        // Surf: lines of foam along the edge and over the reef.
        let mut foam = 0.0f32;
        if !floes {
            let torn = fbm2(p.x * 16.0, p.z * 16.0, s + 95, 4);
            let edge = smooth(0.016, 0.0, (deep - 0.004 - 0.010 * torn).abs());
            let out = smooth(0.20, 0.80, noise2(p.x * 0.8, p.z * 0.8, s + 96) + 0.6);
            let roll = sin(deep * 210.0 + 3.0 * noise2(p.x * 2.0, p.z * 2.0, s + 97));
            foam = edge * 0.8
                + out
                    * smooth(0.62, 1.0, roll + 0.55 * torn)
                    * smooth(0.085, 0.03, deep)
                    * smooth(0.0, 0.012, deep)
                    * 0.65;
        }
        let foam = foam * smooth(-0.004, 0.004, deep);
        water = water.mix(c.light * (0.95 * (0.4 + 0.6 * shade)), foam.min(0.95));
        // --- The land.
        let mut out = water;
        let edge = wide.max(0.0008) * 0.35;
        let dry = smooth(-edge, edge, h);
        if dry > 0.0 {
            let e = 0.010f32.max(wide * 1.5);
            let rise = |x: f32, z: f32| {
                let h = self.ground(x, z, octaves);
                if floes {
                    return h.max(0.0) * 1.5 + 0.004 * fbm2(x * 6.0, z * 6.0, s + 40, 3);
                }
                // Trees stand on it, in rounded crowns.
                let green = smooth(0.020, 0.040, h);
                let crown = cell(x * 34.0, z * 34.0, s + 41, 0.9);
                h.max(0.0) * 0.8 + green * (0.012 + 0.016 * (1.0 - crown.far * 1.5).max(0.0))
            };
            let r0 = rise(p.x, p.z);
            let n = v3(
                (r0 - rise(p.x + e, p.z)) / e,
                1.0,
                (r0 - rise(p.x, p.z + e)) / e,
            )
            .unit();
            let lit = n.dot(self.sun).max(0.0);
            let land = if floes {
                let blue = c.main.mix(c.accent, smooth(0.0, 0.020, h));
                let snow = blue * (0.90 + 0.10 * noise2(p.x * 14.0, p.z * 14.0, s + 42));
                snow * (sun * (0.20 + 0.72 * lit))
            } else {
                let crown = cell(p.x * 34.0, p.z * 34.0, s + 41, 0.9);
                let i = (crown.own * 9999.0) as i32;
                let leaf =
                    c.extra.mix(c.main, 0.12 * hash(i, 1, 1)) * (0.42 + 0.60 * hash(i, 2, 1));
                let wood = 0.5 + 0.5 * fbm2(p.x * 3.0, p.z * 3.0, s + 43, 4);
                let green = smooth(0.016, 0.026, h + 0.016 * (wood - 0.5));
                let wet = smooth(0.012, 0.0, h);
                let beach = sand * (1.0 - 0.34 * wet);
                beach.mix(leaf * 0.8, green) * (sun * (0.12 + 0.88 * lit))
            };
            out = out.mix(land, dry);
        } else if floes {
            // The foot of a floe shows blue under the water.
            out = out.mix(
                c.main.mix(c.accent, 0.35) * 0.62,
                smooth(-0.045, -0.002, h) * 0.75,
            );
        }
        // Clouds between it and us, and the air.
        let up = ray.at((1.05 - ray.o.y) / d.y);
        let cover = self.cloud(up.x, up.z, 6);
        if cover > 0.0 {
            let toward = self.cloud(up.x + self.sun.x * 0.16, up.z + self.sun.z * 0.16, 4);
            let bright = 0.62 + 0.55 * (cover - toward) + 0.30 * cover;
            let white = c.light * (0.95 * bright.max(0.2)) + c.mist * 0.12;
            out = out.mix(white, (cover * 1.15).min(0.96));
        }
        let haze = 1.0 - exp(-(t - 3.5).max(0.0) * 0.030);
        out.mix(c.mist.mix(c.light, 0.25) * 0.85, haze).into()
    }
}
