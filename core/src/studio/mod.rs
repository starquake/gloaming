//! The studio: generators that light a scene in space.
//!
//! Each of them (a [`Set`]) is a stage built from a seed, a style, a
//! palette and four sliders, and seen through a camera: rays are walked to
//! surfaces described by their distance, and lit with shadows, mist and
//! reflections (`light`). What the stage gives is light, not colours; one
//! developing step (`develop`) makes the picture of it, for all of them.
//!
//! A set is described by data only, so the applications and the command
//! line build their controls from [`SETS`] and know nothing else of it.
//!
//! The arithmetic is exact everywhere (`maths`), and nothing is drawn by
//! chance but the grain, so a seed gives the same picture on every
//! platform.

mod cat;
mod develop;
mod games;
mod light;
mod marks;
mod maths;
mod micro;
mod pixels;
mod prompt;
mod solid;
mod terminal;
mod voxels;

mod arcade;
mod atoll;
mod bismuth;
mod blossom;
mod canyon;
mod cats;
mod circuit;
mod cosmos;
mod dunes;
mod habitat;
mod ice;
mod karst;
mod koi;
mod lanterns;
mod lasers;
mod meadow;
mod medusa;
mod orrery;
mod outpost;
mod paradox;
mod poster;
mod reliquary;
mod silk;
mod storm;
mod vacuum;
mod vault;

use crate::palettes::{self, Shared};
use crate::pil::{Grain, Image};
use crate::pyrandom::Random;
use crate::{Cancel, Cancelled, RenderError};
use develop::Light;
use maths::{V3, pow, v3};
use std::sync::Mutex;

/// A control with a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slider {
    /// The name the settings and the command line use.
    pub key: &'static str,
    /// Its title in the editors.
    pub title: &'static str,
    /// What it does, in a few words.
    pub hint: &'static str,
    /// The smallest value.
    pub min: f64,
    /// The largest value.
    pub max: f64,
}

/// A control that is on or off; on is the usual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    /// The name the settings use.
    pub key: &'static str,
    /// The command line's option to switch it off.
    pub off: &'static str,
    /// Its title in the editors.
    pub title: &'static str,
    /// What it shows, in a few words.
    pub hint: &'static str,
}

/// Every slider's value unless another is set.
pub const USUAL: f64 = 1.0;

/// The number of sliders each set has.
pub const SLIDERS: usize = 4;

/// One way a set can look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// The name the settings and the command line use.
    pub name: &'static str,
    /// What it shows, for the command line's help.
    pub about: &'static str,
}

/// A palette of a set: the colours of its deep shadows, its mist or sky,
/// its light, its main surfaces and two accents, as `#rrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The name the settings and the command line use.
    pub name: &'static str,
    /// Deep, mist, light, main, accent, extra.
    pub colours: [&'static str; 6],
}

/// A generator of the studio.
#[derive(Debug)]
pub struct Set {
    /// Stable name: the command, file names and presets.
    pub id: &'static str,
    /// Its name in the applications.
    pub title: &'static str,
    /// What it shows, in one line.
    pub about: &'static str,
    /// Under the Style control.
    pub style_hint: &'static str,
    /// The first is the usual one.
    pub styles: &'static [Style],
    /// Its own palettes.
    pub palettes: &'static [Palette],
    /// Its sliders.
    pub sliders: [Slider; SLIDERS],
    /// Something in the scene that can be left out.
    pub switch: Option<Switch>,
    build: fn(&mut Brief) -> Box<dyn Stage>,
}

/// Every set, in the gallery's order.
pub static SETS: [&Set; 30] = [
    &dunes::SET,
    &karst::SET,
    &reliquary::SET,
    &bismuth::SET,
    &medusa::SET,
    &lanterns::SET,
    &vault::SET,
    &habitat::SET,
    &paradox::SET,
    &orrery::SET,
    &koi::SET,
    &silk::SET,
    &storm::SET,
    &meadow::SET,
    &ice::SET,
    &canyon::SET,
    &poster::SET,
    &atoll::SET,
    &blossom::SET,
    &circuit::SET,
    &cats::SET,
    &lasers::SET,
    &cosmos::SET,
    &arcade::SET,
    &outpost::SET,
    &voxels::SET,
    &prompt::SET,
    &terminal::SET,
    &micro::SET,
    &vacuum::SET,
];

