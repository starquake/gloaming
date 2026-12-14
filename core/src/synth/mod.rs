//! Synthwave scenes, ported from the Python script `synthgen.py`.
//!
//! The scene is drawn with cairo on two layers (the picture and a glow layer),
//! then Pillow-style post-processing adds bloom and film grain. Random numbers
//! come from [`crate::pyrandom::Random`] in exactly the order synthgen drew
//! them, so a seed gives the same picture as it did in the Python script.
//!
//! The Python script kept its colours in module globals that `--palette` and
//! `--hour` overwrote; here they are a [`Colours`] value computed per render.

pub(crate) mod canvas;
mod car;
mod fx;
mod ground;
mod ridges;
mod time;

pub use fx::{Fx, FxSet, UnknownFx};
pub use time::{DaylightError, parse_daylight};

use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, lerp_col, py_pow};
use crate::pyrandom::Random;
use crate::{Cancel, RenderError};
use cairo::{Context, Format, ImageSurface, LinearGradient, Operator, RadialGradient};
use canvas::{Canvas, Must};
use std::f64::consts::PI;

/// What to draw (`--theme`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Layered neon wireframe ridges (the default).
    Ridges,
    /// Rolling wireframe dunes, smooth hills and a winding road into the sun.
    Road,
    /// Neon skyline with lit windows over rippling water.
    City,
    /// City skyline over the dunes and the winding road.
    Drive,
}

impl Theme {
    /// Every theme.
    pub const ALL: [Theme; 4] = [Theme::Ridges, Theme::Road, Theme::City, Theme::Drive];

    /// The name `--theme` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Theme::Ridges => "ridges",
            Theme::Road => "road",
            Theme::City => "city",
            Theme::Drive => "drive",
        }
    }

    /// The theme called `name` (see [`Theme::name`]).
    pub fn from_name(name: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.name() == name)
    }
}

/// Colour scheme (`--palette`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Purple night, an orange-to-magenta sun, cyan, violet and pink lines.
    Synthwave,
    /// Deep blue night, a yellow-to-pink sun, cyan and blue lines.
    Miami,
    /// Lilac night, a pale yellow-to-lilac sun, pastel cyan and pink lines.
    Vapor,
    /// Dark red night, a gold-to-crimson sun, orange and red lines.
    Ember,
    /// Navy night, a white-to-blue sun, cyan, blue and lilac lines.
    Ice,
}

impl Palette {
    /// Every palette.
    pub const ALL: [Palette; 5] = [
        Palette::Synthwave,
        Palette::Miami,
        Palette::Vapor,
        Palette::Ember,
        Palette::Ice,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Synthwave => "synthwave",
            Palette::Miami => "miami",
            Palette::Vapor => "vapor",
            Palette::Ember => "ember",
            Palette::Ice => "ice",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Palette::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// Everything that decides a synthwave picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the scene scale with it.
    pub height: u32,
    /// Picks the landscape, the city and the stars.
    pub seed: i64,
    /// Sun position as a fraction of the width (`--sun-x`, default 0.72).
    pub sun_x: f64,
    /// What to draw (`--theme`).
    pub theme: Theme,
    /// Colour scheme (`--palette`).
    pub palette: Palette,
    /// A shared palette, used instead of `palette` when set.
    pub shared: Option<&'static Shared>,
    /// Time of day 0-24 (`--hour`); `None` is the classic evening look.
    pub hour: Option<f64>,
    /// Real sunrise and sunset in hours (`--daylight`), used with `hour`.
    pub daylight: Option<(f64, f64)>,
    /// The wireframe car on the road (`--car`; road and drive themes).
    pub car: bool,
    /// Extras (`--fx`).
    pub fx: FxSet,
    /// Film grain; [`Grain::Flat`] reproduces the golden pictures.
    pub grain: Grain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 7680,
            height: 2160,
            seed: 0,
            sun_x: 0.72,
            theme: Theme::Ridges,
            palette: Palette::Synthwave,
            shared: None,
            hour: None,
            daylight: None,
            car: false,
            fx: FxSet::NONE,
            grain: Grain::Random,
        }
    }
}

impl Params {
    /// The name of the palette drawn with: the shared one, if set.
    pub fn palette_name(&self) -> &'static str {
        self.shared.map_or(self.palette.name(), |s| s.name)
    }
}

