//! Planet: a procedural planet seen from orbit, after the prototype in
//! `ideas/scripts/06_planet.py`.
//!
//! Not a port: the prototype is a one-off at a fixed size, with unseeded
//! noise. This is the same look written natively: continents from
//! domain-warped fractal noise, clouds stretched along latitude with their
//! shadows, diffuse light with a warm band along the terminator, a blue rim
//! and halo, city lights on the night side, stars, a nebula and a moon.
//!
//! Everything is defined on the sphere or in picture-relative coordinates, so
//! the same [`Params`] at a smaller size give the same scene, only smaller;
//! [`render_draft`] is just that. Detail finer than a pixel is left out
//! (fewer noise octaves) rather than aliased. Only the film grain differs
//! between sizes.
//!
//! The picture is made in bands of rows on all cores. Each band keeps its
//! own small buffers, so no full-size planes are held besides the result.

use crate::palettes::{self, Shared};
use crate::pil::{self, Grain, Image};
use crate::pyrandom::Random;
use crate::{Cancel, Cancelled, RenderError};
use std::borrow::Cow;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

// --- What to render ---------------------------------------------------------------

/// The kind of planet (`--world`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum World {
    /// Blue seas, green and brown land, snow on the peaks (the prototype).
    Earth,
    /// Rust and ochre, dry dark seabeds, a thin pale sky, few clouds.
    Desert,
    /// White-blue land, frozen seas, a pale cyan sky.
    Ice,
    /// Almost all water with small islands, under heavy cloud.
    Ocean,
    /// Gloaming's own: deep violet seas, magenta and teal land, cyan cities.
    Neon,
    /// Black basalt broken by glowing cracks, with seas of magma; it lights
    /// its own night side.
    Lava,
    /// Bands of cloud along the latitudes with curling edges and oval
    /// storms; the seed picks its colours ([`GasPalette`]).
    Gas,
    /// A star, lit by itself: granulation, sunspots, a corona and
    /// prominences; the seed picks its colours ([`SunPalette`]). It has no
    /// time of day.
    Sun,
    /// Airless cratered rock in relief under a low sun; the seed picks its
    /// colours ([`MoonPalette`]).
    Moon,
}

impl World {
    /// Every world, in the order the seed picks from.
    pub const ALL: [World; 9] = [
        World::Earth,
        World::Desert,
        World::Ice,
        World::Ocean,
        World::Neon,
        World::Lava,
        World::Gas,
        World::Sun,
        World::Moon,
    ];

    /// The name `--world` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            World::Earth => "earth",
            World::Desert => "desert",
            World::Ice => "ice",
            World::Ocean => "ocean",
            World::Neon => "neon",
            World::Lava => "lava",
            World::Gas => "gas",
            World::Sun => "sun",
            World::Moon => "moon",
        }
    }

    /// For people: "Earth", "Gas Giant".
    pub fn title(self) -> &'static str {
        match self {
            World::Earth => "Earth",
            World::Desert => "Desert",
            World::Ice => "Ice",
            World::Ocean => "Ocean",
            World::Neon => "Neon",
            World::Lava => "Lava",
            World::Gas => "Gas Giant",
            World::Sun => "Sun",
            World::Moon => "Moon",
        }
    }

    /// Whether the hour changes anything: a sun shines the same all day.
    pub fn has_time_of_day(self) -> bool {
        self != World::Sun
    }

    /// Whether it can have cities that light its night side: the worlds
    /// with land to live on.
    pub fn has_cities(self) -> bool {
        matches!(
            self,
            World::Earth | World::Desert | World::Ice | World::Ocean | World::Neon
        )
    }

    /// Whether it has a sky to hold clouds, haze or ash: a sun and a moon
    /// have none.
    pub fn has_clouds(self) -> bool {
        !matches!(self, World::Sun | World::Moon)
    }

    /// Whether a moon can stand in its sky: not beside a sun.
    pub fn has_moon(self) -> bool {
        self != World::Sun
    }

    /// Whether it is a planet, for names: "Planet Earth 7", but "Sun 5" and
    /// "Moon 12".
    pub fn is_planet(self) -> bool {
        !matches!(self, World::Sun | World::Moon)
    }

    /// The world called `name` (see [`World::name`]).
    pub fn from_name(name: &str) -> Option<World> {
        World::ALL.into_iter().find(|w| w.name() == name)
    }

    fn look(self) -> &'static Look {
        &LOOKS[self as usize]
    }
}

/// Where the planet is in the picture (`--view`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    /// A huge globe whose limb arcs across the lower part (the prototype).
    Horizon,
    /// The whole planet in view.
    Globe,
}

impl View {
    /// Both views, in the order the seed picks from.
    pub const ALL: [View; 2] = [View::Horizon, View::Globe];

    /// The name `--view` and the settings use.
    pub fn name(self) -> &'static str {
        match self {
            View::Horizon => "horizon",
            View::Globe => "globe",
        }
    }

    /// The view called `name` (see [`View::name`]).
    pub fn from_name(name: &str) -> Option<View> {
        View::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// How much of the sky is cloud when nothing else is said: the prototype's.
pub const DEFAULT_CLOUDS: f64 = 0.36;

/// Everything that decides a planet picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// Width of the picture in pixels.
    pub width: u32,
    /// Height of the picture in pixels; sizes in the scene scale with it.
    pub height: u32,
    /// Picks everything not set here; the same seed gives the same picture.
    pub seed: i64,
    /// `None`: the seed picks.
    pub world: Option<World>,
    /// `None`: the seed picks.
    pub view: Option<View>,
    /// Time of day 0-24; `None` is the prototype's light (late afternoon).
    pub hour: Option<f64>,
    /// Sunrise and sunset in hours, used with `hour` (default about
    /// 06:45-19:30, as synthwave has it).
    pub daylight: Option<(f64, f64)>,
    /// How much of the sky is cloud, 0-1 (the world makes it more or less).
    pub clouds: f64,
    /// A moon in the sky (only where the world has a sky behind it).
    pub moon: bool,
    /// Lit cities on the night side of the worlds that have them.
    pub city_lights: bool,
    /// Rings round a gas giant: `None`, the seed decides (about half get
    /// them). Nothing on other worlds.
    pub rings: Option<bool>,
    /// The colours of a gas giant, a sun or a moon by the name of one of
    /// their own palettes ([`own_palette_names`]); a name that is not the
    /// world's own, or `None`, leaves them to the seed. Nothing on other
    /// worlds.
    pub palette: Option<&'static str>,
    /// A shared palette for a gas giant's bands or a sun's disc, used
    /// instead of their own colours. Nothing on other worlds: a rocky
    /// world's colours are what kind of world it is, and a moon's are
    /// greys.
    pub shared: Option<&'static Shared>,
    /// The film grain over the finished picture.
    pub grain: Grain,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            width: 7680,
            height: 2160,
            seed: 0,
            world: None,
            view: None,
            hour: None,
            daylight: None,
            clouds: DEFAULT_CLOUDS,
            moon: true,
            city_lights: true,
            rings: None,
            palette: None,
            shared: None,
            grain: Grain::Random,
        }
    }
}

/// The colours of a gas giant, which its seed picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GasPalette {
    /// Cream zones, ochre and rust belts, a red storm (Jupiter).
    Jovian,
    /// Blue and teal with faint bands and a dark storm (Neptune).
    IceGiant,
    /// Violet, magenta and teal: Gloaming's own.
    Neon,
}

impl GasPalette {
    /// Every gas palette, in the order the seed picks from.
    pub const ALL: [GasPalette; 3] = [GasPalette::Jovian, GasPalette::IceGiant, GasPalette::Neon];

    /// The name in the summary: `gas (jovian), globe`.
    pub fn name(self) -> &'static str {
        match self {
            GasPalette::Jovian => "jovian",
            GasPalette::IceGiant => "ice-giant",
            GasPalette::Neon => "neon",
        }
    }

    /// The palette called `name` (see [`GasPalette::name`]).
    pub fn from_name(name: &str) -> Option<GasPalette> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// What the seed picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Summary {
    /// The world drawn.
    pub world: World,
    /// Where it is in the picture.
    pub view: View,
    /// For a gas giant, a sun or a moon: the colours its seed picked
    /// ([`GasPalette`], [`SunPalette`], [`MoonPalette`] names).
    pub palette: Option<&'static str>,
    /// Whether it has rings (gas giants only).
    pub rings: bool,
}

impl std::fmt::Display for Summary {
    /// `earth, horizon`; `gas (jovian), globe`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.palette {
            Some(p) if self.rings => write!(
                f,
                "{} ({p}, rings), {}",
                self.world.name(),
                self.view.name()
            ),
            Some(p) => write!(f, "{} ({p}), {}", self.world.name(), self.view.name()),
            None => write!(f, "{}, {}", self.world.name(), self.view.name()),
        }
    }
}

// --- The worlds ----------------------------------------------------------------------

/// The kind of surface a world has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Surface {
    /// Land and sea, clouds with shadows, city lights.
    Rocky,
    /// Crust and magma that glow by themselves; ash instead of clouds.
    Lava,
    /// Bands and storms of a gas giant.
    Gas,
    /// A star.
    Sun,
    /// Airless cratered rock.
    Moon,
}

/// A world's colours. Heights are mapped to 0-255 with the sea level at 128,
/// as in the prototype; colours are 0-255 unless said otherwise.
struct Look {
    /// How the surface is made.
    surface: Surface,
    /// Surface colour by height.
    stops: &'static [(f32, [f32; 3])],
    /// Share of the surface in view below sea level.
    sea: f64,
    /// Rim of the atmosphere on the disc, and how strong it is.
    atm: [f32; 3],
    atm_strength: f32,
    /// Halo outside the limb (0-1): day side, at the terminator, just past
    /// it, and night.
    halo: [[f32; 3]; 4],
    halo_strength: f32,
    /// The band along the terminator.
    warm: [f32; 3],
    cloud: [f32; 3],
    /// More or fewer clouds than asked for.
    cloud_bias: f64,
    city: [f32; 3],
    /// Faint nebula in the sky (0-1).
    nebula: [f32; 3],
}

const EARTH_STOPS: &[(f32, [f32; 3])] = &[
    (0.0, [3.0, 8.0, 40.0]),
    (60.0, [5.0, 22.0, 78.0]),
    (105.0, [8.0, 52.0, 120.0]),
    (122.0, [14.0, 104.0, 150.0]),
    (127.0, [40.0, 170.0, 180.0]),
    (128.0, [150.0, 140.0, 96.0]),
    (131.0, [46.0, 104.0, 58.0]),
    (160.0, [30.0, 84.0, 50.0]),
    (190.0, [96.0, 104.0, 60.0]),
    (215.0, [120.0, 92.0, 70.0]),
    (244.0, [112.0, 96.0, 100.0]),
    (252.0, [225.0, 228.0, 235.0]),
    (255.0, [250.0, 250.0, 255.0]),
];

const DESERT_STOPS: &[(f32, [f32; 3])] = &[
    (0.0, [34.0, 18.0, 12.0]),
    (60.0, [56.0, 30.0, 18.0]),
    (105.0, [80.0, 44.0, 26.0]),
    (122.0, [102.0, 58.0, 32.0]),
    (127.0, [122.0, 72.0, 40.0]),
    (128.0, [176.0, 116.0, 62.0]),
    (140.0, [192.0, 124.0, 64.0]),
    (170.0, [206.0, 146.0, 84.0]),
    (200.0, [176.0, 92.0, 52.0]),
    (232.0, [140.0, 74.0, 48.0]),
    (250.0, [214.0, 190.0, 168.0]),
    (255.0, [238.0, 226.0, 210.0]),
];

const ICE_STOPS: &[(f32, [f32; 3])] = &[
    (0.0, [52.0, 78.0, 118.0]),
    (60.0, [78.0, 112.0, 156.0]),
    (105.0, [112.0, 152.0, 192.0]),
    (122.0, [150.0, 188.0, 218.0]),
    (127.0, [176.0, 208.0, 232.0]),
    (128.0, [206.0, 222.0, 240.0]),
    (150.0, [226.0, 236.0, 248.0]),
    (190.0, [204.0, 218.0, 238.0]),
    (225.0, [176.0, 192.0, 220.0]),
    (248.0, [236.0, 242.0, 252.0]),
    (255.0, [255.0, 255.0, 255.0]),
];

const NEON_STOPS: &[(f32, [f32; 3])] = &[
    (0.0, [10.0, 2.0, 30.0]),
    (60.0, [22.0, 6.0, 62.0]),
    (105.0, [42.0, 10.0, 100.0]),
    (122.0, [74.0, 22.0, 150.0]),
    (127.0, [120.0, 64.0, 224.0]),
    (128.0, [255.0, 96.0, 206.0]),
    (133.0, [206.0, 40.0, 170.0]),
    (165.0, [128.0, 30.0, 150.0]),
    (195.0, [32.0, 150.0, 170.0]),
    (228.0, [24.0, 200.0, 200.0]),
    (246.0, [176.0, 128.0, 255.0]),
    (255.0, [255.0, 222.0, 255.0]),
];

/// Lava: the crust above the magma, black-brown and dark.
const LAVA_STOPS: &[(f32, [f32; 3])] = &[
    (0.0, [34.0, 20.0, 16.0]),
    (128.0, [34.0, 20.0, 16.0]),
    (140.0, [30.0, 24.0, 22.0]),
    (175.0, [38.0, 30.0, 26.0]),
    (215.0, [46.0, 38.0, 34.0]),
    (255.0, [62.0, 54.0, 50.0]),
];

const LOOKS: [Look; 9] = [
    // Earth: the prototype's colours.
    Look {
        surface: Surface::Rocky,
        stops: EARTH_STOPS,
        sea: 0.47,
        atm: [70.0, 150.0, 255.0],
        atm_strength: 1.0,
        halo: [
            [0.30, 0.62, 1.0],
            [0.9, 0.42, 0.30],
            [0.10, 0.10, 0.25],
            [0.03, 0.04, 0.10],
        ],
        halo_strength: 1.0,
        warm: [255.0, 120.0, 60.0],
        cloud: [236.0, 242.0, 248.0],
        cloud_bias: 1.0,
        city: [255.0, 190.0, 110.0],
        nebula: [0.16, 0.07, 0.30],
    },
    // Desert
    Look {
        surface: Surface::Rocky,
        stops: DESERT_STOPS,
        sea: 0.30,
        atm: [214.0, 176.0, 150.0],
        atm_strength: 0.55,
        halo: [
            [0.78, 0.64, 0.52],
            [0.95, 0.50, 0.30],
            [0.16, 0.10, 0.10],
            [0.04, 0.03, 0.04],
        ],
        halo_strength: 0.6,
        warm: [255.0, 136.0, 70.0],
        cloud: [240.0, 228.0, 214.0],
        cloud_bias: 0.35,
        city: [255.0, 200.0, 130.0],
        nebula: [0.20, 0.08, 0.18],
    },
    // Ice
    Look {
        surface: Surface::Rocky,
        stops: ICE_STOPS,
        sea: 0.50,
        atm: [120.0, 220.0, 255.0],
        atm_strength: 0.9,
        halo: [
            [0.42, 0.86, 1.0],
            [0.85, 0.55, 0.50],
            [0.10, 0.14, 0.26],
            [0.03, 0.05, 0.10],
        ],
        halo_strength: 0.9,
        warm: [255.0, 150.0, 110.0],
        cloud: [236.0, 246.0, 255.0],
        cloud_bias: 0.85,
        city: [255.0, 200.0, 140.0],
        nebula: [0.08, 0.12, 0.28],
    },
    // Ocean
    Look {
        surface: Surface::Rocky,
        stops: EARTH_STOPS,
        sea: 0.88,
        atm: [70.0, 160.0, 255.0],
        atm_strength: 1.1,
        halo: [
            [0.32, 0.66, 1.0],
            [0.9, 0.44, 0.32],
            [0.10, 0.11, 0.26],
            [0.03, 0.04, 0.10],
        ],
        halo_strength: 1.05,
        warm: [255.0, 120.0, 70.0],
        cloud: [238.0, 244.0, 250.0],
        cloud_bias: 1.7,
        city: [255.0, 190.0, 110.0],
        nebula: [0.10, 0.08, 0.30],
    },
    // Neon
    Look {
        surface: Surface::Rocky,
        stops: NEON_STOPS,
        sea: 0.50,
        atm: [255.0, 90.0, 220.0],
        atm_strength: 1.0,
        halo: [
            [0.95, 0.38, 0.95],
            [1.0, 0.36, 0.42],
            [0.20, 0.06, 0.30],
            [0.06, 0.02, 0.12],
        ],
        halo_strength: 1.0,
        warm: [255.0, 80.0, 120.0],
        cloud: [236.0, 222.0, 255.0],
        cloud_bias: 0.9,
        city: [90.0, 240.0, 255.0],
        nebula: [0.26, 0.05, 0.34],
    },
    // Lava: a thin smoky sky, dark ash for clouds, its own glow.
    Look {
        surface: Surface::Lava,
        stops: LAVA_STOPS,
        sea: 0.22,
        atm: [200.0, 100.0, 50.0],
        atm_strength: 0.35,
        halo: [
            [0.50, 0.30, 0.18],
            [0.80, 0.38, 0.16],
            [0.14, 0.06, 0.04],
            [0.04, 0.02, 0.02],
        ],
        halo_strength: 0.55,
        warm: [255.0, 130.0, 70.0],
        cloud: [30.0, 26.0, 25.0],
        cloud_bias: 0.4,
        city: [0.0; 3],
        nebula: [0.22, 0.07, 0.14],
    },
    // Gas: rim, halo and band colours come from its palette.
    Look {
        surface: Surface::Gas,
        stops: LAVA_STOPS,
        sea: 0.5,
        atm: [0.0; 3],
        atm_strength: 1.0,
        halo: [[0.0; 3]; 4],
        halo_strength: 0.9,
        warm: [255.0, 150.0, 100.0],
        cloud: [245.0, 242.0, 236.0],
        cloud_bias: 0.7,
        city: [0.0; 3],
        nebula: [0.12, 0.08, 0.26],
    },
    // Sun: its colours come from its palette; no sky of its own.
    Look {
        surface: Surface::Sun,
        stops: LAVA_STOPS,
        sea: 0.5,
        atm: [0.0; 3],
        atm_strength: 0.0,
        halo: [[0.0; 3]; 4],
        halo_strength: 0.0,
        warm: [255.0; 3],
        cloud: [0.0; 3],
        cloud_bias: 0.0,
        city: [0.0; 3],
        nebula: [0.14, 0.07, 0.20],
    },
    // Moon: no air, so no rim and no halo.
    Look {
        surface: Surface::Moon,
        stops: LAVA_STOPS,
        sea: 0.5,
        atm: [0.0; 3],
        atm_strength: 0.0,
        halo: [[0.0; 3]; 4],
        halo_strength: 0.0,
        warm: [255.0; 3],
        cloud: [0.0; 3],
        cloud_bias: 0.0,
        city: [0.0; 3],
        nebula: [0.12, 0.08, 0.24],
    },
];

// --- Gas giants ------------------------------------------------------------------------

/// A gas giant's colours: a ramp from the darkest belt to the palest zone,
/// how much of it the bands use, and the colours of poles, storms, rim and
/// halo.
#[derive(Clone)]
struct GasLook {
    ramp: Cow<'static, [(f32, [f32; 3])]>,
    /// 1: bands use the whole ramp; less: faint bands.
    contrast: f32,
    polar: [f32; 3],
    /// The large storm and the small ones.
    storm: [f32; 3],
    oval: [f32; 3],
    haze: [f32; 3],
    atm: [f32; 3],
    halo: [[f32; 3]; 4],
}

