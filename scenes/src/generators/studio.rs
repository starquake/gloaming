//! The generators of the studio (`gloaming_core::studio`): settings,
//! presets and rendering, for all of them at once.
//!
//! Each is described by a [`Set`]; here every one becomes a [`Kind`]. A
//! new one takes a line in `gloaming_core::studio::SETS`, one in
//! [`KINDS`], and its built-in wallpapers in [`FAVOURITES`].

use super::common::{shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::background;
use gloaming_core::finish::Finish;
use gloaming_core::pil::Grain;
use gloaming_core::studio::{self, Params, SETS, SLIDERS, Set, USUAL};
use serde_json::{Map, Value};
use std::sync::Arc;

/// What the controls hold. As a preset the style and the palette are
/// stored by name, and every slider under its own key.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Which generator they are for.
    pub set: &'static Set,
    /// One of the set's own palettes or a shared one, by name; empty or
    /// unknown: the seed picks.
    pub palette: String,
    /// A style by name; an unknown or empty one is the first.
    pub style: String,
    /// In the order of [`Set::sliders`].
    pub sliders: [f64; SLIDERS],
    /// Whether what [`Set::switch`] is about is there; stored only for the
    /// sets that have one.
    pub switch: bool,
}

impl Settings {
    /// What the controls hold when nothing is changed.
    pub fn usual(set: &'static Set) -> Settings {
        Settings {
            set,
            palette: String::new(),
            style: set.styles[0].name.to_owned(),
            sliders: [USUAL; SLIDERS],
            switch: true,
        }
    }

    /// The place of the style in [`Set::styles`].
    pub fn style(&self) -> usize {
        self.set.style(&self.style).unwrap_or(0)
    }

    /// The generator's parameters for a picture of this size and seed.
    /// Values out of range are brought within it.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        let palette = self.set.palette(&self.palette);
        Params {
            width,
            height,
            seed,
            palette,
            shared: shared_palette(&self.palette, palette.is_some()),
            style: self.style(),
            sliders: std::array::from_fn(|i| {
                let s = &self.set.sliders[i];
                self.sliders[i].clamp(s.min, s.max)
            }),
            switch: self.switch,
            grain: Grain::Random,
            ..Params::new(self.set)
        }
    }
}

/// The settings stored in `settings`, with the usual ones for what is
/// missing.
///
/// # Errors
///
/// What a setting holds that it should not.
pub fn strict(set: &'static Set, settings: &Value) -> Result<Settings, String> {
    let mut s = Settings::usual(set);
    if settings.is_null() {
        return Ok(s);
    }
    let map = settings
        .as_object()
        .ok_or_else(|| format!("invalid type: {settings}, expected settings"))?;
    for (key, into) in [("palette", &mut s.palette), ("style", &mut s.style)] {
        if let Some(v) = map.get(key) {
            v.as_str()
                .ok_or_else(|| format!("invalid type: {v}, expected a string"))?
                .clone_into(into);
        }
    }
    for (slider, into) in set.sliders.iter().zip(&mut s.sliders) {
        if let Some(v) = map.get(slider.key) {
            *into = v
                .as_f64()
                .ok_or_else(|| format!("invalid type: {v}, expected a number"))?;
        }
    }
    if let Some(v) = set.switch.and_then(|switch| map.get(switch.key)) {
        s.switch = v
            .as_bool()
            .ok_or_else(|| format!("invalid type: {v}, expected true or false"))?;
    }
    Ok(s)
}

/// The settings stored in `settings`; the usual ones for what is missing,
/// and for all of it if it cannot be read. A slider out of its range is
/// brought within it, so every editor shows the same.
pub fn read(set: &'static Set, settings: &Value) -> Settings {
    let mut s = strict(set, settings).unwrap_or_else(|_| Settings::usual(set));
    for (slider, value) in set.sliders.iter().zip(&mut s.sliders) {
        *value = value.clamp(slider.min, slider.max);
    }
    s
}

