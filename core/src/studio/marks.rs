//! Many small things on a plane: strokes that can be found again quickly,
//! and the cells between scattered points.

use super::maths::{hash, mix};

/// A line, thick `ra` at one end and `rb` at the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stroke {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub ra: f32,
    pub rb: f32,
    /// Whatever its scene wants to know of it.
    pub tag: f32,
}

impl Stroke {
    /// How far (`x`, `y`) is outside its edge, and how far along it: 0 to 1.
    pub(crate) fn to(&self, x: f32, y: f32) -> (f32, f32) {
        let (px, py) = (x - self.a.0, y - self.a.1);
        let (bx, by) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let h = ((px * bx + py * by) / (bx * bx + by * by).max(1e-12)).clamp(0.0, 1.0);
        let (dx, dy) = (px - bx * h, py - by * h);
        ((dx * dx + dy * dy).sqrt() - mix(self.ra, self.rb, h), h)
    }

    /// The box it lies in, `more` wider on every side.
    fn bounds(&self, more: f32) -> [f32; 4] {
        let r = self.ra.max(self.rb) + more;
        [
            self.a.0.min(self.b.0) - r,
            self.a.1.min(self.b.1) - r,
            self.a.0.max(self.b.0) + r,
            self.a.1.max(self.b.1) + r,
        ]
    }
}

/// Strokes, sorted into squares.
pub(crate) struct Strokes {
    all: Vec<Stroke>,
    squares: Vec<Vec<u32>>,
    across: usize,
    down: usize,
    from: (f32, f32),
    fine: f32,
}

impl Strokes {
    /// `reach`: how far beyond its edge a stroke is still looked for;
    /// `square`: the size of the squares.
    pub(crate) fn new(all: Vec<Stroke>, reach: f32, square: f32) -> Strokes {
        let mut b = [0.0f32, 0.0, 0.0, 0.0];
        for s in &all {
            let c = s.bounds(reach);
            b = [
                b[0].min(c[0]),
                b[1].min(c[1]),
                b[2].max(c[2]),
                b[3].max(c[3]),
            ];
        }
        let fine = 1.0 / square;
        let across = ((b[2] - b[0]) * fine) as usize + 1;
        let down = ((b[3] - b[1]) * fine) as usize + 1;
        let mut squares = vec![Vec::new(); across * down];
        for (n, s) in all.iter().enumerate() {
            let c = s.bounds(reach);
            let i = |v: f32, from: f32| ((v - from) * fine).max(0.0) as usize;
            for y in i(c[1], b[1])..=i(c[3], b[1]).min(down - 1) {
                for x in i(c[0], b[0])..=i(c[2], b[0]).min(across - 1) {
                    squares[y * across + x].push(n as u32);
                }
            }
        }
        Strokes {
            all,
            squares,
            across,
            down,
            from: (b[0], b[1]),
            fine,
        }
    }

    /// Those that may be within reach of (`x`, `y`), in the order they were
    /// given.
    pub(crate) fn near(&self, x: f32, y: f32) -> impl Iterator<Item = &Stroke> {
        let (i, j) = (
            ((x - self.from.0) * self.fine).floor(),
            ((y - self.from.1) * self.fine).floor(),
        );
        let inside = i >= 0.0 && j >= 0.0 && i < self.across as f32 && j < self.down as f32;
        let list: &[u32] = if inside {
            &self.squares[j as usize * self.across + i as usize]
        } else {
            &[]
        };
        list.iter().map(|&n| &self.all[n as usize])
    }
}

/// The two scattered points nearest to a place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cell {
    /// The nearest point, and how far it is.
    pub at: (f32, f32),
    pub far: f32,
    /// A number of its own, 0 to 1.
    pub own: f32,
    /// How far the border with the next cell is.
    pub edge: f32,
    /// A number of that border, the same from both sides.
    pub border: f32,
}

/// The cell around (`x`, `y`): one point to every unit square, `loose` (0
/// to 1) from its middle.
pub(crate) fn cell(x: f32, y: f32, sheet: i32, loose: f32) -> Cell {
    let (i, j) = (x.floor(), y.floor());
    let mut best = [((0.0f32, 0.0f32), 9e9f32, 0.0f32); 2];
    for dy in -1i8..=1 {
        for dx in -1i8..=1 {
            let (u, v) = (i + f32::from(dx), j + f32::from(dy));
            let (a, b) = (u as i32, v as i32);
            let at = (
                u + 0.5 + (hash(a, b, sheet) - 0.5) * loose,
                v + 0.5 + (hash(a, b, sheet + 1) - 0.5) * loose,
            );
            let (p, q) = (at.0 - x, at.1 - y);
            let far = p * p + q * q;
            let own = (at, far, hash(a, b, sheet + 2));
            if far < best[0].1 {
                best = [own, best[0]];
            } else if far < best[1].1 {
                best[1] = own;
            }
        }
    }
    let [(a, da, own), (b, db, other)] = best;
    let (p, q) = (b.0 - a.0, b.1 - a.1);
    let apart = (p * p + q * q).sqrt().max(1e-6);
    let border = own + other;
    Cell {
        at: a,
        far: da.sqrt(),
        own,
        edge: (db - da) / (2.0 * apart),
        border: border - border.floor(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_are_found_where_they_are() {
        let all: Vec<Stroke> = (0..200)
            .map(|i| {
                let at = |k| hash(i, k, 3) * 8.0 - 4.0;
                Stroke {
                    a: (at(0), at(1)),
                    b: (at(2), at(3)),
                    ra: 0.02,
                    rb: 0.10,
                    tag: i as f32,
                }
            })
            .collect();
        let found = Strokes::new(all.clone(), 0.2, 0.25);
        for i in 0..2000 {
            let (x, y) = (hash(i, 7, 1) * 10.0 - 5.0, hash(i, 8, 1) * 10.0 - 5.0);
            let want: Vec<f32> = all
                .iter()
                .filter(|s| s.to(x, y).0 < 0.2)
                .map(|s| s.tag)
                .collect();
            let got: Vec<f32> = found
                .near(x, y)
                .filter(|s| s.to(x, y).0 < 0.2)
                .map(|s| s.tag)
                .collect();
            assert_eq!(want, got, "{x} {y}");
        }
        assert_eq!(Strokes::new(Vec::new(), 0.1, 0.1).near(0.0, 0.0).count(), 0);
    }

    #[test]
    fn a_border_is_the_same_from_both_sides() {
        let mut crossed = 0;
        for i in 0..4000 {
            let (x, y) = (i as f32 * 0.013, 2.3);
            let (a, b) = (cell(x, y, 5, 0.9), cell(x + 0.013, y, 5, 0.9));
            if a.at != b.at && a.edge < 0.013 && b.edge < 0.013 {
                assert!(a.edge >= 0.0);
                crossed += i32::from((a.border - b.border).abs() < 1e-6);
            }
        }
        assert!(crossed > 20, "{crossed}");
    }
}
