//! Palettes every generator can draw with.
//!
//! A shared palette is a name and a list of colours, without the roles a
//! particular generator gives its colours (sky, walls, key light). Each
//! generator turns one into its own colours: those that draw from a run of
//! colours take the colours as they are, the others derive their roles
//! with the helpers here. A generator's settings name a shared palette in
//! the same field as its own palettes; the seed never picks one, so every
//! picture made before this library came out the same (see
//! `docs/palettes.md`).
//!
//! The helpers keep to arithmetic IEEE 754 defines exactly (no powers, no
//! sines), so a picture with a shared palette comes out the same on every
//! platform, as the generators' own pictures do.

use crate::pymath::Rgb;

/// The notices of the palettes made by others: who made them, where they
/// come from and the terms they are used under.
pub const NOTICES: &str = include_str!("palette_notices.txt");

/// Where a palette made by someone else comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Credit {
    /// Who made it.
    pub author: &'static str,
    /// The licence it is used under.
    pub licence: &'static str,
    /// Where it was published.
    pub source: &'static str,
}

/// A palette shared by the generators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shared {
    /// The name the settings and the command line use: one lowercase word,
    /// unlike any generator's own palette.
    pub name: &'static str,
    /// 3 to 32 colours, as `#rrggbb`.
    pub stops: &'static [&'static str],
    /// True for a run of colours that reads as a gradient, which a
    /// generator may blend between; false for a set of separate colours in
    /// no order, of which a generator takes whole colours only.
    pub ordered: bool,
    /// Who made it; `None` for Gloaming's own.
    pub credit: Option<Credit>,
}

/// The shared palette called `name`.
pub fn shared(name: &str) -> Option<&'static Shared> {
    SHARED.iter().find(|p| p.name == name)
}

/// The names of the shared palettes, in the library's order.
pub fn names() -> impl Iterator<Item = &'static str> {
    SHARED.iter().map(|p| p.name)
}

/// One of Gloaming's own, a gradient.
const fn own(name: &'static str, stops: &'static [&'static str]) -> Shared {
    Shared {
        name,
        stops,
        ordered: true,
        credit: None,
    }
}

/// One made by someone else: a gradient when `ordered`, else a set of
/// separate colours.
const fn from(
    name: &'static str,
    ordered: bool,
    credit: Credit,
    stops: &'static [&'static str],
) -> Shared {
    Shared {
        name,
        stops,
        ordered,
        credit: Some(credit),
    }
}

/// The matplotlib colour maps.
const BIDS: Credit = Credit {
    author: "Nathaniel J. Smith, Stefan van der Walt and Eric Firing",
    licence: "CC0-1.0",
    source: "https://github.com/BIDS/colormap/blob/master/colormaps.py",
};

/// cubehelix.
const CUBEHELIX: Credit = Credit {
    author: "Dave A. Green",
    licence: "Unlicense",
    source: "https://people.phy.cam.ac.uk/dag9/CUBEHELIX/",
};

/// cividis.
const CIVIDIS: Credit = Credit {
    author: "Jamie R. Nuñez, Christopher R. Anderton and Ryan S. Renslow",
    licence: "BSD-3-Clause-style (Battelle)",
    source: "https://github.com/pnnl/cmaputil",
};

/// turbo.
const TURBO: Credit = Credit {
    author: "Anton Mikhailov, Google LLC",
    licence: "Apache-2.0",
    source: "https://gist.github.com/mikhailov-work/ee72ba4191942acecc03fe6da94fc73f",
};

/// cmocean.
const CMOCEAN: Credit = Credit {
    author: "Kristen M. Thyng and others",
    licence: "MIT",
    source: "https://github.com/matplotlib/cmocean",
};

/// Scientific colour maps.
const CRAMERI: Credit = Credit {
    author: "Fabio Crameri",
    licence: "MIT",
    source: "https://zenodo.org/records/24343380",
};

/// Paul Tol's colour schemes.
const TOL: Credit = Credit {
    author: "Paul Tol",
    licence: "BSD-3-Clause",
    source: "https://sronpersonalpages.nl/~pault/",
};

