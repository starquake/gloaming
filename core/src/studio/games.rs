//! Invented games, as they look on an old screen.

use super::maths::{V3, cos, hash, mix, sin, smooth, v3};
use super::pixels::{Critter, Page, average, tube};

/// The number of kinds of [`Game`].
pub(crate) const GAMES: i32 = 6;

/// Dots across and down a screen that stands upright.
const W: i32 = 112;
const H: i32 = 144;

/// The names on the machines. None of a real game, as far as we know.
pub(crate) const NAMES: [&str; 10] = [
    "STAR MOTH",
    "VOID CRAB",
    "TURBO FOX",
    "GLOWWORM",
    "NIGHT KOI",
    "MOON MOLE",
    "HEX WASP",
    "SKY LARDER",
    "DUSK RACER",
    "TIN COMET",
];

/// One game, caught at some moment.
#[derive(Clone, Debug)]
pub(crate) struct Game {
    kind: i32,
    sheet: i32,
    colours: [V3; 4],
    words: Page,
}

impl Game {
    /// `colours` are the brightest four of the scene.
    pub(crate) fn new(kind: i32, sheet: i32, colours: [V3; 4]) -> Game {
        let mut words = Page::new(16, 14, 0);
        let score = (hash(sheet, 1, 1) * 9999.0) as i32 * 10;
        words.write(0, 0, &format!("{score:06}"), 4);
        words.write(8, 0, &format!("HI {:05}", 90_000 - score / 4), 2);
        if kind == 5 {
            let name = NAMES[(hash(sheet, 2, 1) * NAMES.len() as f32) as usize % NAMES.len()];
            words.write(8 - name.len() / 2, 4, name, 3);
            words.write(2, 11, "INSERT COIN", 4);
            words.write(3, 13, "1 OR 2 UP", 2);
        }
        Game {
            kind,
            sheet,
            colours,
            words,
        }
    }

    fn ink(&self, i: usize) -> V3 {
        self.colours[i % 4]
    }

    /// The light of one dot.
    fn dot(&self, x: i32, y: i32) -> V3 {
        if x < 0 || y < 0 || x >= W || y >= H {
            return V3::ZERO;
        }
        if y < 10 || self.kind == 5 {
            let c = self
                .words
                .light((x as f32 + 0.5, y as f32 + 0.5), 0.5, |n, ink| {
                    if ink {
                        self.ink(usize::from(n))
                    } else {
                        V3::ZERO
                    }
                });
            if c.max() > 0.0 || y < 10 {
                return c;
            }
        }
        match self.kind {
            0 => self.rows(x, y),
            1 => self.road(x, y),
            2 => self.rocks(x, y),
            3 => self.ladders(x, y),
            4 => self.maze(x, y),
            _ => self.title(x, y),
        }
    }

    fn star(&self, x: i32, y: i32, many: f32) -> V3 {
        let h = hash(x, y, self.sheet);
        if h < many {
            self.ink((h * 9e3) as usize) * (0.3 + 0.7 * hash(y, x, 3))
        } else {
            V3::ZERO
        }
    }

    /// Creatures coming down in rows, a ship below them.
    fn rows(&self, x: i32, y: i32) -> V3 {
        let march = (hash(self.sheet, 5, 0) * 14.0) as i32;
        let (u, v) = (x - 6 - march, y - 20);
        if (0..84).contains(&u) && (0..60).contains(&v) {
            let (i, j) = (u / 14, v / 12);
            let critter = Critter::new(self.sheet % 97 + j / 2 * 31);
            let gone = hash(i, j, self.sheet + 9) < 0.12;
            if !gone && critter.at(u % 14, v % 12) == 1 {
                return self.ink(j as usize / 2 + 1);
            }
        }
        // Shelters, worn away.
        let (a, b) = ((x - 10) % 28, y - 110);
        if x > 10 && (0..12).contains(&a) && (0..8).contains(&b) {
            let arch = b > 4 && (4..8).contains(&a);
            if !arch && hash(x, y, self.sheet + 4) > 0.18 {
                return self.ink(2);
            }
        }
        let ship = 20 + (hash(self.sheet, 6, 0) * 70.0) as i32;
        let (a, b) = ((x - ship).abs(), y - 128);
        if (b == 0 && a == 0) || (b == 1 && a < 2) || ((2..6).contains(&b) && a < 6) {
            return self.ink(0);
        }
        if x == ship && (70..124).contains(&y) && (y / 5) % 4 == 0 {
            return V3::all(1.0);
        }
        self.star(x, y, 0.004)
    }

