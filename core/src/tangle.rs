//! Tangle: thick round-ended tubes that meander over a dark ground and over
//! each other, like strokes of a fat marker.
//!
//! The seed lays out a heap of tubes in a few layers of depth. Those at the
//! back are dim and dark and nearly merge with the ground; those in front
//! are bright. Colour runs along each tube through two or three colours of
//! the palette, the side towards the light is a little lighter and the
//! edges darker, and every tube casts a soft shadow on what lies under it,
//! also on its own earlier part where it crosses itself.
//!
//! A tube is a path stepped along a heading that turns with smooth noise, a
//! drifting wave and now and then a hook. The tubes are laid out in units
//! of the picture's shorter side, cell by cell from the top left, each from
//! a hash of the seed and its place: a draft, one screen and a spanned pair
//! show the same tubes, and a portrait screen tubes as fat as a landscape
//! one. They are drawn back to front, pixel by pixel, with the
//! distance to the path for the edges and the shading and the length along
//! it for the colour. As in [`crate::relief`] the arithmetic keeps to what
//! IEEE 754 defines exactly (sines from [`crate::flow`]'s polynomial, no
//! powers), so the same seed gives the same picture on every platform.

use crate::flow::sin_cos;
use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc};
use crate::pyrandom::Random;
use crate::relief::{mix, place, unit};
use crate::{Cancel, Cancelled, RenderError};
use std::f64::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The colour schemes, in the order the seed picks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Cyan, blue, violet, magenta, pink, orange and yellow on blue-black.
    Neon,
    /// Reds, oranges and yellow on brown-black.
    Ember,
    /// Blues, teal, aqua and a pale sea green.
    Ocean,
    /// Pink, lilac, sky, mint and lemon: softer.
    Candy,
    /// Greens, teal, blue and violet, like the northern lights.
    Aurora,
    /// One blue, from deep to light.
    Mono,
}

/// What a palette is made of.
struct Colours {
    /// The ground: top and bottom.
    ground: [Rgb; 2],
    /// The dark colours of the tubes at the back.
    dim: [Rgb; 3],
    /// The colours of the tubes in front, a run along which they blend
    /// when `ordered`.
    bright: Vec<Rgb>,
    ordered: bool,
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Neon,
        Palette::Ember,
        Palette::Ocean,
        Palette::Candy,
        Palette::Aurora,
        Palette::Mono,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Neon => "neon",
            Palette::Ember => "ember",
            Palette::Ocean => "ocean",
            Palette::Candy => "candy",
            Palette::Aurora => "aurora",
            Palette::Mono => "mono",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    fn colours(self) -> Colours {
        let c = |ground: [&str; 2], dim: [&str; 3], bright: &[&str]| Colours {
            ground: ground.map(hexc),
            dim: dim.map(hexc),
            bright: bright.iter().map(|h| hexc(h)).collect(),
            ordered: true,
        };
        match self {
            Palette::Neon => c(
                ["#05070d", "#020308"],
                ["#0b3a52", "#123064", "#1f2860"],
                &[
                    "#00e1ff", "#1a7cff", "#6a3dff", "#b62cff", "#ff2fb4", "#ff3f6c", "#ff7a1a",
                    "#ffcc1f",
                ],
            ),
            Palette::Ember => c(
                ["#0b0605", "#060303"],
                ["#3a100c", "#4a1d0f", "#33160f"],
                &[
                    "#c8102e", "#e8291c", "#ff4a12", "#ff7110", "#ff9a1c", "#ffc23a", "#ffe066",
                ],
            ),
            Palette::Ocean => c(
                ["#02080c", "#010407"],
                ["#08313d", "#0a2944", "#0b3a3a"],
                &[
                    "#1f3dff", "#1670ff", "#0aa2ff", "#00c8e6", "#00e0c0", "#3cf2a8", "#9effc8",
                ],
            ),
            Palette::Candy => c(
                ["#09070d", "#050408"],
                ["#2e1c3a", "#1e2444", "#18333a"],
                &[
                    "#ff4f98", "#ff70c0", "#c574ff", "#8486ff", "#4ccaff", "#38eab4", "#b4f052",
                    "#ffd84a",
                ],
            ),
            Palette::Aurora => c(
                ["#020b0b", "#010606"],
                ["#0a3328", "#0b2c3a", "#201c46"],
                &[
                    "#9dff4a", "#3cf06a", "#16e0a0", "#12c4c8", "#1e8cff", "#5a5cff", "#9a46ff",
                    "#d23cff",
                ],
            ),
            Palette::Mono => c(
                ["#03050a", "#020306"],
                ["#0a1a33", "#0c2040", "#0e2547"],
                &[
                    "#0d3d99", "#1456d6", "#2470ff", "#3d8bff", "#5fa6ff", "#86c0ff",
                ],
            ),
        }
    }
}

/// The largest channel.
fn value(c: Rgb) -> f64 {
    c[0].max(c[1]).max(c[2])
}

impl Colours {
    /// Tubes in a shared palette: in front its colours, those too dark to
    /// show on black left out (or brightened, if few are left); at the
    /// back its darkest colours, duller and darker; the ground a night
    /// tinted with it.
    fn shared(shared: &Shared) -> Colours {
        let cols = shared.colours();
        let mut bright: Vec<Rgb> = cols.iter().copied().filter(|&c| value(c) >= 0.3).collect();
        if bright.len() < 3 {
            bright.clone_from(&cols);
        }
        let bright = bright
            .into_iter()
            .map(|c| {
                let c = if value(c) < 0.62 {
                    palettes::with_value(c, 0.62)
                } else {
                    c
                };
                // A pale colour more saturated, so it does not go chalky;
                // a grey stays grey.
                let sat = palettes::saturation(c);
                if sat > 0.05 && sat < 0.5 {
                    palettes::saturate(c, 0.5 / sat).map(|v| v.max(0.0))
                } else {
                    c
                }
            })
            .collect();
        let by = shared.by_lightness();
        let last = by.len() - 1;
        let dim = |c: Rgb, v: f64| {
            if value(c) < 0.02 {
                shared.shade(v, 0.6)
            } else {
                palettes::with_value(palettes::saturate(c, 0.55), v)
            }
        };
        Colours {
            ground: [shared.night(0.045), shared.night(0.03)],
            dim: [
                dim(by[0], 0.2),
                dim(by[1.min(last)], 0.25),
                dim(by[2.min(last)], 0.22),
            ],
            bright,
            ordered: shared.ordered,
        }
    }
}

