//! Circuit: a printed board from very close by.

use super::light::{Eye, Ray, Skin};
use super::marks::{Stroke, Strokes};
use super::maths::{V3, exp, fbm2, hash, noise2, pow, smooth, v3};
use super::{Brief, Colours, Look, Palette, Set, Shot, Slider, Stage, Style};

pub(super) static SET: Set = Set {
    id: "circuit",
    title: "Circuit",
    about: "A printed circuit board from very close by, its lamps alight",
    style_hint: "What the board is made of",
    styles: &[
        Style {
            name: "classic",
            about: "coloured lacquer over copper, tinned pads",
        },
        Style {
            name: "gold",
            about: "a black board with gilded tracks",
        },
        Style {
            name: "white",
            about: "white lacquer in a bright room",
        },
        Style {
            name: "powered",
            about: "in the dark, signals running along the tracks",
        },
    ],
    palettes: &[
        Palette {
            name: "boardgreen",
            colours: [
                "#03150c", "#8fc4b0", "#fff4dc", "#0f6a3a", "#e8b860", "#37ff8a",
            ],
        },
        Palette {
            name: "blackgold",
            colours: [
                "#050506", "#8a8f9c", "#fff0d8", "#17181d", "#f0b850", "#ff5a2a",
            ],
        },
        Palette {
            name: "labblue",
            colours: [
                "#03102a", "#9ac0f0", "#f4f8ff", "#0f4aa0", "#e8c890", "#3ad0ff",
            ],
        },
        Palette {
            name: "barecopper",
            colours: [
                "#1a0a06", "#d0a890", "#fff0e0", "#7a2f1a", "#ff9a60", "#ffd23a",
            ],
        },
        Palette {
            name: "violetboard",
            colours: [
                "#0f0420", "#b09ae0", "#fff0ff", "#4a1a8a", "#f0c070", "#ff4ac8",
            ],
        },
    ],
    sliders: [
        Slider {
            key: "tracks",
            title: "Tracks",
            hint: "How many run over the board",
            min: 0.3,
            max: 1.8,
        },
        Slider {
            key: "parts",
            title: "Parts",
            hint: "How many are soldered on",
            min: 0.2,
            max: 1.8,
        },
        Slider {
            key: "blur",
            title: "Blur",
            hint: "How shallow the focus is",
            min: 0.0,
            max: 2.0,
        },
        Slider {
            key: "lights",
            title: "Lights",
            hint: "How many lamps there are, and how bright",
            min: 0.0,
            max: 2.0,
        },
    ],
    switch: None,
    build,
};

/// The spacing everything keeps to.
const PITCH: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Chip,
    Resistor,
    Can,
    Lamp,
}

/// A part on the board: a box, or for a can a cylinder.
struct Part {
    kind: Kind,
    at: (f32, f32),
    /// Half its size across, up and away.
    half: V3,
    own: i32,
    /// The legs along a side, for a chip.
    legs: i32,
    glow: f32,
}

struct Board {
    eye: Eye,
    cols: Colours,
    style: usize,
    sheet: i32,
    tracks: Strokes,
    parts: Vec<Part>,
    focus: f32,
    blur: f32,
    key: V3,
}

/// The board as squares that are taken or free.
struct Plan {
    across: i32,
    away: i32,
    taken: Vec<bool>,
}

impl Plan {
    fn index(&self, x: i32, z: i32) -> Option<usize> {
        (x >= 0 && z >= 0 && x < self.across && z < self.away)
            .then(|| (z * self.across + x) as usize)
    }

    fn free(&self, x: i32, z: i32) -> bool {
        self.index(x, z).is_some_and(|i| !self.taken[i])
    }

    fn take(&mut self, x: i32, z: i32) {
        if let Some(i) = self.index(x, z) {
            self.taken[i] = true;
        }
    }

    fn place(&self, x: i32, z: i32) -> (f32, f32) {
        ((x - self.across / 2) as f32 * PITCH, z as f32 * PITCH - 0.6)
    }