/// Colour schemes by Cynthia Brewer.
const BREWER: Credit = Credit {
    author: "Cynthia Brewer, Mark Harrower and The Pennsylvania State University",
    licence: "Apache-style (ColorBrewer)",
    source: "http://colorbrewer2.org/export/LICENSE.txt",
};

/// Solarized.
const SOLARIZED: Credit = Credit {
    author: "Ethan Schoonover",
    licence: "MIT",
    source: "https://github.com/altercation/solarized",
};

/// Nord.
const NORD: Credit = Credit {
    author: "Sven Greb",
    licence: "MIT",
    source: "https://github.com/nordtheme/nord",
};

/// Dracula.
const DRACULA: Credit = Credit {
    author: "Dracula Theme",
    licence: "MIT",
    source: "https://github.com/dracula/dracula-theme",
};

/// Catppuccin Mocha.
const MOCHA: Credit = Credit {
    author: "Catppuccin",
    licence: "MIT",
    source: "https://github.com/catppuccin/palette",
};

/// Rosé Pine.
const ROSEPINE: Credit = Credit {
    author: "Rosé Pine",
    licence: "MIT",
    source: "https://github.com/rose-pine/rose-pine-palette",
};

/// Everforest.
const EVERFOREST: Credit = Credit {
    author: "sainnhe",
    licence: "MIT",
    source: "https://github.com/sainnhe/everforest",
};

/// One Dark.
const ONEDARK: Credit = Credit {
    author: "GitHub Inc.",
    licence: "MIT",
    source: "https://github.com/atom/one-dark-syntax",
};

