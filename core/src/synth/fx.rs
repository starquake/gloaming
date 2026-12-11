//! The optional extras (`--fx`): ported from the Python script
//! `synthfx.py`.
//!
//! Every extra uses its own random numbers (`seed * 7919 + salt`), so
//! switching one on never changes the landscape, and they sit in the same
//! place at every hour of the day (only their brightness follows the clock).

use super::canvas::{Canvas, Must, Src, h_gradient, polyline, v_gradient};
use super::ground::{Building, Floor};
use super::{Scene, Theme};
use crate::pil::{self, Image, Resample};
use crate::pymath::{Rgb, hexc, lerp, lerp_col, py_pow, smoothstep};
use crate::pyrandom::Random;
use cairo::{Context, FillRule, LineCap, LinearGradient, Matrix, RadialGradient};
use std::f64::consts::PI;

/// One extra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fx {
    /// Glossy road: the sun, the neon edges and the taillights reflect in it.
    Wet,
    /// Depth: the far skyline fades into mist and the horizon glows.
    Haze,
    /// Warm bands of colour above the horizon and thin streaky clouds.
    Sky,
    /// Palm silhouettes along the road and at the sides.
    Palms,
    /// Neon signs on the buildings and streetlights along the road.
    City,
    /// A few bright stars with a glint, and a shooting star at night.
    Stars,
    /// A wireframe mountain range behind the city.
    Mountain,
    /// Scanlines, darker corners and a slight colour fringe.
    Retro,
    /// Colour grade: teal in the shadows against the magenta.
    Teal,
}

impl Fx {
    /// Every extra, in the order the names are listed.
    pub const ALL: [Fx; 9] = [
        Fx::Wet,
        Fx::Haze,
        Fx::Sky,
        Fx::Palms,
        Fx::City,
        Fx::Stars,
        Fx::Mountain,
        Fx::Retro,
        Fx::Teal,
    ];

    /// The name `--fx` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Fx::Wet => "wet",
            Fx::Haze => "haze",
            Fx::Sky => "sky",
            Fx::Palms => "palms",
            Fx::City => "city",
            Fx::Stars => "stars",
            Fx::Mountain => "mountain",
            Fx::Retro => "retro",
            Fx::Teal => "teal",
        }
    }

    /// The extra called `name` (see [`Fx::name`]).
    pub fn from_name(name: &str) -> Option<Fx> {
        Fx::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// A set of extras.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FxSet(u16);

impl FxSet {
    /// No extras.
    pub const NONE: FxSet = FxSet(0);
    /// Every extra.
    pub const ALL: FxSet = FxSet((1 << Fx::ALL.len()) - 1);

    /// Whether `fx` is in the set.
    pub fn contains(self, fx: Fx) -> bool {
        self.0 & (1 << fx as u16) != 0
    }

    /// The set with `fx` added.
    #[must_use]
    pub fn with(self, fx: Fx) -> FxSet {
        FxSet(self.0 | (1 << fx as u16))
    }

    /// The set with `fx` taken out.
    #[must_use]
    pub fn without(self, fx: Fx) -> FxSet {
        FxSet(self.0 & !(1 << fx as u16))
    }

    /// Whether no extra is in the set.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The extras in the set, in the order of [`Fx::ALL`].
    pub fn iter(self) -> impl Iterator<Item = Fx> {
        Fx::ALL.into_iter().filter(move |&f| self.contains(f))
    }

    /// `--fx` syntax: comma-separated names, or `all`.
    ///
    /// # Errors
    ///
    /// [`UnknownFx`] with the names that are not extras.
    pub fn parse(text: &str) -> Result<FxSet, UnknownFx> {
        let wanted: Vec<&str> = text
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        if wanted.contains(&"all") {
            return Ok(FxSet::ALL);
        }
        let unknown: Vec<&str> = wanted
            .iter()
            .copied()
            .filter(|n| Fx::from_name(n).is_none())
            .collect();
        if !unknown.is_empty() {
            return Err(UnknownFx(unknown.into_iter().map(String::from).collect()));
        }
        Ok(wanted
            .into_iter()
            .filter_map(Fx::from_name)
            .fold(FxSet::NONE, FxSet::with))
    }
}

/// Names given to [`FxSet::parse`] that are not extras.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownFx(pub Vec<String>);

impl std::fmt::Display for UnknownFx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&str> = Fx::ALL.iter().map(|f| f.name()).collect();
        write!(
            f,
            "--fx: unknown {}; choose from {} or all",
            self.0.join(", "),
            names.join(", ")
        )
    }
}

impl std::error::Error for UnknownFx {}