    /// Whether a rectangle around a square is free.
    fn room(&self, (x, z): (i32, i32), (w, d): (i32, i32)) -> bool {
        (z - d..=z + d).all(|j| (x - w..=x + w).all(|i| self.free(i, j)))
    }

    fn fill(&mut self, (x, z): (i32, i32), (w, d): (i32, i32)) {
        for j in z - d..=z + d {
            for i in x - w..=x + w {
                self.take(i, j);
            }
        }
    }
}

/// The eight ways a track can go.
const WAYS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

fn build(b: &mut Brief) -> Box<dyn Stage> {
    let [tracks, parts, blur, lights] = b.sliders;
    let tan = 0.36;
    let wide = b.wide;
    let away = 4.6;
    let mut plan = Plan {
        across: ((wide * tan * (away + 1.6) * 1.15 + 0.6) * 2.0 / PITCH) as i32,
        away: ((away + 0.6) / PITCH) as i32,
        taken: Vec::new(),
    };
    plan.taken = vec![false; (plan.across * plan.away) as usize];
    let mut on = Vec::new();
    // From where tracks start: the legs of the chips.
    let mut starts: Vec<(i32, i32, usize)> = Vec::new();
    let screens: &[f32] = if wide > 2.5 { &[-1.0, 1.0] } else { &[1.0] };
    let area = plan.across as f32 * plan.away as f32 * PITCH * PITCH;
    let chips = (area * 0.42 * parts).round() as usize + screens.len();
    for i in 0..chips {
        let main = i < screens.len();
        let half = if main {
            (((7 + b.rng.choice_index(3)) as f32 * wide.clamp(0.45, 1.0)) as i32).max(3)
        } else {
            2 + b.rng.choice_index(5) as i32
        };
        let deep = if main || b.rng.random() < 0.5 {
            half
        } else {
            (half / 2).max(2)
        };
        for _ in 0..20 {
            let at = if main {
                // In focus, in the middle of a screen.
                let x = b.spot(screens[i]) * tan * 2.1 + b.uniform(-0.10, 0.10);
                (
                    plan.across / 2 + (x / PITCH) as i32,
                    ((1.62 + b.uniform(-0.1, 0.12)) / PITCH) as i32,
                )
            } else {
                (
                    b.rng.randrange(i64::from(plan.across)) as i32,
                    b.rng.randrange(i64::from(plan.away)) as i32,
                )
            };
            if !plan.room(at, (half + 3, deep + 3)) {
                continue;
            }
            plan.fill(at, (half + 1, deep + 1));
            for k in -half + 1..half {
                starts.push((at.0 + k, at.1 - deep - 2, 6));
                starts.push((at.0 + k, at.1 + deep + 2, 2));
            }
            for k in -deep + 1..deep {
                starts.push((at.0 - half - 2, at.1 + k, 4));
                starts.push((at.0 + half + 2, at.1 + k, 0));
            }
            on.push(Part {
                kind: Kind::Chip,
                at: plan.place(at.0, at.1),
                half: v3(
                    half as f32 * PITCH,
                    if main { 0.050 } else { 0.036 },
                    deep as f32 * PITCH,
                ),
                own: b.sheet(),
                legs: 1,
                glow: 0.0,
            });
            break;
        }
    }
    for _ in 0..(area * 5.2 * parts) as usize {
        let at = (
            b.rng.randrange(i64::from(plan.across)) as i32,
            b.rng.randrange(i64::from(plan.away)) as i32,
        );
        let pick = b.rng.random() as f32;
        let lit = 0.13 * lights;
        let (kind, room, half) = if pick < lit {
            (Kind::Lamp, (1, 1), v3(0.030, 0.020, 0.022))
        } else if pick < lit + 0.055 {
            let r = b.uniform(0.075, 0.13);
            (Kind::Can, (3, 3), v3(r, b.uniform(0.14, 0.26), r))
        } else if b.rng.random() < 0.5 {
            (Kind::Resistor, (1, 2), v3(0.026, 0.017, 0.052))
        } else {
            (Kind::Resistor, (2, 1), v3(0.052, 0.017, 0.026))
        };
        if !plan.room(at, (room.0 + 1, room.1 + 1)) {
            continue;
        }
        let place = plan.place(at.0, at.1);
        // Nothing tall right in front of the lens.
        if kind == Kind::Can && place.1 < 1.0 {
            continue;
        }
        plan.fill(at, room);
        for way in [0usize, 2, 4, 6] {
            if b.rng.random() < 0.5 {
                let (dx, dz) = WAYS[way];
                starts.push((at.0 + dx * (room.0 + 1), at.1 + dz * (room.1 + 1), way));
            }
        }
        on.push(Part {
            kind,
            at: place,
            half,
            own: b.sheet(),
            legs: 0,
            glow: if kind == Kind::Lamp {
                lights.max(0.2) * b.uniform(0.6, 1.3)
            } else {
                0.0
            },
        });
    }
    let mut all = Vec::new();
    for (x, z, way) in starts {
        track(b, &mut plan, &mut all, (x, z), way, tracks);
    }
    // Then tracks of their own over what is left, some side by side.
    for _ in 0..(area * 11.0 * tracks) as usize {
        let at = (
            b.rng.randrange(i64::from(plan.across)) as i32,
            b.rng.randrange(i64::from(plan.away)) as i32,
        );
        let way = b.rng.choice_index(8);
        let (dx, dz) = WAYS[(way + 2) % 8];
        for k in 0..=b.rng.choice_index(5) as i32 {
            track(
                b,
                &mut plan,
                &mut all,
                (at.0 + dx * k, at.1 + dz * k),
                way,
                1.0,
            );
        }
    }
    let turned = b.side() * b.uniform(0.10, 0.42);
    let eye_x = turned * 0.8;
    Box::new(Board {
        eye: Eye::new(v3(eye_x, 0.92, -0.45), v3(0.0, 0.0, 1.02), tan),
        cols: b.cols,
        style: b.style,
        sheet: b.sheet(),
        tracks: Strokes::new(all, 0.045, 0.08),
        parts: on,
        focus: 1.72,
        blur: 0.030 * blur,
        key: v3(-turned.signum() * 0.62, 0.62, 0.48).unit(),
    })
}

