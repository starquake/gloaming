//! Building blocks for the scene themes: the 3D floor (dunes, road, water),
//! the mountains, the city skyline and the sun's reflection.

use super::Scene;
use super::canvas::{Canvas, Must, Src, h_gradient, polyline, spline, v_gradient};
use crate::pymath::{Rgb, hexc, lerp, lerp_col, py_floordiv, py_pow, py_sum, smoothstep};
use crate::pyrandom::Random;
use cairo::Context;
use std::f64::consts::PI;

/// Floor colour: a little purple near the horizon (t=0), black up close (t=1).
fn ground_col(sc: &Scene, t: f64) -> Rgb {
    if t < 0.25 {
        return lerp_col(hexc("#1d0533"), hexc("#0c0219"), t / 0.25);
    }
    lerp_col(
        hexc("#0c0219"),
        sc.cols.ground,
        1.0f64.min((t - 0.25) / 0.75),
    )
}

/// A 3D ground surface seen from a camera at height 1, looking at the sun.
///
/// World X runs sideways, Z into the distance, Y up. A winding corridor (the
/// road, or a calm strip of water) follows Xr(Z); rolling dunes rise on either
/// side of it. Everything projects onto the screen with the vanishing point
/// at (`vp_x`, horizon).
pub(crate) struct Floor {
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) hz: f64,
    pub(crate) vp: f64,
    /// Focal length times camera height.
    pub(crate) f: f64,
    /// Half-width of the flat strip (0 = none).
    pub(crate) corridor: f64,
    curve: (f64, f64, f64),
    waves: Vec<(f64, f64, f64, f64)>,
    norm: f64,
    hill_amp: f64,
}

impl Floor {
    pub(super) fn new(
        rng: &mut Random,
        sc: &Scene,
        corridor: f64,
        curve_amp: f64,
        hill_amp: f64,
        ripple: bool,
    ) -> Floor {
        let curve_k = rng.uniform(0.18, 0.28);
        let curve_p = rng.uniform(0.0, 2.0 * PI);
        let f = if ripple { 3.0 } else { 1.0 };
        let waves: Vec<(f64, f64, f64, f64)> = (0..4)
            .map(|k| {
                let k1 = f64::from(k + 1);
                let a = rng.uniform(0.5, 1.0) / k1;
                let fx = rng.uniform(0.22, 0.5) * k1 * f;
                let fz = rng.uniform(0.12, 0.3) * k1 * f;
                let ph = rng.uniform(0.0, 2.0 * PI);
                (a, fx, fz, ph)
            })
            .collect();
        let norm = py_sum(waves.iter().map(|w| w.0));
        Floor {
            w: sc.w,
            h: sc.h,
            hz: sc.horizon,
            vp: sc.sun_x,
            f: sc.h - sc.horizon,
            corridor,
            curve: (curve_amp, curve_k, curve_p),
            waves,
            norm,
            hill_amp,
        }
    }

    /// Centre of the corridor: starts and ends in line with the sun, winds in between.
    pub(crate) fn xr(&self, z: f64) -> f64 {
        let (a, k, p) = self.curve;
        let env = smoothstep(0.5, 6.0, z) * (1.0 - smoothstep(12.0, 40.0, z));
        z * a * env * (z * k + p).sin()
    }

    pub(crate) fn height(&self, x: f64, z: f64) -> f64 {
        let mut mask = 1.0;
        if self.corridor > 0.0 {
            mask = smoothstep(
                self.corridor + 0.5,
                self.corridor + 4.0,
                (x - self.xr(z)).abs(),
            );
            if mask <= 0.0 {
                return 0.0;
            }
        }
        let n = py_sum(
            self.waves
                .iter()
                .map(|&(a, fx, fz, ph)| a * (0.5 + 0.5 * (x * fx + z * fz + ph).sin())),
        ) / self.norm;
        self.hill_amp * mask * n
    }

    /// Screen position of a point on the ground (height from the dunes).
    pub(crate) fn proj(&self, x: f64, z: f64) -> (f64, f64) {
        self.proj_at(x, z, self.height(x, z))
    }

    /// Screen position of a point at height `y`.
    pub(crate) fn proj_at(&self, x: f64, z: f64, y: f64) -> (f64, f64) {
        (self.vp + x * self.f / z, self.hz + (1.0 - y) * self.f / z)
    }
}