/// Where synthcar puts the car (`CAR_AT`).
pub(super) const CAR_DISTANCE: f64 = 1.6;
pub(super) const CAR_LANE: f64 = 0.40;
pub(super) const CAR_WIDTH: f64 = 0.62;

fn rng(sc: &Scene, salt: i64) -> Random {
    Random::new(i128::from(sc.seed) * 7919 + i128::from(salt))
}

/// 0 by day .. 1 when the stars are out: how much artificial light is on.
fn night(sc: &Scene) -> f64 {
    sc.tod
        .as_ref()
        .map_or(1.0, |t| smoothstep(0.0, 0.5, t.stars))
}

fn hazef(sc: &Scene) -> f64 {
    sc.tod
        .as_ref()
        .map_or(1.0, |t| 1.3f64.min(0.4f64.max(t.haze / 0.30)))
}

fn sunvis(sc: &Scene) -> f64 {
    sc.tod.as_ref().map_or(1.0, |t| t.sun_vis)
}

fn rgba(c: Rgb, a: f64) -> Src {
    Src::Rgba(c, a)
}

// --- Sky ---------------------------------------------------------------------

/// Right after the sky gradient: colour bands, bright stars, shooting star.
pub(super) fn sky(sc: &Scene, b: &Context, g: &Context) {
    let (w, h, hz, s) = (sc.w, sc.h, sc.horizon, sc.s);
    let c = &sc.cols;
    if sc.fx.contains(Fx::Sky) {
        let k = hazef(sc);
        b.rectangle(0.0, hz - 0.32 * h, w, 0.32 * h);
        super::canvas::set_src(
            b,
            &v_gradient(
                hz - 0.32 * h,
                hz,
                &[
                    (0.0, c.haze, 0.0),
                    (0.55, c.haze, 0.10 * k),
                    (1.0, c.sun_mid, 0.26 * k),
                ],
            ),
        );
        b.fill().must();
    }
    if sc.fx.contains(Fx::Stars) {
        let st = sc.tod.as_ref().map_or(1.0, |t| t.stars);
        let mut rng = rng(sc, 101);
        for _ in 0..(22.0 * w / 7680.0) as i64 + 4 {
            let x = rng.uniform(0.0, w);
            let y = rng.uniform(0.03, 0.55) * hz;
            let r = rng.uniform(12.0, 26.0) * s;
            let a = rng.uniform(0.5, 0.95) * st;
            if a < 0.03 {
                continue;
            }
            for (ctx, k) in [(b, 1.0), (g, 0.6)] {
                for (dx, dy) in [(1.0, 0.0), (0.0, 1.0)] {
                    let pat = LinearGradient::new(x - r * dx, y - r * dy, x + r * dx, y + r * dy);
                    pat.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.0);
                    pat.add_color_stop_rgba(0.5, 1.0, 1.0, 1.0, a * k);
                    pat.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
                    ctx.set_source(&pat).must();
                    ctx.set_line_width(1.6 * s);
                    ctx.move_to(x - r * dx, y - r * dy);
                    ctx.line_to(x + r * dx, y + r * dy);
                    ctx.stroke().must();
                }
                ctx.set_source_rgba(1.0, 1.0, 1.0, a * k);
                ctx.arc(x, y, 2.4 * s, 0.0, 2.0 * PI);
                ctx.fill().must();
            }
        }
        // A shooting star: in the classic picture, and in the 23:00 and 03:00 frames
        let hour = sc.tod.as_ref().map(|t| t.hour);
        let spot = match hour {
            None => Some((0.33, 0.08)),
            Some(hr) if (hr - 23.0).abs() < 0.05 => Some((0.33, 0.08)),
            Some(hr) if (hr - 3.0).abs() < 0.05 => Some((0.10, 0.16)),
            _ => None,
        };
        if let Some((sx, sy)) = spot
            && st > 0.5
        {
            let (x0, y0, length) = (sx * w, sy * h, 0.11 * h);
            let (x1, y1) = (x0 + length, y0 + 0.32 * length);
            for (ctx, k) in [(b, 1.0), (g, 0.7)] {
                let pat = LinearGradient::new(x0, y0, x1, y1);
                pat.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.0);
                pat.add_color_stop_rgba(1.0, 1.0, 0.95, 1.0, 0.9 * st * k);
                ctx.set_source(&pat).must();
                ctx.set_line_width(3.0 * s);
                ctx.set_line_cap(LineCap::Round);
                ctx.move_to(x0, y0);
                ctx.line_to(x1, y1);
                ctx.stroke().must();
            }
        }
    }
}

