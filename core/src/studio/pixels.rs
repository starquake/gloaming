//! Pixels: letters made of dots, screens full of them, and the glass tube
//! they glow on.

use super::maths::{V3, cos, hash, smooth, v3};

/// The dots of the letters from space to tilde, five to a row, seven rows.
const LETTERS: [[u8; 7]; 95] = [
    [0, 0, 0, 0, 0, 0, 0],
    [4, 4, 4, 4, 4, 0, 4],
    [10, 10, 10, 0, 0, 0, 0],
    [10, 10, 31, 10, 31, 10, 10],
    [4, 15, 20, 14, 5, 30, 4],
    [24, 25, 2, 4, 8, 19, 3],
    [12, 18, 20, 8, 21, 18, 13],
    [12, 4, 8, 0, 0, 0, 0],
    [2, 4, 8, 8, 8, 4, 2],
    [8, 4, 2, 2, 2, 4, 8],
    [0, 4, 21, 14, 21, 4, 0],
    [0, 4, 4, 31, 4, 4, 0],
    [0, 0, 0, 0, 12, 4, 8],
    [0, 0, 0, 31, 0, 0, 0],
    [0, 0, 0, 0, 0, 12, 12],
    [0, 1, 2, 4, 8, 16, 0],
    [14, 17, 19, 21, 25, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [31, 2, 4, 2, 1, 17, 14],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 2, 12],
    [0, 12, 12, 0, 12, 12, 0],
    [0, 12, 12, 0, 12, 4, 8],
    [2, 4, 8, 16, 8, 4, 2],
    [0, 0, 31, 0, 31, 0, 0],
    [8, 4, 2, 1, 2, 4, 8],
    [14, 17, 1, 2, 4, 0, 4],
    [14, 17, 1, 13, 21, 21, 14],
    [14, 17, 17, 17, 31, 17, 17],
    [30, 17, 17, 30, 17, 17, 30],
    [14, 17, 16, 16, 16, 17, 14],
    [28, 18, 17, 17, 17, 18, 28],
    [31, 16, 16, 30, 16, 16, 31],
    [31, 16, 16, 30, 16, 16, 16],
    [14, 17, 16, 23, 17, 17, 15],
    [17, 17, 17, 31, 17, 17, 17],
    [14, 4, 4, 4, 4, 4, 14],
    [7, 2, 2, 2, 2, 18, 12],
    [17, 18, 20, 24, 20, 18, 17],
    [16, 16, 16, 16, 16, 16, 31],
    [17, 27, 21, 21, 17, 17, 17],
    [17, 17, 25, 21, 19, 17, 17],
    [14, 17, 17, 17, 17, 17, 14],
    [30, 17, 17, 30, 16, 16, 16],
    [14, 17, 17, 17, 21, 18, 13],
    [30, 17, 17, 30, 20, 18, 17],
    [15, 16, 16, 14, 1, 1, 30],
    [31, 4, 4, 4, 4, 4, 4],
    [17, 17, 17, 17, 17, 17, 14],
    [17, 17, 17, 17, 17, 10, 4],
    [17, 17, 17, 21, 21, 21, 10],
    [17, 17, 10, 4, 10, 17, 17],
    [17, 17, 17, 10, 4, 4, 4],
    [31, 1, 2, 4, 8, 16, 31],
    [14, 8, 8, 8, 8, 8, 14],
    [0, 16, 8, 4, 2, 1, 0],
    [14, 2, 2, 2, 2, 2, 14],
    [4, 10, 17, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 31],
    [8, 4, 2, 0, 0, 0, 0],
    [0, 0, 14, 1, 15, 17, 15],
    [16, 16, 22, 25, 17, 17, 30],
    [0, 0, 14, 16, 16, 17, 14],
    [1, 1, 13, 19, 17, 17, 15],
    [0, 0, 14, 17, 31, 16, 14],
    [6, 9, 8, 28, 8, 8, 8],
    [0, 15, 17, 17, 15, 1, 14],
    [16, 16, 22, 25, 17, 17, 17],
    [4, 0, 12, 4, 4, 4, 14],
    [2, 0, 6, 2, 2, 18, 12],
    [16, 16, 18, 20, 24, 20, 18],
    [12, 4, 4, 4, 4, 4, 14],
    [0, 0, 26, 21, 21, 17, 17],
    [0, 0, 22, 25, 17, 17, 17],
    [0, 0, 14, 17, 17, 17, 14],
    [0, 0, 30, 17, 30, 16, 16],
    [0, 0, 13, 19, 15, 1, 1],
    [0, 0, 22, 25, 16, 16, 16],
    [0, 0, 14, 16, 14, 1, 30],
    [8, 8, 28, 8, 8, 9, 6],
    [0, 0, 17, 17, 17, 19, 13],
    [0, 0, 17, 17, 17, 10, 4],
    [0, 0, 17, 17, 21, 21, 10],
    [0, 0, 17, 10, 4, 10, 17],
    [0, 0, 17, 17, 15, 1, 14],
    [0, 0, 31, 2, 4, 8, 31],
    [2, 4, 4, 8, 4, 4, 2],
    [4, 4, 4, 4, 4, 4, 4],
    [8, 4, 4, 2, 4, 4, 8],
    [0, 0, 8, 21, 2, 0, 0],
];