const GAS_LOOKS: [GasLook; 3] = [
    // Jovian
    GasLook {
        ramp: Cow::Borrowed(&[
            (0.0, [112.0, 66.0, 48.0]),
            (0.28, [164.0, 104.0, 68.0]),
            (0.52, [200.0, 154.0, 108.0]),
            (0.78, [226.0, 204.0, 170.0]),
            (1.0, [242.0, 234.0, 216.0]),
        ]),
        contrast: 1.0,
        polar: [136.0, 128.0, 124.0],
        storm: [192.0, 92.0, 62.0],
        oval: [238.0, 232.0, 220.0],
        haze: [240.0, 236.0, 226.0],
        atm: [150.0, 170.0, 210.0],
        halo: [
            [0.55, 0.62, 0.80],
            [0.90, 0.56, 0.36],
            [0.12, 0.10, 0.16],
            [0.03, 0.03, 0.05],
        ],
    },
    // Ice giant
    GasLook {
        ramp: Cow::Borrowed(&[
            (0.0, [34.0, 70.0, 160.0]),
            (0.45, [62.0, 122.0, 206.0]),
            (0.75, [86.0, 160.0, 214.0]),
            (1.0, [138.0, 196.0, 236.0]),
        ]),
        contrast: 0.3,
        polar: [52.0, 92.0, 178.0],
        storm: [22.0, 36.0, 104.0],
        oval: [226.0, 240.0, 255.0],
        haze: [214.0, 234.0, 255.0],
        atm: [110.0, 180.0, 255.0],
        halo: [
            [0.36, 0.66, 1.0],
            [0.70, 0.55, 0.60],
            [0.08, 0.12, 0.24],
            [0.02, 0.04, 0.10],
        ],
    },
    // Neon
    GasLook {
        ramp: Cow::Borrowed(&[
            (0.0, [48.0, 18.0, 108.0]),
            (0.3, [106.0, 38.0, 168.0]),
            (0.55, [198.0, 58.0, 170.0]),
            (0.8, [44.0, 164.0, 178.0]),
            (1.0, [214.0, 184.0, 242.0]),
        ]),
        contrast: 0.9,
        polar: [66.0, 28.0, 116.0],
        storm: [255.0, 92.0, 200.0],
        oval: [130.0, 240.0, 255.0],
        haze: [236.0, 214.0, 255.0],
        atm: [255.0, 90.0, 220.0],
        halo: [
            [0.95, 0.38, 0.95],
            [1.0, 0.36, 0.42],
            [0.20, 0.06, 0.30],
            [0.06, 0.02, 0.12],
        ],
    },
];

/// An oval storm: centre (latitude, longitude, radians), half sizes along
/// the longitude and the latitude (radians on the sphere), how much it
/// swirls (signed), and its colour.
#[derive(Clone, Copy, Debug)]
struct Storm {
    lat: f32,
    lon: f32,
    a: f32,
    b: f32,
    swirl: f32,
    colour: [f32; 3],
}

/// A gas giant: its palette, its bands (the upper edge of each in
/// latitude/90 degrees, with its colour), its storms, and the turn from view
/// space to planet space (planet y is the axis).
struct Gas {
    look: GasLook,
    edges: Vec<f32>,
    colours: Vec<[f32; 3]>,
    storms: Vec<Storm>,
    rot: [[f32; 3]; 3],
}

/// A gas giant's own stream of random numbers, so nothing else changes.
fn gas_rng(seed: i64) -> Random {
    let s = seed as u64;
    Random::from_key(&[s as u32, (s >> 32) as u32, 0x6761_7321])
}

/// The palette a gas giant's seed picks: the first draw of its stream.
fn gas_palette(seed: i64) -> GasPalette {
    GasPalette::ALL[gas_rng(seed).choice_index(GasPalette::ALL.len())]
}

/// 3x3 matrix product.
fn matmul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut m = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn gas(p: &Params, view: View, opening: Option<f64>) -> Gas {
    let mut rng = gas_rng(p.seed);
    // Always drawn, so the rest does not depend on what is set.
    let drawn = GasPalette::ALL[rng.choice_index(GasPalette::ALL.len())];
    let palette = p.palette.and_then(GasPalette::from_name).unwrap_or(drawn);
    let look = p
        .shared
        .map_or_else(|| GAS_LOOKS[palette as usize].clone(), shared_gas_look);

    // The axis: turned in the picture by up to 25 degrees; for the horizon
    // view tipped towards the viewer, so the bands run along the limb.
    let roll = rng.uniform(-25.0, 25.0).to_radians();
    let t = rng.random();
    let tip = match (opening, view) {
        // Rings need to be seen open: the pole leans towards (or away
        // from) the viewer by the opening angle.
        (Some(open), _) => open,
        (None, View::Horizon) => -(0.95 + 0.30 * t),
        (None, View::Globe) => -0.35 + 0.70 * t,
    };
    let spin = rng.uniform(0.0, 2.0 * PI);
    let (cr, sr, ct, st, cs, ss) = (
        roll.cos(),
        roll.sin(),
        tip.cos(),
        tip.sin(),
        spin.cos(),
        spin.sin(),
    );
    let rz = [[cr, -sr, 0.0], [sr, cr, 0.0], [0.0, 0.0, 1.0]];
    let rx = [[1.0, 0.0, 0.0], [0.0, ct, -st], [0.0, st, ct]];
    let ry = [[cs, 0.0, ss], [0.0, 1.0, 0.0], [-ss, 0.0, cs]];
    let m = matmul(ry, matmul(rx, rz));
    let rot = m.map(|row| row.map(|v| v as f32));

    // Bands from pole to pole: a few broad zones, many thin belts, light
    // and dark mostly taking turns.
    let (mut edges, mut colours) = (Vec::new(), Vec::new());
    let mut u = -1.0;
    let mut light = rng.random() < 0.5;
    while u < 1.0 {
        let broad = rng.random() < 0.3;
        let width = if broad {
            rng.uniform(0.10, 0.24)
        } else {
            rng.uniform(0.025, 0.08)
        };
        if rng.random() < 0.78 {
            light = !light;
        }
        let tone = if light {
            rng.uniform(0.58, 1.0)
        } else {
            rng.uniform(0.0, 0.45)
        };
        let tone = 0.5 + (tone - 0.5) * f64::from(look.contrast);
        let mut c = colour_at(&look.ramp, tone as f32);
        for v in &mut c {
            *v = (*v + rng.uniform(-7.0, 7.0) as f32).clamp(0.0, 255.0);
        }
        u += width;
        edges.push(u.min(1.0) as f32);
        colours.push(c);
    }

    // Storms where the view shows them: a disc point, turned to planet
    // space. The first may be large.
    let zone = |rng: &mut Random| match view {
        View::Globe => (rng.uniform(-0.55, 0.55), rng.uniform(-0.5, 0.5)),
        View::Horizon => (rng.uniform(-0.45, 0.45), rng.uniform(-0.95, -0.82)),
    };
    let mut storms = Vec::new();
    for i in 0..2 {
        let (sx, sy) = zone(&mut rng);
        let big = i == 0 && rng.random() < 0.65;
        let there = rng.random() < if i == 0 { 1.0 } else { 0.7 };
        let a = if big {
            rng.uniform(0.10, 0.19)
        } else {
            rng.uniform(0.035, 0.07)
        };
        let b = a * rng.uniform(0.45, 0.62);
        let swirl = rng.uniform(2.2, 3.4) * if rng.random() < 0.5 { 1.0 } else { -1.0 };
        if !there {
            continue;
        }
        let sz = (1.0 - sx * sx - sy * sy).max(0.0).sqrt();
        let q = mul(&rot, [sx as f32, sy as f32, sz as f32]);
        storms.push(Storm {
            lat: q[1].clamp(-1.0, 1.0).asin(),
            lon: q[0].atan2(q[2]),
            a: a as f32,
            b: b as f32,
            swirl: swirl as f32,
            colour: if big { look.storm } else { look.oval },
        });
    }
    Gas {
        look,
        edges,
        colours,
        storms,
        rot,
    }
}

// --- Suns ------------------------------------------------------------------------------

/// The colours of a sun, which its seed picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SunPalette {
    /// Yellow-white, orange at the limb: ours.
    Yellow,
    /// Deep red-orange with big spots.
    RedDwarf,
    /// Blue-white.
    BlueWhite,
    /// Magenta and violet with cyan prominences: Gloaming's own.
    Neon,
}

impl SunPalette {
    /// Every sun palette, in the order the seed picks from.
    pub const ALL: [SunPalette; 4] = [
        SunPalette::Yellow,
        SunPalette::RedDwarf,
        SunPalette::BlueWhite,
        SunPalette::Neon,
    ];

    /// The name in the summary: `sun (red-dwarf), globe`.
    pub fn name(self) -> &'static str {
        match self {
            SunPalette::Yellow => "yellow",
            SunPalette::RedDwarf => "red-dwarf",
            SunPalette::BlueWhite => "blue-white",
            SunPalette::Neon => "neon",
        }
    }

    /// The palette called `name` (see [`SunPalette::name`]).
    pub fn from_name(name: &str) -> Option<SunPalette> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

#[derive(Clone)]
struct SunLook {
    /// Disc colour from the limb (0) to the centre (1).
    ramp: Cow<'static, [(f32, [f32; 3])]>,
    corona: [f32; 3],
    prominence: [f32; 3],
    umbra: [f32; 3],
    /// Spot sizes, relative.
    spots: f32,
}

const SUN_LOOKS: [SunLook; 4] = [
    SunLook {
        ramp: Cow::Borrowed(&[
            (0.0, [170.0, 34.0, 6.0]),
            (0.25, [250.0, 104.0, 18.0]),
            (0.55, [255.0, 168.0, 50.0]),
            (1.0, [255.0, 230.0, 160.0]),
        ]),
        corona: [255.0, 214.0, 160.0],
        prominence: [255.0, 96.0, 60.0],
        umbra: [70.0, 26.0, 8.0],
        spots: 1.0,
    },
    SunLook {
        ramp: Cow::Borrowed(&[
            (0.0, [110.0, 14.0, 6.0]),
            (0.3, [200.0, 60.0, 18.0]),
            (0.65, [240.0, 120.0, 50.0]),
            (1.0, [255.0, 182.0, 112.0]),
        ]),
        corona: [255.0, 120.0, 70.0],
        prominence: [255.0, 70.0, 40.0],
        umbra: [50.0, 10.0, 4.0],
        spots: 1.8,
    },
    SunLook {
        ramp: Cow::Borrowed(&[
            (0.0, [70.0, 100.0, 200.0]),
            (0.3, [150.0, 180.0, 245.0]),
            (0.65, [210.0, 226.0, 255.0]),
            (1.0, [242.0, 246.0, 255.0]),
        ]),
        corona: [180.0, 210.0, 255.0],
        prominence: [200.0, 150.0, 255.0],
        umbra: [30.0, 40.0, 90.0],
        spots: 0.7,
    },
    SunLook {
        ramp: Cow::Borrowed(&[
            (0.0, [100.0, 20.0, 140.0]),
            (0.3, [200.0, 60.0, 200.0]),
            (0.65, [255.0, 140.0, 228.0]),
            (1.0, [255.0, 226.0, 250.0]),
        ]),
        corona: [255.0, 130.0, 236.0],
        prominence: [110.0, 236.0, 255.0],
        umbra: [50.0, 10.0, 70.0],
        spots: 1.1,
    },
];

/// A sunspot: its centre on the unit sphere (planet space) and the radius
/// of its dark umbra.
#[derive(Clone, Copy, Debug)]
struct Spot {
    centre: [f32; 3],
    r: f32,
}

/// A streamer in the corona: the angle round the disc it leaves at, its
/// width (radians), how far out it reaches (planet radii) and how bright.
#[derive(Clone, Copy, Debug)]
struct Streamer {
    angle: f32,
    width: f32,
    length: f32,
    amp: f32,
}

/// A prominence off the limb: an arch (a loop between two feet) or a tongue
/// (a flame-like plume), at an angle round the disc, its span (radians),
/// height and thickness (planet radii) and brightness.
#[derive(Clone, Copy, Debug)]
struct Prominence {
    angle: f32,
    span: f32,
    height: f32,
    thick: f32,
    arch: bool,
    amp: f32,
}

struct Sun {
    look: SunLook,
    spots: Vec<Spot>,
    /// Spot groups: centre and reach, for the faculae round them.
    groups: Vec<([f32; 3], f32)>,
    streamers: Vec<Streamer>,
    prominences: Vec<Prominence>,
    /// Granulation cells per planet radius.
    granules: f32,
    /// Lengths in the corona, relative to the planet radius.
    reach: f32,
}

fn stream(seed: i64, tag: u32) -> Random {
    let s = seed as u64;
    Random::from_key(&[s as u32, (s >> 32) as u32, tag])
}

fn sun_rng(seed: i64) -> Random {
    stream(seed, 0x7375_6e21)
}

fn moon_rng(seed: i64) -> Random {
    stream(seed, 0x6d6f_6f6e)
}

/// The palette drawn with, for the worlds that have them: the shared one
/// set, the own one set, or the seed's pick.
fn palette_name(world: World, p: &Params) -> Option<&'static str> {
    let own = |names: &[&'static str], drawn: &'static str| {
        Some(p.palette.filter(|n| names.contains(n)).unwrap_or(drawn))
    };
    let seed = p.seed;
    match world {
        World::Gas | World::Sun if p.shared.is_some() => p.shared.map(|s| s.name),
        World::Gas => own(
            &GasPalette::ALL.map(GasPalette::name),
            gas_palette(seed).name(),
        ),
        World::Sun => own(
            &SunPalette::ALL.map(SunPalette::name),
            SunPalette::ALL[sun_rng(seed).choice_index(SunPalette::ALL.len())].name(),
        ),
        World::Moon => own(
            &MoonPalette::ALL.map(MoonPalette::name),
            MoonPalette::ALL[moon_rng(seed).choice_index(MoonPalette::ALL.len())].name(),
        ),
        _ => None,
    }
}

/// A gas giant's colours from a shared palette: bands along its run from
/// dark to light, poles in its own deep hue, the most colourful colour as
/// the great storm, small ovals and haze nearly white, and an atmosphere
/// and halo lit in the palette's light.
fn shared_gas_look(shared: &'static Shared) -> GasLook {
    let c255 = |c: crate::pymath::Rgb| c.map(|v| (v * 255.0) as f32);
    let c1 = |c: crate::pymath::Rgb| c.map(|v| v as f32);
    let run = shared.ascent(0.45);
    let last = (run.len() - 1) as f32;
    let ramp: Vec<(f32, [f32; 3])> = run
        .iter()
        .enumerate()
        // Softer than the palette, as clouds are, and the darkest bands no
        // darker than a deep, lit colour.
        .map(|(i, &c)| {
            let c = palettes::saturate(c, 0.75);
            (
                i as f32 / last,
                c255(palettes::with_luma(c, palettes::luma(c).max(0.12))),
            )
        })
        .collect();
    let light = shared.lights(1)[0];
    let top = run[run.len() - 1];
    GasLook {
        ramp: Cow::Owned(ramp),
        contrast: 0.85,
        polar: c255(shared.shade(0.45, 0.6)),
        storm: c255(palettes::with_value(shared.vivid(1)[0], 0.85)),
        oval: c255(palettes::mix(top, [1.0; 3], 0.6)),
        haze: c255(shared.neutral(0.9, 0.3)),
        atm: c255(palettes::mix(light, [1.0; 3], 0.3)),
        halo: [
            c1(palettes::with_value(
                palettes::mix(light, [1.0; 3], 0.3),
                0.95,
            )),
            c1(palettes::with_value(light, 0.9)),
            c1(shared.night(0.24)),
            c1(shared.night(0.1)),
        ],
    }
}

/// A sun's colours from a shared palette: the disc from a deep colour at
/// the limb to the palette's lightest, nearly white, at the centre; the
/// corona in its light, prominences in its most colourful colour, dark
/// spots in its deep hue.
fn shared_sun_look(shared: &'static Shared) -> SunLook {
    let c255 = |c: crate::pymath::Rgb| c.map(|v| (v * 255.0) as f32);
    let run = shared.ascent(0.55);
    let last = (run.len() - 1) as f32;
    let ramp: Vec<(f32, [f32; 3])> = run
        .iter()
        .enumerate()
        // A star glows all over: no part of the disc darker than this.
        .map(|(i, &c)| {
            let v = c[0].max(c[1]).max(c[2]);
            (
                i as f32 / last,
                c255(if v < 0.7 {
                    palettes::with_value(c, 0.7)
                } else {
                    c
                }),
            )
        })
        .collect();
    let lights = shared.lights(2);
    SunLook {
        ramp: Cow::Owned(ramp),
        corona: c255(palettes::mix(lights[0], [1.0; 3], 0.4)),
        prominence: c255(lights[lights.len() - 1]),
        umbra: c255(shared.night(0.3)),
        spots: 1.0,
    }
}

/// A unit vector from latitude and longitude.
fn on_sphere(lat: f64, lon: f64) -> [f32; 3] {
    [
        (lat.cos() * lon.sin()) as f32,
        lat.sin() as f32,
        (lat.cos() * lon.cos()) as f32,
    ]
}

fn sun(p: &Params, view: View, rot: &[[f32; 3]; 3]) -> Sun {
    let mut rng = sun_rng(p.seed);
    let drawn = SunPalette::ALL[rng.choice_index(SunPalette::ALL.len())];
    let palette = p.palette.and_then(SunPalette::from_name).unwrap_or(drawn);
    let look = p
        .shared
        .map_or_else(|| SUN_LOOKS[palette as usize].clone(), shared_sun_look);
    // Where the face in view is, in planet space, so spot groups land on it.
    let front = mul(
        rot,
        [0.0, if view == View::Horizon { -0.85 } else { 0.0 }, 0.6],
    );
    let front_lon = f64::from(front[0]).atan2(f64::from(front[2]));
    let (mut spots, mut groups) = (Vec::new(), Vec::new());
    let count = 3 + rng.randbelow(5) as usize;
    for _ in 0..count {
        // Two belts either side of the equator.
        let side = if rng.random() < 0.5 { 1.0 } else { -1.0 };
        let lat = side * rng.uniform(7.0, 30.0).to_radians();
        let lon = front_lon + rng.uniform(-1.3, 1.3);
        let size = rng.uniform(0.006, 0.02) * f64::from(look.spots);
        let n = 1 + rng.randbelow(5) as usize;
        let centre = on_sphere(lat, lon);
        for k in 0..n {
            let (dlat, dlon) = if k == 0 {
                (0.0, 0.0)
            } else {
                (rng.uniform(-2.0, 2.0) * size, rng.uniform(-4.0, 4.0) * size)
            };
            let r = size * if k == 0 { 1.0 } else { rng.uniform(0.3, 0.8) };
            spots.push(Spot {
                centre: on_sphere(lat + dlat, lon + dlon / lat.cos()),
                r: r as f32,
            });
        }
        groups.push((centre, (size * 6.0) as f32));
    }
    // The limb the view shows: all of it, or the top arc.
    let around = |rng: &mut Random| match view {
        View::Globe => rng.uniform(-PI, PI) as f32,
        View::Horizon => (-std::f64::consts::FRAC_PI_2 + rng.uniform(-0.6, 0.6)) as f32,
    };
    let streamers = (0..5 + rng.randbelow(4))
        .map(|_| Streamer {
            angle: around(&mut rng),
            width: rng.uniform(0.04, 0.16) as f32,
            length: rng.uniform(0.25, 0.9) as f32,
            amp: rng.uniform(0.15, 0.4) as f32,
        })
        .collect();
    let prominences = (0..3 + rng.randbelow(4))
        .map(|_| {
            let arch = rng.random() < 0.55;
            Prominence {
                angle: around(&mut rng),
                span: rng.uniform(0.04, 0.14) as f32,
                height: rng.uniform(0.04, 0.11) as f32 * if arch { 1.0 } else { 1.3 },
                thick: rng.uniform(0.005, 0.011) as f32,
                arch,
                amp: rng.uniform(0.7, 1.2) as f32,
            }
        })
        .collect();
    Sun {
        look,
        spots,
        groups,
        streamers,
        prominences,
        granules: match view {
            View::Horizon => 260.0,
            View::Globe => 120.0,
        },
        reach: match view {
            View::Horizon => 0.45,
            View::Globe => 1.0,
        },
    }
}

// --- Moons -----------------------------------------------------------------------------

/// The colours of a moon world, which its seed picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MoonPalette {
    /// Our moon's greys.
    Lunar,
    /// Warm tan, like Mercury.
    Tan,
    /// Pale ice with long thin cracks.
    Icy,
}

