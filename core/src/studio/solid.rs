//! Rooms and things: scenes whose surfaces are all one distance field, lit
//! by a few lamps, with one more look into what they mirror.

use super::light::{Ray, Skin, Walk, march, normal, open_sky, shadow};
use super::maths::{V3, smooth};

/// A lamp: its light at distance 1, falling off with the square of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lamp {
    pub at: V3,
    pub light: V3,
    /// How large it is: soft shadows for a large one.
    pub size: f32,
    /// Whether things in its way cast shadows; not worth it for a weak one.
    pub shades: bool,
}

/// What a surface is made of at one place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Matter {
    pub skin: Skin,
    /// The light it gives itself.
    pub glow: V3,
    /// Its normal, which may be rougher than the shape's.
    pub n: V3,
}

impl Matter {
    pub(crate) fn new(tint: V3, rough: f32, metal: f32, n: V3) -> Matter {
        Matter {
            skin: Skin { tint, rough, metal },
            glow: V3::ZERO,
            n,
        }
    }

    pub(crate) fn glowing(self, glow: V3) -> Matter {
        Matter { glow, ..self }
    }
}

/// How much of a pattern `size` across is left where a pixel is `wide`
/// across: none before it would only flicker.
pub(crate) fn detail(wide: f32, size: f32) -> f32 {
    smooth(0.75, 0.25, wide / size)
}

/// A scene of solid things.
pub(crate) trait Solid: Sync {
    fn field(&self, p: V3) -> f32;
    /// Of the surface at `p` with normal `n`, seen along `d`, where a pixel
    /// is `wide` across.
    fn matter(&self, p: V3, n: V3, d: V3, wide: f32) -> Matter;
    fn lamps(&self) -> &[Lamp];
    /// The light from all around on a surface facing `n`.
    fn fill(&self, n: V3) -> V3;
    /// What is seen where nothing is.
    fn sky(&self, ray: Ray) -> V3;
    /// How the eye's rays are walked; `near` is set for the pixel.
    fn walk(&self) -> Walk;
    /// How far corners are dark.
    fn corner(&self) -> f32 {
        0.3
    }
    /// Mist and the like, over what is `t` away.
    fn air(&self, _ray: Ray, _t: f32, behind: V3) -> V3 {
        behind
    }
}

/// Where a ray lands, and the light from there; `again` for a look into
/// mirroring surfaces too (what is seen in those has no cast shadows). `near` is half the width of a pixel at
/// distance 1.
pub(crate) fn seen<S: Solid + ?Sized>(s: &S, ray: Ray, near: f32, again: bool) -> (f32, V3) {
    look(s, ray, Walk { near, ..s.walk() }, again)
}

fn look<S: Solid + ?Sized>(s: &S, ray: Ray, walk: Walk, again: bool) -> (f32, V3) {
    let near = walk.near;
    let Some(t) = march(ray, walk, |p| s.field(p)) else {
        return (walk.to, s.air(ray, walk.to, s.sky(ray)));
    };
    let p = ray.at(t);
    let fine = (near * t).max(2e-4);
    let n = normal(p, fine, |q| s.field(q));
    let m = s.matter(p, n, ray.d, 2.0 * near * t);
    let v = -ray.d;
    let open = open_sky(p, n, s.corner(), |q| s.field(q));
    let from = p + n * (3.0 * fine);
    let matte = m.skin.tint * (1.0 - m.skin.metal);
    let mut light = m.glow + matte * s.fill(m.n) * open;
    for lamp in s.lamps() {
        let to = lamp.at - from;
        let far = to.len().max(1e-3);
        let l = to * (1.0 / far);
        if n.dot(l) <= 0.0 {
            continue;
        }
        let part = m.skin.lit(m.n, l, v) * lamp.light * (1.0 / (far * far));
        if part.max() < 2e-4 {
            continue;
        }
        if !(lamp.shades && again) {
            light += part * open;
            continue;
        }
        let walk = Walk {
            from: 4.0 * fine,
            to: (far - lamp.size).max(8.0 * fine),
            steps: 44,
            pace: walk.pace,
            near: (0.004 * far).max(2.0 * fine),
        };
        let sharp = (0.8 * far / lamp.size.max(0.01)).clamp(2.0, 60.0);
        light += part * shadow(from, l, walk, sharp, |q| s.field(q));
    }
    let shine = (1.0 - m.skin.rough).max(0.0);
    let share = m.skin.mirror(m.n.dot(v)) * (shine * shine);
    if share.max() > 0.004 {
        let d = ray.d.mirror(m.n);
        // Never into the surface itself.
        let d = (d + n * (0.02 - d.dot(n)).max(0.0)).unit();
        let other = if again && share.max() > 0.045 {
            let walk = Walk {
                from: 6.0 * fine,
                near: near * 2.5,
                steps: walk.steps * 2 / 3,
                ..walk
            };
            look(s, Ray { o: from, d }, walk, false).1
        } else {
            s.fill(d) * open
        };
        light += share * other;
    }
    // What a rough metal gathers from around it.
    if m.skin.metal > 0.0 {
        light += m.skin.tint * s.fill(m.n) * (m.skin.metal * m.skin.rough * open);
    }
    (t, s.air(ray, t, light))
}