/// Every shared palette. To add one, add a line: every generator offers it.
pub const SHARED: &[Shared] = &[
    own(
        "lagoon",
        &[
            "#0a5c9a", "#0e86b8", "#12b0c0", "#1ed8c0", "#4af0c8", "#12c0c8", "#0e90b0",
        ],
    ),
    own(
        "coral",
        &[
            "#ff2e63", "#ff4f5a", "#ff6b4a", "#ff8a3c", "#ffa64a", "#ff7a8a", "#ff3e9a",
        ],
    ),
    own(
        "dusk",
        &[
            "#2a1a6e", "#5a2a9a", "#9a3aa8", "#d84a8a", "#ff6e6e", "#ff9e5e", "#ffd08a",
        ],
    ),
    own(
        "moss",
        &[
            "#3a7a1a", "#5a9a1e", "#80b828", "#a8d032", "#c8e03c", "#98c82a", "#60a020",
        ],
    ),
    own(
        "cobalt",
        &[
            "#1a2ad8", "#2a4aff", "#3a6aff", "#2a8aff", "#4a5aff", "#6a4aff", "#3a3af0",
        ],
    ),
    own(
        "rose",
        &[
            "#c2185b", "#e91e63", "#ff2e7e", "#ff5a9a", "#ff3ea8", "#e0409a", "#ff7ab8",
        ],
    ),
    own(
        "copper",
        &[
            "#a03a1a", "#c8521e", "#e06a2a", "#f0883a", "#f8a44a", "#e07a32", "#b84a22",
        ],
    ),
    own(
        "mint",
        &[
            "#0ab88a", "#12d8a0", "#2af0b8", "#5affd0", "#2ae0c8", "#12c0b0", "#0aa098",
        ],
    ),
    own(
        "fusion",
        &[
            "#3a0ca3", "#7209b7", "#b5179e", "#f72585", "#ff5d5d", "#ff9e00", "#ffd60a",
        ],
    ),
    own(
        "nebula",
        &[
            "#3b1c8a", "#6a2bd0", "#a04af0", "#5a7aff", "#2ac0ff", "#7af0e0", "#e8fffa",
        ],
    ),
    own(
        "sakura",
        &[
            "#ff4a9a", "#ff6ab0", "#ff8ac4", "#f07ae0", "#c07aff", "#9a6aff", "#ff7ab8",
        ],
    ),
    own(
        "citrus",
        &[
            "#ff5a1e", "#ff8a1e", "#ffb81e", "#ffe01e", "#d8f03a", "#9ae84a", "#5ad86a",
        ],
    ),
    own(
        "lava",
        &[
            "#5e0a0a", "#a01208", "#e02a08", "#ff5a0a", "#ff8e1e", "#ffc43a", "#fff08a",
        ],
    ),
    own(
        "peacock",
        &[
            "#0a3a8a", "#0a6aa8", "#0a9aa0", "#1ac48a", "#6ae05a", "#c8f04a", "#fff06a",
        ],
    ),
    own(
        "wine",
        &[
            "#6a0a3a", "#900e4a", "#b8145a", "#e0206a", "#ff3a7a", "#c81a62", "#8a0e4a",
        ],
    ),
    own(
        "steel",
        &[
            "#4a6a9a", "#5a82b8", "#6a9ad0", "#8ab4e4", "#a8ccf4", "#7aa4d8", "#5a84b8",
        ],
    ),
    own(
        "desert",
        &[
            "#c2622a", "#e07a2a", "#f09a3a", "#f0b84a", "#e0903a", "#c8502a", "#a03a2a",
        ],
    ),
    own(
        "ultraviolet",
        &[
            "#2a0a9a", "#4a14d0", "#7a1eff", "#a03aff", "#c85aff", "#8a2aff", "#5a1ae0",
        ],
    ),
    own(
        "lime",
        &[
            "#2a8a0a", "#4ab80e", "#7ae014", "#a8f83a", "#ccff6a", "#e6ffa0", "#f8ffdc",
        ],
    ),
    own(
        "twilight",
        &[
            "#0a1a5e", "#1a2a9a", "#3a3ad0", "#6a4af0", "#a05af0", "#e07ae0", "#ffb0d0",
        ],
    ),
    own(
        "opal",
        &[
            "#3ae8d8", "#4ab8ff", "#7a8aff", "#b07aff", "#ff7ad8", "#ff9a8a", "#ffd86a",
        ],
    ),
    own(
        "abyss",
        &[
            "#061a4a", "#0a2e7a", "#0e4aa8", "#0e7ac4", "#0ab0d0", "#3ae0d8", "#a0fff0",
        ],
    ),
    own(
        "sunrise",
        &[
            "#ff2a5a", "#ff5a3a", "#ff8a2a", "#ffb82a", "#ffe04a", "#ff9a3a", "#ff5a6a",
        ],
    ),
    own(
        "silver",
        &[
            "#4a4642", "#6e6a64", "#928e86", "#b6b2aa", "#d6d2ca", "#eeeae4", "#ffffff",
        ],
    ),
    own(
        "cyber",
        &[
            "#ff00d4", "#b400ff", "#4a2aff", "#00a8ff", "#00f5ff", "#00ff9a", "#e6ff00",
        ],
    ),
    own(
        "vintage",
        &[
            "#1a8a9a", "#2ab0a0", "#8ac86a", "#f0c84a", "#f08a3a", "#e0503a", "#c02a4a",
        ],
    ),
    own(
        "berry",
        &[
            "#3a0a5e", "#6a0e8a", "#a0189a", "#d82a8a", "#ff4a7a", "#ff7e8e", "#ffc0c0",
        ],
    ),
    own(
        "meadow",
        &[
            "#0a9a5a", "#2ac05a", "#7ae04a", "#c8f03a", "#ffe03a", "#ffb03a", "#ff7a3a",
        ],
    ),
    // Made by others; see docs/palette-credits.md
    from(
        "viridis",
        true,
        BIDS,
        &[
            "#440154", "#472d7b", "#3b528b", "#2c728e", "#21918c", "#27ad81", "#5cc863", "#aadc32",
            "#fde725",
        ],
    ),
    from(
        "magma",
        true,
        BIDS,
        &[
            "#000004", "#1d1147", "#51127c", "#832681", "#b73779", "#e55064", "#fb8761", "#fec287",
            "#fcfdbf",
        ],
    ),
    from(
        "inferno",
        true,
        BIDS,
        &[
            "#000004", "#210c4a", "#57106e", "#8a226a", "#bc3754", "#e35933", "#f98c0a", "#f9c932",
            "#fcffa4",
        ],
    ),
    from(
        "plasma",
        true,
        BIDS,
        &[
            "#0d0887", "#4c02a1", "#7e03a8", "#aa2395", "#cc4778", "#e56b5d", "#f89441", "#fdc328",
            "#f0f921",
        ],
    ),
    from(
        "cubehelix",
        true,
        CUBEHELIX,
        &[
            "#000000", "#1b1d3b", "#16534c", "#437731", "#a07949", "#d483a7", "#c7b3ed", "#cae7f0",
            "#ffffff",
        ],
    ),
    from(
        "cividis",
        true,
        CIVIDIS,
        &[
            "#00224e", "#1a386f", "#434e6c", "#61656f", "#7d7c78", "#9a9376", "#bbad6d", "#ddc858",
            "#fee838",
        ],
    ),
    from(
        "turbo",
        true,
        TURBO,
        &[
            "#30123b", "#466be3", "#28bceb", "#32f298", "#a4fc3c", "#ecd13a", "#fb8122", "#d23105",
            "#7a0403",
        ],
    ),
    from(
        "thermal",
        true,
        CMOCEAN,
        &[
            "#042333", "#19337c", "#563b9c", "#83508f", "#b15f82", "#de7065", "#f99242", "#f9c441",
            "#e8fa5b",
        ],
    ),
    from(
        "haline",
        true,
        CMOCEAN,
        &[
            "#2a186c", "#2034a2", "#0f5b90", "#297789", "#3c9387", "#4faf7e", "#78cb68", "#c1dd64",
            "#fdef9a",
        ],
    ),
    from(
        "solar",
        true,
        CMOCEAN,
        &[
            "#331418", "#5b2023", "#822d22", "#a04519", "#b66413", "#c78616", "#d4ab23", "#ddd236",
            "#e1fd4b",
        ],
    ),
    from(
        "phase",
        true,
        CMOCEAN,
        &[
            "#a8780d", "#cf5643", "#df2a93", "#c041e5", "#7d73f0", "#2e8fbe", "#0c987e", "#5a9423",
            "#a8780d",
        ],
    ),
    from(
        "dense",
        true,
        CMOCEAN,
        &[
            "#360e24", "#5a1851", "#6f2e85", "#784eb3", "#7871d5", "#7397e4", "#86b9e3", "#b1d6e3",
            "#e6f1f1",
        ],
    ),
    from(
        "matter",
        true,
        CMOCEAN,
        &[
            "#2f0f3e", "#591757", "#841c63", "#ac2a60", "#ce4356", "#e66a54", "#f29567", "#f9c187",
            "#feedb0",
        ],
    ),
    from(
        "batlow",
        true,
        CRAMERI,
        &[
            "#011959", "#114360", "#226061", "#4d734d", "#828231", "#be9035", "#f19d6b", "#fdb4b4",
            "#faccfa",
        ],
    ),
    from(
        "hawaii",
        true,
        CRAMERI,
        &[
            "#8a0079", "#9a3a57", "#a25643", "#a97234", "#b0962d", "#adc249", "#94e397", "#8debda",
            "#aee6fc",
        ],
    ),
    from(
        "imola",
        true,
        CRAMERI,
        &[
            "#1a33b3", "#2d58a0", "#2f7398", "#278997", "#20a095", "#2abb8f", "#71d27a", "#b8e768",
            "#ffff66",
        ],
    ),
    from(
        "lajolla",
        true,
        CRAMERI,
        &[
            "#191900", "#372411", "#67342a", "#a64644", "#d9604e", "#e58751", "#ecac54", "#f7d971",
            "#fffecb",
        ],
    ),
    from(
        "lipari",
        true,
        CRAMERI,
        &[
            "#031326", "#183e61", "#525b7a", "#785f72", "#a56267", "#d86e5e", "#e99973", "#e7c398",
            "#fdf5da",
        ],
    ),
    from(
        "tokyo",
        true,
        CRAMERI,
        &[
            "#1c0e34", "#512446", "#6c4750", "#715d52", "#747053", "#798b56", "#87b666", "#b8e8a1",
            "#effcdd",
        ],
    ),
    from(
        "nightfall",
        true,
        TOL,
        &[
            "#125a56", "#00767b", "#238f9d", "#42a7c6", "#60bce9", "#9dccef", "#c6dbed", "#dee6e7",
            "#eceada", "#f0e6b2", "#f9d576", "#ffb954", "#fd9a44", "#f57634", "#e94c1f", "#d11807",
            "#a01813",
        ],
    ),
    from(
        "tolsunset",
        true,
        TOL,
        &[
            "#364b9a", "#4a7bb7", "#6ea6cd", "#98cae1", "#c2e4ef", "#eaeccc", "#feda8b", "#fdb366",
            "#f67e4b", "#dd3d2d", "#a50026",
        ],
    ),
    from(
        "spectral",
        true,
        BREWER,
        &[
            "#9e0142", "#d53e4f", "#f46d43", "#fdae61", "#fee08b", "#ffffbf", "#e6f598", "#abdda4",
            "#66c2a5", "#3288bd", "#5e4fa2",
        ],
    ),
    from(
        "rdpu",
        true,
        BREWER,
        &[
            "#49006a", "#7a0177", "#ae017e", "#dd3497", "#f768a1", "#fa9fb5", "#fcc5c0", "#fde0dd",
            "#fff7f3",
        ],
    ),
    from(
        "ylgnbu",
        true,
        BREWER,
        &[
            "#081d58", "#253494", "#225ea8", "#1d91c0", "#41b6c4", "#7fcdbb", "#c7e9b4", "#edf8b1",
            "#ffffd9",
        ],
    ),
    from(
        "solarized",
        false,
        SOLARIZED,
        &[
            "#b58900", "#cb4b16", "#dc322f", "#d33682", "#6c71c4", "#268bd2", "#2aa198", "#859900",
        ],
    ),
    from(
        "nord",
        false,
        NORD,
        &[
            "#8fbcbb", "#88c0d0", "#81a1c1", "#5e81ac", "#bf616a", "#d08770", "#ebcb8b", "#a3be8c",
            "#b48ead",
        ],
    ),
    from(
        "dracula",
        false,
        DRACULA,
        &[
            "#8be9fd", "#50fa7b", "#ffb86c", "#ff79c6", "#bd93f9", "#ff5555", "#f1fa8c",
        ],
    ),
    from(
        "mocha",
        false,
        MOCHA,
        &[
            "#f5e0dc", "#f2cdcd", "#f5c2e7", "#cba6f7", "#f38ba8", "#eba0ac", "#fab387", "#f9e2af",
            "#a6e3a1", "#94e2d5", "#89dceb", "#74c7ec", "#89b4fa", "#b4befe",
        ],
    ),
    from(
        "rosepine",
        false,
        ROSEPINE,
        &[
            "#eb6f92", "#f6c177", "#ebbcba", "#31748f", "#9ccfd8", "#c4a7e7",
        ],
    ),
    from(
        "everforest",
        false,
        EVERFOREST,
        &[
            "#e67e80", "#e69875", "#dbbc7f", "#a7c080", "#83c092", "#7fbbb3", "#d699b6",
        ],
    ),
    from(
        "onedark",
        false,
        ONEDARK,
        &[
            "#56b6c2", "#61afef", "#c678dd", "#98c379", "#e06c75", "#d19a66", "#e5c07b", "#528bff",
        ],
    ),
    from(
        "bright",
        false,
        TOL,
        &[
            "#4477aa", "#ee6677", "#228833", "#ccbb44", "#66ccee", "#aa3377",
        ],
    ),
    from(
        "vibrant",
        false,
        TOL,
        &[
            "#ee7733", "#0077bb", "#33bbee", "#ee3377", "#cc3311", "#009988",
        ],
    ),
    from(
        "darktwo",
        false,
        BREWER,
        &[
            "#1b9e77", "#d95f02", "#7570b3", "#e7298a", "#66a61e", "#e6ab02", "#a6761d",
        ],
    ),
];