/// A track from a place on, turning now and then, until it meets something
/// or ends in a hole through the board.
fn track(
    b: &mut Brief,
    plan: &mut Plan,
    all: &mut Vec<Stroke>,
    from: (i32, i32),
    way: usize,
    share: f32,
) {
    if !plan.free(from.0, from.1) || b.rng.random() > f64::from(share) {
        return;
    }
    let mut at = from;
    let mut way = way;
    let mut start = at;
    let own = b.uniform(0.0, 1.0);
    let thick = PITCH * if b.rng.random() < 0.12 { 0.30 } else { 0.17 };
    let long = 6 + b.rng.choice_index(60);
    let mut lines = Vec::new();
    plan.take(at.0, at.1);
    for i in 0..long {
        let turn = i > 2 && b.rng.random() < 0.10;
        let mut next = None;
        for k in if turn { [1usize, 7, 0] } else { [0, 1, 7] } {
            let w = (way + k) % 8;
            let (dx, dz) = WAYS[w];
            let to = (at.0 + dx, at.1 + dz);
            // Not through the gap between two others on a slant.
            let gap =
                dx == 0 || dz == 0 || plan.free(at.0 + dx, at.1) || plan.free(at.0, at.1 + dz);
            if plan.free(to.0, to.1) && gap {
                next = Some((w, to));
                break;
            }
        }
        let Some((w, to)) = next else { break };
        if w != way {
            lines.push((start, at));
            start = at;
            way = w;
        }
        at = to;
        plan.take(at.0, at.1);
    }
    lines.push((start, at));
    for (p, q) in lines {
        all.push(Stroke {
            a: plan.place(p.0, p.1),
            b: plan.place(q.0, q.1),
            ra: thick,
            rb: thick,
            tag: own,
        });
    }
    if at != from {
        let end = plan.place(at.0, at.1);
        all.push(Stroke {
            a: end,
            b: end,
            ra: PITCH * 0.36,
            rb: PITCH * 0.36,
            tag: 2.0,
        });
    }
}

