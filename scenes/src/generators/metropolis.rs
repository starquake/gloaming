//! Metropolis: settings, presets and rendering for `gloaming_core::metropolis`.

use super::common::{Clock, palette_title, shared_palette, title_case, with_shared};
use super::{Allowed, Kind, Options};
use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::finish::Finish;
use gloaming_core::metropolis::{
    self, District, Fx, FxAmounts, FxSet, GLOW, HEIGHT, LIGHTS, Palette, Params, Style,
};
use gloaming_core::pil::Grain;
use gloaming_core::{background, cycle};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// What the controls hold; also the format of a preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// One of the generator's own palettes or a shared one, by name; empty
    /// or unknown: the seed picks.
    pub palette: String,
    /// A [`Style`] name; an unknown or empty one is classic, as are the
    /// settings saved before there was another.
    pub style: String,
    /// A [`District`] name; an unknown or empty one is downtown.
    pub district: String,
    /// How tall the towers are, as a share of the usual, 0.5-1.6.
    pub height: f64,
    /// How many windows are lit, 0.1-1.
    pub lights: f64,
    /// Strength of the glow, 0-1.5.
    pub glow: f64,
    /// All that drives, sails and flies: cars in the streets and over
    /// them, boats, helicopters and airships. One setting, because between
    /// the tallest towers the streets are out of sight and the cars in
    /// them alone would change nothing.
    pub traffic: bool,
    /// The hyperloop and its trains.
    pub hyperloop: bool,
    /// The extras that are on, by [`Fx::name`], each as its name or, with
    /// another amount than the usual, as `rain=0.5`; unknown names are
    /// ignored. An editor may give an amount as a setting of its own
    /// instead, `fx_rain` and so on (see [`read`]).
    pub fx: Vec<String>,
    /// Off is the classic night with every light on, not any hour.
    #[serde(flatten)]
    pub clock: Clock,
}

impl Default for Settings {
    fn default() -> Self {
        let p = Params::default();
        Settings {
            palette: String::new(),
            style: p.style.name().to_owned(),
            district: p.district.name().to_owned(),
            height: p.height_scale,
            lights: p.lights,
            glow: p.glow,
            traffic: p.traffic,
            hyperloop: p.hyperloop,
            fx: Vec::new(),
            clock: Clock::default(),
        }
    }
}

impl Settings {
    /// The style set.
    pub fn style(&self) -> Style {
        Style::from_name(&self.style).unwrap_or_default()
    }

    /// What a name says besides the seed: the style and the district, each
    /// only when it is not the usual one.
    fn parts(&self) -> impl Iterator<Item = &'static str> {
        let (style, district) = (self.style(), self.district());
        let style = (style != Style::default()).then(|| style.name());
        let district = (district != District::default()).then(|| district.name());
        style.into_iter().chain(district)
    }

    /// "metropolis", "metropolis-harbour", "metropolis-cyberpunk-harbour":
    /// what the name of a file starts with.
    pub fn stem(&self) -> String {
        self.parts()
            .fold("metropolis".to_owned(), |name, part| name + "-" + part)
    }

    /// The district set.
    pub fn district(&self) -> District {
        District::from_name(&self.district).unwrap_or_default()
    }

    /// The extras that are on.
    pub fn fx(&self) -> FxSet {
        let amounts = self.fx_amounts();
        Fx::ALL
            .into_iter()
            .filter(|f| amounts[*f as usize] > 0.0)
            .fold(FxSet::NONE, FxSet::with)
    }

    /// How much of every extra, in the order of [`Fx::ALL`]: 0 for one
    /// that is off, 1 for the usual strength.
    pub fn fx_amounts(&self) -> FxAmounts {
        let mut amounts = [0.0; Fx::ALL.len()];
        for entry in &self.fx {
            let (name, amount) = entry.split_once('=').unwrap_or((entry, "1"));
            if let (Some(fx), Ok(amount)) =
                (Fx::from_name(name.trim()), amount.trim().parse::<f64>())
                && amount.is_finite()
            {
                amounts[fx as usize] = amount.clamp(0.0, metropolis::FX_MOST);
            }
        }
        amounts
    }

    /// These settings with this much of every extra.
    #[must_use]
    pub fn with_fx_amounts(self, amounts: FxAmounts) -> Settings {
        Settings {
            fx: fx_entries(amounts),
            ..self
        }
    }

    /// The generator's parameters for a picture of this size and seed.
    /// Values out of range are brought within it.
    pub fn params(&self, width: u32, height: u32, seed: i64) -> Params {
        Params {
            width,
            height,
            seed,
            palette: Palette::from_name(&self.palette),
            shared: shared_palette(&self.palette, Palette::from_name(&self.palette).is_some()),
            style: self.style(),
            district: self.district(),
            height_scale: self.height.clamp(HEIGHT.0, HEIGHT.1),
            lights: self.lights.clamp(LIGHTS.0, LIGHTS.1),
            glow: self.glow.clamp(GLOW.0, GLOW.1),
            traffic: self.traffic,
            flying: self.traffic,
            hyperloop: self.hyperloop,
            fx: self.fx(),
            fx_amount: self.fx_amounts(),
            hour: self.clock.hour(),
            daylight: self.clock.daylight(),
            grain: Grain::Random,
        }
    }
}