// --- Colour arithmetic ------------------------------------------------------------

/// `#rrggbb` as channels from 0 to 1; `None` unless it is one.
pub fn parse(hex: &str) -> Option<Rgb> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let ch = |i: usize| {
        u8::from_str_radix(&h[i..i + 2], 16)
            .ok()
            .map(|v| f64::from(v) / 255.0)
    };
    Some([ch(0)?, ch(2)?, ch(4)?])
}

/// The colour at `t` (0-1) along `cols`: blended between the two nearest
/// when `ordered`, otherwise the nearest whole colour. For a generator that
/// looks colours up often: [`Shared::colours`] once, then this.
pub fn along(cols: &[Rgb], t: f64, ordered: bool) -> Rgb {
    let n = cols.len();
    if n < 2 {
        return cols.first().copied().unwrap_or([0.0; 3]);
    }
    let x = t.clamp(0.0, 1.0) * (n - 1) as f64;
    if !ordered {
        return cols[(x.round_ties_even() as usize).min(n - 1)];
    }
    let i = (x as usize).min(n - 2);
    mix(cols[i], cols[i + 1], x - i as f64)
}

/// How light a colour looks, 0-1 (Rec. 709 weights on the stored values).
pub fn luma(c: Rgb) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// How colourful: the largest channel less the smallest, 0-1.
pub fn chroma(c: Rgb) -> f64 {
    max3(c) - c[0].min(c[1]).min(c[2])
}

