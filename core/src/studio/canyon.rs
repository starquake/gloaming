//! Canyon: narrow ways through banded rock, light falling in from above.

use super::light::{Eye, Ray, Walk, march, normal, open_sky, shadow};
use super::maths::{
    V3, exp, fbm, fbm2, hash, mix, noise, noise2, pow, sin, sin_cos, smax, smooth, v3,
};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "canyon",
    title: "Canyon",
    about: "Narrow ways through banded rock, with light falling in from above",
    style_hint: "Which canyon",
    styles: &[
        Style {
            name: "slot",
            about: "flowing walls close together, a shaft of light in the dust",
        },
        Style {
            name: "gorge",
            about: "a wide gorge of layered cliffs under an open sky",
        },
        Style {
            name: "marble",
            about: "polished pale stone, veined",
        },
        Style {
            name: "flooded",
            about: "still water on the ground, mirroring the walls",
        },
    ],
    palettes: &[
        Palette {
            name: "antelope",
            colours: [
                "#1f0b2a", "#8d6bd0", "#ffe2a8", "#e0662a", "#f7a04a", "#7a2a5a",
            ],
        },
        Palette {
            name: "coralrock",
            colours: [
                "#22101c", "#c79ad0", "#ffe9d6", "#d9726a", "#f3b49a", "#8a3a5e",
            ],
        },
        Palette {
            name: "bone",
            colours: [
                "#1c1a1e", "#a8b4c4", "#fff6e6", "#d6c8b4", "#f0e6d6", "#8c8078",
            ],
        },
        Palette {
            name: "redrock",
            colours: [
                "#1a0806", "#7fa3cc", "#ffd9a0", "#b23a1c", "#e07a3a", "#5e1a18",
            ],
        },
        Palette {
            name: "bluehour",
            colours: [
                "#070b1e", "#4a7ad0", "#ffc89a", "#4a5ea0", "#8a9ad8", "#2a2a66",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "gap",
            title: "Gap",
            hint: "How far the walls are apart",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "bands",
            title: "Layers",
            hint: "How clearly the layers of the rock show",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "beam",
            title: "Light Shaft",
            hint: "How strong the light in the dust is",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "warmth",
            title: "Glow",
            hint: "How much the walls light each other",
            min: 0.3,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

/// One way through the rock, starting at the eye.
struct Way {
    /// Its direction on the ground, and the one across it.
    ahead: V3,
    across: V3,
    phase: f32,
    side: f32,
    /// How far along it the light falls in.
    lit: f32,
}

struct Rock {
    eye: Eye,
    cols: Colours,
    style: usize,
    sheet: i32,
    ways: Vec<Way>,
    width: f32,
    bands: f32,
    beam: f32,
    warmth: f32,
    sun: V3,
    ground: f32,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [width, bands, beam, warmth] = b.sliders;
    let tan = if b.style == 1 { 0.62 } else { 0.78 };
    let sides: &[f32] = if b.wide > 2.5 { &[-1.0, 1.0] } else { &[1.0] };
    let first = b.side();
    let ways = sides
        .iter()
        .map(|s| {
            let (sn, cs) = sin_cos(b.spot(first * s) * tan * if b.wide > 2.5 { 1.0 } else { 0.5 });
            Way {
                ahead: v3(sn, 0.0, cs),
                across: v3(cs, 0.0, -sn),
                phase: b.uniform(0.0, 6.0),
                side: b.side(),
                lit: b.uniform(4.6, 6.2),
            }
        })
        .collect();
    let gorge = b.style == 1;
    Box::new(Rock {
        eye: Eye::new(
            v3(0.0, if gorge { 2.4 } else { 1.45 }, 0.0),
            v3(0.0, [1.85, 2.85, 1.85, 1.38][b.style], 1.0),
            tan,
        )
        .panorama(),
        cols: b.cols,
        style: b.style,
        sheet: b.sheet(),
        ways,
        width: width * [1.02, 3.4, 1.15, 1.45][b.style],
        bands,
        beam: beam * [1.0, 0.0, 0.8, 0.75][b.style],
        warmth,
        sun: v3(b.side() * b.uniform(0.35, 0.6), 1.0, 0.45).unit(),
        ground: if b.style == 3 { 0.34 } else { 0.0 },
    })
}

impl Rock {
    /// How far the nearest wall is, inside the canyon.
    fn walls(&self, p: V3) -> f32 {
        let gorge = self.style == 1;
        let mut open = -9.0f32;
        for w in &self.ways {
            let (along, side) = (p.dot(w.ahead), p.dot(w.across));
            let y = p.y;
            let mut wide = self.width;
            let mid;
            if gorge {
                mid = w.side * 1.9 * sin(along * 0.16 + w.phase) * smooth(0.0, 6.0, along);
                // Cliffs step back in ledges as they rise, and buttresses
                // stand out from them.
                let foot = v3(p.x, 0.0, p.z);
                wide += 1.5 * noise(foot * 0.21 + V3::all(w.phase));
                let step = y * 0.24 + 0.30 * noise(foot * 0.17 + V3::all(3.0));
                let ledge = step.floor() + smooth(0.70, 1.0, step - step.floor());
                wide += 1.25 * ledge + 0.10 * y;
            } else {
                // Water cut it in curves, each height a little otherwise.
                mid = w.side
                    * (0.62 * sin(along * 0.62 + w.phase + y * 0.20)
                        + 0.30 * sin(along * 1.31 + w.phase * 2.0 - y * 0.46))
                    * smooth(0.0, 2.5, along);
                wide *= 0.80 + 0.26 * sin(y * 0.82 + along * 0.55 + w.phase) + 0.045 * y;
            }
            let back = along + 1.6 * self.width.max(1.0);
            open = smax(open, (wide - (side - mid).abs()).min(back), 0.7);
        }
        // Flutes and hollows.
        let s = (self.sheet % 89) as f32;
        let q = if gorge {
            v3(p.x * 0.60, p.y * 0.07, p.z * 0.60)
        } else {
            v3(p.x * 0.55, p.y * 0.62, p.z * 0.55)
        };
        let big = noise(q + V3::all(s));
        let mid = if gorge {
            // Upright joints, and the edges of the layers.
            0.75 * noise(v3(p.x * 1.9, p.y * 0.22, p.z * 1.9) + V3::all(s))
                + 0.45 * noise2(Self::layer(p) * 3.4, 0.5, self.sheet + 23)
        } else {
            noise(v3(p.x * 1.5, p.y * 1.05, p.z * 1.5) + V3::all(s))
        };
        open + if gorge { 0.70 } else { 0.42 } * big + if gorge { 0.24 } else { 0.13 } * mid
    }

    fn floor(&self, x: f32, z: f32) -> f32 {
        0.16 * noise2(x * 0.7, z * 0.7, self.sheet + 9)
            + 0.03 * noise2(x * 3.1, z * 3.1, self.sheet + 10)
    }

    fn field(&self, p: V3) -> f32 {
        smax(-9.0, self.walls(p), 0.01).min(p.y - self.floor(p.x, p.z))
    }

    /// The height a layer of the rock had before it was tilted and bent.
    fn layer(p: V3) -> f32 {
        p.y + 0.16 * p.x
            + 0.07 * p.z
            + 0.30 * noise(p * 0.45 + V3::all(7.0))
            + 0.05 * noise(p * 1.9)
    }

    /// The light in the shaft at `p`, without the dust.
    fn shaft(&self, p: V3) -> f32 {
        let mut sum = 0.0;
        for w in &self.ways {
            let foot = w.ahead * w.lit;
            let q = p - foot;
            // Along the sun's rays down to the ground.
            let g = q - self.sun * (q.y / self.sun.y);
            let (a, b) = (g.dot(w.ahead), g.dot(w.across));
            let edge = 0.20 * noise2(a * 2.3, b * 2.3, self.sheet + 30);
            sum += smooth(0.72, 0.30, (a * a * 0.8 + b * b * 1.5).sqrt() + edge);
        }
        sum.min(1.0)
    }

    fn sky(&self, d: V3) -> V3 {
        let c = &self.cols;
        if self.style == 1 {
            let veil = fbm2(
                d.x * 2.2 / (d.y + 0.3),
                d.z * 2.2 / (d.y + 0.3),
                self.sheet + 50,
                5,
            );
            return c.mist.mix(
                c.light,
                smooth(0.75, 0.0, d.y) * 0.65 + 0.22 * smooth(0.05, 0.6, veil),
            ) * 1.05;
        }
        c.light.mix(c.mist, 0.25) * 2.6
    }

    /// The colour and light of the rock at `p`.
    fn stone(&self, p: V3, n: V3, t: f32, d: V3, px: f32) -> V3 {
        let c = &self.cols;
        let (gorge, marble) = (self.style == 1, self.style == 2);
        let ground = p.y - self.floor(p.x, p.z) < 0.02;
        let fine = smooth(0.03, 0.003, px * t);
        let layer = Self::layer(p);
        let mut tint;
        let mut n = n;
        if ground {
            let ripple = noise2(p.x * 5.0 + noise2(p.x, p.z, 3), p.z * 13.0, self.sheet + 11);
            tint = c.main.mix(c.accent, 0.55) * (0.90 + 0.10 * ripple * fine);
            n = (n + v3(0.0, 0.0, 0.10 * ripple * fine)).unit();
        } else if marble {
            let v = fbm(p * 0.9 + V3::all(3.0), 4);
            let vein = pow(
                1.0 - (fbm(p * 1.3 + V3::all(v * 1.6), 4) * 2.6).abs().min(1.0),
                6.0,
            );
            let soft = pow(1.0 - (v * 2.2).abs().min(1.0), 2.0);
            tint = c.accent.mix(c.main, 0.45 + 0.35 * v).mix(c.light, 0.45);
            tint = tint.mix(c.extra, ((0.55 * vein + 0.22 * soft) * self.bands).min(0.9));
        } else {
            // Bands thick and thin, and fine lines within them.
            let k = if gorge { 1.5 } else { 2.6 };
            let slow = noise2(layer * k * 0.6, 0.5, self.sheet + 20);
            let band = noise2(layer * k * 2.6, 1.5, self.sheet + 21);
            let line = noise2(layer * k * 15.0, 2.5, self.sheet + 22);
            tint = c.main.mix(
                c.accent,
                (0.5 + 0.9 * slow * self.bands.min(1.0)).clamp(0.0, 1.0),
            );
            tint = tint.mix(
                c.extra,
                (smooth(0.15, 0.65, band) * 0.50 * self.bands).min(0.85),
            );
            tint *= 1.0 + (0.20 * line * fine + 0.10 * band) * self.bands;
            let e = if gorge { 0.05 } else { 0.035 };
            // The harder layers stand out.
            n = (n + V3::UP * (line * e * 4.0 * fine * self.bands)).unit();
            let stain = noise(v3(p.x * 1.7, p.y * 0.13, p.z * 1.7));
            if gorge {
                tint *= 1.0 - 0.45 * smooth(0.15, 0.7, stain);
            }
        }
        let open = open_sky(p, n, if gorge { 1.4 } else { 0.5 }, |p| self.field(p));
        let high = (p.y / if gorge { 11.0 } else { 6.2 }).clamp(0.0, 1.0);
        if gorge {
            let walk = Walk {
                from: 0.06,
                to: 16.0,
                steps: 40,
                pace: 0.85,
                near: 0.05,
            };
            let l = self.sun;
            let lit = n.dot(l).max(0.0);
            let sun = if lit > 0.0 {
                lit * shadow(p + n * 0.05, l, walk, 14.0, |p| self.field(p))
            } else {
                0.0
            };
            let sky = c.mist * (0.30 * open * (0.45 + 0.55 * n.y.max(0.0)));
            // The lit walls send their own colour on.
            let back = c.main * c.light * (0.22 * self.warmth * open * (0.35 + 0.65 * high));
            return tint * (c.light * (2.7 * sun) + sky + back);
        }
        // Light comes in at the top and is thrown from wall to wall, each
        // time taking more of the rock's colour.
        let g = high * high;
        let down = c.light * (2.7 * g * (0.55 + 0.45 * n.y))
            + c.accent * c.light * (1.35 * self.warmth * pow(high, 0.9))
            + c.main
                * (0.46 * self.warmth * (0.35 + 0.65 * (1.0 - high)) * smooth(-0.4, 0.8, high))
            + c.mist * (0.20 * (1.0 - high) * (0.55 + 0.45 * n.y));
        // Facing the opening ahead, facing up: brighter.
        let face = 0.55 + 0.45 * n.dot(v3(-self.sun.x, 0.55, -0.25).unit());
        let mut out = tint * down * (face * (0.18 + 0.82 * open));
        // Where the shaft lands, and what it throws around.
        let hit = self.shaft(p) * n.dot(self.sun).max(0.0).max(if ground { 0.6 } else { 0.0 });
        out += tint * c.light * (hit * 5.0 * self.beam);
        for w in &self.ways {
            let q = w.ahead * w.lit + V3::UP * 0.1 - p;
            let far = q.dot(q);
            let l = q.unit();
            out += tint
                * c.light
                * c.accent
                * (1.9 * self.beam * self.warmth * (0.25 + 0.75 * n.dot(l).max(0.0)) * open
                    / (0.8 + far));
        }
        if marble {
            let r = d.mirror(n);
            let k = 1.0 + d.dot(n).min(0.0);
            out += c.light * (0.55 * pow(k, 4.0) * smooth(0.1, 0.9, r.y) * open);
        }
        out
    }

    /// The light along `ray` from the rock or the sky.
    fn seen(&self, ray: Ray, walk: Walk, px: f32) -> (V3, f32) {
        match march(ray, walk, |p| self.field(p)) {
            Some(t) => {
                let p = ray.at(t);
                let n = normal(p, 0.004 + 0.0015 * t, |p| self.field(p));
                (self.stone(p, n, t, ray.d, px), t)
            }
            None => (self.sky(ray.d), walk.to),
        }
    }
}

impl Stage for Rock {
    fn look(&self) -> Look {
        Look {
            exposure: [1.55, 1.05, 1.25, 1.55][self.style],
            contrast: 1.34,
            colour: 1.28,
            bloom: 0.16,
            edges: 0.40,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        let ray = self.eye.ray(x, y);
        let gorge = self.style == 1;
        let walk = Walk {
            from: 0.05,
            to: if gorge { 60.0 } else { 24.0 },
            steps: 110,
            pace: if gorge { 0.62 } else { 0.66 },
            near: 0.0009f32.max(px * 0.4),
        };
        let wet = self.style == 3 && ray.d.y < 0.0;
        let water = (self.ground - ray.o.y) / ray.d.y;
        let (mut out, mut t) = self.seen(ray, walk, px);
        if wet && water < t {
            let p = ray.at(water);
            let wave = |x: f32, z: f32| 0.006 * fbm2(x * 2.2, z * 2.2, self.sheet + 60, 3);
            let e = 0.03;
            let h = wave(p.x, p.z);
            let n = v3(
                (h - wave(p.x + e, p.z)) / e,
                1.0,
                (h - wave(p.x, p.z + e)) / e,
            )
            .unit();
            let back = Ray {
                o: p + V3::UP * 0.01,
                d: ray.d.mirror(n),
            };
            let (image, _) = self.seen(back, walk, px * 2.0);
            let k = (1.0 + ray.d.dot(n)).clamp(0.0, 1.0);
            let f = 0.05 + 0.95 * k * k * k * k * k;
            let deep = exp(-(t - water) * 2.2);
            out = (out * deep + c.mist * c.main * (0.10 * (1.0 - deep))) * (1.0 - f)
                + image * (f * 0.96).max(0.24);
            t = water;
        }
        if gorge {
            let haze = 1.0 - exp(-t * 0.016);
            let near = ray.d.dot(self.sun).max(0.0);
            return out
                .mix(c.mist.mix(c.light, 0.35 + 0.3 * near) * 0.62, haze)
                .into();
        }
        // The dust in the shaft, lit.
        if self.beam > 0.0 {
            let far = t.min(11.0);
            let steps = 26u8;
            let step = far / f32::from(steps);
            let start = hash((x / px) as i32, (y / px) as i32, 5);
            let mut sum = 0.0;
            for i in 0..steps {
                let p = ray.at((f32::from(i) + start) * step);
                let s = self.shaft(p);
                if s > 0.0 {
                    let dust = 0.62 + 0.55 * fbm(v3(p.x * 1.5, p.y * 0.8, p.z * 1.5), 3);
                    sum += s * dust.max(0.0) * mix(1.15, 0.65, (p.y / 5.0).clamp(0.0, 1.0));
                }
            }
            out += c.light * (sum * step * 0.60 * self.beam);
        }
        // Air between here and there.
        let haze = 1.0 - exp(-t * 0.030);
        out.mix(c.accent.mix(c.light, 0.4) * 0.30, haze).into()
    }
}