/// How the tubes run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// Fat worms running broadly up and down, with lazy bends and now and
    /// then a hook, from short capsules to strands longer than the screen.
    #[default]
    Worms,
    /// Fewer, much longer strands that sweep across the whole picture in
    /// wide curves.
    Ribbons,
    /// Tight bends, loops and hooks, every way.
    Curls,
}

impl Style {
    /// Every style, the usual one first.
    pub const ALL: &[Style] = &[Style::Worms, Style::Ribbons, Style::Curls];

    /// The name `--style` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Style::Worms => "worms",
            Style::Ribbons => "ribbons",
            Style::Curls => "curls",
        }
    }

    /// The style called `name` (see [`Style::name`]).
    pub fn from_name(name: &str) -> Option<Style> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }

    /// How its tubes are laid out and how they turn.
    fn shape(self) -> Shape {
        match self {
            Style::Worms => Shape {
                radius: 0.029,
                per_cell: 15.0,
                capsules: 0.2,
                length: (0.36, 4.6),
                curve: 3.0,
                pull: 3.9,
                noise: (4.5, 0.8),
                wave: (6.5, 0.5, 1.1),
                drift: true,
                hooks: [(0.3, 2.0, 3.4), (0.15, 1.6, 3.0)],
                tightest: 1.6,
                margin: (2, 1),
                rise: (0.0, 1.0),
            },
            Style::Ribbons => Shape {
                radius: 0.019,
                per_cell: 7.0,
                capsules: 0.0,
                length: (2.6, 6.0),
                curve: 1.0,
                pull: 0.8,
                noise: (4.0, 0.9),
                wave: (4.5, 0.9, 1.6),
                drift: false,
                hooks: [(0.0, 0.0, 0.0), (0.0, 0.0, 0.0)],
                tightest: 1.3,
                margin: (4, 0),
                rise: (0.05, 0.95),
            },
            Style::Curls => Shape {
                radius: 0.028,
                per_cell: 13.0,
                capsules: 0.1,
                length: (0.8, 3.0),
                curve: 2.0,
                pull: 0.0,
                noise: (1.8, 0.6),
                wave: (3.5, 0.6, 1.1),
                drift: true,
                hooks: [(0.75, 3.0, 6.0), (0.45, 2.2, 4.5)],
                tightest: 5.0,
                margin: (2, 1),
                rise: (0.0, 1.0),
            },
        }
    }

    /// What its tubes are called, for [`Summary`].
    fn pieces(self) -> &'static str {
        match self {
            Style::Worms => "worms",
            Style::Ribbons => "ribbons",
            Style::Curls => "curls",
        }
    }
}

/// How a style lays out its tubes, in units of the picture's shorter side
/// (see [`Scene`]).
struct Shape {
    /// The usual half-width of a tube.
    radius: f64,
    /// Tubes per square unit of the picture, at the usual settings.
    per_cell: f64,
    /// The share of short capsules.
    capsules: f64,
    /// The length of the others: shortest and longest.
    length: (f64, f64),
    /// How strongly the lengths lean to the short end: the power of the
    /// random number they are made from (2 or 3).
    curve: f64,
    /// How strongly a tube turns back to its own heading, per unit.
    pull: f64,
    /// Turning from noise: how much per unit, and over what length.
    noise: (f64, f64),
    /// Turning from a wave: how much, and the shortest and longest wave.
    wave: (f64, f64, f64),
    /// Whether the wave changes along a tube: its strength and length
    /// drift, with calm, nearly straight stretches between.
    drift: bool,
    /// Hooks: the chance of one, and the least and most it turns. The
    /// first near the end of a tube, the second anywhere.
    hooks: [(f64, f64, f64); 2],
    /// The tightest bend, as a radius of the path in tube radii: tighter
    /// than 1, a tube would fold into itself.
    tightest: f64,
    /// Columns and rows of cells laid out beyond the picture's edges, for
    /// tubes that come in.
    margin: (i64, i64),
    /// Where in its cell the middle of a tube lies, top to bottom.
    rise: (f64, f64),
}

/// The range of [`Params::thickness`].
pub const THICKNESS: (f64, f64) = (0.5, 2.0);
/// The range of [`Params::density`].
pub const DENSITY: (f64, f64) = (0.4, 2.0);
/// The range of [`Params::glow`].
pub const GLOW: (f64, f64) = (0.0, 1.5);

/// What to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the picture scale with it.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same picture.
    pub seed: i64,
    /// `None`: the seed picks.
    pub palette: Option<Palette>,
    /// A shared palette, used instead of `palette` when set. The seed
    /// still makes its own pick first, so nothing else changes.
    pub shared: Option<&'static Shared>,
    /// How the tubes run.
    pub style: Style,
    /// The width of the tubes, as a share of the usual ([`THICKNESS`]).
    pub thickness: f64,
    /// How many tubes, as a share of the usual ([`DENSITY`]).
    pub density: f64,
    /// Brightness of the tubes in front and the glow around them
    /// ([`GLOW`]).
    pub glow: f64,
    /// The film grain over the finished picture.
    pub grain: Grain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 7680,
            height: 2160,
            seed: 0,
            palette: None,
            shared: None,
            style: Style::Worms,
            thickness: 1.0,
            density: 1.0,
            glow: 1.0,
            grain: Grain::Random,
        }
    }
}

