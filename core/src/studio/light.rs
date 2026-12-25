//! Rays, shadows and mist: what the scenes of the studio are made with.

use super::maths::{V3, atan2, exp, hash, mix, sin_cos, smin, smooth, v3};

/// Where a ray starts and which way it goes (a unit direction).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ray {
    pub o: V3,
    pub d: V3,
}

impl Ray {
    pub(crate) fn at(&self, t: f32) -> V3 {
        self.o + self.d * t
    }
}

/// A camera. Picture coordinates run from -1 at the bottom to 1 at the
/// top, and as far to either side as the picture is wide.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Eye {
    pub o: V3,
    right: V3,
    up: V3,
    ahead: V3,
    /// Half the height of the view at distance 1.
    pub tan: f32,
    /// See [`Eye::panorama`].
    round: bool,
}

impl Eye {
    /// From `o` towards `to`; `tan` is the tangent of half the angle of
    /// view from bottom to top.
    pub(crate) fn new(o: V3, to: V3, tan: f32) -> Eye {
        let ahead = (to - o).unit();
        let right = V3::UP.cross(ahead).unit();
        Eye {
            o,
            right,
            up: ahead.cross(right),
            ahead,
            tan,
            round: false,
        }
    }

    /// The same, turning with the picture as a panorama does, so that the
    /// ends of a very wide one are not stretched. For landscapes.
    pub(crate) fn panorama(self) -> Eye {
        Eye {
            round: true,
            ..self
        }
    }

    pub(crate) fn ray(&self, x: f32, y: f32) -> Ray {
        if self.round {
            let (s, c) = sin_cos(x * self.tan);
            let d = self.ahead * c + self.right * s + self.up * (y * self.tan);
            return Ray {
                o: self.o,
                d: d.unit(),
            };
        }
        let d = self.ahead + self.right * (x * self.tan) + self.up * (y * self.tan);
        Ray {
            o: self.o,
            d: d.unit(),
        }
    }
}

/// How a ray is walked to a surface.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Walk {
    pub from: f32,
    pub to: f32,
    pub steps: u32,
    /// The share of the distance to take in a step: below 1 for a field
    /// that is not quite a distance.
    pub pace: f32,
    /// Near enough, per unit of distance: about half a pixel.
    pub near: f32,
}

/// The distance along `ray` at which `field` reaches zero.
pub(crate) fn march(ray: Ray, walk: Walk, field: impl Fn(V3) -> f32) -> Option<f32> {
    let mut t = walk.from;
    for _ in 0..walk.steps {
        let d = field(ray.at(t));
        if d < walk.near * t {
            return Some(t);
        }
        t += d * walk.pace;
        if t > walk.to {
            return None;
        }
    }
    // Out of steps: a grazing ray, taken as a hit only when close.
    (field(ray.at(t)) < 8.0 * walk.near * t).then_some(t)
}

/// The way `field` grows fastest at `p`: the normal of a surface.
pub(crate) fn normal(p: V3, e: f32, field: impl Fn(V3) -> f32) -> V3 {
    let (a, b, c, d) = (
        v3(1.0, -1.0, -1.0),
        v3(-1.0, -1.0, 1.0),
        v3(-1.0, 1.0, -1.0),
        v3(1.0, 1.0, 1.0),
    );
    (a * field(p + a * e) + b * field(p + b * e) + c * field(p + c * e) + d * field(p + d * e))
        .unit()
}

/// How much of a light in direction `d` reaches `o`: 0 to 1, soft at the
/// edges as from a light of width `1 / sharp`.
pub(crate) fn shadow(o: V3, d: V3, walk: Walk, sharp: f32, field: impl Fn(V3) -> f32) -> f32 {
    let ray = Ray { o, d };
    let (mut t, mut open) = (walk.from, 1.0f32);
    for _ in 0..walk.steps {
        let h = field(ray.at(t));
        open = open.min(0.5 + 0.5 * h * sharp / t);
        if open <= 0.0 {
            return 0.0;
        }
        t += (h * walk.pace).max(walk.near);
        if t > walk.to {
            break;
        }
    }
    let open = open.clamp(0.0, 1.0);
    open * open * (3.0 - 2.0 * open)
}