/// Dots across and down one place of a page.
pub(crate) const ACROSS: usize = 7;
pub(crate) const DOWN: usize = 10;

/// Whether the dot at (`x`, `y`) of the letter `c` is lit, `y` from the
/// top. Knows ASCII, the lines boxes are drawn with, and shades.
fn dot(c: char, x: usize, y: usize) -> bool {
    // Up, down, left and right arms: 1 a single line, 2 a double one.
    let arms = match c {
        ' '..='~' => {
            let row = LETTERS[c as usize - 32];
            return (1..6).contains(&x) && (1..8).contains(&y) && (row[y - 1] >> (5 - x)) & 1 == 1;
        }
        '█' => return true,
        '▄' => return y >= DOWN / 2,
        '▀' => return y < DOWN / 2,
        '■' => return (1..6).contains(&x) && (2..8).contains(&y),
        '░' => return (x + 2 * y).is_multiple_of(4),
        '▒' => return (x + y).is_multiple_of(2),
        '▓' => return !(x + 2 * y).is_multiple_of(4),
        '─' => [0, 0, 1, 1],
        '│' => [1, 1, 0, 0],
        '┌' => [0, 1, 0, 1],
        '┐' => [0, 1, 1, 0],
        '└' => [1, 0, 0, 1],
        '┘' => [1, 0, 1, 0],
        '├' => [1, 1, 0, 1],
        '┤' => [1, 1, 1, 0],
        '═' => [0, 0, 2, 2],
        '║' => [2, 2, 0, 0],
        '╔' => [0, 2, 0, 2],
        '╗' => [0, 2, 2, 0],
        '╚' => [2, 0, 0, 2],
        '╝' => [2, 0, 2, 0],
        _ => return false,
    };
    let double = arms.contains(&2);
    let (off_x, off_y) = (x.abs_diff(3), y.abs_diff(4));
    let gap = usize::from(double);
    let upright = off_x == gap && ((y <= 4 + gap && arms[0] > 0) || (y + gap >= 4 && arms[1] > 0));
    let level = off_y == gap && ((x <= 3 + gap && arms[2] > 0) || (x + gap >= 3 && arms[3] > 0));
    upright || level
}

/// One place of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub c: char,
    /// The number of its ink and of what is behind it, in the page's
    /// colours.
    pub ink: u8,
    pub back: u8,
}

/// A page of letters.
#[derive(Clone, Debug)]
pub(crate) struct Page {
    pub cols: usize,
    pub rows: usize,
    at: Vec<Place>,
}

impl Page {
    pub(crate) fn new(cols: usize, rows: usize, back: u8) -> Page {
        let blank = Place {
            c: ' ',
            ink: 0,
            back,
        };
        Page {
            cols,
            rows,
            at: vec![blank; cols * rows],
        }
    }