/// What a render ended up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The palette the seed picked or the one set; not used when
    /// `shared` is there.
    pub palette: Palette,
    /// The shared palette used, if one was set.
    pub shared: Option<&'static Shared>,
    /// The style drawn.
    pub style: Style,
    /// How many tubes show in the picture.
    pub tubes: usize,
}

impl std::fmt::Display for Summary {
    /// `neon, 412 worms`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, {} {}",
            self.shared.map_or(self.palette.name(), |s| s.name),
            self.tubes,
            self.style.pieces()
        )
    }
}

/// The palette a seed picks when none is set: the first choice the picture
/// makes.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

// ---------------------------------------------------------------------------
// The tubes
// ---------------------------------------------------------------------------

/// Layers of depth, from the back.
const LAYERS: usize = 5;
/// How likely a tube is to lie in each layer: two in five at the back two,
/// fewer at the very back.
const LAYER_SHARE: [f64; LAYERS] = [0.14, 0.26, 0.22, 0.2, 0.18];
/// The width of a tube in each layer, from the back.
const LAYER_WIDTH: [f64; LAYERS] = [0.86, 0.9, 0.95, 1.0, 1.04];
/// A tube's colour in each layer: how saturated, how bright, how far
/// towards the dim colours, and how much of it glows. The middle layer has
/// the hues of the front, darker.
const LAYER_LOOK: [(f64, f64, f64, f64); LAYERS] = [
    (0.35, 0.22, 0.85, 0.0),
    (0.45, 0.3, 0.68, 0.0),
    (0.85, 0.48, 0.0, 0.0),
    (0.95, 0.86, 0.0, 0.55),
    (1.0, 1.0, 0.0, 1.0),
];

/// Towards the light, from a tube's middle: up and to the left.
const LIGHT: (f64, f64) = (-0.6, -0.8);
/// Where a tube's shadow lies, in tube radii from the tube.
const SHADOW: (f64, f64) = (0.32, 0.48);
/// How far a shadow reaches beyond the tube's edge, in radii.
const SOFT: f64 = 0.85;
/// How dark a full shadow is.
const SHADE: f64 = 0.74;
/// In radii along a tube: further apart than this, two parts of one tube
/// over the same point are two passes, the later one on top.
const GAP: f64 = 2.6;
/// The step along a path, in radii.
const STEP: f64 = 0.4;

/// One tube, laid out.
struct Tube {
    /// Which layer, from the back.
    layer: usize,
    /// Its place among the tubes of its layer.
    key: f64,
    /// Half its width, in units (see [`Scene`]).
    r: f64,
    /// Its path, every [`STEP`] radii, in units.
    path: Vec<(f64, f64)>,
    /// The colours it runs through.
    stops: [Rgb; 3],
    /// How long one run through them and back is, in units, and where
    /// along it the tube starts.
    period: f64,
    phase: f64,
    /// How much of its colour glows.
    glow: f64,
}

impl Tube {
    /// The colour of the tube at `s` along it, `(ux, uy)` from its middle
    /// in radii: and what of that glows.
    fn colour(&self, s: f64, ux: f64, uy: f64) -> (Rgb, Rgb) {
        let u = s / self.period + self.phase;
        let f = u - u.floor();
        let tri = if f < 0.5 { 2.0 * f } else { 2.0 - 2.0 * f };
        let x = tri * tri * (3.0 - 2.0 * tri) * 2.0;
        let i = (x as usize).min(1);
        let base = palettes::mix(self.stops[i], self.stops[i + 1], x - i as f64);
        // Lighter on the side of the light, darker towards the edges: a
        // soft round band, not a glossy pipe.
        let q2 = ux * ux + uy * uy;
        let lit = ux * LIGHT.0 + uy * LIGHT.1;
        let shade = 1.0 + 0.16 * lit - 0.42 * q2 * q2;
        let colour = base.map(|v| v * shade);
        (colour, colour.map(|v| v * self.glow))
    }
}

/// Smooth noise along one line, -1 to 1, the same for the same `id`.
fn noise1(id: u64, x: f64) -> f64 {
    let i = x.floor();
    let f = x - i;
    let n = i as i64 as u64;
    let a = unit(id, n.wrapping_add(1000)) * 2.0 - 1.0;
    let b = unit(id, n.wrapping_add(1001)) * 2.0 - 1.0;
    let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    a + (b - a) * t
}

/// `a` brought within -π to π.
fn wrap(a: f64) -> f64 {
    a - TAU * (a / TAU).round_ties_even()
}

/// Everything a picture is made from.
///
/// Sizes are in units of the picture's shorter side, so a tube is as fat
/// on a landscape screen as on a portrait one. The tubes are laid out in
/// cells a unit square, from the top left: the same seed gives the same
/// tubes at every size of one shape, and one screen shows the left half of
/// two.
struct Scene {
    tubes: Vec<Tube>,
    ground: [Rgb; 2],
    /// Width and height of the picture in units.
    width: f64,
    height: f64,
}

/// The numbers of a tube's random choices, so each keeps its own.
mod pick {
    pub(super) const CENTRE_X: u64 = 1;
    pub(super) const CENTRE_Y: u64 = 2;
    pub(super) const LAYER: u64 = 3;
    pub(super) const KEY: u64 = 4;
    pub(super) const WIDTH: u64 = 5;
    pub(super) const CAPSULE: u64 = 6;
    pub(super) const LENGTH: u64 = 7;
    pub(super) const HEADING: u64 = 8;
    pub(super) const TURN: u64 = 9;
    pub(super) const WAVE: u64 = 10;
    pub(super) const WAVE_AT: u64 = 11;
    pub(super) const NOISE_AT: u64 = 12;
    pub(super) const HOOK: u64 = 20;
    pub(super) const COLOUR: u64 = 30;
    pub(super) const PERIOD: u64 = 40;
    pub(super) const PHASE: u64 = 41;
}