/// In front of the sun, behind the city: mountains and clouds.
pub(super) fn after_sun(sc: &Scene, b: &Context, g: &Context) {
    let (w, h, hz, s, sun_x, sun_r) = (sc.w, sc.h, sc.horizon, sc.s, sc.sun_x, sc.sun_r);
    let c = &sc.cols;
    let cv = Canvas { b, g };

    if sc.fx.contains(Fx::Mountain) && matches!(sc.theme, Theme::City | Theme::Drive) {
        let mut rng = rng(sc, 303);
        let mut pts = Vec::new();
        let mut x = -0.1 * h;
        let mut i = 0;
        while x < w + 0.3 * h {
            let gap = smoothstep(0.08, 0.24, (x - sun_x).abs() / w); // leave the sun free
            let hgt = rng.uniform(0.5, 1.0) * 0.40 * h * gap * if i % 2 == 1 { 1.0 } else { 0.5 };
            pts.push((x, hz - hgt));
            x += rng.uniform(0.13, 0.26) * h;
            i += 1;
        }
        cv.fill_dark(
            |ctx| {
                ctx.move_to(pts[0].0, hz);
                for p in &pts {
                    ctx.line_to(p.0, p.1);
                }
                ctx.line_to(pts[pts.len() - 1].0, hz);
                ctx.close_path();
            },
            &v_gradient(
                hz - 0.40 * h,
                hz,
                &[(0.0, hexc("#1c0c3e"), 1.0), (1.0, hexc("#0b0420"), 1.0)],
            ),
        );
        cv.stroke(
            |ctx| {
                for k in 1..pts.len() - 1 {
                    let (px, py) = pts[k];
                    for bx in [(pts[k - 1].0 + px) / 2.0, px, (px + pts[k + 1].0) / 2.0] {
                        ctx.move_to(px, py);
                        ctx.line_to(bx, hz);
                    }
                }
                ctx.move_to(pts[0].0, hz - (hz - pts[0].1) * 0.5); // a contour halfway up
                for &(px, py) in &pts[1..] {
                    ctx.line_to(px, hz - (hz - py) * 0.5);
                }
            },
            &h_gradient(w, &c.line_cols, 0.38),
            1.6 * s,
            2.5,
            0.35,
        );
        cv.stroke(
            |ctx| polyline(ctx, &pts),
            &h_gradient(w, &c.line_cols, 0.6),
            2.4 * s,
            2.5,
            0.5,
        );
    }

    if sc.fx.contains(Fx::Sky) {
        let mut rng = rng(sc, 202);
        let sunh = sc.tod.as_ref().map_or(0.35, |t| t.sun);
        let lit = smoothstep(-1.3, 0.2, sunh); // 0 at night .. 1 with the sun up
        let pale = 0.6 * smoothstep(0.4, 0.75, sunh); // whiter under a high sun
        let night = hexc("#1c1238");
        let low = lerp_col(
            lerp_col(night, lerp_col(c.haze, c.sun_mid, 0.55), lit),
            [1.0, 0.9, 0.95],
            pale,
        );
        let top = lerp_col(
            lerp_col(
                hexc("#140c2a"),
                lerp_col(hexc("#3a1560"), c.haze, 0.35),
                lit,
            ),
            [0.85, 0.8, 0.95],
            pale,
        );
        let alpha = lerp(0.30, 0.62, lit);
        for i in 0..10 {
            let (cx, cy) = if i < 3 {
                // three of them cross the sun
                let cx = sun_x + rng.uniform(-1.5, 1.5) * sun_r;
                let cy = hz - rng.uniform(0.15, 0.95) * sun_r;
                (cx, cy)
            } else {
                let cx = rng.uniform(0.0, w);
                let cy = hz - rng.uniform(0.12, 0.40) * h;
                (cx, cy)
            };
            let length = rng.uniform(0.30, 0.85) * h * if i < 3 { 0.6 } else { 1.0 };
            let n = rng.randint(2, 4);
            let t = rng.uniform(0.007, 0.013) * h;
            let mut bars = Vec::new();
            for j in 0..n {
                let bl = length * rng.uniform(0.45, 1.0);
                bars.push((
                    cx - bl / 2.0 + rng.uniform(-0.2, 0.2) * length,
                    cy + j as f64 * t * 1.25,
                    bl,
                ));
            }
            cv.fill(
                |ctx| {
                    for &(bx, by, bl) in &bars {
                        ctx.new_sub_path();
                        ctx.arc(
                            bx + bl - t / 2.0,
                            by + t / 2.0,
                            t / 2.0,
                            -PI / 2.0,
                            PI / 2.0,
                        );
                        ctx.arc(bx + t / 2.0, by + t / 2.0, t / 2.0, PI / 2.0, 1.5 * PI);
                        ctx.close_path();
                    }
                },
                Some(&v_gradient(
                    cy,
                    cy + n as f64 * t * 1.25,
                    &[(0.0, top, alpha), (1.0, low, alpha)],
                )),
                Some(&rgba([0.0, 0.0, 0.0], 0.55)),
            );
        }
    }
}