/// What the editors say about the style.
pub const STYLE_HINT: &str = "Clean dark glass, or worn towers under signs, holograms and smog";

/// What the editors call an extra: "Chromatic Aberration".
pub fn fx_title(fx: Fx) -> String {
    palette_title(fx.name())
}

/// What an extra does, for the editors.
pub fn fx_description(fx: Fx) -> &'static str {
    match fx {
        Fx::Rain => "Rain in the air; wet streets and water mirror the lights",
        Fx::Haze => "The far city fades into lit air",
        Fx::Bokeh => "Out of focus above and below, where lights turn into soft discs",
        Fx::Searchlights => "Beams of light from some roofs",
        Fx::Lens => "Streaks across the brightest lights",
        Fx::Aberration => "Colour fringes that grow towards the sides",
    }
}

/// The settings stored in `settings`; the defaults for what is missing,
/// and for all of it if it cannot be read.
///
/// An amount given as a setting of its own (`fx_rain`, as the sliders of
/// an editor do) counts over what the list of extras says.
pub fn read(settings: &Value) -> Settings {
    let s: Settings = serde_json::from_value(settings.clone()).unwrap_or_default();
    let mut amounts = s.fx_amounts();
    let mut any = false;
    for fx in Fx::ALL {
        if let Some(amount) = settings.get(fx_key(fx)).and_then(Value::as_f64) {
            amounts[fx as usize] = amount.clamp(0.0, metropolis::FX_MOST);
            any = true;
        }
    }
    if any { s.with_fx_amounts(amounts) } else { s }
}

/// The setting an editor's slider for the amount of an extra has.
pub fn fx_key(fx: Fx) -> String {
    format!("fx_{}", fx.name())
}

/// The list of extras for these amounts: `rain`, or `rain=0.50` for
/// another amount than the usual; nothing for an extra that is off.
pub fn fx_entries(amounts: FxAmounts) -> Vec<String> {
    Fx::ALL
        .into_iter()
        .filter_map(|fx| match amounts[fx as usize] {
            a if a <= 0.0 => None,
            a if (a - 1.0).abs() < 0.005 => Some(fx.name().to_owned()),
            a => Some(format!("{}={a:.2}", fx.name())),
        })
        .collect()
}

