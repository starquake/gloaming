//! Metropolis: a neon city at night, seen from above at an angle.
//!
//! The seed lays out streets and blocks, splits every block into lots and
//! puts a building on most of them: low ones in the quiet parts, towers
//! where the city is dense. The picture is an isometric view of it: every
//! building a box of dark glass with lit windows, some with neon along
//! their edges or a sign down a wall, over streets with lamps and traffic:
//! cars, a police car or a fire engine among them, more cars flying above
//! the streets, and a hyperloop in its tube over some of the avenues. A
//! large lot now and then holds a stadium or a power plant, the quays of the
//! harbour their containers and cranes, the water its boats; some roofs carry
//! a screen, a helicopter hovers over a tower here and there, and an airship
//! hangs over it all.
//! A park, a square and, in the harbour, water with bridges fill the rest.
//!
//! That is the classic [`Style`]. The cyberpunk one draws the same city
//! with other walls, roofs, signs and light: `metropolis/cyberpunk.rs`.
//!
//! As in [`crate::topo`], everything is drawn by hand and the arithmetic
//! keeps to what IEEE 754 defines exactly, so the same seed gives the same
//! city on every platform. The view needs no angles at all: one step along
//! a street is two pixels across and one down.

use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image, Resample};
use crate::pymath::{Rgb, hexc, lerp_col, smoothstep};
use crate::pyrandom::Random;
use crate::{Cancel, RenderError};

mod cyberpunk;

/// The colour schemes, in the order the seed picks from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    /// Pink, cyan and violet neon over a violet night.
    Neon,
    /// Orange, red and gold over a brown night.
    Ember,
    /// Cyan, blue and white over a navy night.
    Ice,
    /// Green, lime and teal over a dark green night.
    Toxic,
    /// Pink, orange and yellow over a plum night.
    Sunset,
    /// White and pale blue only, like a model under one lamp.
    Mono,
}

/// What a palette is made of.
#[derive(Clone)]
struct Colours {
    /// The ground between everything.
    ground: Rgb,
    /// The road surface.
    road: Rgb,
    /// The walls: the darker side and the lighter side.
    wall: [Rgb; 2],
    /// A roof.
    roof: Rgb,
    /// The neon along edges and on signs.
    neon: Vec<Rgb>,
    /// The light in windows.
    windows: Vec<Rgb>,
    /// Water and a park.
    water: Rgb,
    park: Rgb,
}

impl Palette {
    /// Every palette, in the order the seed picks from.
    pub const ALL: &[Palette] = &[
        Palette::Neon,
        Palette::Ember,
        Palette::Ice,
        Palette::Toxic,
        Palette::Sunset,
        Palette::Mono,
    ];

    /// The name `--palette` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Palette::Neon => "neon",
            Palette::Ember => "ember",
            Palette::Ice => "ice",
            Palette::Toxic => "toxic",
            Palette::Sunset => "sunset",
            Palette::Mono => "mono",
        }
    }

    /// The palette called `name` (see [`Palette::name`]).
    pub fn from_name(name: &str) -> Option<Palette> {
        Self::ALL.iter().copied().find(|p| p.name() == name)
    }

    fn colours(self) -> Colours {
        let list = |cs: &[&str]| cs.iter().map(|c| hexc(c)).collect::<Vec<Rgb>>();
        let (base, neon, windows) = match self {
            Palette::Neon => (
                [
                    "#06050d", "#0f0d20", "#0e0c22", "#181436", "#14112c", "#061428", "#0a1a14",
                ],
                list(&["#ff2fa8", "#22e0ff", "#9a5cff", "#ff5cf0", "#3c8cff"]),
                list(&["#ffd27a", "#7ae8ff", "#ff8ad8", "#fff3d0"]),
            ),
            Palette::Ember => (
                [
                    "#080403", "#170c08", "#170b07", "#25120a", "#1e0f09", "#0a0c16", "#12140a",
                ],
                list(&["#ff6a1e", "#ff2e2e", "#ffc23c", "#ff8a3c"]),
                list(&["#ffd08a", "#ffb04a", "#fff0d0", "#ff7a4a"]),
            ),
            Palette::Ice => (
                [
                    "#03060e", "#0a1426", "#091226", "#0f1e3e", "#0c1832", "#041230", "#071a1c",
                ],
                list(&["#28d8ff", "#3c7cff", "#e8f6ff", "#6cf0e0"]),
                list(&["#d8f2ff", "#8ad8ff", "#ffffff", "#9ab8ff"]),
            ),
            Palette::Toxic => (
                [
                    "#030805", "#0a180e", "#09160d", "#0f2616", "#0c1e12", "#04141a", "#0a200c",
                ],
                list(&["#4cff5c", "#c8ff3c", "#1ce0b0", "#8cff9a"]),
                list(&["#e0ffa0", "#9affc0", "#f4ffd8", "#5cffa0"]),
            ),
            Palette::Sunset => (
                [
                    "#09040d", "#190c20", "#190b20", "#2a1232", "#220f28", "#0c0c2a", "#161410",
                ],
                list(&["#ff3c8c", "#ff7a3c", "#ffd03c", "#c84cff"]),
                list(&["#ffc27a", "#ff9aa8", "#fff0c8", "#ffb04a"]),
            ),
            Palette::Mono => (
                [
                    "#04060a", "#0d121c", "#0d121c", "#171f2e", "#131a26", "#060c1a", "#0c1414",
                ],
                list(&["#e8f0ff", "#9ab4e8", "#ffffff"]),
                list(&["#f0f4ff", "#c8d8ff", "#ffffff"]),
            ),
        };
        let [ground, road, dark, light, roof, water, park] = base.map(hexc);
        Colours {
            ground,
            road,
            wall: [dark, light],
            roof,
            neon,
            windows,
            water,
            park,
        }
    }
}

impl Colours {
    /// A night city in a shared palette: dark stone of the palette's own
    /// hue, water leaning blue and parks green as in the own palettes, the
    /// palette's most colourful colours at full strength as neon, and paler
    /// ones with a warm white in the windows.
    fn shared(shared: &Shared) -> Colours {
        // As light as the own palettes' stone, whatever the hue.
        let shade = |l: f64| shared.dark(l, 0.6);
        // The palette's light, and a near-white of it as the own palettes
        // have, so a palette of one hue still shows white edges.
        let mut neon = shared.lights(4);
        neon.push(palettes::mix(neon[0], [1.0; 3], 0.65));
        let mut windows: Vec<Rgb> = shared
            .lights(3)
            .into_iter()
            .map(|c| palettes::mix(c, [1.0; 3], 0.45))
            .collect();
        windows.push(palettes::mix([1.0, 0.94, 0.8], neon[0], 0.12));
        Colours {
            ground: shared.dark(0.022, 0.5),
            road: shared.dark(0.054, 0.5),
            wall: [shade(0.05), shade(0.088)],
            roof: shade(0.07),
            neon,
            windows,
            water: palettes::mix(shade(0.06), [0.02, 0.07, 0.16], 0.6),
            park: palettes::mix(shade(0.05), [0.04, 0.1, 0.06], 0.6),
        }
    }
}

/// What kind of city it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum District {
    /// Clusters of towers with lower streets between them.
    #[default]
    Downtown,
    /// Tall buildings all over.
    Highrise,
    /// A city on the water, with quays and bridges.
    Harbour,
}

impl District {
    /// Every district, the usual one first.
    pub const ALL: &[District] = &[District::Downtown, District::Highrise, District::Harbour];

    /// The name `--district` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            District::Downtown => "downtown",
            District::Highrise => "highrise",
            District::Harbour => "harbour",
        }
    }

    /// The district called `name` (see [`District::name`]).
    pub fn from_name(name: &str) -> Option<District> {
        Self::ALL.iter().copied().find(|d| d.name() == name)
    }
}

/// How the city is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// Clean boxes of dark glass, their edges drawn as lines.
    #[default]
    Classic,
    /// Worn walls, signs and roofs full of machinery, lit by the light
    /// that spreads through the streets and the fog in them.
    Cyberpunk,
}

impl Style {
    /// Every style, the usual one first.
    pub const ALL: &[Style] = &[Style::Classic, Style::Cyberpunk];

    /// The name `--style` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Style::Classic => "classic",
            Style::Cyberpunk => "cyberpunk",
        }
    }

    /// The style called `name` (see [`Style::name`]).
    pub fn from_name(name: &str) -> Option<Style> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }
}

/// The range of [`Params::height`].
pub const HEIGHT: (f64, f64) = (0.5, 1.6);
/// The range of [`Params::lights`].
pub const LIGHTS: (f64, f64) = (0.1, 1.0);
/// The range of [`Params::glow`].
pub const GLOW: (f64, f64) = (0.0, 1.5);

/// One extra: something laid over the city, or a way of looking at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fx {
    /// Rain in the air, and wet streets and water that mirror the lights.
    Rain,
    /// The far city fades into a lit haze.
    Haze,
    /// Sharp in a band across the middle and out of focus above and
    /// below, where the lights turn into soft discs.
    Bokeh,
    /// Beams of light from some roofs into the night.
    Searchlights,
    /// A lens: streaks of light across the brightest lights.
    Lens,
    /// Chromatic aberration: colour fringes that grow towards the sides.
    Aberration,
}

impl Fx {
    /// Every extra, in the order the names are listed.
    pub const ALL: [Fx; 6] = [
        Fx::Rain,
        Fx::Haze,
        Fx::Bokeh,
        Fx::Searchlights,
        Fx::Lens,
        Fx::Aberration,
    ];

    /// The name `--fx` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            Fx::Rain => "rain",
            Fx::Haze => "haze",
            Fx::Bokeh => "bokeh",
            Fx::Searchlights => "searchlights",
            Fx::Lens => "lens",
            Fx::Aberration => "chromatic-aberration",
        }
    }

    /// The extra called `name` (see [`Fx::name`]).
    pub fn from_name(name: &str) -> Option<Fx> {
        Fx::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// An amount for each extra, in the order of [`Fx::ALL`].
pub type FxAmounts = [f64; Fx::ALL.len()];

/// The most of an extra: twice its usual strength.
pub const FX_MOST: f64 = 2.0;

/// A set of extras.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FxSet(u8);

impl FxSet {
    /// No extras.
    pub const NONE: FxSet = FxSet(0);
    /// Every extra.
    pub const ALL: FxSet = FxSet((1 << Fx::ALL.len()) - 1);

    /// Whether `fx` is in the set.
    pub fn contains(self, fx: Fx) -> bool {
        self.0 & (1 << fx as u8) != 0
    }

    /// The set with `fx` added.
    #[must_use]
    pub fn with(self, fx: Fx) -> FxSet {
        FxSet(self.0 | (1 << fx as u8))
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
    /// The names that are not extras.
    pub fn parse(text: &str) -> Result<FxSet, Vec<String>> {
        let wanted: Vec<&str> = text
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        if wanted.contains(&"all") {
            return Ok(FxSet::ALL);
        }
        let unknown: Vec<String> = wanted
            .iter()
            .filter(|n| Fx::from_name(n).is_none())
            .map(|n| (*n).to_owned())
            .collect();
        if !unknown.is_empty() {
            return Err(unknown);
        }
        Ok(wanted
            .into_iter()
            .filter_map(Fx::from_name)
            .fold(FxSet::NONE, FxSet::with))
    }
}

/// What to render.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the picture scale with it.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same city.
    pub seed: i64,
    /// `None`: the seed picks.
    pub palette: Option<Palette>,
    /// A shared palette, used instead of `palette` when set. The seed
    /// still makes its own pick first, so nothing else changes.
    pub shared: Option<&'static Shared>,
    /// The kind of city.
    pub district: District,
    /// How tall the towers are, as a share of the usual ([`HEIGHT`]).
    pub height_scale: f64,
    /// How many windows are lit, from a sleeping city to one wide awake
    /// ([`LIGHTS`]).
    pub lights: f64,
    /// Strength of the glow around the lights ([`GLOW`]).
    pub glow: f64,
    /// Whether there are cars in the streets, a police car and a fire
    /// engine among them, and boats on the water. Between the tallest
    /// towers the streets are out of sight, so the apps switch this and
    /// `flying` together: then it always shows.
    pub traffic: bool,
    /// Whether cars fly over the streets.
    pub flying: bool,
    /// The hour of the day, 0-24: daylight on the walls, dusk, the lit
    /// evening, the dark small hours. `None` is the classic picture: a
    /// night with every light on, which is not any hour.
    pub hour: Option<f64>,
    /// Sunrise and sunset in hours, used with `hour` (default about
    /// 06:45 and 19:30).
    pub daylight: Option<(f64, f64)>,
    /// Whether a hyperloop runs through the city: a glass tube on pylons
    /// over some of the avenues, with trains in it.
    pub hyperloop: bool,
    /// The extras laid over the city.
    pub fx: FxSet,
    /// How much of each extra in `fx`, in the order of [`Fx::ALL`]: 1 is
    /// its usual strength, up to [`FX_MOST`]; none of it at 0.
    pub fx_amount: FxAmounts,
    /// How the city is drawn.
    pub style: Style,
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
            district: District::Downtown,
            height_scale: 1.0,
            lights: 0.55,
            glow: 1.0,
            traffic: true,
            hour: None,
            daylight: None,
            flying: true,
            hyperloop: true,
            fx: FxSet::NONE,
            fx_amount: [1.0; Fx::ALL.len()],
            style: Style::Classic,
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
    /// How many buildings stand in the picture.
    pub buildings: usize,
    /// How many floors the tallest of them has.
    pub floors: u32,
}

impl std::fmt::Display for Summary {
    /// `neon, 412 buildings, tallest 61 floors`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}, {} buildings, tallest {} floors",
            self.shared.map_or(self.palette.name(), |s| s.name),
            self.buildings,
            self.floors
        )
    }
}

/// The palette a seed picks when none is set: the first choice the picture
/// makes.
pub fn seed_palette(seed: i64) -> Palette {
    *Random::new(i128::from(seed)).choice(Palette::ALL)
}

// ---------------------------------------------------------------------------
// Numbers from a place
// ---------------------------------------------------------------------------