/// Which of many things standing on a floor are near a place, so that the
/// others need no look.
pub(crate) struct Around {
    cells: Vec<Vec<u16>>,
    across: i32,
    down: i32,
    from: (f32, f32),
    fine: f32,
    /// How far everything that is not in the list is at least.
    margin: f32,
    /// How high the highest reaches.
    top: f32,
}

impl Around {
    /// `things` as (x, z, radius), none higher than `top`.
    pub(crate) fn new(things: &[(f32, f32, f32)], top: f32, cell: f32, margin: f32) -> Around {
        let mut b = [9e9f32, 9e9, -9e9, -9e9];
        for &(x, z, r) in things {
            let r = r + margin;
            b = [
                b[0].min(x - r),
                b[1].min(z - r),
                b[2].max(x + r),
                b[3].max(z + r),
            ];
        }
        if things.is_empty() {
            b = [0.0; 4];
        }
        let across = ((b[2] - b[0]) / cell) as i32 + 1;
        let down = ((b[3] - b[1]) / cell) as i32 + 1;
        let mut cells = vec![Vec::new(); (across * down) as usize];
        for (n, &(x, z, r)) in things.iter().enumerate() {
            let r = r + margin;
            // The cells it can reach.
            let span = |at: f32, from: f32, most: i32| {
                let first = ((at - r - from) / cell) as i32 - 1;
                let last = ((at + r - from) / cell) as i32 + 1;
                first.max(0)..=last.min(most - 1)
            };
            for j in span(z, b[1], down) {
                for i in span(x, b[0], across) {
                    let (u, v) = (b[0] + i as f32 * cell, b[1] + j as f32 * cell);
                    let (dx, dz) = (
                        (u - x).max(x - u - cell).max(0.0),
                        (v - z).max(z - v - cell).max(0.0),
                    );
                    if dx * dx + dz * dz < r * r {
                        cells[(j * across + i) as usize].push(n as u16);
                    }
                }
            }
        }
        Around {
            cells,
            across,
            down,
            from: (b[0], b[1]),
            fine: 1.0 / cell,
            margin,
            top,
        }
    }

    /// Its corner with the lowest coordinates.
    pub(crate) fn corner(&self) -> (f32, f32) {
        self.from
    }

    /// The numbers of the things near `p`, and how far any other is at
    /// least.
    pub(crate) fn near(&self, p: V3) -> (&[u16], f32) {
        if p.y - self.top > self.margin {
            return (&[], p.y - self.top);
        }
        let (u, v) = (
            (p.x - self.from.0) * self.fine,
            (p.z - self.from.1) * self.fine,
        );
        let (i, j) = (u.floor() as i32, v.floor() as i32);
        if i < 0 || j < 0 || i >= self.across || j >= self.down {
            let (w, h) = (self.across as f32, self.down as f32);
            let out = (-u).max(u - w).max(-v).max(v - h).max(0.0) / self.fine;
            return (&[], out + self.margin);
        }
        (&self.cells[(j * self.across + i) as usize], self.margin)
    }
}

#[cfg(test)]
mod tests {
    use super::super::maths::{hash, v3};
    use super::*;

    #[test]
    fn nothing_near_is_left_out() {
        let at = |i: i32, k: i32| hash(i, k, 4) * 12.0 - 6.0;
        let things: Vec<(f32, f32, f32)> = (0..60).map(|i| (at(i, 0), at(i, 1), 0.3)).collect();
        let around = Around::new(&things, 1.0, 0.5, 0.4);
        for i in 0..3000 {
            let (x, z) = (at(i, 5) * 1.4, at(i, 6) * 1.4);
            let (near, rest) = around.near(v3(x, 0.0, z));
            for (n, t) in things.iter().enumerate() {
                let far = ((t.0 - x) * (t.0 - x) + (t.1 - z) * (t.1 - z)).sqrt() - t.2;
                assert!(
                    near.contains(&(n as u16)) || far > rest - 1e-3,
                    "{far} {rest}"
                );
            }
        }
        assert_eq!(Around::new(&[], 1.0, 1.0, 0.5).near(V3::ZERO).0.len(), 0);
    }
}