/// Rolling neon wireframe floor, drawn back to front so nearer dunes hide
/// what is behind them. Optionally a winding road along the corridor.
pub(super) fn draw_floor(
    cv: &Canvas<'_>,
    fl: &Floor,
    sc: &Scene,
    road: bool,
    long_lines: bool,
    density: f64,
) {
    let (w, h, hz, f, s) = (fl.w, fl.h, fl.hz, fl.f, sc.s);
    let c = &sc.cols;
    cv.fill_dark(
        |ctx| ctx.rectangle(0.0, hz, w, h - hz + 2.0),
        &v_gradient(
            hz,
            h,
            &[
                (0.0, hexc("#1d0533"), 1.0),
                (0.25, hexc("#0c0219"), 1.0),
                (1.0, c.ground, 1.0),
            ],
        ),
    );
    let lines = v_gradient(
        hz,
        h,
        &[
            (0.0, c.line_dim, 0.0),
            (0.06, c.violet, 0.25),
            (0.45, c.pink, 0.6),
            (1.0, c.pink, 0.9),
        ],
    );

    let mut zs = Vec::new();
    let mut z = 0.8;
    while z < 34.0 {
        zs.push(z);
        z += (0.42 + z * 0.035) / density;
    }
    let spacing = 0.33;
    let reach = (2.4 * w / (spacing * f)) as i64;
    let offsets: Vec<f64> = (-reach..=reach)
        .map(|j| j as f64 * spacing)
        .filter(|o| !road || o.abs() > fl.corridor + 0.05)
        .collect();
    let rw = fl.corridor;

    let mut prev: Option<f64> = None;
    for idx in (0..zs.len()).rev() {
        let z = zs[idx];
        let xr = fl.xr(z);
        let dx = if s > 0.0 { 7.0 * s * z / f } else { 0.01 };
        let x0 = (-fl.vp - 60.0 * s) * z / f;
        let x1 = (w - fl.vp + 60.0 * s) * z / f;
        let mut row: Vec<(f64, (f64, f64))> = Vec::new();
        let mut x = x0;
        while x1 + dx >= x {
            row.push((x - xr, fl.proj(x, z)));
            x += dx;
        }

        // Occluding ground under this row
        cv.fill_dark(
            |ctx| {
                ctx.move_to(row[0].1.0, row[0].1.1);
                for (_, p) in &row[1..] {
                    ctx.line_to(p.0, p.1);
                }
                ctx.line_to(w + 100.0, h + 100.0);
                ctx.line_to(-100.0, h + 100.0);
                ctx.close_path();
            },
            &Src::Rgb(ground_col(sc, 1.0f64.min(1.0 / z))),
        );

        let lw = 0.8f64.max(3.4 / py_pow(z, 0.6)) * s;
        if let Some(zf) = prev {
            // Sub-steps between the two rows so curves stay smooth, not kinked
            let sub: Vec<f64> = (0..7).map(|k| zf + (z - zf) * f64::from(k) / 6.0).collect();
            if road {
                let left: Vec<(f64, f64)> = sub
                    .iter()
                    .map(|&z| fl.proj_at(fl.xr(z) - rw, z, 0.0))
                    .collect();
                let right: Vec<(f64, f64)> = sub
                    .iter()
                    .map(|&z| fl.proj_at(fl.xr(z) + rw, z, 0.0))
                    .collect();
                cv.fill_dark(
                    |ctx| {
                        polyline(ctx, &left);
                        for p in right.iter().rev() {
                            ctx.line_to(p.0, p.1);
                        }
                        ctx.close_path();
                    },
                    &Src::Rgb(lerp_col(
                        hexc("#14061f"),
                        hexc("#050109"),
                        1.0f64.min(1.0 / z),
                    )),
                );
                let near = smoothstep(0.0, 1.0, 1.6 / z);
                let ecol = Src::Rgba(lerp_col(c.violet, c.cyan, near), 1.0f64.min(5.0 / z));
                let ew = 1.2f64.max(0.03 * f / ((z + zf) / 2.0));
                for side in [&left, &right] {
                    cv.stroke(|ctx| polyline(ctx, side), &ecol, ew, 2.5, 0.9);
                }
                if idx % 2 == 0 {
                    // dashed centre line
                    let d = 0.03;
                    let dl: Vec<(f64, f64)> = sub
                        .iter()
                        .map(|&z| fl.proj_at(fl.xr(z) - d, z, 0.0))
                        .collect();
                    let dr: Vec<(f64, f64)> = sub
                        .iter()
                        .map(|&z| fl.proj_at(fl.xr(z) + d, z, 0.0))
                        .collect();
                    let a = 1.0f64.min(4.0 / z);
                    cv.fill(
                        |ctx| {
                            polyline(ctx, &dl);
                            for p in dr.iter().rev() {
                                ctx.line_to(p.0, p.1);
                            }
                            ctx.close_path();
                        },
                        Some(&Src::Rgba([1.0, 0.85, 0.95], a)),
                        Some(&Src::Rgba([1.0, 0.6, 0.85], a * 0.8)),
                    );
                }
            }
            if long_lines {
                let xrs: Vec<f64> = sub.iter().map(|&z| fl.xr(z)).collect();
                cv.stroke(
                    |ctx| {
                        for &o in &offsets {
                            let p = fl.proj(xrs[0] + o, sub[0]);
                            ctx.move_to(p.0, p.1);
                            for (&z, &x) in sub[1..].iter().zip(&xrs[1..]) {
                                let p = fl.proj(x + o, z);
                                ctx.line_to(p.0, p.1);
                            }
                        }
                    },
                    &lines,
                    lw * 0.8,
                    2.5,
                    0.45,
                );
            }
        }

        // This row's line, broken where the road is
        cv.stroke(
            |ctx| {
                let mut pen = false;
                for &(o, p) in &row {
                    if road && o.abs() < rw {
                        pen = false;
                        continue;
                    }
                    if pen {
                        ctx.line_to(p.0, p.1);
                    } else {
                        ctx.move_to(p.0, p.1);
                        pen = true;
                    }
                }
            },
            &lines,
            lw,
            2.5,
            0.45,
        );
        prev = Some(z);
    }
}

