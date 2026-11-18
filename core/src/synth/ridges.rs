//! Theme "ridges": layered neon wireframe ridges.

use super::Scene;
use super::canvas::Must;
use crate::pymath::{hexc, lerp, lerp_col, py_pow, py_sum};
use crate::pyrandom::Random;
use cairo::{Context, LineJoin, LinearGradient};
use std::f64::consts::PI;

/// A smooth height field: h(x, row) built from a few sines, plus a valley.
struct Terrain {
    w: f64,
    sun_x: f64,
    waves: Vec<(f64, f64, f64, f64)>,
    peaks: Vec<(f64, f64, f64)>,
}

impl Terrain {
    fn new(rng: &mut Random, width: f64, sun_x: f64) -> Terrain {
        let waves = (0..5)
            .map(|k| {
                let k1 = f64::from(k + 1);
                let amp = rng.uniform(0.4, 1.0) / k1;
                let fx = rng.uniform(1.5, 3.5) * k1 * 2.0 * PI / width;
                let fr = rng.uniform(0.15, 0.45) * k1;
                let ph = rng.uniform(0.0, 2.0 * PI);
                (amp, fx, fr, ph)
            })
            .collect();
        // A few big "mountain" bumps away from the sun
        let mut peaks = Vec::new();
        while peaks.len() < 6 {
            let px = rng.uniform(0.0, width);
            if (px - sun_x).abs() > width * 0.12 {
                let spread = rng.uniform(0.04, 0.09) * width;
                let hgt = rng.uniform(0.8, 1.6);
                peaks.push((px, spread, hgt));
            }
        }
        Terrain {
            w: width,
            sun_x,
            waves,
            peaks,
        }
    }

    fn height(&self, x: f64, row: f64) -> f64 {
        let mut v = py_sum(
            self.waves
                .iter()
                .map(|&(a, fx, fr, ph)| a * (0.5 + 0.5 * (x * fx + row * fr + ph).sin())),
        );
        for &(px, spread, hgt) in &self.peaks {
            v += hgt * (-py_pow((x - px) / spread, 2.0)).exp();
        }
        // Flat valley in front of the sun so it stays visible
        let valley = 1.0 - 0.9 * (-py_pow((x - self.sun_x) / (self.w * 0.11), 2.0)).exp();
        v * valley
    }
}

/// Neon ridge lines, back to front; each one occludes what's behind.
pub(super) fn draw_ridges(b: &Context, g: &Context, rng: &mut Random, sc: &Scene, width_px: i32) {
    let (width, height, s, horizon) = (sc.w, sc.h, sc.s, sc.horizon);
    let cols = &sc.cols;
    let terrain = Terrain::new(rng, width, sc.sun_x);
    let rows = 38;
    let step = 4.max((6.0 * s) as i32);
    let xs: Vec<i32> = (-step..width_px + 2 * step)
        .step_by(step as usize)
        .collect();

    for i in 0..rows {
        let t = f64::from(i) / f64::from(rows - 1); // 0 = far, 1 = near
        let y0 = horizon + (height * 1.05 - horizon) * py_pow(t, 1.9);
        let amp = lerp(0.02, 0.22, py_pow(t, 1.2)) * height;
        let pts: Vec<(f64, f64)> = xs
            .iter()
            .map(|&x| {
                (
                    f64::from(x),
                    y0 - amp * terrain.height(f64::from(x), f64::from(i)),
                )
            })
            .collect();
        let path = |ctx: &Context| {
            ctx.move_to(pts[0].0, pts[0].1);
            for p in &pts[1..] {
                ctx.line_to(p.0, p.1);
            }
        };

        let line_w = lerp(1.2, 5.0, py_pow(t, 1.5)) * s;
        let line_alpha = lerp(0.35, 1.0, py_pow(t, 0.7));
        // Horizontal neon gradient, washed towards dim purple in the distance
        let line_grad = LinearGradient::new(0.0, 0.0, width, 0.0);
        let n = (cols.line_cols.len() - 1) as f64;
        for (k, col) in cols.line_cols.iter().enumerate() {
            let c = lerp_col(cols.line_dim, *col, py_pow(t, 0.6));
            line_grad.add_color_stop_rgb(k as f64 / n, c[0], c[1], c[2]);
        }

        let step_f = f64::from(step);
        for (ctx, fill_col, stroke_w, alpha) in [
            (
                b,
                lerp_col(hexc("#12031f"), cols.ground, t),
                line_w,
                line_alpha,
            ),
            (g, [0.0, 0.0, 0.0], line_w * 2.5, line_alpha * 0.9),
        ] {
            // Occluding fill under the line
            path(ctx);
            ctx.line_to(width + step_f, height + 10.0);
            ctx.line_to(-step_f, height + 10.0);
            ctx.close_path();
            ctx.set_source_rgb(fill_col[0], fill_col[1], fill_col[2]);
            ctx.fill().must();
            // The neon line itself
            ctx.push_group();
            path(ctx);
            ctx.set_line_width(stroke_w);
            ctx.set_line_join(LineJoin::Round);
            ctx.set_source(&line_grad).must();
            ctx.stroke().must();
            ctx.pop_group_to_source().must();
            ctx.paint_with_alpha(alpha).must();
        }
    }
}