/// `--fx` as the command line gives it: comma-separated names, each with
/// an amount if wanted (`rain=0.5,lens`), or `all`.
///
/// # Errors
///
/// The parts that are not an extra or not an amount from 0 to 2.
pub fn parse_fx(text: &str) -> Result<Vec<String>, Vec<String>> {
    let mut amounts = [0.0; Fx::ALL.len()];
    let mut wrong = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if part == "all" {
            amounts = [1.0; Fx::ALL.len()];
            continue;
        }
        let (name, amount) = part.split_once('=').unwrap_or((part, "1"));
        match (Fx::from_name(name.trim()), amount.trim().parse::<f64>()) {
            (Some(fx), Ok(a)) if (0.0..=metropolis::FX_MOST).contains(&a) => {
                amounts[fx as usize] = a;
            }
            _ => wrong.push(part.to_owned()),
        }
    }
    if wrong.is_empty() {
        Ok(fx_entries(amounts))
    } else {
        Err(wrong)
    }
}

/// The settings as JSON, for a preset or `background.json`.
///
/// # Panics
///
/// Only if `serde_json` could not represent the settings; they are plain
/// strings, numbers and a switch, so it cannot happen.
pub fn write(settings: &Settings) -> Value {
    serde_json::to_value(settings).expect("plain settings always convert to JSON")
}

/// The generator, for the gallery, the editor and the background service.
pub static KIND: Kind = Kind {
    id: "metropolis",
    title: "Metropolis",
    render: job,
    // The city draws its own haze, bokeh and lens.
    finishes: &[Finish::Bloom, Finish::Retro],
    file_stem,
    label,
    cycle_scene: Some(cycle_scene),
    at_hour: Some(at_hour),
    timed: |_, _| true,
    favourites,
    options,
    random,
};

/// "metropolis-5"; with another style than classic or another district than
/// downtown "metropolis-cyberpunk-harbour-5"; with `-fx` when an extra is on and `-h16.50`
/// when an hour is set.
pub fn file_stem(settings: &Value, seed: i64) -> String {
    let s = read(settings);
    let hour = match s.clock.hour() {
        Some(hour) => format!("-h{hour:05.2}").replace(".00", ""),
        None => String::new(),
    };
    let fx = if s.fx().is_empty() { "" } else { "-fx" };
    format!("{}{fx}-{seed}{hour}", s.stem())
}

/// The scene as set, whatever the hour: every frame sets its own. The sun
/// times are the ones under Time of Day, also when the hour is off.
pub fn cycle_scene(settings: &Value, width: u32, height: u32, seed: i64) -> cycle::Scene {
    let s = read(settings);
    cycle::Scene::Metropolis(Params {
        hour: None,
        daylight: s.clock.sun_times(),
        ..s.params(width, height, seed)
    })
}

fn at_hour(settings: &Value, hour: f64) -> Value {
    let s = read(settings);
    super::keep_finishes(
        settings,
        write(&Settings {
            clock: s.clock.at(hour),
            ..s
        }),
    )
}

/// "Metropolis 5"; with another style than classic or another district than
/// downtown "Metropolis Cyberpunk Harbour 5".
pub fn label(settings: &Value, seed: i64) -> String {
    let name = read(settings)
        .parts()
        .fold("Metropolis".to_owned(), |name, part| {
            name + " " + &title_case(part)
        });
    format!("{name} {seed}")
}

fn job(settings: &Value) -> Job {
    let settings = read(settings);
    Arc::new(move |width, height, seed, draft, cancel| {
        let params = settings.params(width, height, seed);
        let (img, _) = match draft {
            Some(draft) => metropolis::render_draft(&params, draft, cancel)?,
            None => metropolis::render(&params, cancel)?,
        };
        Ok(img)
    })
}

fn options() -> Vec<Options> {
    vec![
        Options {
            key: "palette",
            title: "Palettes",
            names: palette_names(),
            titles: Vec::new(),
        },
        Options {
            key: "style",
            title: "Styles",
            names: Style::ALL.iter().map(|s| s.name()).collect(),
            titles: Vec::new(),
        },
        Options {
            key: "district",
            title: "Districts",
            names: District::ALL.iter().map(|d| d.name()).collect(),
            titles: Vec::new(),
        },
    ]
}