impl MoonPalette {
    /// Every moon palette, in the order the seed picks from.
    pub const ALL: [MoonPalette; 3] = [MoonPalette::Lunar, MoonPalette::Tan, MoonPalette::Icy];

    /// The name in the summary: `moon (icy), globe`.
    pub fn name(self) -> &'static str {
        match self {
            MoonPalette::Lunar => "lunar",
            MoonPalette::Tan => "tan",
            MoonPalette::Icy => "icy",
        }
    }

    /// The palette called `name` (see [`MoonPalette::name`]).
    pub fn from_name(name: &str) -> Option<MoonPalette> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }
}

/// The names of the planet's own palettes, those of gas giants, suns and
/// moons, each once (`neon` is a gas giant's and a sun's).
pub fn own_palette_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = GasPalette::ALL.map(GasPalette::name).to_vec();
    for name in SunPalette::ALL
        .map(SunPalette::name)
        .into_iter()
        .chain(MoonPalette::ALL.map(MoonPalette::name))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

struct MoonLook {
    /// Dark plains and bright highlands.
    maria: [f32; 3],
    highland: [f32; 3],
    /// Fresh craters and their rays.
    fresh: [f32; 3],
    /// Long cracks, if any.
    cracks: Option<[f32; 3]>,
}

const MOON_LOOKS: [MoonLook; 3] = [
    MoonLook {
        maria: [72.0, 72.0, 76.0],
        highland: [168.0, 166.0, 162.0],
        fresh: [222.0, 220.0, 214.0],
        cracks: None,
    },
    MoonLook {
        maria: [96.0, 82.0, 68.0],
        highland: [176.0, 158.0, 136.0],
        fresh: [226.0, 214.0, 196.0],
        cracks: None,
    },
    MoonLook {
        maria: [150.0, 166.0, 182.0],
        highland: [214.0, 224.0, 236.0],
        fresh: [244.0, 248.0, 255.0],
        cracks: Some([150.0, 96.0, 72.0]),
    },
];

struct MoonWorld {
    look: &'static MoonLook,
    salt: u32,
}

fn moon_world(p: &Params) -> MoonWorld {
    let mut rng = moon_rng(p.seed);
    let drawn = MoonPalette::ALL[rng.choice_index(MoonPalette::ALL.len())];
    let palette = p.palette.and_then(MoonPalette::from_name).unwrap_or(drawn);
    MoonWorld {
        look: &MOON_LOOKS[palette as usize],
        salt: rng.getrandbits(32) as u32,
    }
}

// --- Rings -----------------------------------------------------------------------------

/// A gas giant's rings as the seed plans them: the opening angle (how far
/// the pole leans towards the viewer), inner and outer radius, and the
/// radial profile: bands (where they end, 0-1 across, density, tone), thin
/// gaps and one wide one (radius and half width, planet radii).
struct RingPlan {
    opening: f64,
    inner: f64,
    outer: f64,
    bands: Vec<(f32, f32, f32)>,
    gaps: Vec<(f32, f32)>,
    wide_gap: (f32, f32),
    /// Fine ringlets: random values every 0.002 planet radii.
    ringlets: Vec<f32>,
}

fn rings_rng(seed: i64) -> Random {
    stream(seed, 0x7269_6e67)
}

/// Whether a scene has rings: gas giants only, as set or as the seed
/// decides.
fn has_rings(world: World, p: &Params) -> bool {
    world == World::Gas && p.rings.unwrap_or_else(|| rings_rng(p.seed).random() < 0.5)
}

fn ring_plan(p: &Params, l: &Layout) -> Option<RingPlan> {
    if !has_rings(l.world, p) {
        return None;
    }
    let mut rng = rings_rng(p.seed);
    let _ = rng.random(); // the decision above
    let open = rng.uniform(14.0, 30.0).to_radians();
    // In the horizon view the near side of the ring faces up, across the
    // planet and into the sky above the limb; it has to open wider to reach
    // above the limb (outer radius x sine of the opening above 1).
    let opening = match l.view {
        View::Horizon => -(29.0 + (open.to_degrees() - 14.0) * 7.0 / 16.0).to_radians(),
        View::Globe => {
            if rng.random() < 0.5 {
                open
            } else {
                -open
            }
        }
    };
    let inner = rng.uniform(1.22, 1.32);
    let outer = rng.uniform(2.1, 2.35);
    let mut bands = Vec::new();
    let mut u = 0.0;
    while u < 1.0 {
        u += rng.uniform(0.06, 0.22);
        bands.push((
            u.min(1.0) as f32,
            rng.uniform(0.25, 0.95) as f32,
            rng.random() as f32,
        ));
    }
    let width = outer - inner;
    let gaps = (0..3 + rng.randbelow(4))
        .map(|_| {
            (
                (inner + width * rng.uniform(0.15, 0.95)) as f32,
                rng.uniform(0.002, 0.008) as f32,
            )
        })
        .collect();
    let wide_gap = (
        (inner + width * rng.uniform(0.55, 0.78)) as f32,
        rng.uniform(0.02, 0.045) as f32,
    );
    let ringlets = (0..((width / 0.002) as usize + 2))
        .map(|_| rng.random() as f32)
        .collect();
    Some(RingPlan {
        opening,
        inner,
        outer,
        bands,
        gaps,
        wide_gap,
        ringlets,
    })
}

/// Rings ready to draw: the axis in view space, and the profile as a table
/// over the radius with running sums, so any stretch of it averages in one
/// step (a pixel covering many thin gaps shows their average).
struct Rings {
    axis: [f32; 3],
    inner: f32,
    outer: f32,
    /// Running sum of the density, one more entry than samples.
    sums: Vec<f32>,
    colours: Vec<[f32; 3]>,
}

const RING_SAMPLES: usize = 4096;

impl Rings {
    fn new(plan: &RingPlan, axis: [f32; 3], look: &GasLook) -> Rings {
        let (inner, outer) = (plan.inner as f32, plan.outer as f32);
        let pale = |t: f32, k: f32| {
            let c = colour_at(&look.ramp, t);
            [
                c[0] + (236.0 - c[0]) * k,
                c[1] + (230.0 - c[1]) * k,
                c[2] + (222.0 - c[2]) * k,
            ]
        };
        let (light, dark) = (pale(0.9, 0.45), pale(0.4, 0.3));
        let mut sums = vec![0.0f32; RING_SAMPLES + 1];
        let mut colours = Vec::with_capacity(RING_SAMPLES);
        for i in 0..RING_SAMPLES {
            let u = (i as f32 + 0.5) / RING_SAMPLES as f32;
            let rho = inner + (outer - inner) * u;
            let b = plan
                .bands
                .iter()
                .find(|b| u <= b.0)
                .copied()
                .unwrap_or((1.0, 0.5, 0.5));
            let mut d = b.1;
            d *= smoothstep(0.0, 0.10, u) * (1.0 - smoothstep(0.985, 1.0, u));
            for &(at, half) in &plan.gaps {
                d *= 1.0 - 0.9 * smoothstep(half, half * 0.5, (rho - at).abs());
            }
            let (at, half) = plan.wide_gap;
            d *= 1.0 - 0.95 * smoothstep(half, half * 0.7, (rho - at).abs());
            let k = (rho - inner) / 0.002;
            let (j, f) = (k.floor() as usize, k.fract());
            let last = plan.ringlets.len() - 1;
            let lets =
                plan.ringlets[j.min(last - 1)] * (1.0 - f) + plan.ringlets[(j + 1).min(last)] * f;
            d *= 0.78 + 0.44 * lets;
            sums[i + 1] = sums[i] + d.clamp(0.0, 1.0);
            let t = b.2;
            colours.push([
                light[0] + (dark[0] - light[0]) * t,
                light[1] + (dark[1] - light[1]) * t,
                light[2] + (dark[2] - light[2]) * t,
            ]);
        }
        Rings {
            axis,
            inner,
            outer,
            sums,
            colours,
        }
    }

    /// Running sum at radius `rho` (in samples, interpolated).
    #[inline]
    fn sum_at(&self, rho: f32) -> f32 {
        let k = ((rho - self.inner) / (self.outer - self.inner) * RING_SAMPLES as f32)
            .clamp(0.0, RING_SAMPLES as f32);
        let i = (k.floor() as usize).min(RING_SAMPLES - 1);
        let f = k - i as f32;
        self.sums[i] + (self.sums[i + 1] - self.sums[i]) * f
    }

    /// The average density over radii `rho` +- `w`/2.
    #[inline]
    fn density(&self, rho: f32, w: f32) -> f32 {
        let w = w.max(1e-5);
        if rho + w < self.inner || rho - w > self.outer {
            return 0.0;
        }
        let per = (self.outer - self.inner) / RING_SAMPLES as f32;
        (self.sum_at(rho + w * 0.5) - self.sum_at(rho - w * 0.5)) * per / w
    }

    #[inline]
    fn colour(&self, rho: f32) -> [f32; 3] {
        let k = ((rho - self.inner) / (self.outer - self.inner) * RING_SAMPLES as f32).max(0.0)
            as usize;
        self.colours[k.min(RING_SAMPLES - 1)]
    }

    /// Where the view ray through disc point (nx, ny) meets the ring plane:
    /// its depth (towards the viewer) and radius.
    #[inline]
    fn hit(&self, nx: f32, ny: f32) -> Option<(f32, f32)> {
        let a = self.axis;
        if a[2].abs() < 0.03 {
            return None;
        }
        let t = -(a[0] * nx + a[1] * ny) / a[2];
        Some((t, (nx * nx + ny * ny + t * t).sqrt()))
    }

    /// How much of the sun the rings take from planet point `n` (view
    /// space): the ray towards the sun crossing the ring plane.
    #[inline]
    fn shadow_on_planet(&self, n: [f32; 3], l: [f32; 3], fp: f32) -> f32 {
        let a = self.axis;
        let towards = a[0] * l[0] + a[1] * l[1] + a[2] * l[2];
        if towards.abs() < 1e-3 {
            return 0.0;
        }
        let s = -(a[0] * n[0] + a[1] * n[1] + a[2] * n[2]) / towards;
        if s <= 0.0 {
            return 0.0;
        }
        let y = [n[0] + s * l[0], n[1] + s * l[1], n[2] + s * l[2]];
        let rho = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt();
        self.density(rho, (fp * 2.0).max(0.004))
    }
}

/// The rings over what is drawn at disc point (nx, ny): in front of the
/// planet, or behind it (hidden by it), lit by the sun unless in the
/// planet's shadow, partly see-through.
#[inline]
fn rings_over(sc: &Scene<'_>, rg: &Rings, nx: f32, ny: f32, r: f32, disc: f32, c: &mut [f32; 3]) {
    let Some((t, rho)) = rg.hit(nx, ny) else {
        return;
    };
    if rho < rg.inner - 0.05 || rho > rg.outer + 0.05 {
        return;
    }
    // Behind the planet's front surface: hidden by it.
    let front = (1.0 - r * r).max(0.0).sqrt();
    let seen = if t > front { 1.0 } else { 1.0 - disc };
    if seen <= 0.0 {
        return;
    }
    // A pixel's reach across the radius, for averaging the profile.
    let px = sc.pixel;
    let w = [(nx + px, ny), (nx, ny + px)]
        .iter()
        .filter_map(|&(x, y)| rg.hit(x, y))
        .map(|(_, r2)| (r2 - rho).abs())
        .fold(1e-5f32, f32::max);
    let d = rg.density(rho, w);
    if d <= 0.0 {
        return;
    }
    let l = sc.light;
    let a = rg.axis;
    let face = (a[0] * l[0] + a[1] * l[1] + a[2] * l[2]).abs();
    let lit = 0.10 + 0.90 * face.powf(0.5);
    // The planet's shadow: the ray from here towards the sun passes the
    // sphere.
    let s = -(nx * l[0] + ny * l[1] + t * l[2]);
    let shadow = if s > 0.0 {
        let p = [nx + s * l[0], ny + s * l[1], t + s * l[2]];
        smoothstep(0.97, 1.03, (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt())
    } else {
        1.0
    };
    let col = rg.colour(rho);
    let alpha = (d * 0.9).min(0.95) * seen;
    for ch in 0..3 {
        let v = col[ch] / 255.0 * lit * (0.04 + 0.96 * shadow);
        c[ch] = c[ch] * (1.0 - alpha) + v * alpha;
    }
}

// --- Time of day ---------------------------------------------------------------------

/// The prototype's light: from the left, a little from above and in front.
const CLASSIC_LIGHT: [f64; 3] = [-0.75, -0.25, 0.20];
/// The light comes this much from above (relative to the turning part).
const TILT: f64 = 0.3;

/// Where the sun stands for `hour`, in radians: -90° at sunrise, 0 in the
/// middle of the day, +90° at sunset; the night takes the rest of the circle
/// at an even pace.
pub fn sun_angle(hour: f64, daylight: Option<(f64, f64)>) -> f64 {
    let (rise, set) = daylight
        .filter(|(rise, set)| rise < set && set - rise < 24.0)
        .unwrap_or(crate::cycle::DEFAULT_DAYLIGHT);
    let hour = hour.rem_euclid(24.0);
    let day = set - rise;
    let degrees = if (rise..=set).contains(&hour) {
        -90.0 + 180.0 * (hour - rise) / day
    } else {
        90.0 + 180.0 * (hour - set).rem_euclid(24.0) / (24.0 - day)
    };
    degrees.to_radians()
}

/// Direction towards the sun in view space (x right, y down, z towards the
/// viewer), unit length.
pub fn light(hour: Option<f64>, daylight: Option<(f64, f64)>) -> [f64; 3] {
    let l = match hour {
        None => CLASSIC_LIGHT,
        Some(hour) => {
            let a = sun_angle(hour, daylight);
            [-a.sin(), -TILT, a.cos()]
        }
    };
    let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    [l[0] / n, l[1] / n, l[2] / n]
}

// --- Noise ---------------------------------------------------------------------------

/// Value noise on a lattice, as the prototype's `noise3`, in f32.
struct Noise {
    p: [u16; 512],
    t: [f32; 256],
}

impl Noise {
    fn new(rng: &mut Random) -> Noise {
        let mut perm: Vec<u16> = (0..256).collect();
        rng.shuffle(&mut perm);
        let mut p = [0u16; 512];
        for (i, v) in p.iter_mut().enumerate() {
            *v = perm[i & 255];
        }
        let mut t = [0f32; 256];
        for v in &mut t {
            *v = rng.random() as f32;
        }
        Noise { p, t }
    }

    #[inline]
    fn n3(&self, x: f32, y: f32, z: f32) -> f32 {
        let (xf, yf, zf) = (x.floor(), y.floor(), z.floor());
        let (fx, fy, fz) = (x - xf, y - yf, z - zf);
        let u = fx * fx * (3.0 - 2.0 * fx);
        let v = fy * fy * (3.0 - 2.0 * fy);
        let w = fz * fz * (3.0 - 2.0 * fz);
        let xi = (xf as i32 & 255) as usize;
        let yi = (yf as i32 & 255) as usize;
        let zi = (zf as i32 & 255) as usize;
        let p = &self.p;
        let t = &self.t;
        let a = p[xi] as usize + yi;
        let b = p[xi + 1] as usize + yi;
        let aa = p[a] as usize + zi;
        let ab = p[a + 1] as usize + zi;
        let ba = p[b] as usize + zi;
        let bb = p[b + 1] as usize + zi;
        let c000 = t[p[aa] as usize];
        let c100 = t[p[ba] as usize];
        let c010 = t[p[ab] as usize];
        let c110 = t[p[bb] as usize];
        let c001 = t[p[aa + 1] as usize];
        let c101 = t[p[ba + 1] as usize];
        let c011 = t[p[ab + 1] as usize];
        let c111 = t[p[bb + 1] as usize];
        let x00 = c000 + (c100 - c000) * u;
        let x10 = c010 + (c110 - c010) * u;
        let x01 = c001 + (c101 - c001) * u;
        let x11 = c011 + (c111 - c011) * u;
        let y0 = x00 + (x10 - x00) * v;
        let y1 = x01 + (x11 - x01) * v;
        y0 + (y1 - y0) * w
    }

    /// Fractal sum of `octaves` octaves (a fraction fades the last one in),
    /// scaled as if all `full` were there: the octaves left out count as
    /// their mean, so fewer octaves blur the field instead of shifting it.
    #[inline]
    fn fbm(&self, [mut x, mut y, mut z]: [f32; 3], octaves: f32, full: u32) -> f32 {
        let (mut s, mut a, mut total) = (0.0f32, 0.5f32, 0.0f32);
        for k in 0..full {
            let w = (octaves - k as f32).clamp(0.0, 1.0);
            if w <= 0.0 {
                // Only means from here on.
                let rest: f32 = (k..full).map(|j| 0.5f32.powi(j as i32 + 1)).sum();
                s += rest * 0.5;
                total += rest;
                break;
            }
            s += a * if w >= 1.0 {
                self.n3(x, y, z)
            } else {
                w * self.n3(x, y, z) + (1.0 - w) * 0.5
            };
            total += a;
            x = x * 2.03 + 11.3;
            y = y * 2.03 + 5.7;
            z = z * 2.03 + 3.1;
            a *= 0.5;
        }
        s / total
    }

    fn fbm1(&self, q: [f32; 3], octaves: f32) -> f32 {
        self.fbm(q, octaves, octaves.ceil() as u32)
    }
}

// --- The scene: every seeded choice ----------------------------------------------------

/// The seeded choices, none of which depend on the size.
struct Layout {
    world: World,
    view: View,
    noise: Noise,
    /// Which face is in view: turn about the axis, then tip it.
    spin: f64,
    tip: f64,
    mirror: bool,
    jx: f64,
    jy: f64,
    right_half: bool,
    gx: f64,
    moon_size: f64,
    moon_spots: Vec<(f64, f64)>,
    craters: Vec<(f64, f64, f64)>,
    salt: u32,
    nebula_z: f64,
}

fn layout(p: &Params) -> Layout {
    let mut rng = Random::new(i128::from(p.seed));
    // Always drawn, so the rest does not depend on what is set.
    let world = World::ALL[rng.choice_index(World::ALL.len())];
    let view = View::ALL[rng.choice_index(View::ALL.len())];
    let noise = Noise::new(&mut rng);
    let spin = rng.uniform(0.0, 2.0 * PI);
    let tip = rng.uniform(-0.75, 0.75);
    let mirror = rng.random() < 0.5;
    let jx = rng.uniform(-1.0, 1.0);
    let jy = rng.uniform(-1.0, 1.0);
    let right_half = rng.random() < 0.5;
    let gx = rng.random();
    let moon_size = rng.uniform(0.75, 1.25);
    let moon_spots = (0..12)
        .map(|_| (rng.uniform(0.04, 0.96), rng.uniform(0.07, 0.55)))
        .collect();
    let craters = (0..16)
        .map(|_| {
            let a = rng.uniform(0.0, 2.0 * PI);
            let d = rng.uniform(0.0, 0.9);
            let r = rng.uniform(3.0, 10.0) / 46.0;
            (d * a.cos(), d * a.sin(), r)
        })
        .collect();
    let salt = rng.getrandbits(32) as u32;
    let nebula_z = rng.uniform(0.0, 200.0);
    Layout {
        world: p.world.unwrap_or(world),
        view: pick_view(p.world.unwrap_or(world), p, view),
        noise,
        spin,
        tip,
        mirror,
        jx,
        jy,
        right_half,
        gx,
        moon_size,
        moon_spots,
        craters,
        salt,
        nebula_z,
    }
}

/// The view: as set, or as the seed drew it; but a ringed giant whose view
/// the seed picks gets the globe (in the horizon view its rings fill the
/// sky and veil the planet). Nothing else is drawn for this.
fn pick_view(world: World, p: &Params, drawn: View) -> View {
    match p.view {
        Some(view) => view,
        None if has_rings(world, p) => View::Globe,
        None => drawn,
    }
}

/// What the seed picked for `p`, without rendering.
pub fn resolve(p: &Params) -> Summary {
    let mut rng = Random::new(i128::from(p.seed));
    let world = p
        .world
        .unwrap_or(World::ALL[rng.choice_index(World::ALL.len())]);
    let view = View::ALL[rng.choice_index(View::ALL.len())];
    Summary {
        world,
        view: pick_view(world, p, view),
        palette: palette_name(world, p),
        rings: has_rings(world, p),
    }
}

/// The planet's disc in the picture, in pixels from the top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// Centre, across.
    pub cx: f64,
    /// Centre, down (below the picture for a horizon view).
    pub cy: f64,
    /// Radius.
    pub r: f64,
}