impl Scene {
    fn new(p: &Params, cancel: Cancel<'_>) -> Result<(Scene, Palette), Cancelled> {
        let thickness = p.thickness.clamp(THICKNESS.0, THICKNESS.1);
        let density = p.density.clamp(DENSITY.0, DENSITY.1);
        let glow = p.glow.clamp(GLOW.0, GLOW.1);
        let mut rng = Random::new(i128::from(p.seed));
        let r_palette = *rng.choice(Palette::ALL);
        let palette = p.palette.unwrap_or(r_palette);
        let seed = mix(rng.getrandbits(64));
        // The way all worms lean, and whether they run up or down.
        let lean = rng.uniform(-0.18, 0.18);
        let col = p.shared.map_or_else(|| palette.colours(), Colours::shared);
        let side = f64::from(p.width.min(p.height));
        let (width, height) = (f64::from(p.width) / side, f64::from(p.height) / side);
        let style = p.style;
        let shape = style.shape();

        let count = (shape.per_cell * density / thickness).round().max(1.0) as i64;
        let columns = width.min(64.0).ceil() as i64;
        let rows = height.min(64.0).ceil() as i64;
        let (mc, mr) = shape.margin;
        let mut tubes = Vec::new();
        for k in -mc..columns + mc {
            cancel.check()?;
            for j in -mr..rows + mr {
                for n in 0..count {
                    let id = place(seed, k, j * 4096 + n);
                    tubes.push(Self::tube(
                        id,
                        (k, j),
                        style,
                        &shape,
                        &col,
                        (thickness, glow, lean),
                    ));
                }
            }
        }
        tubes.sort_by(|a, b| a.layer.cmp(&b.layer).then(a.key.total_cmp(&b.key)));
        Ok((
            Scene {
                tubes,
                ground: col.ground,
                width,
                height,
            },
            palette,
        ))
    }

    /// The tube numbered `id`, its middle in cell `(k, j)`.
    fn tube(
        id: u64,
        (k, j): (i64, i64),
        style: Style,
        shape: &Shape,
        col: &Colours,
        (thickness, glow, lean): (f64, f64, f64),
    ) -> Tube {
        let u = |n: u64| unit(id, n);
        let mut layer = 0;
        let mut at = u(pick::LAYER);
        while layer + 1 < LAYERS && at >= LAYER_SHARE[layer] {
            at -= LAYER_SHARE[layer];
            layer += 1;
        }
        let r = shape.radius * thickness * (0.88 + 0.24 * u(pick::WIDTH)) * LAYER_WIDTH[layer];
        let length = if u(pick::CAPSULE) < shape.capsules {
            r * (3.0 + 6.0 * u(pick::LENGTH))
        } else {
            let x = u(pick::LENGTH);
            let lean_short = if shape.curve > 2.5 { x * x * x } else { x * x };
            shape.length.0 + (shape.length.1 - shape.length.0) * lean_short
        };

        // --- The path: a heading that turns as it goes ---------------------
        let heading = match style {
            Style::Worms => {
                let down = if u(pick::HEADING) < 0.5 {
                    PI / 2.0
                } else {
                    -PI / 2.0
                };
                down + lean
            }
            Style::Ribbons => {
                let back = if u(pick::HEADING) < 0.5 { 0.0 } else { PI };
                back + (u(pick::TURN) - 0.5) * 1.3
            }
            Style::Curls => u(pick::HEADING) * TAU,
        };
        let mut theta = heading + (u(pick::TURN) - 0.5) * 0.8;
        let wave_len = shape.wave.1 + (shape.wave.2 - shape.wave.1) * u(pick::WAVE);
        let wave_at = u(pick::WAVE_AT);
        let noise_at = u(pick::NOISE_AT) * 500.0;
        let tightest = 1.0 / (shape.tightest * r);
        // Hooks: (where it starts, how long, how strongly, which way).
        let mut hooks: Vec<(f64, f64, f64)> = Vec::new();
        for (h, &(chance, least, most)) in shape.hooks.iter().enumerate() {
            let n = pick::HOOK + 4 * h as u64;
            if u(n) >= chance {
                continue;
            }
            let turn = least + (most - least) * u(n + 1);
            // The profile's peak is 1.5 times its mean.
            let least_strength = if shape.tightest > 3.0 { 0.85 } else { 0.6 };
            let strength = tightest / 1.5 * (least_strength + (1.0 - least_strength) * u(n + 2));
            let span = turn / strength;
            if span > 0.8 * length {
                continue;
            }
            let start = if h == 0 {
                length - span - 0.25 * span * u(n + 3)
            } else {
                (length - span) * (0.1 + 0.8 * u(n + 3))
            };
            let way = if u(n + 3) < 0.5 { 1.0 } else { -1.0 };
            hooks.push((start.max(0.0), span, strength * way));
        }
        let ds = STEP * r;
        let steps = (length / ds).ceil().max(1.0) as usize;
        let mut path = Vec::with_capacity(steps + 1);
        let (mut x, mut y) = (0.0, 0.0);
        path.push((x, y));
        // A drifting wave: its own strength, and noise along the tube that
        // changes how strong and how long it is.
        let (calm, stretch) = (mix(id ^ 0xca1d), mix(id ^ 0x57e7));
        let strength = 0.35 + 0.9 * u(pick::WAVE + 100);
        let mut wave = wave_at;
        for i in 0..steps {
            let s = i as f64 * ds;
            let swing = if shape.drift {
                let at = s / (2.2 * wave_len) + noise_at;
                let how = (0.55 + 0.8 * noise1(calm, at)).clamp(0.0, 1.2);
                let long = 1.0 + 0.4 * noise1(stretch, at);
                wave += ds / (wave_len * long);
                strength * how * sin_cos(TAU * wave).0
            } else {
                sin_cos(TAU * (s / wave_len + wave_at)).0
            };
            let mut bend = shape.noise.0 * noise1(id, s / shape.noise.1 + noise_at)
                + shape.wave.0 * swing
                - shape.pull * wrap(theta - heading);
            for &(start, span, strength) in &hooks {
                if s >= start && s < start + span {
                    let v = (s - start) / span;
                    bend += strength * 6.0 * v * (1.0 - v);
                }
            }
            theta += bend.clamp(-tightest, tightest) * ds;
            let (sy, cx) = sin_cos(theta);
            x += cx * ds;
            y += sy * ds;
            path.push((x, y));
        }
        // Its middle where the layout puts it.
        let mid = path[path.len() / 2];
        let (rise_lo, rise_hi) = shape.rise;
        let centre = (
            k as f64 + u(pick::CENTRE_X),
            j as f64 + rise_lo + (rise_hi - rise_lo) * u(pick::CENTRE_Y),
        );
        for pt in &mut path {
            *pt = (pt.0 - mid.0 + centre.0, pt.1 - mid.1 + centre.1);
        }

        // --- Its colours ----------------------------------------------------
        let n = col.bright.len();
        let picks: [Rgb; 3] = if col.ordered {
            // Neighbours along the run: two or three of its colours.
            let span = 0.18 + 0.24 * u(pick::COLOUR + 1);
            let start = u(pick::COLOUR) * (1.0 - span);
            let (a, b) = if u(pick::COLOUR + 2) < 0.5 {
                (start, start + span)
            } else {
                (start + span, start)
            };
            std::array::from_fn(|i| {
                palettes::along(&col.bright, a + (b - a) * i as f64 / 2.0, true)
            })
        } else {
            // Colours in no order do not blend: one of them, from darker to
            // itself and a little towards the colour nearest it.
            let at = (u(pick::COLOUR) * n as f64) as usize % n;
            let c = col.bright[at];
            let norm = |c: Rgb| palettes::with_value(c, 1.0);
            let apart = |a: Rgb| {
                let (a, b) = (norm(a), norm(c));
                (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f64>()
            };
            let near = col
                .bright
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != at)
                .map(|(_, &o)| o)
                .min_by(|a, b| apart(*a).total_cmp(&apart(*b)))
                .unwrap_or(c);
            let run = [palettes::scale(c, 0.68), c, palettes::mix(c, near, 0.45)];
            if u(pick::COLOUR + 2) < 0.5 {
                run
            } else {
                [run[2], run[1], run[0]]
            }
        };
        let dim_at = (u(pick::COLOUR + 3) * 3.0) as usize;
        let (sat, val, dim, glows) = LAYER_LOOK[layer];
        let front = layer + 2 >= LAYERS;
        let (sat, val) = if front {
            (sat * (0.85 + 0.15 * glow), val * (0.8 + 0.2 * glow))
        } else {
            (sat, val)
        };
        let stops = std::array::from_fn(|i| {
            let c = palettes::scale(palettes::saturate(picks[i], sat), val).map(|v| v.max(0.0));
            palettes::mix(c, col.dim[(dim_at + i) % 3], dim)
        });
        let (lo, hi) = match style {
            Style::Worms => (0.6, 1.6),
            Style::Ribbons => (1.0, 2.2),
            Style::Curls => (0.6, 1.3),
        };
        Tube {
            layer,
            key: u(pick::KEY),
            r,
            path,
            stops,
            period: lo + (hi - lo) * u(pick::PERIOD),
            phase: u(pick::PHASE),
            glow: glows * (0.35 + 0.65 * glow.min(1.0)),
        }
    }