impl Board {
    /// The room, as metal and lacquer mirror it: a long lamp and a window.
    fn room(&self, d: V3) -> V3 {
        let c = &self.cols;
        let dim = [1.0, 1.0, 1.35, 0.16][self.style];
        let up = d.y.max(0.0);
        let strip =
            smooth(0.16, 0.05, (d.x * 0.6 + d.z * 0.8 - 0.62).abs()) * smooth(0.15, 0.4, up);
        let key = pow(d.dot(self.key).max(0.0), 18.0);
        (c.mist * (0.10 + 0.34 * up) + c.light * (0.95 * strip + 2.4 * key)) * dim
    }

    /// The light of the lamps around `p`.
    fn lamps(&self, p: V3, n: V3) -> V3 {
        let mut sum = V3::ZERO;
        for part in &self.parts {
            if part.glow <= 0.0 {
                continue;
            }
            let q = v3(part.at.0, part.half.y * 2.2, part.at.1) - p;
            let far = q.dot(q);
            if far < 0.6 {
                let l = n.dot(q.unit()).max(0.0) * 0.8 + 0.2;
                sum += self.lamp(part)
                    * (part.glow * l * 0.0062 / (0.0016 + far) * smooth(0.6, 0.2, far));
            }
        }
        sum
    }

    fn lamp(&self, part: &Part) -> V3 {
        let c = &self.cols;
        match part.own % 5 {
            0 => c.accent,
            1 => c.light,
            _ => c.extra,
        }
    }

    /// How much of the key light reaches `p` past the parts.
    fn open(&self, p: V3) -> f32 {
        let ray = Ray { o: p, d: self.key };
        let mut open = 1.0f32;
        for part in &self.parts {
            let (dx, dz) = (part.at.0 - p.x, part.at.1 - p.z);
            if dx * dx + dz * dz > 0.9 {
                continue;
            }
            if hit(ray, part).is_some() {
                return 0.0;
            }
            // Next to a part it is a little darker anyway.
            let edge = ((dx.abs() - part.half.x).max(dz.abs() - part.half.z)).max(0.0);
            open = open.min(0.55 + 0.45 * smooth(0.0, 0.09, edge));
        }
        open
    }