/// Where the planet is in picture `p`.
pub fn geometry(p: &Params) -> Geometry {
    let l = layout(p);
    let plan = ring_plan(p, &l);
    let ext = plan.as_ref().map_or((1.0, 1.0), |plan| {
        let g = gas(p, l.view, Some(plan.opening));
        ring_extent(plan, axis_of(&g.rot))
    });
    place(&l, p.width, p.height, ext)
}

/// The planet's axis (planet y) in view space.
fn axis_of(rot: &[[f32; 3]; 3]) -> [f32; 3] {
    rot[1]
}

/// How far a ringed planet reaches, left-right and up-down, in planet
/// radii: the ring's outer edge seen as an ellipse.
fn ring_extent(plan: &RingPlan, axis: [f32; 3]) -> (f64, f64) {
    let (ax, ay) = (f64::from(axis[0]), f64::from(axis[1]));
    (
        (plan.outer * (1.0 - ax * ax).max(0.0).sqrt()).max(1.0),
        (plan.outer * (1.0 - ay * ay).max(0.0).sqrt()).max(1.0),
    )
}

/// `ext`: how far the planet and its rings reach, in planet radii (1, 1
/// without rings).
fn place(l: &Layout, width: u32, height: u32, ext: (f64, f64)) -> Geometry {
    let (w, h) = (f64::from(width), f64::from(height));
    match l.view {
        View::Horizon => {
            let r = 0.70 * w;
            let cx = w * (0.37 + 0.03 * l.jx);
            let cx = if l.mirror { w - cx } else { cx };
            let top = h * (0.29 + 0.025 * l.jy);
            Geometry { cx, cy: top + r, r }
        }
        View::Globe => {
            let wide = w / h > 2.4;
            let span = if wide { w / 2.0 } else { w };
            // Smaller when rings need the room.
            let r = (0.44 * w.min(h))
                .min(0.94 * span / 2.0 / ext.0)
                .min(0.94 * h / 2.0 / ext.1);
            let margin = 1.2 * r;
            let (mx, my) = (r * ext.0 * 1.03, r * ext.1 * 1.03);
            let side = if l.right_half { 1.0 } else { -1.0 };
            let edge = margin.max(mx);
            let cx = if wide {
                // Two screens side by side: wholly on one of them.
                let x0 = if l.right_half { w / 2.0 } else { 0.0 };
                let room = (w / 2.0 - 2.0 * edge).max(0.0);
                x0 + (w / 2.0 - room) / 2.0 + l.gx * room
            } else {
                let cx = w / 2.0 + side * w * (0.06 + 0.10 * l.gx);
                cx.clamp(edge.min(w / 2.0), (w - edge).max(w / 2.0))
            };
            let room = (h / 2.0 - margin.max(my)).max(0.0);
            let cy = h / 2.0 + l.jy * room.min(0.08 * h);
            Geometry { cx, cy, r }
        }
    }
}

// --- Rendering -----------------------------------------------------------------------

/// Rows per band: the unit of work and of cancelling.
const BAND: usize = 8;

/// A star, in pixels.
#[derive(Clone, Copy)]
struct Star {
    x: f32,
    y: f32,
    r: f32,
    alpha: f32,
    tint: [f32; 3],
}

/// A bright star's soft glow.
#[derive(Clone, Copy)]
struct Glow {
    x: f32,
    y: f32,
    sigma: f32,
    amp: f32,
    tint: [f32; 3],
}

struct Moon {
    x: f32,
    y: f32,
    r: f32,
    light: [f32; 3],
    craters: Vec<(f32, f32, f32)>,
    /// Dark, middle and lit colours (0-1).
    colours: [[f32; 3]; 3],
}

/// Levels of the fields over the part of the planet in view.
struct Levels {
    sea: f32,
    lo: f32,
    hi: f32,
    /// `None`: no clouds.
    clouds: Option<(f32, f32)>,
    /// The town field: where clusters start and are full.
    t0: f32,
    t1: f32,
    /// Where the outskirts start, for lights along coasts.
    tc: f32,
}

/// Everything a band needs.
struct Scene<'a> {
    w: usize,
    h: usize,
    look: &'static Look,
    surface: Surface,
    /// For a gas giant: its bands and storms.
    gas: Option<Gas>,
    /// For a ringed gas giant: its rings.
    rings: Option<Rings>,
    /// For a sun: spots, corona and prominences.
    sun: Option<Sun>,
    /// For a moon world: its colours and craters.
    moonw: Option<MoonWorld>,
    /// Rim and halo colours (the world's, or the gas giant's palette's).
    atm: [f32; 3],
    halo_cols: [[f32; 3]; 4],
    /// For lava: how much magma lies just inside the limb, by angle round
    /// the disc, for a red glow outside it on the night side.
    limb_heat: Vec<f32>,
    view: View,
    noise: &'a Noise,
    rot: [[f32; 3]; 3],
    geo: Geometry,
    light: [f32; 3],
    levels: Levels,
    city_lights: bool,
    salt: u32,
    /// Size of a pixel on the sphere at the centre of the disc.
    pixel: f32,
    /// Halo: offset and two widths, in planet radii.
    halo: (f32, f32, f32),
    nebula_z: f32,
    nebula_scale: f32,
    stars: Vec<Star>,
    glows: Vec<Glow>,
    moon: Option<Moon>,
    grain: Grain,
}

/// Rotation matrix for the prototype's `rot`: about y by `a`, then about x
/// by `b` (view space to planet space).
fn rotation(a: f64, b: f64) -> [[f32; 3]; 3] {
    let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
    // x' = x ca + z sa; z' = -x sa + z ca; then y'' = y cb + z' sb; z'' = -y sb + z' cb
    [
        [ca as f32, 0.0, sa as f32],
        [(-sa * sb) as f32, cb as f32, (ca * sb) as f32],
        [(-sa * cb) as f32, -sb as f32, (ca * cb) as f32],
    ]
}

