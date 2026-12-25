//! Poster: circles, stripes and grids, printed on paper in a few inks.

use super::maths::{V3, atan2, fbm2, hash, noise2, sin, sin_cos, smooth, turn, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

pub(super) static SET: Set = Set {
    id: "poster",
    title: "Poster",
    about: "A composition of plain shapes, printed on paper in three inks and black",
    style_hint: "How it is composed",
    styles: &[
        Style {
            name: "bauhaus",
            about: "circles, arcs and bars, one large among many small",
        },
        Style {
            name: "tiles",
            about: "a grid of quarter circles, triangles and stripes",
        },
        Style {
            name: "memphis",
            about: "squiggles, dots and confetti",
        },
        Style {
            name: "hills",
            about: "a sun over hills, shaded in dots",
        },
    ],
    palettes: &[
        Palette {
            name: "riso",
            colours: [
                "#232a5c", "#d8cdb8", "#f6efe2", "#ff5a4f", "#2f6fd0", "#ffc83a",
            ],
        },
        Palette {
            name: "mustard",
            colours: [
                "#1f2a2c", "#d6c8a8", "#f4ead2", "#e2a32b", "#1f7a78", "#d2503a",
            ],
        },
        Palette {
            name: "fluoro",
            colours: [
                "#18181c", "#d8d8d8", "#fafaf6", "#ff3f7f", "#20c6b0", "#ffe13a",
            ],
        },
        Palette {
            name: "pastel",
            colours: [
                "#4a4468", "#e4d8dc", "#fdf6ee", "#f29ab0", "#8ac0dc", "#f6d48a",
            ],
        },
        Palette {
            name: "night",
            colours: [
                "#f2e6cf", "#1c2440", "#141a30", "#f0604a", "#3f8fd2", "#f2b84a",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "shapes",
            title: "Shapes",
            hint: "How many there are",
            min: 0.4,
            max: 2.0,
        },
        Slider {
            key: "register",
            title: "Misprint",
            hint: "How far the inks are out of place",
            min: 0.0,
            max: 3.0,
        },
        Slider {
            key: "dots",
            title: "Dots",
            hint: "The size of the dots that make the shades",
            min: 0.5,
            max: 2.0,
        },
        Slider {
            key: "margin",
            title: "Margin",
            hint: "How much paper is left around",
            min: 0.0,
            max: 3.0,
        },
    ],
    switch: None,
    build,
};

#[derive(Clone, Copy, Debug)]
enum Kind {
    Disc,
    /// Rings in one another.
    Rings,
    Half,
    Quarter,
    Bar,
    Triangle,
    Stripes,
    /// A field of dots.
    Field,
    Squiggle,
    Cross,
    Arc,
}

struct Mark {
    kind: Kind,
    at: (f32, f32),
    size: f32,
    turn: (f32, f32),
    /// Which ink: 0 to 2, or 3 for black.
    ink: usize,
    /// How dark it is printed at one end and at the other; below 1 in dots.
    tone: (f32, f32),
}

struct Print {
    marks: Vec<Mark>,
    style: usize,
    cols: Colours,
    wide: f32,
    /// Where each ink ended up.
    off: [(f32, f32); 4],
    dots: f32,
    margin: f32,
    sheet: i32,
    /// The screens' middles, and the sun's place.
    suns: Vec<(f32, f32, f32)>,
    /// How many hills lie behind one another.
    hills: usize,
}

fn quarter(b: &mut Brief) -> (f32, f32) {
    let k = b.rng.choice_index(4);
    sin_cos(FRAC_PI_2 * k as f32)
}

fn tone(b: &mut Brief) -> (f32, f32) {
    match b.rng.choice_index(5) {
        0 => (0.12, 0.85),
        1 => (0.45, 0.45),
        _ => (1.0, 1.0),
    }
}

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [shapes, register, dots, margin] = b.sliders;
    let wide = b.wide;
    let style = b.style;
    let mut marks = Vec::new();
    let screens: Vec<f32> = if wide > 2.5 {
        vec![-wide * 0.5, wide * 0.5]
    } else {
        vec![0.0]
    };
    let half = if wide > 2.5 { wide * 0.5 } else { wide };
    let mut suns = Vec::new();
    match style {
        1 => {
            let rows = (4.0 * shapes.sqrt()).round().max(2.0);
            let size = 1.0 / rows;
            let columns = (wide / size).ceil().max(1.0);
            for j in 0..rows as usize {
                for i in 0..columns as usize {
                    let at = (
                        (i as f32 * 2.0 + 1.0 - columns) * size,
                        (j as f32 * 2.0 + 1.0 - rows) * size,
                    );
                    let pick = b.rng.choice_index(9);
                    let kind = match pick {
                        0..=2 => Kind::Quarter,
                        3 => Kind::Half,
                        4 => Kind::Disc,
                        5 => Kind::Triangle,
                        6 => Kind::Stripes,
                        7 => Kind::Rings,
                        _ => Kind::Field,
                    };
                    let ink = [0, 1, 2, 0, 1, 3][b.rng.choice_index(6)];
                    let turn = quarter(b);
                    let tone = tone(b);
                    if b.rng.random() < 0.10 {
                        continue;
                    }
                    marks.push(Mark {
                        kind,
                        at,
                        size: size * 0.985,
                        turn,
                        ink,
                        tone,
                    });
                }
            }
        }
        3 => {
            for &x in &screens {
                let side = b.side();
                suns.push((
                    x + side * half * b.uniform(0.10, 0.42),
                    b.uniform(0.18, 0.42),
                    b.uniform(0.26, 0.44),
                ));
            }
        }
        _ => {
            for &x in &screens {
                scatter(b, &mut marks, x, half, shapes);
            }
        }
    }
    let slip = 0.007 * register;
    let mut off = [(0.0, 0.0); 4];
    for o in &mut off[..3] {
        *o = (b.uniform(-1.0, 1.0) * slip, b.uniform(-1.0, 1.0) * slip);
    }
    Box::new(Print {
        marks,
        style,
        cols: b.cols,
        wide,
        off,
        dots,
        margin: 0.045 * margin,
        sheet: b.sheet(),
        suns,
        hills: (5.0 * shapes).round().clamp(2.0, 9.0) as usize,
    })
}

/// One screen's worth of shapes: one large, some between, many small, each
/// kept apart from those of its own size.
fn scatter(b: &mut Brief, marks: &mut Vec<Mark>, x: f32, half: f32, shapes: f32) {
    let memphis = b.style == 2;
    let first = marks.len();
    let sizes: [(f32, f32, f32); 3] = if memphis {
        [(4.0, 0.26, 0.48), (13.0, 0.11, 0.22), (34.0, 0.018, 0.055)]
    } else {
        [(2.0, 0.50, 0.78), (7.0, 0.18, 0.40), (12.0, 0.025, 0.10)]
    };
    for (n, (many, least, most)) in sizes.into_iter().enumerate() {
        let many = if n == 0 {
            many
        } else {
            (many * shapes).round()
        };
        for _ in 0..many as usize {
            let size = b.uniform(least, most) * half.min(1.0);
            let mut best = (-1.0f32, (0.0, 0.0));
            for _ in 0..8 {
                let at = if n == 0 {
                    (x + b.uniform(-0.55, 0.55) * half, b.uniform(-0.35, 0.35))
                } else {
                    (x + b.uniform(-0.94, 0.94) * half, b.uniform(-0.9, 0.9))
                };
                let apart = marks[first..]
                    .iter()
                    .map(|m| {
                        let (dx, dy) = (m.at.0 - at.0, m.at.1 - at.1);
                        (dx * dx + dy * dy).sqrt()
                            - m.size * if m.size > size * 2.5 { 0.3 } else { 1.0 }
                    })
                    .fold(9.0, f32::min);
                if apart > best.0 {
                    best = (apart, at);
                }
            }
            let kind = match (memphis, n) {
                (false, 0) => [Kind::Disc, Kind::Rings, Kind::Half][b.rng.choice_index(3)],
                (false, 1) => [
                    Kind::Half,
                    Kind::Quarter,
                    Kind::Bar,
                    Kind::Stripes,
                    Kind::Arc,
                    Kind::Triangle,
                ][b.rng.choice_index(6)],
                (false, _) => {
                    [Kind::Disc, Kind::Disc, Kind::Bar, Kind::Cross][b.rng.choice_index(4)]
                }
                (true, 0) => [Kind::Field, Kind::Disc, Kind::Stripes][b.rng.choice_index(3)],
                (true, 1) => [
                    Kind::Squiggle,
                    Kind::Triangle,
                    Kind::Arc,
                    Kind::Squiggle,
                    Kind::Half,
                    Kind::Rings,
                ][b.rng.choice_index(6)],
                (true, _) => {
                    [Kind::Bar, Kind::Disc, Kind::Triangle, Kind::Cross][b.rng.choice_index(4)]
                }
            };
            let turn = if memphis {
                sin_cos(b.uniform(0.0, TAU))
            } else {
                // All on the same few slants.
                sin_cos([0.0, FRAC_PI_2, PI * 0.25, PI, PI * 1.25][b.rng.choice_index(5)])
            };
            let ink = if n == 2 {
                [3, 0, 1, 3, 2][b.rng.choice_index(5)]
            } else {
                [0, 1, 2, 0, 1, 2, 3][b.rng.choice_index(7)]
            };
            let tone = if n == 2 { (1.0, 1.0) } else { tone(b) };
            marks.push(Mark {
                kind,
                at: best.1,
                size,
                turn,
                ink,
                tone,
            });
        }
    }
}

impl Mark {
    /// The distance to the shape's edge, below 0 inside, and how far
    /// through it the place is, for its shade.
    fn field(&self, p: (f32, f32)) -> (f32, f32) {
        let s = self.size;
        let (x, y) = turn((p.0 - self.at.0, p.1 - self.at.1), self.turn);
        let r = (x * x + y * y).sqrt();
        let through = (y / s * 0.5 + 0.5).clamp(0.0, 1.0);
        let frame = |hx: f32, hy: f32| (x.abs() - hx).max(y.abs() - hy);
        let d = match self.kind {
            Kind::Disc => r - s,
            Kind::Rings => {
                let w = s / 5.0;
                let ring = ((r / w * 0.5 + 0.25).fract() - 0.5).abs() * 2.0 * w - w * 0.5;
                ring.max(r - s)
            }
            Kind::Half => (r - s).max(-y),
            Kind::Quarter => {
                let (x, y) = (x + s, y + s);
                ((x * x + y * y).sqrt() - 2.0 * s).max(frame(s, s))
            }
            Kind::Bar => frame(s, s * 0.13),
            Kind::Triangle => ((x.abs() * 0.894 + y * 0.447) - s * 0.42).max(-y - s * 0.72),
            Kind::Stripes => {
                // As many as fit, with a gap at either end.
                let w = s / 4.0;
                let line = ((x / w * 0.5).fract().abs() - 0.5).abs() * 2.0 * w - w * 0.5;
                line.max(frame(s, s))
            }
            Kind::Field => {
                let w = s / 4.0;
                let (i, j) = ((x / w + 0.5).floor(), (y / w + 0.5).floor());
                let (u, v) = (x - i * w, y - j * w);
                ((u * u + v * v).sqrt() - w * 0.24).max(frame(s, s))
            }
            Kind::Squiggle => {
                let wave = sin(x / s * 8.0) * s * 0.20;
                ((y - wave).abs() * 0.62 - s * 0.075).max(x.abs() - s)
            }
            Kind::Cross => frame(s, s * 0.22).min(frame(s * 0.22, s)),
            Kind::Arc => {
                let a = atan2(y, x).abs();
                let ring = (r - s * 0.82).abs() - s * 0.16;
                if a < 2.2 {
                    ring
                } else {
                    ring.max((a - 2.2) * r)
                }
            }
        };
        (d, through)
    }
}

impl Print {
    /// How much ink lies here for a shade of `tone`: all of it, or dots of
    /// a size that covers that share.
    fn dotted(&self, p: (f32, f32), ink: usize, tone: f32, px: f32) -> f32 {
        if tone >= 0.97 {
            return 1.0;
        }
        let period = 0.0125 * self.dots;
        // Each ink's dots at its own slant, so they do not beat.
        let way = [
            (0.258_8, 0.965_9),
            (0.965_9, 0.258_8),
            (0.0, 1.0),
            (FRAC_1_SQRT_2, FRAC_1_SQRT_2),
        ][ink];
        let (u, v) = turn(p, way);
        let (u, v) = (u / period, v / period);
        let (u, v) = (u - u.floor() - 0.5, v - v.floor() - 0.5);
        let r = (u * u + v * v).sqrt() * period;
        let size = (tone.max(0.0) / PI).sqrt() * period;
        let dot = smooth(size + px * 0.6, size - px * 0.6, r);
        // Dots finer than the picture are an even shade.
        let seen = smooth(period * 0.5, period * 0.2, px);
        dot * seen + tone * (1.0 - seen)
    }

    /// The height of a hill's line, and its ink.
    fn hill(&self, k: usize, x: f32) -> f32 {
        let far = k as f32 / self.hills as f32;
        let fine = 0.55 + 0.9 * far;
        let s = self.sheet + 7 * k as i32;
        -0.92
            + 1.02 * far
            + (0.34 - 0.16 * far) * noise2(x * fine, 0.4, s)
            + 0.07 * noise2(x * fine * 3.1, 0.4, s + 1)
    }
}

impl Stage for Print {
    fn look(&self) -> Look {
        Look {
            exposure: 1.0,
            contrast: 1.0,
            colour: 1.0,
            bloom: 0.0,
            edges: 0.06,
            print: true,
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let c = &self.cols;
        // Paper: fibres and a little unevenness.
        let fibre = 1.0
            + 0.035 * fbm2(x * 3.0, y * 3.0, self.sheet + 90, 3)
            + 0.05 * noise2(x * 260.0, y * 110.0, self.sheet + 91) * smooth(0.008, 0.002, px);
        let mut paper = c.light * fibre;
        let inks = [c.main, c.accent, c.extra, c.deep];
        // On dark paper inks cover; on light paper they let it through.
        let covers = c.light.luma() < 0.2;
        let inside = (self.wide - x.abs()).min(1.0 - y.abs()) - self.margin;
        let lay = |ink: usize, much: f32, paper: &mut V3| {
            // Not quite even, like ink on rough paper.
            let much = much
                * (0.955 + 0.045 * fbm2(x * 40.0, y * 40.0, self.sheet + 40 + 10 * ink as i32, 3));
            let much = much.clamp(0.0, 1.0);
            *paper = if covers {
                paper.mix(inks[ink], much)
            } else {
                *paper * V3::all(1.0).mix(inks[ink], much)
            };
        };
        let edge = smooth(-px * 0.5, px * 0.5, inside);
        if self.style == 3 {
            // Sky, sun and hills, from far to near.
            let sky = 0.52 * smooth(-0.1, 1.1, y);
            lay(
                1,
                edge * self.dotted((x + self.off[1].0, y + self.off[1].1), 1, sky, px),
                &mut paper,
            );
            for &(sx, sy, r) in &self.suns {
                let (u, v) = (x - sx + self.off[2].0, y - sy + self.off[2].1);
                let d = (u * u + v * v).sqrt() - r;
                if d < px {
                    let shade = 0.55 + 0.45 * smooth(r, -r, v);
                    let base = if covers { c.light } else { c.light * fibre };
                    paper = paper.mix(base, smooth(px * 0.5, -px * 0.5, d));
                    lay(2, smooth(px * 0.5, -px * 0.5, d) * edge, &mut paper);
                    let low = self.dotted((x, y), 0, 1.0 - shade, px);
                    lay(0, smooth(px * 0.5, -px * 0.5, d) * edge * low, &mut paper);
                }
            }
            for k in (0..self.hills).rev() {
                let ink = [0, 1, 0, 3][k % 4];
                let (u, v) = (x + self.off[ink].0, y + self.off[ink].1);
                let top = self.hill(k, u);
                if v > top + px {
                    continue;
                }
                let on = smooth(px * 0.5, -px * 0.5, v - top) * edge;
                paper = paper.mix(c.light * fibre, on);
                // Dark along the ridge, thinning out below it.
                let shade = 0.94 - 0.78 * smooth(0.0, 0.46, top - v);
                lay(ink, on * self.dotted((u, v), ink, shade, px), &mut paper);
                let second = [2, 2, 1, 1][k % 4];
                let shade = 0.55 * smooth(0.05, 0.6, top - v);
                lay(
                    second,
                    on * self.dotted((x, y), second, shade, px),
                    &mut paper,
                );
            }
        } else {
            let mut much = [0.0f32; 4];
            for m in &self.marks {
                let o = self.off[m.ink];
                let p = (x + o.0, y + o.1);
                let reach = m.size * 1.5 + px;
                if (p.0 - m.at.0).abs() > reach || (p.1 - m.at.1).abs() > reach {
                    continue;
                }
                let (d, through) = m.field(p);
                if d > px {
                    continue;
                }
                let shade = m.tone.0 + (m.tone.1 - m.tone.0) * through;
                let on = smooth(px * 0.5, -px * 0.5, d) * self.dotted(p, m.ink, shade, px);
                much[m.ink] = much[m.ink].max(on);
            }
            for (ink, much) in much.into_iter().enumerate() {
                if much > 0.0 {
                    lay(ink, much * edge, &mut paper);
                }
            }
        }
        // A speck here and there where the ink did not take.
        let speck = hash((x * 900.0) as i32, (y * 900.0) as i32, self.sheet);
        let paper = if speck > 0.9992 && px < 0.004 {
            paper.mix(c.light, 0.5)
        } else {
            paper
        };
        v3(paper.x, paper.y, paper.z).into()
    }
}