/// The set called `id`.
pub fn set(id: &str) -> Option<&'static Set> {
    SETS.into_iter().find(|s| s.id == id)
}

/// Every set has its own id.
impl PartialEq for Set {
    fn eq(&self, other: &Set) -> bool {
        self.id == other.id
    }
}

impl Set {
    /// The place of a palette of this set in [`Set::palettes`].
    pub fn palette(&self, name: &str) -> Option<usize> {
        self.palettes.iter().position(|p| p.name == name)
    }

    /// The place of a style in [`Set::styles`].
    pub fn style(&self, name: &str) -> Option<usize> {
        self.styles.iter().position(|s| s.name == name)
    }

    /// The palette (its place) the seed picks.
    pub fn seed_palette(&self, seed: i64) -> usize {
        Random::new(i128::from(seed)).choice_index(self.palettes.len())
    }
}

/// Everything a picture depends on.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// Which generator.
    pub set: &'static Set,
    /// Width in pixels, at least 4.
    pub width: u32,
    /// Height in pixels, at least 4.
    pub height: u32,
    /// Another seed, another scene.
    pub seed: i64,
    /// The place in [`Set::palettes`]; `None`: the seed picks.
    pub palette: Option<usize>,
    /// Draw in this shared palette instead.
    pub shared: Option<&'static Shared>,
    /// The place in [`Set::styles`].
    pub style: usize,
    /// The sliders, in the order of [`Set::sliders`].
    pub sliders: [f64; SLIDERS],
    /// Whether what [`Set::switch`] is about is there.
    pub switch: bool,
    /// The noise over the picture.
    pub grain: Grain,
}

impl Params {
    /// The usual picture of a set.
    pub fn new(set: &'static Set) -> Params {
        Params {
            set,
            width: 7680,
            height: 2160,
            seed: 7,
            palette: None,
            shared: None,
            style: 0,
            sliders: [USUAL; SLIDERS],
            switch: true,
            grain: Grain::Random,
        }
    }
}

/// What was drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The palette's name.
    pub palette: &'static str,
    /// The style's name.
    pub style: &'static str,
}

impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, {}", self.palette, self.style)
    }
}

/// The colours of a scene, in linear light.
#[derive(Clone, Copy, Debug)]
struct Colours {
    /// Shadows and night.
    deep: V3,
    /// Mist, haze or sky.
    mist: V3,
    /// The main light.
    light: V3,
    /// The main surfaces.
    main: V3,
    accent: V3,
    extra: V3,
}

/// A stored colour (0-1) as light.
fn linear(c: crate::pymath::Rgb) -> V3 {
    v3(c[0] as f32, c[1] as f32, c[2] as f32).map(|v| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            pow((v + 0.055) / 1.055, 2.4)
        }
    })
}

impl Colours {
    fn own(p: &Palette) -> Colours {
        let c = p.colours.map(|c| linear(crate::pymath::hexc(c)));
        Colours {
            deep: c[0],
            mist: c[1],
            light: c[2],
            main: c[3],
            accent: c[4],
            extra: c[5],
        }
    }