// --- City ----------------------------------------------------------------------

/// Between the far and the near skyline: a veil of mist over the far one.
pub(super) fn between_layers(sc: &Scene, cv: &Canvas<'_>) {
    if !sc.fx.contains(Fx::Haze) {
        return;
    }
    let (w, h, hz) = (sc.w, sc.h, sc.horizon);
    let veil = lerp_col(sc.cols.sky[3].1, sc.cols.haze, 0.35);
    cv.fill(
        |ctx| ctx.rectangle(0.0, hz - 0.40 * h, w, 0.40 * h),
        Some(&v_gradient(
            hz - 0.40 * h,
            hz,
            &[(0.0, veil, 0.0), (0.5, veil, 0.22), (1.0, veil, 0.46)],
        )),
        Some(&rgba([0.0, 0.0, 0.0], 0.3)),
    );
}

/// On the finished skyline: neon signs, and a glow hugging the horizon.
pub(super) fn after_city(sc: &Scene, cv: &Canvas<'_>, records: &[Building]) {
    let (w, h, hz, s) = (sc.w, sc.h, sc.horizon, sc.s);
    let c = &sc.cols;
    if sc.fx.contains(Fx::City) && !records.is_empty() {
        let mut rng = rng(sc, 404);
        let bright = lerp(0.3, 1.0, night(sc));
        let colours = [c.pink, c.cyan, [1.0, 0.8, 0.3], c.violet];
        let dark = Src::Rgb(hexc("#0a0316"));
        for (layer, rects) in records {
            if *layer != 1 {
                continue;
            }
            let roll = rng.random();
            let kind = rng.randrange(3);
            let col = *rng.choice(&colours);
            let (rx, ry, rw, rh) = rects[0];
            if roll > 0.4 || rw < 0.055 * h || rh < 0.06 * h {
                continue;
            }
            let (src, glow) = (rgba(col, bright), rgba(col, bright * 0.9));
            match kind {
                0 => {
                    // billboard on the roof
                    let (tx, ty, tw, _) = rects[rects.len() - 1];
                    let (bw, bh) = (tw * 0.75, 0.022 * h);
                    let (x0, y0) = (tx + (tw - bw) / 2.0, ty - bh - 0.009 * h);
                    cv.stroke(
                        |ctx| {
                            ctx.move_to(x0 + bw * 0.2, ty);
                            ctx.line_to(x0 + bw * 0.2, y0 + bh);
                            ctx.move_to(x0 + bw * 0.8, ty);
                            ctx.line_to(x0 + bw * 0.8, y0 + bh);
                        },
                        &rgba(c.violet, 0.7),
                        1.5 * s,
                        2.5,
                        0.2,
                    );
                    cv.fill_dark(|ctx| ctx.rectangle(x0, y0, bw, bh), &dark);
                    cv.stroke(|ctx| ctx.rectangle(x0, y0, bw, bh), &src, 2.0 * s, 2.5, 0.8);
                    let n = 4;
                    for k in 0..n {
                        let lw = bw / (f64::from(n) * 1.6);
                        cv.fill(
                            |ctx| {
                                ctx.rectangle(
                                    x0 + bw * (f64::from(k) + 0.5) / f64::from(n) - lw / 2.0,
                                    y0 + bh * 0.3,
                                    lw,
                                    bh * 0.4,
                                );
                            },
                            Some(&src),
                            Some(&glow),
                        );
                    }
                }
                1 => {
                    // vertical sign down the side
                    let (sw, sh) = (0.011 * h, (0.55 * rh).min(0.075 * h));
                    let (x0, y0) = (rx + rw - sw - 0.006 * h, ry + 0.012 * h);
                    cv.fill_dark(|ctx| ctx.rectangle(x0, y0, sw, sh), &dark);
                    cv.stroke(|ctx| ctx.rectangle(x0, y0, sw, sh), &src, 1.8 * s, 2.5, 0.8);
                    for k in 0..4 {
                        cv.fill(
                            |ctx| {
                                ctx.rectangle(
                                    x0 + sw * 0.25,
                                    y0 + sh * (f64::from(k) + 0.3) / 4.0,
                                    sw * 0.5,
                                    sh * 0.1,
                                );
                            },
                            Some(&src),
                            Some(&glow),
                        );
                    }
                }
                _ => {
                    // light strip under the roof line
                    let y0 = ry + 0.012 * h;
                    cv.stroke(
                        |ctx| {
                            ctx.move_to(rx + rw * 0.12, y0);
                            ctx.line_to(rx + rw * 0.88, y0);
                        },
                        &src,
                        3.0 * s,
                        3.0,
                        0.9,
                    );
                }
            }
        }
    }
    if sc.fx.contains(Fx::Haze) {
        let k = hazef(sc);
        let band = v_gradient(
            hz - 0.11 * h,
            hz,
            &[(0.0, c.haze, 0.0), (1.0, c.haze, 0.42 * k)],
        );
        let glow = v_gradient(
            hz - 0.11 * h,
            hz,
            &[(0.0, c.haze, 0.0), (1.0, c.haze, 0.2 * k)],
        );
        cv.fill(
            |ctx| ctx.rectangle(0.0, hz - 0.11 * h, w, 0.11 * h),
            Some(&band),
            Some(&glow),
        );
    }
}