#[inline]
fn mul(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp01((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn screen(a: f32, b: f32) -> f32 {
    1.0 - (1.0 - a) * (1.0 - b)
}

const HEIGHT_OCTAVES: u32 = 10;
const CLOUD_OCTAVES: u32 = 10;
const HEIGHT_FREQ: f32 = 3.3;
const CLOUD_FREQ: f32 = 9.0;

impl Noise {
    fn height(&self, [x, y, z]: [f32; 3], octaves: f32) -> f32 {
        let wx = self.fbm1([x * 2.1 + 7.0, y * 2.1, z * 2.1], 3.0) - 0.5;
        let wy = self.fbm1([x * 2.1, y * 2.1 + 9.0, z * 2.1], 3.0) - 0.5;
        let q = [
            x * HEIGHT_FREQ + wx * 1.6,
            y * HEIGHT_FREQ + wy * 1.6,
            z * HEIGHT_FREQ + wx,
        ];
        self.fbm(q, octaves, HEIGHT_OCTAVES)
    }

    /// The slow parts of the clouds: the warp and the large-scale amount.
    fn cloud_base(&self, [x, y, z]: [f32; 3]) -> (f32, f32) {
        let warp = self.fbm1([x * 3.0 + 20.0, y * 3.0, z * 3.0], 3.0) - 0.5;
        let amount = self.fbm1([x * 2.0 + 80.0, y * 5.0, z * 2.0], 3.0);
        (warp, amount)
    }

    /// Clouds, stretched along latitude (planet y is the axis).
    fn cloud(&self, [x, y, z]: [f32; 3], (warp, amount): (f32, f32), octaves: f32) -> f32 {
        let q = [
            x * 4.5 + warp * 2.4 + 40.0,
            y * 13.0 + warp * 3.0,
            z * 4.5 + 40.0,
        ];
        let c = self.fbm(q, octaves, CLOUD_OCTAVES);
        c * (0.55 + 0.9 * amount)
    }

    /// Fine grain on top of a field, as the prototype's pixel noise: three
    /// fixed frequencies on the sphere (about 8, 4 and 2 pixels at its
    /// size), each fading out where it gets smaller than a pixel. It makes
    /// coastlines ragged and clouds wispy. `fp`: a pixel on the sphere.
    #[inline]
    fn detail(&self, [x, y, z]: [f32; 3], fp: f32, shift: f32) -> f32 {
        let mut s = 0.0;
        for (f, a) in [(340.0f32, 0.004f32), (675.0, 0.008), (1350.0, 0.007)] {
            let fade = 1.0 - smoothstep(0.35, 0.7, f * fp);
            if fade > 0.0 {
                s += a * fade * (self.n3(x * f + shift, y * f, z * f - shift) - 0.5);
            }
        }
        s
    }

    /// Where cities cluster.
    fn towns(&self, [x, y, z]: [f32; 3]) -> f32 {
        self.fbm1([x * 9.0 + 60.0, y * 9.0, z * 9.0], 3.0)
    }
}

/// The value at fraction `q` of sorted `v`.
fn quantile(v: &[f32], q: f64) -> f32 {
    if v.is_empty() {
        return 0.5;
    }
    let i = ((v.len() as f64 * q) as usize).min(v.len() - 1);
    v[i]
}

/// Sample the fields over the disc as the picture shows it, on a grid in
/// picture-relative coordinates (so the same at any size).
fn levels(l: &Layout, p: &Params, geo: &Geometry, rot: &[[f32; 3]; 3]) -> Levels {
    let (w, h) = (f64::from(p.width), f64::from(p.height));
    let (mut hs, mut cs, mut ts) = (Vec::new(), Vec::new(), Vec::new());
    let (gw, gh) = (192, 96);
    let look = l.world.look();
    for j in 0..gh {
        for i in 0..gw {
            let x = (f64::from(i) + 0.5) / f64::from(gw) * w;
            let y = (f64::from(j) + 0.5) / f64::from(gh) * h;
            let (nx, ny) = ((x - geo.cx) / geo.r, (y - geo.cy) / geo.r);
            let d = 1.0 - nx * nx - ny * ny;
            if d <= 0.0 {
                continue;
            }
            let q = mul(rot, [nx as f32, ny as f32, d.sqrt() as f32]);
            hs.push(l.noise.height(q, HEIGHT_OCTAVES as f32) + l.noise.detail(q, 0.0, 0.0));
            cs.push(
                l.noise
                    .cloud(q, l.noise.cloud_base(q), CLOUD_OCTAVES as f32)
                    + 1.2 * l.noise.detail(q, 0.0, 77.0),
            );
            ts.push(l.noise.towns(q));
        }
    }
    for v in [&mut hs, &mut cs, &mut ts] {
        v.sort_by(f32::total_cmp);
    }
    let cover = (p.clouds.clamp(0.0, 1.0) * look.cloud_bias).min(0.97);
    let sea = quantile(&hs, look.sea);
    let (lo, hi) = (quantile(&hs, 0.01), quantile(&hs, 0.998));
    Levels {
        sea,
        lo: lo.min(sea - 1e-4),
        hi: hi.max(sea + 1e-4),
        clouds: (cover > 0.001).then(|| {
            let c0 = quantile(&cs, 1.0 - cover);
            let c1 = quantile(&cs, 0.992).max(c0 + 1e-4);
            (c0, c1)
        }),
        t0: quantile(&ts, 0.40),
        t1: quantile(&ts, 0.97).max(quantile(&ts, 0.40) + 1e-4),
        tc: quantile(&ts, 0.25),
    }
}

/// The stars, in their own stream of random numbers so that their count
/// (which follows the shape of the picture) changes nothing else.
fn stars(seed: i64, width: u32, height: u32) -> (Vec<Star>, Vec<Glow>) {
    let (w, h) = (f64::from(width), f64::from(height));
    let s = h / 1080.0;
    let aspect = w / h;
    let s64 = seed as u64;
    let mut rng = Random::from_key(&[s64 as u32, (s64 >> 32) as u32, 0x706c_6e74]);
    let tints = [
        [1.0, 1.0, 1.0],
        [0.8, 0.88, 1.0],
        [1.0, 0.9, 0.78],
        [0.9, 0.8, 1.0],
    ];
    let count = (5200.0 * aspect / (3840.0 / 1080.0)).round() as usize;
    let mut stars = Vec::with_capacity(count + 64);
    for _ in 0..count {
        let x = rng.random() * w;
        let y = rng.random() * h;
        let b = rng.random().powf(3.2);
        let tint = *rng.choice(&tints);
        stars.push(Star {
            x: x as f32,
            y: y as f32,
            r: ((0.5 + 1.5 * b) * s) as f32,
            alpha: (0.25 + 0.75 * b) as f32,
            tint,
        });
    }
    let bright_tints = [[0.75, 0.88, 1.0], [1.0, 0.85, 0.7], [1.0, 0.75, 0.95]];
    let bright = (46.0 * aspect / (3840.0 / 1080.0)).round() as usize;
    let mut glows = Vec::with_capacity(bright);
    for _ in 0..bright {
        let x = rng.random() * w;
        let y = rng.random() * h * 0.8;
        let r = rng.uniform(1.6, 2.8) * s;
        let tint = *rng.choice(&bright_tints);
        stars.push(Star {
            x: x as f32,
            y: y as f32,
            r: r as f32,
            alpha: 1.0,
            tint: [1.0, 1.0, 1.0],
        });
        // A tinted disc 4.5 times the star, blurred.
        let rg = r * 4.5;
        let blur = 20.0 * s;
        let sigma = (blur * blur + rg * rg / 2.0).sqrt();
        glows.push(Glow {
            x: x as f32,
            y: y as f32,
            sigma: sigma as f32,
            amp: (0.9 * rg * rg / (2.0 * sigma * sigma)) as f32,
            tint,
        });
    }
    stars.sort_by(|a, b| a.y.total_cmp(&b.y));
    glows.sort_by(|a, b| a.y.total_cmp(&b.y));
    (stars, glows)
}

/// The moon, away from the planet (and from the middle of a picture over
/// two screens); `None` when there is no room.
/// The small moon in the sky; for a moon world, a small distant planet
/// instead (blue-white, lit by the same sun, no craters).
fn moon(
    l: &Layout,
    geo: &Geometry,
    width: u32,
    height: u32,
    light: [f32; 3],
    planet: bool,
    reach: f64,
) -> Option<Moon> {
    let (w, h) = (f64::from(width), f64::from(height));
    let r = 0.043 * h * l.moon_size;
    // Clear of the planet, its halo and any rings.
    let clear = geo.r * reach.max(1.15) + 2.5 * r;
    let (x, y) = l
        .moon_spots
        .iter()
        .map(|&(u, v)| (u * w, v * h))
        .find(|&(x, y)| {
            (x - geo.cx).hypot(y - geo.cy) > clear
                && x > 2.0 * r
                && x < w - 2.0 * r
                && y > 2.0 * r
                && y < h - 2.0 * r
                && (w / h <= 2.4 || (x - w / 2.0).abs() > 3.0 * r)
        })?;
    if planet {
        return Some(Moon {
            x: x as f32,
            y: y as f32,
            r: r as f32,
            light,
            craters: Vec::new(),
            colours: [[0.01, 0.015, 0.03], [0.22, 0.38, 0.70], [0.78, 0.88, 1.0]],
        });
    }
    // Lit by the same sun, but more from the front, so it is seldom dark.
    let m = [light[0], light[1], light[2] + 0.6];
    let n = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt().max(1e-6);
    Some(Moon {
        x: x as f32,
        y: y as f32,
        r: r as f32,
        light: [m[0] / n, m[1] / n, m[2] / n],
        craters: l
            .craters
            .iter()
            .map(|&(a, b, c)| (a as f32, b as f32, c as f32))
            .collect(),
        colours: [[0.02, 0.02, 0.04], [0.42, 0.40, 0.50], [0.86, 0.84, 0.90]],
    })
}

/// Render a planet. Returns the image and what the seed picked.
///
/// # Errors
///
/// [`RenderError::Cancelled`] if `cancel` was set, [`RenderError::TooSmall`]
/// below 4 x 4 pixels.
pub fn render(p: &Params, cancel: &Cancel<'_>) -> Result<(Image, Summary), RenderError> {
    crate::check_size(p.width, p.height)?;
    let l = layout(p);
    cancel.check()?;
    let look = l.world.look();
    let plan = ring_plan(p, &l);
    let opening = plan.as_ref().map(|r| r.opening);
    let gas = (look.surface == Surface::Gas).then(|| gas(p, l.view, opening));
    let rings = plan
        .as_ref()
        .zip(gas.as_ref())
        .map(|(plan, g)| Rings::new(plan, axis_of(&g.rot), &g.look));
    let ext = plan
        .as_ref()
        .zip(gas.as_ref())
        .map_or((1.0, 1.0), |(plan, g)| ring_extent(plan, axis_of(&g.rot)));
    let geo = place(&l, p.width, p.height, ext);
    let rot = gas
        .as_ref()
        .map_or_else(|| rotation(l.spin, l.tip), |g| g.rot);
    let levels = levels(&l, p, &geo, &rot);
    let sun = (look.surface == Surface::Sun).then(|| sun(p, l.view, &rot));
    let moonw = (look.surface == Surface::Moon).then(|| moon_world(p));
    let limb_heat = if look.surface == Surface::Lava {
        limb_heat(&l.noise, &rot, &levels)
    } else {
        Vec::new()
    };
    let (atm, halo_cols) = gas
        .as_ref()
        .map_or((look.atm, look.halo), |g| (g.look.atm, g.look.halo));
    let palette = palette_name(l.world, p);
    cancel.check()?;
    let mut lt = light(p.hour, p.daylight);
    if p.hour.is_none() && l.view == View::Horizon && l.mirror {
        // The prototype's picture mirrored: the night side stays in view.
        lt[0] = -lt[0];
    }
    let light = [lt[0] as f32, lt[1] as f32, lt[2] as f32];
    let (stars, glows) = stars(p.seed, p.width, p.height);
    let halo = match l.view {
        View::Horizon => (0.0015, 0.0078, 0.027),
        View::Globe => (0.004, 0.020, 0.060),
    };
    let scene = Scene {
        w: p.width as usize,
        h: p.height as usize,
        look,
        surface: look.surface,
        gas,
        rings,
        sun,
        moonw,
        atm,
        halo_cols,
        limb_heat,
        view: l.view,
        noise: &l.noise,
        rot,
        geo,
        light,
        levels,
        city_lights: p.city_lights,
        salt: l.salt,
        pixel: (1.0 / geo.r) as f32,
        halo,
        nebula_z: l.nebula_z as f32,
        nebula_scale: 4.0 / p.height as f32,
        stars,
        glows,
        // A sun outshines any moon.
        moon: if p.moon && look.surface != Surface::Sun {
            moon(
                &l,
                &geo,
                p.width,
                p.height,
                light,
                look.surface == Surface::Moon,
                plan.as_ref().map_or(1.15, |r| r.outer * 1.05),
            )
        } else {
            None
        },
        grain: p.grain,
    };
    let data = draw(&scene, *cancel)?;
    let img = pil::from_bytes("RGB", p.width, p.height, &data);
    Ok((
        img,
        Summary {
            world: l.world,
            view: l.view,
            palette,
            rings: plan.is_some(),
        },
    ))
}

/// Render a smaller copy of the picture `p` describes, `width` pixels wide
/// (never larger than the picture itself): the same scene, only smaller.
///
/// # Errors
///
/// As [`render`].
pub fn render_draft(
    p: &Params,
    width: u32,
    cancel: &Cancel<'_>,
) -> Result<(Image, Summary), RenderError> {
    let width = width.clamp(4, p.width);
    let height = ((f64::from(p.height) * f64::from(width) / f64::from(p.width)).round() as u32)
        .clamp(4, p.height);
    render(
        &Params {
            width,
            height,
            ..p.clone()
        },
        cancel,
    )
}

/// Draw all bands on all cores.
fn draw(sc: &Scene<'_>, cancel: Cancel<'_>) -> Result<Vec<u8>, Cancelled> {
    let row = sc.w * 3;
    let mut out = vec![0u8; row * sc.h];
    let stop = AtomicBool::new(false);
    let bands = Mutex::new(out.chunks_mut(row * BAND).enumerate());
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut bg = vec![0f32; row * BAND];
                let mut glow = vec![0f32; row * BAND];
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let Some((i, chunk)) =
                        bands.lock().unwrap_or_else(PoisonError::into_inner).next()
                    else {
                        return;
                    };
                    if cancel.check().is_err() {
                        stop.store(true, Ordering::Relaxed);
                        return;
                    }
                    band(sc, i * BAND, chunk, &mut bg, &mut glow);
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

/// Stars whose y lies within `y0..y1`, from a list sorted by y.
fn in_rows<T>(list: &[T], y: impl Fn(&T) -> f32, y0: f32, y1: f32) -> &[T] {
    let a = list.partition_point(|s| y(s) < y0);
    let b = list.partition_point(|s| y(s) < y1);
    &list[a..b]
}

/// Draw the rows from `y0` into `out` (RGB bytes).
fn band(sc: &Scene<'_>, y0: usize, out: &mut [u8], bg: &mut [f32], glow: &mut [f32]) {
    let w = sc.w;
    let rows = out.len() / (w * 3);
    let y1 = y0 + rows;
    // --- The sky: base, stars, star glows ---------------------------------------------
    let base = [0.008f32, 0.008, 0.022];
    for px in bg[..rows * w * 3].as_chunks_mut::<3>().0 {
        *px = base;
    }
    glow[..rows * w * 3].fill(0.0);
    let reach = 4.0 * sc.h as f32 / 1080.0 + 2.0;
    for s in in_rows(&sc.stars, |s| s.y, y0 as f32 - reach, y1 as f32 + reach) {
        splat_star(s, y0, rows, w, bg);
    }
    let reach = sc.glows.iter().map(|g| g.sigma * 3.0).fold(0.0, f32::max);
    for g in in_rows(&sc.glows, |g| g.y, y0 as f32 - reach, y1 as f32 + reach) {
        splat_glow(g, y0, rows, w, glow);
    }

    let look = sc.look;
    let geo = sc.geo;
    let (cx, cy, rad) = (geo.cx as f32, geo.cy as f32, geo.r as f32);
    let mut grain = Grainer::new(sc.grain, y0);
    for j in 0..rows {
        let y = (y0 + j) as f32 + 0.5;
        for i in 0..w {
            let x = i as f32 + 0.5;
            let k = (j * w + i) * 3;
            // Background: stars, nebula, glows and halo, moon.
            let mut c = [bg[k], bg[k + 1], bg[k + 2]];
            let nb = nebula(sc, x, y);
            let nx = (x - cx) / rad;
            let ny = (y - cy) / rad;
            let r = (nx * nx + ny * ny).sqrt();
            let halo = match &sc.sun {
                Some(sun) => corona(sc, sun, nx, ny, r),
                None => halo(sc, nx, ny, r),
            };
            // A sun's glare hides the faint stars near it.
            let glare = if sc.sun.is_some() {
                1.0 - 0.85 * (-(r - 1.0).max(0.0) / 0.5).exp()
            } else {
                1.0
            };
            for ch in 0..3 {
                c[ch] = screen(c[ch] * glare, look.nebula[ch] * nb * glare);
                c[ch] = screen(c[ch], (glow[k + ch] * glare + halo[ch]).min(1.0));
            }
            if let Some(m) = &sc.moon {
                draw_moon(m, x, y, &mut c);
            }
            // The planet.
            let disc = clamp01((1.0 - r) * rad + 0.5);
            if disc > 0.0 {
                let p = surface(sc, nx, ny, r);
                for ch in 0..3 {
                    let v = p[ch] * disc + c[ch] * (1.0 - disc);
                    c[ch] = screen(v, halo[ch] * 0.55 * disc);
                }
            }
            if let Some(rg) = &sc.rings {
                rings_over(sc, rg, nx, ny, r, disc, &mut c);
            }
            for ch in 0..3 {
                let v = (c[ch] * 255.0).round().clamp(0.0, 255.0) as u8;
                out[(j * w + i) * 3 + ch] = grain.apply(v);
            }
        }
    }
}

/// Faint nebula: smooth noise over the sky.
#[inline]
fn nebula(sc: &Scene<'_>, x: f32, y: f32) -> f32 {
    let (u, v) = (x * sc.nebula_scale, y * sc.nebula_scale);
    let a = sc.noise.n3(u, v, sc.nebula_z) - 0.5;
    let b = sc.noise.n3(u * 3.0 + 31.0, v * 3.0, sc.nebula_z + 50.0) - 0.5;
    clamp01((a + b * 0.5 + 0.12) * 190.0 / 255.0)
}

/// The atmosphere's glow around the limb (and a little over it).
#[inline]
fn halo(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    let (off, s1, s2) = sc.halo;
    let d = r - 1.0 - off;
    if d.abs() > 5.0 * s2 || r < 1e-6 {
        return [0.0; 3];
    }
    let amount = (0.49 * (-d * d / (2.0 * s1 * s1)).exp()
        + 0.10 * (-d * d / (2.0 * s2 * s2)).exp())
        * sc.look.halo_strength;
    // How much sun the limb below gets.
    let l = sc.light;
    let q = (nx * l[0] + ny * l[1]) / r;
    let [day, warm, dusk, night] = sc.halo_cols;
    let mut c = [0.0; 3];
    for ch in 0..3 {
        c[ch] = if q > 0.08 {
            warm[ch] + (day[ch] - warm[ch]) * smoothstep(0.08, 0.30, q)
        } else if q > -0.12 {
            dusk[ch] + (warm[ch] - dusk[ch]) * smoothstep(-0.12, 0.08, q)
        } else {
            night[ch] + (dusk[ch] - night[ch]) * smoothstep(-0.40, -0.12, q)
        } * amount;
    }
    if !sc.limb_heat.is_empty() {
        // Magma near the edge glows red through the smoke on the night side.
        let n = sc.limb_heat.len();
        let a = (ny.atan2(nx) / (2.0 * std::f32::consts::PI)).rem_euclid(1.0) * n as f32;
        let (i, t) = (a.floor() as usize % n, a.fract());
        let heat = sc.limb_heat[i] * (1.0 - t) + sc.limb_heat[(i + 1) % n] * t;
        let dark = 1.0 - smoothstep(-0.25, 0.05, q);
        let glow = heat * dark * amount / sc.look.halo_strength * 0.9;
        for (ch, red) in [0.75f32, 0.16, 0.03].into_iter().enumerate() {
            c[ch] += red * glow;
        }
    }
    c
}

/// How much magma lies just inside the limb, all round the disc (360
/// angles, smoothed).
fn limb_heat(noise: &Noise, rot: &[[f32; 3]; 3], lv: &Levels) -> Vec<f32> {
    let n: i32 = 360;
    let raw: Vec<f32> = (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * 2.0 * std::f32::consts::PI;
            let (r, z) = (0.995f32, (1.0f32 - 0.995 * 0.995).sqrt());
            let q = mul(rot, [a.cos() * r, a.sin() * r, z]);
            let hp = height_pos(lv, noise.height(q, 4.0));
            smoothstep(132.0, 112.0, hp)
        })
        .collect();
    (0..n)
        .map(|i| {
            (-3..=3)
                .map(|d| raw[(i + d).rem_euclid(n) as usize])
                .sum::<f32>()
                / 7.0
        })
        .collect()
}

/// A height as a position 0-255, with the sea level at 128.
#[inline]
fn height_pos(lv: &Levels, h: f32) -> f32 {
    let ks = 110.0 / (lv.sea - lv.lo);
    let kl = 127.0 / (lv.hi - lv.sea);
    (128.0 + (h - lv.sea) * if h > lv.sea { kl } else { ks }).clamp(0.0, 255.0)
}

/// How much sunlight, how much night (for the city lights) and how much
/// of the warm terminator band a point gets, from the cosine of the sun's
/// angle there. Smooth at both ends, so the terminator is a gradient on a
/// whole globe too, not an edge (the prototype's curve had an infinite
/// slope where the light ran out); the lights fade in across it.
#[inline]
fn shade(ndl: f32) -> (f32, f32, f32) {
    let lit = smoothstep(-0.12, 0.40, ndl);
    let night = smoothstep(0.03, -0.10, ndl);
    let band = (-((ndl - 0.03) / 0.075).powi(2)).exp();
    (lit, night, band)
}

/// The colour of the planet at disc point (nx, ny), 0-1.
#[inline]
fn surface(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    match sc.surface {
        Surface::Rocky => rocky(sc, nx, ny, r),
        Surface::Lava => lava(sc, nx, ny, r),
        Surface::Gas => gas_surface(sc, nx, ny, r),
        Surface::Sun => sun_surface(sc, nx, ny, r),
        Surface::Moon => moon_surface(sc, nx, ny, r),
    }
}

/// The light at disc point (nx, ny): the normal in view space, its depth,
/// the cosine of the sun's angle there, and a pixel's size on the sphere.
#[inline]
fn at_point(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> ([f32; 3], f32, f32, f32) {
    let l = sc.light;
    let nz = (1.0 - r * r).max(0.0).sqrt();
    let n = if r > 1.0 {
        [nx / r, ny / r, 0.0]
    } else {
        [nx, ny, nz]
    };
    let ndl = n[0] * l[0] + n[1] * l[1] + n[2] * l[2];
    (n, nz, ndl, sc.pixel / nz.max(0.03).sqrt())
}

/// The noise octaves worth drawing for a field of base frequency `freq`
/// where a pixel is `fp` on the sphere.
#[inline]
fn octaves_for(freq: f32, full: u32, fp: f32) -> f32 {
    (1.0 + (0.5 / (freq * fp)).log2() / 2.03f32.log2()).clamp(2.0, full as f32)
}

/// Land and sea, clouds and their shadows, city lights.
#[inline]
fn rocky(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    let look = sc.look;
    let lv = &sc.levels;
    let l = sc.light;
    let nz = (1.0 - r * r).max(0.0).sqrt();
    let n = if r > 1.0 {
        [nx / r, ny / r, 0.0]
    } else {
        [nx, ny, nz]
    };
    let ndl = n[0] * l[0] + n[1] * l[1] + n[2] * l[2];
    let (lit, night, band) = shade(ndl);
    let rim = (1.0 - nz).powi(5);

    // How much one pixel covers on the sphere here: detail below that is
    // left out.
    let fp = sc.pixel / nz.max(0.03).sqrt();
    let octaves = |freq: f32, full: u32| {
        (1.0 + (0.5 / (freq * fp)).log2() / 2.03f32.log2()).clamp(2.0, full as f32)
    };
    let q = mul(&sc.rot, n);
    let h = sc.noise.height(q, octaves(HEIGHT_FREQ, HEIGHT_OCTAVES)) + sc.noise.detail(q, fp, 0.0);
    let ks = 110.0 / (lv.sea - lv.lo);
    let kl = 127.0 / (lv.hi - lv.sea);
    let pos = |h: f32| (128.0 + (h - lv.sea) * if h > lv.sea { kl } else { ks }).clamp(0.0, 255.0);
    let hp = pos(h);
    let base = colour_at(look.stops, hp);
    let land = hp > 128.0;

    // Clouds and their shadows.
    let (mut ca, mut sa) = (0.0, 0.0);
    if let Some((c0, c1)) = lv.clouds {
        let alpha = |c: f32| clamp01((c - c0) / (c1 - c0)).powf(1.3) * 0.92;
        let cb = sc.noise.cloud_base(q);
        ca = alpha(
            sc.noise.cloud(q, cb, octaves(CLOUD_FREQ, CLOUD_OCTAVES))
                + 1.2 * sc.noise.detail(q, fp, 77.0),
        );
        if lit > 0.0 {
            // The shadow falls away from the sun: look up the cloud a bit
            // towards it, blurred (fewer octaves).
            let t = [l[0] - ndl * n[0], l[1] - ndl * n[1], l[2] - ndl * n[2]];
            let t = mul(&sc.rot, t);
            let d = 0.006;
            let qs = [q[0] + t[0] * d, q[1] + t[1] * d, q[2] + t[2] * d];
            sa = alpha(sc.noise.cloud(qs, cb, 4.0_f32.min(octaves(CLOUD_FREQ, 4))));
        }
    }

    // City lights on the night side of land: points, densest in the cores
    // of the town clusters and along coasts, none on the peaks.
    let (mut city, mut glow) = (0.0, 0.0);
    if sc.city_lights && night > 0.0 && land {
        let t = sc.noise.towns(q);
        // Dense cores, thinning out fast towards the outskirts.
        let core = smoothstep(lv.t0, lv.t1, t).powf(1.8);
        let coast = 1.0 - smoothstep(128.5, 142.0, hp);
        let near = smoothstep(lv.tc, lv.t1, t);
        let peaks = 1.0 - smoothstep(205.0, 235.0, hp);
        let dens = clamp01(core + 0.45 * coast * near) * peaks;
        if dens > 0.0 {
            let lattice = match sc.view {
                View::Horizon => 690.0,
                View::Globe => 240.0,
            };
            city = lights(q, lattice, fp, sc.salt, dens) * night * (1.0 - ca * 0.8);
            // A faint warm haze under the dense cores only.
            glow = 0.08 * smoothstep(0.6, 1.0, dens).powi(2) * night * (1.0 - ca * 0.6);
        }
    }

    let limb = 0.55 + 0.45 * nz.sqrt();
    let mut out = [0.0; 3];
    for ch in 0..3 {
        let v = (base[ch] * (1.0 - sa * 0.45) * (1.0 - ca) + look.cloud[ch] * ca)
            * lit
            * limb
            * (1.0 + band * (look.warm[ch] / 140.0 - 1.0) * 0.55)
            + look.atm[ch] * rim * (0.10 + 1.5 * lit) * look.atm_strength
            + (look.atm[ch] * 0.06 + base[ch] * 0.05) * (1.0 - lit)
            + look.city[ch] * (city + glow);
        out[ch] = v.min(255.0) / 255.0;
    }
    out
}

/// The colour of molten rock at temperature `t` (0-1): dull red to orange
/// to yellow-white.
#[inline]
fn heat(t: f32) -> [f32; 3] {
    const RAMP: &[(f32, [f32; 3])] = &[
        (0.0, [60.0, 8.0, 2.0]),
        (0.35, [170.0, 30.0, 5.0]),
        (0.6, [255.0, 95.0, 15.0]),
        (0.85, [255.0, 175.0, 50.0]),
        (1.0, [255.0, 232.0, 150.0]),
    ];
    colour_at(RAMP, t.clamp(0.0, 1.0))
}

/// Cracks: thin lines where a noise field passes its middle, `width` wide
/// on the sphere (the distance to the middle is the field's offset over its
/// slope, so a line keeps its width where the field flattens). Below a
/// pixel a line widens and dims instead of breaking up, keeping its light.
/// A soft halo six times as wide makes it glow.
#[inline]
fn cracks(noise: &Noise, q: [f32; 3], freq: f32, width: f32, fp: f32, shift: f32) -> f32 {
    let p = [q[0] * freq + shift, q[1] * freq, q[2] * freq - shift];
    let n = noise.fbm1(p, 2.0);
    let e = 0.02;
    let dx = noise.fbm1([p[0] + e, p[1], p[2]], 2.0) - n;
    let dy = noise.fbm1([p[0], p[1] + e, p[2]], 2.0) - n;
    let dz = noise.fbm1([p[0], p[1], p[2] + e], 2.0) - n;
    let slope = ((dx * dx + dy * dy + dz * dz).sqrt() / e).max(0.08) * freq;
    let dist = (n - 0.5).abs() / slope;
    let core = {
        let w = width.max(fp * 0.7);
        (-(dist / w).powi(2)).exp() * (width / w)
    };
    let halo = {
        let w = (width * 6.0).max(fp * 0.7);
        (-(dist / w).powi(2)).exp() * (width * 6.0 / w)
    };
    core + 0.22 * halo
}

/// Lava: dark basalt lit by the sun, with magma in the lowlands and glowing
/// cracks in the thin crust, all shining by themselves; ash dims them.
#[inline]
fn lava(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    let look = sc.look;
    let lv = &sc.levels;
    let (n, nz, ndl, fp) = at_point(sc, nx, ny, r);
    let (lit, _, band) = shade(ndl);
    let rim = (1.0 - nz).powi(5);
    let q = mul(&sc.rot, n);
    let h = sc
        .noise
        .height(q, octaves_for(HEIGHT_FREQ, HEIGHT_OCTAVES, fp))
        + sc.noise.detail(q, fp, 0.0);
    let hp = height_pos(lv, h);

    // Ash: sparse dark streaks.
    let mut ca = 0.0;
    if let Some((c0, c1)) = lv.clouds {
        let cb = sc.noise.cloud_base(q);
        let c = sc
            .noise
            .cloud(q, cb, octaves_for(CLOUD_FREQ, CLOUD_OCTAVES, fp))
            + 1.2 * sc.noise.detail(q, fp, 77.0);
        ca = clamp01((c - c0) / (c1 - c0)).powf(1.3) * 0.8;
    }

    let mut glow = [0.0f32; 3];
    let crust;
    if hp < 128.0 {
        // Magma: hottest in the middle, cooling to red with a dark skin
        // towards the shore.
        let depth = clamp01((128.0 - hp) / 100.0);
        let k = sc
            .noise
            .fbm1([q[0] * 26.0 + 70.0, q[1] * 26.0, q[2] * 26.0], 3.0);
        // A cooled skin in plates, thick near the shore, broken further out.
        let skin = smoothstep(0.40, 0.75, (1.0 - depth) * 0.95 + (k - 0.5) * 1.1);
        let t = 0.22 + 0.72 * depth.sqrt() + (k - 0.5) * 0.3;
        let c = heat(t);
        for ch in 0..3 {
            glow[ch] = c[ch] * (1.0 - skin * 0.9) * 0.9;
        }
        crust = [32.0, 18.0, 14.0];
    } else {
        crust = colour_at(look.stops, hp);
        // Cracks: glowing where the crust is thin, near the magma shores,
        // fading on high ground.
        let thin = 1.0 - smoothstep(128.0, 178.0, hp);
        let high = 1.0 - smoothstep(170.0, 215.0, hp);
        if high > 0.0 {
            let v = cracks(sc.noise, q, 4.0, 0.0011, fp, 0.0)
                + 0.7 * cracks(sc.noise, q, 9.0, 0.0008, fp, 31.0)
                + 0.45 * cracks(sc.noise, q, 20.0, 0.0006, fp, 57.0);
            let veins = v * (0.2 + 0.8 * thin) * high;
            if veins > 0.0 {
                // Hot spots along a crack.
                let f = sc
                    .noise
                    .fbm1([q[0] * 24.0 + 11.0, q[1] * 24.0, q[2] * 24.0], 2.0);
                let spot = 0.12 + 1.9 * smoothstep(0.38, 0.72, f);
                let i = veins * spot;
                let c = heat(0.35 + 0.45 * i.min(1.0));
                for ch in 0..3 {
                    glow[ch] = c[ch] * i.min(2.0) * 1.2;
                }
            }
        }
    }
    // A soft halo round the magma seas: the same field without its detail.
    let soft = height_pos(lv, sc.noise.height(q, 2.5));
    let bloom = smoothstep(136.0, 104.0, soft) * 0.5;
    let hb = heat(0.55);
    let dim = 1.0 - ca * 0.85;

    let limb = 0.55 + 0.45 * nz.sqrt();
    let mut out = [0.0; 3];
    for ch in 0..3 {
        let v = (crust[ch] * (1.0 - ca) + look.cloud[ch] * ca)
            * lit
            * limb
            * (1.0 + band * (look.warm[ch] / 140.0 - 1.0) * 0.55)
            + sc.atm[ch] * rim * (0.10 + 1.5 * lit) * look.atm_strength
            + sc.atm[ch] * 0.03 * (1.0 - lit)
            + (glow[ch] + hb[ch] * bloom) * dim;
        out[ch] = v.min(255.0) / 255.0;
    }
    out
}

/// A gas giant: bands along the latitude with curling edges, streaks along
/// them, oval storms that swirl and push the bands aside, a high haze, a
/// thick atmosphere.
#[inline]
fn gas_surface(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    use std::f32::consts::{FRAC_PI_2, PI};
    let g = sc.gas.as_ref().expect("a gas giant");
    let gl = &g.look;
    let lv = &sc.levels;
    let (n, nz, ndl, fp) = at_point(sc, nx, ny, r);
    let (mut lit, _, band) = shade(ndl);
    if let Some(rg) = &sc.rings {
        lit *= 1.0 - 0.8 * rg.shadow_on_planet(n, sc.light, fp);
    }
    let q = mul(&sc.rot, n);
    let mut lat = q[1].clamp(-1.0, 1.0).asin();
    let mut lon = q[0].atan2(q[2]);

    // Storms: the bands swirl into them and flow round them.
    let mut storm = None;
    for s in &g.storms {
        let dlon = (lon - s.lon + PI).rem_euclid(2.0 * PI) - PI;
        let ex = dlon * s.lat.cos() / s.a;
        let ey = (lat - s.lat) / s.b;
        let e2 = ex * ex + ey * ey;
        if e2 > 9.0 {
            continue;
        }
        let e = e2.sqrt();
        let turn = s.swirl * (-e2 * 0.9).exp();
        let (c, sn) = (turn.cos(), turn.sin());
        let (rx, ry) = (ex * c - ey * sn, ex * sn + ey * c);
        // Bands bulge away from the oval's flanks.
        let push = 0.55
            * (-(e - 1.2).powi(2) * 1.6).exp()
            * ey.signum()
            * (1.0 - smoothstep(0.0, 1.5, ex.abs()));
        lat = s.lat + (ry + push) * s.b;
        lon = s.lon + rx * s.a / s.lat.cos().max(0.2);
        if storm.is_none() && e < 1.15 {
            storm = Some((s, e, rx, ry));
        }
    }
    let p = [lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos()];

    // Turbulence, strongest at the band edges: warp the point the bands are
    // read at, twice, so the edges curl into eddies.
    let u = lat / FRAC_PI_2;
    let i = g.edges.partition_point(|&e| e < u).min(g.edges.len() - 1);
    let above = g.edges[i] - u;
    let below = if i > 0 { u - g.edges[i - 1] } else { u + 1.0 };
    let d = above.min(below);
    let strength = 0.004 + 0.050 * (-(d / 0.025).powi(2)).exp();
    let o = octaves_for(7.0, 4, fp);
    let w1 = sc.noise.fbm1([p[0] * 7.0 + 3.0, p[1] * 7.0, p[2] * 7.0], o) - 0.5;
    let w2 = sc
        .noise
        .fbm1([p[0] * 7.0, p[1] * 7.0 + 5.0, p[2] * 7.0 - 9.0], o)
        - 0.5;
    let pw = [
        p[0] + strength * 5.0 * w2,
        p[1] + strength * 1.5 * w1,
        p[2] - strength * 5.0 * w2,
    ];
    let o2 = octaves_for(16.0, 3, fp);
    let w3 = sc
        .noise
        .fbm1([pw[0] * 16.0 + 7.0, pw[1] * 16.0, pw[2] * 16.0], o2)
        - 0.5;
    let u2 = (pw[1] + strength * 1.6 * w3).clamp(-1.0, 1.0).asin() / FRAC_PI_2;

    // The band's colour, softly into the next one.
    let j = g.edges.partition_point(|&e| e < u2).min(g.edges.len() - 1);
    let mut col = g.colours[j];
    let soft = 0.006;
    if j + 1 < g.colours.len() {
        let t = smoothstep(g.edges[j] - soft, g.edges[j] + soft, u2);
        let next = g.colours[j + 1];
        for ch in 0..3 {
            col[ch] += (next[ch] - col[ch]) * t;
        }
    }
    if j > 0 {
        let t = 1.0 - smoothstep(g.edges[j - 1] - soft, g.edges[j - 1] + soft, u2);
        let prev = g.colours[j - 1];
        for ch in 0..3 {
            col[ch] += (prev[ch] - col[ch]) * t * 0.5;
        }
    }
    // Streaks stretched far along the bands.
    let so = octaves_for(70.0, 5, fp);
    let streak = sc.noise.fbm1(
        [pw[0] * 3.0 + 13.0, pw[1] * 70.0 + w3 * 2.0, pw[2] * 3.0],
        so,
    );
    // Slow changes of shade along a band, and the streaks.
    let slow = sc
        .noise
        .fbm1([pw[0] * 4.0 + 21.0, pw[1] * 9.0, pw[2] * 4.0], 2.0);
    let fine = (0.90 + 0.20 * streak) * (0.90 + 0.20 * slow);
    for v in &mut col {
        *v *= fine;
    }
    // Paler, plainer towards the poles.
    let polar = smoothstep(0.62, 0.95, u2.abs());
    for ch in 0..3 {
        col[ch] += (gl.polar[ch] - col[ch]) * polar * 0.7;
    }
    // The storm itself, with a paler collar and a swirl inside.
    if let Some((s, e, rx, ry)) = storm {
        let inside = smoothstep(1.0, 0.72, e);
        let collar = (-((e - 0.98) / 0.10).powi(2)).exp() * 0.35;
        let swirl = sc.noise.fbm1([rx * 3.0 + 40.0, ry * 3.0, 17.0], 3.0);
        for ch in 0..3 {
            let inner = s.colour[ch] * (0.8 + 0.4 * swirl) * (0.9 + 0.1 * e);
            col[ch] += (inner - col[ch]) * inside;
            col[ch] += (gl.oval[ch] - col[ch]) * collar * (1.0 - inside);
        }
    }
    // High pale haze, as much as the clouds setting asks for.
    if let Some((c0, c1)) = lv.clouds {
        let cb = sc.noise.cloud_base(q);
        let c = sc
            .noise
            .cloud(q, cb, octaves_for(CLOUD_FREQ, CLOUD_OCTAVES, fp));
        let ha = clamp01((c - c0) / (c1 - c0)).powf(1.5) * 0.45;
        for ch in 0..3 {
            col[ch] += (gl.haze[ch] - col[ch]) * ha;
        }
    }

    // A thick atmosphere: strong limb darkening and a broad coloured rim.
    let limb = 0.28 + 0.72 * nz.powf(0.55);
    let rim = (1.0 - nz).powf(2.5);
    let mut out = [0.0; 3];
    for ch in 0..3 {
        let v = col[ch] * lit * limb * (1.0 + band * (sc.look.warm[ch] / 140.0 - 1.0) * 0.35)
            + sc.atm[ch] * rim * (0.06 + 0.75 * lit)
            + sc.atm[ch] * 0.02 * (1.0 - lit);
        out[ch] = v.min(255.0) / 255.0;
    }
    out
}

/// A sun's corona and prominences outside the limb, 0-1. All in planet
/// radii and angles round the disc.
#[inline]
fn corona(sc: &Scene<'_>, sun: &Sun, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    if r < 1.0 {
        return [0.0; 3];
    }
    let d = r - 1.0;
    let reach = sun.reach;
    let theta = ny.atan2(nx);
    let wrap = |a: f32| (a + PI as f32).rem_euclid(2.0 * PI as f32) - PI as f32;
    let base = 0.50 * (-d / (0.03 * reach)).exp()
        + 0.22 * (-d / (0.16 * reach)).exp()
        + 0.07 * (-d / (0.6 * reach)).exp();
    // Fine rays: noise round the circle, stretched outwards.
    let (c, s) = (theta.cos(), theta.sin());
    let rays = sc
        .noise
        .fbm1([c * 9.0 + 3.0, s * 9.0, d * 1.5 / reach + 3.0], 3.0);
    let mut v = base * (0.65 + 0.7 * rays);
    for st in &sun.streamers {
        let a = wrap(theta - st.angle);
        let w = st.width * (1.0 + d * 2.0 / reach);
        v += st.amp * (-(a / w).powi(2)).exp() * (-d / (st.length * reach)).exp();
    }
    // Prominences: arches and tongues, brightest at their feet.
    let mut pv = 0.0;
    for p in &sun.prominences {
        let a = wrap(theta - p.angle);
        let u = a / (p.span * 0.5);
        if u.abs() > 1.4 || d > p.height * 1.3 {
            continue;
        }
        let wisp = 0.45 + 0.9 * sc.noise.n3(a * 90.0 + 7.0, d * 90.0, p.angle * 13.0);
        let low = (1.0 - d / p.height).max(0.0);
        pv += if p.arch {
            // Distance to the loop: up to it, or across to its legs.
            let up = if u.abs() < 1.0 {
                (d - p.height * (1.0 - u * u).sqrt()).abs()
            } else {
                f32::MAX
            };
            let leg = (1.0 - (d / p.height).min(1.0).powi(2)).sqrt();
            let across = (u.abs() - leg).abs() * p.span * 0.5;
            let dist = up.min(across);
            p.amp * (-(dist / p.thick).powi(2)).exp() * (0.55 + 0.45 * low) * wisp
        } else {
            let w = low.powf(0.6);
            p.amp * low.powf(1.2) * smoothstep(w, w * 0.5, u.abs()) * wisp
        };
    }
    let mut out = [0.0; 3];
    for ch in 0..3 {
        out[ch] = (sun.look.corona[ch] / 255.0 * v.min(1.2) * 0.75
            + sun.look.prominence[ch] / 255.0 * pv.min(1.5) * 0.8)
            .min(0.97);
    }
    out
}

/// Granulation: bright cells with darker lanes between them (the first
/// and second nearest of a feature point per lattice cell). Where a pixel
/// is larger than half a cell, their average takes over.
#[inline]
fn granulation(q: [f32; 3], freq: f32, fp: f32, salt: u32) -> f32 {
    /// The pattern's average (measured), which stands in where a pixel
    /// holds several cells.
    const MEAN: f32 = 0.816;
    let pix = fp * freq;
    let blend = smoothstep(0.35, 0.9, pix);
    if blend >= 1.0 {
        return MEAN;
    }
    let p = [q[0] * freq, q[1] * freq, q[2] * freq];
    let cell = [p[0].floor(), p[1].floor(), p[2].floor()];
    let (mut f1, mut f2, mut bright) = (9.0f32, 9.0f32, 1.0f32);
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let c = [
                    cell[0] + dx as f32,
                    cell[1] + dy as f32,
                    cell[2] + dz as f32,
                ];
                let mut h = salt ^ 0x5a17_c311;
                for k in c {
                    h = hash(h ^ (k as i32 as u32));
                }
                let h1 = hash(h);
                let h2 = hash(h1);
                let h3 = hash(h2);
                let d2 = (p[0] - c[0] - unit(h1)).powi(2)
                    + (p[1] - c[1] - unit(h2)).powi(2)
                    + (p[2] - c[2] - unit(h3)).powi(2);
                if d2 < f1 {
                    f2 = f1;
                    f1 = d2;
                    bright = 0.90 + 0.18 * unit(hash(h3));
                } else if d2 < f2 {
                    f2 = d2;
                }
            }
        }
    }
    let edge = f2.sqrt() - f1.sqrt();
    // Rounded cells: brightest in the middle, darkening into the lanes.
    let lanes = smoothstep(0.0, 0.5, edge);
    let g = (0.74 + 0.30 * lanes * lanes.sqrt()) * bright;
    g * (1.0 - blend) + MEAN * blend
}

