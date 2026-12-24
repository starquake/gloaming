//! The arithmetic of the studio: vectors, waves, powers and noise.
//!
//! Everything keeps to what IEEE 754 defines exactly (the four operations,
//! square roots, rounding), so a seed gives the same picture on every
//! platform; sines, powers and logarithms come from polynomials here, not
//! from the platform's maths library.

use std::f32::consts::LN_2;
use std::ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub};

/// A point, a direction or a colour (linear light).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Short for a [`V3`].
pub(crate) const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}

impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}

impl MulAssign<f32> for V3 {
    fn mul_assign(&mut self, k: f32) {
        *self = *self * k;
    }
}

/// Part by part, as light through a coloured glass.
impl Mul for V3 {
    type Output = V3;
    fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}

impl V3 {
    pub(crate) const ZERO: V3 = v3(0.0, 0.0, 0.0);
    pub(crate) const UP: V3 = v3(0.0, 1.0, 0.0);

    pub(crate) fn all(k: f32) -> V3 {
        v3(k, k, k)
    }

    pub(crate) fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub(crate) fn cross(self, o: V3) -> V3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    pub(crate) fn len(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub(crate) fn unit(self) -> V3 {
        self * (1.0 / self.len().max(1e-12))
    }

    pub(crate) fn mix(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }

    /// `self` bounced off a surface with normal `n`.
    pub(crate) fn mirror(self, n: V3) -> V3 {
        self - n * (2.0 * self.dot(n))
    }

    pub(crate) fn max(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }

    pub(crate) fn luma(self) -> f32 {
        0.2126 * self.x + 0.7152 * self.y + 0.0722 * self.z
    }

    pub(crate) fn map(self, f: impl Fn(f32) -> f32) -> V3 {
        v3(f(self.x), f(self.y), f(self.z))
    }
}

pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0 below `a`, 1 above `b` and smooth between; `a` may be the larger.
pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Sine and cosine, to about 1e-6.
pub(crate) fn sin_cos(a: f32) -> (f32, f32) {
    const HALF_PI: f64 = std::f64::consts::FRAC_PI_2;
    let q = (f64::from(a) / HALF_PI).round_ties_even();
    let r = (f64::from(a) - q * HALF_PI) as f32;
    let r2 = r * r;
    let s = r * (1.0 - r2 / 6.0 * (1.0 - r2 / 20.0 * (1.0 - r2 / 42.0 * (1.0 - r2 / 72.0))));
    let c = 1.0 - r2 / 2.0 * (1.0 - r2 / 12.0 * (1.0 - r2 / 30.0 * (1.0 - r2 / 56.0)));
    match (q as i64) & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub(crate) fn sin(a: f32) -> f32 {
    sin_cos(a).0
}

pub(crate) fn cos(a: f32) -> f32 {
    sin_cos(a).1
}

/// The angle of the direction (`x`, `y`), from -pi to pi, to about 1e-4.
pub(crate) fn atan2(y: f32, x: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (ax, ay) = (x.abs(), y.abs());
    let (lo, hi) = (ax.min(ay), ax.max(ay));
    if hi == 0.0 {
        return 0.0;
    }
    let t = lo / hi;
    let t2 = t * t;
    let a = t
        * (0.999_996_1
            + t2 * (-0.333_173_7
                + t2 * (0.198_078_15
                    + t2 * (-0.132_334_9
                        + t2 * (0.079_626_35 + t2 * (-0.033_606_05 + t2 * 0.006_812_41))))));
    let a = if ay > ax { FRAC_PI_2 - a } else { a };
    let a = if x < 0.0 { PI - a } else { a };
    if y < 0.0 { -a } else { a }
}

/// 2 to the power `x`.
pub(crate) fn exp2(x: f32) -> f32 {
    let x = x.clamp(-126.0, 126.0);
    let i = x.floor();
    let f = x - i;
    let p = 1.0
        + f * (LN_2 + f * (0.240_226_5 + f * (0.055_504_1 + f * (0.009_618_1 + f * 0.001_339_8))));
    p * f32::from_bits((((i as i32) + 127) as u32) << 23)
}

/// e to the power `x`.
pub(crate) fn exp(x: f32) -> f32 {
    exp2(x * std::f32::consts::LOG2_E)
}

/// The logarithm to base 2 of a positive number.
pub(crate) fn log2(x: f32) -> f32 {
    let bits = x.max(f32::MIN_POSITIVE).to_bits();
    let e = (bits >> 23) as i32 - 127;
    let m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    // Around the square root of two, so that the series is short.
    let (m, e) = if m > std::f32::consts::SQRT_2 {
        (m * 0.5, e + 1)
    } else {
        (m, e)
    };
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let ln = 2.0 * t * (1.0 + t2 * (1.0 / 3.0 + t2 * (0.2 + t2 * (1.0 / 7.0 + t2 / 9.0))));
    e as f32 + ln * std::f32::consts::LOG2_E
}

/// `x` to the power `y`, for `x` of at least 0.
pub(crate) fn pow(x: f32, y: f32) -> f32 {
    if x <= 0.0 { 0.0 } else { exp2(y * log2(x)) }
}

/// A number from 0 to 1 for a place on a grid.
pub(crate) fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    h = h.wrapping_mul(0x27d4_eb2d);
    h ^= h >> 14;
    (h >> 8) as f32 / 16_777_216.0
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Smooth noise in space, from -1 to 1, with features about 1 across.
pub(crate) fn noise(p: V3) -> f32 {
    let (fx, fy, fz) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (u, v, w) = (fade(p.x - fx), fade(p.y - fy), fade(p.z - fz));
    let c = |i: i32, j: i32, k: i32| hash(ix + i, iy + j, iz + k);
    let near = mix(
        mix(c(0, 0, 0), c(1, 0, 0), u),
        mix(c(0, 1, 0), c(1, 1, 0), u),
        v,
    );
    let far = mix(
        mix(c(0, 0, 1), c(1, 0, 1), u),
        mix(c(0, 1, 1), c(1, 1, 1), u),
        v,
    );
    mix(near, far, w) * 2.0 - 1.0
}

/// Smooth noise on a plane, from -1 to 1; `z` picks another sheet of it.
pub(crate) fn noise2(x: f32, y: f32, z: i32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (u, v) = (fade(x - fx), fade(y - fy));
    let c = |i: i32, j: i32| hash(ix + i, iy + j, z);
    mix(mix(c(0, 0), c(1, 0), u), mix(c(0, 1), c(1, 1), u), v) * 2.0 - 1.0
}

/// Noise in `octaves` layers, each finer and fainter; about -1 to 1.
pub(crate) fn fbm(p: V3, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut q) = (0.0, 1.0, 0.0, p);
    for _ in 0..octaves {
        sum += amp * noise(q);
        total += amp;
        amp *= 0.5;
        q = v3(q.x * 2.03 + 17.3, q.y * 2.03 + 5.1, q.z * 2.03 + 9.7);
    }
    sum / total
}

/// [`fbm`] on a plane, turned a little from layer to layer.
pub(crate) fn fbm2(x: f32, y: f32, sheet: i32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut total, mut a, mut b) = (0.0, 1.0, 0.0, x, y);
    for i in 0..octaves {
        sum += amp * noise2(a, b, sheet + i as i32);
        total += amp;
        amp *= 0.5;
        (a, b) = (1.63 * a + 1.21 * b + 3.7, -1.21 * a + 1.63 * b + 8.1);
    }
    sum / total
}