// --- Ground --------------------------------------------------------------------

/// The two edges of the road, in screen coordinates.
type RoadEdges = (Vec<(f64, f64)>, Vec<(f64, f64)>);

/// The outline of the road surface, `inset` narrower on each side.
fn road_path(fl: &Floor, inset: f64) -> RoadEdges {
    let mut zs = Vec::new();
    let mut z = 0.62;
    while z < 40.0 {
        zs.push(z);
        z *= 1.07;
    }
    let rw = fl.corridor - inset;
    let left = zs
        .iter()
        .map(|&z| fl.proj_at(fl.xr(z) - rw, z, 0.0))
        .collect();
    let right = zs
        .iter()
        .map(|&z| fl.proj_at(fl.xr(z) + rw, z, 0.0))
        .collect();
    (left, right)
}

fn trace_road(ctx: &Context, road: &RoadEdges) {
    polyline(ctx, &road.0);
    for p in road.1.iter().rev() {
        ctx.line_to(p.0, p.1);
    }
    ctx.close_path();
}

/// On the finished floor, behind the car: mist, wet road, streetlights.
pub(super) fn ground(sc: &Scene, cv: &Canvas<'_>, fl: &Floor) {
    let (w, h, hz, s, sun_x, sun_r) = (sc.w, sc.h, sc.horizon, sc.s, sc.sun_x, sc.sun_r);
    let c = &sc.cols;
    let has_road = fl.corridor > 0.0;

    if sc.fx.contains(Fx::Haze) {
        let col = lerp_col(c.sky[3].1, c.haze, 0.5);
        cv.fill(
            |ctx| ctx.rectangle(0.0, hz, w, 0.06 * h),
            Some(&v_gradient(
                hz,
                hz + 0.06 * h,
                &[(0.0, col, 0.38 * hazef(sc)), (1.0, col, 0.0)],
            )),
            None,
        );
    }

    if sc.fx.contains(Fx::Wet) && has_road {
        let sv = sunvis(sc);
        let sheen = lerp_col(c.sky[3].1, c.haze, 0.3);
        let sun_col = lerp_col(c.sun_mid, c.sun_bottom, 0.4);
        let hw = 0.6 * sun_r;
        let mut rng = rng(sc, 606);
        let ripples: Vec<(f64, f64, f64, f64)> = (0..18)
            .map(|_| {
                let t = py_pow(rng.uniform(0.02, 0.75), 1.3);
                let wide = rng.uniform(0.3, 0.9);
                let thick = rng.uniform(2.5, 6.0);
                let shift = rng.uniform(-0.2, 0.2);
                (t, wide, thick, shift)
            })
            .collect();
        let (road, inner1, inner2) = (road_path(fl, 0.0), road_path(fl, 0.14), road_path(fl, 0.36));
        for (ctx, k, is_base) in [(cv.b, 1.0, true), (cv.g, 0.6, false)] {
            ctx.save().must();
            ctx.new_path();
            trace_road(ctx, &road);
            ctx.clip();
            if is_base {
                // the sky's sheen on the asphalt
                super::canvas::set_src(
                    ctx,
                    &v_gradient(
                        hz,
                        h,
                        &[(0.0, sheen, 0.28), (0.5, sheen, 0.10), (1.0, sheen, 0.03)],
                    ),
                );
                ctx.paint().must();
            }
            if sv > 0.01 {
                // a column of sunlight down the road, broken into ripples
                let across = LinearGradient::new(sun_x - hw, 0.0, sun_x + hw, 0.0);
                across.add_color_stop_rgba(0.0, sun_col[0], sun_col[1], sun_col[2], 0.0);
                across.add_color_stop_rgba(0.5, sun_col[0], sun_col[1], sun_col[2], 1.0);
                across.add_color_stop_rgba(1.0, sun_col[0], sun_col[1], sun_col[2], 0.0);
                let down = LinearGradient::new(0.0, hz, 0.0, hz + 0.8 * (h - hz));
                down.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.6 * sv * k);
                down.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.0);
                ctx.set_source(&across).must();
                ctx.mask(&down).must();
                let sb = c.sun_bottom;
                for &(t, wide, thick, shift) in &ripples {
                    ctx.rectangle(
                        sun_x - hw * wide + shift * hw,
                        hz + (h - hz) * t,
                        2.0 * hw * wide,
                        thick * s,
                    );
                    ctx.set_source_rgba(sb[0], sb[1], sb[2], 0.3 * sv * k * (1.0 - t));
                    ctx.fill().must();
                }
            }
            // The neon edges mirrored into the road
            ctx.set_fill_rule(FillRule::EvenOdd);
            for (inner, a) in [(&inner1, 0.20), (&inner2, 0.11)] {
                ctx.new_path();
                trace_road(ctx, &road);
                trace_road(ctx, inner);
                super::canvas::set_src(
                    ctx,
                    &v_gradient(
                        hz,
                        h,
                        &[
                            (0.0, c.violet, 0.0),
                            (0.12, c.violet, a * 0.5 * k),
                            (1.0, c.cyan, a * k),
                        ],
                    ),
                );
                ctx.fill().must();
            }
            ctx.set_fill_rule(FillRule::Winding);
            if sc.car {
                // long red streaks under the taillights
                let (d, cw) = (CAR_DISTANCE, CAR_WIDTH);
                let (cx, by) = fl.proj_at(fl.xr(d) + CAR_LANE, d, 0.0);
                let u = cw * fl.f / d;
                let red = [1.0, 0.15, 0.3];
                for sx in [-1.0, 1.0] {
                    let (x, half) = (cx + sx * 0.29 * u, 0.2 * u);
                    let across = LinearGradient::new(x - half, 0.0, x + half, 0.0);
                    across.add_color_stop_rgba(0.0, red[0], red[1], red[2], 0.0);
                    across.add_color_stop_rgba(0.5, red[0], red[1], red[2], 1.0);
                    across.add_color_stop_rgba(1.0, red[0], red[1], red[2], 0.0);
                    let down = LinearGradient::new(0.0, by, 0.0, by + 1.3 * u);
                    down.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.6 * k);
                    down.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.0);
                    ctx.set_source(&across).must();
                    ctx.mask(&down).must();
                }
            }
            ctx.restore().must();
        }
    }

    if sc.fx.contains(Fx::City) && has_road {
        let on = night(sc);
        let warm = [1.0, 0.86, 0.62];
        for z in [25.0, 16.0, 10.5, 7.0, 4.8, 3.3, 2.3] {
            let x = fl.xr(z) - (fl.corridor + 0.22);
            let ppu = fl.f / z;
            let (foot, top, lamp) = (
                fl.proj_at(x, z, 0.0),
                fl.proj_at(x, z, 1.26),
                fl.proj_at(x + 0.45, z, 1.33),
            );
            if on > 0.02 {
                // pool of light on the road
                let (px, py) = fl.proj_at(x + 0.65, z, 0.0);
                let (rx, ry) = (
                    0.6 * ppu,
                    (2.0 * s).max(fl.f * (1.0 / (z - 0.35) - 1.0 / (z + 0.35)) / 2.0),
                );
                let pool = RadialGradient::new(0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
                pool.set_matrix(Matrix::new(
                    1.0 / rx,
                    0.0,
                    0.0,
                    1.0 / ry,
                    -px / rx,
                    -py / ry,
                ));
                pool.add_color_stop_rgba(0.0, warm[0], warm[1], warm[2], 0.22 * on);
                pool.add_color_stop_rgba(1.0, warm[0], warm[1], warm[2], 0.0);
                let pool = Src::pattern(pool);
                cv.fill(
                    |ctx| ctx.rectangle(px - rx, py - ry, 2.0 * rx, 2.0 * ry),
                    Some(&pool),
                    Some(&pool),
                );
            }
            let width = (1.3 * s).max(0.03 * ppu);
            cv.stroke(
                |ctx| {
                    ctx.move_to(foot.0, foot.1);
                    ctx.line_to(top.0, top.1);
                    ctx.curve_to(
                        top.0,
                        top.1 - 0.06 * ppu,
                        lamp.0 - 0.2 * ppu,
                        lamp.1,
                        lamp.0,
                        lamp.1,
                    );
                },
                &Src::Rgb(hexc("#1b1030")),
                width,
                1.0,
                1.0,
            );
            if on > 0.02 {
                let r = (1.6 * s).max(0.045 * ppu);
                let halo = RadialGradient::new(lamp.0, lamp.1, 0.0, lamp.0, lamp.1, 9.0 * r);
                halo.add_color_stop_rgba(0.0, warm[0], warm[1], warm[2], 0.30 * on);
                halo.add_color_stop_rgba(1.0, warm[0], warm[1], warm[2], 0.0);
                cv.fill(
                    |ctx| ctx.arc(lamp.0, lamp.1, 9.0 * r, 0.0, 2.0 * PI),
                    Some(&Src::pattern(halo)),
                    None,
                );
                let light = rgba(warm, on);
                cv.fill(
                    |ctx| ctx.arc(lamp.0, lamp.1, r, 0.0, 2.0 * PI),
                    Some(&light),
                    Some(&light),
                );
            }
        }
    }
}