/// How open the place around `p` is: 1 in the open, less in a corner.
pub(crate) fn open_sky(p: V3, n: V3, reach: f32, field: impl Fn(V3) -> f32) -> f32 {
    let (mut hidden, mut weight) = (0.0, 1.0);
    for i in 1..=5u8 {
        let h = reach * f32::from(i) / 5.0;
        hidden += (h - field(p + n * h)).max(0.0) * weight;
        weight *= 0.72;
    }
    (1.0 - 1.1 * hidden / reach).clamp(0.0, 1.0)
}

/// What a surface throws back of a light, without the light's colour.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Skin {
    /// The colour of a matte surface, or the tint of a metal.
    pub tint: V3,
    /// 0 for a mirror to 1 for chalk.
    pub rough: f32,
    /// 0 for matte or 1 for metal.
    pub metal: f32,
}

impl Skin {
    /// The colour a mirror image takes at this angle (`c`: the cosine
    /// between the normal and the way to the eye).
    pub(crate) fn mirror(&self, c: f32) -> V3 {
        let base = V3::all(0.04).mix(self.tint, self.metal);
        let k = 1.0 - c.clamp(0.0, 1.0);
        let k = k * k * k * k * k;
        base + (V3::all((1.0 - self.rough).max(0.04)).mix(V3::all(1.0), 0.3 * self.metal) - base)
            .map(|v| v.max(0.0))
            * k
    }

    /// Light from direction `l` on a surface with normal `n`, seen from
    /// direction `v`.
    pub(crate) fn lit(&self, n: V3, l: V3, v: V3) -> V3 {
        let nl = n.dot(l);
        if nl <= 0.0 {
            return V3::ZERO;
        }
        let h = (l + v).unit();
        let (nh, nv) = (n.dot(h).max(0.0), n.dot(v).max(0.02));
        let a = (self.rough * self.rough).max(0.002);
        let a2 = a * a;
        let d = nh * nh * (a2 - 1.0) + 1.0;
        let shine = a2 / (std::f32::consts::PI * d * d).max(1e-9);
        let k = a * 0.5;
        let hide = 0.25 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k));
        let matte = self.tint * ((1.0 - self.metal) / std::f32::consts::PI);
        (matte + self.mirror(h.dot(v)) * (shine * hide).min(60.0)) * nl
    }
}

/// The glow a small bright ball leaves in thin mist along a ray: the light
/// falling off with the square of the distance, summed from the start of
/// the ray to `t`.
pub(crate) fn halo(ray: Ray, t: f32, centre: V3, size: f32) -> f32 {
    let q = ray.o - centre;
    let b = q.dot(ray.d);
    let s = 1.0 / (q.dot(q) - b * b + size * size).max(1e-9).sqrt();
    s * (atan2((t + b) * s, 1.0) - atan2(b * s, 1.0))
}

/// How much mist a ray goes through up to `t`, where it is `thick` at
/// height 0 and thins out over `depth` upwards: 0 for none to 1.
pub(crate) fn mist(ray: Ray, t: f32, thick: f32, depth: f32) -> f32 {
    let k = 1.0 / depth;
    let start = thick * exp((-ray.o.y * k).min(20.0));
    let rise = ray.d.y * k * t;
    let along = if rise.abs() < 1e-3 {
        t
    } else {
        t * (1.0 - exp((-rise).min(40.0))) / rise
    };
    1.0 - exp(-(start * along).min(60.0))
}

/// The light of a sky full of stars in direction `d`: `many` is about
/// their share of the places one could be, `px` the width of a pixel as an
/// angle.
pub(crate) fn stars(d: V3, many: f32, sheet: i32, px: f32) -> f32 {
    let mut sum = 0.0;
    for (k, (fine, share)) in [(70.0f32, 1.0f32), (160.0, 1.6)].into_iter().enumerate() {
        let p = d * fine;
        let (i, j, l) = (p.x.floor(), p.y.floor(), p.z.floor());
        let (a, b, c) = (i as i32 + sheet, j as i32, l as i32 + 977 * k as i32);
        let pick = hash(a, b, c);
        if pick > many * share {
            continue;
        }
        let at = v3(
            i + 0.25 + 0.5 * hash(a, b, c + 1),
            j + 0.25 + 0.5 * hash(a, b + 1, c),
            l + 0.25 + 0.5 * hash(a + 1, b, c),
        )
        .unit();
        let size = (px * 0.6).max(0.0006);
        let off = (d - at).len() / size;
        let bright = hash(a, b + 7, c + 3);
        let bright = bright * bright;
        sum += (0.04 + 0.96 * bright * bright) * exp(-off * off) * (0.0012 / size).min(1.0);
    }
    sum
}