/// A sun's disc: granulation and its slow changes, limb darkening with
/// the colour going redder towards the edge, spots with umbra and fibrous
/// penumbra, faculae near the limb. The hour does not matter.
#[inline]
fn sun_surface(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    let sun = sc.sun.as_ref().expect("a sun");
    let (n, nz, _, fp) = at_point(sc, nx, ny, r);
    let mu = nz;
    let q = mul(&sc.rot, n);
    let gran = granulation(q, sun.granules, fp, sc.salt);
    let slow = sc
        .noise
        .fbm1([q[0] * 5.0 + 9.0, q[1] * 5.0, q[2] * 5.0], 3.0);
    let mut b = gran * (0.90 + 0.20 * slow);

    let (mut umbra, mut pen, mut fil) = (0.0f32, 0.0f32, 0.5f32);
    for sp in &sun.spots {
        let v = [
            q[0] - sp.centre[0],
            q[1] - sp.centre[1],
            q[2] - sp.centre[2],
        ];
        let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let su = d / sp.r;
        if su > 2.6 {
            continue;
        }
        umbra = umbra.max(1.0 - smoothstep(0.8, 1.05, su));
        let pn = 1.0 - smoothstep(2.0, 2.5, su);
        if pn > pen {
            pen = pn;
            // Fibres: noise of the direction from the centre, so it runs
            // outwards.
            let k = 1.0 / d.max(1e-6);
            fil = sc
                .noise
                .n3(v[0] * k * 14.0 + 5.0, v[1] * k * 14.0, v[2] * k * 14.0);
        }
    }
    let mut fac = 0.0;
    for &(c, reach) in &sun.groups {
        let d2 = (q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2) + (q[2] - c[2]).powi(2);
        fac += (-d2 / (reach * reach)).exp();
    }
    b *= 1.0 + 0.4 * fac.min(1.0) * (1.0 - mu).powf(1.5) * (0.6 + 0.8 * slow);
    b *= 1.0 + pen * (0.45 + 0.3 * fil - 1.0);

    let darken = 0.62 + 0.38 * mu.powf(0.5);
    let col = colour_at(&sun.look.ramp, mu.powf(0.55));
    let mut out = [0.0; 3];
    for ch in 0..3 {
        let v = col[ch] * darken * b * 1.12;
        let v = v + (sun.look.umbra[ch] - v) * umbra;
        out[ch] = v.min(255.0) / 255.0;
    }
    out
}

/// One scale of craters: lattice cells per planet radius, the share of cells
/// with a crater, radius range (cells), whether big ones get a flat floor
/// and central peak, and depth (relative to the radius).
struct CraterScale {
    freq: f32,
    share: f32,
    r: (f32, f32),
    big: bool,
    depth: f32,
}

const CRATERS: [CraterScale; 5] = [
    CraterScale {
        freq: 5.0,
        share: 0.55,
        r: (0.30, 0.55),
        big: true,
        depth: 0.14,
    },
    CraterScale {
        freq: 14.0,
        share: 0.6,
        r: (0.18, 0.52),
        big: true,
        depth: 0.2,
    },
    CraterScale {
        freq: 36.0,
        share: 0.55,
        r: (0.15, 0.48),
        big: false,
        depth: 0.3,
    },
    CraterScale {
        freq: 90.0,
        share: 0.42,
        r: (0.15, 0.45),
        big: false,
        depth: 0.34,
    },
    CraterScale {
        freq: 220.0,
        share: 0.38,
        r: (0.15, 0.42),
        big: false,
        depth: 0.36,
    },
];

/// A crater's height profile (in crater radii) and its slope, at distance
/// `s` (in radii) from its centre: a bowl (with a flat floor and a central
/// peak when `big`), a raised rim.
#[inline]
fn crater_slope(s: f32, big: bool, depth: f32) -> f32 {
    let floor = if big { 0.45 } else { 0.0 };
    let mut slope = 0.0;
    if s < 1.0 && s > floor {
        slope += 2.0 * depth * s / (1.0 - floor * floor);
    }
    let rim = 0.3 * depth;
    let e = (s - 1.0) / 0.16;
    slope += rim * (-e * e).exp() * (-2.0 * e / 0.16);
    if big {
        let peak = 0.45 * depth;
        let e = s / 0.14;
        slope += peak * (-e * e).exp() * (-2.0 * e / 0.14);
    }
    slope
}