    /// The board itself at `p`.
    fn board(&self, p: V3, d: V3, wide: f32) -> V3 {
        let c = &self.cols;
        let (mut line, mut ring, mut hole, mut run) = (0.0f32, 0.0f32, 0.0f32, None);
        let mut near = 9.0f32;
        for s in self.tracks.near(p.x, p.z) {
            let (far, along) = s.to(p.x, p.z);
            near = near.min(far);
            let on = smooth(wide * 0.7, -wide * 0.7, far);
            if s.tag > 1.5 {
                ring = ring.max(on);
                hole = hole.max(smooth(wide * 0.7, -wide * 0.7, far + s.ra * 0.55));
            } else if on > line {
                line = on;
                run = Some((s, along));
            }
        }
        // Lacquer follows the copper beneath: a small step at each edge.
        let step = smooth(0.006, 0.0, near.abs() - 0.001) * smooth(0.01, 0.002, wide);
        let orange = noise2(p.x * 90.0, p.z * 90.0, self.sheet) * 0.010
            + fbm2(p.x * 3.0, p.z * 3.0, self.sheet + 1, 3) * 0.02;
        let n = v3(orange + step * 0.22, 1.0, orange * 0.7 + step * 0.16).unit();
        let open = self.open(p + V3::UP * 0.001);
        let gold = Skin {
            tint: c.accent,
            rough: 0.24,
            metal: 1.0,
        };
        let mirror = self.room(d.mirror(n));
        let cosine = -d.dot(n);
        let key = [1.55, 1.5, 1.9, 0.10][self.style];
        let mut lacquer = if self.style == 2 {
            c.light.mix(c.mist, 0.18) * 0.82
        } else {
            c.main
        };
        let weave = 0.96
            + 0.05
                * noise2(p.x * 260.0, p.z * 30.0, self.sheet + 2)
                * noise2(p.x * 30.0, p.z * 260.0, self.sheet + 3);
        // Large planes of copper under it, a little lighter.
        let plane = smooth(
            0.0,
            0.02,
            noise2(
                (p.x * 1.4).floor() * 0.7,
                (p.z * 1.4).floor() * 0.7,
                self.sheet + 4,
            ),
        );
        lacquer *= weave * (0.72 + 0.30 * plane * smooth(0.010, 0.014, near));
        let bare = self.style == 1;
        let shown = if bare {
            c.accent * 0.9
        } else if self.style == 2 {
            lacquer.mix(c.accent, 0.42)
        } else {
            lacquer * 1.55 + c.accent * 0.05
        };
        let base = lacquer.mix(shown, line);
        let light = c.light * (key * n.dot(self.key).max(0.0) * (0.12 + 0.88 * open) * 0.32)
            + c.mist * [0.13, 0.13, 0.30, 0.018][self.style];
        let glow = self.lamps(p, n);
        let mut out = base * (light + glow);
        let coat = Skin {
            tint: lacquer,
            rough: 0.30,
            metal: 0.0,
        };
        out += mirror * coat.mirror(cosine) * (0.85 * (0.3 + 0.7 * open));
        // Pads and holes: metal, bare.
        let metal = if bare { line.max(ring) } else { ring };
        let shine = mirror * gold.mirror(cosine) * 1.25 + c.accent * (light + glow) * 0.55;
        out = out.mix(shine, metal);
        out = out.mix(c.deep * 0.10, hole);
        // Print on the board: small marks and numbers.
        let (i, j) = ((p.x / 0.40).floor(), (p.z / 0.31).floor());
        if hash(i as i32, j as i32, self.sheet + 5) < 0.34 {
            let (u, v) = (p.x - i * 0.40 - 0.12, p.z - j * 0.31 - 0.12);
            let ink = letters(
                u / 0.016,
                v / 0.026,
                (i * 31.0 + j) as i32 + self.sheet,
                5,
                wide / 0.016,
            );
            let ink = ink * (1.0 - line.max(ring)) * smooth(0.004, 0.010, near);
            let tint = if self.style == 2 {
                c.deep * 0.4
            } else {
                c.light * 0.8
            };
            out = out.mix(tint * (light + glow) * 1.1, ink * 0.85);
        }
        // Signals on their way.
        if let (3, Some((s, along))) = (self.style, run) {
            let (u, v) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
            let at = s.tag * 7.0 + along * (u * u + v * v).sqrt() * 1.6;
            let wave = at - at.floor();
            let on = f32::from(u8::from(hash((s.tag * 1e5) as i32, 1, 1) < 0.55));
            let bright = 0.07 + 2.6 * pow(wave, 9.0) * smooth(1.0, 0.985, wave);
            let tint = if s.tag < 0.72 { c.extra } else { c.accent };
            out += tint * (bright * on * line);
        }
        out
    }