/// The colours synthgen keeps in module globals (`SKY`, `SUN_TOP`, …).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Colours {
    pub(crate) sky: Vec<(f64, Rgb)>,
    pub(crate) ground: Rgb,
    pub(crate) sun_top: Rgb,
    pub(crate) sun_mid: Rgb,
    pub(crate) sun_bottom: Rgb,
    pub(crate) cyan: Rgb,
    pub(crate) violet: Rgb,
    pub(crate) pink: Rgb,
    pub(crate) line_cols: [Rgb; 5],
    pub(crate) line_dim: Rgb,
    pub(crate) haze: Rgb,
    pub(crate) window_cols: [Rgb; 4],
}

struct PaletteDef {
    sky: [&'static str; 4],
    sun: [&'static str; 3],
    lines: [&'static str; 3],
    dim: &'static str,
    haze: &'static str,
    windows: [&'static str; 4],
}

const SKY_OFFSETS: [f64; 4] = [0.00, 0.35, 0.55, 0.62];

impl Colours {
    /// The module globals after `apply_palette(name)`.
    pub(crate) fn for_palette(palette: Palette) -> Colours {
        let def = match palette {
            Palette::Synthwave => PaletteDef {
                sky: ["#05010c", "#120326", "#2a0845", "#3d0b52"],
                sun: ["#ffb13b", "#ff4f6a", "#e0179a"],
                lines: ["#00e5ff", "#7b2ff7", "#ff2e97"],
                dim: "#4a1470",
                haze: "#ff2e97", // HAZE = PINK
                windows: ["#ff4fb0", "#4fe3ff", "#ffc46b", "#b18cff"],
            },
            Palette::Miami => PaletteDef {
                sky: ["#02040f", "#071433", "#10225a", "#1a2f6e"],
                sun: ["#ffe66b", "#ff7a59", "#ff2e97"],
                lines: ["#00f0ff", "#2f7bff", "#ff2e97"],
                dim: "#1a3a70",
                haze: "#ff4f9a",
                windows: ["#4fe3ff", "#ff4fb0", "#ffe66b", "#7fb2ff"],
            },
            Palette::Vapor => PaletteDef {
                sky: ["#0b0518", "#1c1035", "#2b1a4f", "#4a2672"],
                sun: ["#fff3a0", "#ff9bd2", "#b967ff"],
                lines: ["#01cdfe", "#b967ff", "#ff71ce"],
                dim: "#3c2a66",
                haze: "#ff71ce",
                windows: ["#01cdfe", "#ff71ce", "#fffb96", "#b967ff"],
            },
            Palette::Ember => PaletteDef {
                sky: ["#070203", "#160407", "#2a070c", "#3a0a10"],
                sun: ["#ffcf5c", "#ff5a2a", "#c3122f"],
                lines: ["#ff8a00", "#ff2a2a", "#ff0066"],
                dim: "#4a0f14",
                haze: "#ff3a2a",
                windows: ["#ffb347", "#ff4f4f", "#ffd27a", "#ff7a9a"],
            },
            Palette::Ice => PaletteDef {
                sky: ["#01030a", "#040b1f", "#081739", "#0d2150"],
                sun: ["#f2fbff", "#7fd8ff", "#3a6cff"],
                lines: ["#00e5ff", "#3a6cff", "#a46bff"],
                dim: "#12245a",
                haze: "#3a8cff",
                windows: ["#7fe8ff", "#a4c8ff", "#c9a6ff", "#ffffff"],
            },
        };
        let [cyan, violet, pink] = def.lines.map(hexc);
        let [sun_top, sun_mid, sun_bottom] = def.sun.map(hexc);
        Colours {
            sky: SKY_OFFSETS
                .iter()
                .zip(def.sky)
                .map(|(&o, c)| (o, hexc(c)))
                .collect(),
            ground: hexc("#07010f"),
            sun_top,
            sun_mid,
            sun_bottom,
            cyan,
            violet,
            pink,
            line_cols: [cyan, violet, pink, violet, cyan],
            line_dim: hexc(def.dim),
            haze: hexc(def.haze),
            window_cols: def.windows.map(hexc),
        }
    }
}

impl Colours {
    /// The scene in a shared palette, kept dark and glowing: a night sky
    /// deepening into the palette's own hue at the horizon, a sun from the
    /// palette's lightest colour at the top to a deeper one at the bottom,
    /// its three most colourful colours at full strength as the neon lines,
    /// and paler ones in the windows.
    pub(crate) fn for_shared(shared: &Shared) -> Colours {
        let by = shared.by_lightness();
        let n = by.len();
        let sun_top = palettes::mix(palettes::with_value(by[n - 1], 1.0), [1.0; 3], 0.15);
        let sun_mid = palettes::with_value(by[n / 2], 1.0);
        let sun_bottom = palettes::with_value(by[n / 4], 0.88);
        let lines = shared.lights(3);
        let line = |i: usize| lines[i.min(lines.len() - 1)];
        let (cyan, violet, pink) = (line(0), line(1), line(2));
        let window = |c: Rgb| palettes::mix(c, [1.0; 3], 0.3);
        let sky = [
            shared.night(0.05),
            shared.shade(0.15, 0.9),
            shared.shade(0.27, 0.85),
            shared.shade(0.33, 0.85),
        ];
        Colours {
            sky: SKY_OFFSETS.iter().copied().zip(sky).collect(),
            ground: shared.night(0.06),
            sun_top,
            sun_mid,
            sun_bottom,
            cyan,
            violet,
            pink,
            line_cols: [cyan, violet, pink, violet, cyan],
            line_dim: shared.shade(0.44, 0.85),
            haze: pink,
            window_cols: [window(cyan), window(pink), sun_top, window(violet)],
        }
    }
}

/// Time of day (`TOD` in synthgen); `None` is the classic evening look.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TimeOfDay {
    pub(crate) hour: f64,
    pub(crate) haze: f64,
    pub(crate) stars: f64,
    pub(crate) sun: f64,
    pub(crate) win: f64,
    pub(crate) sun_vis: f64,
    pub(crate) moon: (f64, f64),
}

/// The values one picture is drawn from.
pub(crate) struct Scene {
    pub cols: Colours,
    pub tod: Option<TimeOfDay>,
    pub w: f64,
    pub h: f64,
    pub s: f64,
    pub horizon: f64,
    pub sun_xf: f64,
    pub sun_x: f64,
    pub sun_r: f64,
    pub sun_cy: f64,
    pub seed: i64,
    pub theme: Theme,
    pub car: bool,
    pub fx: FxSet,
}

/// The two cairo layers as synthgen reads them (`surface_to_pil`), before
/// any Pillow processing: the stage B comparison point. Both are RGB at the
/// picture's size.
#[derive(Debug)]
pub struct Layers {
    /// What is seen.
    pub base: Image,
    /// What blooms: bright lines and lights on black.
    pub glow: Image,
}

/// Render a finished picture (RGB).
///
/// # Errors
///
/// [`RenderError::Cancelled`] if `cancel` was set, [`RenderError::TooSmall`]
/// below 4 x 4 pixels, [`RenderError::Cairo`] if cairo cannot make surfaces
/// of this size.
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<Image, RenderError> {
    let layers = draw_layers(p, cancel)?;
    cancel.check()?;
    Ok(finish(p, &layers))
}

/// Render a quick, smaller copy of the picture `p` describes, `width` pixels
/// wide (never larger than the picture itself).
///
/// The size is part of the picture: rendering `p` at a smaller size would
/// give a different scene. So the scene is laid out for the full size, with
/// the same random numbers, and only drawn through a cairo scale. Bloom,
/// grain and the retro extras then run on the small picture, so those are
/// close to the full render rather than equal to it. For previews.
///
/// # Errors
///
/// As [`render`].
pub fn render_draft(p: &Params, width: u32, cancel: &Cancel<'_>) -> Result<Image, RenderError> {
    let width = width.clamp(4, p.width);
    if width == p.width {
        return render(p, cancel);
    }
    let height = ((u64::from(p.height) * u64::from(width)) / u64::from(p.width)).max(4) as u32;
    let layers = draw_layers_at(p, width, height, *cancel)?;
    cancel.check()?;
    let small = Params {
        width,
        height,
        ..p.clone()
    };
    Ok(finish(&small, &layers))
}

/// Draw the two cairo layers (`draw()` up to `surface_to_pil`).
///
/// # Errors
///
/// As [`render`].
pub fn draw_layers(p: &Params, cancel: &Cancel<'_>) -> Result<Layers, RenderError> {
    draw_layers_at(p, p.width, p.height, *cancel)
}

/// The layers of picture `p`, drawn on surfaces of `out_w` x `out_h` pixels.
fn draw_layers_at(
    p: &Params,
    out_w: u32,
    out_h: u32,
    cancel: Cancel<'_>,
) -> Result<Layers, RenderError> {
    crate::check_size(p.width, p.height)?;
    let (width, height) = (p.width as i32, p.height as i32);
    let mut rng = Random::new(i128::from(p.seed));
    let w = f64::from(p.width);
    let h = f64::from(p.height);
    let s = h / 2160.0;
    let horizon = h * 0.60;
    let sun_r = h * 0.30;
    // apply_palette, then set_hour (which starts from the palette's colours)
    let mut cols = p
        .shared
        .map_or_else(|| Colours::for_palette(p.palette), Colours::for_shared);
    let tod = p
        .hour
        .map(|hour| time::set_hour(&mut cols, hour, p.daylight));
    let sun_cy = horizon - sun_r * tod.as_ref().map_or(0.35, |t| t.sun);
    let sc = Scene {
        cols,
        tod,
        w,
        h,
        s,
        horizon,
        sun_xf: p.sun_x,
        sun_x: w * p.sun_x,
        sun_r,
        sun_cy,
        seed: p.seed,
        theme: p.theme,
        car: p.car,
        fx: p.fx,
    };
    let cols = &sc.cols;

    let (out_w, out_h) = (out_w as i32, out_h as i32);
    let base = ImageSurface::create(Format::ARgb32, out_w, out_h)?;
    let glow = ImageSurface::create(Format::ARgb32, out_w, out_h)?;
    {
        let b = Context::new(&base)?;
        let g = Context::new(&glow)?;
        if (out_w, out_h) != (width, height) {
            // A draft: the same drawing, seen smaller.
            let (kx, ky) = (f64::from(out_w) / w, f64::from(out_h) / h);
            b.scale(kx, ky);
            g.scale(kx, ky);
        }
        g.set_source_rgb(0.0, 0.0, 0.0);
        g.paint().must();

        // --- Sky -------------------------------------------------------------
        let sky = LinearGradient::new(0.0, 0.0, 0.0, h);
        for (off, c) in &cols.sky {
            sky.add_color_stop_rgb(*off, c[0], c[1], c[2]);
        }
        sky.add_color_stop_rgb(1.0, cols.ground[0], cols.ground[1], cols.ground[2]);
        b.set_source(&sky).must();
        b.paint().must();

        // Magenta haze around the horizon and behind the sun
        let haze = RadialGradient::new(sc.sun_x, horizon, 0.0, sc.sun_x, horizon, w * 0.45);
        let hz = sc.tod.as_ref().map_or(1.0, |t| t.haze / 0.30);
        let [hr, hg, hb] = cols.haze;
        haze.add_color_stop_rgba(0.0, hr, hg, hb, 0.30 * hz);
        haze.add_color_stop_rgba(0.5, hr, hg, hb, 0.08 * hz);
        haze.add_color_stop_rgba(1.0, hr, hg, hb, 0.0);
        b.set_source(&haze).must();
        b.paint().must();
        fx::sky(&sc, &b, &g);

        // --- Stars -----------------------------------------------------------
        let n_stars = (900.0 * (w * h) / (7680.0 * 2160.0)) as i64;
        for _ in 0..n_stars {
            let x = rng.uniform(0.0, w);
            let y = horizon * 0.85 * py_pow(rng.random(), 1.6); // denser near the top
            let r = rng.choice(&[0.8, 1.0, 1.2, 1.6, 2.2]) * s;
            let mut a = rng.uniform(0.25, 0.9) * py_pow(1.0 - y / horizon, 0.5);
            let tint_col = *rng.choice(&cols.line_cols);
            let tint = lerp_col([1.0, 1.0, 1.0], tint_col, rng.uniform(0.0, 0.5));
            if let Some(t) = &sc.tod {
                a *= t.stars;
                if a < 0.004 {
                    continue;
                }
            }
            for (ctx, alpha) in [(&b, a), (&g, a * 0.6)] {
                ctx.set_source_rgba(tint[0], tint[1], tint[2], alpha);
                ctx.arc(x, y, r, 0.0, 2.0 * PI);
                ctx.fill().must();
            }
        }
        cancel.check()?;

        // --- Sun -------------------------------------------------------------
        if let Some(t) = &sc.tod
            && let Some((mx, my, mr, ma)) =
                time::moon_position(t.hour, w, h, horizon, sc.sun_xf, t.moon)
            && ma > 0.0
        {
            time::draw_moon(&b, &g, mx, my, mr, ma);
        }
        if sc.tod.as_ref().is_none_or(|t| t.sun_vis > 0.0) {
            draw_sun(&b, &sc, 1.0);
            draw_sun(&g, &sc, 0.4); // gentler bloom so the sun keeps its colours
        }
        fx::after_sun(&sc, &b, &g);

        // --- Theme -----------------------------------------------------------
        if p.theme == Theme::Ridges {
            ridges::draw_ridges(&b, &g, &mut rng, &sc, width);
        } else {
            let cv = Canvas { b: &b, g: &g };
            let mut buildings = Vec::new();
            if matches!(p.theme, Theme::City | Theme::Drive) {
                buildings = ground::draw_city(&cv, &mut rng, &sc);
            }
            if p.theme == Theme::Road {
                ground::draw_mountains(&cv, &mut rng, &sc);
            }
            fx::after_city(&sc, &cv, &buildings);
            cancel.check()?;
            if p.theme == Theme::City {
                // Calm rippling water; no grid, just gentle swells
                let fl = ground::Floor::new(&mut rng, &sc, 0.0, 0.0, 0.14, true);
                ground::draw_floor(&cv, &fl, &sc, false, false, 2.2);
                ground::draw_sun_reflection(&cv, &mut rng, &sc);
                fx::ground(&sc, &cv, &fl);
            } else {
                // Rolling dunes with a winding road into the sun
                let fl = ground::Floor::new(&mut rng, &sc, 0.9, 0.75, 0.75, false);
                ground::draw_floor(&cv, &fl, &sc, true, true, 1.0);
                fx::ground(&sc, &cv, &fl);
                if p.car {
                    car::draw_car(&cv, &fl, &sc);
                }
                fx::front(&sc, &cv, &fl);
            }
        }
    }
    base.flush();
    glow.flush();
    Ok(Layers {
        base: surface_to_image(&base),
        glow: surface_to_image(&glow),
    })
}

/// `surface_to_pil`: opaque ARGB32 read as BGRA, alpha dropped.
fn surface_to_image(surface: &ImageSurface) -> Image {
    let (w, h, stride) = (
        surface.width() as u32,
        surface.height() as u32,
        surface.stride() as usize,
    );
    let mut out = None;
    surface
        .with_data(|data| out = Some(pil::from_cairo_opaque(data, w, h, stride)))
        .expect("the surface's contexts are gone, so its data is free to read");
    out.expect("with_data called the closure")
}

/// The striped retro sun, drawn through a group so the stripes cut it.
fn draw_sun(ctx: &Context, sc: &Scene, alpha: f64) {
    let c = &sc.cols;
    ctx.push_group();
    // Gradient spans only the visible part (top of sun down to the horizon)
    let grad = LinearGradient::new(0.0, sc.sun_cy - sc.sun_r, 0.0, sc.horizon);
    grad.add_color_stop_rgb(0.0, c.sun_top[0], c.sun_top[1], c.sun_top[2]);
    grad.add_color_stop_rgb(0.55, c.sun_mid[0], c.sun_mid[1], c.sun_mid[2]);
    grad.add_color_stop_rgb(1.0, c.sun_bottom[0], c.sun_bottom[1], c.sun_bottom[2]);
    ctx.set_source(&grad).must();
    ctx.arc(sc.sun_x, sc.sun_cy, sc.sun_r, 0.0, 2.0 * PI);
    ctx.fill().must();
    // Cut horizontal stripes, getting thicker towards the horizon
    ctx.set_operator(Operator::Clear);
    let n = 7;
    for i in 0..n {
        let t = f64::from(i) / f64::from(n - 1);
        let y = crate::pymath::lerp(sc.sun_cy - sc.sun_r * 0.25, sc.horizon, t);
        ctx.rectangle(
            sc.sun_x - sc.sun_r,
            y,
            2.0 * sc.sun_r,
            crate::pymath::lerp(4.0, 30.0, t) * sc.s,
        );
    }
    ctx.fill().must();
    ctx.set_operator(Operator::Over);
    ctx.pop_group_to_source().must();
    ctx.paint_with_alpha(alpha).must();
}

/// Bloom and film grain (the end of `draw()`).
pub fn finish(p: &Params, layers: &Layers) -> Image {
    let (width, height) = (p.width, p.height);
    let s = f64::from(height) / 2160.0;
    // --- Bloom: blur the glow layer at quarter size (fast), screen it on --
    let small = pil::resize(&layers.glow, width / 4, height / 4, Resample::Bilinear);
    let wide = pil::resize(
        &pil::gaussian_blur(&small, 14.0 * s),
        width,
        height,
        Resample::Bicubic,
    );
    let tight = pil::resize(
        &pil::gaussian_blur(&small, 3.0 * s),
        width,
        height,
        Resample::Bicubic,
    );
    let img = pil::screen(&layers.base, &pil::screen(&wide, &tight));
    // --- Film grain against banding --------------------------------------
    let noise = pil::convert(&pil::noise(width, height, 10.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.35);
    fx::post(p.fx, width, height, img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_palette_changes_the_colours() {
        let p = Params {
            width: 128,
            height: 36,
            seed: 7,
            theme: Theme::City,
            grain: Grain::Flat,
            ..Params::default()
        };
        let shared = Params {
            shared: palettes::shared("dusk"),
            ..p.clone()
        };
        let a = render(&p, &Cancel::NEVER).unwrap();
        let b = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!(pil::size(&a), pil::size(&b));
    }
}