/// Two directions along the sphere at `q`.
#[inline]
fn tangents(q: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let up = if q[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let t1 = cross(q, up);
    let l = (t1[0] * t1[0] + t1[1] * t1[1] + t1[2] * t1[2])
        .sqrt()
        .max(1e-6);
    let t1 = [t1[0] / l, t1[1] / l, t1[2] / l];
    (t1, cross(q, t1))
}

/// A moon world: maria and highlands, craters at many sizes and their rays,
/// all in relief: the surface normal follows the terrain and the craters,
/// so a low sun brings out rims and shadowed bowls. No air.
#[inline]
fn moon_surface(sc: &Scene<'_>, nx: f32, ny: f32, r: f32) -> [f32; 3] {
    let mw = sc.moonw.as_ref().expect("a moon world");
    let look = mw.look;
    let (n, _, _, fp) = at_point(sc, nx, ny, r);
    let q = mul(&sc.rot, n);
    let lp = mul(&sc.rot, sc.light);
    let vp = mul(&sc.rot, [0.0, 0.0, 1.0]);

    let m = sc
        .noise
        .fbm1([q[0] * 1.6 + 5.0, q[1] * 1.6, q[2] * 1.6 - 3.0], 4.0);
    let maria = smoothstep(0.47, 0.57, m);
    let tex = sc.noise.fbm1(
        [q[0] * 14.0 + 1.0, q[1] * 14.0, q[2] * 14.0],
        octaves_for(14.0, 5, fp),
    );
    let mut albedo = [0.0f32; 3];
    for ch in 0..3 {
        albedo[ch] = (look.highland[ch] + (look.maria[ch] - look.highland[ch]) * maria)
            * (0.84 + 0.32 * tex);
    }

    // Terrain relief: the slope of a height field along the sphere.
    let (t1, t2) = tangents(q);
    let eps = 0.003f32.max(fp);
    let hgt = |p: [f32; 3]| {
        sc.noise.fbm1(
            [p[0] * 6.0 + 2.0, p[1] * 6.0, p[2] * 6.0],
            octaves_for(6.0, 6, fp),
        )
    };
    let h0 = hgt(q);
    let h1 = hgt([q[0] + t1[0] * eps, q[1] + t1[1] * eps, q[2] + t1[2] * eps]);
    let h2 = hgt([q[0] + t2[0] * eps, q[1] + t2[1] * eps, q[2] + t2[2] * eps]);
    let a = 0.025 * (1.0 - 0.6 * maria);
    let mut g = [0.0f32; 3];
    for k in 0..3 {
        g[k] = a * ((h1 - h0) / eps * t1[k] + (h2 - h0) / eps * t2[k]);
    }

    // Craters: fewer on the maria.
    let mut bowl = 0.0f32;
    for (i, cs) in CRATERS.iter().enumerate() {
        let fade_all = smoothstep(0.6, 1.6, cs.r.1 / cs.freq / fp);
        if fade_all <= 0.0 {
            continue;
        }
        let p = [q[0] * cs.freq, q[1] * cs.freq, q[2] * cs.freq];
        let b = [
            (p[0] - 0.5).floor(),
            (p[1] - 0.5).floor(),
            (p[2] - 0.5).floor(),
        ];
        for dx in 0..2 {
            for dy in 0..2 {
                for dz in 0..2 {
                    let c = [b[0] + dx as f32, b[1] + dy as f32, b[2] + dz as f32];
                    let mut h = mw.salt ^ (i as u32).wrapping_mul(0x9e37_79b9);
                    for k in c {
                        h = hash(h ^ (k as i32 as u32));
                    }
                    if unit(h) >= cs.share * (1.0 - 0.65 * maria) {
                        continue;
                    }
                    let h1 = hash(h ^ 0x1234_5678);
                    let h2 = hash(h1);
                    let h3 = hash(h2);
                    let h4 = hash(h3);
                    let cp = [
                        (c[0] + 0.25 + 0.5 * unit(h1)) / cs.freq,
                        (c[1] + 0.25 + 0.5 * unit(h2)) / cs.freq,
                        (c[2] + 0.25 + 0.5 * unit(h3)) / cs.freq,
                    ];
                    let len = (cp[0] * cp[0] + cp[1] * cp[1] + cp[2] * cp[2]).sqrt();
                    // Only the cells the surface passes through.
                    if (len - 1.0).abs() > 0.5 / cs.freq {
                        continue;
                    }
                    let cp = [cp[0] / len, cp[1] / len, cp[2] / len];
                    let rad = (cs.r.0 + (cs.r.1 - cs.r.0) * unit(h4).powf(2.5)) / cs.freq;
                    let v = [q[0] - cp[0], q[1] - cp[1], q[2] - cp[2]];
                    let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    let s = dist / rad;
                    if s > 1.35 {
                        continue;
                    }
                    let fade = smoothstep(0.6, 1.6, rad / fp);
                    let big = cs.big && rad * cs.freq > 0.35;
                    let slope = crater_slope(s, big, cs.depth) * fade;
                    let k = slope / dist.max(1e-7);
                    for j in 0..3 {
                        g[j] += v[j] * k;
                    }
                    if s < 1.0 {
                        bowl = bowl.max((1.0 - s * s) * fade);
                    }
                }
            }
        }
    }
    for v in &mut albedo {
        *v *= 1.0 - 0.08 * bowl;
    }

    // A few fresh craters with bright rays.
    {
        let freq = 10.0;
        let p = [q[0] * freq, q[1] * freq, q[2] * freq];
        let b = [
            (p[0] - 0.5).floor(),
            (p[1] - 0.5).floor(),
            (p[2] - 0.5).floor(),
        ];
        for dx in 0..2 {
            for dy in 0..2 {
                for dz in 0..2 {
                    let c = [b[0] + dx as f32, b[1] + dy as f32, b[2] + dz as f32];
                    let mut h = mw.salt ^ 0x00f7_e5a1;
                    for k in c {
                        h = hash(h ^ (k as i32 as u32));
                    }
                    if unit(h) >= 0.14 {
                        continue;
                    }
                    let h1 = hash(h ^ 0x1234_5678);
                    let h2 = hash(h1);
                    let h3 = hash(h2);
                    let h4 = hash(h3);
                    let cp = [
                        (c[0] + 0.25 + 0.5 * unit(h1)) / freq,
                        (c[1] + 0.25 + 0.5 * unit(h2)) / freq,
                        (c[2] + 0.25 + 0.5 * unit(h3)) / freq,
                    ];
                    let len = (cp[0] * cp[0] + cp[1] * cp[1] + cp[2] * cp[2]).sqrt();
                    if (len - 1.0).abs() > 0.5 / freq {
                        continue;
                    }
                    let cp = [cp[0] / len, cp[1] / len, cp[2] / len];
                    let rad = (0.035 + 0.025 * unit(h4)) / freq;
                    let v = [q[0] - cp[0], q[1] - cp[1], q[2] - cp[2]];
                    let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    let s = dist / rad;
                    if s > 9.0 {
                        continue;
                    }
                    let k = 1.0 / dist.max(1e-7);
                    let ray = sc.noise.n3(
                        v[0] * k * 9.0 + unit(h4) * 50.0,
                        v[1] * k * 9.0,
                        v[2] * k * 9.0,
                    );
                    let rays = smoothstep(0.55, 0.8, ray) * (-(s - 1.0).max(0.0) / 2.5).exp();
                    let fresh = if s < 1.25 { 1.0 } else { rays * 0.7 };
                    for ch in 0..3 {
                        albedo[ch] += (look.fresh[ch] - albedo[ch]) * fresh * 0.8;
                    }
                    let slope = crater_slope(s, false, 0.35) * smoothstep(0.6, 1.6, rad / fp);
                    for j in 0..3 {
                        g[j] += v[j] * k * slope;
                    }
                }
            }
        }
    }
    // Long thin cracks on an icy moon.
    if let Some(crack) = look.cracks {
        let c = (cracks(sc.noise, q, 2.5, 0.0010, fp, 11.0)
            + 0.6 * cracks(sc.noise, q, 6.0, 0.0006, fp, 23.0))
        .min(1.0);
        for ch in 0..3 {
            albedo[ch] += (crack[ch] - albedo[ch]) * c * 0.75;
        }
    }

    // Light on the tilted surface: Lommel-Seeliger, so the full side stays
    // flat and the relief shows where the sun is low.
    let np = [q[0] - g[0], q[1] - g[1], q[2] - g[2]];
    let l = (np[0] * np[0] + np[1] * np[1] + np[2] * np[2])
        .sqrt()
        .max(1e-6);
    let np = [np[0] / l, np[1] / l, np[2] / l];
    let mu0 = np[0] * lp[0] + np[1] * lp[1] + np[2] * lp[2];
    let mu = (np[0] * vp[0] + np[1] * vp[1] + np[2] * vp[2]).max(0.05);
    let lit = if mu0 > 0.0 {
        1.6 * mu0 / (mu0 + mu) * 0.7 + 0.3 * mu0
    } else {
        0.0
    };
    let mut out = [0.0; 3];
    for ch in 0..3 {
        out[ch] = (albedo[ch] * (lit + 0.012)).min(255.0) / 255.0;
    }
    out
}

/// Colour at position `pos` (0-255) between the stops.
#[inline]
fn colour_at(stops: &[(f32, [f32; 3])], pos: f32) -> [f32; 3] {
    let i = stops
        .partition_point(|s| s.0 <= pos)
        .clamp(1, stops.len() - 1);
    let (p0, c0) = stops[i - 1];
    let (p1, c1) = stops[i];
    let t = clamp01((pos - p0) / (p1 - p0).max(1e-6));
    [
        c0[0] + (c1[0] - c0[0]) * t,
        c0[1] + (c1[1] - c0[1]) * t,
        c0[2] + (c1[2] - c0[2]) * t,
    ]
}

/// A well-mixed 32-bit hash.
#[inline]
fn hash(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

#[inline]
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// One scale of city lights: cell size (as a divisor of the lattice
/// frequency), dot radius and brightness ranges (in cells), the share of
/// cells lit where the density is full, and how fast that share falls off
/// with the density.
struct LightLayer {
    scale: f32,
    r: (f32, f32),
    bright: (f32, f32),
    share: f32,
    falloff: f32,
}

/// Many small towns, fewer cities, a few big bright ones.
const LIGHT_LAYERS: [LightLayer; 3] = [
    LightLayer {
        scale: 1.0,
        r: (0.09, 0.21),
        bright: (0.8, 2.0),
        share: 0.9,
        falloff: 1.0,
    },
    LightLayer {
        scale: 2.3,
        r: (0.09, 0.19),
        bright: (1.6, 3.0),
        share: 0.6,
        falloff: 1.6,
    },
    LightLayer {
        scale: 6.0,
        r: (0.10, 0.20),
        bright: (2.8, 4.5),
        share: 0.5,
        falloff: 2.6,
    },
];

/// City lights at planet point `q` (unit length), with `dens` (0-1) saying
/// how built-up it is there. The lights are balls on hashed lattices over
/// space, `freq` cells per planet radius; a light shows where the sphere
/// passes through its ball. A light smaller than a pixel keeps its energy
/// (spread over about one pixel), so a cluster stays fine glitter; only
/// where many fit in one pixel does their average take over, which makes a
/// small picture show the same amount of light as a soft glow.
#[inline]
fn lights(q: [f32; 3], freq: f32, fp: f32, salt: u32, dens: f32) -> f32 {
    let mut sum = 0.0;
    for (layer, ll) in LIGHT_LAYERS.iter().enumerate() {
        let f = freq / ll.scale;
        let pix = fp * f; // a pixel in cells
        let share = ll.share * dens.powf(ll.falloff);
        let (rmin, rmax) = ll.r;
        // Lit share of the surface: (4/3) pi E[r^3] per cell face.
        let mean_r3 = (rmax.powi(4) - rmin.powi(4)) / (4.0 * (rmax - rmin));
        let mean_b = (ll.bright.0 + ll.bright.1) / 2.0;
        let average = 4.0 / 3.0 * std::f32::consts::PI * mean_r3 * share * mean_b;
        let blend = smoothstep(0.7, 1.4, pix);
        let mut v = 0.0;
        if blend < 1.0 {
            let p = [q[0] * f, q[1] * f, q[2] * f];
            let cell = [p[0].floor(), p[1].floor(), p[2].floor()];
            // Lights sit well inside their cells; neighbours only matter
            // when a light spreads over more than a quarter cell.
            let reach = rmax.max(pix * 0.5) + pix * 0.5;
            #[expect(
                clippy::bool_to_int_with_if,
                reason = "`i32::from(reach > 0.25)` would differ for NaN; kept as ported"
            )]
            let span: i32 = if reach <= 0.25 { 0 } else { 1 };
            for dx in -span..=span {
                for dy in -span..=span {
                    for dz in -span..=span {
                        let c = [
                            cell[0] + dx as f32,
                            cell[1] + dy as f32,
                            cell[2] + dz as f32,
                        ];
                        let mut h = salt ^ (layer as u32).wrapping_mul(0x9e37_79b9);
                        for k in c {
                            h = hash(h ^ (k as i32 as u32));
                        }
                        // Softly, so a light at the edge of a cluster fades
                        // rather than being cut where the density passes.
                        let exists = clamp01((share - unit(h)) / 0.06 + 0.5);
                        if exists <= 0.0 {
                            continue;
                        }
                        let h1 = hash(h ^ 0x68e3_1da4);
                        let h2 = hash(h1);
                        let h3 = hash(h2);
                        let h4 = hash(h3);
                        let d = [
                            p[0] - (c[0] + 0.25 + 0.5 * unit(h1)),
                            p[1] - (c[1] + 0.25 + 0.5 * unit(h2)),
                            p[2] - (c[2] + 0.25 + 0.5 * unit(h3)),
                        ];
                        // Height of the light's centre above or below the
                        // surface here, and the distance along it.
                        let up = d[0] * q[0] + d[1] * q[1] + d[2] * q[2];
                        let r = rmin + (rmax - rmin) * unit(h4);
                        if up.abs() >= r {
                            continue;
                        }
                        let seen = (r * r - up * up).sqrt();
                        let along = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - up * up)
                            .max(0.0)
                            .sqrt();
                        let bright = ll.bright.0 + (ll.bright.1 - ll.bright.0) * unit(hash(h4));
                        // Smaller than a pixel: its light over about one
                        // pixel. Larger: a soft bump, brightest in the
                        // middle. Both hold the same light (pi seen^2).
                        let r_eff = seen.max(pix * 0.5);
                        let small =
                            clamp01((r_eff - along) / pix.max(1e-4) + 0.5) * (seen / r_eff).powi(2);
                        let k = smoothstep(0.5, 1.5, seen / pix.max(1e-4));
                        let bump = if k > 0.0 {
                            3.0 * (1.0 - (along / seen).powi(2)).max(0.0).powi(2)
                        } else {
                            0.0
                        };
                        v += (small * (1.0 - k) + bump * k) * bright * exists;
                    }
                }
            }
        }
        sum += v * (1.0 - blend) + average * blend;
    }
    sum.min(3.0)
}

/// Draw a star over the sky in band rows `y0..y0 + rows`.
fn splat_star(s: &Star, y0: usize, rows: usize, w: usize, bg: &mut [f32]) {
    let over = |bg: &mut [f32], i: i64, j: i64, a: f32| {
        if i < 0 || i >= w as i64 || j < y0 as i64 || j >= (y0 + rows) as i64 || a <= 0.0 {
            return;
        }
        let k = ((j as usize - y0) * w + i as usize) * 3;
        let a = a.min(1.0);
        for ch in 0..3 {
            bg[k + ch] = bg[k + ch] * (1.0 - a) + s.tint[ch] * a;
        }
    };
    if s.r < 0.7 {
        // Smaller than a pixel: its light over the nearest four.
        let energy = std::f32::consts::PI * s.r * s.r * s.alpha;
        let (fx, fy) = (s.x - 0.5, s.y - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - ix, fy - iy);
        let (ix, iy) = (ix as i64, iy as i64);
        over(bg, ix, iy, energy * (1.0 - tx) * (1.0 - ty));
        over(bg, ix + 1, iy, energy * tx * (1.0 - ty));
        over(bg, ix, iy + 1, energy * (1.0 - tx) * ty);
        over(bg, ix + 1, iy + 1, energy * tx * ty);
        return;
    }
    let reach = s.r + 1.0;
    let (i0, i1) = ((s.x - reach).floor() as i64, (s.x + reach).ceil() as i64);
    let (j0, j1) = ((s.y - reach).floor() as i64, (s.y + reach).ceil() as i64);
    for j in j0.max(y0 as i64)..=j1.min((y0 + rows) as i64 - 1) {
        for i in i0..=i1 {
            let d = ((i as f32 + 0.5 - s.x).powi(2) + (j as f32 + 0.5 - s.y).powi(2)).sqrt();
            over(bg, i, j, clamp01(s.r - d + 0.5) * s.alpha);
        }
    }
}

/// Add a bright star's glow in band rows `y0..y0 + rows`.
fn splat_glow(g: &Glow, y0: usize, rows: usize, w: usize, glow: &mut [f32]) {
    let reach = 3.0 * g.sigma;
    let i0 = ((g.x - reach).floor().max(0.0)) as usize;
    let i1 = ((g.x + reach).ceil() as usize).min(w - 1);
    let j0 = ((g.y - reach).floor().max(y0 as f32)) as usize;
    let j1 = ((g.y + reach).ceil() as usize).min(y0 + rows - 1);
    let k2 = 1.0 / (2.0 * g.sigma * g.sigma);
    for j in j0..=j1 {
        let dy = j as f32 + 0.5 - g.y;
        for i in i0..=i1 {
            let dx = i as f32 + 0.5 - g.x;
            let a = g.amp * (-(dx * dx + dy * dy) * k2).exp();
            let k = ((j - y0) * w + i) * 3;
            for ch in 0..3 {
                glow[k + ch] += g.tint[ch] * a;
            }
        }
    }
}

/// The moon over the sky at pixel (x, y).
#[inline]
fn draw_moon(m: &Moon, x: f32, y: f32, c: &mut [f32; 3]) {
    let (mx, my) = ((x - m.x) / m.r, (y - m.y) / m.r);
    let d = (mx * mx + my * my).sqrt();
    let cover = clamp01((1.0 - d) * m.r + 0.5);
    if cover <= 0.0 {
        return;
    }
    let mz = (1.0 - d * d).max(0.0).sqrt();
    let n = if d > 1.0 {
        [mx / d, my / d, 0.0]
    } else {
        [mx, my, mz]
    };
    let s = clamp01(n[0] * m.light[0] + n[1] * m.light[1] + n[2] * m.light[2]).powf(0.8);
    let [dark, mid, light] = m.colours;
    let mut col = [0.0; 3];
    for ch in 0..3 {
        col[ch] = if s < 0.5 {
            dark[ch] + (mid[ch] - dark[ch]) * s * 2.0
        } else {
            mid[ch] + (light[ch] - mid[ch]) * (s - 0.5) * 2.0
        } + 0.03;
    }
    // Craters: soft darker spots.
    let mut shade = 1.0;
    for &(cx, cy, cr) in &m.craters {
        let e = ((mx - cx).powi(2) + (my - cy).powi(2)).sqrt();
        shade *= 1.0 - 0.13 * clamp01((cr - e) * m.r + 0.5);
    }
    for ch in 0..3 {
        c[ch] = c[ch] * (1.0 - cover) + col[ch] * shade * cover;
    }
}

/// Film grain, as `blend(img, overlay(img, noise), 0.3)` with noise of
/// sigma 22 around grey; each band has its own stream.
struct Grainer {
    rng: Option<(rand::rngs::StdRng, rand_distr::Normal<f32>)>,
}