/// The smaller of two distances, blended where they are within `k`.
pub(crate) fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

pub(crate) fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// `(x, y)` turned by the angle with this sine and cosine.
pub(crate) fn turn((x, y): (f32, f32), (s, c): (f32, f32)) -> (f32, f32) {
    (x * c - y * s, x * s + y * c)
}

/// A turning of space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turn([V3; 3]);

impl Turn {
    /// About the x, the y and then the z axis.
    pub(crate) fn new(a: f32, b: f32, c: f32) -> Turn {
        let ((sa, ca), (sb, cb), (sc, cc)) = (sin_cos(a), sin_cos(b), sin_cos(c));
        let go = |p: V3| {
            let p = v3(p.x, p.y * ca - p.z * sa, p.y * sa + p.z * ca);
            let p = v3(p.x * cb + p.z * sb, p.y, -p.x * sb + p.z * cb);
            v3(p.x * cc - p.y * sc, p.x * sc + p.y * cc, p.z)
        };
        Turn([
            go(v3(1.0, 0.0, 0.0)),
            go(v3(0.0, 1.0, 0.0)),
            go(v3(0.0, 0.0, 1.0)),
        ])
    }

    pub(crate) fn of(&self, p: V3) -> V3 {
        self.0[0] * p.x + self.0[1] * p.y + self.0[2] * p.z
    }