    /// A road to the horizon.
    fn road(&self, x: i32, y: i32) -> V3 {
        const SKY: i32 = 62;
        if y < SKY {
            let (dx, dy) = ((x - 56) as f32, (y - 50) as f32);
            if dx * dx + dy * dy < 400.0 && (y < 44 || y % 4 != 0) {
                return self.ink(1).mix(self.ink(2), (y - 30) as f32 / 30.0);
            }
            let hill =
                6.0 + 5.0 * sin(x as f32 * 0.11 + self.sheet as f32) + 3.0 * sin(x as f32 * 0.31);
            if (SKY - y) as f32 <= hill {
                return self.ink(3) * 0.22;
            }
            return self.ink(3) * (0.03 + 0.10 * y as f32 / SKY as f32) + self.star(x, y, 0.004);
        }
        let near = (y - SKY + 2) as f32;
        let far = 190.0 / near;
        let bend = 26.0 * sin(self.sheet as f32) * (1.0 - near / 84.0) * (1.0 - near / 84.0);
        let u = (x as f32 - 56.0 - bend) / near;
        let stripe = ((far * 2.4 + 0.37) as i32) % 2 == 0;
        // A car, seen from behind.
        let (a, b) = ((x - 60).abs(), y - 114);
        if (0..18).contains(&b) && a < 13 {
            let roof = b < 6 && a < 8;
            let lamp = (9..12).contains(&b) && a > 8;
            let tyre = b > 13 && a > 7;
            if lamp {
                return self.ink(1) * 1.5;
            }
            if tyre {
                return V3::all(0.02);
            }
            if roof || (6..15).contains(&b) {
                return if roof && b > 1 && a < 6 {
                    self.ink(3) * 0.3
                } else {
                    self.ink(0)
                };
            }
        }
        if u.abs() < 0.75 {
            if u.abs() < 0.03 && stripe {
                return V3::all(0.8);
            }
            return self.ink(3) * if stripe { 0.10 } else { 0.07 };
        }
        if u.abs() < 0.86 {
            return if stripe { self.ink(1) } else { V3::all(0.7) };
        }
        self.ink(2) * if stripe { 0.20 } else { 0.12 }
    }

    /// Rocks and a ship, drawn in lines.
    fn rocks(&self, x: i32, y: i32) -> V3 {
        let (px, py) = (x as f32, y as f32);
        for k in 0..7 {
            let at = |n| hash(k, n, self.sheet);
            let (cx, cy) = (8.0 + 96.0 * at(1), 18.0 + 118.0 * at(2));
            let size = [16.0f32, 10.0, 6.0][k as usize % 3];
            let (dx, dy) = (px - cx, py - cy);
            let far = (dx * dx + dy * dy).sqrt();
            if far < size * 1.5 {
                let a = super::maths::atan2(dy, dx) * 9.0 / std::f32::consts::TAU + 9.0;
                let i = a.floor();
                let r = |i: f32| size * (0.72 + 0.45 * hash(i as i32 % 9, k, self.sheet + 5));
                if (far - mix(r(i), r(i + 1.0), a - i)).abs() < 0.75 {
                    return self.ink(k as usize % 2 + 2);
                }
            }
        }
        let (dx, dy) = (px - 56.0, py - 78.0);
        let edge = (dx.abs() * 2.4 + dy - 6.0).abs();
        if edge < 1.6 && (-7.0..6.5).contains(&dy) {
            return self.ink(0) * 1.3;
        }
        if x == 56 && (20..64).contains(&y) && y % 11 < 2 {
            return V3::all(1.0);
        }
        self.star(x, y, 0.002)
    }