    fn part(&self, part: &Part, p: V3, n: V3, d: V3, wide: f32) -> V3 {
        let c = &self.cols;
        let (u, w) = (p.x - part.at.0, p.z - part.at.1);
        let top = n.y > 0.5;
        let key = [1.55, 1.5, 1.9, 0.10][self.style];
        let open = self.open(p + n * 0.002);
        let around = c.mist * ([0.13, 0.13, 0.30, 0.018][self.style] * (0.55 + 0.45 * n.y));
        let light = c.light * (key * n.dot(self.key).max(0.0) * open * 0.42)
            + around
            + self.lamps(p + n * 0.004, n) * 0.8;
        let cosine = -d.dot(n);
        match part.kind {
            Kind::Chip => {
                let grit = 1.0
                    + 0.20
                        * noise2(p.x * 420.0, (p.z + p.y) * 420.0, part.own)
                        * smooth(0.004, 0.001, wide);
                let mut tint = c.deep.mix(V3::all(0.035), 0.75) * grit;
                let bump = v3(0.02 * noise2(p.x * 300.0, p.z * 300.0, part.own), 0.0, 0.0);
                let skin = Skin {
                    tint,
                    rough: 0.42,
                    metal: 0.0,
                };
                let mut shine = self.room(d.mirror((n + bump).unit())) * skin.mirror(cosine) * 0.55;
                if top {
                    // The maker's lines, and a dimple for the first leg.
                    let (x, z) = (part.half.x, part.half.z);
                    let size = 0.028 * (x / 0.35).clamp(0.45, 1.1);
                    let (a, b) = ((u + x * 0.62) / size, (w + z * 0.28) / (size * 1.75));
                    let mut ink = 0.0f32;
                    for (row, many) in [(0, 9), (1, 12), (2, 7)] {
                        ink = ink.max(letters(
                            a,
                            b - f32::from(row as u8) * 1.35,
                            part.own + row,
                            many,
                            wide / size,
                        ));
                    }
                    let inside = u.abs() < x * 0.85 && w.abs() < z * 0.85;
                    if inside {
                        tint = tint.mix(c.light.mix(c.mist, 0.4) * 0.42, ink * 0.75);
                    }
                    let dot =
                        ((u + x * 0.82) * (u + x * 0.82) + (w - z * 0.80) * (w - z * 0.80)).sqrt();
                    let dent = smooth(0.020 + wide, 0.020 - wide, dot);
                    tint *= 1.0 - 0.5 * dent;
                    shine *= 1.0 - 0.6 * dent;
                    // Rounded off at the edges, where it catches the light.
                    let edge = (x - u.abs()).min(z - w.abs());
                    shine += self.room(d.mirror(v3(0.0, 0.8, -0.6)))
                        * (0.06 * smooth(0.008 + wide, 0.0, edge));
                }
                tint * light + shine
            }
            Kind::Resistor => {
                let along = if part.half.x > part.half.z {
                    u.abs() / part.half.x
                } else {
                    w.abs() / part.half.z
                };
                if along > 0.68 {
                    let tin = Skin {
                        tint: c.light.mix(c.mist, 0.4) * 0.8,
                        rough: 0.3,
                        metal: 1.0,
                    };
                    return self.room(d.mirror(n)) * tin.mirror(cosine) + tin.tint * light * 0.45;
                }
                let tint = if part.own % 3 == 0 {
                    c.accent.mix(c.deep, 0.35) * 0.45
                } else {
                    c.deep.mix(V3::all(0.02), 0.5)
                };
                let mut out = tint * light;
                if top && part.own % 3 != 0 {
                    let (a, b) = if part.half.x > part.half.z {
                        (u, w)
                    } else {
                        (w, -u)
                    };
                    out = out.mix(
                        c.light * light * 0.8,
                        letters(
                            (a + 0.024) / 0.013,
                            (b + 0.011) / 0.022,
                            part.own,
                            3,
                            wide / 0.013,
                        ) * 0.9,
                    );
                }
                out + self.room(d.mirror(n))
                    * Skin {
                        tint,
                        rough: 0.25,
                        metal: 0.0,
                    }
                    .mirror(cosine)
                    * 0.7
            }
            Kind::Can => {
                let far = (u * u + w * w).sqrt() / part.half.x;
                let tin = Skin {
                    tint: c.light.mix(c.mist, 0.35) * 0.85,
                    rough: 0.28,
                    metal: 1.0,
                };
                let brushed = if top {
                    // Scored across, so that it can burst there.
                    let line = smooth(0.05, 0.02, (u.abs().min(w.abs())) / part.half.x)
                        * smooth(0.8, 0.7, far);
                    1.0 - 0.55 * line
                } else {
                    1.0
                };
                let mut out = (self.room(d.mirror(n)) * tin.mirror(cosine)
                    + tin.tint * light * 0.35)
                    * brushed;
                if top {
                    let mark = smooth(-0.02, 0.02, u / part.half.x - 0.52);
                    out = out.mix(c.deep * light, mark * 0.9 * smooth(0.94, 0.90, far));
                } else if p.y < part.half.y * 0.34 {
                    out = c.deep.mix(V3::all(0.02), 0.6) * light * 1.2;
                }
                out
            }
            Kind::Lamp => {
                let tint = self.lamp(part);
                let lens = u.abs() / part.half.x < 0.62;
                if lens {
                    let heart = exp(-(u * u + w * w) * 2600.0);
                    tint * (part.glow * (1.1 + 7.0 * heart)) + c.light * (part.glow * 2.2 * heart)
                } else {
                    c.light * light * 0.8 + tint * (0.35 * part.glow)
                }
            }
        }
    }