    /// The same roles from a run of colours: night and mist from its dark
    /// and middle, the light nearly white, the rest its most colourful.
    fn shared(p: &Shared) -> Colours {
        let vivid = p.bright(0.55);
        let mut vivid: Vec<_> = vivid.into_iter().collect();
        vivid.sort_by(|a, b| palettes::chroma(*b).total_cmp(&palettes::chroma(*a)));
        let first = vivid[0];
        // The two that differ most from it, and from each other.
        let apart = |a: crate::pymath::Rgb, b: crate::pymath::Rgb| {
            (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f64>()
        };
        let far = |from: &[crate::pymath::Rgb]| {
            vivid
                .iter()
                .copied()
                .max_by(|a, b| {
                    let least = |c: &crate::pymath::Rgb| {
                        from.iter().map(|f| apart(*c, *f)).fold(9.0, f64::min)
                    };
                    least(a).total_cmp(&least(b))
                })
                .unwrap_or(first)
        };
        let second = far(&[first]);
        let third = far(&[first, second]);
        Colours {
            deep: linear(p.night(0.16)),
            mist: linear(palettes::with_luma(
                palettes::saturate(palettes::mix(p.deep(), p.mean(), 0.5), 0.8),
                0.45,
            )),
            light: linear(p.neutral(0.88, 0.45)),
            main: linear(first),
            accent: linear(second),
            extra: linear(third),
        }
    }

    /// The colours in turn, for things that each have one.
    fn turn(&self, i: usize) -> V3 {
        [self.main, self.accent, self.extra, self.light][i % 4]
    }

    /// Along the colours and back to the first, blended.
    fn round(&self, t: f32) -> V3 {
        let t = (t - t.floor()) * 4.0;
        let i = t as usize;
        self.turn(i).mix(self.turn(i + 1), t - i as f32)
    }
}

/// What a stage is built from.
struct Brief {
    /// Width over height.
    wide: f32,
    rng: Random,
    style: usize,
    sliders: [f32; SLIDERS],
    /// Of [`Set::switch`].
    switch: bool,
    cols: Colours,
}

impl Brief {
    fn uniform(&mut self, a: f32, b: f32) -> f32 {
        self.rng.uniform(f64::from(a), f64::from(b)) as f32
    }

    /// -1 or 1.
    fn side(&mut self) -> f32 {
        if self.rng.random() < 0.5 { -1.0 } else { 1.0 }
    }

    /// A number for the noise functions, another for every seed.
    fn sheet(&mut self) -> i32 {
        self.rng.randrange(1 << 20) as i32
    }

    /// Where across the picture its subject goes, on this side: the middle
    /// of a screen when two stand side by side (never the seam between
    /// them), a little off the middle of a single one.
    fn spot(&self, side: f32) -> f32 {
        if self.wide > 2.5 {
            side * self.wide * 0.5
        } else {
            side * 0.24 * (self.wide - 0.4).max(0.0)
        }
    }
}

/// How a stage wants its light developed.
#[derive(Clone, Copy, Debug)]
struct Look {
    exposure: f32,
    contrast: f32,
    colour: f32,
    bloom: f32,
    /// How much darker the corners are.
    edges: f32,
    /// Colours as they are, like ink, not light on film.
    print: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            exposure: 1.0,
            contrast: 1.25,
            colour: 1.2,
            bloom: 0.12,
            edges: 0.35,
            print: false,
        }
    }
}

/// The light at one place of the picture.
#[derive(Clone, Copy, Debug)]
struct Shot {
    light: V3,
    /// How far it is out of focus: the radius of the blur, as a share of
    /// the picture's height.
    blur: f32,
}

impl From<V3> for Shot {
    fn from(light: V3) -> Shot {
        Shot { light, blur: 0.0 }
    }
}

/// A scene ready to be seen.
trait Stage: Sync {
    fn look(&self) -> Look;
    /// The light at (`x`, `y`): `y` from -1 at the bottom to 1 at the top,
    /// `x` as far to either side as the picture is wide, for a pixel `px`
    /// across.
    fn shoot(&self, x: f32, y: f32, px: f32) -> Shot;
}

/// Runs `f` for every row of `data`, on all processors.
fn rows<T: Send>(data: &mut [T], width: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    let next = Mutex::new(data.chunks_mut(width).enumerate());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let row = next.lock().ok().and_then(|mut n| n.next());
                    let Some((y, row)) = row else { break };
                    f(y, row);
                }
            });
        }
    });
}

/// How different two lights look.
fn contrast(a: V3, b: V3) -> f32 {
    let d = a - b;
    (d.x.abs() + d.y.abs() + d.z.abs()) / (a.x + a.y + a.z + b.x + b.y + b.z + 0.06)
}

