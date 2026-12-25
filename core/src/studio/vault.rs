//! Vault: an endless hall of machines, all at work.

use super::light::{Eye, Ray, Skin, ball, block, halo, normal, person};
use super::maths::{V3, exp, fbm, fbm2, hash, mix, noise, noise2, sin, sin_cos, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style, Switch};

pub(super) static SET: Set = Set {
    id: "vault",
    title: "Vault",
    about: "An endless hall of machines with thousands of small lights, over a wet floor",
    style_hint: "What is kept in the hall",
    styles: &[
        Style {
            name: "servers",
            about: "machine racks under strip lights",
        },
        Style {
            name: "archive",
            about: "drawers to the ceiling, by the light of hanging lamps",
        },
        Style {
            name: "reactor",
            about: "a glowing pool between the machines",
        },
        Style {
            name: "blackout",
            about: "the lights are out, the machines are not",
        },
    ],
    palettes: &[
        Palette {
            name: "ice",
            colours: [
                "#05090f", "#1c3a52", "#d8f0ff", "#28c8ff", "#7af0c8", "#ff8a3c",
            ],
        },
        Palette {
            name: "terminal",
            colours: [
                "#0a0704", "#3f2f1c", "#ffe0b0", "#ff9a28", "#ffc860", "#ff4a28",
            ],
        },
        Palette {
            name: "alert",
            colours: [
                "#0c0507", "#48202a", "#ffd8d0", "#ff2a34", "#ff7a4a", "#e8f0ff",
            ],
        },
        Palette {
            name: "phosphor",
            colours: [
                "#030a06", "#143c2a", "#d8ffe4", "#2cff7a", "#b0ff4a", "#48d8ff",
            ],
        },
        Palette {
            name: "blacklight",
            colours: [
                "#080512", "#2f2260", "#e4dcff", "#8a4cff", "#ff4ad0", "#38c8ff",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "lights",
            title: "Lights",
            hint: "How many of the small lights are on",
            min: 0.2,
            max: 2.0,
        },
        Slider {
            key: "haze",
            title: "Haze",
            hint: "How soon the hall is lost in the air",
            min: 0.0,
            max: 2.5,
        },
        Slider {
            key: "wet",
            title: "Wet Floor",
            hint: "How clearly it mirrors",
            min: 0.0,
            max: 1.6,
        },
        Slider {
            key: "height",
            title: "View Height",
            hint: "From near the floor to under the roof",
            min: 0.3,
            max: 3.0,
        },
    ],
    switch: Some(Switch {
        key: "person",
        off: "no-person",
        title: "Person",
        hint: "Someone standing down the hall",
    }),
    build,
};

/// Half the width of the middle aisle, the depth and length of a block of
/// racks, the gaps behind and beside it, and the heights of racks and roof.
const AISLE: f32 = 3.6;
const DEEP: f32 = 2.4;
const BEHIND: f32 = 2.6;
const LONG: f32 = 9.6;
const BESIDE: f32 = 2.4;
const TALL: f32 = 7.2;
const ROOF: f32 = 10.6;

struct Hall {
    eye: Eye,
    style: usize,
    cols: Colours,
    lights: f32,
    haze: f32,
    wet: f32,
    sheet: i32,
    visitor: Option<V3>,
    /// The hole in the roof of the blackout: its middle, and in y its half
    /// width.
    gap: V3,
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [lights, haze, wet, height] = b.sliders;
    let side = b.side();
    let tan = 0.40;
    // The hall runs away in the middle of one screen.
    let around = b.spot(side) * tan;
    let (s, c) = sin_cos(around);
    // Closer to the wall on the other side, for its rows to pass by.
    let x = side * b.uniform(0.2, 1.4);
    let o = v3(x, 1.75 * height + 0.15, 0.4 + b.uniform(0.0, 9.0));
    let eye = Eye::new(o, o + v3(-s, 0.075 - 0.03 * height, c), tan).panorama();
    let stand = |b: &mut Brief| v3(b.uniform(-1.6, 1.6), 0.0, o.z + b.uniform(13.0, 24.0));
    let early = (b.style != 2 && b.rng.random() < 0.75).then(|| stand(b));
    let gap = v3(
        b.uniform(-0.9, 0.9),
        b.uniform(0.9, 1.4),
        o.z + b.uniform(10.0, 17.0),
    );
    let sheet = b.sheet();
    let visitor = early.unwrap_or_else(|| stand(b));
    Box::new(Hall {
        eye,
        style: b.style,
        cols: b.cols,
        lights,
        haze,
        wet,
        sheet,
        visitor: b.switch.then_some(visitor),
        gap,
    })
}

enum Hit {
    Rack,
    Roof,
    Floor,
    Pipe,
    Visitor(V3),
    Lamp,
    Far,
}

/// Where in its repeated cell a coordinate is, around its middle.
fn cell(v: f32, period: f32) -> (f32, f32) {
    let i = (v / period).floor();
    (v - (i + 0.5) * period, i)
}

impl Hall {
    fn rack(p: V3) -> f32 {
        let ax = p.x.abs() - AISLE;
        let (z, _) = cell(p.z, LONG + BESIDE);
        let (x, i) = cell(ax + BEHIND * 0.5, DEEP + BEHIND);
        // Nothing in the middle aisle.
        let x = if i < 0.0 { ax - DEEP * 0.5 } else { x };
        block(
            v3(x, p.y - TALL * 0.5 + 0.1, z),
            v3(DEEP * 0.5, TALL * 0.5 + 0.1, LONG * 0.5),
            0.03,
        )
    }

    fn pipe(p: V3) -> f32 {
        let ax = p.x.abs();
        let one = |x: f32, y: f32, r: f32| {
            let (a, b) = (ax - x, p.y - y);
            (a * a + b * b).sqrt() - r
        };
        let (z, _) = cell(p.z, 6.0);
        // Pipes along the hall, and beams across it.
        let pipes = one(AISLE + 0.2, 9.0, 0.22).min(one(AISLE - 0.5, 9.5, 0.12));
        let beam = block(v3(0.0, p.y - 10.1, z), v3(1.0, 0.30, 0.12), 0.01);
        let tray = block(v3(ax - 2.2, p.y - 9.0, 0.0), v3(0.28, 0.05, 1.0), 0.01);
        pipes.min(beam).min(tray)
    }

    /// The middle of the hanging lamp nearest to `p`, for the archive.
    fn lamp(p: V3) -> V3 {
        let i = (p.z / 7.0).floor() + 0.5;
        v3(0.0, 6.4, i * 7.0)
    }

    fn hit(&self, ray: Ray, px: f32) -> (f32, Hit) {
        let near = self.eye.tan * px * 0.5;
        let mut end = (160.0, Hit::Far);
        if ray.d.y < 0.0 {
            end = (-ray.o.y / ray.d.y, Hit::Floor);
        } else if ray.d.y > 0.0 {
            end = ((ROOF - ray.o.y) / ray.d.y, Hit::Roof);
        }
        if end.0 > 160.0 {
            end = (160.0, Hit::Far);
        }
        let mut t = 0.02;
        for _ in 0..150 {
            let p = ray.at(t);
            let rack = Hall::rack(p);
            let pipe = Hall::pipe(p);
            let mut d = rack.min(pipe);
            if self.style == 1 {
                let q = p - Hall::lamp(p);
                let cord = (q.x * q.x + q.z * q.z).sqrt().max(-q.y) - 0.012;
                let shade = ball(v3(q.x, q.y * 1.7, q.z), 0.36) * 0.6;
                // Not past the middle between two lamps in one step.
                let lamp = shade.min(cord).min(3.6 - q.z.abs() + 0.05);
                if shade.min(cord) < near * t {
                    return (t, if shade < cord { Hit::Lamp } else { Hit::Pipe });
                }
                d = d.min(lamp);
            }
            if let Some(v) = self.visitor {
                let q = p - v;
                let far = (q - v3(0.0, 0.9, 0.0)).len() - 1.1;
                let body = if far > 0.5 { far } else { person(q) };
                if body < near * t {
                    return (t, Hit::Visitor(v));
                }
                d = d.min(body);
            }
            if d < near * t {
                return (t, if rack < pipe { Hit::Rack } else { Hit::Pipe });
            }
            t += d;
            if t > end.0 {
                return end;
            }
        }
        (t, Hit::Far)
    }

    /// The light from above on a place with this normal.
    fn lit_above(&self, p: V3, n: V3) -> V3 {
        let c = &self.cols;
        let mut sum = 0.0;
        if self.style == 1 {
            let l = Hall::lamp(p);
            for k in -1..=1i8 {
                let to = l + v3(0.0, -0.1, f32::from(k) * 7.0) - p;
                let d2 = to.dot(to);
                // The shade sends it down.
                let down = smooth(-0.15, 0.35, to.y / d2.sqrt());
                sum += 7.0 * n.dot(to).max(0.0) / (d2 * d2.sqrt() + 0.3) * down;
            }
        } else {
            for x in [-2.0f32, 2.0] {
                let (dx, dy) = (x - p.x, ROOF - 0.5 - p.y);
                let r2 = dx * dx + dy * dy + 0.2;
                sum += (n.x * dx + n.y * dy).max(0.0) / r2 * 0.75;
            }
            sum *= match self.style {
                0 => 1.0,
                2 => 0.22,
                _ => 0.0,
            };
        }
        if self.style == 3 {
            // Moonlight, where the roof has given way.
            let (x, z) = (p.x - self.gap.x, p.z - self.gap.z);
            let r = (x * x + z * z).sqrt();
            sum += n.y.max(0.0) * 1.6 * smooth(self.gap.y, self.gap.y * 0.8, r);
        }
        // Between the blocks it does not reach.
        let inside = smooth(AISLE + 3.0, AISLE, p.x.abs());
        c.light * (sum * (0.06 + 0.94 * inside))
    }

    /// The light of the pool.
    fn lit_below(&self, p: V3, n: V3) -> V3 {
        if self.style != 2 {
            return V3::ZERO;
        }
        let dx = p.x.abs().min(AISLE) - p.x.abs();
        let r2 = (p.y + 1.0) * (p.y + 1.0) + dx * dx;
        let facing = (0.35 - n.y * 0.55 - n.x * p.x.signum() * 0.4).max(0.05);
        let inside = smooth(AISLE + 4.0, AISLE, p.x.abs());
        let play = 0.8 + 0.3 * noise(v3(p.x * 0.9, p.y * 0.5, p.z * 0.9));
        self.cols.main * (facing * 1.4 / (1.0 + r2 * 0.35) * inside * play)
    }

    /// The front of a rack: its make, and the lights on it.
    fn front(&self, p: V3, n: V3, foot: f32) -> V3 {
        let c = &self.cols;
        // Along the front, and which rack of all.
        let along_z = n.x.abs() > 0.5;
        let (u, row) = if along_z {
            (p.z, (p.x * 0.4).round_ties_even() as i32)
        } else {
            (p.x, (p.z * 0.4).round_ties_even() as i32 + 500)
        };
        if n.y > 0.5 {
            let skin = c.mist.mix(V3::all(0.05), 0.6) * 0.3;
            return skin * self.lit_above(p, n);
        }
        let archive = self.style == 1;
        let (wide, high) = if archive { (0.6, 0.36) } else { (0.8, 0.30) };
        let (x, i) = cell(u, wide);
        let (y, j) = cell(p.y, high);
        let id = (i as i32 + self.sheet, j as i32, row);
        let kind = hash(id.0, id.1, id.2);
        let rack = hash(id.0, 77, id.2);
        // Joints between racks and between their parts.
        let gap_x = wide * 0.5 - x.abs();
        let gap_y = high * 0.5 - y.abs();
        let soft = foot.max(0.004);
        let joint = smooth(0.012 + soft, 0.012, gap_x)
            .max(0.8 * smooth(0.007 + soft, 0.007, gap_y))
            * smooth(0.25, 0.05, foot);
        let base = if archive {
            c.main.mix(V3::all(0.3), 0.35) * (0.10 + 0.10 * kind)
        } else {
            c.mist.mix(V3::all(0.10), 0.5) * (0.16 + 0.16 * kind * rack)
        };
        // Some parts are grilles.
        let grille = if !archive && kind > 0.45 {
            0.65 + 0.35 * sin(x * 260.0) * smooth(0.008, 0.002, foot)
        } else {
            1.0
        };
        let skin = Skin {
            tint: base * (grille * (1.0 - 0.85 * joint)),
            rough: 0.45,
            metal: 0.0,
        };
        let mut out = skin.tint * (self.lit_above(p, n) + self.lit_below(p, n));
        // Edges catch light.
        let lip = smooth(0.02, 0.01, gap_y) * smooth(0.0, 0.01, gap_y) * smooth(0.05, 0.01, foot);
        out += (self.lit_above(p, V3::UP) + self.lit_below(p, -V3::UP)) * (0.030 * lip);
        if archive {
            // A handle, a label, and here and there a drawer that is lit.
            let handle =
                smooth(0.012 + soft, 0.012, (y + 0.03).abs()) * smooth(0.09 + soft, 0.09, x.abs());
            let label =
                smooth(0.03 + soft, 0.03, (y - 0.07).abs()) * smooth(0.07 + soft, 0.07, x.abs());
            let lit = self.lit_above(p, n);
            out += c.accent * lit * (0.55 * handle) + c.light * lit * (0.30 * label);
            if hash(id.0, id.1, id.2 + 9) < 0.018 * self.lights {
                let slot = smooth(0.012, 0.0, gap_y.min(gap_x) - 0.004);
                out += c.extra.mix(c.main, 0.5) * (1.8 * slot + 0.5 * label);
            }
            return out;
        }
        // --- Lights ----------------------------------------------------
        // Each part has up to a dozen in one or two rows; from afar their
        // light is spread over the part.
        // Many racks are switched off.
        let live = if hash(id.0 / 3, 78, id.2) < 0.45 {
            0.03
        } else {
            0.30
        } * self.lights;
        let main = if rack < 0.70 {
            c.main
        } else if rack < 0.92 {
            c.accent
        } else {
            c.extra
        };
        let near = smooth(0.11, 0.035, foot);
        let mut glow = V3::ZERO;
        if kind < live.min(0.95) {
            let columns = 12.0;
            let (lx, li) = cell(x + wide * 0.5, wide / columns);
            let rows = if kind < live * 0.4 { 2.0 } else { 1.0 };
            let (ly, lj) = cell(y + high * 0.5, high / 3.0);
            let on = hash(id.0 * 13 + li as i32, id.1 * 7 + lj as i32, id.2 + 3);
            let here = lj < rows && li > 0.0 && li < columns - 1.0 && on < 0.55;
            let tint = if on < 0.04 {
                c.extra
            } else {
                main.mix(c.accent, on * 0.6)
            };
            if here {
                let r = (lx * lx + ly * ly).sqrt();
                // From afar a dot is as wide as a pixel, and dimmer.
                let size = (foot * 0.62).max(0.0070);
                let less = (0.0070 / size) * (0.0070 / size);
                let dot = smooth(size * 1.35, size * 0.65, r) * 17.0 * less.max(0.035)
                    + 0.5 * exp(-r * r * 1500.0) * smooth(0.02, 0.008, foot);
                glow += tint * (dot * near * (0.4 + on * 1.6));
            }
            glow += main * ((1.0 - near) * 0.085 * rows);
        } else if kind > 1.0 - 0.055 * self.lights.min(1.6) {
            // A screen, with lines of something on it.
            let frame =
                smooth(0.0, 0.01 + soft, gap_x - 0.10) * smooth(0.0, 0.01 + soft, gap_y - 0.04);
            let line = (y * 90.0).floor();
            let long = hash(line as i32, id.0, id.1) * wide * 0.6;
            let text = if x + wide * 0.4 < long { 1.0 } else { 0.25 };
            let text = mix(0.6, text, near);
            glow += main.mix(c.light, 0.25) * (frame * text * mix(0.35, 1.3, near));
        }
        // A bar of light down the edge of some racks.
        if rack > 0.86 {
            let bar = smooth(0.010 + soft, 0.006, (gap_x - 0.03).abs()) * smooth(0.2, 0.6, p.y);
            glow += main * (bar * 3.0);
        }
        out + glow
    }

    fn floor(&self, ray: Ray, p: V3, t: f32, px: f32) -> V3 {
        let c = &self.cols;
        let foot = t * self.eye.tan * px;
        if self.style == 2 && p.x.abs() < AISLE - 0.7 {
            return self.pool(ray, p, foot, px);
        }
        let tile = 1.2;
        let (x, i) = cell(p.x, tile);
        let (z, j) = cell(p.z, tile);
        let gap = (tile * 0.5 - x.abs()).min(tile * 0.5 - z.abs());
        let joint = smooth(0.006 + foot, 0.004, gap) * smooth(0.3, 0.05, foot);
        let worn = fbm2(p.x * 0.6, p.z * 0.6, self.sheet + 3, 4);
        let puddle = smooth(-0.15, 0.25, worn + 0.25 * (self.wet - 1.0));
        let tone = 0.7 + 0.3 * hash(i as i32, j as i32, self.sheet);
        let skin = c.mist.mix(V3::all(0.12), 0.6) * (0.20 * tone * (1.0 - 0.6 * joint));
        let mut out = skin * (self.lit_above(p, V3::UP) + self.lit_below(p, V3::UP));
        // The racks' lights on the floor before them.
        let edge = (AISLE - p.x.abs()).max(0.0);
        if self.style != 1 {
            out += c.main * (0.020 * self.lights * exp(-edge * 1.1));
        }
        let rough = 0.018 * (1.0 - puddle) + 0.003;
        let n = v3(
            rough * noise2(p.x * 9.0, p.z * 9.0, self.sheet + 7),
            1.0,
            rough * noise2(p.x * 9.0, p.z * 9.0, self.sheet + 8),
        )
        .unit();
        let mut d = ray.d.mirror(n);
        d.y = d.y.max(0.001);
        let f = 1.0 - (-ray.d.y).clamp(0.0, 1.0);
        let share = (0.05 + 0.75 * f * f * f) * (0.28 + 0.72 * puddle) * self.wet.min(1.3);
        if share > 0.004 {
            let up = Ray {
                o: p + v3(0.0, 0.002, 0.0),
                d: d.unit(),
            };
            out += self.seen(up, px * 2.5, false) * (share * (1.0 - 0.7 * joint));
        }
        out
    }

    fn pool(&self, ray: Ray, p: V3, foot: f32, px: f32) -> V3 {
        let c = &self.cols;
        let mut slope = (0.0, 0.0);
        for (k, fine) in [1.1f32, 3.2].into_iter().enumerate() {
            let k = self.sheet + 60 + 2 * k as i32;
            let seen = 0.02 * smooth(0.6, 0.1, foot * fine);
            slope.0 += seen * noise2(p.x * fine, p.z * fine, k);
            slope.1 += seen * noise2(p.x * fine, p.z * fine, k + 1);
        }
        let n = v3(slope.0, 1.0, slope.1).unit();
        // Bent down into the water.
        let into = (ray.d * 0.75 - n * 0.42).unit();
        let deep = 3.4 / (-into.y).max(0.05);
        let q = p + into * deep;
        let edge = smooth(0.0, 0.7, AISLE - 0.7 - q.x.abs());
        let (x, i) = cell(q.x, 0.62);
        let (z, j) = cell(q.z, 0.62);
        let foot = foot * 2.0 + 0.01;
        let rod = smooth(0.24 + foot, 0.20, x.abs().max(z.abs()));
        let hot = 0.35 + 1.1 * hash(i as i32, j as i32, self.sheet + 5);
        let far = smooth(0.5, 0.1, foot);
        let grid = mix(0.45, rod, far) * edge;
        let glow = c.main * (grid * hot * 0.55)
            + c.main.mix(c.light, 0.5) * (rod * far * edge * hot * 0.55);
        let veil = 1.0 - exp(-deep * 0.16);
        let below = glow.mix(c.main * 0.16, veil);
        let mut d = ray.d.mirror(n);
        d.y = d.y.max(0.001);
        let f = 1.0 - (-ray.d.dot(n)).clamp(0.0, 1.0);
        let share = 0.03 + 0.97 * f * f * f * f * f;
        let up = self.seen(
            Ray {
                o: p + v3(0.0, 0.002, 0.0),
                d: d.unit(),
            },
            px * 2.0,
            false,
        );
        below.mix(up, share.min(0.85))
    }

    fn seen(&self, ray: Ray, px: f32, first: bool) -> V3 {
        let c = &self.cols;
        let (t, hit) = self.hit(ray, px);
        let p = ray.at(t);
        let foot = t * self.eye.tan * px;
        let mut out = match hit {
            Hit::Rack => {
                let n = normal(p, 0.004, Hall::rack);
                self.front(p, n, foot)
            }
            Hit::Pipe => {
                let n = normal(p, 0.004, Hall::pipe);
                let skin = c.mist.mix(V3::all(0.2), 0.5) * 0.25;
                skin * (self.lit_above(p, n) * 0.6 + self.lit_below(p, n))
                    + c.mist * (0.02 * (1.0 - n.y))
            }
            Hit::Roof => {
                let strips = matches!(self.style, 0 | 2);
                let (z, i) = cell(p.z, 6.0);
                let on = hash(i as i32, i32::from(p.x > 0.0), self.sheet + 2) < 0.93;
                let lamp = smooth(0.11 + foot, 0.09, (p.x.abs() - 2.0).abs())
                    * smooth(2.3 + foot, 2.2, z.abs());
                let ribs = 0.5 + 0.5 * smooth(0.0, 0.1, cell(p.x, 0.6).0.abs() - 0.03);
                let roof = c.mist * (0.035 * ribs) + self.lit_below(p, -V3::UP) * 0.05;
                let power = if self.style == 2 { 3.0 } else { 14.0 };
                if strips && on {
                    roof + c.light * (lamp * power)
                } else {
                    roof
                }
            }
            Hit::Lamp => {
                let q = p - Hall::lamp(p);
                if q.y < -0.10 {
                    c.light.mix(c.accent, 0.3) * 16.0
                } else {
                    c.accent * (0.05 + 0.2 * q.y.max(0.0))
                }
            }
            Hit::Visitor(v) => {
                let n = normal(p, 0.01, |q| person(q - v));
                (self.lit_above(p, n) + self.lit_below(p, n)) * 0.03
            }
            Hit::Floor if first => self.floor(ray, p, t, px),
            Hit::Floor | Hit::Far => c.mist * 0.02,
        };
        // --- The air ---------------------------------------------------
        let dense = 0.014 * self.haze;
        let veil = 1.0 - exp(-t * dense);
        let depth = match self.style {
            0 => c.mist.mix(c.light, 0.35) * 0.55,
            1 => c.mist.mix(c.main, 0.4) * 0.40,
            2 => c.mist.mix(c.main, 0.45) * 0.20,
            _ => c.mist.mix(c.main, 0.4) * 0.14,
        };
        out = out.mix(depth, veil);
        // Around the strips the air is brighter: each is a line along z.
        let flat = (ray.d.x * ray.d.x + ray.d.y * ray.d.y).max(1e-6);
        let line = |x: f32, y: f32, size: f32| {
            let k = 1.0 / flat.sqrt();
            let r = Ray {
                o: v3(ray.o.x, ray.o.y, 0.0),
                d: v3(ray.d.x * k, ray.d.y * k, 0.0),
            };
            halo(r, t.min(60.0) / k, v3(x, y, 0.0), size) * k
        };
        let shine = match self.style {
            0 => (line(-2.0, ROOF, 0.35) + line(2.0, ROOF, 0.35)) * 0.60,
            2 => (line(-2.0, ROOF, 0.35) + line(2.0, ROOF, 0.35)) * 0.10,
            _ => 0.0,
        };
        out += c.light * (shine * dense);
        if self.style == 2 {
            out += c.main * (line(0.0, -0.6, 1.2) * dense * 0.9);
        }
        if self.style == 3 {
            let (ox, oz) = (ray.o.x - self.gap.x, ray.o.z - self.gap.z);
            let a = (ray.d.x * ray.d.x + ray.d.z * ray.d.z).max(1e-6);
            let m = -(ox * ray.d.x + oz * ray.d.z) / a;
            let (x, z) = (ox + ray.d.x * m, oz + ray.d.z * m);
            let q = (x * x + z * z) / (self.gap.y * self.gap.y);
            if m > 0.0 && q < 1.0 {
                let dust = 0.75 + 0.5 * fbm(v3(x * 1.3, (ray.o.y + ray.d.y * m) * 0.35, z), 3);
                let k = (1.0 - q).sqrt() * self.gap.y * smooth(m - self.gap.y, m + self.gap.y, t);
                out += c.light * (k * dust * dense * 5.0);
            }
        }
        if self.style == 1 {
            let first = (ray.o.z / 7.0).floor() + 0.5;
            for k in 0..12u8 {
                let at = v3(0.0, 6.2, (first + ray.d.z.signum() * f32::from(k)) * 7.0);
                out += c.light.mix(c.accent, 0.4) * (halo(ray, t, at, 0.4) * dense * 2.2);
            }
        }
        out
    }
}

impl Stage for Hall {
    fn look(&self) -> Look {
        Look {
            exposure: match self.style {
                1 => 1.5,
                3 => 1.35,
                _ => 1.15,
            },
            contrast: 1.28,
            colour: 1.02,
            bloom: 0.20,
            edges: 0.4,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        self.seen(self.eye.ray(x, y), px, true).into()
    }
}