/// A well-mixed number from three, so that every place in the city has its
/// own without anything being drawn in order.
fn mix(a: u64, b: i64, c: i64) -> u64 {
    let mut z = a
        .wrapping_add((b as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((c as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 0 up to 1 from a mixed number.
fn unit(z: u64) -> f64 {
    (z >> 11) as f64 / 9_007_199_254_740_992.0
}

/// A run of numbers for one thing in the city.
struct Dice(u64);

impl Dice {
    fn at(seed: u64, a: i64, b: i64, what: u64) -> Dice {
        Dice(mix(seed ^ what.wrapping_mul(0xD6E8_FEB8_6659_FD93), a, b))
    }

    /// The next number, 0 up to 1.
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        unit(mix(self.0, 1, 2))
    }

    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.roll()
    }

    /// 0 up to `n`.
    fn below(&mut self, n: usize) -> usize {
        ((self.roll() * n as f64) as usize).min(n.saturating_sub(1))
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

// ---------------------------------------------------------------------------
// The city
// ---------------------------------------------------------------------------

/// Pixels across for one step along a street, in a picture 1080 high. A
/// step is half as many pixels down, and a storey of a step as many up.
const STEP: f64 = 30.0;
/// The height of a floor, in steps.
const FLOOR: f64 = 0.2;
/// No building is taller than this many steps, whatever the settings.
const TALLEST: f64 = 26.0;

/// The side, in steps, of the squares the sky is cut into: over each
/// there may hang one airship.
const AIR_CELL: i64 = 22;

/// What stands on a lot.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Use {
    Building(f64),
    Park,
    Square,
    /// A pitch under floodlights, with stands around it.
    Stadium,
    /// A power plant: a hall and its chimneys.
    Plant,
    /// In the water, or cut by it.
    Empty,
}

/// A piece of a block, in whole steps: `u0 <= u < u1`, `v0 <= v < v1`.
#[derive(Clone, Copy, Debug)]
struct Lot {
    u0: i64,
    v0: i64,
    u1: i64,
    v1: i64,
    what: Use,
}

/// The plan of the city: streets, blocks, lots and how dense it is where.
struct City {
    seed: u64,
    district: District,
    /// How many steps from one street to the next, each way.
    every: (i64, i64),
    /// Where the density and the water come from.
    shift: (f64, f64),
    height_scale: f64,
}

impl City {
    fn new(rng: &mut Random, seed: i64, district: District, height_scale: f64) -> City {
        let every = (*rng.choice(&[5i64, 6, 7]), *rng.choice(&[4i64, 5, 6]));
        let shift = (rng.uniform(0.0, 512.0), rng.uniform(0.0, 512.0));
        City {
            seed: mix(0x6C6F_616D, seed, 77),
            district,
            every,
            shift,
            height_scale,
        }
    }

    /// Smooth noise, 0-1, changing over about `size` steps.
    fn noise(&self, u: f64, v: f64, size: f64, what: i64) -> f64 {
        let (x, y) = ((u + self.shift.0) / size, (v + self.shift.1) / size);
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let at = |dx: i64, dy: i64| {
            unit(mix(
                self.seed.wrapping_add(what as u64),
                xi as i64 + dx,
                yi as i64 + dy,
            ))
        };
        let top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
        let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
        top + (bottom - top) * sy
    }

    /// How dense the city is at a place, 0-1.
    fn density(&self, u: f64, v: f64) -> f64 {
        let broad = self.noise(u, v, 22.0, 1);
        let fine = self.noise(u, v, 9.0, 2);
        (broad * 0.72 + fine * 0.28).clamp(0.0, 1.0)
    }

    /// Whether a step of ground is water.
    fn water(&self, i: i64, j: i64) -> bool {
        if self.district != District::Harbour {
            return false;
        }
        let (u, v) = (i as f64 + 0.5, j as f64 + 0.5);
        let sea = self.noise(u, v, 34.0, 3) * 0.75 + self.noise(u, v, 13.0, 4) * 0.25;
        // A band of the noise: a river winding through, wider here and
        // narrower there, with a basin now and then.
        (sea - 0.5).abs() < 0.075
    }

    fn street(&self, i: i64, j: i64) -> bool {
        i.rem_euclid(self.every.0) == 0 || j.rem_euclid(self.every.1) == 0
    }

    /// A street that crosses the water on a bridge.
    fn bridge(&self, i: i64, j: i64) -> bool {
        (i.rem_euclid(self.every.0) == 0 && i.div_euclid(self.every.0).rem_euclid(3) == 0)
            || (j.rem_euclid(self.every.1) == 0 && j.div_euclid(self.every.1).rem_euclid(4) == 1)
    }

    /// Whether the street along v at `i` carries the hyperloop: one in four.
    fn tube(&self, i: i64) -> bool {
        i.div_euclid(self.every.0).rem_euclid(4) == 2
    }

    /// Where along its tube the trains of the street at `i` are.
    fn tube_shift(&self, i: i64) -> i64 {
        (mix(self.seed, i.div_euclid(self.every.0), 51) % 11) as i64
    }

    /// The height at which cars fly over a street (the `line`th along u or
    /// along v), if they do: over about every other one.
    fn sky_lane(&self, line: i64, along_u: bool) -> Option<f64> {
        let z = mix(self.seed, line, if along_u { 52 } else { 53 });
        (unit(z) < 0.55).then(|| 2.6 + 6.0 * unit(mix(z, 1, 1)))
    }

    /// The lots of block (`bi`, `bj`), in an order in which each can be
    /// drawn over the ones before it.
    fn lots(&self, bi: i64, bj: i64) -> Vec<Lot> {
        let (pi, pj) = self.every;
        let mut dice = Dice::at(self.seed, bi, bj, 11);
        let whole = (bi * pi + 1, bj * pj + 1, bi * pi + pi, bj * pj + pj);
        let centre = (
            (whole.0 + whole.2) as f64 / 2.0,
            (whole.1 + whole.3) as f64 / 2.0,
        );
        let dense = self.density(centre.0, centre.1);
        // Dense blocks are cut into fewer, larger lots.
        let keep = match self.district {
            District::Highrise => 0.45,
            _ => 0.32 + 0.35 * smoothstep(0.5, 0.8, dense),
        };
        let mut todo = vec![whole];
        let mut rects = Vec::new();
        while let Some((u0, v0, u1, v1)) = todo.pop() {
            let (w, d) = (u1 - u0, v1 - v0);
            let big = w.max(d) > 3;
            if w.max(d) < 2 || (!big && dice.roll() < keep) {
                rects.push((u0, v0, u1, v1));
            } else if w >= d {
                let cut = u0 + 1 + dice.below((w - 1) as usize) as i64;
                todo.push((u0, v0, cut, v1));
                todo.push((cut, v0, u1, v1));
            } else {
                let cut = v0 + 1 + dice.below((d - 1) as usize) as i64;
                todo.push((u0, v0, u1, cut));
                todo.push((u0, cut, u1, v1));
            }
        }
        let mut lots: Vec<Lot> = rects
            .into_iter()
            .map(|(u0, v0, u1, v1)| Lot {
                u0,
                v0,
                u1,
                v1,
                what: self.put(u0, v0, u1, v1),
            })
            .collect();
        // One that has a step behind a step of another comes first.
        let mut ordered = Vec::with_capacity(lots.len());
        while !lots.is_empty() {
            let behind = |b: &Lot, a: &Lot| b.u0 < a.u1 && b.v0 < a.v1;
            let free = (0..lots.len())
                .find(|&a| (0..lots.len()).all(|b| a == b || !behind(&lots[b], &lots[a])))
                .unwrap_or(0);
            ordered.push(lots.remove(free));
        }
        ordered
    }

    /// What stands on a lot.
    fn put(&self, u0: i64, v0: i64, u1: i64, v1: i64) -> Use {
        if (u0..u1).any(|i| (v0..v1).any(|j| self.water(i, j))) {
            return Use::Empty;
        }
        let mut dice = Dice::at(self.seed, u0, v0, 12);
        let (cu, cv) = ((u0 + u1) as f64 / 2.0, (v0 + v1) as f64 / 2.0);
        let dense = self.density(cu, cv);
        // A large lot now and then holds something a city needs one of.
        if (u1 - u0).min(v1 - v0) >= 2 && (u1 - u0) * (v1 - v0) >= 6 {
            let landmark = unit(mix(mix(self.seed, u0, v0), 13, 0));
            if landmark < 0.025 {
                return Use::Stadium;
            }
            if landmark < 0.07 && dense < 0.6 {
                return Use::Plant;
            }
        }
        let kind = dice.roll();
        let quiet = 1.0 - smoothstep(0.35, 0.7, dense);
        if kind < 0.03 + 0.07 * quiet {
            return Use::Park;
        }
        if kind < 0.06 + 0.09 * quiet {
            return Use::Square;
        }
        let r = dice.roll();
        let low = 0.4 + 1.3 * r * r;
        let tower = 4.0 + 13.0 * r;
        let steps = match self.district {
            District::Highrise => {
                let t = 0.35 + 0.65 * dense;
                (2.2 + 11.0 * r * t + 5.0 * r * r * r) * self.height_scale
            }
            District::Downtown | District::Harbour => {
                let t = smoothstep(0.56, 0.84, dense);
                // Now and then one stands tall among low ones.
                let lone = if dice.roll() < 0.035 { 0.6 } else { 0.0 };
                let t = t.max(lone);
                low + (tower * self.height_scale - low) * t
            }
        };
        // A wide lot does not carry a needle, a narrow one no slab.
        let slim = ((u1 - u0).min(v1 - v0)) as f64;
        Use::Building(steps.clamp(0.4, TALLEST.min(4.0 + slim * 9.0)))
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

type Pt = (f64, f64);

/// What a shape is filled with: a colour at each end of its second side,
/// how much of it is light of its own, and how much it covers.
#[derive(Clone, Copy)]
struct Fill {
    from: Rgb,
    to: Rgb,
    /// 0: a surface. 1: a light, which also glows.
    emit: f64,
    alpha: f64,
}

impl Fill {
    fn flat(c: Rgb) -> Fill {
        Fill {
            from: c,
            to: c,
            emit: 0.0,
            alpha: 1.0,
        }
    }

    fn shade(from: Rgb, to: Rgb) -> Fill {
        Fill {
            from,
            to,
            emit: 0.0,
            alpha: 1.0,
        }
    }

    fn light(c: Rgb, alpha: f64) -> Fill {
        Fill {
            from: c,
            to: c,
            emit: 1.0,
            alpha,
        }
    }
}

/// The picture being painted, back to front: what is seen, and beside it
/// only what gives light, for the glow. A surface painted over a light
/// puts it out in both.
struct Canvas {
    w: usize,
    h: usize,
    seen: Vec<u8>,
    lit: Vec<u8>,
    /// How strongly what gives light shows: 1 at night, little by day.
    lamp: f64,
    /// How well what is seen mirrors the lights when it is wet, kept only
    /// when it rains: the streets a little, the water well, nothing else.
    mirror: Option<Vec<u8>>,
    /// That, for what is being painted now.
    mirrors: f64,
    /// Where in the city what is being painted now is. Only a list uses it.
    depth: cyberpunk::Depth,
    /// The shapes in order, when they are kept instead of painted.
    list: Option<cyberpunk::List>,
}

impl Canvas {
    fn new(w: usize, h: usize, ground: Rgb) -> Canvas {
        let px: [u8; 3] = std::array::from_fn(|c| (255.0 * ground[c]).round_ties_even() as u8);
        let mut seen = Vec::with_capacity(w * h * 3);
        for _ in 0..w * h {
            seen.extend_from_slice(&px);
        }
        Canvas {
            w,
            h,
            seen,
            lit: vec![0; w * h * 3],
            lamp: 1.0,
            mirror: None,
            mirrors: 0.0,
            depth: cyberpunk::Depth::default(),
            list: None,
        }
    }

    /// Fill the parallelogram at `p` with the sides `a` and `b`, its edges
    /// smoothed. The colour runs from `fill.from` at `p` to `fill.to` at
    /// the far end of `b`.
    fn para(&mut self, p: Pt, a: Pt, b: Pt, fill: &Fill) {
        let la = (a.0 * a.0 + a.1 * a.1).sqrt();
        let lb = (b.0 * b.0 + b.1 * b.1).sqrt();
        if la < 1e-9 || lb < 1e-9 || fill.alpha <= 0.0 {
            return;
        }
        // Across `a`, towards `b`; and across `b`, towards `a`.
        let mut na = (-a.1 / la, a.0 / la);
        let mut wa = b.0 * na.0 + b.1 * na.1;
        if wa < 0.0 {
            na = (-na.0, -na.1);
            wa = -wa;
        }
        let mut nb = (-b.1 / lb, b.0 / lb);
        let mut wb = a.0 * nb.0 + a.1 * nb.1;
        if wb < 0.0 {
            nb = (-nb.0, -nb.1);
            wb = -wb;
        }
        if wa < 1e-9 || wb < 1e-9 {
            return;
        }
        if let Some(list) = &mut self.list {
            list.add(p, a, b, (na, wa), (nb, wb), fill, self.mirrors, &self.depth);
            return;
        }
        // A light pales as the day comes up.
        let emit = fill.emit * self.lamp;
        // A lit surface stays what it is; a light is only light.
        let alpha = if fill.emit < 1.0 {
            fill.alpha
        } else {
            fill.alpha * self.lamp
        };
        let xs = [p.0, p.0 + a.0, p.0 + b.0, p.0 + a.0 + b.0];
        let ys = [p.1, p.1 + a.1, p.1 + b.1, p.1 + a.1 + b.1];
        let x0 = xs.iter().copied().fold(f64::INFINITY, f64::min) - 1.0;
        let x1 = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 1.0;
        let y0 = ys.iter().copied().fold(f64::INFINITY, f64::min) - 1.0;
        let y1 = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 1.0;
        if x1 < 0.0 || y1 < 0.0 || x0 >= self.w as f64 || y0 >= self.h as f64 {
            return;
        }
        let (x0, x1) = (x0.max(0.0) as usize, (x1.max(0.0) as usize).min(self.w - 1));
        let (y0, y1) = (y0.max(0.0) as usize, (y1.max(0.0) as usize).min(self.h - 1));
        for y in y0..=y1 {
            let qy = y as f64 + 0.5 - p.1;
            for x in x0..=x1 {
                let qx = x as f64 + 0.5 - p.0;
                let sa = qx * na.0 + qy * na.1;
                let ca = (sa + 0.5).clamp(0.0, 1.0) + (wa - sa + 0.5).clamp(0.0, 1.0) - 1.0;
                if ca <= 0.0 {
                    continue;
                }
                let sb = qx * nb.0 + qy * nb.1;
                let cb = (sb + 0.5).clamp(0.0, 1.0) + (wb - sb + 0.5).clamp(0.0, 1.0) - 1.0;
                if cb <= 0.0 {
                    continue;
                }
                let cover = ca * cb * alpha;
                let col = lerp_col(fill.from, fill.to, (sa / wa).clamp(0.0, 1.0));
                if let Some(mirror) = &mut self.mirror {
                    let was = f64::from(mirror[y * self.w + x]);
                    mirror[y * self.w + x] =
                        (was + (255.0 * self.mirrors - was) * cover).round_ties_even() as u8;
                }
                let at = (y * self.w + x) * 3;
                for c in 0..3 {
                    let want = 255.0 * col[c];
                    let was = f64::from(self.seen[at + c]);
                    self.seen[at + c] = (was + (want - was) * cover).round_ties_even() as u8;
                    let was = f64::from(self.lit[at + c]);
                    self.lit[at + c] = (was + (want * emit - was) * cover).round_ties_even() as u8;
                }
            }
        }
    }

    /// Whether what is kept in the list from now on is up in the air.
    fn aloft(&mut self, aloft: bool) {
        if let Some(list) = &mut self.list {
            list.aloft = aloft;
        }
    }

    /// A line from `a` to `b`, `width` pixels wide.
    fn line(&mut self, a: Pt, b: Pt, width: f64, fill: &Fill) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-9 {
            return;
        }
        let n = (-dy / len * width, dx / len * width);
        self.para((a.0 - n.0 / 2.0, a.1 - n.1 / 2.0), (dx, dy), n, fill);
    }

    /// A small light: a square of `size` pixels around `at`.
    fn dot(&mut self, at: Pt, size: f64, fill: &Fill) {
        self.para(
            (at.0 - size / 2.0, at.1 - size / 2.0),
            (size, 0.0),
            (0.0, size),
            fill,
        );
    }
}

/// Sunrise and sunset when none are given.
pub const DAYLIGHT: (f64, f64) = (6.75, 19.5);

/// What an hour does to the city.
#[derive(Clone, Copy, Debug)]
struct Hour {
    /// The hour itself, 0-24, when one is set.
    at: Option<f64>,
    /// How much daylight there is, 0-1.
    day: f64,
    /// The warm light of a low sun, 0-1.
    warm: f64,
    /// How deep the night is, 0-1: the small hours.
    deep: f64,
    /// Where the sun is on its way, 0 at sunrise to 1 at sunset.
    sun: f64,
    /// How strongly lamps, neon and lit windows show, 1 at night.
    lamp: f64,
    /// How much traffic there is, 1 at the rush hours.
    busy: f64,
}

/// The value at `h` of a line through `points` (hour, value), which begin
/// at 0 and end at 24.
fn along(points: &[(f64, f64)], h: f64) -> f64 {
    for pair in points.windows(2) {
        let ((h0, a), (h1, b)) = (pair[0], pair[1]);
        if h <= h1 {
            return a + (b - a) * ((h - h0) / (h1 - h0)).clamp(0.0, 1.0);
        }
    }
    points[points.len() - 1].1
}

impl Hour {
    fn new(hour: Option<f64>, daylight: Option<(f64, f64)>) -> Hour {
        let Some(hour) = hour else {
            return Hour {
                at: None,
                day: 0.0,
                warm: 0.0,
                deep: 0.0,
                sun: 0.5,
                lamp: 1.0,
                busy: 1.0,
            };
        };
        let h = hour.rem_euclid(24.0);
        let (rise, set) = daylight.unwrap_or(DAYLIGHT);
        let (rise, set) = (rise.clamp(0.5, 23.0), set.clamp(1.0, 23.5));
        // A day of at most 21.8 hours leaves the night room for both
        // twilights.
        let long = (set - rise).clamp(0.5, 21.8);
        let set = rise + long;
        // The hours since sunrise, counted from just before the dawn, so
        // that the count starts over in the dark.
        let since = (h - rise + 1.1).rem_euclid(24.0) - 1.1;
        let day = smoothstep(-1.1, 1.1, since) * (1.0 - smoothstep(long - 1.1, long + 1.1, since));
        let near = |t: f64| {
            let apart = (h - t).abs();
            1.0 - smoothstep(0.0, 1.5, apart.min(24.0 - apart))
        };
        let warm = near(rise + 0.2).max(near(set - 0.2));
        // The middle of the night, half way from sunset round to sunrise.
        let middle = ((set + rise + 24.0) / 2.0).rem_euclid(24.0);
        let from = (h - middle).abs();
        let from = from.min(24.0 - from);
        let deep = (1.0 - smoothstep(1.0, 4.0, from)) * (1.0 - day);
        Hour {
            at: Some(h),
            day,
            warm,
            deep,
            sun: (since / long).clamp(0.0, 1.0),
            lamp: 1.0 - 0.86 * day * day,
            busy: along(
                &[
                    (0.0, 0.3),
                    (3.0, 0.1),
                    (5.5, 0.25),
                    (8.0, 1.0),
                    (10.0, 0.7),
                    (16.0, 0.8),
                    (17.5, 1.0),
                    (20.0, 0.65),
                    (24.0, 0.3),
                ],
                h,
            ),
        }
    }

    /// How many of a building's windows are lit, as a share of those lit
    /// in the classic picture. Homes light up in the evening and for
    /// breakfast, offices through the working day and into the evening;
    /// `shift` moves a building's hours a little, each its own.
    fn awake(&self, office: bool, shift: f64) -> f64 {
        let Some(h) = self.at else {
            return 1.0;
        };
        let h = (h + shift).rem_euclid(24.0);
        if office {
            along(
                &[
                    (0.0, 0.14),
                    (5.0, 0.1),
                    (7.0, 0.3),
                    (9.0, 0.95),
                    (17.5, 0.95),
                    (20.0, 0.5),
                    (23.0, 0.2),
                    (24.0, 0.14),
                ],
                h,
            )
        } else {
            along(
                &[
                    (0.0, 0.3),
                    (1.5, 0.1),
                    (5.5, 0.06),
                    (7.0, 0.5),
                    (9.0, 0.2),
                    (16.5, 0.25),
                    (19.0, 1.0),
                    (22.5, 0.9),
                    (24.0, 0.3),
                ],
                h,
            )
        }
    }
}

impl Colours {
    /// The colours at an hour: daylight lifts the walls, roofs and ground
    /// out of the dark, the side towards the sun more than the other; a
    /// low sun warms them; the small hours dim them.
    fn at(&self, hour: &Hour) -> Colours {
        if hour.at.is_none() {
            return self.clone();
        }
        let tint = self.neon[0];
        let stone = lerp_col([0.74, 0.75, 0.78], tint, 0.05);
        let surface = |night: Rgb, day: Rgb| {
            let c = lerp_col(night, day, hour.day);
            let warmed = [(c[0] * 1.22).min(1.0), c[1] * 0.92, c[2] * 0.72];
            let c = lerp_col(c, warmed, hour.warm * (0.25 + 0.6 * hour.day));
            scale(c, 1.0 - 0.3 * hour.deep)
        };
        // The wall on the left catches the morning, the one on the right
        // the afternoon.
        let (left, right) = (0.98 - 0.42 * hour.sun, 0.5 + 0.38 * hour.sun);
        Colours {
            ground: surface(self.ground, [0.52, 0.53, 0.55]),
            road: surface(self.road, [0.27, 0.28, 0.32]),
            wall: [
                surface(self.wall[0], scale(stone, 0.92 * left)),
                surface(self.wall[1], scale(stone, 0.92 * right)),
            ],
            roof: surface(self.roof, lerp_col(stone, [0.95, 0.95, 0.96], 0.6)),
            neon: self.neon.clone(),
            windows: self.windows.clone(),
            water: surface(self.water, [0.2, 0.44, 0.64]),
            park: surface(self.park, [0.26, 0.52, 0.27]),
        }
    }
}

/// The ground is laid in two passes, so that nothing laid later cuts what
/// stands on it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pass {
    /// The roads and the water.
    Road,
    /// What drives and sails on them.
    Traffic,
}

/// What drives or flies.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Vehicle {
    /// Of this colour.
    Car(Rgb),
    Police,
    /// A fire engine.
    Fire,
    Boat,
}

impl Vehicle {
    /// Mostly cars, in dark paint with a tint of the city's neon.
    fn pick(dice: &mut Dice, c: &Colours) -> Vehicle {
        let roll = dice.roll();
        if roll < 0.025 {
            Vehicle::Police
        } else if roll < 0.04 {
            Vehicle::Fire
        } else {
            let paint = [hexc("#30343e"), hexc("#4a4e58"), hexc("#8a8e98")];
            Vehicle::Car(add(dice.pick(&paint), dice.pick(&c.neon), 0.18))
        }
    }
}

/// A vehicle somewhere: where its middle is, which way its street runs and
/// whether it comes towards us.
struct Ride {
    at: (f64, f64, f64),
    along_u: bool,
    toward: bool,
    kind: Vehicle,
}

/// The view: where a place in the city lands in the picture.
#[derive(Clone, Copy)]
struct View {
    /// Pixels across per step.
    step: f64,
}

impl View {
    fn at(self, u: f64, v: f64, z: f64) -> Pt {
        (
            (u - v) * self.step,
            (u + v) * self.step / 2.0 - z * self.step,
        )
    }

    /// One step along u, along v and up.
    fn along_u(self, n: f64) -> Pt {
        (n * self.step, n * self.step / 2.0)
    }

    fn along_v(self, n: f64) -> Pt {
        (-n * self.step, n * self.step / 2.0)
    }

    fn up(self, n: f64) -> Pt {
        (0.0, -n * self.step)
    }
}

fn scale(c: Rgb, k: f64) -> Rgb {
    [
        (c[0] * k).min(1.0),
        (c[1] * k).min(1.0),
        (c[2] * k).min(1.0),
    ]
}

fn add(a: Rgb, b: Rgb, k: f64) -> Rgb {
    [
        (a[0] + b[0] * k).min(1.0),
        (a[1] + b[1] * k).min(1.0),
        (a[2] + b[2] * k).min(1.0),
    ]
}

/// What the painting needs to know all the time.
struct Painter<'a> {
    canvas: Canvas,
    view: View,
    /// Pixels per pixel of a picture 1080 high.
    so: f64,
    colours: &'a Colours,
    lights: f64,
    /// Whether anything flies.
    air: bool,
    hour: Hour,
    /// The share of its classic lights the building being drawn has on.
    hours: f64,
}

impl Painter<'_> {
    /// A rectangle of ground. It is laid a little over its edges: two
    /// pieces side by side would each half cover the line between them
    /// and let what is underneath show through as a seam.
    fn ground(&mut self, u0: f64, v0: f64, u1: f64, v1: f64, fill: &Fill) {
        let v = self.view;
        let over = 0.8 / v.step;
        let (u0, v0, u1, v1) = (u0 - over, v0 - over, u1 + over, v1 + over);
        self.canvas.depth = cyberpunk::Depth::ground();
        self.canvas.para(
            v.at(u0, v0, 0.0),
            v.along_u(u1 - u0),
            v.along_v(v1 - v0),
            fill,
        );
    }

    /// The ground of one step of street: the road, its markings, lamps and
    /// cars.
    fn street(&mut self, city: &City, i: i64, j: i64, pass: Pass) {
        let c = self.colours;
        let (u, v) = (i as f64, j as f64);
        if pass == Pass::Road {
            self.canvas.mirrors = 0.55;
            self.ground(
                u,
                v,
                u + 1.0,
                v + 1.0,
                &Fill::flat(add(c.road, c.wall[1], 0.3)),
            );
            self.canvas.mirrors = 0.0;
        }
        let along_u = j.rem_euclid(city.every.1) == 0;
        let along_v = i.rem_euclid(city.every.0) == 0;
        let view = self.view;
        let so = self.so;
        let mut dice = Dice::at(city.seed, i, j, 21);
        if along_u && along_v {
            if pass == Pass::Road {
                // A crossing: a lamp at each corner.
                let lamp = scale(c.windows[0], 0.9);
                for (du, dv) in [(0.08, 0.08), (0.92, 0.08), (0.08, 0.92), (0.92, 0.92)] {
                    let at = view.at(u + du, v + dv, 0.0);
                    self.canvas.dot(at, 2.2 * so, &Fill::light(lamp, 0.85));
                }
            }
            return;
        }
        if pass == Pass::Road {
            self.marking(u, v, along_u);
            if self.canvas.list.is_some() {
                self.trails(city, i, j, along_u);
            }
            return;
        }
        // Cars keep to their side: towards us on one, away on the other.
        for lane in 0..2 {
            // A car has its place whatever the hour; at a quiet hour it is
            // not on the road.
            let roll = dice.roll();
            if roll > 0.42 {
                continue;
            }
            let toward = lane == 1;
            let along = dice.between(0.2, 0.8);
            let side = if lane == 0 { 0.29 } else { 0.71 };
            let kind = Vehicle::pick(&mut dice, c);
            if roll > 0.42 * self.hour.busy {
                continue;
            }
            self.vehicle(&Ride {
                at: if along_u {
                    (u + along, v + side, 0.0)
                } else {
                    (u + side, v + along, 0.0)
                },
                along_u,
                toward,
                kind,
            });
        }
    }

    /// The line down the middle of a step of street, in dashes.
    fn marking(&mut self, u: f64, v: f64, along_u: bool) {
        let c = self.colours;
        let view = self.view;
        let mark = Fill::flat(add(c.road, c.wall[1], 1.6));
        let (from, to) = if along_u {
            (
                view.at(u + 0.2, v + 0.5, 0.0),
                view.at(u + 0.7, v + 0.5, 0.0),
            )
        } else {
            (
                view.at(u + 0.5, v + 0.2, 0.0),
                view.at(u + 0.5, v + 0.7, 0.0),
            )
        };
        self.canvas.line(from, to, (1.1 * self.so).max(0.4), &mark);
    }

    /// A box of its own colours: the two walls that face us and the top.
    #[allow(clippy::too_many_arguments)]
    fn boxed(&mut self, u0: f64, v0: f64, u1: f64, v1: f64, z0: f64, z1: f64, paint: &[Fill; 3]) {
        let view = self.view;
        let corner = view.at(u1, v1, z0);
        // The walls reach a little over the top's edge, or what is behind
        // would show through along it.
        let up = view.up(z1 - z0 + 0.8 / view.step);
        self.canvas.depth = cyberpunk::Depth::wall(cyberpunk::Face::Left, z0, z1);
        self.canvas
            .para(corner, view.along_u(-(u1 - u0)), up, &paint[0]);
        self.canvas.depth = cyberpunk::Depth::wall(cyberpunk::Face::Right, z0, z1);
        self.canvas
            .para(corner, view.along_v(-(v1 - v0)), up, &paint[1]);
        self.canvas.depth = cyberpunk::Depth::flat(cyberpunk::Face::Roof, z1);
        self.canvas.para(
            view.at(u0, v0, z1),
            view.along_u(u1 - u0),
            view.along_v(v1 - v0),
            &paint[2],
        );
    }

    /// A car, on the road or in the air: a small box with its lights.
    fn vehicle(&mut self, ride: &Ride) {
        let so = self.so;
        let view = self.view;
        let (cu, cv, z) = ride.at;
        let flying = z > 0.5;
        self.canvas.depth = cyberpunk::Depth::flat(cyberpunk::Face::Air, z + 0.05);
        let (len, wid, tall) = match ride.kind {
            Vehicle::Fire => (0.5, 0.17, 0.12),
            Vehicle::Boat => (0.44, 0.16, 0.06),
            _ if flying => (0.36, 0.17, 0.07),
            _ => (0.3, 0.15, 0.08),
        };
        let body = match ride.kind {
            Vehicle::Car(colour) => colour,
            Vehicle::Police => hexc("#16224a"),
            Vehicle::Fire => hexc("#a01410"),
            Vehicle::Boat => hexc("#9aa0ac"),
        };
        // A place on the car: `s` along it from the middle (towards us is
        // positive), `t` across it, `h` up from its floor.
        let place = |s: f64, t: f64, h: f64| {
            if ride.along_u {
                view.at(cu + s, cv + t, z + h)
            } else {
                view.at(cu + t, cv + s, z + h)
            }
        };
        let near = len / 2.0;
        let white = hexc("#fff4dc");
        let red = hexc("#ff2a2a");
        if flying {
            // What it leaves behind it in the air.
            let (tail, colour) = match ride.kind {
                Vehicle::Car(_) => (0.4, self.colours.neon[0]),
                _ => (0.4, hexc("#4a7cff")),
            };
            let behind = if ride.toward { -1.0 } else { 1.0 };
            for (t, alpha) in [(-wid * 0.3, 0.55), (wid * 0.3, 0.55)] {
                self.canvas.line(
                    place(behind * near, t, tall * 0.4),
                    place(behind * (near + tail), t, tall * 0.4),
                    (1.2 * so).max(0.4),
                    &Fill::light(colour, alpha),
                );
            }
        } else if ride.kind == Vehicle::Boat {
            // Its wake on the water.
            let behind = if ride.toward { -1.0 } else { 1.0 };
            let foam = Fill {
                from: [0.8, 0.9, 1.0],
                to: [0.8, 0.9, 1.0],
                emit: 0.0,
                alpha: 0.45,
            };
            for t in [-1.0, 1.0] {
                self.canvas.line(
                    place(behind * near, t * wid * 0.4, 0.0),
                    place(behind * (near + 0.2), t * wid * 1.3, 0.0),
                    (1.1 * so).max(0.4),
                    &foam,
                );
            }
        } else if ride.toward {
            // Its lights on the road ahead.
            let beam = Fill::light(white, 0.16);
            let (p, a, b) = (
                place(near, -wid * 0.5, 0.0),
                (
                    place(near + 0.3, -wid * 0.5, 0.0).0 - place(near, -wid * 0.5, 0.0).0,
                    place(near + 0.3, -wid * 0.5, 0.0).1 - place(near, -wid * 0.5, 0.0).1,
                ),
                (
                    place(near, wid * 0.5, 0.0).0 - place(near, -wid * 0.5, 0.0).0,
                    place(near, wid * 0.5, 0.0).1 - place(near, -wid * 0.5, 0.0).1,
                ),
            );
            self.canvas.para(p, a, b, &beam);
        }
        let paint = [
            Fill::flat(scale(body, 0.7)),
            Fill::flat(body),
            Fill::flat(add(body, [1.0; 3], 0.1)),
        ];
        let (u0, v0, u1, v1) = if ride.along_u {
            (cu - near, cv - wid / 2.0, cu + near, cv + wid / 2.0)
        } else {
            (cu - wid / 2.0, cv - near, cu + wid / 2.0, cv + near)
        };
        self.boxed(u0, v0, u1, v1, z, z + tall, &paint);
        self.canvas.depth = cyberpunk::Depth::flat(cyberpunk::Face::Air, z + 0.05);
        // The end we see: headlights when it comes towards us, tail
        // lights when it drives away.
        let lamp = if ride.toward { white } else { red };
        for t in [-wid * 0.3, wid * 0.3] {
            self.canvas.dot(
                place(near, t, tall * 0.45),
                (1.9 * so).max(0.7),
                &Fill::light(lamp, 0.95),
            );
        }
        match ride.kind {
            Vehicle::Car(_) => {}
            Vehicle::Boat => {
                // The wheelhouse.
                let (hu0, hv0, hu1, hv1) = if ride.along_u {
                    (cu - 0.08, cv - wid * 0.3, cu + 0.08, cv + wid * 0.3)
                } else {
                    (cu - wid * 0.3, cv - 0.08, cu + wid * 0.3, cv + 0.08)
                };
                self.boxed(
                    hu0,
                    hv0,
                    hu1,
                    hv1,
                    z + tall,
                    z + tall + 0.06,
                    &[
                        Fill::light(white, 0.8),
                        Fill::light(white, 0.8),
                        Fill::flat(scale(body, 1.2)),
                    ],
                );
            }
            Vehicle::Police | Vehicle::Fire => {
                // The lights on the roof, and their flash on what is around.
                let blue = hexc("#2a5cff");
                let pair = if ride.kind == Vehicle::Police {
                    [red, blue]
                } else {
                    [red, white]
                };
                for (colour, t) in pair.into_iter().zip([-wid * 0.25, wid * 0.25]) {
                    let at = place(0.0, t, tall);
                    self.canvas.dot(at, 6.0 * so, &Fill::light(colour, 0.2));
                    self.canvas
                        .dot(at, (2.2 * so).max(0.8), &Fill::light(colour, 0.98));
                }
            }
        }
    }

    /// One step of the hyperloop over the avenue at `i`: the tube from
    /// `lo` up, with a train in it now and then, on pylons or without.
    fn tube(&mut self, city: &City, i: i64, j: i64, lo: f64, pylons: bool) {
        let c = self.colours;
        let so = self.so;
        let view = self.view;
        let (u, v) = (i as f64, j as f64);
        let hi = lo + 0.22;
        let (u0, u1) = (u + 0.38, u + 0.62);
        self.canvas.depth = cyberpunk::Depth::flat(cyberpunk::Face::Air, lo);
        // A pylon under the middle of every stretch.
        let steel = Fill::flat(add(c.wall[1], c.neon[0], 0.2));
        let legs: &[f64] = if pylons { &[0.42, 0.58] } else { &[] };
        for &du in legs {
            self.canvas.line(
                view.at(u + du, v + 0.5, 0.0),
                view.at(u + du, v + 0.5, lo),
                (1.3 * so).max(0.5),
                &steel,
            );
        }
        let train = (j + city.tube_shift(i)).rem_euclid(11) < 3;
        if train {
            let lit = c.windows[c.windows.len() - 1];
            let shell = hexc("#dfe6f4");
            self.boxed(
                u0 + 0.03,
                v,
                u1 - 0.03,
                v + 1.0,
                lo + 0.03,
                hi - 0.02,
                &[
                    Fill::flat(scale(shell, 0.5)),
                    Fill::flat(scale(shell, 0.75)),
                    Fill::flat(shell),
                ],
            );
            // Its windows, a band of light along the side we see.
            self.canvas.para(
                view.at(u1 - 0.03, v + 0.96, lo + 0.1),
                view.along_v(-0.92),
                view.up(0.06),
                &Fill::light(lit, 0.95),
            );
        }
        // The tube: glass, with a line of light along its top edges.
        let glass = |k: f64, alpha: f64| Fill {
            from: add(c.wall[1], c.neon[0], k),
            to: add(c.wall[1], c.neon[0], k),
            emit: 0.0,
            alpha,
        };
        self.boxed(
            u0,
            v,
            u1,
            v + 1.0,
            lo,
            hi,
            &[glass(0.1, 0.0), glass(0.25, 0.4), glass(0.35, 0.4)],
        );
        let mut rail = Fill::light(c.neon[0], 0.8);
        if self.canvas.list.is_some() {
            // Fainter, and of the quarter it runs through.
            let own = cyberpunk::quarter_neon(city, c, u, v);
            rail = Fill::light(own, 0.17);
        }
        self.canvas.depth = cyberpunk::Depth::flat(cyberpunk::Face::Air, hi);
        for uu in [u0, u1] {
            self.canvas.line(
                view.at(uu, v, hi),
                view.at(uu, v + 1.0, hi),
                (1.1 * so).max(0.4),
                &rail,
            );
        }
    }

    /// What is in the air over one step of street: the tube of the
    /// hyperloop with a train in it now and then, and above it the cars
    /// that fly.
    fn sky(&mut self, city: &City, i: i64, j: i64, flying: bool, hyperloop: bool) {
        let c = self.colours;
        let (u, v) = (i as f64, j as f64);
        let (pi, pj) = city.every;
        let along_v = i.rem_euclid(pi) == 0;
        let along_u = j.rem_euclid(pj) == 0;
        // Among the towers of Highrise it would be out of sight: there it
        // runs above the roofs, and is drawn after them.
        if hyperloop && along_v && city.tube(i) && city.district != District::Highrise {
            self.tube(city, i, j, 1.25, true);
        }
        if !flying {
            return;
        }
        // A crossing belongs to the street along v.
        for (lane_along_u, line) in [(false, i.div_euclid(pi)), (true, j.div_euclid(pj))] {
            if (lane_along_u && (!along_u || along_v)) || (!lane_along_u && !along_v) {
                continue;
            }
            let Some(height) = city.sky_lane(line, lane_along_u) else {
                continue;
            };
            let mut dice = Dice::at(city.seed, i, j, if lane_along_u { 42 } else { 43 });
            for lane in 0..2 {
                let roll = dice.roll();
                if roll > 0.2 {
                    continue;
                }
                let toward = lane == 1;
                // Its trail stays over its own step of street, so that
                // what stands in front of the next one can hide it.
                let along = if toward {
                    dice.between(0.62, 0.8)
                } else {
                    dice.between(0.2, 0.38)
                };
                let side = if lane == 0 { 0.3 } else { 0.7 };
                let z = height + 0.45 * f64::from(lane);
                let kind = if dice.roll() < 0.06 {
                    Vehicle::Police
                } else {
                    Vehicle::Car(scale(dice.pick(&c.neon), 0.45))
                };
                if roll > 0.2 * self.hour.busy {
                    continue;
                }
                self.vehicle(&Ride {
                    at: if lane_along_u {
                        (u + along, v + side, z)
                    } else {
                        (u + side, v + along, z)
                    },
                    along_u: lane_along_u,
                    toward,
                    kind,
                });
            }
        }
    }

    /// One step of water.
    fn water(&mut self, city: &City, i: i64, j: i64, pass: Pass) {
        if pass == Pass::Road {
            self.ripples(city, i, j);
            return;
        }
        // A boat now and then, in the middle of its step.
        let mut dice = Dice::at(city.seed, i, j, 24);
        if dice.roll() < 0.035 {
            let along_u = dice.roll() < 0.5;
            let toward = dice.roll() < 0.5;
            self.vehicle(&Ride {
                at: (i as f64 + 0.5, j as f64 + 0.5, 0.0),
                along_u,
                toward,
                kind: Vehicle::Boat,
            });
        }
    }

    fn ripples(&mut self, city: &City, i: i64, j: i64) {
        let c = self.colours;
        let (u, v) = (i as f64, j as f64);
        self.canvas.mirrors = 0.8;
        self.ground(u, v, u + 1.0, v + 1.0, &Fill::flat(c.water));
        self.canvas.mirrors = 0.0;
        let mut dice = Dice::at(city.seed, i, j, 22);
        let ripple = Fill {
            from: add(c.water, c.neon[1 % c.neon.len()], 0.35),
            to: add(c.water, c.neon[1 % c.neon.len()], 0.35),
            emit: 0.0,
            alpha: 0.7,
        };
        for _ in 0..2 {
            if dice.roll() < 0.55 {
                let len = dice.between(0.15, 0.4);
                // It stays on its own step: the next one may be a bridge.
                let (a, b) = (dice.between(0.05, 0.55), dice.between(len + 0.05, 0.95));
                let from = self.view.at(u + a, v + b, 0.0);
                let to = self.view.at(u + a + len, v + b - len, 0.0);
                self.canvas
                    .line(from, to, (1.0 * self.so).max(0.4), &ripple);
            }
        }
    }

    /// A lot the water cuts: what is left of it is a quay, with a light
    /// here and there.
    fn quay(&mut self, city: &City, lot: &Lot) {
        let c = self.colours;
        let stone = Fill::flat(add(c.ground, c.wall[0], 0.55));
        let lamp = Fill::light(scale(c.windows[0], 0.9), 0.85);
        for i in lot.u0..lot.u1 {
            for j in lot.v0..lot.v1 {
                if city.water(i, j) {
                    continue;
                }
                let (u, v) = (i as f64, j as f64);
                self.ground(u, v, u + 1.0, v + 1.0, &stone);
                let mut dice = Dice::at(city.seed, i, j, 25);
                let cargo = dice.roll();
                if cargo < 0.45 {
                    // Containers in two rows, piled up to three high.
                    let paint = [
                        hexc("#b0452f"),
                        hexc("#2f6ab0"),
                        hexc("#3a9a6a"),
                        hexc("#c9a23a"),
                    ];
                    for row in [0.12, 0.56] {
                        for pile in [0.08, 0.52] {
                            let high = dice.below(4);
                            for level in 0..high {
                                let colour = scale(dice.pick(&paint), 0.55);
                                let z = 0.2 * level as f64;
                                self.boxed(
                                    u + pile,
                                    v + row,
                                    u + pile + 0.4,
                                    v + row + 0.3,
                                    z,
                                    z + 0.2,
                                    &[
                                        Fill::flat(scale(colour, 0.6)),
                                        Fill::flat(colour),
                                        Fill::flat(scale(colour, 1.25)),
                                    ],
                                );
                            }
                        }
                    }
                } else if cargo < 0.53 {
                    // A crane: two legs, a beam out over them and a light.
                    let steel = Fill::flat(hexc("#c9a23a"));
                    let view = self.view;
                    let wide = (1.4 * self.so).max(0.5);
                    for dv in [0.25, 0.75] {
                        self.canvas.line(
                            view.at(u + 0.5, v + dv, 0.0),
                            view.at(u + 0.5, v + dv, 1.5),
                            wide,
                            &steel,
                        );
                    }
                    self.canvas.line(
                        view.at(u + 0.5, v + 0.05, 1.5),
                        view.at(u + 0.5, v + 0.95, 1.5),
                        wide,
                        &steel,
                    );
                    self.canvas.dot(
                        view.at(u + 0.5, v + 0.5, 1.55),
                        2.4 * self.so,
                        &Fill::light(hexc("#ff3838"), 0.95),
                    );
                } else if unit(mix(city.seed, i, j)) < 0.3 {
                    let at = self.view.at(u + 0.5, v + 0.5, 0.04);
                    self.canvas.dot(at, 2.2 * self.so, &lamp);
                }
            }
        }
    }

    /// A lot without a building.
    fn open(&mut self, city: &City, lot: &Lot) {
        let c = self.colours;
        let (u0, v0, u1, v1) = (lot.u0 as f64, lot.v0 as f64, lot.u1 as f64, lot.v1 as f64);
        let pavement = Fill::flat(add(c.ground, c.wall[0], 0.55));
        self.ground(u0, v0, u1, v1, &pavement);
        let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 23);
        let so = self.so;
        match lot.what {
            Use::Park => {
                self.ground(u0 + 0.1, v0 + 0.1, u1 - 0.1, v1 - 0.1, &Fill::flat(c.park));
                let leaf = add(c.park, c.neon[c.neon.len() - 1], 0.3);
                let trees = (((u1 - u0) * (v1 - v0)) * 7.0) as usize;
                // Back to front, so that a tree stands before the one behind.
                let mut spots: Vec<(f64, f64, f64)> = (0..trees)
                    .map(|_| {
                        (
                            dice.between(u0 + 0.2, u1 - 0.2),
                            dice.between(v0 + 0.2, v1 - 0.2),
                            dice.between(0.6, 1.0),
                        )
                    })
                    .collect();
                spots.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
                for (tu, tv, size) in spots {
                    let at = self.view.at(tu, tv, 0.12);
                    self.canvas.dot(
                        at,
                        4.2 * so * size,
                        &Fill::flat(scale(leaf, 0.7 + 0.5 * size)),
                    );
                }
                // A lamp or two on the paths.
                let lamp = Fill::light(c.windows[0], 0.8);
                let at = self.view.at((u0 + u1) / 2.0, (v0 + v1) / 2.0, 0.05);
                self.canvas.dot(at, 2.2 * so, &lamp);
            }
            Use::Square => {
                let line = Fill::flat(add(c.ground, c.wall[1], 0.8));
                let neon = dice.pick(&c.neon);
                let view = self.view;
                // Paving in bands, and a light in the middle.
                let bands = ((v1 - v0) * 3.0) as usize;
                for k in 1..bands {
                    let v = v0 + (v1 - v0) * k as f64 / bands as f64;
                    self.canvas.line(
                        view.at(u0 + 0.12, v, 0.0),
                        view.at(u1 - 0.12, v, 0.0),
                        (0.8 * so).max(0.35),
                        &line,
                    );
                }
                let (cu, cv) = ((u0 + u1) / 2.0, (v0 + v1) / 2.0);
                self.ground(
                    cu - 0.16,
                    cv - 0.16,
                    cu + 0.16,
                    cv + 0.16,
                    &Fill::light(neon, 0.9),
                );
            }
            Use::Empty | Use::Building(_) | Use::Stadium | Use::Plant => {}
        }
    }

    /// A stadium: a lit pitch with stands around it and a floodlight at
    /// every corner.
    fn stadium(&mut self, city: &City, lot: &Lot) {
        let c = self.colours;
        let so = self.so;
        let view = self.view;
        let (u0, v0, u1, v1) = (lot.u0 as f64, lot.v0 as f64, lot.u1 as f64, lot.v1 as f64);
        self.ground(u0, v0, u1, v1, &Fill::flat(add(c.ground, c.wall[0], 0.55)));
        let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 26);
        let team = dice.pick(&c.neon);
        let stand = [
            Fill::flat(add(c.wall[0], team, 0.12)),
            Fill::flat(add(c.wall[1], team, 0.12)),
            Fill::flat(add(c.roof, team, 0.3)),
        ];
        let (a0, b0, a1, b1) = (u0 + 0.15, v0 + 0.15, u1 - 0.15, v1 - 0.15);
        let deep = 0.4;
        // The stands at the back, the pitch, then the stands in front.
        self.boxed(a0, b0, a1, b0 + deep, 0.0, 0.7, &stand);
        self.boxed(a0, b0 + deep, a0 + deep, b1, 0.0, 0.7, &stand);
        let grass = Fill {
            from: hexc("#2c8f47"),
            to: hexc("#37a856"),
            emit: 0.35,
            alpha: 1.0,
        };
        let (g0, h0, g1, h1) = (a0 + deep, b0 + deep, a1 - deep, b1 - deep);
        self.ground(g0, h0, g1, h1, &grass);
        let chalk = Fill::flat(hexc("#d8f0dc"));
        let thin = (0.9 * so).max(0.4);
        let mid = (g0 + g1) / 2.0;
        self.canvas
            .line(view.at(mid, h0, 0.0), view.at(mid, h1, 0.0), thin, &chalk);
        for (from, to) in [
            ((g0, h0), (g1, h0)),
            ((g1, h0), (g1, h1)),
            ((g1, h1), (g0, h1)),
            ((g0, h1), (g0, h0)),
        ] {
            self.canvas.line(
                view.at(from.0, from.1, 0.0),
                view.at(to.0, to.1, 0.0),
                thin,
                &chalk,
            );
        }
        self.boxed(a0 + deep, b1 - deep, a1 - deep, b1, 0.0, 0.45, &stand);
        self.boxed(a1 - deep, b0 + deep, a1, b1, 0.0, 0.45, &stand);
        // The floodlights, the farthest first, each on the roof of its stand.
        let white = hexc("#f4f8ff");
        for (fu, fv, foot) in [(a0, b0, 0.7), (a1, b0, 0.7), (a0, b1, 0.7), (a1, b1, 0.45)] {
            self.canvas.line(
                view.at(fu, fv, foot),
                view.at(fu, fv, 1.5),
                (1.2 * so).max(0.5),
                &Fill::flat(add(c.wall[1], team, 0.3)),
            );
            let at = view.at(fu, fv, 1.5);
            self.canvas.dot(at, 3.2 * so, &Fill::light(white, 0.98));
        }
    }

    /// A power plant: a hall with a lit band, and chimneys that smoke.
    fn plant(&mut self, city: &City, lot: &Lot) {
        let c = self.colours;
        let so = self.so;
        let view = self.view;
        let (u0, v0, u1, v1) = (lot.u0 as f64, lot.v0 as f64, lot.u1 as f64, lot.v1 as f64);
        self.ground(u0, v0, u1, v1, &Fill::flat(add(c.ground, c.wall[0], 0.4)));
        let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 27);
        let hall = [
            Fill::flat(c.wall[0]),
            Fill::flat(c.wall[1]),
            Fill::flat(c.roof),
        ];
        // The hall stands at the back of the lot.
        let (hu1, hv1) = (u1 - 0.3, v0 + (v1 - v0) * 0.5);
        self.boxed(u0 + 0.2, v0 + 0.2, hu1, hv1, 0.0, 1.1, &hall);
        self.canvas.para(
            view.at(hu1 - 0.1, hv1, 0.7),
            view.along_u(-(hu1 - u0 - 0.4)),
            view.up(0.12),
            &Fill::light(c.windows[0], 0.9),
        );
        // The chimneys in a row in front of it, each with its smoke.
        let pale = hexc("#8a8e98");
        let stack = [
            Fill::flat(scale(pale, 0.45)),
            Fill::flat(scale(pale, 0.7)),
            Fill::flat(pale),
        ];
        // A band has no top: the chimney goes on above it.
        let band = [
            Fill::flat(hexc("#7a1a14")),
            Fill::flat(hexc("#b02a20")),
            Fill {
                from: [0.0; 3],
                to: [0.0; 3],
                emit: 0.0,
                alpha: 0.0,
            },
        ];
        let count = (((u1 - u0) - 0.4) / 0.8) as usize;
        let sv = v0 + (v1 - v0) * 0.72;
        for k in 0..count.clamp(1, 3) {
            let su = u0 + 0.5 + 0.8 * k as f64;
            let tall = dice.between(2.2, 3.2);
            self.boxed(su, sv, su + 0.28, sv + 0.28, 0.0, tall, &stack);
            self.boxed(su, sv, su + 0.28, sv + 0.28, tall - 0.5, tall - 0.3, &band);
            let top = view.at(su + 0.14, sv + 0.14, tall);
            // Smoke, drifting off as it rises.
            for puff in 0..6 {
                let k = f64::from(puff);
                let smoke = Fill {
                    from: [0.55, 0.58, 0.66],
                    to: [0.55, 0.58, 0.66],
                    emit: 0.0,
                    alpha: 0.2 - 0.028 * k,
                };
                let at = (
                    top.0 + so * (3.0 * k + 0.5 * k * k),
                    top.1 - so * (7.0 + 9.0 * k),
                );
                self.canvas.dot(at, so * (5.0 + 2.6 * k), &smoke);
            }
            self.canvas.dot(
                view.at(su + 0.14, sv + 0.14, tall),
                2.2 * so,
                &Fill::light(hexc("#ff3838"), 0.95),
            );
        }
    }

    /// An airship over the city, higher than any roof, with a lit screen
    /// along its side. One hangs over some of the cells the city is cut
    /// into for them.
    fn airship(&mut self, city: &City, cell: (i64, i64), z: f64) {
        let c = self.colours;
        let so = self.so;
        let view = self.view;
        let mut dice = Dice::at(city.seed, cell.0, cell.1, 61);
        if dice.roll() > 0.4 {
            return;
        }
        let u0 = (cell.0 * AIR_CELL) as f64 + dice.between(0.0, AIR_CELL as f64 - 4.0);
        let v0 = (cell.1 * AIR_CELL) as f64 + dice.between(0.0, AIR_CELL as f64 - 2.0);
        let (len, wide, high) = (3.2, 0.9, 0.8);
        let hull = hexc("#565c6c");
        if self.canvas.list.is_some() {
            self.advert(&mut dice, city, (u0, v0, z), (len, wide, high));
            return;
        }
        // The gondola hangs under it.
        self.boxed(
            u0 + 1.2,
            v0 + 0.3,
            u0 + 2.0,
            v0 + 0.6,
            z - 0.2,
            z,
            &[
                Fill::light(c.windows[0], 0.85),
                Fill::flat(scale(hull, 0.5)),
                Fill::flat(hull),
            ],
        );
        self.boxed(
            u0,
            v0,
            u0 + len,
            v0 + wide,
            z,
            z + high,
            &[
                Fill::flat(scale(hull, 0.55)),
                Fill::flat(scale(hull, 0.8)),
                Fill::flat(hull),
            ],
        );
        // The screen: a band of light, cut into pieces like writing.
        let sign = dice.pick(&c.neon);
        self.canvas.depth = cyberpunk::Depth::flat(cyberpunk::Face::Air, z);
        let mut at = u0 + 0.3;
        while at < u0 + len - 0.5 {
            let piece = dice.between(0.12, 0.4);
            self.canvas.para(
                view.at(at + piece, v0 + wide, z + 0.22),
                view.along_u(-piece),
                view.up(0.36),
                &Fill::light(sign, 0.95),
            );
            at += piece + 0.08;
        }
        self.canvas.dot(
            view.at(u0, v0 + wide / 2.0, z + high),
            2.6 * so,
            &Fill::light(hexc("#ff3838"), 0.95),
        );
        self.canvas.dot(
            view.at(u0 + len, v0 + wide / 2.0, z + high / 2.0),
            2.6 * so,
            &Fill::light(hexc("#fff4dc"), 0.95),
        );
    }

    /// The tallest building of a block, if it has any.
    fn tallest(city: &City, bi: i64, bj: i64) -> Option<(Lot, f64)> {
        city.lots(bi, bj)
            .into_iter()
            .filter_map(|lot| match lot.what {
                Use::Building(height) => Some((lot, height)),
                _ => None,
            })
            .fold(None, |best: Option<(Lot, f64)>, (lot, height)| match best {
                Some((_, h)) if h >= height => best,
                _ => Some((lot, height)),
            })
    }

    /// A searchlight on the tallest roof of one block in every four: a
    /// beam that widens and fades on its way up. Of each two by two blocks
    /// the dice pick one, and the next if nothing is built on it, so that
    /// there is no stretch of city without a beam.
    fn searchlight(&mut self, city: &City, bi: i64, bj: i64, amount: f64) {
        const PARTS: usize = 14;
        let (gi, gj) = (bi.div_euclid(2), bj.div_euclid(2));
        let first = Dice::at(city.seed, gi, gj, 65).below(4) as i64;
        let chosen = (0..4)
            .map(|n| (first + n) % 4)
            .map(|n| (gi * 2 + n % 2, gj * 2 + n / 2))
            .find(|&(i, j)| Self::tallest(city, i, j).is_some());
        if chosen != Some((bi, bj)) {
            return;
        }
        let Some((lot, height)) = Self::tallest(city, bi, bj) else {
            return;
        };
        let mut dice = Dice::at(city.seed, bi, bj, 64);
        let c = self.colours;
        let colour = lerp_col(dice.pick(&c.neon), [1.0; 3], 0.55);
        let from = self.view.at(
            (lot.u0 + lot.u1) as f64 / 2.0,
            (lot.v0 + lot.v1) as f64 / 2.0,
            height + 0.3,
        );
        let step = self.view.step;
        // Up the picture, leaning to one side.
        let lean = dice.between(-0.5, 0.5);
        let long = (lean * lean + 1.0).sqrt();
        let (dx, dy) = (lean / long, -1.0 / long);
        let length = dice.between(13.0, 24.0) * step;
        let strength = (dice.between(0.16, 0.27) * amount).min(1.0);
        for k in 0..PARTS {
            let t = k as f64 / PARTS as f64;
            let wide = (0.16 + 1.2 * t) * step;
            let at = (
                from.0 + dx * length * t + dy * wide / 2.0,
                from.1 + dy * length * t - dx * wide / 2.0,
            );
            self.canvas.para(
                at,
                // A little over the next part, so no line shows between.
                (
                    dx * (length / PARTS as f64 + 0.6),
                    dy * (length / PARTS as f64 + 0.6),
                ),
                (-dy * wide, dx * wide),
                &Fill::light(colour, strength * (1.0 - t) * (1.0 - t)),
            );
        }
        // The lamp itself, which is there by day too.
        self.canvas.dot(
            from,
            (4.0 * self.so).max(1.5),
            &Fill::flat(lerp_col(c.roof, [0.5, 0.52, 0.56], 0.7)),
        );
        self.canvas
            .dot(from, (3.0 * self.so).max(1.0), &Fill::light(colour, 0.95));
    }

    /// Rain: fine slanting streaks all over the picture.
    fn rain(&mut self, seed: u64, aspect: f64, amount: f64) {
        let c = self.colours;
        let pale = lerp_col(c.windows[c.windows.len() - 1], [0.8, 0.88, 1.0], 0.6);
        let (w, h) = (self.canvas.w as f64, self.canvas.h as f64);
        let drops = (900.0 * aspect) as i64;
        for k in 0..drops {
            let mut dice = Dice::at(seed, k, 0, 62);
            let (x, y) = (dice.between(-0.02, 1.02) * w, dice.between(-0.05, 1.0) * h);
            let long = dice.between(16.0, 46.0) * self.so;
            let fill = Fill {
                from: pale,
                to: pale,
                emit: 0.0,
                alpha: (dice.between(0.07, 0.22) * amount).min(1.0),
            };
            self.canvas.line(
                (x, y),
                (x - 0.2 * long, y + long),
                (dice.between(0.7, 1.3) * self.so).max(0.5),
                &fill,
            );
        }
    }

    /// A box from `z0` up to `z1` on the rectangle given: its two walls
    /// that face us and its roof.
    #[allow(clippy::too_many_arguments)]
    fn walls(&mut self, u0: f64, v0: f64, u1: f64, v1: f64, z0: f64, z1: f64, glow: Rgb) {
        let c = self.colours;
        let view = self.view;
        let corner = view.at(u1, v1, z0);
        let up = view.up(z1 - z0);
        // The street lights the foot of a wall a little.
        let foot = if z0 < 0.01 { 0.1 } else { 0.0 };
        // The wall on the left faces along v, the one on the right along u.
        // By day a building shows the colour it is painted in.
        let painted = |wall: Rgb| {
            let paint = [wall[0] * glow[0], wall[1] * glow[1], wall[2] * glow[2]];
            lerp_col(wall, lerp_col(wall, paint, 0.45), self.hour.day)
        };
        let (dark, pale) = (painted(c.wall[0]), painted(c.wall[1]));
        // A wall is a little darker towards the street.
        let down = 1.0 - 0.22 * self.hour.day;
        let left = Fill::shade(add(scale(dark, down), glow, foot), dark);
        let right = Fill::shade(add(scale(pale, down), glow, foot), pale);
        self.canvas
            .para(corner, view.along_u(-(u1 - u0)), up, &left);
        self.canvas
            .para(corner, view.along_v(-(v1 - v0)), up, &right);
    }

    fn roof(&mut self, u0: f64, v0: f64, u1: f64, v1: f64, z: f64, colour: Rgb) {
        let view = self.view;
        self.canvas.para(
            view.at(u0, v0, z),
            view.along_u(u1 - u0),
            view.along_v(v1 - v0),
            &Fill::flat(colour),
        );
    }

    /// The edges of a box that we see, as lines of light or of a paler wall.
    #[allow(clippy::too_many_arguments)]
    fn edges(
        &mut self,
        u0: f64,
        v0: f64,
        u1: f64,
        v1: f64,
        z0: f64,
        z1: f64,
        fill: &Fill,
        width: f64,
    ) {
        let view = self.view;
        let top = [
            view.at(u0, v0, z1),
            view.at(u1, v0, z1),
            view.at(u1, v1, z1),
            view.at(u0, v1, z1),
        ];
        for k in 0..4 {
            self.canvas.line(top[k], top[(k + 1) % 4], width, fill);
        }
        for (u, v) in [(u1, v0), (u1, v1), (u0, v1)] {
            self.canvas
                .line(view.at(u, v, z0), view.at(u, v, z1), width, fill);
        }
    }

    /// The windows of the two walls of a box.
    #[allow(clippy::too_many_arguments)]
    fn windows(
        &mut self,
        dice: &mut Dice,
        u0: f64,
        v0: f64,
        u1: f64,
        v1: f64,
        z0: f64,
        z1: f64,
        style: usize,
        awake: f64,
        light: Rgb,
    ) {
        let c = self.colours;
        let view = self.view;
        // A wall is a whole number of floors high, give or take the
        // arithmetic.
        let floors = ((z1 - z0) / FLOOR).round() as usize;
        if floors == 0 {
            return;
        }
        let corner = view.at(u1, v1, z0);
        // (the wall's side from the corner, its length in steps, how
        // bright it is: the right one catches more light)
        let sides = [
            (view.along_u(-1.0), u1 - u0, 0.8),
            (view.along_v(-1.0), v1 - v0, 1.0),
        ];
        // How many are lit at this hour, of those lit in the classic night.
        let now = awake * self.hours;
        // By day a window is glass with the sky in it, lit or not.
        let pane = [0.17, 0.25, 0.37];
        for (side, length, bright) in sides {
            let glass = Fill {
                from: scale(pane, 0.8 + 0.2 * bright),
                to: scale(pane, 0.8 + 0.2 * bright),
                emit: 0.0,
                alpha: 0.92 * self.hour.day,
            };
            let cols = ((length * 3.0).round() as usize).max(1);
            let col_w = length / cols as f64;
            let place = |s: f64, z: f64| {
                (
                    corner.0 + side.0 * s,
                    corner.1 + side.1 * s - (z - z0) * view.step,
                )
            };
            match style {
                // Whole floors alight, as offices are.
                1 => {
                    for f in 0..floors {
                        let z = z0 + (f as f64 + 0.3) * FLOOR;
                        if glass.alpha > 0.0 {
                            self.canvas.para(
                                place(0.1, z),
                                (side.0 * (length - 0.2), side.1 * (length - 0.2)),
                                view.up(FLOOR * 0.42),
                                &glass,
                            );
                        }
                        // A floor that is ever lit has its own light; the
                        // hour says whether it is on.
                        let roll = dice.roll();
                        if roll > awake * 0.8 {
                            continue;
                        }
                        let k = bright * dice.between(0.45, 1.0);
                        if roll > now * 0.8 {
                            continue;
                        }
                        self.canvas.para(
                            place(0.1, z),
                            (side.0 * (length - 0.2), side.1 * (length - 0.2)),
                            view.up(FLOOR * 0.42),
                            &Fill::light(scale(light, k), 0.92),
                        );
                    }
                }
                // Strips of glass from foot to roof.
                2 => {
                    for col in 0..cols {
                        let lit = dice.roll() < now * 0.75;
                        let k = bright * dice.between(0.35, 0.9);
                        let s = (col as f64 + 0.3) * col_w;
                        let strip = |canvas: &mut Canvas, fill: &Fill| {
                            canvas.para(
                                place(s, z0 + FLOOR * 0.6),
                                (side.0 * col_w * 0.4, side.1 * col_w * 0.4),
                                view.up((floors as f64 - 0.8) * FLOOR),
                                fill,
                            );
                        };
                        if !lit || glass.alpha > 0.0 {
                            strip(&mut self.canvas, &Fill::flat(add(c.wall[1], light, 0.06)));
                            strip(&mut self.canvas, &glass);
                        }
                        if lit {
                            strip(&mut self.canvas, &Fill::light(scale(light, k), 0.9));
                        }
                    }
                }
                // A window here and there.
                _ => {
                    for f in 0..floors {
                        let z = z0 + (f as f64 + 0.28) * FLOOR;
                        for col in 0..cols {
                            let roll = dice.roll();
                            let k = dice.roll();
                            let s = (col as f64 + 0.22) * col_w;
                            if glass.alpha > 0.0 {
                                self.canvas.para(
                                    place(s, z),
                                    (side.0 * col_w * 0.56, side.1 * col_w * 0.56),
                                    view.up(FLOOR * 0.5),
                                    &glass,
                                );
                            }
                            if roll > now {
                                continue;
                            }
                            let colour = if k > 0.93 {
                                c.windows[(col + f) % c.windows.len()]
                            } else {
                                light
                            };
                            self.canvas.para(
                                place(s, z),
                                (side.0 * col_w * 0.56, side.1 * col_w * 0.56),
                                view.up(FLOOR * 0.5),
                                &Fill::light(scale(colour, bright * (0.4 + 0.6 * k)), 0.95),
                            );
                        }
                    }
                }
            }
        }
    }

    /// A building on its lot.
    fn building(&mut self, city: &City, lot: &Lot, height: f64) {
        let c = self.colours;
        let so = self.so;
        let mut dice = Dice::at(city.seed, lot.u0, lot.v0, 31);
        let (lu0, lv0, lu1, lv1) = (lot.u0 as f64, lot.v0 as f64, lot.u1 as f64, lot.v1 as f64);
        // The pavement around it.
        self.ground(
            lu0,
            lv0,
            lu1,
            lv1,
            &Fill::flat(add(c.ground, c.wall[0], 0.55)),
        );
        let neon = dice.pick(&c.neon);
        let light = dice.pick(&c.windows);
        let style = if height > 3.0 { dice.below(3) } else { 0 };
        // Tall ones burn more light; every building keeps its own hours.
        // In daylight and in the small hours fewer are lit, homes and
        // offices at their own times.
        let hours = {
            let mut own = Dice::at(city.seed, lot.u0, lot.v0, 32);
            let office = style != 0 || own.roll() < 0.25;
            self.hour.awake(office, own.between(-0.9, 0.9))
        };
        self.hours = hours;
        let awake = (self.lights * dice.between(0.35, 1.35)).clamp(0.02, 0.97);
        let signed = dice.roll() < 0.2;
        // One in four wears neon; the others only catch a little light.
        let bright = dice.roll() < 0.26;
        let tiers = if height > 5.0 && dice.roll() < 0.6 {
            2 + dice.below(2)
        } else {
            1
        };
        let inset = 0.14;
        let (mut u0, mut v0, mut u1, mut v1) = (lu0 + inset, lv0 + inset, lu1 - inset, lv1 - inset);
        let mut z0 = 0.0;
        for tier in 0..tiers {
            // The floors left are shared out; a higher part is slimmer.
            let share = if tier + 1 == tiers {
                1.0
            } else {
                dice.between(0.35, 0.6)
            };
            let z1 = z0 + ((height - z0) * share / FLOOR).round().max(1.0) * FLOOR;
            self.walls(u0, v0, u1, v1, z0, z1, neon);
            self.windows(&mut dice, u0, v0, u1, v1, z0, z1, style, awake, light);
            self.roof(u0, v0, u1, v1, z1, c.roof);
            let (edge, width) = if bright {
                (Fill::light(neon, 0.95), (1.5 * so).max(0.5))
            } else {
                (
                    Fill {
                        from: add(c.wall[1], neon, 0.22),
                        to: add(c.wall[1], neon, 0.22),
                        emit: 0.0,
                        alpha: 0.9,
                    },
                    (1.0 * so).max(0.4),
                )
            };
            self.edges(u0, v0, u1, v1, z0, z1, &edge, width);
            if signed && tier == 0 && z1 - z0 > 1.2 {
                // A sign down the wall on the right, near its far end.
                let view = self.view;
                let len = (z1 - z0) * dice.between(0.35, 0.7);
                let s = (v1 - v0) * dice.between(0.15, 0.7);
                let foot = view.at(u1, v1 - s, z1 - 0.25 - len);
                let sign = dice.pick(&c.neon);
                self.canvas.para(
                    foot,
                    view.along_v(-0.16),
                    view.up(len),
                    &Fill::light(sign, 0.95),
                );
            }
            z0 = z1;
            let take = dice.between(0.12, 0.24) * (u1 - u0).min(v1 - v0);
            u0 += take;
            v0 += take;
            u1 -= take;
            v1 -= take;
        }
        // On the roof: a plant room, and on a tall one a mast with a light.
        let (cu, cv) = ((u0 + u1) / 2.0, (v0 + v1) / 2.0);
        let view = self.view;
        if u1 - u0 > 0.3 && dice.roll() < 0.55 {
            let (a, b) = ((u1 - u0) * 0.5, (v1 - v0) * 0.5);
            let (pu, pv) = (u0 + a * dice.roll(), v0 + b * dice.roll());
            self.walls(pu, pv, pu + a, pv + b, z0, z0 + 0.12, neon);
            self.roof(pu, pv, pu + a, pv + b, z0 + 0.12, scale(c.roof, 1.25));
        }
        if height > 7.0 && dice.roll() < 0.6 {
            let mast = dice.between(0.6, 1.6);
            self.canvas.line(
                view.at(cu, cv, z0),
                view.at(cu, cv, z0 + mast),
                (1.0 * so).max(0.4),
                &Fill::flat(add(c.wall[1], neon, 0.3)),
            );
            self.canvas.dot(
                view.at(cu, cv, z0 + mast),
                2.6 * so,
                &Fill::light(hexc("#ff3838"), 0.95),
            );
        }
        // A screen on the roof of some, along the edge that faces us.
        if height > 2.5 && u1 - u0 > 0.5 && dice.roll() < 0.1 {
            let (wide, high) = ((u1 - u0) * 0.8, dice.between(0.35, 0.7));
            let from = u1 - (u1 - u0) * 0.1;
            let colours = [dice.pick(&c.neon), dice.pick(&c.neon)];
            for du in [0.05, wide - 0.05] {
                self.canvas.line(
                    view.at(from - du, v1, z0),
                    view.at(from - du, v1, z0 + 0.15),
                    (1.0 * so).max(0.4),
                    &Fill::flat(add(c.wall[1], neon, 0.3)),
                );
            }
            self.canvas.para(
                view.at(from, v1, z0 + 0.15),
                view.along_u(-wide),
                view.up(high),
                &Fill::light(scale(colours[0], 0.55), 0.95),
            );
            // What it shows: bars of another light.
            let bars = 2 + dice.below(3);
            for bar in 0..bars {
                let y = z0 + 0.15 + high * (0.12 + 0.8 * bar as f64 / bars as f64);
                let part = wide * dice.between(0.3, 0.85);
                self.canvas.para(
                    view.at(from - 0.06, v1, y),
                    view.along_u(-part),
                    view.up(high * 0.5 / bars as f64),
                    &Fill::light(colours[1], 0.95),
                );
            }
        }
        // Over a tower now and then a helicopter, its light on the roof.
        let hovers = dice.roll() < 0.07;
        if self.air && hovers && height > 8.0 {
            let z = z0 + 1.7;
            let beam = Fill::light(hexc("#f4f8ff"), 0.1);
            self.canvas
                .line(view.at(cu, cv, z), view.at(cu, cv, z0), 5.0 * so, &beam);
            self.canvas.dot(
                view.at(cu, cv, z0),
                7.0 * so,
                &Fill::light(hexc("#f4f8ff"), 0.18),
            );
            let body = hexc("#3a4254");
            self.canvas.line(
                view.at(cu, cv, z + 0.06),
                view.at(cu - 0.4, cv, z + 0.08),
                (1.3 * so).max(0.5),
                &Fill::flat(body),
            );
            self.boxed(
                cu - 0.12,
                cv - 0.08,
                cu + 0.16,
                cv + 0.08,
                z,
                z + 0.12,
                &[
                    Fill::flat(scale(body, 0.7)),
                    Fill::flat(body),
                    Fill::flat(scale(body, 1.3)),
                ],
            );
            let blade = Fill {
                from: [0.8, 0.85, 0.95],
                to: [0.8, 0.85, 0.95],
                emit: 0.0,
                alpha: 0.5,
            };
            for (du, dv) in [(0.3, 0.0), (0.0, 0.3)] {
                self.canvas.line(
                    view.at(cu - du, cv - dv, z + 0.16),
                    view.at(cu + du, cv + dv, z + 0.16),
                    (1.0 * so).max(0.4),
                    &blade,
                );
            }
            self.canvas.dot(
                view.at(cu - 0.4, cv, z + 0.08),
                1.8 * so,
                &Fill::light(hexc("#ff3838"), 0.95),
            );
        }
        // Once in a long while a roof is on fire.
        if height < 7.0 && u1 - u0 > 0.3 && dice.roll() < 0.0015 {
            // The flames stand close together around one place on it.
            let (hu, hv) = (dice.between(u0, u1), dice.between(v0, v1));
            for _ in 0..22 {
                let fu = (hu + dice.between(-0.3, 0.3)).clamp(u0, u1);
                let fv = (hv + dice.between(-0.3, 0.3)).clamp(v0, v1);
                let reach = dice.between(0.05, 0.5);
                let colour = if reach > 0.3 {
                    hexc("#ffd23c")
                } else {
                    hexc("#ff5a14")
                };
                self.canvas.line(
                    view.at(fu, fv, z0),
                    view.at(fu, fv, z0 + reach),
                    (2.4 * so).max(0.6),
                    &Fill::light(colour, 0.85),
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The picture
// ---------------------------------------------------------------------------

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
/// The city is the one of the full size, with the same buildings and the
/// same windows alight, drawn smaller; the glow and the grain are made at
/// the small size. For previews.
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
    let (wf, hf) = (f64::from(p.width), f64::from(p.height));
    // Pixels of the picture drawn per pixel of a 1080 high one. No picture
    // is taken to be more than 64 times as wide as high, so that the work
    // stays bounded: a wider one shows the top of a city that wide, larger.
    let aspect = (wf / hf).min(64.0);
    let so = (f64::from(out_h) / 1080.0).max(f64::from(out_w) / (1080.0 * aspect));
    let height_scale = p.height_scale.clamp(HEIGHT.0, HEIGHT.1);
    let lights = p.lights.clamp(LIGHTS.0, LIGHTS.1);
    let glow = p.glow.clamp(GLOW.0, GLOW.1);

    let mut rng = Random::new(i128::from(p.seed));
    let r_palette = *rng.choice(Palette::ALL);
    let palette = p.palette.unwrap_or(r_palette);
    let hour = Hour::new(p.hour, p.daylight);
    let colours = p
        .shared
        .map_or_else(|| palette.colours(), Colours::shared)
        .at(&hour);
    let city = City::new(&mut rng, p.seed, p.district, height_scale);
    let cyber = p.style == Style::Cyberpunk;

    // --- What is in sight: the picture is 1080 / STEP steps high, and as
    // many times wider as it is. ------------------------------------------------
    let across = 1080.0 * aspect / STEP;
    let down = 2.0 * 1080.0 / STEP;
    // A place is in sight when its foot is, or stands below the picture
    // and may reach up into it.
    let sum_range = (-2i64, (down + 2.0 * TALLEST).ceil() as i64 + 2);
    let diff_range = (-2i64, across.ceil() as i64 + 2);
    let (pi, pj) = city.every;
    let inside = |u: f64, v: f64| {
        let (d, s) = (u - v, u + v);
        d >= 0.0 && d <= across && s >= 0.0 && s <= down
    };

    let mut painter = Painter {
        canvas: Canvas::new(out_w as usize, out_h as usize, colours.ground),
        view: View { step: STEP * so },
        so,
        colours: &colours,
        lights,
        air: p.flying,
        hour,
        hours: 1.0,
    };
    painter.canvas.lamp = hour.lamp;
    if cyber {
        painter.canvas = Canvas::new(1, 1, colours.ground);
        painter.canvas.lamp = hour.lamp;
        let mut list = cyberpunk::List::new(out_w, out_h, STEP * so);
        list.lift(&city, across, down);
        painter.canvas.list = Some(list);
    }
    // How much of an extra; `None` when it is off.
    let amount = |fx: Fx| {
        Some(p.fx_amount[fx as usize].clamp(0.0, FX_MOST)).filter(|a| p.fx.contains(fx) && *a > 0.0)
    };
    if amount(Fx::Rain).is_some() && !cyber {
        painter.canvas.mirror = Some(vec![0; out_w as usize * out_h as usize]);
    }

    // --- The ground: streets and water, which hide nothing ----------------------
    let passes: &[Pass] = if p.traffic {
        &[Pass::Road, Pass::Traffic]
    } else {
        &[Pass::Road]
    };
    for &pass in passes {
        for s in sum_range.0..=sum_range.1 {
            if s.rem_euclid(16) == 0 {
                cancel.check()?;
            }
            for d in diff_range.0..=diff_range.1 {
                if (s + d).rem_euclid(2) != 0 {
                    continue;
                }
                let (i, j) = ((s + d) / 2, (s - d) / 2);
                let street = city.street(i, j);
                if city.water(i, j) && !(street && city.bridge(i, j)) {
                    painter.water(&city, i, j, pass);
                } else if street {
                    painter.street(&city, i, j, pass);
                }
            }
        }
    }

    // --- The blocks, from the back to the front ---------------------------------
    // The blocks that can have a step in sight: u is half the sum plus the
    // difference, v half the sum less the difference.
    let u_range = (
        (sum_range.0 + diff_range.0).div_euclid(2),
        (sum_range.1 + diff_range.1).div_euclid(2) + 1,
    );
    let v_range = (
        (sum_range.0 - diff_range.1).div_euclid(2),
        (sum_range.1 - diff_range.0).div_euclid(2) + 1,
    );
    let mut blocks: Vec<(i64, i64)> = Vec::new();
    for bi in u_range.0.div_euclid(pi)..=u_range.1.div_euclid(pi) {
        for bj in v_range.0.div_euclid(pj)..=v_range.1.div_euclid(pj) {
            let (u0, v0) = (bi * pi, bj * pj);
            let (u1, v1) = (u0 + pi, v0 + pj);
            // The sums and differences its corners span.
            let (smin, smax) = (u0 + v0, u1 + v1);
            let (dmin, dmax) = (u0 - v1, u1 - v0);
            if smax >= sum_range.0
                && smin <= sum_range.1
                && dmax >= diff_range.0
                && dmin <= diff_range.1
            {
                blocks.push((bi, bj));
            }
        }
    }
    blocks.sort_by_key(|&(bi, bj)| (bi + bj, bi));
    if cyber {
        painter.choose(&city, &blocks, across, down);
    }
    let mut buildings = 0usize;
    let mut floors = 0u32;
    for (n, &(bi, bj)) in blocks.iter().enumerate() {
        if n % 8 == 0 {
            cancel.check()?;
        }
        // What is in the air over the streets at the back of the block comes
        // before its buildings, which stand in front of it.
        if p.flying || p.hyperloop {
            painter.canvas.aloft(true);
            for j in bj * pj..bj * pj + pj {
                painter.sky(&city, bi * pi, j, p.flying, p.hyperloop);
            }
            for i in bi * pi + 1..bi * pi + pi {
                painter.sky(&city, i, bj * pj, p.flying, p.hyperloop);
            }
            painter.canvas.aloft(false);
        }
        if cyber {
            painter.spans(&city, bi, bj);
        }
        for lot in city.lots(bi, bj) {
            match lot.what {
                Use::Building(height) => {
                    if cyber {
                        painter.tower(&city, &lot, height);
                    } else {
                        painter.building(&city, &lot, height);
                    }
                    let (cu, cv) = (
                        (lot.u0 + lot.u1) as f64 / 2.0,
                        (lot.v0 + lot.v1) as f64 / 2.0,
                    );
                    if inside(cu, cv) {
                        buildings += 1;
                        floors = floors.max((height / FLOOR).round() as u32);
                    }
                }
                Use::Empty => painter.quay(&city, &lot),
                Use::Park | Use::Square => painter.open(&city, &lot),
                Use::Stadium => painter.stadium(&city, &lot),
                Use::Plant => {
                    painter.plant(&city, &lot);
                    if cyber {
                        painter.flare(&city, &lot);
                    }
                }
            }
        }
    }
    cancel.check()?;

    // --- Over Highrise the hyperloop runs above the roofs ----------------------
    if p.hyperloop && p.district == District::Highrise {
        let z = TALLEST + 2.0;
        let reach = z as i64 + 2;
        for i in (u_range.0..=u_range.1 + reach).filter(|i| i.rem_euclid(pi) == 0) {
            if !city.tube(i) {
                continue;
            }
            for j in v_range.0..=v_range.1 + reach {
                painter.tube(&city, i, j, z, false);
            }
        }
        cancel.check()?;
    }

    // --- The airships, which are above everything, the farthest first ----------
    if p.flying {
        let z = TALLEST + 6.0;
        // One that hangs this high shows this much farther up the picture
        // than the ground under it.
        let reach = z as i64 + 2;
        let mut cells: Vec<(i64, i64)> = Vec::new();
        for ci in u_range.0.div_euclid(AIR_CELL)..=(u_range.1 + reach).div_euclid(AIR_CELL) {
            for cj in v_range.0.div_euclid(AIR_CELL)..=(v_range.1 + reach).div_euclid(AIR_CELL) {
                cells.push((ci, cj));
            }
        }
        cells.sort_by_key(|&(ci, cj)| (ci + cj, ci));
        painter.canvas.aloft(true);
        for cell in cells {
            painter.airship(&city, cell, z);
        }
        painter.canvas.aloft(false);
    }

    // --- The extras that are part of the city -----------------------------------
    // What mirrors is settled now: the beams and the rain are in the air.
    let mirror = painter.canvas.mirror.take();
    if let Some(amount) = amount(Fx::Searchlights) {
        for &(bi, bj) in &blocks {
            painter.searchlight(&city, bi, bj, amount);
        }
    }
    let rain = amount(Fx::Rain).unwrap_or(0.0);
    let painted = if cyber {
        let list = painter.canvas.list.take().expect("the shapes were kept");
        Some(cyberpunk::render(
            &list,
            &cyberpunk::Scene {
                city: &city,
                colours: &colours,
                hour: &hour,
                glow,
                rain,
                fog: amount(Fx::Haze).unwrap_or(0.0),
                sums: (sum_range.0, sum_range.1),
                diffs: (diff_range.0, diff_range.1),
            },
            cancel,
        )?)
    } else {
        None
    };
    if rain > 0.0 && !cyber {
        painter.rain(city.seed, aspect, rain);
    }
    cancel.check()?;

    let Canvas { mut seen, lit, .. } = painter.canvas;
    let (w, h) = (out_w as usize, out_h as usize);
    // --- Wet ground: darker, and the lights above it run down it ----------------
    if let Some(mirror) = mirror {
        // A light fades over this many pixels down the picture.
        let keep = 1.0 - 1.0 / (22.0 * so);
        let mut trail = vec![0.0f64; w * 3];
        let mut shine = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let wet = f64::from(mirror[y * w + x]) / 255.0;
                let at = (y * w + x) * 3;
                for c in 0..3 {
                    let t = &mut trail[x * 3 + c];
                    *t = (*t * keep).max(f64::from(lit[at + c]));
                    if wet > 0.0 {
                        shine[at + c] = t.round_ties_even() as u8;
                        seen[at + c] = (f64::from(seen[at + c])
                            * (1.0 - (0.3 * rain).min(1.0) * wet))
                            .round_ties_even() as u8;
                    }
                }
            }
        }
        cancel.check()?;
        // The water is never still: what it mirrors is a little blurred.
        let shine = pil::bytes(&pil::gaussian_blur(
            &pil::from_bytes("RGB", out_w, out_h, &shine),
            1.3 * so,
        ));
        for (n, &wet) in mirror.iter().enumerate() {
            if wet == 0 {
                continue;
            }
            let wet = f64::from(wet) / 255.0 * (0.75 * rain).min(1.0);
            for c in 0..3 {
                let (was, add) = (
                    f64::from(seen[n * 3 + c]),
                    f64::from(shine[n * 3 + c]) * wet,
                );
                seen[n * 3 + c] =
                    (255.0 - (255.0 - was) * (255.0 - add) / 255.0).round_ties_even() as u8;
            }
        }
        cancel.check()?;
    }

    // --- The glow of everything that gives light --------------------------------
    let (img, lit_img) = if let Some(painted) = painted {
        painted
    } else {
        (
            pil::from_bytes("RGB", out_w, out_h, &seen),
            pil::from_bytes("RGB", out_w, out_h, &lit),
        )
    };
    drop(seen);
    drop(lit);
    let (quarter_w, quarter_h) = ((out_w / 4).max(1), (out_h / 4).max(1));
    let halo = |radius: f64, strength: f64| {
        let small = pil::resize(&lit_img, quarter_w, quarter_h, Resample::Bilinear);
        let wide = pil::resize(
            &pil::gaussian_blur(&small, radius * so),
            out_w,
            out_h,
            Resample::Bicubic,
        );
        pil::point(&wide, |v| f64::from(v) * strength)
    };
    let mut img = if glow > 0.0 && !cyber {
        let tight = halo(1.3, 1.0 * glow);
        let wide = halo(7.0, 0.8 * glow);
        pil::screen(&img, &pil::screen(&wide, &tight))
    } else {
        img
    };
    cancel.check()?;

    // --- Haze: the far city, up the picture, fades into lit air ------------------
    if let Some(amount) = amount(Fx::Haze).filter(|_| !cyber) {
        let c = &colours;
        // Dark and of the city's own light at night, pale by day and warm
        // under a low sun.
        let night = lerp_col(lerp_col(c.road, [0.55, 0.6, 0.75], 0.22), c.neon[0], 0.2);
        let day = lerp_col([0.8, 0.84, 0.9], [0.96, 0.76, 0.58], 0.45 * hour.warm);
        let air = lerp_col(night, day, hour.day);
        let (mw, mh) = (quarter_w as usize, quarter_h as usize);
        let mut mask = Vec::with_capacity(mw * mh);
        for y in 0..mh {
            // 0 at the bottom of the picture, 1 at the top.
            let up = 1.0 - (y as f64 + 0.5) / mh as f64;
            for x in 0..mw {
                // Banks of it, some hundred pixels across.
                let (u, v) = (
                    (x as f64 + 0.5) / mh as f64 * 1080.0 / STEP,
                    (y as f64 + 0.5) / mh as f64 * 1080.0 / STEP,
                );
                let bank = city.noise(u, v * 2.5, 9.0, 63);
                let thick = smoothstep(0.1, 1.0, up) * 0.66 * amount * (0.62 + 0.76 * bank);
                mask.push((255.0 * thick.clamp(0.0, 1.0)).round_ties_even() as u8);
            }
        }
        let mask = pil::resize(
            &pil::from_l(quarter_w, quarter_h, &mask),
            out_w,
            out_h,
            Resample::Bicubic,
        );
        let px = |v: f64| (255.0 * v).round_ties_even() as u8;
        let airs = pil::new(
            "RGB",
            out_w,
            out_h,
            (px(air[0]), px(air[1]), px(air[2]), 255),
        );
        img = pil::composite(&airs, &img, &mask);
        // The lights carry far in it.
        if glow > 0.0 {
            img = pil::screen(&img, &halo(22.0, 0.55 * glow * amount));
        }
        cancel.check()?;
    }

    // --- A lens: streaks across the brightest lights ----------------------------
    if let Some(amount) = amount(Fx::Lens) {
        // By day a light is drawn fainter, in colour and in cover: what is
        // bright counts by how it would be at night.
        let faint = hour.lamp * hour.lamp;
        let bright = pil::point(&lit_img, |v| (f64::from(v) / faint - 120.0) * 1.9);
        let thin = pil::resize(
            &bright,
            (out_w / 48).max(1),
            (out_h / 2).max(1),
            Resample::Bilinear,
        );
        let streaks = pil::resize(&thin, out_w, out_h, Resample::Bicubic);
        // They pale by day like the lights, and follow the glow, but a city
        // without any keeps faint ones.
        let strength = 1.6 * hour.lamp * glow.max(0.25) * amount;
        img = pil::screen(&img, &pil::point(&streaks, |v| f64::from(v) * strength));
        cancel.check()?;
    }

    // --- Chromatic aberration: a colour fringe that grows towards the sides -----
    if let Some(amount) = amount(Fx::Aberration) {
        // Red is drawn a little larger than green, and green than blue.
        let bands = pil::split(&img);
        let grown = |band: &Image, by: u32| {
            if by == 0 {
                return band.clone();
            }
            let tall = (u64::from(by) * u64::from(out_h) / u64::from(out_w)).max(1) as u32;
            let big = pil::resize(band, out_w + 2 * by, out_h + 2 * tall, Resample::Bicubic);
            pil::crop(
                &big,
                by as i32,
                tall as i32,
                (by + out_w) as i32,
                (tall + out_h) as i32,
            )
        };
        // In a small picture the fringe is under a pixel wide: then it is
        // one of a pixel, as much fainter.
        let by = (1.6 * so * amount).round().max(1.0) as u32;
        let share = (1.6 * so * amount).min(1.0);
        let fringed = |band: &Image, by: u32| pil::blend(band, &grown(band, by), share);
        img = pil::merge(
            "RGB",
            &[
                fringed(&bands[0], 2 * by),
                fringed(&bands[1], by),
                bands[2].clone(),
            ],
        );
        cancel.check()?;
    }

    // --- Bokeh: sharp across the middle, out of focus above and below, where
    // every bright light becomes a disc ------------------------------------------
    if let Some(amount) = amount(Fx::Bokeh) {
        // How far out of focus a row is, 0-1.
        let soft_at = |row: f64| smoothstep(0.15, 0.5, (row - 0.54).abs());
        // The lights are looked up in a small copy of a fixed height, so
        // that a picture of any size has the same discs.
        let (sw, sh) = (
            ((270.0 * wf / hf).round() as u32).clamp(1, 270 * 64),
            270u32,
        );
        let small = pil::bytes(&pil::resize(&lit_img, sw, sh, Resample::Bilinear));
        drop(lit_img);
        let (sw, sh) = (sw as usize, sh as usize);
        let most = |x: usize, y: usize| {
            let at = (y * sw + x) * 3;
            small[at].max(small[at + 1]).max(small[at + 2])
        };
        let floor = (105.0 * hour.lamp).max(6.0) as u8;
        let mut discs = vec![0u8; w * h * 3];
        let (kx, ky) = (w as f64 / sw as f64, h as f64 / sh as f64);
        for y in 0..sh {
            let soft = soft_at((y as f64 + 0.5) / sh as f64);
            if soft <= 0.02 {
                continue;
            }
            for x in 0..sw {
                let here = most(x, y);
                if here < floor {
                    continue;
                }
                // Only the brightest of its neighbourhood, the first of equals.
                let mut top = true;
                'near: for ny in y.saturating_sub(1)..=(y + 1).min(sh - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(sw - 1) {
                        let other = most(nx, ny);
                        if other > here || (other == here && (ny, nx) < (y, x)) {
                            top = false;
                            break 'near;
                        }
                    }
                }
                if !top {
                    continue;
                }
                let at = (y * sw + x) * 3;
                let (cx, cy) = ((x as f64 + 0.5) * kx, (y as f64 + 0.5) * ky);
                let radius = (2.5 + 9.5 * soft) * so * amount;
                let strength = 0.42 * soft;
                let (x0, x1) = (
                    (cx - radius - 1.0).max(0.0) as usize,
                    ((cx + radius + 1.0).max(0.0) as usize).min(w - 1),
                );
                let (y0, y1) = (
                    (cy - radius - 1.0).max(0.0) as usize,
                    ((cy + radius + 1.0).max(0.0) as usize).min(h - 1),
                );
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (dx, dy) = (px as f64 + 0.5 - cx, py as f64 + 0.5 - cy);
                        let far = (dx * dx + dy * dy).sqrt();
                        let cover = (radius - far + 0.5).clamp(0.0, 1.0);
                        if cover <= 0.0 {
                            continue;
                        }
                        // A little brighter along the rim, as a lens draws it.
                        let rim = 0.72 + 0.28 * smoothstep(0.6, 1.0, far / radius);
                        let to = (py * w + px) * 3;
                        for c in 0..3 {
                            let add = f64::from(small[at + c]) * strength * rim * cover;
                            discs[to + c] = (f64::from(discs[to + c]) + add)
                                .min(255.0)
                                .round_ties_even()
                                as u8;
                        }
                    }
                }
            }
            if y % 16 == 0 {
                cancel.check()?;
            }
        }
        let soft = pil::gaussian_blur(&img, 3.6 * so * amount);
        let mut mask = Vec::with_capacity(8 * h);
        for y in 0..h {
            let a = (255.0 * soft_at((y as f64 + 0.5) / h as f64)).round_ties_even() as u8;
            mask.extend_from_slice(&[a; 8]);
        }
        let mask = pil::resize(
            &pil::from_l(8, out_h, &mask),
            out_w,
            out_h,
            Resample::Bilinear,
        );
        img = pil::composite(&soft, &img, &mask);
        img = pil::screen(&img, &pil::from_bytes("RGB", out_w, out_h, &discs));
        cancel.check()?;
    } else {
        drop(lit_img);
    }

    // --- Darker towards the corners, and grain -------------------------------
    let shade = pil::resize(&pil::radial_gradient(), out_w, out_h, Resample::Bicubic);
    let shade = pil::point(&shade, |v| 255.0 - (f64::from(v) - 90.0).max(0.0) * 0.75);
    let img = pil::multiply(
        &img,
        &pil::merge("RGB", &[shade.clone(), shade.clone(), shade]),
    );
    let noise = pil::convert(&pil::noise(out_w, out_h, 14.0, p.grain), "RGB");
    let img = pil::blend(&img, &pil::overlay(&img, &noise), 0.3);
    Ok((
        img,
        Summary {
            palette,
            shared: p.shared,
            buildings,
            floors,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city(seed: i64, district: District) -> City {
        let mut rng = Random::new(i128::from(seed));
        City::new(&mut rng, seed, district, 1.0)
    }

    #[test]
    fn the_seed_palette_is_the_one_rendered() {
        for seed in [1, 2, 3, 40] {
            let p = Params {
                width: 192,
                height: 54,
                seed,
                grain: Grain::Flat,
                ..Params::default()
            };
            let (_, summary) = render(&p, &Cancel::NEVER).unwrap();
            assert_eq!(summary.palette, seed_palette(seed), "seed {seed}");
        }
    }

    #[test]
    fn a_shared_palette_changes_the_colours_only() {
        let p = Params {
            width: 192,
            height: 54,
            seed: 3,
            grain: Grain::Flat,
            ..Params::default()
        };
        let shared = Params {
            shared: palettes::shared("fusion"),
            ..p.clone()
        };
        let (a, sa) = render(&p, &Cancel::NEVER).unwrap();
        let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
        assert_ne!(pil::bytes(&a), pil::bytes(&b));
        assert_eq!(
            (sa.palette, sa.buildings, sa.floors),
            (sb.palette, sb.buildings, sb.floors)
        );
        assert!(sb.to_string().starts_with("fusion, "));
    }

    #[test]
    fn names_round_trip() {
        for &p in Palette::ALL {
            assert_eq!(Palette::from_name(p.name()), Some(p));
        }
        for &d in District::ALL {
            assert_eq!(District::from_name(d.name()), Some(d));
        }
        assert_eq!(Palette::from_name("gold"), None);
    }

    #[test]
    fn the_lots_of_a_block_fill_it_and_come_back_to_front() {
        for seed in 1..=12 {
            for &district in District::ALL {
                let city = city(seed, district);
                let (pi, pj) = city.every;
                for (bi, bj) in [(0, 0), (-3, 2), (5, -7), (11, 4)] {
                    let lots = city.lots(bi, bj);
                    // Every step of the block is in exactly one lot.
                    for i in bi * pi + 1..bi * pi + pi {
                        for j in bj * pj + 1..bj * pj + pj {
                            let n = lots
                                .iter()
                                .filter(|l| (l.u0..l.u1).contains(&i) && (l.v0..l.v1).contains(&j))
                                .count();
                            assert_eq!(n, 1, "seed {seed}, step ({i}, {j})");
                            assert!(!city.street(i, j));
                        }
                    }
                    // None is drawn before one that stands behind it.
                    for (n, front) in lots.iter().enumerate() {
                        for later in &lots[n + 1..] {
                            assert!(
                                !(later.u0 < front.u1 && later.v0 < front.v1),
                                "seed {seed}: {later:?} is behind {front:?} but drawn after it"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_harbour_has_water_and_some_bridges_cross_it() {
        for seed in 1..=8 {
            let dry = city(seed, District::Downtown);
            let wet = city(seed, District::Harbour);
            let mut water = 0;
            let mut bridges = 0;
            for i in -60..60 {
                for j in -60..60 {
                    assert!(!dry.water(i, j));
                    if wet.water(i, j) {
                        water += 1;
                        if wet.street(i, j) && wet.bridge(i, j) {
                            bridges += 1;
                        }
                    }
                }
            }
            assert!(water > 200, "seed {seed}: hardly any water ({water})");
            assert!(bridges > 0, "seed {seed}: no bridge");
        }
    }

    #[test]
    fn a_shape_covers_what_it_should() {
        // A square of 10 pixels: 100 pixels' worth of paint, edges and all.
        let mut canvas = Canvas::new(40, 40, [0.0; 3]);
        canvas.para(
            (10.5, 10.25),
            (10.0, 0.0),
            (0.0, 10.0),
            &Fill::light([1.0; 3], 1.0),
        );
        let sum: u64 = canvas.seen.iter().step_by(3).map(|&v| u64::from(v)).sum();
        assert!(
            (sum as f64 / 255.0 - 100.0).abs() < 0.5,
            "{}",
            sum as f64 / 255.0
        );
        assert_eq!(canvas.seen, canvas.lit);
        // A surface over it puts the light out.
        canvas.para((0.0, 0.0), (40.0, 0.0), (0.0, 40.0), &Fill::flat([0.5; 3]));
        assert!(canvas.lit.iter().all(|&v| v == 0));
        assert!(canvas.seen.iter().all(|&v| v == 128));
        // A line thinner than a pixel is faint, not missing.
        canvas.line((5.0, 20.5), (35.0, 20.5), 0.25, &Fill::light([1.0; 3], 1.0));
        let on = f64::from(canvas.lit[(20 * 40 + 20) * 3]);
        assert!((on / 255.0 - 0.25).abs() < 0.02, "{on}");
    }
}