/// The palettes, own and shared, by name.
pub fn palette_names() -> Vec<&'static str> {
    with_shared(Palette::ALL.iter().map(|p| p.name()))
}

/// A palette, a style and a district from the ticked ones. With no palette
/// ticked any palette, own or shared; with no style or no district ticked
/// it stays as it is set, like the rest.
pub fn random(base: &Value, allowed: &Allowed, roll: &mut dyn FnMut(usize) -> usize) -> Value {
    let mut s = read(base);
    for group in options() {
        let list = allowed.get(group.key).map_or(&[][..], Vec::as_slice);
        if group.key == "palette" {
            s.palette = background::choose(&group.names, list, roll)
                .unwrap_or_default()
                .into();
        } else if let Some(name) = (!list.is_empty())
            .then(|| background::choose(&group.names, list, roll))
            .flatten()
        {
            match group.key {
                "style" => s.style = name.into(),
                _ => s.district = name.into(),
            }
        }
    }
    write(&s)
}

/// Picks from a contact sheet: district, palette and seed, the rest at
/// the defaults.
pub const FAVOURITES: [(&str, &str, i64); 16] = [
    ("downtown", "neon", 4),
    ("downtown", "ember", 1),
    ("downtown", "ice", 9),
    ("downtown", "sunset", 12),
    ("highrise", "neon", 2),
    ("highrise", "toxic", 6),
    ("highrise", "mono", 3),
    ("highrise", "sunset", 8),
    ("harbour", "ice", 5),
    ("harbour", "neon", 3),
    ("harbour", "ember", 11),
    ("harbour", "toxic", 7),
    // In shared palettes (docs/palettes.md).
    ("downtown", "cyber", 4),
    ("highrise", "fusion", 2),
    ("harbour", "abyss", 5),
    ("downtown", "ultraviolet", 9),
];

/// More picks, with extras on: a name, district, palette, seed and the
/// extras.
pub const WITH_EXTRAS: [(&str, &str, &str, i64, &[&str]); 4] = [
    (
        "Downtown Rain",
        "downtown",
        "neon",
        7,
        &["rain", "haze", "lens", "chromatic-aberration"],
    ),
    (
        "Downtown Bokeh",
        "downtown",
        "ice",
        4,
        &["bokeh", "lens", "chromatic-aberration"],
    ),
    (
        "Highrise Haze",
        "highrise",
        "sunset",
        3,
        &["haze", "searchlights", "bokeh"],
    ),
    (
        "Harbour Rain",
        "harbour",
        "ember",
        3,
        &["rain", "bokeh", "lens", "chromatic-aberration"],
    ),
];

/// Picks in the cyberpunk style: district, palette, seed, how many windows
/// are lit and the extras.
pub const CYBERPUNK: [(&str, &str, i64, f64, &[&str]); 6] = [
    ("downtown", "neon", 4, 0.55, &[]),
    ("downtown", "ember", 4, 0.55, &["haze=0.50"]),
    ("harbour", "ice", 5, 0.55, &[]),
    ("highrise", "sunset", 3, 0.65, &["rain=0.60"]),
    ("harbour", "abyss", 3, 0.55, &["haze=0.40"]),
    ("downtown", "mono", 12, 0.55, &[]),
];