// --- Foreground --------------------------------------------------------------------

/// One palm silhouette standing at (bx, by); ppu = pixels per world unit there.
fn palm(sc: &Scene, cv: &Canvas<'_>, rng: &mut Random, bx: f64, by: f64, ppu: f64) {
    let s = sc.s;
    let h = rng.uniform(1.75, 2.35) * ppu;
    let lean = rng.uniform(-0.16, 0.16);
    let (tx, ty) = (bx + lean * h, by - h);
    let (qx, qy) = (bx + lean * h * 0.15, by - h * 0.55); // control point: a gentle bend
    let dark = Src::Rgb(hexc("#07030d"));

    let at = |t: f64| {
        (
            py_pow(1.0 - t, 2.0) * bx + 2.0 * t * (1.0 - t) * qx + t * t * tx,
            py_pow(1.0 - t, 2.0) * by + 2.0 * t * (1.0 - t) * qy + t * t * ty,
        )
    };
    let steps: Vec<(f64, f64)> = (0..13).map(|k| at(f64::from(k) / 12.0)).collect();
    let widths: Vec<f64> = (0..13)
        .map(|k| lerp(0.085, 0.04, f64::from(k) / 12.0) * ppu)
        .collect();

    cv.fill_dark(
        |ctx| {
            ctx.move_to(steps[0].0 - widths[0] / 2.0, steps[0].1);
            for (&(x, y), &wd) in steps[1..].iter().zip(&widths[1..]) {
                ctx.line_to(x - wd / 2.0, y);
            }
            for (&(x, y), &wd) in steps.iter().rev().zip(widths.iter().rev()) {
                ctx.line_to(x + wd / 2.0, y);
            }
            ctx.close_path();
        },
        &dark,
    );
    let rim = lerp_col(sc.cols.violet, sc.cols.pink, 0.5);
    cv.stroke(
        |ctx| {
            ctx.move_to(steps[0].0 + widths[0] / 2.0, steps[0].1);
            for (&(x, y), &wd) in steps[1..].iter().zip(&widths[1..]) {
                ctx.line_to(x + wd / 2.0, y);
            }
        },
        &rgba(rim, 0.4),
        1.0f64.max(1.3 * s),
        2.5,
        0.15,
    );

    let n = 10;
    let mut spines = Vec::new();
    let mut leaflets = Vec::new();
    for i in 0..n {
        let deg = lerp(-35.0, 215.0, f64::from(i) / f64::from(n - 1)) + rng.uniform(-8.0, 8.0);
        let a = deg * (PI / 180.0); // math.radians
        let l = 0.62 * ppu * rng.uniform(0.85, 1.12);
        let ex = tx + l * a.cos();
        let ey = ty - l * a.sin() + 0.5 * l * (1.0 - 0.6 * a.sin().abs()); // droop
        let (cxp, cyp) = (tx + 0.55 * l * a.cos(), ty - 0.55 * l * a.sin() - 0.22 * l);
        spines.push((cxp, cyp, ex, ey));
        for k in 1..15 {
            let t = f64::from(k) / 15.0;
            let px = py_pow(1.0 - t, 2.0) * tx + 2.0 * t * (1.0 - t) * cxp + t * t * ex;
            let py = py_pow(1.0 - t, 2.0) * ty + 2.0 * t * (1.0 - t) * cyp + t * t * ey;
            let ll = 0.2 * l * py_pow((PI * t).sin(), 0.6);
            let lean_x = 0.35 * ll * if a.cos() >= 0.0 { 1.0 } else { -1.0 };
            leaflets.push((px, py, px + lean_x, py + ll));
        }
    }
    cv.stroke(
        |ctx| {
            for &(cxp, cyp, ex, ey) in &spines {
                ctx.move_to(tx, ty);
                ctx.curve_to(
                    tx + (cxp - tx) * 2.0 / 3.0,
                    ty + (cyp - ty) * 2.0 / 3.0,
                    ex + (cxp - ex) * 2.0 / 3.0,
                    ey + (cyp - ey) * 2.0 / 3.0,
                    ex,
                    ey,
                );
            }
        },
        &dark,
        (1.2 * s).max(0.035 * ppu),
        1.0,
        1.0,
    );
    cv.stroke(
        |ctx| {
            for &(x0, y0, x1, y1) in &leaflets {
                ctx.move_to(x0, y0);
                ctx.line_to(x1, y1);
            }
        },
        &dark,
        (1.0 * s).max(0.022 * ppu),
        1.0,
        1.0,
    );
    cv.fill_dark(|ctx| ctx.arc(tx, ty, 0.06 * ppu, 0.0, 2.0 * PI), &dark);
}