// --- Distances ------------------------------------------------------------

pub(crate) fn ball(p: V3, r: f32) -> f32 {
    p.len() - r
}

/// A box with these half sizes, its edges rounded by `r`.
pub(crate) fn block(p: V3, h: V3, r: f32) -> f32 {
    let q = v3(p.x.abs(), p.y.abs(), p.z.abs()) - h + V3::all(r);
    v3(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).len() + q.max().min(0.0) - r
}

/// A round bar from `a` to `b`, thick `ra` at one end and `rb` at the other.
pub(crate) fn bar(p: V3, a: V3, b: V3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.dot(ba).max(1e-12)).clamp(0.0, 1.0);
    (pa - ba * h).len() - mix(ra, rb, h)
}

/// An egg with these half sizes; a good distance near its surface.
pub(crate) fn egg(p: V3, r: V3) -> f32 {
    let q = v3(p.x / r.x, p.y / r.y, p.z / r.z);
    let k = q.len();
    let slope = v3(q.x / r.x, q.y / r.y, q.z / r.z).len();
    if slope < 1e-6 {
        return -r.x.min(r.y).min(r.z);
    }
    k * (k - 1.0) / slope
}

/// An upright drum of radius `r` and half height `h`, its edges rounded by
/// `round`.
pub(crate) fn drum(p: V3, r: f32, h: f32, round: f32) -> f32 {
    let x = (p.x * p.x + p.z * p.z).sqrt() - r + round;
    let y = p.y.abs() - h + round;
    let out = (x.max(0.0) * x.max(0.0) + y.max(0.0) * y.max(0.0)).sqrt();
    out + x.max(y).min(0.0) - round
}

/// A ring lying flat, `r` to the middle of its bar.
pub(crate) fn ring(p: V3, r: f32, thick: f32) -> f32 {
    let x = (p.x * p.x + p.z * p.z).sqrt() - r;
    (x * x + p.y * p.y).sqrt() - thick
}

/// Where a ray crosses a ball: in and out.
pub(crate) fn through_ball(ray: Ray, c: V3, r: f32) -> Option<(f32, f32)> {
    let q = ray.o - c;
    let b = q.dot(ray.d);
    let h = b * b - q.dot(q) + r * r;
    (h > 0.0).then(|| {
        let h = h.sqrt();
        (-b - h, -b + h)
    })
}

/// A person of 1.75 standing at the origin and looking along z, simple
/// enough for a silhouette in the distance.
pub(crate) fn person(p: V3) -> f32 {
    let legs = bar(p, v3(-0.09, 0.05, 0.0), v3(-0.08, 0.85, 0.0), 0.055, 0.085).min(bar(
        p,
        v3(0.12, 0.05, 0.05),
        v3(0.08, 0.85, 0.0),
        0.055,
        0.085,
    ));
    let coat = bar(
        v3(p.x, p.y, p.z * 1.4),
        v3(0.0, 0.66, 0.0),
        v3(0.0, 1.32, 0.0),
        0.20,
        0.155,
    );
    let arms = bar(
        v3(p.x.abs(), p.y, p.z),
        v3(0.20, 1.36, 0.0),
        v3(0.24, 0.88, 0.04),
        0.06,
        0.045,
    );
    let head = bar(p, v3(0.0, 1.60, 0.02), v3(0.0, 1.66, 0.0), 0.085, 0.095);
    smin(smin(legs, coat, 0.06), arms, 0.04).min(head)
}

/// The disc of the sun or the moon in the direction `at`, `size` its half
/// width as an angle: darker towards its edge, with a tight glow around it.
pub(crate) fn orb(d: V3, at: V3, size: f32) -> f32 {
    let q = (d - at).len() / size;
    let limb = (1.0 - q * q).max(0.0).sqrt();
    smooth(1.05, 0.95, q) * (0.35 + 0.65 * limb) + 0.05 * exp(-(q - 1.0).max(0.0) * 1.1)
}