fn max3(c: Rgb) -> f64 {
    c[0].max(c[1]).max(c[2])
}

/// `a` blended towards `b` by `t`.
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// Every channel times `k`.
pub fn scale(c: Rgb, k: f64) -> Rgb {
    c.map(|v| v * k)
}

/// The same hue and saturation with the largest channel at `v`: brighter
/// or darker, not paler. Black stays black.
pub fn with_value(c: Rgb, v: f64) -> Rgb {
    let m = max3(c);
    if m <= 0.0 { [0.0; 3] } else { scale(c, v / m) }
}

/// The same colour with its saturation times `k` (0: the grey of its
/// value; 1: as it is), the largest channel kept.
pub fn saturate(c: Rgb, k: f64) -> Rgb {
    let m = max3(c);
    c.map(|v| m + (v - m) * k)
}

/// The colour `c` with its lightness [`luma`] brought to `l` by scaling,
/// as far as the channels allow, then by mixing towards white.
pub fn with_luma(c: Rgb, l: f64) -> Rgb {
    let have = luma(c);
    if have <= 0.0 {
        return [l; 3];
    }
    let scaled = scale(c, l / have);
    let over = max3(scaled);
    if over <= 1.0 {
        return scaled;
    }
    // Brightest within range, then towards white for the rest.
    let top = scale(c, 1.0 / max3(c));
    let lt = luma(top);
    if lt >= 1.0 {
        return top;
    }
    mix(top, [1.0; 3], ((l - lt) / (1.0 - lt)).clamp(0.0, 1.0))
}