/// In front of everything: palm silhouettes.
pub(super) fn front(sc: &Scene, cv: &Canvas<'_>, fl: &Floor) {
    if !sc.fx.contains(Fx::Palms) || fl.corridor <= 0.0 {
        return;
    }
    let w = sc.w;
    let mut rng = rng(sc, 505);
    let mut spots: Vec<(f64, f64)> = [
        (11.0, 0.6),
        (7.0, 0.75),
        (4.6, 0.6),
        (3.0, 0.8),
        (2.05, 0.7),
    ]
    .iter()
    .map(|&(z, off)| (fl.xr(z) + fl.corridor + off, z))
    .collect();
    // Groups at the far left and right, clear of the seam between the screens
    for (frac, z) in [(0.30, 2.6), (0.105, 2.0), (0.17, 1.45), (0.965, 1.5)] {
        spots.push(((frac * w - fl.vp) * z / fl.f, z));
    }
    spots.sort_by(|a, b| (-a.1).partial_cmp(&-b.1).expect("palm depth")); // far ones first (stable)
    for (x, z) in spots {
        let (bx, by) = fl.proj(x, z);
        palm(sc, cv, &mut rng, bx, by, fl.f / z);
    }
}

// --- Finish ----------------------------------------------------------------------

/// On the finished picture: colour grade, colour fringe, scanlines, vignette.
pub(super) fn post(fx: FxSet, w: u32, h: u32, img: Image) -> Image {
    let s = f64::from(h) / 2160.0;
    let mut img = img;
    if fx.contains(Fx::Teal) {
        let bands = pil::split(&img);
        let lift = |amount: f64| {
            move |v: u8| {
                255f64
                    .min(f64::from(v) + amount * py_pow(1.0 - f64::from(v) / 255.0, 2.0))
                    .trunc()
            }
        };
        let r = pil::point(&bands[0], |v| {
            (f64::from(v) * (0.90 + 0.10 * f64::from(v) / 255.0)).trunc()
        });
        img = pil::merge(
            "RGB",
            &[
                r,
                pil::point(&bands[1], lift(9.0)),
                pil::point(&bands[2], lift(15.0)),
            ],
        );
    }
    if fx.contains(Fx::Retro) {
        let shift = 1.0f64.max((2.0 * s).round_ties_even()) as i32;
        // Red right, blue left; the uncovered edge columns repeat the band's
        // own edge (no wrap-around, which put red dots on the left edge).
        let bands = pil::split(&img);
        img = pil::merge(
            "RGB",
            &[
                pil::shift_x(&bands[0], shift),
                bands[1].clone(),
                pil::shift_x(&bands[2], -shift),
            ],
        );
        // Vignette and scanlines in one multiply
        let vig = pil::resize(&pil::radial_gradient(), w, h, Resample::Bilinear);
        let vig = pil::point(&vig, |v| {
            (255.0 * (1.0 - 0.28 * py_pow(f64::from(v) / 255.0, 2.0))).trunc()
        });
        let pitch = 2.0f64.max((4.0 * s).round_ties_even()) as u32;
        let lines: Vec<u8> = (0..h)
            .map(|y| if y % pitch == pitch - 1 { 222 } else { 255 })
            .collect();
        let mult = pil::multiply(
            &vig,
            &pil::resize(&pil::from_l(1, h, &lines), w, h, Resample::Nearest),
        );
        img = pil::multiply(
            &img,
            &pil::merge("RGB", &[mult.clone(), mult.clone(), mult]),
        );
    }
    img
}