/// Every one is named after its district ("Harbour Ice 5", "Cyberpunk
/// Harbour Ice 5"), so that none shares a name with a wallpaper of another
/// generator.
fn favourites() -> Vec<Preset> {
    let plain = FAVOURITES
        .into_iter()
        .map(|(district, palette, seed)| Preset {
            name: format!("{} {} {seed}", title_case(district), title_case(palette)),
            seed,
            settings: write(&Settings {
                district: district.to_owned(),
                palette: palette.to_owned(),
                ..Settings::default()
            }),
        });
    let extras = WITH_EXTRAS
        .into_iter()
        .map(|(name, district, palette, seed, fx)| Preset {
            name: format!("{name} {seed}"),
            seed,
            settings: write(&Settings {
                district: district.to_owned(),
                palette: palette.to_owned(),
                fx: fx.iter().map(|f| (*f).to_owned()).collect(),
                ..Settings::default()
            }),
        });
    let cyberpunk = CYBERPUNK
        .into_iter()
        .map(|(district, palette, seed, lights, fx)| Preset {
            name: format!(
                "Cyberpunk {} {} {seed}",
                title_case(district),
                title_case(palette)
            ),
            seed,
            settings: write(&Settings {
                style: Style::Cyberpunk.name().to_owned(),
                lights,
                district: district.to_owned(),
                palette: palette.to_owned(),
                fx: fx.iter().map(|f| (*f).to_owned()).collect(),
                ..Settings::default()
            }),
        });
    plain.chain(extras).chain(cyberpunk).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_out_of_range_are_brought_within_it() {
        let s = read(&serde_json::json!({"height": 9.0, "lights": 0.0, "glow": -1.0}));
        let p = s.params(1920, 540, 1);
        assert_eq!(
            (p.height_scale, p.lights, p.glow),
            (HEIGHT.1, LIGHTS.0, GLOW.0)
        );
    }

    #[test]
    fn the_favourites_show_every_palette_and_district() {
        let list = favourites();
        assert_eq!(list.len(), 26);
        for palette in Palette::ALL {
            assert!(
                list.iter()
                    .any(|f| read(&f.settings).palette == palette.name()),
                "{}",
                palette.name()
            );
        }
        for district in District::ALL {
            let n = list
                .iter()
                .filter(|f| read(&f.settings).district() == *district)
                .count();
            // Four each in own palettes, the four in shared ones, the four
            // with extras and the six in the cyberpunk style.
            let want = match district {
                District::Downtown => 11,
                District::Highrise => 7,
                District::Harbour => 8,
            };
            assert_eq!(n, want, "{}", district.name());
        }
        let mut names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), list.len(), "two favourites share a name");
    }

    #[test]
    fn no_favourite_shares_its_name_with_another_generator() {
        let mine = favourites();
        for kind in crate::generators::kinds() {
            if kind.id == KIND.id {
                continue;
            }
            for other in (kind.favourites)() {
                assert!(
                    mine.iter().all(|f| f.name != other.name),
                    "{} is also a {} wallpaper",
                    other.name,
                    kind.title
                );
            }
        }
    }

    #[test]
    fn a_random_pick_keeps_to_what_is_ticked() {
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["toxic".into()]);
        allowed.insert("district".into(), vec!["highrise".into(), "harbour".into()]);
        let first = read(&random(&Value::Null, &allowed, &mut |_| 0));
        let last = read(&random(&Value::Null, &allowed, &mut |n| n - 1));
        assert_eq!(first.palette, "toxic");
        assert_eq!(
            (first.district.as_str(), last.district.as_str()),
            ("highrise", "harbour")
        );
        // Nothing ticked: any palette, own or shared; the style and the
        // district stay.
        let base = serde_json::json!({
            "style": "cyberpunk", "district": "harbour", "palette": "ember"
        });
        let s = read(&random(&base, &Allowed::new(), &mut |_| 0));
        assert_eq!(
            (s.palette.as_str(), s.style(), s.district()),
            ("neon", Style::Cyberpunk, District::Harbour)
        );
        let mut styles = Allowed::new();
        styles.insert("style".into(), vec!["classic".into()]);
        let s = read(&random(&base, &styles, &mut |_| 0));
        assert_eq!(
            (s.style(), s.district()),
            (Style::Classic, District::Harbour)
        );
        let s = read(&random(&base, &Allowed::new(), &mut |n| n - 1));
        assert_eq!(s.palette, *palette_names().last().unwrap());
        // Ticked shared palettes.
        let mut allowed = Allowed::new();
        allowed.insert("palette".into(), vec!["toxic".into(), "lava".into()]);
        let s = read(&random(&base, &allowed, &mut |n| n - 1));
        assert_eq!(s.palette, "lava");
    }

    #[test]
    fn a_shared_palette_is_used_by_name() {
        let p = |name: &str| read(&serde_json::json!({ "palette": name })).params(64, 18, 1);
        let lagoon = p("lagoon");
        assert_eq!(
            (lagoon.palette, lagoon.shared.map(|s| s.name)),
            (None, Some("lagoon"))
        );
        let own = p("ice");
        assert_eq!(
            (own.palette.map(Palette::name), own.shared),
            (Some("ice"), None)
        );
        for unknown in ["", "nope"] {
            let s = p(unknown);
            assert_eq!((s.palette, s.shared), (None, None), "{unknown:?}");
        }
        assert_eq!(palette_names()[0], "neon");
        assert_eq!(
            palette_names().len(),
            Palette::ALL.len() + gloaming_core::palettes::SHARED.len()
        );
    }

    #[test]
    fn the_district_is_downtown_unless_another_is_named() {
        assert_eq!(Settings::default().district, "downtown");
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "district": name }));
            assert_eq!(s.params(64, 18, 1).district, District::Downtown, "{name:?}");
        }
        let s = read(&serde_json::json!({ "district": "harbour" }));
        assert_eq!(s.params(64, 18, 1).district, District::Harbour);
    }

    #[test]
    fn the_style_is_classic_unless_another_is_named() {
        assert_eq!(Settings::default().style, "classic");
        // Settings saved before there was another keep their picture.
        let old = serde_json::json!({ "district": "harbour", "palette": "ice" });
        assert_eq!(read(&old).params(64, 18, 1).style, Style::Classic);
        for name in ["", "bogus"] {
            let s = read(&serde_json::json!({ "style": name }));
            assert_eq!(s.params(64, 18, 1).style, Style::Classic, "{name:?}");
        }
        let s = read(&serde_json::json!({ "style": "cyberpunk" }));
        assert_eq!(s.params(64, 18, 1).style, Style::Cyberpunk);
    }

    #[test]
    fn it_has_a_time_of_day() {
        let set = write(&Settings::default());
        assert!(KIND.has_time_of_day(&set, 5));
        assert_eq!(file_stem(&set, 5), "metropolis-5");
        let later = at_hour(&set, 16.5);
        assert_eq!(file_stem(&later, 5), "metropolis-5-h16.50");
        assert_eq!(read(&later).params(64, 64, 5).hour, Some(16.5));
        // A day cycle sets the hour of every frame itself.
        let cycle::Scene::Metropolis(scene) = cycle_scene(&later, 640, 180, 5) else {
            panic!("not a city");
        };
        assert_eq!((scene.hour, scene.daylight), (None, None));
        // The built-in wallpapers are the classic night.
        for preset in favourites() {
            assert_eq!(read(&preset.settings).clock.hour(), None, "{}", preset.name);
        }
    }

    #[test]
    fn the_settings_are_kept() {
        for (district, style) in District::ALL.iter().zip(Style::ALL.iter().cycle()) {
            let s = Settings {
                style: style.name().to_owned(),
                district: district.name().to_owned(),
                palette: "ice".into(),
                traffic: false,
                hyperloop: false,
                ..Settings::default()
            };
            assert_eq!(read(&write(&s)), s);
        }
        // Settings saved before the hyperloop get it.
        let old = read(&serde_json::json!({ "palette": "neon", "traffic": false }));
        assert!(!old.traffic && old.hyperloop);
        // Nothing drives and nothing flies without the traffic.
        let p = old.params(64, 64, 1);
        assert!(!p.traffic && !p.flying);
        assert!(read(&serde_json::json!({ "palette": "neon" })).traffic);
    }

    #[test]
    fn the_extras_are_kept_and_show_in_the_file_name() {
        let s = read(&serde_json::json!({ "fx": ["rain", "bogus", "lens"] }));
        assert_eq!(s.fx(), FxSet::NONE.with(Fx::Rain).with(Fx::Lens));
        assert_eq!(s.params(64, 64, 1).fx, s.fx());
        assert_eq!(file_stem(&write(&s), 5), "metropolis-fx-5");
        let harbour = serde_json::json!({ "district": "harbour", "fx": ["haze"], "time_of_day": true, "hour": 6.5 });
        assert_eq!(file_stem(&harbour, 5), "metropolis-harbour-fx-5-h06.50");
        // An amount, in the list or as a slider's own setting, which counts
        // over the list; none of it switches the extra off.
        let some = read(
            &serde_json::json!({ "fx": ["rain=0.5", "lens"], "fx_lens": 0.0, "fx_haze": 2.0 }),
        );
        assert_eq!(some.fx, ["rain=0.50", "haze=2.00"]);
        assert_eq!(some.fx(), FxSet::NONE.with(Fx::Rain).with(Fx::Haze));
        assert_eq!(
            some.params(64, 64, 1).fx_amount,
            [0.5, 2.0, 0.0, 0.0, 0.0, 0.0]
        );
        assert_eq!(read(&write(&some)), some);
        assert_eq!(parse_fx("rain=0.5, lens").unwrap(), ["rain=0.50", "lens"]);
        assert_eq!(
            parse_fx("chromatic-aberration=1.5").unwrap(),
            ["chromatic-aberration=1.50"]
        );
        assert_eq!(parse_fx("all").unwrap().len(), Fx::ALL.len());
        assert_eq!(parse_fx("fog,rain=3").unwrap_err(), ["fog", "rain=3"]);
        // Settings saved before the extras have none, as do the plain
        // built-in wallpapers; every extra is in some built-in wallpaper.
        assert_eq!(
            read(&serde_json::json!({ "palette": "neon" })).fx,
            Vec::<String>::new()
        );
        let all = favourites();
        assert_eq!(
            all.iter()
                .filter(|f| !read(&f.settings).fx.is_empty())
                .count(),
            WITH_EXTRAS.len() + CYBERPUNK.iter().filter(|c| !c.4.is_empty()).count()
        );
        for fx in Fx::ALL {
            assert!(
                all.iter().any(|f| read(&f.settings).fx().contains(fx)),
                "{}",
                fx.name()
            );
            assert_ne!(fx_description(fx), "");
        }
        for (_, _, _, _, names) in WITH_EXTRAS {
            for name in names {
                assert!(Fx::from_name(name).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn another_style_or_district_shows_in_the_name() {
        let downtown = write(&Settings::default());
        assert_eq!(
            (file_stem(&downtown, 5), label(&downtown, 5)),
            ("metropolis-5".into(), "Metropolis 5".into())
        );
        let harbour = serde_json::json!({ "district": "harbour" });
        assert_eq!(
            (file_stem(&harbour, 5), label(&harbour, 5)),
            ("metropolis-harbour-5".into(), "Metropolis Harbour 5".into())
        );
        let cyber = serde_json::json!({ "style": "cyberpunk", "fx": ["rain"] });
        assert_eq!(
            (file_stem(&cyber, 5), label(&cyber, 5)),
            (
                "metropolis-cyberpunk-fx-5".into(),
                "Metropolis Cyberpunk 5".into()
            )
        );
        let both = serde_json::json!({ "style": "cyberpunk", "district": "harbour" });
        assert_eq!(
            (file_stem(&both, 5), label(&both, 5)),
            (
                "metropolis-cyberpunk-harbour-5".into(),
                "Metropolis Cyberpunk Harbour 5".into()
            )
        );
        // A day cycle has the same names.
        for settings in [&downtown, &harbour, &both] {
            let scene = cycle_scene(settings, 64, 18, 5);
            assert_eq!(cycle::Cycle::default_name(&scene), file_stem(settings, 5));
        }
    }
}