/// All rows of the picture; pixels at an edge get four more looks.
fn shoot(
    stage: &dyn Stage,
    w: usize,
    h: usize,
    cancel: Cancel<'_>,
) -> Result<(Light, Vec<f32>), Cancelled> {
    let px = 2.0 / h as f32;
    let at = |x: f32, y: f32| {
        let shot = stage.shoot((x - w as f32 * 0.5) * px, (h as f32 * 0.5 - y) * px, px);
        Shot {
            light: shot.light.map(|v| if v > 0.0 { v.min(400.0) } else { 0.0 }),
            blur: shot.blur,
        }
    };
    let mut first = vec![(V3::ZERO, 0.0f32); w * h];
    rows(&mut first, w, |y, row| {
        if cancel.check().is_err() {
            return;
        }
        for (x, out) in row.iter_mut().enumerate() {
            let shot = at(x as f32 + 0.5, y as f32 + 0.5);
            *out = (shot.light, shot.blur);
        }
    });
    cancel.check()?;
    let mut px = vec![V3::ZERO; w * h];
    rows(&mut px, w, |y, row| {
        if cancel.check().is_err() {
            return;
        }
        for (x, out) in row.iter_mut().enumerate() {
            let here = first[y * w + x].0;
            let near = [
                (x.saturating_sub(1), y),
                ((x + 1).min(w - 1), y),
                (x, y.saturating_sub(1)),
                (x, (y + 1).min(h - 1)),
            ];
            *out = here;
            if near
                .iter()
                .all(|&(i, j)| contrast(here, first[j * w + i].0) < 0.07)
            {
                continue;
            }
            // Bright samples count for less, or edges of lamps stay jagged.
            let weight = |c: V3| 1.0 / (1.0 + c.max());
            let (mut sum, mut total) = (here * weight(here), weight(here));
            for (i, j) in [
                (0.125, 0.375),
                (0.625, 0.125),
                (0.875, 0.625),
                (0.375, 0.875),
            ] {
                let c = at(x as f32 + i, y as f32 + j).light;
                sum += c * weight(c);
                total += weight(c);
            }
            *out = sum * (1.0 / total);
        }
    });
    cancel.check()?;
    let blur = first.into_iter().map(|(_, b)| b).collect();
    Ok((Light { w, h, px }, blur))
}

/// The picture `p`.
///
/// # Errors
///
/// [`RenderError::TooSmall`] below 4 pixels a side, or
/// [`RenderError::Cancelled`].
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<(Image, Summary), RenderError> {
    crate::check_size(p.width, p.height)?;
    render_at(p, p.width, p.height, *cancel)
}

/// Render a quick, smaller copy of the picture `p` describes, `width`
/// pixels wide (never larger than the picture itself): the same scene,
/// seen through fewer pixels. For previews.
///
/// # Errors
///
/// As [`render`].
pub fn render_draft(
    p: &Params,
    width: u32,
    cancel: &Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    crate::check_size(p.width, p.height)?;
    let width = width.clamp(4, p.width);
    let height = ((u64::from(p.height) * u64::from(width)) / u64::from(p.width)).max(4) as u32;
    render_at(p, width, height.min(p.height), *cancel)
}

fn render_at(
    p: &Params,
    w: u32,
    h: u32,
    cancel: Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    cancel.check()?;
    let own = p
        .palette
        .unwrap_or_else(|| p.set.seed_palette(p.seed))
        .min(p.set.palettes.len() - 1);
    let style = p.style.min(p.set.styles.len() - 1);
    let mut rng = Random::new(i128::from(p.seed));
    // The palette's draw, whether it is used or not: the scene is the same.
    rng.random();
    let mut brief = Brief {
        wide: p.width as f32 / p.height as f32,
        rng,
        style,
        sliders: std::array::from_fn(|i| {
            let s = &p.set.sliders[i];
            p.sliders[i].clamp(s.min, s.max) as f32
        }),
        switch: p.switch,
        cols: p
            .shared
            .map_or_else(|| Colours::own(&p.set.palettes[own]), Colours::shared),
    };
    let stage = (p.set.build)(&mut brief);
    let (light, blur) = shoot(&*stage, w as usize, h as usize, cancel)?;
    let light = develop::defocus(light, &blur, cancel)?;
    let img = develop::develop(&light, stage.look(), p.grain, cancel)?;
    Ok((
        img,
        Summary {
            palette: p.shared.map_or(p.set.palettes[own].name, |s| s.name),
            style: p.set.styles[style].name,
        },
    ))
}