    /// Floors joined by ladders.
    fn ladders(&self, x: i32, y: i32) -> V3 {
        let floor = (y - 14) / 22;
        let v = (y - 14) % 22;
        let tilt = ((x - 56) * if floor % 2 == 0 { 1 } else { -1 }) / 28;
        let line = v - 17 - tilt;
        if (0..4).contains(&line) && !(floor % 2 == 0 && x > 102 || floor % 2 == 1 && x < 10) {
            let hole = (1..3).contains(&line) && (x + line) % 6 < 3;
            return if hole { V3::ZERO } else { self.ink(1) };
        }
        let steps = 14 + (hash(floor, 1, self.sheet) * 80.0) as i32;
        let a = x - steps;
        if (0..7).contains(&a) && (a == 0 || a == 6 || y % 4 == 0) {
            return self.ink(2);
        }
        let who = 12 + (hash(floor, 2, self.sheet) * 80.0) as i32;
        let critter = Critter::new(self.sheet % 89 + floor * 7);
        if critter.at(x - who, v - 9 - tilt) == 1 {
            return self.ink(if floor == 4 { 0 } else { 3 });
        }
        let gem = 8 + (hash(floor, 3, self.sheet) * 90.0) as i32;
        if (x - gem).abs() + (v - 11 - tilt).abs() < 3 {
            return self.ink(0) * 1.3;
        }
        V3::ZERO
    }

    /// Passages with crumbs.
    fn maze(&self, x: i32, y: i32) -> V3 {
        let half = if x < 56 { x } else { 111 - x };
        let (i, j) = (half / 8, (y - 12) / 8);
        let (a, b) = (half % 8, (y - 12) % 8);
        let wall = |i: i32, j: i32| {
            i <= 0
                || j <= 0
                || j >= 15
                || (i % 2 == 0 && j % 2 == 0)
                || (i % 2 != j.rem_euclid(2) && hash(i, j, self.sheet) < 0.42)
        };
        if wall(i, j) {
            // Only its outline.
            let open = (a < 2 && i > 0 && !wall(i - 1, j))
                || (a > 5 && !wall((i + 1).min(6), j))
                || (b < 2 && j > 0 && !wall(i, j - 1))
                || (b > 5 && j < 15 && !wall(i, j + 1));
            return if open { self.ink(3) * 0.8 } else { V3::ZERO };
        }
        let critter = Critter::new(self.sheet % 83 + i + 9 * j);
        if hash(i, j, self.sheet + 3) < 0.07 && critter.at(a + 2, b) == 1 {
            return self.ink((i + j) as usize);
        }
        if (3..5).contains(&a) && (3..5).contains(&b) {
            return self.ink(0) * 0.9;
        }
        V3::ZERO
    }

    /// A large creature under its name.
    fn title(&self, x: i32, y: i32) -> V3 {
        let critter = Critter::new(self.sheet % 101);
        let (a, b) = ((x - 28).div_euclid(5), (y - 58).div_euclid(5));
        match critter.at(a, b) {
            1 => self.ink(1 + (b as usize) / 3),
            2 => V3::all(1.2),
            _ => self.star(x, y, 0.010),
        }
    }

    /// The light of the glass at (`u`, `v`), 0 to 1 across and down, where
    /// a pixel is `wide` of its width.
    pub(crate) fn light(&self, u: f32, v: f32, wide: f32) -> V3 {
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            return V3::ZERO;
        }
        let (x, y) = (u * W as f32, v * H as f32);
        let wide = wide * W as f32;
        let dots = average((x, y), wide.max(0.5), |i, j| self.dot(i, j));
        let glass = V3::all(0.012);
        let edge = smooth(0.0, 0.03, u.min(1.0 - u)) * smooth(0.0, 0.03, v.min(1.0 - v));
        (dots * tube((x, y), wide, 0.25) + glass) * edge
    }

    /// Its light as a whole, for what stands around it.
    pub(crate) fn mean(&self) -> V3 {
        let mut sum = V3::ZERO;
        for j in 0..18 {
            for i in 0..14 {
                sum += self.dot(i * 8 + 3, j * 8 + 3);
            }
        }
        sum * (1.0 / 252.0)
    }
}

/// A pattern of rays and stripes for the glass over a machine.
pub(crate) fn sign(u: f32, v: f32, sheet: i32, a: V3, b: V3) -> V3 {
    let k = match sheet.rem_euclid(3) {
        0 => cos(super::maths::atan2(v - 1.1, u - 0.5) * 26.0),
        1 => cos((u + v * 0.35) * 40.0),
        _ => cos((v * 3.0 - (u - 0.5).abs() * 4.0) * 7.0),
    };
    a.mix(b, smooth(-0.15, 0.15, k)) * v3(0.5, 0.5, 0.5)
}