impl Grainer {
    fn new(grain: Grain, y0: usize) -> Grainer {
        use rand::SeedableRng;
        let rng = match grain {
            Grain::Flat => None,
            Grain::Seeded(seed) => Some(rand::rngs::StdRng::seed_from_u64(
                seed ^ (y0 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
            )),
            Grain::Random => Some(rand::rngs::StdRng::from_rng(&mut rand::rng())),
        };
        let normal = rand_distr::Normal::new(128.0f32, 22.0).expect("grain");
        Grainer {
            rng: rng.map(|r| (r, normal)),
        }
    }

    #[inline]
    fn apply(&mut self, v: u8) -> u8 {
        use rand_distr::Distribution;
        let n = match &mut self.rng {
            None => 128.0,
            Some((rng, normal)) => normal.sample(rng).round().clamp(0.0, 255.0),
        };
        let a = f32::from(v);
        let o = if a < 128.0 {
            a * n * 2.0 / 255.0
        } else {
            255.0 - (255.0 - a) * (255.0 - n) * 2.0 / 255.0
        };
        (a + 0.3 * (o.floor() - a)).round().clamp(0.0, 255.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_palette_changes_a_gas_giant_and_a_sun_only() {
        for world in [World::Gas, World::Sun, World::Earth] {
            let p = Params {
                world: Some(world),
                view: Some(View::Globe),
                ..params(96, 54, 12)
            };
            let shared = Params {
                shared: palettes::shared("lagoon"),
                ..p.clone()
            };
            let (a, sa) = render(&p, &Cancel::NEVER).unwrap();
            let (b, sb) = render(&shared, &Cancel::NEVER).unwrap();
            assert_eq!((sa.world, sa.view), (sb.world, sb.view));
            if world == World::Earth {
                assert_eq!(pil::bytes(&a), pil::bytes(&b), "earth keeps its colours");
                assert_eq!(sb.palette, None);
            } else {
                assert_ne!(pil::bytes(&a), pil::bytes(&b), "{world:?}");
                assert_eq!(sb.palette, Some("lagoon"));
            }
        }
        // An own palette of another world is not taken.
        let p = Params {
            world: Some(World::Moon),
            palette: Some("jovian"),
            ..params(64, 18, 3)
        };
        let drawn = resolve(&Params {
            palette: None,
            ..p.clone()
        })
        .palette;
        assert_eq!(resolve(&p).palette, drawn);
        let icy = Params {
            palette: Some("icy"),
            ..p
        };
        assert_eq!(resolve(&icy).palette, Some("icy"));
    }

    fn params(width: u32, height: u32, seed: i64) -> Params {
        Params {
            width,
            height,
            seed,
            world: Some(World::Earth),
            view: Some(View::Horizon),
            grain: Grain::Flat,
            ..Params::default()
        }
    }

    fn pixels(p: &Params) -> Vec<u8> {
        pil::bytes(&render(p, &Cancel::NEVER).unwrap().0)
    }

    fn mean_diff(a: &[u8], b: &[u8]) -> f64 {
        assert_eq!(a.len(), b.len());
        a.iter()
            .zip(b)
            .map(|(x, y)| f64::from(x.abs_diff(*y)))
            .sum::<f64>()
            / a.len() as f64
    }

    #[test]
    fn names_round_trip() {
        for w in World::ALL {
            assert_eq!(World::from_name(w.name()), Some(w));
        }
        for v in View::ALL {
            assert_eq!(View::from_name(v.name()), Some(v));
        }
        assert_eq!(World::from_name("mars"), None);
    }

    #[test]
    fn same_params_same_picture() {
        let p = params(240, 68, 7);
        assert_eq!(pixels(&p), pixels(&p));
    }

    #[test]
    fn everything_that_is_set_changes_the_picture() {
        let p = params(240, 68, 7);
        let base = pixels(&p);
        let others = [
            Params {
                seed: 8,
                ..p.clone()
            },
            Params {
                world: Some(World::Neon),
                ..p.clone()
            },
            Params {
                view: Some(View::Globe),
                ..p.clone()
            },
            Params {
                hour: Some(12.0),
                ..p.clone()
            },
            Params {
                clouds: 0.8,
                ..p.clone()
            },
            Params {
                moon: false,
                seed: 3,
                ..p.clone()
            },
        ];
        for other in &others {
            assert_ne!(pixels(other), base, "{other:?}");
        }
        let p3 = params(240, 68, 3);
        assert_ne!(
            pixels(&Params {
                moon: false,
                ..p3.clone()
            }),
            pixels(&p3)
        );
    }

    #[test]
    fn resolve_agrees_with_render() {
        for seed in 0..40 {
            let p = Params {
                world: None,
                view: None,
                ..params(64, 18, seed)
            };
            let (_, summary) = render(&p, &Cancel::NEVER).unwrap();
            assert_eq!(resolve(&p), summary, "seed {seed}");
            assert_eq!(
                summary.palette.is_some(),
                matches!(summary.world, World::Gas | World::Sun | World::Moon)
            );
        }
        let p = params(64, 18, 1);
        assert_eq!(
            resolve(&p),
            Summary {
                world: World::Earth,
                view: View::Horizon,
                palette: None,
                rings: false,
            }
        );
        let palettes: std::collections::HashSet<_> = (0..30)
            .filter_map(|seed| {
                resolve(&Params {
                    world: Some(World::Gas),
                    ..params(64, 18, seed)
                })
                .palette
            })
            .collect();
        assert_eq!(
            palettes.len(),
            GasPalette::ALL.len(),
            "every palette comes up"
        );
        let seen: std::collections::HashSet<_> = (0..40)
            .map(|seed| {
                resolve(&Params {
                    world: None,
                    view: None,
                    ..params(64, 18, seed)
                })
            })
            .collect();
        assert!(seen.len() >= 8, "the seed picks all sorts: {seen:?}");
    }

    #[test]
    fn a_draft_is_the_same_scene_smaller() {
        for (world, view, rings) in [
            (World::Earth, View::Horizon, None),
            (World::Earth, View::Globe, None),
            (World::Lava, View::Horizon, None),
            (World::Lava, View::Globe, None),
            (World::Gas, View::Horizon, Some(false)),
            (World::Gas, View::Globe, Some(false)),
            (World::Gas, View::Horizon, Some(true)),
            (World::Gas, View::Globe, Some(true)),
            (World::Sun, View::Horizon, None),
            (World::Sun, View::Globe, None),
            (World::Moon, View::Horizon, None),
            (World::Moon, View::Globe, None),
        ] {
            let p = Params {
                world: Some(world),
                view: Some(view),
                hour: Some(17.5),
                rings,
                ..params(1920, 540, 11)
            };
            let full = render(&p, &Cancel::NEVER).unwrap().0;
            let draft = render_draft(&p, 480, &Cancel::NEVER).unwrap().0;
            assert_eq!(pil::size(&draft), (480, 135));
            let small = pil::resize(&full, 480, 135, pil::Resample::Bilinear);
            let small = pil::gaussian_blur(&small, 1.0);
            let draft = pil::gaussian_blur(&draft, 1.0);
            let d = mean_diff(&pil::bytes(&small), &pil::bytes(&draft));
            eprintln!("{world:?} {view:?} {rings:?}: draft differs by {d:.2} on average");
            assert!(d < 2.0, "{world:?} {view:?} {rings:?}: {d}");
        }
    }

    #[test]
    fn the_hour_changes_the_picture_smoothly() {
        let at = |hour| {
            pixels(&Params {
                hour: Some(hour),
                daylight: Some((8.75, 16.5)),
                ..params(320, 90, 5)
            })
        };
        let near = mean_diff(&at(17.0), &at(17.0 + 10.0 / 60.0));
        let far = mean_diff(&at(12.0), &at(0.0));
        eprintln!("10 minutes: {near:.2}, 12 hours: {far:.2}");
        assert!(near < 1.5, "{near}");
        assert!(far > 8.0, "{far}");
    }

    #[test]
    fn the_sun_goes_round() {
        let daylight = Some((8.0, 16.0));
        assert!((sun_angle(8.0, daylight) + PI / 2.0).abs() < 1e-9);
        assert!(sun_angle(12.0, daylight).abs() < 1e-9);
        assert!((sun_angle(16.0, daylight) - PI / 2.0).abs() < 1e-9);
        assert!((sun_angle(0.0, daylight) - PI).abs() < 1e-9);
        // Sunset: lit from the left; sunrise: from the right; noon: front.
        assert!(light(Some(16.0), daylight)[0] < -0.9);
        assert!(light(Some(8.0), daylight)[0] > 0.9);
        assert!(light(Some(12.0), daylight)[2] > 0.9);
        assert!(light(Some(0.0), daylight)[2] < -0.9);
        // Light comes a little from above (y points down).
        assert!(light(Some(12.0), daylight)[1] < 0.0);
        // Without daylight: synthwave's sun times.
        assert!(sun_angle(13.125, None).abs() < 1e-9);
    }

    #[test]
    fn horizon_limb_and_globe_on_one_screen() {
        for seed in 0..20 {
            let p = Params {
                view: Some(View::Horizon),
                ..params(7680, 2160, seed)
            };
            let g = geometry(&p);
            let top = (g.cy - g.r) / 2160.0;
            assert!((0.26..=0.32).contains(&top), "seed {seed}: top {top}");
            assert!((g.r - 0.70 * 7680.0).abs() < 1e-6);
            let cx = g.cx / 7680.0;
            assert!((0.33..=0.41).contains(&cx) || (0.59..=0.67).contains(&cx));

            let p = Params {
                view: Some(View::Globe),
                ..p
            };
            let g = geometry(&p);
            let halves = [(0.0, 3840.0), (3840.0, 7680.0)];
            assert!(
                halves
                    .iter()
                    .any(|&(a, b)| g.cx - g.r * 1.1 >= a && g.cx + g.r * 1.1 <= b),
                "seed {seed}: {g:?}"
            );
            assert!(g.cy - g.r > 0.0 && g.cy + g.r < 2160.0);
            assert!((g.r - 0.44 * 2160.0).abs() < 1e-6);
            // One screen: the whole planet in view.
            let g = geometry(&Params {
                width: 2880,
                height: 1920,
                ..p
            });
            assert!(g.cx - g.r > 0.0 && g.cx + g.r < 2880.0, "{g:?}");
        }
    }

    #[test]
    fn the_terminator_is_a_gradient() {
        // No step anywhere in the light, and flat where it starts and ends.
        // (The prototype's light had an infinite slope where it ran out.)
        let step = 0.0005;
        let (mut lit, mut night): (f32, f32) = (0.0, 0.0);
        let mut x = -1.0;
        while x < 1.0 {
            let (a, b) = (shade(x), shade(x + step));
            lit = lit.max((a.0 - b.0).abs() / step);
            night = night.max((a.1 - b.1).abs() / step);
            x += step;
        }
        assert!(
            lit < 3.0 && night < 12.0,
            "steepest: light {lit}, night {night}"
        );
        assert_eq!(shade(-0.12).0, 0.0);
        assert!(shade(-0.11).0 < 2e-3, "it fades out gently");
        // At the terminator itself: some light, some night, the warm band.
        let (lit, night, band) = shade(0.0);
        assert!(lit > 0.05 && lit < 0.3 && night > 0.05 && band > 0.8);
    }

    /// Pixels on the planet that are city lights: warm, bright, and
    /// brighter than the pixels around them (a point, not a filled area).
    fn light_points(img: &Image, g: Geometry) -> (usize, usize) {
        let (w, h) = pil::size(img);
        let on_disc =
            |x: u32, y: u32| (f64::from(x) - g.cx).hypot(f64::from(y) - g.cy) < g.r * 0.98;
        let px = pil::bytes(img);
        let lum = |x: u32, y: u32| {
            let k = ((y * w + x) * 3) as usize;
            u32::from(px[k]) + u32::from(px[k + 1]) + u32::from(px[k + 2])
        };
        let (mut points, mut bright) = (0, 0);
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                let k = ((y * w + x) * 3) as usize;
                let (r, b) = (px[k], px[k + 2]);
                if r < 150 || r < b || !on_disc(x, y) {
                    continue;
                }
                bright += 1;
                let around = [(x - 2, y), (x + 2, y), (x, y - 2), (x, y + 2)]
                    .iter()
                    .map(|&(a, b)| lum(a, b))
                    .sum::<u32>()
                    / 4;
                if around * 2 < lum(x, y) {
                    points += 1;
                }
            }
        }
        (points, bright)
    }

    #[test]
    fn city_lights_are_points_and_keep_their_light_when_smaller() {
        let p = Params {
            view: Some(View::Globe),
            hour: Some(0.0),
            clouds: 0.0,
            moon: false,
            ..params(1920, 1080, 3)
        };
        let (img, _) = render(&p, &Cancel::NEVER).unwrap();
        let g = geometry(&p);
        let (points, bright) = light_points(&img, g);
        eprintln!("{points} points among {bright} bright warm pixels");
        assert!(points > 300, "lights should be many points: {points}");
        assert!(points * 2 > bright, "mostly points, not filled areas");
        let off = render(
            &Params {
                city_lights: false,
                ..p.clone()
            },
            &Cancel::NEVER,
        )
        .unwrap()
        .0;
        assert_eq!(light_points(&off, g).1, 0, "no lights when they are off");

        // The same light at a quarter of the size, as a glow.
        let warm = |img: &Image| {
            let px = pil::bytes(img);
            px.as_chunks::<3>()
                .0
                .iter()
                .map(|c| f64::from(c[0]) - f64::from(c[2]))
                .filter(|v| *v > 0.0)
                .sum::<f64>()
                / (px.len() / 3) as f64
        };
        let small = render_draft(&p, 480, &Cancel::NEVER).unwrap().0;
        let (a, b) = (warm(&img), warm(&small));
        eprintln!("warm light per pixel: full {a:.3}, draft {b:.3}");
        assert!((a - b).abs() < 0.3 * a.max(b), "{a} vs {b}");
    }

    #[test]
    fn lava_and_gas_are_worlds_of_their_own() {
        let at = |world| {
            pixels(&Params {
                world: Some(world),
                ..params(240, 68, 7)
            })
        };
        let (earth, lava, gas) = (at(World::Earth), at(World::Lava), at(World::Gas));
        assert!(mean_diff(&earth, &lava) > 10.0);
        assert!(mean_diff(&earth, &gas) > 10.0);
        assert!(mean_diff(&lava, &gas) > 10.0);
        assert_eq!(World::Gas.title(), "Gas Giant");
        assert_eq!(World::from_name("lava"), Some(World::Lava));
    }

    /// Mean brightness (0-255) of the planet's disc.
    fn disc_mean(p: &Params) -> f64 {
        let img = render(p, &Cancel::NEVER).unwrap().0;
        let g = geometry(p);
        let (w, h) = pil::size(&img);
        let px = pil::bytes(&img);
        let (mut sum, mut n) = (0.0, 0.0);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (f64::from(x) + 0.5 - g.cx, f64::from(y) + 0.5 - g.cy);
                if dx.hypot(dy) < g.r * 0.97 {
                    let k = ((y * w + x) * 3) as usize;
                    sum += (f64::from(px[k]) + f64::from(px[k + 1]) + f64::from(px[k + 2])) / 3.0;
                    n += 1.0;
                }
            }
        }
        sum / n
    }

    #[test]
    fn lava_lights_its_own_night() {
        let night = |world| Params {
            world: Some(world),
            view: Some(View::Globe),
            hour: Some(0.0),
            city_lights: false,
            moon: false,
            ..params(480, 270, 7)
        };
        let (earth, lava) = (
            disc_mean(&night(World::Earth)),
            disc_mean(&night(World::Lava)),
        );
        eprintln!("night side: earth {earth:.1}, lava {lava:.1}");
        assert!(
            lava > earth * 1.6 && lava > earth + 8.0,
            "{lava} vs {earth}"
        );
    }

    #[test]
    fn what_a_world_lacks_changes_nothing_on_it() {
        for world in World::ALL {
            let p = Params {
                world: Some(world),
                view: Some(View::Globe),
                hour: Some(23.0),
                ..params(240, 68, 5)
            };
            let same = |other: Params| pixels(&p) == pixels(&other);
            let no_clouds = same(Params {
                clouds: 0.0,
                ..p.clone()
            });
            assert_eq!(no_clouds, !world.has_clouds(), "clouds on {world:?}");
            let no_cities = same(Params {
                city_lights: false,
                ..p.clone()
            });
            assert_eq!(no_cities, !world.has_cities(), "city lights on {world:?}");
            if !world.has_moon() {
                let no_moon = same(Params {
                    moon: false,
                    ..p.clone()
                });
                assert!(no_moon, "a moon beside {world:?}");
            }
        }
    }

    #[test]
    fn city_lights_are_for_rocky_worlds_only() {
        for world in [World::Gas, World::Lava] {
            let p = Params {
                world: Some(world),
                hour: Some(23.0),
                ..params(240, 68, 5)
            };
            let off = Params {
                city_lights: false,
                ..p.clone()
            };
            assert_eq!(pixels(&p), pixels(&off), "{world:?}");
        }
        // A gas giant's night side is dark: nothing of its own shines.
        let gas_night = disc_mean(&Params {
            world: Some(World::Gas),
            view: Some(View::Globe),
            hour: Some(0.0),
            moon: false,
            ..params(480, 270, 7)
        });
        assert!(gas_night < 12.0, "{gas_night}");
    }

    #[test]
    fn a_sun_and_a_moon() {
        let at = |world, hour| {
            pixels(&Params {
                world: Some(world),
                view: Some(View::Globe),
                hour: Some(hour),
                ..params(240, 68, 4)
            })
        };
        // A sun shines the same at every hour; a moon does not.
        assert_eq!(at(World::Sun, 3.0), at(World::Sun, 15.0));
        assert!(mean_diff(&at(World::Moon, 3.0), &at(World::Moon, 15.0)) > 3.0);
        assert!(mean_diff(&at(World::Sun, 12.0), &at(World::Moon, 12.0)) > 10.0);
        assert!(mean_diff(&at(World::Earth, 12.0), &at(World::Moon, 12.0)) > 5.0);
        assert!(!World::Sun.has_time_of_day() && World::Moon.has_time_of_day());
        assert!(!World::Sun.is_planet() && !World::Moon.is_planet() && World::Gas.is_planet());
        // Every palette comes up.
        for (world, count) in [
            (World::Sun, SunPalette::ALL.len()),
            (World::Moon, MoonPalette::ALL.len()),
        ] {
            let seen: std::collections::HashSet<_> = (0..40)
                .filter_map(|seed| {
                    palette_name(
                        world,
                        &Params {
                            seed,
                            ..Params::default()
                        },
                    )
                })
                .collect();
            assert_eq!(seen.len(), count, "{world:?}");
        }
    }

    /// Mean brightness (0-255) of the ring just outside the disc.
    fn rim_mean(p: &Params) -> f64 {
        let img = render(p, &Cancel::NEVER).unwrap().0;
        let g = geometry(p);
        let (w, h) = pil::size(&img);
        let px = pil::bytes(&img);
        let (mut sum, mut n) = (0.0, 0.0);
        for y in 0..h {
            for x in 0..w {
                let d = (f64::from(x) + 0.5 - g.cx).hypot(f64::from(y) + 0.5 - g.cy) / g.r;
                if (1.03..1.10).contains(&d) {
                    let k = ((y * w + x) * 3) as usize;
                    sum += (f64::from(px[k]) + f64::from(px[k + 1]) + f64::from(px[k + 2])) / 3.0;
                    n += 1.0;
                }
            }
        }
        sum / n
    }

    #[test]
    fn a_moon_has_no_air_and_a_sun_a_corona() {
        let p = |world| Params {
            world: Some(world),
            view: Some(View::Globe),
            hour: Some(12.0),
            moon: false,
            ..params(480, 270, 4)
        };
        let (earth, moon, sun) = (
            rim_mean(&p(World::Earth)),
            rim_mean(&p(World::Moon)),
            rim_mean(&p(World::Sun)),
        );
        eprintln!("just outside the limb: earth {earth:.1}, moon {moon:.1}, sun {sun:.1}");
        assert!(moon < earth * 0.6, "{moon} vs {earth}");
        assert!(sun > earth * 2.0, "{sun} vs {earth}");
    }

    #[test]
    fn rings_by_setting_and_by_seed() {
        let gas = |seed, rings| Params {
            world: Some(World::Gas),
            rings,
            ..params(240, 68, seed)
        };
        assert!(resolve(&gas(3, Some(true))).rings);
        assert!(!resolve(&gas(3, Some(false))).rings);
        let ringed = (0..60).filter(|&s| resolve(&gas(s, None)).rings).count();
        assert!((15..=45).contains(&ringed), "about half: {ringed} of 60");
        let s = (0..60).find(|&s| resolve(&gas(s, None)).rings).unwrap();
        assert!(
            render(&gas(s, None), &Cancel::NEVER).unwrap().1.rings,
            "render agrees"
        );
        assert_ne!(pixels(&gas(s, Some(true))), pixels(&gas(s, Some(false))));
        assert!(format!("{}", resolve(&gas(s, Some(true)))).contains("rings"));
        // Nothing on other worlds.
        for world in [World::Earth, World::Moon, World::Sun] {
            let p = Params {
                world: Some(world),
                rings: Some(true),
                ..params(240, 68, 3)
            };
            assert!(!resolve(&p).rings);
            assert_eq!(
                pixels(&p),
                pixels(&Params {
                    rings: None,
                    ..p.clone()
                })
            );
        }
    }

    #[test]
    fn ringed_globes_fit_on_their_screen() {
        for seed in 0..30 {
            for (w, h) in [(7680u32, 2160u32), (2880, 1920), (1920, 1080)] {
                let p = Params {
                    world: Some(World::Gas),
                    view: Some(View::Globe),
                    rings: Some(true),
                    ..params(w, h, seed)
                };
                let l = layout(&p);
                let plan = ring_plan(&p, &l).unwrap();
                let g = gas(&p, l.view, Some(plan.opening));
                let (ex, ey) = ring_extent(&plan, axis_of(&g.rot));
                let geo = geometry(&p);
                let (left, right) = (geo.cx - ex * geo.r, geo.cx + ex * geo.r);
                let (w, h) = (f64::from(w), f64::from(h));
                let (a, b) = if w / h > 2.4 {
                    if geo.cx < w / 2.0 {
                        (0.0, w / 2.0)
                    } else {
                        (w / 2.0, w)
                    }
                } else {
                    (0.0, w)
                };
                assert!(
                    left >= a && right <= b,
                    "seed {seed} {w}x{h}: {left}..{right} in {a}..{b}"
                );
                assert!(
                    geo.cy - ey * geo.r >= 0.0 && geo.cy + ey * geo.r <= h,
                    "seed {seed} {w}x{h}"
                );
                // Open enough to be seen as an ellipse.
                let open = f64::from(axis_of(&g.rot)[2]).abs().asin().to_degrees();
                assert!((13.0..=31.0).contains(&open), "seed {seed}: opening {open}");
            }
        }
    }

    #[test]
    fn horizon_rings_rise_above_the_limb() {
        for seed in 0..30 {
            let p = Params {
                world: Some(World::Gas),
                view: Some(View::Horizon),
                rings: Some(true),
                ..params(1920, 540, seed)
            };
            let l = layout(&p);
            let plan = ring_plan(&p, &l).unwrap();
            let open = plan.opening.abs().to_degrees();
            assert!((28.0..=37.0).contains(&open), "seed {seed}: {open}");
            assert!(plan.outer * plan.opening.abs().sin() > 1.0, "seed {seed}");
        }
    }

    #[test]
    fn rings_light_up_a_gas_giants_night() {
        let night = |rings| Params {
            world: Some(World::Gas),
            view: Some(View::Globe),
            hour: Some(23.0),
            daylight: Some((8.75, 16.5)),
            rings: Some(rings),
            moon: false,
            ..params(480, 270, 7)
        };
        let mean = |p: &Params| {
            let px = pixels(p);
            px.iter().map(|&v| f64::from(v)).sum::<f64>() / px.len() as f64
        };
        let (with, without) = (mean(&night(true)), mean(&night(false)));
        eprintln!("night: with rings {with:.1}, without {without:.1}");
        assert!(
            with > without * 1.5 && with > without + 4.0,
            "{with} vs {without}"
        );
    }

    #[test]
    fn ringed_giants_prefer_the_globe_when_the_seed_picks() {
        let mut seen = 0;
        for seed in 0..400 {
            let p = Params {
                world: Some(World::Gas),
                view: None,
                ..params(64, 18, seed)
            };
            let s = resolve(&p);
            if s.rings {
                seen += 1;
                assert_eq!(s.view, View::Globe, "seed {seed}");
                assert_eq!(render(&p, &Cancel::NEVER).unwrap().1, s, "seed {seed}");
            }
            // A view that is set stays as set.
            let set = Params {
                view: Some(View::Horizon),
                ..p
            };
            assert_eq!(resolve(&set).view, View::Horizon);
        }
        assert!(seen > 100);
        // The seed-picked ringed horizons of the sheet are globes now.
        for seed in [110, 136] {
            let s = resolve(&Params {
                world: None,
                view: None,
                ..params(64, 18, seed)
            });
            assert_eq!((s.world, s.rings, s.view), (World::Gas, true, View::Globe));
        }
    }

    #[test]
    fn cancel_stops_the_render() {
        let flag = AtomicBool::new(true);
        assert_eq!(
            render(&params(640, 180, 1), &Cancel::new(&flag)).map(|_| ()),
            Err(RenderError::Cancelled)
        );
    }
}