/// The settings as JSON, for a preset or `background.json`.
pub fn write(s: &Settings) -> Value {
    let mut map = Map::new();
    map.insert("palette".into(), s.palette.clone().into());
    map.insert("style".into(), s.style.clone().into());
    for (slider, value) in s.set.sliders.iter().zip(s.sliders) {
        map.insert(slider.key.into(), value.into());
    }
    if let Some(switch) = s.set.switch {
        map.insert(switch.key.into(), s.switch.into());
    }
    Value::Object(map)
}

/// "dunes-5"; with another style than the first "dunes-star-5".
fn file_stem(set: &'static Set, settings: &Value, seed: i64) -> String {
    match read(set, settings).style() {
        0 => format!("{}-{seed}", set.id),
        n => format!("{}-{}-{seed}", set.id, set.styles[n].name),
    }
}

/// "Dunes 5"; with another style than the first "Dunes Star 5".
fn label(set: &'static Set, settings: &Value, seed: i64) -> String {
    match read(set, settings).style() {
        0 => format!("{} {seed}", set.title),
        n => format!("{} {} {seed}", set.title, title_case(set.styles[n].name)),
    }
}

fn job(set: &'static Set, settings: &Value) -> Job {
    let settings = read(set, settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => studio::render_draft(&params, draft, cancel)?,
            None => studio::render(&params, cancel)?,
        };
        Ok(img)
    })
}