    pub(crate) fn put(&mut self, x: usize, y: usize, c: char, ink: u8, back: u8) {
        if x < self.cols && y < self.rows {
            self.at[y * self.cols + x] = Place { c, ink, back };
        }
    }

    /// Writes `text` from (`x`, `y`) on, over what is behind it there.
    pub(crate) fn write(&mut self, x: usize, y: usize, text: &str, ink: u8) {
        for (i, c) in text.chars().enumerate() {
            if x + i < self.cols && y < self.rows {
                let place = &mut self.at[y * self.cols + x + i];
                (place.c, place.ink) = (c, ink);
            }
        }
    }

    /// Another ground behind `w` places.
    pub(crate) fn mark(&mut self, x: usize, y: usize, w: usize, ink: u8, back: u8) {
        for i in x..(x + w).min(self.cols) {
            if y < self.rows {
                let place = &mut self.at[y * self.cols + i];
                (place.ink, place.back) = (ink, back);
            }
        }
    }

    /// A box with a ground of its own.
    pub(crate) fn frame(
        &mut self,
        (x, y): (usize, usize),
        (w, h): (usize, usize),
        double: bool,
        ink: u8,
        back: u8,
    ) {
        let [a, b, c, d, level, upright] = if double {
            ['╔', '╗', '╚', '╝', '═', '║']
        } else {
            ['┌', '┐', '└', '┘', '─', '│']
        };
        for j in 0..h {
            for i in 0..w {
                let (left, right) = (i == 0, i + 1 == w);
                let line = match (j == 0, j + 1 == h) {
                    (true, _) if left => a,
                    (true, _) if right => b,
                    (_, true) if left => c,
                    (_, true) if right => d,
                    (true, _) | (_, true) => level,
                    _ if left || right => upright,
                    _ => ' ',
                };
                self.put(x + i, y + j, line, ink, back);
            }
        }
    }

    /// Its size in dots.
    pub(crate) fn dots(&self) -> (f32, f32) {
        ((self.cols * ACROSS) as f32, (self.rows * DOWN) as f32)
    }

    /// The colour's number at a dot, and whether it is ink.
    fn at(&self, x: i32, y: i32) -> Option<(u8, bool)> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        let (i, j) = (x / ACROSS, y / DOWN);
        if i >= self.cols || j >= self.rows {
            return None;
        }
        let place = self.at[j * self.cols + i];
        let lit = place.c != ' ' && dot(place.c, x % ACROSS, y % DOWN);
        Some(if lit {
            (place.ink, true)
        } else {
            (place.back, false)
        })
    }

    /// The light around (`x`, `y`), in dots from the top left corner, over
    /// a square `wide` dots across. `colour` gives that of a number, and
    /// whether it is ink.
    pub(crate) fn light(
        &self,
        (x, y): (f32, f32),
        wide: f32,
        colour: impl Fn(u8, bool) -> V3,
    ) -> V3 {
        average((x, y), wide, |i, j| {
            self.at(i, j)
                .map_or(V3::ZERO, |(number, ink)| colour(number, ink))
        })
    }
}

/// How much of a pixel `wide` dots across is ink of the letter `c`.
pub(crate) fn letter(c: char, at: (f32, f32), wide: f32) -> f32 {
    average(at, wide, |i, j| {
        let on = i >= 0 && j >= 0 && i < ACROSS as i32 && j < DOWN as i32;
        V3::all(f32::from(u8::from(on && dot(c, i as usize, j as usize))))
    })
    .x
}

/// The mean of `of` over the squares within `wide` around a place.
pub(crate) fn average((x, y): (f32, f32), wide: f32, of: impl Fn(i32, i32) -> V3) -> V3 {
    let half = wide.clamp(0.02, 7.0) * 0.5;
    let (x0, x1, y0, y1) = (x - half, x + half, y - half, y + half);
    let mut sum = V3::ZERO;
    for j in y0.floor() as i32..=y1.floor() as i32 {
        let down = y1.min(j as f32 + 1.0) - y0.max(j as f32);
        for i in x0.floor() as i32..=x1.floor() as i32 {
            let across = x1.min(i as f32 + 1.0) - x0.max(i as f32);
            sum += of(i, j) * (across.max(0.0) * down.max(0.0));
        }
    }
    sum * (1.0 / (4.0 * half * half))
}