    /// How many tubes show in the picture.
    fn count(&self) -> usize {
        self.tubes
            .iter()
            .filter(|t| {
                t.path.iter().any(|&(x, y)| {
                    x > -t.r && x < self.width + t.r && y > -t.r && y < self.height + t.r
                })
            })
            .count()
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Rows drawn at a time by one thread.
const BAND: usize = 16;
/// Bytes kept per pixel: the colour and what of it glows.
const KEPT: usize = 6;

/// A straight piece of a tube's path, in pixels.
#[derive(Clone, Copy)]
struct Seg {
    a: (f64, f64),
    b: (f64, f64),
    /// How far along the tube it starts and ends, in units.
    s0: f64,
    s1: f64,
    /// Which tube.
    tube: u32,
}

impl Seg {
    /// From `p` to the nearest point of the piece, and how far along the
    /// tube that point is.
    fn near(&self, p: (f64, f64)) -> (f64, f64, f64) {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let (px, py) = (p.0 - self.a.0, p.1 - self.a.1);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            ((px * dx + py * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (px - t * dx, py - t * dy, self.s0 + t * (self.s1 - self.s0))
    }
}

/// One pass of a tube over a pixel: the nearest point of its path.
#[derive(Clone, Copy, Default)]
struct Pass {
    /// The start of the last piece of the pass that reached the pixel.
    last: f64,
    /// How far along the tube the nearest point is.
    s: f64,
    /// From there to the pixel, in pixels.
    vx: f64,
    vy: f64,
}

impl Pass {
    fn d2(&self) -> f64 {
        self.vx * self.vx + self.vy * self.vy
    }
}

/// What one tube does to one pixel: the passes of its body over it, and
/// those of its shadow.
#[derive(Clone, Copy)]
struct Touch {
    px: u32,
    body: [Pass; 3],
    bodies: u8,
    shadow: [Pass; 4],
    shadows: u8,
}

/// Note `piece` (starting `s0` along the tube, `(vx, vy, s)` from
/// [`Seg::near`]) in the passes `list`: in the last one if it follows on
/// from it, else as a new one; past `list.len()` the oldest goes.
fn note(list: &mut [Pass], count: &mut u8, s0: f64, (vx, vy, s): (f64, f64, f64), gap: f64) {
    let n = *count as usize;
    if n > 0 && s0 - list[n - 1].last <= gap {
        let pass = &mut list[n - 1];
        pass.last = s0;
        if vx * vx + vy * vy < pass.d2() {
            (pass.s, pass.vx, pass.vy) = (s, vx, vy);
        }
        return;
    }
    let n = if n == list.len() {
        list.copy_within(1.., 0);
        n - 1
    } else {
        n
    };
    list[n] = Pass {
        last: s0,
        s,
        vx,
        vy,
    };
    *count = (n + 1) as u8;
}

/// What a thread keeps while it draws a band.
struct Scratch {
    /// The colour so far, and what of it glows.
    colour: Vec<Rgb>,
    glowing: Vec<Rgb>,
    /// For every pixel of the band, its [`Touch`] in `touched`, if any.
    slot: Vec<u32>,
    touched: Vec<Touch>,
}

const UNTOUCHED: u32 = u32::MAX;

impl Scratch {
    fn new(w: usize) -> Scratch {
        Scratch {
            colour: vec![[0.0; 3]; w * BAND],
            glowing: vec![[0.0; 3]; w * BAND],
            slot: vec![UNTOUCHED; w * BAND],
            touched: Vec::new(),
        }
    }

    fn touch(&mut self, px: usize) -> &mut Touch {
        let mut at = self.slot[px] as usize;
        if self.slot[px] == UNTOUCHED {
            at = self.touched.len();
            self.slot[px] = at as u32;
            self.touched.push(Touch {
                px: px as u32,
                body: [Pass::default(); 3],
                bodies: 0,
                shadow: [Pass::default(); 4],
                shadows: 0,
            });
        }
        &mut self.touched[at]
    }
}

/// The picture's size.
#[derive(Clone, Copy)]
struct Frame {
    w: usize,
    h: usize,
    /// Pixels per unit.
    k: f64,
}

impl Scene {
    /// The pieces of every tube, back to front, in pixels, and for each band
    /// of rows the pieces that reach into it.
    fn pieces(&self, fr: Frame) -> (Vec<Seg>, Vec<Vec<u32>>) {
        let (wf, hf) = (fr.w as f64, fr.h as f64);
        let bands = fr.h.div_ceil(BAND);
        let mut segs = Vec::new();
        let mut lists = vec![Vec::new(); bands];
        for (t, tube) in self.tubes.iter().enumerate() {
            let r = tube.r * fr.k;
            let pad = r * (1.0 + SOFT) + r * (SHADOW.0.abs() + SHADOW.1.abs()) + 1.0;
            let ds = STEP * tube.r;
            for (i, pair) in tube.path.windows(2).enumerate() {
                let a = (pair[0].0 * fr.k, pair[0].1 * fr.k);
                let b = (pair[1].0 * fr.k, pair[1].1 * fr.k);
                let (y0, y1) = (a.1.min(b.1) - pad, a.1.max(b.1) + pad);
                if a.0.max(b.0) + pad < 0.0 || a.0.min(b.0) - pad > wf || y1 < 0.0 || y0 > hf {
                    continue;
                }
                let n = segs.len() as u32;
                segs.push(Seg {
                    a,
                    b,
                    s0: i as f64 * ds,
                    s1: (i + 1) as f64 * ds,
                    tube: t as u32,
                });
                let first = (y0.max(0.0) as usize / BAND).min(bands - 1);
                let last = (y1.min(hf - 1.0).max(0.0) as usize / BAND).min(bands - 1);
                for list in &mut lists[first..=last] {
                    list.push(n);
                }
            }
        }
        (segs, lists)
    }

    /// Draw band `band` of the picture into `out` ([`KEPT`] bytes a pixel).
    fn band(
        &self,
        fr: Frame,
        band: usize,
        segs: &[Seg],
        list: &[u32],
        out: &mut [u8],
        sc: &mut Scratch,
    ) {
        let row0 = band * BAND;
        let rows = BAND.min(fr.h - row0);
        let w = fr.w;
        // The ground: a faint gradient from top to bottom.
        let [top, bottom] = self.ground;
        for r in 0..rows {
            let v = (row0 + r) as f64 / (fr.h.max(2) - 1) as f64;
            let g = palettes::mix(top, bottom, v);
            sc.colour[r * w..(r + 1) * w].fill(g);
            sc.glowing[r * w..(r + 1) * w].fill([0.0; 3]);
        }
        let mut i = 0;
        while i < list.len() {
            let t = segs[list[i] as usize].tube;
            let mut j = i;
            while j < list.len() && segs[list[j] as usize].tube == t {
                j += 1;
            }
            self.tube_in_band(fr, row0, rows, t as usize, segs, &list[i..j], sc);
            i = j;
        }
        for (n, (c, g)) in sc.colour[..rows * w]
            .iter()
            .zip(&sc.glowing[..rows * w])
            .enumerate()
        {
            let (x, y) = (n % w, row0 + n / w);
            // A slow change of colour would show as steps, 256 levels
            // being few: each pixel is rounded up or down by chance.
            let chance = place(0x7a91e, x as i64, y as i64);
            let (shown, glows) = out[n * KEPT..(n + 1) * KEPT].split_at_mut(3);
            for (ch, ((byte, glow), (v, gv))) in
                shown.iter_mut().zip(glows).zip(c.iter().zip(g)).enumerate()
            {
                let nudge = unit(chance, ch as u64) - 0.5;
                *byte = (v * 255.0 + nudge).round_ties_even().clamp(0.0, 255.0) as u8;
                *glow = (gv * 255.0).round_ties_even().clamp(0.0, 255.0) as u8;
            }
        }
    }

    /// Draw tube `t`, whose pieces in the band are `list`, over what the
    /// band holds.
    #[allow(clippy::too_many_arguments)]
    fn tube_in_band(
        &self,
        fr: Frame,
        row0: usize,
        rows: usize,
        t: usize,
        segs: &[Seg],
        list: &[u32],
        sc: &mut Scratch,
    ) {
        let tube = &self.tubes[t];
        let r = tube.r * fr.k;
        // Within this the body covers a pixel, with a pixel's ramp at the
        // edge; within that its shadow reaches.
        let body = r + 0.5;
        let reach = r * (1.0 + SOFT);
        let (ox, oy) = (SHADOW.0 * r, SHADOW.1 * r);
        let gap = GAP * tube.r;
        let w = fr.w;
        let (wf, y_lo, y_hi) = (w as f64, row0 as f64, (row0 + rows) as f64);
        let visit = |seg: &Seg, (sx, sy): (f64, f64), radius: f64, sc: &mut Scratch, shadow| {
            let x0 = (seg.a.0.min(seg.b.0) + sx - radius).floor().max(0.0);
            let x1 = (seg.a.0.max(seg.b.0) + sx + radius).ceil().min(wf);
            let y0 = (seg.a.1.min(seg.b.1) + sy - radius).floor().max(y_lo);
            let y1 = (seg.a.1.max(seg.b.1) + sy + radius).ceil().min(y_hi);
            if x0 >= x1 || y0 >= y1 {
                return;
            }
            let r2 = radius * radius;
            for y in y0 as usize..y1 as usize {
                let py = y as f64 + 0.5 - sy;
                for x in x0 as usize..x1 as usize {
                    let near = seg.near((x as f64 + 0.5 - sx, py));
                    if near.0 * near.0 + near.1 * near.1 >= r2 {
                        continue;
                    }
                    let touch = sc.touch((y - row0) * w + x);
                    if shadow {
                        note(&mut touch.shadow, &mut touch.shadows, seg.s0, near, gap);
                    } else {
                        note(&mut touch.body, &mut touch.bodies, seg.s0, near, gap);
                    }
                }
            }
        };
        for &n in list {
            visit(&segs[n as usize], (ox, oy), reach, sc, true);
        }
        for &n in list {
            visit(&segs[n as usize], (0.0, 0.0), body, sc, false);
        }

        let dark = |d2: f64| {
            let x = ((reach - d2.sqrt()) / (reach - 0.7 * r)).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        for touch in &sc.touched {
            let px = touch.px as usize;
            let shadows = &touch.shadow[..touch.shadows as usize];
            let under = shadows.iter().map(|s| dark(s.d2())).fold(0.0, f64::max);
            let (mut c, mut g) = (sc.colour[px], sc.glowing[px]);
            c = c.map(|v| v * (1.0 - SHADE * under));
            g = g.map(|v| v * (1.0 - SHADE * under));
            for pass in &touch.body[..touch.bodies as usize] {
                let cover = (body - pass.d2().sqrt()).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                // Only a later pass of the tube shades an earlier one.
                let on = shadows
                    .iter()
                    .filter(|s| s.s > pass.s + gap)
                    .map(|s| dark(s.d2()))
                    .fold(0.0, f64::max);
                let (colour, glowing) = tube.colour(pass.s, pass.vx / r, pass.vy / r);
                let lit = 1.0 - SHADE * on;
                c = mix3(c, colour.map(|v| v * lit), cover);
                g = mix3(g, glowing.map(|v| v * lit), cover);
            }
            sc.colour[px] = c;
            sc.glowing[px] = g;
        }
        for touch in &sc.touched {
            sc.slot[touch.px as usize] = UNTOUCHED;
        }
        sc.touched.clear();
    }

    /// Draw all bands on all cores.
    fn draw(&self, fr: Frame, cancel: Cancel<'_>) -> Result<Vec<u8>, Cancelled> {
        let (segs, lists) = self.pieces(fr);
        cancel.check()?;
        let mut out = vec![0u8; fr.w * fr.h * KEPT];
        let stop = AtomicBool::new(false);
        let bands = Mutex::new(out.chunks_mut(fr.w * BAND * KEPT).enumerate());
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    let mut sc = Scratch::new(fr.w);
                    loop {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let Some((b, chunk)) =
                            bands.lock().unwrap_or_else(PoisonError::into_inner).next()
                        else {
                            return;
                        };
                        if cancel.check().is_err() {
                            stop.store(true, Ordering::Relaxed);
                            return;
                        }
                        self.band(fr, b, &segs, &lists[b], chunk, &mut sc);
                    }
                });
            }
        });
        if stop.load(Ordering::Relaxed) {
            return Err(Cancelled);
        }
        cancel.check()?;
        Ok(out)
    }
}