// --- What generators derive from a palette ----------------------------------------

impl Shared {
    /// The colours, channels from 0 to 1.
    ///
    /// # Panics
    ///
    /// If a colour is not `#rrggbb`; a test holds the library to that.
    pub fn colours(&self) -> Vec<Rgb> {
        self.stops
            .iter()
            .map(|c| parse(c).expect("a shared palette's colours are #rrggbb"))
            .collect()
    }

    /// The colour at `t` (0-1) along the palette: blended between the two
    /// nearest colours of an ordered palette, the nearest whole colour of
    /// an unordered one.
    pub fn at(&self, t: f64) -> Rgb {
        along(&self.colours(), t, self.ordered)
    }

    /// `n` colours spread over the palette from its first to its last: for
    /// an unordered palette its own colours, repeated in turn if `n` is
    /// larger than it has.
    pub fn spread(&self, n: usize) -> Vec<Rgb> {
        if !self.ordered {
            let cols = self.colours();
            return (0..n).map(|i| cols[i % cols.len()]).collect();
        }
        match n {
            0 => Vec::new(),
            1 => vec![self.at(0.5)],
            _ => (0..n).map(|i| self.at(i as f64 / (n - 1) as f64)).collect(),
        }
    }

    /// The colours from the darkest to the lightest.
    pub fn by_lightness(&self) -> Vec<Rgb> {
        let mut cols = self.colours();
        cols.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
        cols
    }