/// Two ranges of smooth, rounded hills with topographic contour lines.
pub(super) fn draw_mountains(cv: &Canvas<'_>, rng: &mut Random, sc: &Scene) {
    let (w, h, horizon, vp_x, s) = (sc.w, sc.h, sc.horizon, sc.sun_x, sc.s);
    let lc = &sc.cols.line_cols;
    for (maxh, top_col, edge_alpha, contour_alpha) in [
        (0.27, hexc("#1c0838"), 0.55, 0.22),
        (0.16, hexc("#0d0420"), 1.0, 0.4),
    ] {
        let mut pts = Vec::new();
        let mut x = -0.1 * h;
        while x < w + 0.3 * h {
            let env = smoothstep(0.05, 0.20, (x - vp_x).abs() / w);
            pts.push((x, horizon - rng.uniform(0.3, 1.0) * maxh * h * env));
            x += rng.uniform(0.08, 0.16) * h;
        }

        cv.fill_dark(
            |ctx| {
                ctx.move_to(pts[0].0, horizon);
                ctx.line_to(pts[0].0, pts[0].1);
                spline(ctx, &pts, false);
                ctx.line_to(pts[pts.len() - 1].0, horizon);
                ctx.close_path();
            },
            &v_gradient(
                horizon - maxh * h,
                horizon,
                &[(0.0, top_col, 1.0), (1.0, hexc("#08020f"), 1.0)],
            ),
        );
        for f in [0.72, 0.46, 0.22] {
            let cpts: Vec<(f64, f64)> = pts
                .iter()
                .map(|&(px, py)| (px, horizon - (horizon - py) * f))
                .collect();
            cv.stroke(
                |ctx| spline(ctx, &cpts, true),
                &h_gradient(w, lc, contour_alpha * (0.5 + f / 2.0)),
                1.5 * s,
                2.5,
                0.4,
            );
        }
        cv.stroke_default(
            |ctx| spline(ctx, &pts, true),
            &h_gradient(w, lc, edge_alpha),
            3.2 * s,
        );
    }
}

/// One building of the skyline, as rectangles (x, y, w, h).
pub(crate) type Building = (usize, Vec<(f64, f64, f64, f64)>);