/// The palettes of a set, own and shared, by name.
pub fn palette_names(set: &'static Set) -> Vec<&'static str> {
    with_shared(set.palettes.iter().map(|p| p.name))
}

/// The styles of a set, by name.
pub fn style_names(set: &'static Set) -> Vec<&'static str> {
    set.styles.iter().map(|s| s.name).collect()
}

fn options(set: &'static Set) -> Vec<Options> {
    vec![
        Options {
            key: "palette",
            title: "Palettes",
            names: palette_names(set),
            titles: Vec::new(),
        },
        Options {
            key: "style",
            title: "Styles",
            names: style_names(set),
            titles: Vec::new(),
        },
    ]
}

/// A palette and a style from the ticked ones. With no palette ticked any
/// palette, own or shared; with no style ticked the style stays as it is
/// set, like the rest.
fn random(
    set: &'static Set,
    base: &Value,
    allowed: &Allowed,
    roll: &mut dyn FnMut(usize) -> usize,
) -> Value {
    let mut s = read(set, base);
    for group in options(set) {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        if group.key == "palette" {
            s.palette = background::choose(&group.names, list, roll)
                .unwrap_or_default()
                .into();
        } else if let Some(name) = (!list.is_empty())
            .then(|| background::choose(&group.names, list, roll))
            .flatten()
        {
            s.style = name.into();
        }
    }
    write(&s)
}

/// A style, a palette and a seed.
type Pick = (&'static str, &'static str, i64);

/// Picks from contact sheets, for each set in turn, the sliders at their
/// usual places.
pub const FAVOURITES: [[Pick; 8]; SETS.len()] = [
    // Dunes
    [
        ("erg", "sahara", 3),
        ("star", "moon", 7),
        ("moonlight", "moon", 3),
        ("monolith", "mars", 3),
        ("erg", "blush", 7),
        ("star", "ash", 5),
        ("monolith", "sahara", 7),
        ("star", "blush", 3),
    ],
    // Karst
    [
        ("river", "jade", 3),
        ("mesa", "canyon", 7),
        ("stacks", "storm", 7),
        ("floating", "peach", 3),
        ("river", "ink", 7),
        ("stacks", "peach", 3),
        ("floating", "jade", 7),
        ("mesa", "peach", 5),
    ],
    // Reliquary
    [
        ("gyroid", "ember", 3),
        ("honeycomb", "orchid", 7),
        ("diamond", "verdigris", 7),
        ("cubes", "bone", 7),
        ("gyroid", "glacier", 7),
        ("honeycomb", "ember", 5),
        ("diamond", "orchid", 3),
        ("cubes", "glacier", 3),
    ],
    // Bismuth
    [
        ("hopper", "oxide", 3),
        ("skyline", "petrol", 7),
        ("pyramids", "pewter", 7),
        ("pyrite", "gold", 7),
        ("hopper", "sunset", 7),
        ("skyline", "sunset", 3),
        ("pyramids", "petrol", 3),
        ("hopper", "petrol", 5),
    ],
    // Medusa
    [
        ("moon", "fathom", 3),
        ("nettle", "neon", 3),
        ("comb", "jade", 7),
        ("lantern", "pearl", 7),
        ("nettle", "amber", 7),
        ("moon", "neon", 7),
        ("lantern", "jade", 3),
        ("comb", "neon", 5),
    ],
    // Lanterns
    [
        ("sky", "paper", 3),
        ("water", "festival", 3),
        ("globes", "crimson", 3),
        ("fireflies", "reeds", 7),
        ("sky", "festival", 7),
        ("water", "paper", 7),
        ("globes", "frost", 7),
        ("sky", "crimson", 5),
    ],
    // Vault
    [
        ("servers", "ice", 3),
        ("archive", "terminal", 3),
        ("reactor", "phosphor", 7),
        ("blackout", "blacklight", 7),
        ("servers", "terminal", 7),
        ("archive", "alert", 7),
        ("reactor", "ice", 3),
        ("blackout", "ice", 5),
    ],
    // Habitat
    [
        ("fields", "spring", 3),
        ("city", "evening", 7),
        ("islands", "frost", 7),
        ("night", "bronze", 7),
        ("fields", "autumn", 7),
        ("islands", "evening", 3),
        ("city", "bronze", 3),
        ("night", "frost", 3),
    ],
    // Paradox
    [
        ("plaster", "terracotta", 3),
        ("night", "indigo", 7),
        ("garden", "chalk", 7),
        ("stone", "olive", 7),
        ("plaster", "sorbet", 7),
        ("garden", "terracotta", 5),
        ("stone", "indigo", 3),
        ("night", "terracotta", 3),
    ],
    // Orrery
    [
        ("orrery", "brass", 3),
        ("armillary", "verdigris", 7),
        ("movement", "rosegold", 7),
        ("engine", "midnight", 7),
        ("orrery", "platinum", 7),
        ("movement", "brass", 3),
        ("armillary", "platinum", 3),
        ("engine", "rosegold", 3),
    ],
    // Koi
    [
        ("koi", "jadepond", 3),
        ("moon", "ink", 7),
        ("lotus", "violetpond", 3),
        ("shoal", "turquoise", 5),
        ("koi", "ink", 7),
        ("lotus", "jadepond", 5),
        ("moon", "turquoise", 3),
        ("koi", "tea", 5),
    ],
    // Silk
    [
        ("satin", "crimson", 5),
        ("foil", "sapphire", 2),
        ("velvet", "emerald", 1),
        ("linen", "pearl", 2),
        ("satin", "champagne", 3),
        ("foil", "pearl", 7),
        ("velvet", "crimson", 2),
        ("satin", "emerald", 7),
    ],
    // Storm
    [
        ("supercell", "slate", 1),
        ("lightning", "bruise", 5),
        ("rainbow", "slate", 3),
        ("shelf", "goldbreak", 3),
        ("supercell", "greenish", 7),
        ("lightning", "greyday", 3),
        ("rainbow", "goldbreak", 7),
        ("supercell", "bruise", 3),
    ],
    // Meadow
    [
        ("poppies", "goldenhour", 4),
        ("daisies", "springgreen", 2),
        ("lavender", "heather", 6),
        ("wheat", "goldenhour", 5),
        ("daisies", "alpine", 3),
        ("poppies", "alpine", 7),
        ("lavender", "frostgrass", 3),
        ("poppies", "heather", 3),
    ],
    // Ice
    [
        ("lake", "baikal", 5),
        ("bubbles", "glacier", 2),
        ("frost", "dawn", 7),
        ("cave", "glacier", 3),
        ("lake", "dawn", 7),
        ("bubbles", "black", 1),
        ("cave", "baikal", 7),
        ("frost", "jade", 3),
    ],
    // Canyon
    [
        ("slot", "antelope", 3),
        ("gorge", "redrock", 5),
        ("marble", "bone", 3),
        ("flooded", "bluehour", 4),
        ("gorge", "antelope", 1),
        ("slot", "coralrock", 2),
        ("flooded", "redrock", 3),
        ("marble", "coralrock", 7),
    ],
    // Poster
    [
        ("bauhaus", "riso", 6),
        ("hills", "riso", 3),
        ("memphis", "night", 3),
        ("tiles", "mustard", 1),
        ("bauhaus", "mustard", 2),
        ("hills", "night", 2),
        ("tiles", "pastel", 3),
        ("memphis", "fluoro", 1),
    ],
    // Atoll
    [
        ("rings", "maldives", 1),
        ("floes", "arctic", 3),
        ("mangroves", "reefgreen", 1),
        ("sandbanks", "maldives", 5),
        ("rings", "lowsun", 3),
        ("mangroves", "stormsea", 3),
        ("rings", "reefgreen", 2),
        ("sandbanks", "arctic", 3),
    ],
    // Blossom
    [
        ("cherry", "bluesky", 1),
        ("maple", "autumnfire", 5),
        ("snow", "whitegrey", 8),
        ("magnolia", "nightbloom", 7),
        ("cherry", "peach", 5),
        ("maple", "peach", 3),
        ("cherry", "bluesky", 6),
        ("snow", "bluesky", 3),
    ],
    // Circuit
    [
        ("gold", "blackgold", 6),
        ("powered", "labblue", 4),
        ("classic", "boardgreen", 1),
        ("white", "labblue", 1),
        ("powered", "violetboard", 2),
        ("gold", "barecopper", 2),
        ("classic", "violetboard", 3),
        ("powered", "boardgreen", 3),
    ],
    // Cats
    [
        ("window", "tealight", 3),
        ("rooftops", "witchinghour", 7),
        ("asleep", "marmalade", 7),
        ("porcelain", "plum", 3),
        ("window", "plum", 7),
        ("rooftops", "tealight", 3),
        ("asleep", "catnip", 3),
        ("porcelain", "marmalade", 5),
    ],
    // Lasers
    [
        ("show", "argon", 3),
        ("table", "ruby", 7),
        ("corridor", "ruby", 3),
        ("overhead", "krypton", 3),
        ("show", "helium", 7),
        ("table", "argon", 3),
        ("corridor", "whitelight", 7),
        ("overhead", "argon", 7),
    ],
    // Cosmos
    [
        ("blackhole", "accretion", 3),
        ("galaxy", "bluegiant", 7),
        ("nebula", "hydrogen", 3),
        ("comet", "oxygen", 7),
        ("blackhole", "embers", 7),
        ("galaxy", "accretion", 3),
        ("nebula", "bluegiant", 7),
        ("nebula", "oxygen", 5),
    ],
    // Arcade
    [
        ("aisle", "tokens", 3),
        ("row", "attractmode", 7),
        ("alone", "boardwalk", 3),
        ("pinball", "tokens", 7),
        ("aisle", "highscore", 7),
        ("row", "laundromat", 3),
        ("alone", "attractmode", 7),
        ("pinball", "boardwalk", 3),
    ],
    // Outpost
    [
        ("base", "regolith", 3),
        ("lander", "rustworld", 7),
        ("rover", "rustworld", 3),
        ("listening", "farside", 7),
        ("base", "icemoon", 7),
        ("lander", "regolith", 3),
        ("rover", "sulphur", 7),
        ("listening", "sulphur", 3),
    ],
    // Voxels
    [
        ("hills", "overworld", 3),
        ("dungeon", "lavalevel", 7),
        ("swarm", "bonusstage", 3),
        ("highway", "bonusstage", 7),
        ("hills", "handheld", 7),
        ("dungeon", "icelevel", 3),
        ("swarm", "overworld", 7),
        ("highway", "overworld", 3),
    ],
    // Prompt
    [
        ("prompt", "greyscreen", 3),
        ("files", "bluescreen", 7),
        ("editor", "bluescreen", 3),
        ("setup", "teallabel", 7),
        ("prompt", "ambertube", 7),
        ("files", "fourcolours", 3),
        ("editor", "ambertube", 7),
        ("setup", "bluescreen", 3),
    ],
    // Terminal
    [
        ("tube", "greenscreen", 3),
        ("panes", "midnightshell", 7),
        ("rain", "tideshell", 3),
        ("paper", "greenscreen", 7),
        ("tube", "ambershell", 7),
        ("panes", "tideshell", 3),
        ("rain", "midnightshell", 7),
        ("paper", "whiteprint", 3),
    ],
    // Micro
    [
        ("desk", "beige", 3),
        ("luggable", "bakelite", 7),
        ("mainframe", "cleanroom", 3),
        ("wall", "synthroom", 7),
        ("desk", "basement", 7),
        ("luggable", "synthroom", 3),
        ("mainframe", "beige", 7),
        ("wall", "beige", 3),
    ],
    // Vacuum
    [
        ("carpet", "livingroom", 3),
        ("boards", "nursery", 7),
        ("trails", "nightshift", 3),
        ("lost", "livingroom", 7),
        ("carpet", "shag", 7),
        ("trails", "penthouse", 7),
        ("lost", "nursery", 3),
        ("boards", "shag", 3),
    ],
];

/// "Star Moon 7": the style, the palette and the seed.
fn favourites(n: usize) -> Vec<Preset> {
    FAVOURITES[n]
        .into_iter()
        .map(|(style, palette, seed)| Preset {
            name: format!("{} {} {seed}", title_case(style), title_case(palette)),
            seed,
            settings: write(&Settings {
                style: style.to_owned(),
                palette: palette.to_owned(),
                ..Settings::usual(SETS[n])
            }),
        })
        .collect()
}

/// The set at a place in [`SETS`] as a generator: a [`Kind`] holds plain
/// functions, so each set gets its own.
const fn kind<const N: usize>() -> Kind {
    Kind {
        id: SETS[N].id,
        title: SETS[N].title,
        render: |settings| job(SETS[N], settings),
        finishes: &[Finish::Bloom, Finish::Lens, Finish::Retro],
        file_stem: |settings, seed| file_stem(SETS[N], settings, seed),
        label: |settings, seed| label(SETS[N], settings, seed),
        cycle_scene: None,
        at_hour: None,
        timed: |_, _| false,
        favourites: || favourites(N),
        options: || options(SETS[N]),
        random: |base, allowed, roll| random(SETS[N], base, allowed, roll),
    }
}

/// Every set as a generator, in the order of [`SETS`].
pub static KINDS: [Kind; SETS.len()] = [
    kind::<0>(),
    kind::<1>(),
    kind::<2>(),
    kind::<3>(),
    kind::<4>(),
    kind::<5>(),
    kind::<6>(),
    kind::<7>(),
    kind::<8>(),
    kind::<9>(),
    kind::<10>(),
    kind::<11>(),
    kind::<12>(),
    kind::<13>(),
    kind::<14>(),
    kind::<15>(),
    kind::<16>(),
    kind::<17>(),
    kind::<18>(),
    kind::<19>(),
    kind::<20>(),
    kind::<21>(),
    kind::<22>(),
    kind::<23>(),
    kind::<24>(),
    kind::<25>(),
    kind::<26>(),
    kind::<27>(),
    kind::<28>(),
    kind::<29>(),
];

#[cfg(test)]
mod tests {
    use super::*;
    use gloaming_core::palettes::SHARED;
    use serde_json::json;

    #[test]
    fn every_set_is_a_generator_with_its_own_settings() {
        for (kind, set) in KINDS.iter().zip(SETS) {
            assert_eq!((kind.id, kind.title), (set.id, set.title));
            let usual = Settings::usual(set);
            assert_eq!(read(set, &Value::Null), usual);
            assert_eq!(read(set, &write(&usual)), usual);
            assert_eq!((kind.file_stem)(&Value::Null, 5), format!("{}-5", set.id));
            assert_eq!((kind.label)(&Value::Null, 5), format!("{} 5", set.title));
            let other = json!({ "style": set.styles[1].name });
            assert_eq!(
                (kind.file_stem)(&other, 5),
                format!("{}-{}-5", set.id, set.styles[1].name)
            );
            assert_eq!(
                (kind.label)(&other, 5),
                format!("{} {} 5", set.title, title_case(set.styles[1].name))
            );
        }
    }

    #[test]
    fn settings_out_of_range_are_brought_within_it() {
        for set in SETS {
            let [first, second, ..] = set.sliders;
            let s = read(set, &json!({ (first.key): 99.0, (second.key): -99.0 }));
            assert_eq!((s.sliders[0], s.sliders[1]), (first.max, second.min));
            let p = s.params(1920, 540, 1);
            assert_eq!((p.sliders[0], p.sliders[1]), (first.max, second.min));
        }
    }

    #[test]
    fn what_is_not_a_setting_is_refused_or_left_out() {
        let set = SETS[0];
        for wrong in [
            json!({ "palette": 3 }),
            json!({ "style": ["erg"] }),
            json!({ (set.sliders[0].key): "high" }),
            json!([]),
        ] {
            assert!(strict(set, &wrong).is_err(), "{wrong}");
            assert_eq!(read(set, &wrong), Settings::usual(set), "{wrong}");
        }
        let s = read(set, &json!({ "style": "bogus", "palette": "nope" }));
        let p = s.params(64, 18, 1);
        assert_eq!((p.style, p.palette, p.shared), (0, None, None));
    }

    #[test]
    fn a_switch_is_stored_for_the_sets_that_have_one() {
        for set in SETS {
            let usual = Settings::usual(set);
            let off = Settings {
                switch: false,
                ..usual.clone()
            };
            let Some(switch) = set.switch else {
                assert_eq!(write(&off), write(&usual), "{}", set.id);
                continue;
            };
            assert_eq!(write(&usual)[switch.key], json!(true));
            assert_eq!(write(&off)[switch.key], json!(false));
            assert_eq!(read(set, &write(&off)), off);
            assert!(!off.params(64, 18, 1).switch);
            // Scenes stored before there was one have it on.
            assert!(read(set, &json!({ "style": set.styles[1].name })).switch);
            assert!(strict(set, &json!({ (switch.key): "no" })).is_err());
        }
        for id in ["reliquary", "vault"] {
            assert_eq!(studio::set(id).unwrap().switch.unwrap().key, "person");
        }
    }

    #[test]
    fn palettes_are_the_sets_own_and_the_shared_ones() {
        for set in SETS {
            let names = palette_names(set);
            assert_eq!(names.len(), set.palettes.len() + SHARED.len());
            let p = |name: &str| read(set, &json!({ "palette": name })).params(64, 18, 1);
            let own = p(names[0]);
            assert_eq!((own.palette, own.shared), (Some(0), None));
            let lagoon = p("viridis");
            assert_eq!(
                (lagoon.palette, lagoon.shared.map(|s| s.name)),
                (None, Some("viridis"))
            );
        }
    }

    #[test]
    fn the_favourites_show_every_palette_and_style() {
        for (n, set) in SETS.into_iter().enumerate() {
            let list = favourites(n);
            for (style, palette, _) in FAVOURITES[n] {
                assert!(set.style(style).is_some(), "{}: {style}", set.id);
                assert!(set.palette(palette).is_some(), "{}: {palette}", set.id);
            }
            let shown = |key: &str, name: &str| list.iter().any(|f| f.settings[key] == name);
            for p in set.palettes {
                assert!(shown("palette", p.name), "{} {}", set.id, p.name);
            }
            for s in set.styles {
                assert!(shown("style", s.name), "{} {}", set.id, s.name);
            }
        }
    }

    #[test]
    fn a_random_pick_keeps_to_what_is_ticked() {
        let set = SETS[0];
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["mars".into()]);
        allowed.insert("style".into(), vec!["star".into(), "monolith".into()]);
        let first = read(set, &random(set, &Value::Null, &allowed, &mut |_| 0));
        let last = read(set, &random(set, &Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(first.palette, "mars");
        assert_eq!(
            (first.style.as_str(), last.style.as_str()),
            ("star", "monolith")
        );
        // Nothing ticked: any palette, own or shared; the style stays.
        let base = json!({ "style": "star", "palette": "mars", "haze": 0.5 });
        let s = read(set, &random(set, &base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names(set).last().unwrap());
        assert_eq!((s.style.as_str(), s.sliders[3]), ("star", 0.5));
    }
}