    /// A run from dark to light for heights and depths: an ordered
    /// palette from its first colour up to its lightest (where many turn
    /// back), an unordered one sorted by lightness; then that lightest
    /// colour blended `pale` of the way to white, as a top.
    pub fn ascent(&self, pale: f64) -> Vec<Rgb> {
        let mut run = if self.ordered {
            let cols = self.colours();
            let top = (0..cols.len())
                .max_by(|&a, &b| luma(cols[a]).total_cmp(&luma(cols[b])))
                .unwrap_or(0);
            cols[..=top].to_vec()
        } else {
            self.by_lightness()
        };
        let last = run[run.len() - 1];
        run.push(mix(last, [1.0; 3], pale));
        run
    }

    /// The `n` most colourful colours (fewer if it has fewer), the most
    /// colourful first; equals keep the palette's order.
    pub fn vivid(&self, n: usize) -> Vec<Rgb> {
        let mut cols = self.colours();
        cols.sort_by(|a, b| chroma(*b).total_cmp(&chroma(*a)));
        cols.truncate(n);
        cols
    }

    /// The `n` most colourful colours with their largest channel at full
    /// strength: the palette as light, for neon, lamps and glows. A grey
    /// palette stays grey.
    pub fn lights(&self, n: usize) -> Vec<Rgb> {
        self.vivid(n)
            .into_iter()
            .map(|c| with_value(c, 1.0))
            .collect()
    }

    /// The colours, each at least as bright as `v` (its largest channel
    /// raised to `v` where it is lower, hue and saturation kept): a
    /// palette's dark colours turned into light that shows on black.
    pub fn bright(&self, v: f64) -> Vec<Rgb> {
        self.colours()
            .into_iter()
            .map(|c| if max3(c) < v { with_value(c, v) } else { c })
            .collect()
    }

    /// The average of the colours.
    pub fn mean(&self) -> Rgb {
        let cols = self.colours();
        let n = cols.len() as f64;
        std::array::from_fn(|k| cols.iter().map(|c| c[k]).sum::<f64>() / n)
    }

    /// The colour that leans most into the palette's own hue among its
    /// darker half: what its shadows and night look like.
    pub fn deep(&self) -> Rgb {
        let cols = self.by_lightness();
        let half = &cols[..cols.len().div_ceil(2)];
        half.iter()
            .copied()
            .max_by(|a, b| saturation(*a).total_cmp(&saturation(*b)))
            .unwrap_or([0.0; 3])
    }

    /// A near-black tinted with the palette: [`Shared::deep`] with its
    /// largest channel at `level` (0.03-0.15 is night).
    pub fn night(&self, level: f64) -> Rgb {
        with_value(self.deep(), level)
    }

    /// A dark colour of the palette's own hue: [`Shared::deep`] with its
    /// saturation times `sat` and its largest channel at `v`. Stone,
    /// asphalt and walls at night.
    pub fn shade(&self, v: f64, sat: f64) -> Rgb {
        with_value(saturate(self.deep(), sat), v)
    }

    /// As [`Shared::shade`], at lightness `l` (see [`luma`]) instead of a
    /// value: a yellow and a blue shade come out equally dark.
    pub fn dark(&self, l: f64, sat: f64) -> Rgb {
        with_luma(saturate(self.deep(), sat), l)
    }

    /// A neutral of lightness `l` (see [`luma`]) tinted towards the
    /// palette's average by `tint` (0: grey; 1: the average's own
    /// saturation). Light ones are paper, metal, a key light; dark ones
    /// stone and asphalt.
    pub fn neutral(&self, l: f64, tint: f64) -> Rgb {
        let cast = saturate(self.mean(), tint);
        with_luma(cast, l)
    }
}

