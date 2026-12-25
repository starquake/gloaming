//! Habitat: a land on the inside of a turning cylinder.

use super::light::{Eye, Ray};
use super::maths::{
    Grid, V3, atan2, exp, fbm, fbm2, hash, mix, noise, noise2, pow, sin, sin_cos, smooth, v3,
};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::{PI, TAU};

pub(super) static SET: Set = Set {
    id: "habitat",
    title: "Habitat",
    about: "Fields, rivers and towns on the inside of a turning world, curving up overhead",
    style_hint: "Who lives there, and at what hour",
    styles: &[
        Style {
            name: "fields",
            about: "farmland, woods and small towns by the river",
        },
        Style {
            name: "city",
            about: "built all around, towers pointing inwards",
        },
        Style {
            name: "islands",
            about: "a sea that bends upwards, with islands",
        },
        Style {
            name: "night",
            about: "the lamp is low, the towns are lit",
        },
    ],
    palettes: &[
        Palette {
            name: "spring",
            colours: [
                "#1c4058", "#a8d0e4", "#fff0d0", "#5c8c3c", "#c8b45a", "#e8e4dc",
            ],
        },
        Palette {
            name: "autumn",
            colours: [
                "#2c3850", "#e0c0a0", "#ffd8a0", "#a8642c", "#d8a040", "#f0dcc8",
            ],
        },
        Palette {
            name: "evening",
            colours: [
                "#1c1a44", "#d88c9c", "#ffc08a", "#4c6a54", "#a8845c", "#ffe0c0",
            ],
        },
        Palette {
            name: "frost",
            colours: [
                "#1a3454", "#c0d8ec", "#f4f8ff", "#a8bcc4", "#6c8c8c", "#ffffff",
            ],
        },
        Palette {
            name: "bronze",
            colours: [
                "#102c30", "#80b0a4", "#ffe4b8", "#3c7464", "#b8703c", "#f4e0c0",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "clouds",
            title: "Clouds",
            hint: "How much of the land they hide",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "How soon the far side fades",
            min: 0.2,
            max: 2.5,
        },
        Slider {
            key: "towns",
            title: "Towns",
            hint: "How much is built",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "width",
            title: "Width",
            hint: "From a narrow tube to a wide world",
            min: 0.6,
            max: 1.8,
        },
    ],
    switch: None,
    build,
};

const LENGTH: f32 = 8200.0;

struct World {
    eye: Eye,
    radius: f32,
    /// Height of the land, woods, towns.
    land: Grid<3>,
    style: usize,
    cols: Colours,
    clouds: f32,
    haze: f32,
    sheet: i32,
    spin: f32,
}

/// The land at a place on the cylinder: its height over the water, how
/// wooded it is and how much of a town.
fn shape(style: usize, towns: f32, sheet: i32, radius: f32, around: f32, z: f32) -> [f32; 3] {
    let (s, c) = sin_cos(around / radius);
    let p = v3(c * radius, s * radius, z);
    let off = V3::all((sheet % 1000) as f32 * 0.37);
    let wide = fbm(p * 0.00125 + off, 4);
    let fine = fbm(p * 0.006 + off, 4);
    // A river along the axis, meandering.
    let bend = noise2(z * 0.0009, 0.3, sheet) * 0.45 + noise2(z * 0.003, 0.3, sheet + 1) * 0.10;
    let turn_off = (around / radius - 4.05 - bend) / TAU;
    let river = (turn_off - turn_off.round_ties_even()).abs() * TAU * radius;
    let height = match style {
        2 => (wide + 0.02) * 330.0 + fine * 40.0 - 26.0,
        1 => {
            let land = 10.0 + fine * 8.0;
            land.min((river - 46.0) * 0.35)
        }
        _ => {
            let land = 16.0 + (wide * 130.0).max(-6.0) + fine * 22.0;
            land.min((river - 30.0 - 30.0 * (1.0 + wide)) * 0.30)
        }
    };
    let woods = noise(p * 0.0052 + off * 1.7) + 0.6 * noise(p * 0.017 + off) + height * 0.006;
    let dense = match style {
        1 => 0.24,
        2 => -0.46,
        3 => -0.08,
        _ => -0.32,
    };
    // Towns like the water, and level ground.
    let town = noise(p * 0.0024 - off) + dense + 0.35 * (towns - 1.0) - height.max(0.0) * 0.006
        + 0.30 * smooth(420.0, 80.0, river);
    [height, woods, town * towns.min(1.0)]
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [clouds, haze, towns, width] = b.sliders;
    let radius = 1000.0 * width;
    let sheet = b.sheet();
    let style = b.style;
    let round = radius * TAU;
    let side_len = round.max(LENGTH + 900.0);
    let cells = 1700;
    let land = Grid::new(
        (round * 0.5, LENGTH * 0.5),
        side_len / cells as f32,
        cells,
        |around, z| shape(style, towns, sheet, radius, around, z),
    );
    let side = b.side();
    let tan = 0.36;
    let around = b.spot(side) * tan;
    let (s, c) = sin_cos(around);
    // From a low hill: over the land here, not far from it.
    let here = land.get(radius * 1.5 * PI, 1500.0)[0].max(0.0);
    let up = here
        + if style == 1 {
            b.uniform(150.0, 200.0)
        } else {
            b.uniform(60.0, 95.0)
        };
    let o = v3(0.0, -radius + up, 1500.0);
    let rise = 0.13;
    Box::new(World {
        eye: Eye::new(o, o + v3(-s, rise, c), tan).panorama(),
        radius,
        land,
        style,
        cols: b.cols,
        clouds,
        haze,
        sheet,
        spin: b.uniform(0.0, TAU),
    })
}

struct Ground {
    height: f32,
    woods: f32,
    town: f32,
    /// Of the building here, 0 for none.
    house: f32,
    lot: (i32, i32),
    /// Where on its lot, from its middle.
    at: (f32, f32),
    /// How far to go before there can be another wall.
    free: f32,
}

impl World {
    /// How far around the cylinder, and how far off its floor.
    fn round(&self, p: V3) -> (f32, f32) {
        let r = (p.x * p.x + p.y * p.y).sqrt();
        let a = atan2(p.y, p.x);
        let a = if a < 0.0 { a + TAU } else { a };
        (a * self.radius, self.radius - r)
    }

    fn ground(&self, around: f32, z: f32, houses: bool) -> Ground {
        let [height, woods, town] = self.land.get(around, z);
        let mut g = Ground {
            height,
            woods,
            town,
            house: 0.0,
            lot: (0, 0),
            at: (0.0, 0.0),
            free: f32::MAX,
        };
        if houses && town > 0.0 && height > 1.5 {
            let size = if self.style == 1 { 48.0 } else { 24.0 };
            let (x, y) = (around / size, z / size);
            let (i, j) = (x.floor(), y.floor());
            let (u, v) = (x - i - 0.5, y - j - 0.5);
            g.lot = (i as i32, j as i32);
            g.at = (u * size, v * size);
            let pick = hash(g.lot.0, g.lot.1, self.sheet);
            let half = 0.17 + 0.20 * hash(g.lot.0, g.lot.1, self.sheet + 1);
            // Every so many lots a street, and here and there a square.
            let out = (0.5 - u.abs()).min(0.5 - v.abs());
            g.free = out * size + 0.3;
            let built = pick < 0.30 + town * 0.9;
            if built {
                let (a, b) = ((u.abs() - half).max(0.0), (v.abs() - half).max(0.0));
                g.free = g.free.min((a * a + b * b).sqrt() * size + 0.3);
            }
            if built && u.abs() < half && v.abs() < half {
                let tall = hash(g.lot.0, g.lot.1, self.sheet + 2);
                g.house = if self.style == 1 {
                    let centre = smooth(0.25, 0.75, town);
                    12.0 + 60.0 * tall * tall + 240.0 * centre * tall * tall * tall * tall
                } else {
                    6.0 + 9.0 * tall + 40.0 * smooth(0.25, 0.6, town) * tall * tall * tall
                };
            }
        }
        g
    }

    fn lamp() -> V3 {
        v3(0.0, 0.0, LENGTH)
    }

    /// The end of the world: a wall with rings, and the lamp in the middle.
    fn cap(&self, p: V3, px: f32, t: f32) -> V3 {
        let c = &self.cols;
        let r = (p.x * p.x + p.y * p.y).sqrt() / self.radius;
        let a = atan2(p.y, p.x) + self.spin;
        let foot = px * self.eye.tan * t / self.radius;
        let rings = r * 9.0;
        let ring = smooth(
            0.06 + foot * 9.0,
            0.03,
            (rings - rings.round_ties_even()).abs(),
        );
        let spokes = a * 12.0 / TAU;
        let spoke = smooth(0.030, 0.015, (spokes - spokes.round_ties_even()).abs() * r);
        let hills = smooth(0.80, 0.97, r + 0.05 * fbm2(a * 5.0, r * 6.0, self.sheet, 4));
        let steel = c.mist.mix(c.extra, 0.3) * (0.26 + 0.18 * ring.max(spoke));
        let wall = steel.mix(c.main * 0.35, hills);
        let near = 1.0 / (0.06 + r * r * 5.0);
        let light = if self.style == 3 { 0.05 } else { 0.22 };
        let disc = smooth(0.125 + foot, 0.12, r);
        let core = if self.style == 3 { 1.6 } else { 26.0 };
        wall * (c.light * (near * light) + c.mist * 0.2) + c.light * (disc * core)
    }

    fn shade(&self, ray: Ray, t: f32, px: f32) -> V3 {
        let c = &self.cols;
        let night = self.style == 3;
        let p = ray.at(t);
        let foot = t * self.eye.tan * px;
        let (around, high) = self.round(p);
        let g = self.ground(around, p.z, true);
        let r = (p.x * p.x + p.y * p.y).sqrt().max(1.0);
        let up = v3(-p.x / r, -p.y / r, 0.0);
        let east = v3(-p.y / r, p.x / r, 0.0);
        let ahead = v3(0.0, 0.0, 1.0);
        let to = (World::lamp() - p).unit();
        // Light from the lamp at the end, and from the glowing line that
        // runs down the middle.
        let (sun, line, sky) = if night {
            (0.10, 0.05, 0.05)
        } else {
            (2.6, 1.15, 0.30)
        };
        let light = |n: V3| {
            c.light * (n.dot(to).max(0.0) * sun + n.dot(up).max(0.0) * line)
                + c.mist * (sky * (0.6 + 0.4 * n.dot(up)))
        };
        if g.height < 0.0 {
            // Water.
            let fine = 0.05;
            let seen = 0.05 * smooth(26.0, 3.0, foot) + 0.012;
            let n = (up
                + east * (seen * noise2(around * fine, p.z * fine, 3))
                + ahead * (seen * noise2(around * fine, p.z * fine, 4)))
            .unit();
            let m = ray.d.mirror(n);
            let f = 1.0 - (-ray.d.dot(n)).clamp(0.0, 1.0);
            let share = 0.04 + 0.96 * f * f * f * f * f;
            let shore = smooth(-9.0, 0.0, g.height);
            let deep = c.deep.mix(c.main.mix(c.mist, 0.5), 0.10 + 0.35 * shore);
            let glint = pow(m.dot(to).max(0.0), 220.0) * 9.0 + pow(m.dot(to).max(0.0), 14.0) * 0.5;
            let mirrored = c.mist.mix(c.main, 0.3) * if night { 0.05 } else { 0.55 };
            let surf = smooth(
                -1.6,
                -0.2,
                g.height + 0.8 * noise2(around * 0.09, p.z * 0.09, 7),
            );
            let base = deep * light(up) * 0.55;
            return base.mix(mirrored, share)
                + c.light * (glint * sun * 0.35)
                + light(up) * c.extra * (0.35 * surf * smooth(9.0, 2.0, foot));
        }
        // The slope of the land.
        let e = foot.max(5.0);
        let h = |a: f32, z: f32| {
            let [h, w, _] = self.land.get(a, z);
            h.max(0.0) + if w > 0.12 { 7.0 } else { 0.0 }
        };
        let here = h(around, p.z);
        let n = (up * e + east * (here - h(around + e, p.z)) + ahead * (here - h(around, p.z + e)))
            .unit();
        let tone = noise2(around * 0.013, p.z * 0.013, 5);
        if g.house > 0.0 && (high > g.height.max(0.0) + 0.5 || foot > 5.0) {
            // A house: walls, and a roof on top.
            let tall = g.height.max(0.0) + g.house;
            let pick = hash(g.lot.0, g.lot.1, 11);
            let roof = high > tall - 1.2;
            let n = if roof {
                up
            } else if g.at.0.abs() > g.at.1.abs() {
                east * g.at.0.signum()
            } else {
                ahead * g.at.1.signum()
            };
            let wall = c.extra.mix(c.accent, pick * 0.45) * (0.30 + 0.30 * pick);
            let skin = if roof {
                wall.mix(
                    c.accent.mix(c.main, 0.3) * 0.45,
                    if self.style == 1 { 0.45 } else { 0.8 },
                )
            } else {
                wall
            };
            let mut out = skin * light(n);
            // Windows, lit at night.
            let across = if g.at.0.abs() > g.at.1.abs() {
                g.at.1
            } else {
                g.at.0
            };
            let (u, v) = (across / 3.4, high / 3.6);
            let lit = hash(g.lot.0 * 31 + u.floor() as i32, v.floor() as i32, g.lot.1);
            let pane = smooth(0.38, 0.30, (u - u.floor() - 0.5).abs())
                * smooth(0.38, 0.30, (v - v.floor() - 0.5).abs());
            let near = smooth(2.6, 0.9, foot);
            if roof {
                if night {
                    out += c.light * (0.03 * pick);
                }
            } else if night {
                let on = if lit < 0.38 { 1.0 } else { 0.0 };
                let warm = c.light.mix(c.accent, 0.35 * pick);
                out += warm
                    * (mix(
                        0.05 + 0.75 * pick * pick * pick * pick,
                        on * pane * 2.6,
                        near,
                    ) * 0.9);
            } else {
                out *= 1.0 - 0.45 * pane * near;
            }
            return out;
        }
        let steep = 1.0 - n.dot(up);
        let height = g.height;
        // Fields: patches, each with its own crop and direction of rows.
        let (fx, fz) = (
            around / 150.0 + 0.4 * noise2(p.z * 0.004, 0.0, 6),
            p.z / 210.0 + 0.4 * noise2(around * 0.004, 0.0, 8),
        );
        let id = (fx.floor() as i32, fz.floor() as i32);
        let crop = hash(id.0, id.1, self.sheet + 4);
        let edge = ((fx - fx.floor() - 0.5).abs()).max((fz - fz.floor() - 0.5).abs());
        let rows = if hash(id.0, id.1, 5) < 0.5 {
            around
        } else {
            p.z
        };
        let furrow = 1.0 + 0.12 * sin(rows * 0.8) * smooth(2.2, 0.6, foot);
        let field = c.main.mix(c.accent, smooth(0.35, 0.95, crop)) * (0.55 + 0.5 * crop) * furrow;
        let field = field.mix(c.main * 0.35, smooth(0.465, 0.485, edge));
        let grass = c.main.mix(V3::all(c.main.luma()), 0.18) * (0.62 + 0.22 * tone);
        let farmed = smooth(-0.25, -0.05, noise2(around * 0.0028, p.z * 0.0028, 12))
            * smooth(0.10, 0.03, steep)
            * if self.style == 2 { 0.3 } else { 1.0 };
        let mut skin = grass.mix(field, farmed);
        let wood = smooth(
            0.06,
            0.20,
            g.woods + 0.10 * noise2(around * 0.05, p.z * 0.05, 14),
        );
        let crowns = 0.55 + 0.35 * noise2(around * 0.14, p.z * 0.14, 15) * smooth(7.0, 1.5, foot);
        skin = skin.mix(c.main.mix(c.deep, 0.45) * (crowns * 0.62), wood);
        skin = skin.mix(c.mist.mix(c.accent, 0.4) * 0.55, smooth(0.10, 0.30, steep));
        skin = skin.mix(c.extra * 0.9, smooth(105.0, 135.0, height + 14.0 * tone));
        skin = skin.mix(c.accent.mix(c.extra, 0.6) * 0.85, smooth(3.2, 1.2, height));
        let mut out;
        if g.town > 0.0 && height > 1.5 {
            // Streets between the lots, gardens on them.
            let paved = smooth(0.0, 0.06, g.town);
            let street = c.extra.mix(c.mist, 0.5) * 0.30;
            skin = skin.mix(street, paved * if self.style == 1 { 0.85 } else { 0.5 });
            out = skin * light(n);
            if night {
                // Lamps at the corners of the lots, along some streets.
                let lot = if self.style == 1 { 48.0 } else { 24.0 };
                let (x, z) = (around / lot, p.z / lot);
                let (i, j) = (x.round_ties_even(), z.round_ties_even());
                let (u, v) = ((x - i) * lot, (z - j) * lot);
                let main = hash(i as i32, 21, self.sheet).min(hash(j as i32, 22, self.sheet));
                let on = smooth(0.42, 0.30, main) + 0.12 * hash(i as i32, j as i32, 23);
                let size = 1.6 + foot * foot;
                let spot = 9.0 * (1.6 / size) * exp(-(u * u + v * v) / size)
                    + 0.05 * exp(-(u * u + v * v) / 40.0);
                let spot = mix(0.055, spot, smooth(9.0, 4.0, foot));
                out += c.light.mix(c.accent, 0.4) * (spot * paved * on);
            }
        } else {
            out = skin * light(n);
            if night {
                // Farms and roads.
                let far = hash((around / 60.0) as i32, (p.z / 60.0) as i32, 31);
                if far > 0.985 {
                    let (u, v) = (around / 60.0, p.z / 60.0);
                    let (u, v) = (u - u.floor() - 0.5, v - v.floor() - 0.5);
                    let size = 0.0025 + (foot / 60.0) * (foot / 60.0);
                    out += c.light.mix(c.accent, 0.4)
                        * (2.4 * exp(-(u * u + v * v) / size) * (0.0025 / size).max(0.1));
                }
            }
        }
        out
    }

    /// Clouds: how thick, and how lit, where a ray crosses their height.
    fn cloud(&self, p: V3) -> (f32, f32) {
        let s = v3(p.x, p.y, p.z * 0.62) * 0.0021 + V3::all(3.7);
        let n = fbm(s + V3::all((self.sheet % 777) as f32), 5);
        let thick = smooth(
            0.22 - 0.30 * self.clouds,
            0.80 - 0.30 * self.clouds,
            n + 0.12,
        );
        (thick * self.clouds.min(1.0), n)
    }
}

impl Stage for World {
    fn look(&self) -> Look {
        Look {
            exposure: if self.style == 3 { 1.7 } else { 0.72 },
            contrast: 1.36,
            colour: 1.12,
            bloom: 0.14,
            edges: 0.28,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let c = &self.cols;
        // Out to the shell of the world, or its end.
        let a = ray.d.x * ray.d.x + ray.d.y * ray.d.y;
        let half = ray.o.x * ray.d.x + ray.o.y * ray.d.y;
        let reach = |r: f32| {
            let q = half * half - a * (ray.o.x * ray.o.x + ray.o.y * ray.o.y - r * r);
            (q > 0.0 && a > 1e-9).then(|| {
                let q = q.sqrt();
                ((-half - q) / a, (-half + q) / a)
            })
        };
        let shell = reach(self.radius + 1.0).map_or(1e5, |r| r.1);
        let end = if ray.d.z > 0.0 {
            (LENGTH - ray.o.z) / ray.d.z
        } else if ray.d.z < 0.0 {
            -ray.o.z / ray.d.z
        } else {
            1e5
        };
        let to = shell.min(end);
        // Nothing stands higher than this, so begin where it could.
        let top = self.radius - if self.style == 1 { 360.0 } else { 260.0 };
        let from = if ray.o.y < -top {
            1.0
        } else {
            reach(top).map_or(1.0, |r| r.1.max(1.0))
        };
        let from = if self.style == 1 { from } else { from.min(to) };
        let near = self.eye.tan * px * 0.6;
        let mut t = from;
        let mut hit = shell < end;
        let mut before = from;
        for _ in 0..420 {
            if t >= to {
                break;
            }
            let p = ray.at(t);
            let (around, high) = self.round(p);
            let g = self.ground(around, p.z, t < 4200.0);
            let trees = 7.0 * smooth(0.06, 0.16, g.woods) * smooth(2.0, 5.0, g.height);
            let base = high - g.height.max(0.0) - trees;
            let d = if g.house > 0.0 { base - g.house } else { base };
            if d < near * t {
                hit = true;
                if g.house > 0.0 && base > 0.0 {
                    // Into the side of a house: back to its wall.
                    let (mut a, mut b) = (before, t);
                    for _ in 0..8 {
                        let m = (a + b) * 0.5;
                        let p = ray.at(m);
                        let (around, high) = self.round(p);
                        let g = self.ground(around, p.z, true);
                        if g.house > 0.0 && high < g.height.max(0.0) + g.house {
                            b = m;
                        } else {
                            a = m;
                        }
                    }
                    t = b;
                }
                break;
            }
            before = t;
            // Not past the next house in one step, when low over a town.
            let tallest = match self.style {
                _ if t > 4200.0 || g.town < -0.12 => 0.0,
                1 => 72.0 + 240.0 * smooth(0.15, 0.75, g.town),
                _ => 15.0 + 40.0 * smooth(0.15, 0.6, g.town),
            };
            let step = if tallest > 0.0 {
                (base - tallest).max((d * 0.7).min(g.free))
            } else {
                d * 0.7
            };
            t += step.max(near * t);
        }
        let t = t.min(to);
        let mut out = if hit || t < to {
            self.shade(ray, t, px)
        } else {
            self.cap(ray.at(t), px, t)
        };
        // --- Through the air ---------------------------------------------
        let night = self.style == 3;
        let near_lamp = ray.d.dot((World::lamp() - ray.o).unit()).max(0.0);
        let glow = if night { 0.10 } else { 1.0 };
        let air = c.mist * (0.50 * glow)
            + c.light * ((0.85 * pow(near_lamp, 26.0) + 0.18 * pow(near_lamp, 4.0)) * glow);
        let dense = 0.00027 * self.haze;
        // Clouds hang at one height all around: the far crossing first.
        let mut from = t;
        let gone = |way: f32| 1.0 - exp(-way.max(0.0) * dense);
        if let Some((a, b)) = reach(self.radius - 420.0)
            && self.clouds > 0.0
        {
            for s in [b, a] {
                if s <= 0.0 || s >= t {
                    continue;
                }
                let q = ray.at(s);
                let (thick, n) = self.cloud(q);
                // Seen edge on they would be a wall.
                let r = (q.x * q.x + q.y * q.y).sqrt();
                let across = ((q.x * ray.d.x + q.y * ray.d.y) / r).abs();
                let thick =
                    thick * smooth(0.03, 0.30, across) * smooth(LENGTH, LENGTH - 900.0, q.z);
                let lit = c.light * (0.80 + 0.45 * n) + c.mist * 0.35;
                out = out
                    .mix(air, gone(from - s))
                    .mix(lit * (glow * 1.05), thick * 0.92);
                from = s;
            }
        }
        out = out.mix(air, gone(from));
        // The glowing line down the middle, and the lamp's own halo.
        let flat = a.max(1e-6).sqrt();
        let off = (ray.o.x * ray.d.y - ray.o.y * ray.d.x).abs() / flat;
        let at = -half / a.max(1e-6);
        if at > 0.0 && at < to && ray.o.z + ray.d.z * at < LENGTH {
            let wide = 26.0 + at * near;
            let line = exp(-(off / wide) * (off / wide)) * 2.6 + 0.16 / (1.0 + off * off * 0.0002);
            out += c.light * (line * glow * exp(-at * dense * 2.0));
        }
        out.into()
    }
}