    /// The other way round.
    pub(crate) fn back(&self, p: V3) -> V3 {
        v3(self.0[0].dot(p), self.0[1].dot(p), self.0[2].dot(p))
    }
}

/// Slow, smooth functions of a place on a plane, worked out beforehand on
/// a square grid and read between its points.
pub(crate) struct Grid<const N: usize> {
    side: usize,
    /// The corner with the lowest coordinates, and cells per unit.
    from: (f32, f32),
    fine: f32,
    at: Vec<[f32; N]>,
}

impl<const N: usize> Grid<N> {
    /// `side` cells of size `cell` each way, around (`x`, `z`).
    pub(crate) fn new(
        (x, z): (f32, f32),
        cell: f32,
        side: usize,
        f: impl Fn(f32, f32) -> [f32; N] + Sync,
    ) -> Grid<N> {
        let half = cell * side as f32 * 0.5;
        let from = (x - half, z - half);
        let mut at = vec![[0.0; N]; side * side];
        super::rows(&mut at, side, |j, row| {
            for (i, out) in row.iter_mut().enumerate() {
                *out = f(from.0 + i as f32 * cell, from.1 + j as f32 * cell);
            }
        });
        Grid {
            side,
            from,
            fine: 1.0 / cell,
            at,
        }
    }

    /// The values at a place; beyond the edge, those of the edge.
    pub(crate) fn get(&self, x: f32, z: f32) -> [f32; N] {
        let most = (self.side - 1) as f32 - 0.001;
        let x = ((x - self.from.0) * self.fine).clamp(0.0, most);
        let z = ((z - self.from.1) * self.fine).clamp(0.0, most);
        let (i, j) = (x as usize, z as usize);
        let (u, v) = (x - i as f32, z - j as f32);
        let row = |j: usize| (&self.at[j * self.side + i], &self.at[j * self.side + i + 1]);
        let ((a, b), (c, d)) = (row(j), row(j + 1));
        std::array::from_fn(|k| mix(mix(a[k], b[k], u), mix(c[k], d[k], u), v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_functions_are_close_to_the_library() {
        for i in -4000..4000 {
            let a = i as f32 * 0.0137;
            assert!((sin(a) - a.sin()).abs() < 1e-5, "sin {a}");
            assert!((cos(a) - a.cos()).abs() < 1e-5, "cos {a}");
            let x = a * 0.3;
            assert!((exp2(x) / x.exp2() - 1.0).abs() < 1e-4, "exp2 {x}");
            let p = a.abs() + 0.001;
            assert!((log2(p) - p.log2()).abs() < 1e-4, "log2 {p}");
            let (y, x) = (sin(a), cos(a) * 0.7);
            assert!((atan2(y, x) - y.atan2(x)).abs() < 1e-3, "atan2 {y} {x}");
        }
        assert!((pow(3.0, 2.5) - 15.588_457).abs() < 0.01);
        assert_eq!(pow(0.0, 2.0), 0.0);
    }

    #[test]
    fn noise_keeps_within_its_range() {
        for i in 0..5000 {
            let p = v3(i as f32 * 0.37, i as f32 * -0.21, i as f32 * 0.11);
            assert!(noise(p).abs() <= 1.0 && fbm(p, 5).abs() <= 1.0);
            assert!(fbm2(p.x, p.y, 3, 5).abs() <= 1.0);
        }
    }

    #[test]
    fn a_turn_keeps_lengths_and_goes_back() {
        let t = Turn::new(0.3, 1.2, -0.7);
        let p = v3(1.0, -2.0, 0.5);
        assert!((t.of(p).len() - p.len()).abs() < 1e-5);
        assert!((t.back(t.of(p)) - p).len() < 1e-5);
    }
}
