//! Drawing on the two layers at once (synthgen's `Canvas`), plus the small
//! cairo helpers the drawing code shares.

use crate::pymath::Rgb;
use cairo::{Context, LineCap, LineJoin, LinearGradient, Pattern};

/// cairo calls only fail on out-of-memory or a broken context; both are bugs.
pub(crate) trait Must {
    fn must(self);
}

impl Must for Result<(), cairo::Error> {
    #[track_caller]
    fn must(self) {
        if let Err(e) = self {
            panic!("cairo: {e}");
        }
    }
}

/// What to paint with: `set_src` in synthgen.
#[derive(Clone, Debug)]
pub enum Src {
    Rgb(Rgb),
    Rgba(Rgb, f64),
    Pattern(Pattern),
}

impl Src {
    pub fn pattern(p: impl AsRef<Pattern>) -> Src {
        Src::Pattern(p.as_ref().clone())
    }
}

pub const BLACK: Src = Src::Rgb([0.0, 0.0, 0.0]);

pub fn set_src(ctx: &Context, src: &Src) {
    match src {
        Src::Rgb([r, g, b]) => ctx.set_source_rgb(*r, *g, *b),
        Src::Rgba([r, g, b], a) => ctx.set_source_rgba(*r, *g, *b, *a),
        Src::Pattern(p) => ctx.set_source(p).must(),
    }
}

/// Horizontal gradient across the full width through the given colours.
pub fn h_gradient(width: f64, cols: &[Rgb], alpha: f64) -> Src {
    let pat = LinearGradient::new(0.0, 0.0, width, 0.0);
    let n = cols.len() - 1;
    for (k, c) in cols.iter().enumerate() {
        pat.add_color_stop_rgba(k as f64 / n as f64, c[0], c[1], c[2], alpha);
    }
    Src::pattern(pat)
}

/// Vertical gradient; stops are (offset, colour, alpha).
pub fn v_gradient(y0: f64, y1: f64, stops: &[(f64, Rgb, f64)]) -> Src {
    let pat = LinearGradient::new(0.0, y0, 0.0, y1);
    for (off, c, a) in stops {
        pat.add_color_stop_rgba(*off, c[0], c[1], c[2], *a);
    }
    Src::pattern(pat)
}

/// Move to the first point and draw lines through the rest.
pub fn polyline(c: &Context, pts: &[(f64, f64)]) {
    c.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        c.line_to(p.0, p.1);
    }
}

/// Smooth Catmull-Rom curve through `pts` (as cubic Béziers).
pub fn spline(c: &Context, pts: &[(f64, f64)], start: bool) {
    if start {
        c.move_to(pts[0].0, pts[0].1);
    }
    let n = pts.len();
    for i in 0..n - 1 {
        let p0 = if i > 0 { pts[i - 1] } else { pts[i] };
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = if i + 2 < n { pts[i + 2] } else { pts[i + 1] };
        c.curve_to(
            p1.0 + (p2.0 - p0.0) / 6.0,
            p1.1 + (p2.1 - p0.1) / 6.0,
            p2.0 - (p3.0 - p1.0) / 6.0,
            p2.1 - (p3.1 - p1.1) / 6.0,
            p2.0,
            p2.1,
        );
    }
}

/// Draws everything twice: on the visible image and on the glow layer.
///
/// The glow layer starts black; bright things drawn on it bloom, and solid
/// objects are filled black on it so they block the glow behind them.
pub struct Canvas<'a> {
    pub b: &'a Context,
    pub g: &'a Context,
}

impl Canvas<'_> {
    /// `fill(path, src, glow=(0, 0, 0))`; `None` skips that layer.
    pub fn fill(&self, path: impl Fn(&Context), src: Option<&Src>, glow: Option<&Src>) {
        for (ctx, s) in [(self.b, src), (self.g, glow)] {
            let Some(s) = s else { continue };
            ctx.new_path();
            path(ctx);
            set_src(ctx, s);
            ctx.fill().must();
        }
    }

    /// `fill` with the default black glow.
    pub fn fill_dark(&self, path: impl Fn(&Context), src: &Src) {
        self.fill(path, Some(src), Some(&BLACK));
    }

    /// `stroke(path, src, width, glow_mult=2.5, glow_alpha=0.9)`.
    pub fn stroke(
        &self,
        path: impl Fn(&Context),
        src: &Src,
        width: f64,
        glow_mult: f64,
        glow_alpha: f64,
    ) {
        for (ctx, w, a) in [
            (self.b, width, 1.0),
            (self.g, width * glow_mult, glow_alpha),
        ] {
            if a <= 0.0 {
                continue;
            }
            ctx.new_path();
            path(ctx);
            ctx.set_line_width(w);
            ctx.set_line_join(LineJoin::Round);
            ctx.set_line_cap(LineCap::Round);
            if a >= 0.999 {
                set_src(ctx, src);
                ctx.stroke().must();
            } else {
                // Partial alpha: composite through a group clipped to the stroke
                let (x0, y0, x1, y1) = ctx.stroke_extents().expect("cairo stroke_extents");
                let path_copy = ctx.copy_path().expect("cairo copy_path");
                ctx.save().must();
                ctx.new_path();
                ctx.rectangle(x0, y0, x1 - x0, y1 - y0);
                ctx.clip();
                ctx.push_group();
                ctx.append_path(&path_copy);
                set_src(ctx, src);
                ctx.stroke().must();
                ctx.pop_group_to_source().must();
                ctx.paint_with_alpha(a).must();
                ctx.restore().must();
            }
        }
    }

    /// `stroke` with the default glow (2.5 times as wide, alpha 0.9).
    pub fn stroke_default(&self, path: impl Fn(&Context), src: &Src, width: f64) {
        self.stroke(path, src, width, 2.5, 0.9);
    }
}