/// `a` blended towards `b` by `t`.
fn mix3(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// Render a picture. Returns the image and what it contains.
///
/// # Errors
///
/// [`RenderError::Cancelled`] if `cancel` was set, [`RenderError::TooSmall`]
/// below 4 pixels a side.
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<(Image, Summary), RenderError> {
    crate::check_size(p.width, p.height)?;
    render_at(p, p.width, p.height, *cancel)
}

/// Render a quick, smaller copy of the picture `p` describes, `width` pixels
/// wide (never larger than the picture itself).
///
/// The tubes are those of the full size, drawn smaller; the glow and the
/// grain are made at the small size. For previews.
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

/// The picture `p`, drawn on `out_w` x `out_h` pixels.
fn render_at(
    p: &Params,
    out_w: u32,
    out_h: u32,
    cancel: Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    cancel.check()?;
    let (scene, palette) = Scene::new(p, cancel)?;
    let summary = Summary {
        palette,
        shared: p.shared,
        style: p.style,
        tubes: scene.count(),
    };
    cancel.check()?;
    let (w, h) = (out_w as usize, out_h as usize);
    let kept = scene.draw(
        Frame {
            w,
            h,
            k: f64::from(out_h) / scene.height,
        },
        cancel,
    )?;
    drop(scene);
    let mut colour = vec![0u8; w * h * 3];
    let mut glowing = vec![0u8; w * h * 3];
    for (n, px) in kept.as_chunks::<KEPT>().0.iter().enumerate() {
        colour[n * 3..n * 3 + 3].copy_from_slice(&px[..3]);
        glowing[n * 3..n * 3 + 3].copy_from_slice(&px[3..]);
    }
    drop(kept);
    cancel.check()?;

    // --- A soft glow around the bright tubes in front ------------------------
    let img = pil::from_bytes("RGB", out_w, out_h, &colour);
    drop(colour);
    let glow = p.glow.clamp(GLOW.0, GLOW.1);
    let img = if glow > 0.0 {
        let so = f64::from(out_h) / 1080.0;
        let small = pil::resize(
            &pil::from_bytes("RGB", out_w, out_h, &glowing),
            (out_w / 4).max(1),
            (out_h / 4).max(1),
            Resample::Bilinear,
        );
        let soft = |radius: f64, gain: f64| {
            let blurred = pil::resize(
                &pil::gaussian_blur(&small, radius * so),
                out_w,
                out_h,
                Resample::Bicubic,
            );
            pil::point(&blurred, move |v| f64::from(v) * gain * glow)
        };
        let wide = soft(7.0, 0.32);
        let tight = soft(2.0, 0.22);
        pil::screen(&img, &pil::screen(&wide, &tight))
    } else {
        img
    };
    drop(glowing);
    cancel.check()?;

    let noise = pil::convert(&pil::noise(out_w, out_h, 14.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((img, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small(seed: i64, style: Style) -> Params {
        Params {
            width: 192,
            height: 54,
            seed,
            style,
            grain: Grain::Flat,
            ..Params::default()
        }
    }

    #[test]
    fn the_seed_palette_is_the_one_rendered() {
        for seed in [1, 2, 3, 40] {
            let (_, summary) = render(&small(seed, Style::Worms), &Cancel::NEVER).unwrap();
            assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let shared = Params {
            shared: palettes::shared("viridis"),
            ..small(3, Style::Worms)
        };
        let (a, sa) = render(&small(3, Style::Worms), &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!((sa.palette, sa.tubes), (sb.palette, sb.tubes));
        assert!(sb.to_string().starts_with("viridis, "));
    }

    #[test]
    fn names_round_trip() {
        for &p in Palette::ALL {
            assert_eq!(Palette::from_name(p.name()), Some(p));
        }
        for &s in Style::ALL {
            assert_eq!(Style::from_name(s.name()), Some(s));
        }
        assert_eq!(Palette::from_name("lagoon"), None);
        assert_eq!(Style::from_name("knots"), None);
    }

    #[test]
    fn too_small_is_an_error() {
        let p = Params {
            width: 3,
            height: 40,
            ..Params::default()
        };
        assert!(matches!(
            render(&p, &Cancel::NEVER),
            Err(RenderError::TooSmall { .. })
        ));
    }

    #[test]
    fn a_draft_has_the_asked_width_and_the_same_tubes() {
        for &style in Style::ALL {
            let p = Params {
                width: 960,
                height: 270,
                ..small(7, style)
            };
            let (img, draft) = render_draft(&p, 240, &Cancel::NEVER).unwrap();
            assert_eq!(pil::size(&img), (240, 67));
            let (_, full) = render(&p, &Cancel::NEVER).unwrap();
            assert_eq!(draft, full);
            assert!(full.tubes > 3, "{style:?}: {full}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_picture() {
        for &style in Style::ALL {
            let (a, _) = render(&small(5, style), &Cancel::NEVER).unwrap();
            let (b, _) = render(&small(5, style), &Cancel::NEVER).unwrap();
            assert_eq!(pil::bytes(&a), pil::bytes(&b));
            let (c, _) = render(&small(6, style), &Cancel::NEVER).unwrap();
            assert_ne!(pil::bytes(&a), pil::bytes(&c));
        }
    }

    #[test]
    fn a_summary_names_its_tubes() {
        let summary = Summary {
            palette: Palette::Ember,
            shared: None,
            style: Style::Curls,
            tubes: 357,
        };
        assert_eq!(summary.to_string(), "ember, 357 curls");
    }

    /// No bend is tighter than a tube can take without folding into
    /// itself, and the steps along a path are even.
    #[test]
    fn paths_bend_no_tighter_than_the_tubes_allow() {
        for &style in Style::ALL {
            let (scene, _) = Scene::new(&small(4, style), Cancel::NEVER).unwrap();
            for tube in &scene.tubes {
                let ds = STEP * tube.r;
                for w in tube.path.windows(3) {
                    let (a, b) = (
                        (w[1].0 - w[0].0, w[1].1 - w[0].1),
                        (w[2].0 - w[1].0, w[2].1 - w[1].1),
                    );
                    let la = (a.0 * a.0 + a.1 * a.1).sqrt();
                    assert!((la - ds).abs() < 1e-9 * ds.max(1.0) + 1e-12, "{style:?}");
                    let cross = (a.0 * b.1 - a.1 * b.0) / (ds * ds);
                    // The turn of one step, against the tightest allowed.
                    let tightest = style.shape().tightest;
                    assert!(cross.abs() <= ds / (tightest * tube.r) + 1e-9, "{style:?}");
                }
            }
        }
    }

    /// The tubes are drawn the same whether one thread or many draw them:
    /// every band is drawn from the same pieces in the same order.
    #[test]
    fn the_bands_list_the_pieces_in_drawing_order() {
        let (scene, _) = Scene::new(&small(2, Style::Curls), Cancel::NEVER).unwrap();
        let (segs, lists) = scene.pieces(Frame {
            w: 192,
            h: 54,
            k: 54.0,
        });
        for list in &lists {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
        }
        assert!(segs.windows(2).all(|w| w[0].tube <= w[1].tube));
    }
}