    /// The legs of a chip: bent tin, stepping down to the board.
    fn legs(&self, part: &Part, ray: Ray, wide: f32) -> Option<(f32, V3)> {
        // Flat plates close above the board, one for every pitch.
        let high = 0.014;
        let t = (high - ray.o.y) / ray.d.y;
        let p = ray.at(t);
        let (u, w) = (p.x - part.at.0, p.z - part.at.1);
        let (x, z) = (part.half.x, part.half.z);
        let (out, along, end) = if u.abs() - x > w.abs() - z {
            (u.abs() - x, w, z)
        } else {
            (w.abs() - z, u, x)
        };
        if !(0.0..0.062).contains(&out) || along.abs() > end - PITCH * 0.6 {
            return None;
        }
        let k = along / PITCH;
        let off = (k - k.round()).abs() * PITCH;
        let on = smooth(0.0115 + wide * 0.5, 0.0115 - wide * 0.5, off);
        if on < 0.5 {
            return None;
        }
        let c = &self.cols;
        // Bent: up at the body, flat on its pad.
        let slope = smooth(0.030, 0.012, out);
        let n = if u.abs() - x > w.abs() - z {
            v3(u.signum() * slope, 1.0, (k - k.round()) * 1.2)
        } else {
            v3((k - k.round()) * 1.2, 1.0, w.signum() * slope)
        }
        .unit();
        let tin = Skin {
            tint: c.light.mix(c.mist, 0.4) * 0.85,
            rough: 0.25,
            metal: 1.0,
        };
        let key = [1.55, 1.5, 1.9, 0.10][self.style];
        let light = c.light * (key * n.dot(self.key).max(0.0) * 0.3) + self.lamps(p, n);
        let col = self.room(ray.d.mirror(n)) * tin.mirror(-ray.d.dot(n)) + tin.tint * light * 0.5;
        Some((t, col))
    }
}

/// Rows of small signs, like letters without being any: the ink at (`u`,
/// `v`), counted in letters; `many` stand in the row.
fn letters(u: f32, v: f32, own: i32, many: i32, wide: f32) -> f32 {
    let i = u.floor();
    if !(0.0..1.0).contains(&v) || i < 0.0 || i >= many as f32 || wide > 0.8 {
        return 0.0;
    }
    let n = i as i32;
    if hash(n, own, 60) < 0.14 {
        return 0.0;
    }
    let (a, b) = (((u - i) * 1.35 - 0.02).min(1.2), v);
    if a > 1.0 {
        return 0.0;
    }
    // Strokes picked from a seven-part figure.
    let mut ink = 0.0f32;
    for (k, (p, q)) in [
        ((0.1f32, 0.1f32), (0.9f32, 0.1f32)),
        ((0.1, 0.5), (0.9, 0.5)),
        ((0.1, 0.9), (0.9, 0.9)),
        ((0.1, 0.1), (0.1, 0.5)),
        ((0.1, 0.5), (0.1, 0.9)),
        ((0.9, 0.1), (0.9, 0.5)),
        ((0.9, 0.5), (0.9, 0.9)),
    ]
    .into_iter()
    .enumerate()
    {
        if hash(n, own, 61 + k as i32) < 0.34 {
            continue;
        }
        let s = Stroke {
            a: p,
            b: q,
            ra: 0.075,
            rb: 0.075,
            tag: 0.0,
        };
        ink = ink.max(smooth(0.04 + wide, -0.02, s.to(a, b).0));
    }
    ink * smooth(0.8, 0.3, wide)
}

