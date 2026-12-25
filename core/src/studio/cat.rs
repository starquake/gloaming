//! A cat, sitting, crouching or curled up asleep.

use super::light::{ball, bar, egg};
use super::maths::{V3, cos, fbm, mix, noise, sin, sin_cos, smin, smooth, turn, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pose {
    /// Upright, about 1.1 high to the tips of its ears.
    Sit,
    /// Its paws tucked in.
    Loaf,
    /// Asleep in a ring.
    Curl,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cat {
    /// Between its paws, on the ground.
    pub at: V3,
    pub size: f32,
    /// Sine and cosine of the way it faces: 0 along z.
    pub way: (f32, f32),
    /// Of its head, against its body.
    pub head: (f32, f32),
    pub pose: Pose,
    /// Which fur, 0 to 5.
    pub coat: usize,
    /// Its tail, along its middle.
    tail: [V3; 6],
    /// A ball around it.
    tail_ball: (V3, f32),
    pub sheet: i32,
}

/// The number of furs.
pub(crate) const COATS: usize = 6;

/// A tail lying around the side of a sitting cat; -1 or 1.
pub(crate) fn wrapped(side: f32) -> [V3; 6] {
    [
        v3(0.0, 0.07, -0.24),
        v3(0.17 * side, 0.06, -0.27),
        v3(0.30 * side, 0.05, -0.15),
        v3(0.33 * side, 0.05, 0.03),
        v3(0.27 * side, 0.05, 0.19),
        v3(0.14 * side, 0.05, 0.27),
    ]
}

/// One hanging down behind it, its tip curled up to one side.
pub(crate) fn hanging(side: f32, long: f32) -> [V3; 6] {
    [
        v3(0.0, 0.08, -0.24),
        v3(0.02 * side, 0.02, -0.36),
        v3(0.04 * side, -0.22 * long, -0.41),
        v3(0.03 * side, -0.46 * long, -0.41),
        v3(0.09 * side, -0.64 * long, -0.41),
        v3(0.22 * side, -0.62 * long, -0.41),
    ]
}

/// One held up, for a cat that rides or stands guard.
pub(crate) fn raised(side: f32) -> [V3; 6] {
    [
        v3(0.0, 0.12, -0.30),
        v3(0.01 * side, 0.20, -0.45),
        v3(0.03 * side, 0.38, -0.52),
        v3(0.05 * side, 0.57, -0.50),
        v3(0.10 * side, 0.72, -0.47),
        v3(0.20 * side, 0.76, -0.46),
    ]
}

/// The tail of a sleeping one, around it.
pub(crate) fn around() -> [V3; 6] {
    [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0].map(|i| curl(4.55 + 0.36 * i, 0.45, 0.07))
}

/// Where the body of a sleeping cat is at `a` along its ring.
fn curl(a: f32, r: f32, y: f32) -> V3 {
    let (s, c) = sin_cos(a);
    v3(s * r, y, c * r)
}

impl Cat {
    /// One standing at the origin, looking ahead.
    pub(crate) fn new(pose: Pose, tail: [V3; 6], coat: usize, sheet: i32) -> Cat {
        let mid = (tail[1] + tail[4]) * 0.5;
        let reach = tail.iter().map(|t| (*t - mid).len()).fold(0.0, f32::max);
        Cat {
            at: V3::ZERO,
            size: 1.0,
            way: (0.0, 1.0),
            head: (0.0, 1.0),
            pose,
            coat,
            tail,
            tail_ball: (mid, reach + 0.07),
            sheet,
        }
    }

    fn local(&self, p: V3) -> V3 {
        let q = (p - self.at) * (1.0 / self.size);
        // Back from the way it faces.
        let (x, z) = turn((q.x, q.z), self.way);
        v3(x, q.y, z)
    }

    /// The middle of its head, and `q` as its head sees it.
    fn face(&self, q: V3) -> V3 {
        let (at, tilt) = match self.pose {
            Pose::Sit => (v3(0.0, 0.86, 0.12), 0.0),
            Pose::Loaf => (v3(0.0, 0.42, 0.34), 0.0),
            Pose::Curl => (curl(5.45, 0.27, 0.20), 0.55),
        };
        let h = q - at;
        let (x, z) = turn((h.x, h.z), self.head);
        let (y, z) = turn((h.y, z), sin_cos(-tilt));
        v3(x, y, z)
    }

    fn skull(h: V3) -> f32 {
        let m = v3(h.x.abs(), h.y, h.z);
        let d = egg(h, v3(0.150, 0.128, 0.140));
        let d = smin(
            d,
            egg(m - v3(0.062, -0.045, 0.065), v3(0.075, 0.058, 0.070)),
            0.05,
        );
        let d = smin(
            d,
            egg(h - v3(0.0, -0.045, 0.125), v3(0.052, 0.038, 0.042)),
            0.03,
        );
        // Ears: thin from front to back, a hollow in front.
        let e = v3(m.x, m.y, m.z * 1.9);
        let ear = bar(
            e,
            v3(0.088, 0.075, 0.0),
            v3(0.128, 0.232, -0.03),
            0.062,
            0.006,
        );
        let cup = bar(
            e,
            v3(0.092, 0.085, 0.075),
            v3(0.127, 0.215, 0.03),
            0.045,
            0.004,
        );
        let ear = -smin(-ear, cup, 0.012);
        smin(d, ear * 0.75, 0.03)
    }

    fn body(&self, q: V3) -> f32 {
        let m = v3(q.x.abs(), q.y, q.z);
        match self.pose {
            Pose::Sit => {
                let d = egg(q - v3(0.0, 0.23, -0.05), v3(0.245, 0.235, 0.265));
                let back = bar(q, v3(0.0, 0.30, -0.06), v3(0.0, 0.62, 0.05), 0.205, 0.125);
                let d = smin(d, back, 0.10);
                let neck = bar(q, v3(0.0, 0.62, 0.06), v3(0.0, 0.80, 0.10), 0.118, 0.095);
                let d = smin(d, neck, 0.07);
                let thigh = egg(m - v3(0.165, 0.17, 0.03), v3(0.105, 0.165, 0.205));
                let d = smin(d, thigh, 0.05);
                let leg = bar(
                    m,
                    v3(0.075, 0.52, 0.10),
                    v3(0.070, 0.06, 0.20),
                    0.066,
                    0.042,
                );
                let d = smin(d, leg, 0.045);
                let paw = egg(m - v3(0.070, 0.035, 0.235), v3(0.050, 0.038, 0.065));
                let foot = egg(m - v3(0.180, 0.035, 0.205), v3(0.052, 0.038, 0.085));
                smin(d, paw.min(foot), 0.02)
            }
            Pose::Loaf => {
                let d = egg(q - v3(0.0, 0.20, -0.04), v3(0.235, 0.205, 0.390));
                let chest = egg(q - v3(0.0, 0.21, 0.20), v3(0.175, 0.200, 0.190));
                let d = smin(d, chest, 0.08);
                let neck = bar(q, v3(0.0, 0.26, 0.20), v3(0.0, 0.40, 0.31), 0.140, 0.105);
                let d = smin(d, neck, 0.07);
                let thigh = egg(m - v3(0.165, 0.13, -0.17), v3(0.105, 0.130, 0.180));
                let d = smin(d, thigh, 0.05);
                let paw = egg(m - v3(0.075, 0.035, 0.375), v3(0.055, 0.036, 0.060));
                smin(d, paw, 0.03)
            }
            Pose::Curl => {
                const LINKS: usize = 7;
                let mut d = egg(q - v3(0.0, 0.10, 0.0), v3(0.27, 0.13, 0.27));
                let at = |i: usize| 0.35 + 4.35 * i as f32 / LINKS as f32;
                let thick = |i: usize| {
                    let k = i as f32 / LINKS as f32;
                    0.150 + 0.050 * sin(std::f32::consts::PI * (0.15 + 0.7 * k)) - 0.045 * k
                };
                for i in 0..LINKS {
                    let (a, b) = (curl(at(i), 0.29, 0.17), curl(at(i + 1), 0.29, 0.17));
                    d = smin(d, bar(q, a, b, thick(i), thick(i + 1)), 0.05);
                }
                let neck = bar(q, curl(4.6, 0.29, 0.17), curl(5.3, 0.28, 0.18), 0.12, 0.09);
                let d = smin(d, neck, 0.05);
                let paw = bar(q, curl(5.0, 0.14, 0.06), curl(5.9, 0.16, 0.05), 0.05, 0.042);
                smin(d, paw, 0.02)
            }
        }
    }

    fn tail(&self, q: V3) -> f32 {
        let mut d = 9.0f32;
        let last = self.tail.len() - 1;
        for i in 0..last {
            let thick = |k: usize| mix(0.062, 0.040, k as f32 / last as f32);
            let part = bar(q, self.tail[i], self.tail[i + 1], thick(i), thick(i + 1));
            d = smin(d, part, 0.03);
        }
        d
    }

    /// No more than the distance to it, found quickly.
    pub(crate) fn away(&self, p: V3) -> f32 {
        let q = self.local(p);
        let (mid, reach) = self.tail_ball;
        let body = ball(q - v3(0.0, 0.50, 0.0), 0.86);
        body.min(ball(q - mid, reach)) * self.size * 0.92
    }

    /// The distance to it.
    pub(crate) fn field(&self, p: V3) -> f32 {
        let q = self.local(p);
        // Its body and its tail each within a simple shape, which is good
        // enough from outside.
        let body = match self.pose {
            Pose::Sit => egg(q - v3(0.0, 0.50, 0.0), v3(0.42, 0.78, 0.46)),
            Pose::Loaf => egg(q - v3(0.0, 0.30, 0.02), v3(0.40, 0.46, 0.60)),
            Pose::Curl => egg(q - v3(0.0, 0.17, 0.0), v3(0.60, 0.42, 0.60)),
        };
        let (mid, reach) = self.tail_ball;
        let tail = ball(q - mid, reach);
        let mut d = body.max(0.08);
        if body < 0.08 {
            d = self.body(q);
            let h = self.face(q);
            if h.len() - 0.29 < d + 0.05 {
                d = smin(d, Self::skull(h), 0.05);
            }
        }
        if tail < 0.08 {
            if tail < d + 0.04 {
                d = smin(d, self.tail(q), 0.04);
            }
        } else {
            d = d.min(tail);
        }
        d * self.size * 0.92
    }

    /// Whether `p` on it is an eye: how much of the slit is there, 0 for a
    /// pupil, 1 for the iris. `None` elsewhere, and for a sleeping cat.
    pub(crate) fn eye(&self, p: V3) -> Option<f32> {
        if self.pose == Pose::Curl {
            return None;
        }
        let h = self.face(self.local(p));
        if h.z < 0.04 {
            return None;
        }
        // Almonds, leaning outwards.
        let (x, y) = (h.x.abs() - 0.060, h.y - 0.014 - 0.25 * (h.x.abs() - 0.060));
        let r = (x * x * 1.0 + y * y * 2.0).sqrt() / 0.033;
        (r < 1.0).then(|| smooth(0.10, 0.22, (x / 0.033).abs() + 0.12 * y.abs() / 0.033))
    }

    /// The colour of its fur at `p`, where the palette leans to `lean`;
    /// `fine` is how much of its single hairs is seen.
    pub(crate) fn fur(&self, p: V3, lean: V3, fine: f32) -> V3 {
        let q = self.local(p);
        let h = self.face(q);
        let black = v3(0.018, 0.017, 0.020);
        let white = v3(0.78, 0.74, 0.68);
        let ginger = v3(0.62, 0.25, 0.07);
        let grey = v3(0.20, 0.20, 0.22);
        let brown = v3(0.23, 0.14, 0.08);
        // Along its back: rings around the body, and a letter on the brow.
        let run = match self.pose {
            Pose::Sit => q.y * 27.0 + q.z * 10.0,
            Pose::Loaf => q.z * 26.0,
            Pose::Curl => super::maths::atan2(q.x, q.z) * 8.0,
        };
        let stripe = |deep: f32| {
            let wave = cos(run + 2.2 * noise(q * 5.0 + V3::all(3.0)));
            let brow = if h.z > 0.02 && h.y > 0.03 && h.len() < 0.24 {
                cos(h.x * 75.0)
            } else {
                wave
            };
            mix(1.0, deep, smooth(0.05, 0.75, brow))
        };
        // White below: the chin, the chest, the paws.
        let below = smooth(0.02, 0.07, h.z - 0.05 - h.y * 1.6) * smooth(0.27, 0.22, h.len());
        let bib = smooth(0.10, 0.17, q.z) * smooth(0.13, 0.08, q.x.abs()) * smooth(0.78, 0.70, q.y);
        let socks = smooth(0.12, 0.07, q.y);
        let pale = below.max(bib).max(socks);
        let own = match self.coat {
            0 => black,
            1 => (grey * stripe(0.22)).mix(white, 0.75 * pale),
            2 => white * 0.92,
            3 => (ginger * stripe(0.42)).mix(white, 0.85 * pale),
            4 => black.mix(white, pale),
            _ => {
                let patch = fbm(q * 3.4 + V3::all((self.sheet % 97) as f32 * 0.37), 2);
                let other = if patch > 0.0 { ginger } else { brown * 0.25 };
                white.mix(other, smooth(0.10, 0.16, patch.abs()))
            }
        };
        let hair = 0.88 + 0.16 * fine * noise(v3(q.x * 60.0, q.y * 26.0, q.z * 60.0));
        let ears = h.y > 0.10 && h.z > -0.012 && (h.x.abs() - 0.108).abs() < 0.026;
        let own = if ears && self.coat != 0 {
            own.mix(v3(0.62, 0.30, 0.26), 0.6)
        } else {
            own
        };
        // A nose.
        let nose = (h - v3(0.0, -0.022, 0.166)).len();
        let own = if nose < 0.017 && self.pose != Pose::Curl {
            v3(0.45, 0.16, 0.14)
        } else {
            own
        };
        (own * hair).mix(lean * own.luma(), 0.18)
    }
}