/// Two layers of square skyline with neon outlines and randomly lit windows.
/// Returns the buildings drawn (layer, rectangles) for the extras.
pub(super) fn draw_city(cv: &Canvas<'_>, rng: &mut Random, sc: &Scene) -> Vec<Building> {
    let (w, h, horizon, s, sun_x, sun_r) = (sc.w, sc.h, sc.horizon, sc.s, sc.sun_x, sc.sun_r);
    let c = &sc.cols;
    let layers = [
        // hmin, hmax, fill, edge alpha, lit chance, window alpha, dip near sun
        (0.10, 0.30, hexc("#1a0a36"), 0.45, 0.10, 0.35, 0.55),
        (0.05, 0.17, hexc("#0a0316"), 0.95, 0.26, 0.80, 0.25),
    ];
    let (ww, wh, gx, gy) = (0.0065 * h, 0.010 * h, 0.0055 * h, 0.008 * h);
    // Lights go out through the night. A separate RNG decides which, so the
    // same windows stay lit as the evening goes on and the skyline is unchanged.
    let lights_on = sc.tod.as_ref().map_or(1.0, |t| t.win);
    let mut wrng = Random::new(4242);
    let mut record = Vec::new();
    for (layer, (hmin, hmax, fill_col, edge_a, lit, win_a, dip)) in layers.into_iter().enumerate() {
        let edge = h_gradient(w, &c.line_cols, edge_a);
        let mut x = -rng.uniform(0.0, 0.05) * h;
        while x < w {
            let bw = rng.uniform(0.035, 0.11) * h;
            let near_sun = (-py_pow((x + bw / 2.0 - sun_x) / (sun_r * 1.3), 2.0)).exp();
            let bh = rng.uniform(hmin, hmax) * h * (1.0 - dip * near_sun);
            let mut rects = vec![(x, horizon - bh, bw, bh)];
            if rng.random() < 0.35 {
                // setback tower on top
                let sw = bw * rng.uniform(0.45, 0.7);
                let sh = bh * rng.uniform(0.12, 0.3);
                rects.push((x + (bw - sw) / 2.0, horizon - bh - sh, sw, sh));
            }
            let path = |ctx: &Context| {
                for &(rx, ry, rw, rh) in &rects {
                    ctx.rectangle(rx, ry, rw, rh + 1.0);
                }
            };
            let (top_x, top_y, top_w, _) = rects[rects.len() - 1];
            let top_pt = (top_x + top_w * rng.uniform(0.3, 0.7), top_y);
            cv.fill_dark(path, &Src::Rgb(fill_col));
            cv.stroke(path, &edge, 2.0 * s, 2.5, 0.7);
            record.push((layer, rects.clone()));

            if rng.random() < 0.2 {
                // antenna with a red light
                let (ax, ay) = top_pt;
                let ah = rng.uniform(0.03, 0.08) * h;
                cv.stroke(
                    |ctx| {
                        ctx.move_to(ax, ay);
                        ctx.line_to(ax, ay - ah);
                    },
                    &Src::Rgba(c.violet, 0.8),
                    1.5 * s,
                    2.5,
                    0.4,
                );
                let red = Src::Rgb(hexc("#ff3355"));
                cv.fill(
                    |ctx| ctx.arc(ax, ay - ah, 4.0 * s, 0.0, 2.0 * PI),
                    Some(&red),
                    Some(&red),
                );
            }

            // Windows below the roof; some buildings are much busier than others
            let busy = lit * rng.uniform(0.3, 1.8);
            for &(rx, ry, rw, rh) in &rects {
                let cols = py_floordiv(rw - gx, ww + gx) as i64;
                let rows = py_floordiv(rh - gy, wh + gy) as i64;
                if cols < 1 || rows < 1 {
                    continue;
                }
                let ox = rx + (rw - (cols as f64 * (ww + gx) - gx)) / 2.0;
                for row in 0..rows {
                    for col in 0..cols {
                        if rng.random() >= busy {
                            continue;
                        }
                        let colr = *rng.choice(&c.window_cols);
                        let a = win_a * rng.uniform(0.5, 1.0);
                        if wrng.random() > lights_on {
                            continue;
                        }
                        let wx = ox + col as f64 * (ww + gx);
                        let wy = ry + gy + row as f64 * (wh + gy);
                        for (ctx, aa) in [(cv.b, a), (cv.g, a * 0.6)] {
                            ctx.rectangle(wx, wy, ww, wh);
                            ctx.set_source_rgba(colr[0], colr[1], colr[2], aa);
                            ctx.fill().must();
                        }
                    }
                }
            }
            x += bw + rng.uniform(0.0, 0.012) * h;
        }
        if layer == 0 {
            super::fx::between_layers(sc, cv);
        }
    }
    record
}

/// Rounded, broken streaks of sunlight on the water below the sun.
pub(super) fn draw_sun_reflection(cv: &Canvas<'_>, rng: &mut Random, sc: &Scene) {
    let (h, horizon, sun_x, sun_r, s) = (sc.h, sc.horizon, sc.sun_x, sc.sun_r, sc.s);
    let n = 18;
    for k in 0..n {
        let t = f64::from(k) / f64::from(n - 1);
        let y = horizon + (h - horizon) * 0.8 * py_pow(t, 1.4) + 6.0 * s;
        let half = sun_r * lerp(0.9, 0.3, t) * rng.uniform(0.75, 1.1);
        let shift = sun_r * 0.08 * rng.uniform(-1.0, 1.0) * t;
        let hgt = lerp(4.0, 18.0, t) * s;
        let col = lerp_col(sc.cols.sun_mid, sc.cols.sun_bottom, t);
        let a = lerp(0.85, 0.05, py_pow(t, 0.8)) * sc.tod.as_ref().map_or(1.0, |t| t.sun_vis);
        if a < 0.004 {
            continue;
        }
        cv.stroke(
            |ctx| {
                ctx.move_to(sun_x - half + shift, y);
                ctx.line_to(sun_x + half + shift, y);
            },
            &Src::Rgba(col, a),
            hgt,
            1.6,
            0.8,
        );
    }
}