/// Where a ray meets a part from outside, and the way that side faces.
fn hit(ray: Ray, part: &Part) -> Option<(f32, V3)> {
    let o = ray.o - v3(part.at.0, part.half.y, part.at.1);
    let d = ray.d;
    if part.kind == Kind::Can {
        let r = part.half.x;
        let (a, b, c) = (
            d.x * d.x + d.z * d.z,
            o.x * d.x + o.z * d.z,
            o.x * o.x + o.z * o.z - r * r,
        );
        let t = (part.half.y - o.y) / d.y;
        let q = o + d * t;
        if d.y < 0.0 && t > 1e-4 && q.x * q.x + q.z * q.z < r * r {
            return Some((t, V3::UP));
        }
        let h = b * b - a * c;
        if h <= 0.0 {
            return None;
        }
        let t = (-b - h.sqrt()) / a;
        let q = o + d * t;
        return (t > 1e-4 && q.y.abs() < part.half.y).then(|| (t, v3(q.x / r, 0.0, q.z / r)));
    }
    let (mut from, mut to) = (-9e9f32, 9e9f32);
    let mut n = V3::ZERO;
    for (o, d, h, way) in [
        (o.x, d.x, part.half.x, v3(1.0, 0.0, 0.0)),
        (o.y, d.y, part.half.y, V3::UP),
        (o.z, d.z, part.half.z, v3(0.0, 0.0, 1.0)),
    ] {
        let k = 1.0 / if d.abs() < 1e-7 { 1e-7 } else { d };
        let (a, b) = ((-h - o) * k, (h - o) * k);
        let (near, far) = (a.min(b), a.max(b));
        if near > from {
            from = near;
            n = way * -d.signum();
        }
        to = to.min(far);
    }
    (from < to && from > 1e-4).then_some((from, n))
}

impl Stage for Board {
    fn look(&self) -> Look {
        Look {
            exposure: [2.0, 2.0, 1.15, 2.1][self.style],
            contrast: 1.32,
            colour: 1.22,
            bloom: if self.style == 3 { 0.24 } else { 0.16 },
            edges: 0.42,
            ..Look::default()
        }
    }

    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot {
        let ray = self.eye.ray(x, y);
        let mut best = (-ray.o.y / ray.d.y.min(-1e-4), V3::UP, None);
        let floor = ray.at(best.0);
        let mut leg: Option<(f32, V3)> = None;
        for part in &self.parts {
            // Only those the ray can pass over on its way down.
            let reach = part.half.x.max(part.half.z) + 0.10 + part.half.y * 1.5;
            let (dx, dz) = (part.at.0 - floor.x, part.at.1 - floor.z);
            if dx.abs() > reach + 0.4 || dz.abs() > reach + 0.6 {
                continue;
            }
            if let Some((t, n)) = hit(ray, part)
                && t < best.0
            {
                best = (t, n, Some(part));
            }
            if part.legs > 0
                && let Some(l) = self.legs(part, ray, px * self.eye.tan * best.0)
                && leg.is_none_or(|was| l.0 < was.0)
            {
                leg = Some(l);
            }
        }
        let (mut t, n, part) = best;
        let p = ray.at(t);
        let wide = px * self.eye.tan * t;
        let mut out = match (leg, part) {
            (Some((at, col)), _) if at < t => {
                t = at;
                col
            }
            (_, Some(part)) => self.part(part, p, n, ray.d, wide),
            _ => self.board(p, ray.d, wide),
        };
        let c = &self.cols;
        let haze = 1.0 - exp(-(t - 1.5).max(0.0) * 0.10);
        out = out.mix(c.mist * [0.10, 0.08, 0.45, 0.02][self.style], haze);
        Shot {
            light: out,
            blur: (self.blur * (1.0 - self.focus / t).abs()).min(0.045),
        }
    }
}