/// HSV saturation, 0-1.
pub fn saturation(c: Rgb) -> f64 {
    let m = max3(c);
    if m <= 0.0 { 0.0 } else { chroma(c) / m }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{flow, metropolis, neon, planet, relief, studio, synth, tangle, topo, trip};

    /// Every generator's own palette names.
    fn own_names() -> Vec<&'static str> {
        let mut all: Vec<&str> = Vec::new();
        all.extend(synth::Palette::ALL.map(synth::Palette::name));
        all.extend(trip::Palette::ALL.iter().map(|p| p.name()));
        all.push(trip::Colours::Random.name());
        all.extend(neon::Palette::ALL.iter().map(|p| p.name()));
        all.extend(flow::Palette::ALL.iter().map(|p| p.name()));
        all.extend(topo::Palette::ALL.iter().map(|p| p.name()));
        all.extend(metropolis::Palette::ALL.iter().map(|p| p.name()));
        all.extend(relief::Palette::ALL.iter().map(|p| p.name()));
        all.extend(tangle::Palette::ALL.iter().map(|p| p.name()));
        all.extend(planet::own_palette_names());
        for set in studio::SETS {
            all.extend(set.palettes.iter().map(|p| p.name));
        }
        all
    }

    #[test]
    fn names_are_unique_lowercase_words_and_no_generator_has_them() {
        let own = own_names();
        for (i, p) in SHARED.iter().enumerate() {
            assert!(
                !p.name.is_empty() && p.name.bytes().all(|b| b.is_ascii_lowercase()),
                "{:?}",
                p.name
            );
            assert!(
                SHARED[..i].iter().all(|q| q.name != p.name),
                "{} twice",
                p.name
            );
            assert!(!own.contains(&p.name), "{} is a generator's own", p.name);
            assert_eq!(shared(p.name), Some(p));
        }
        assert_eq!(shared("ember"), None);
    }

    #[test]
    fn every_colour_parses_and_the_count_is_in_range() {
        for p in SHARED {
            assert!((3..=32).contains(&p.stops.len()), "{}", p.name);
            for c in p.stops {
                assert!(parse(c).is_some(), "{}: {c}", p.name);
            }
        }
        assert_eq!(parse("#ff8000"), Some([1.0, 128.0 / 255.0, 0.0]));
        assert_eq!(parse("ff8000"), None);
        assert_eq!(parse("#ff80zz"), None);
    }

    #[test]
    fn along_an_ordered_palette_the_colours_blend() {
        let p = shared("dusk").unwrap();
        let cols = p.colours();
        assert_eq!(p.at(0.0), cols[0]);
        assert_eq!(p.at(1.0), cols[6]);
        assert_eq!(p.at(0.5), cols[3]);
        let between = p.at(1.0 / 12.0);
        assert_eq!(between, mix(cols[0], cols[1], 0.5));
        assert_eq!(p.spread(7), cols);
        assert_eq!(p.spread(1), vec![cols[3]]);
    }

    #[test]
    fn an_unordered_palette_gives_whole_colours() {
        let p = Shared {
            ordered: false,
            ..*shared("cyber").unwrap()
        };
        let cols = p.colours();
        assert_eq!(p.at(1.0 / 12.0), cols[0]);
        assert_eq!(p.at(0.15), cols[1]);
        assert_eq!(p.spread(9)[7..], cols[..2]);
    }

    #[test]
    fn derived_colours_keep_their_place() {
        for p in SHARED {
            let night = p.night(0.08);
            assert!((night.iter().copied().fold(0.0, f64::max) - 0.08).abs() < 1e-12);
            let light = p.neutral(0.85, 0.3);
            assert!((luma(light) - 0.85).abs() < 1e-9, "{}", p.name);
            assert!(light.iter().all(|v| (0.0..=1.0).contains(v)));
            let dark = p.neutral(0.05, 0.5);
            assert!((luma(dark) - 0.05).abs() < 1e-9, "{}", p.name);
            let by = p.by_lightness();
            assert!(by.windows(2).all(|w| luma(w[0]) <= luma(w[1])));
            assert_eq!(p.vivid(3).len(), 3);
            let ascent = p.ascent(0.5);
            assert!(ascent.len() >= 2);
            assert!(luma(ascent[ascent.len() - 1]) >= luma(ascent[ascent.len() - 2]));
            assert!(chroma(p.vivid(1)[0]) >= chroma(p.mean()));
        }
    }
}