/// What the lines of a tube leave of the light at (`x`, `y`) in dots: dark
/// between the lines, and with `mask` the three colours side by side.
/// Fades to an even light where a pixel is `wide` dots across.
pub(crate) fn tube((x, y): (f32, f32), wide: f32, mask: f32) -> V3 {
    use std::f32::consts::TAU;
    let line = 0.74 + 0.42 * smooth(0.9, 0.3, wide) * cos((y - 0.5) * TAU);
    let k = mask * smooth(0.4, 0.12, wide);
    let of = |shift: f32| 1.0 + k * cos((x * 3.0 + shift) * TAU);
    v3(of(0.0), of(1.0 / 3.0), of(2.0 / 3.0)) * line
}

/// A small creature of `w` by `h` dots, the same on both sides, another
/// for every `kind`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Critter {
    kind: i32,
    pub w: i32,
    pub h: i32,
}

impl Critter {
    pub(crate) fn new(kind: i32) -> Critter {
        Critter { kind, w: 11, h: 8 }
    }

    /// What is at a dot, `y` from the top: 0 nothing, 1 body, 2 eye.
    pub(crate) fn at(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return 0;
        }
        let i = (x - self.w / 2).abs();
        if y == 3 && i == 2 {
            return 2;
        }
        // Full in the middle, by chance towards the edges.
        let (u, v) = (i as f32 / 5.5, (y as f32 - 3.2) / 4.6);
        let full = 1.25 - 1.15 * (u * u + v * v);
        let feet = y >= 6 && (i + self.kind + y) % 3 == 0;
        let horns = y <= 1 && i == 2 + self.kind.rem_euclid(3);
        let body = (2..6).contains(&y) && full > 0.45 + 0.5 * hash(i, y, self.kind);
        u8::from(body || feet || horns || (y == 2 && i < 3) || (y == 4 && i < 5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_what_is_written() {
        let mut page = Page::new(20, 4, 1);
        page.frame((0, 0), (20, 4), true, 7, 1);
        page.write(2, 1, "Hello", 3);
        let line = |y: usize| -> String { page.at[y * 20..][..20].iter().map(|p| p.c).collect() };
        assert_eq!(line(0), "╔══════════════════╗");
        assert_eq!(line(1), "║ Hello            ║");
        assert_eq!(line(3), "╚══════════════════╝");
        // Lines meet from one place to the next.
        for x in 0..7 {
            assert!(dot('═', x, 3) && dot('═', x, 5) && !dot('═', x, 4));
        }
        assert!(dot('╔', 6, 3) && dot('╔', 6, 5) && dot('╔', 2, 9) && dot('╔', 4, 9));
    }

    #[test]
    fn a_letter_reads_the_right_way_round() {
        let rows: Vec<String> = (0..DOWN)
            .map(|y| {
                (0..ACROSS)
                    .map(|x| if dot('L', x, y) { '#' } else { '.' })
                    .collect()
            })
            .collect();
        assert_eq!(rows[1], ".#.....");
        assert_eq!(rows[7], ".#####.");
    }

    #[test]
    fn the_light_of_many_dots_is_their_mean() {
        let mut page = Page::new(4, 2, 0);
        page.put(0, 0, '█', 1, 0);
        let white = |n: u8, _| V3::all(f32::from(n));
        assert!((page.light((3.5, 5.0), 0.5, white).x - 1.0).abs() < 1e-4);
        assert!((page.light((7.0, 5.0), 2.0, white).x - 0.5).abs() < 1e-4);
        assert!(page.light((20.0, 15.0), 3.0, white).x.abs() < 1e-6);
    }
}
