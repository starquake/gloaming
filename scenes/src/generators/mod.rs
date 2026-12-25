//! The generators the applications offer.
//!
//! Adding one takes a new module here with a [`Kind`] (rendering from stored
//! settings) and a line in [`kinds`]; each application adds the generator's
//! controls. The gallery and the editor build their tiles, menus and
//! rendering from that list; they know nothing else about a generator.

pub mod common;
pub mod flow;
pub mod metropolis;
pub mod neon;
pub mod planet;
pub mod relief;
pub mod studio;
pub mod synth;
pub mod tangle;
pub mod topo;
pub mod trip;

use crate::presets::Preset;
use crate::render::Job;
use gloaming_core::finish::{self, Finish};
use serde_json::Value;
use std::collections::BTreeMap;

/// A list of names a random pick chooses from: the themes, the palettes.
#[derive(Debug)]
pub struct Options {
    /// The field of the generator's settings it fills.
    pub key: &'static str,
    /// Heading of the list in the Surprise Me settings: "Palettes".
    pub title: &'static str,
    /// The values the settings store, in the generator's order.
    pub names: Vec<&'static str>,
    /// What to call them, in the same order; empty: the names with a
    /// capital.
    pub titles: Vec<&'static str>,
}

impl Options {
    /// "Gas Giant" for "gas", "Ridges" for "ridges".
    pub fn title_of(&self, name: &str) -> String {
        self.names
            .iter()
            .position(|n| *n == name)
            .and_then(|i| self.titles.get(i))
            .map_or_else(|| common::title_case(name), |t| (*t).to_owned())
    }
}

/// Which names a random pick may use, per [`Options::key`]. A missing or
/// empty list allows all of them.
pub type Allowed = BTreeMap<String, Vec<String>>;

/// Settings, width, height and seed to the scene of a day cycle.
pub type CycleScene = fn(&Value, u32, u32, i64) -> gloaming_core::cycle::Scene;

/// The older setting that only listed finishes by name; each counts as
/// its usual amount.
pub const FINISH: &str = "finish";

/// The setting with the amount of one finish laid over a generator's
/// picture: `finish_bokeh` and so on; 0 or absent is none.
pub fn finish_key(finish: Finish) -> String {
    format!("{FINISH}_{}", finish.name())
}

/// The finishes `settings` ask for, each with its amount, whether they
/// suit the generator or not ([`Kind::finishes_of`] knows).
fn finishes(settings: &Value) -> Vec<(Finish, f64)> {
    let named: Vec<&str> = settings
        .get(FINISH)
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |list| {
            list.iter().filter_map(Value::as_str).collect()
        });
    Finish::ALL
        .into_iter()
        .filter_map(|f| {
            let amount = settings
                .get(finish_key(f))
                .and_then(Value::as_f64)
                .unwrap_or(if named.contains(&f.name()) { 1.0 } else { 0.0 })
                .clamp(0.0, finish::MOST);
            (amount > 0.0).then_some((f, amount))
        })
        .collect()
}

/// `to` with the finishes of `from`: a generator's own settings do not
/// hold them, and reading and writing those drops them.
pub fn keep_finishes(from: &Value, mut to: Value) -> Value {
    if let Some(map) = to.as_object_mut() {
        for (finish, amount) in finishes(from) {
            map.insert(finish_key(finish), Value::from(amount));
        }
    }
    to
}

/// A generator without its controls: everything that works from stored
/// settings alone. The background service renders through this, with no
/// window open; the controls use the same functions, so both make the same
/// picture from the same settings.
#[derive(Debug)]
pub struct Kind {
    /// Stable name, used in file names and to store presets.
    pub id: &'static str,
    /// Name in the gallery's menu and the editor's title.
    pub title: &'static str,
    /// The render function for these settings. It runs on a worker thread.
    /// Asked for a draft, it gives the same scene quickly at about that
    /// width.
    pub render: fn(&Value) -> Job,
    /// The finishes that suit its pictures, for the editors and the command
    /// line; any other in the settings is ignored. One the generator draws
    /// itself (the haze of a city, which knows what is far) is not among
    /// them.
    pub finishes: &'static [Finish],
    /// File name (without extension) for a picture.
    pub file_stem: fn(&Value, i64) -> String,
    /// What to call a picture: "Synthwave City 7".
    pub label: fn(&Value, i64) -> String,
    /// The scene for a day cycle, for generators that have a time of day.
    pub cycle_scene: Option<CycleScene>,
    /// The same settings at another hour of the day, for generators that
    /// have a time of day. A generator with this but no `cycle_scene` follows
    /// the clock with live pictures only.
    pub at_hour: Option<fn(&Value, f64) -> Value>,
    /// Whether the scene with these settings and seed has a time of day: a
    /// generator may have one while some of its scenes do not (a sun).
    pub timed: fn(&Value, i64) -> bool,
    /// Built-in presets.
    pub favourites: fn() -> Vec<Preset>,
    /// What a random pick chooses between.
    pub options: fn() -> Vec<Options>,
    /// Settings for a random pick: `base` with a choice from every list of
    /// options, within what is allowed. `roll(n)` gives a number below `n`.
    pub random: fn(&Value, &Allowed, &mut dyn FnMut(usize) -> usize) -> Value,
}

impl Kind {
    /// The finishes `settings` ask for that this generator has, each with
    /// its amount.
    pub fn finishes_of(&self, settings: &Value) -> Vec<(Finish, f64)> {
        let mut set = finishes(settings);
        set.retain(|(f, _)| self.finishes.contains(f));
        set
    }

    /// `settings` with exactly these finishes, and none of the older list.
    /// An amount of 0 is left out.
    pub fn with_finishes(&self, mut settings: Value, set: &[(Finish, f64)]) -> Value {
        if settings.is_null() {
            settings = Value::Object(serde_json::Map::new());
        }
        if let Some(map) = settings.as_object_mut() {
            map.remove(FINISH);
            for finish in Finish::ALL {
                map.remove(&finish_key(finish));
            }
            for &(finish, amount) in set {
                if amount > 0.0 && self.finishes.contains(&finish) {
                    map.insert(finish_key(finish), Value::from(amount));
                }
            }
        }
        settings
    }

    /// `--finish` as the command line gives it: comma-separated names, each
    /// with an amount if wanted (`bokeh=0.5,bloom`).
    ///
    /// # Errors
    ///
    /// What is not a finish of this generator, or not an amount.
    pub fn parse_finishes(&self, text: &str) -> Result<Vec<(Finish, f64)>, String> {
        let names: Vec<&str> = self.finishes.iter().map(|f| f.name()).collect();
        let mut set: Vec<(Finish, f64)> = Vec::new();
        for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (name, amount) = part.split_once('=').unwrap_or((part, "1"));
            let name = name.trim();
            let Some(finish) =
                Finish::from_name(name).filter(|finish| self.finishes.contains(finish))
            else {
                return Err(format!(
                    "{} has no finish {name}; it has {}",
                    self.title,
                    names.join(", ")
                ));
            };
            let amount = match amount.trim().parse::<f64>() {
                Ok(n) if (0.0..=finish::MOST).contains(&n) => n,
                _ => {
                    return Err(format!(
                        "the amount of {name} is a number from 0 to {}, not {amount}",
                        finish::MOST
                    ));
                }
            };
            set.retain(|(f, _)| *f != finish);
            set.push((finish, amount));
        }
        Ok(set)
    }

    /// The render function for these settings, with the finishes they ask
    /// for laid over the picture.
    pub fn job(&self, settings: &Value) -> Job {
        let job = (self.render)(settings);
        let set = self.finishes_of(settings);
        if set.is_empty() {
            return job;
        }
        std::sync::Arc::new(move |width, height, seed, draft, cancel| {
            let img = job(width, height, seed, draft, cancel)?;
            Ok(finish::apply(img, &set, cancel)?)
        })
    }

    /// Whether this scene changes with the hour, so following the clock
    /// (live pictures or a day cycle) makes sense for it.
    pub fn has_time_of_day(&self, settings: &Value, seed: i64) -> bool {
        self.at_hour.is_some() && (self.timed)(settings, seed)
    }
}

/// Every generator, in the gallery's order.
pub fn kinds() -> [&'static Kind; 9 + studio::KINDS.len()] {
    let own = [
        &synth::KIND,
        &trip::KIND,
        &neon::KIND,
        &planet::KIND,
        &flow::KIND,
        &topo::KIND,
        &metropolis::KIND,
        &relief::KIND,
        &tangle::KIND,
    ];
    std::array::from_fn(|n| {
        own.get(n)
            .copied()
            .unwrap_or_else(|| &studio::KINDS[n - own.len()])
    })
}

/// The settings of the generator called `id` with every field there, as
/// it stores them; unlike a generator's `read`, which takes the defaults
/// for settings it cannot read, this says what is wrong with them. For
/// settings a person wrote by hand.
///
/// # Errors
///
/// What a setting holds that it should not ("invalid type: floating
/// point `8.5`, expected u32"), or that there is no such generator. It
/// does not name the setting: check after each one changed to know which.
pub fn strict(id: &str, settings: &Value) -> Result<Value, String> {
    fn as_stored<S>(settings: &Value) -> Result<Value, String>
    where
        S: serde::de::DeserializeOwned + serde::Serialize,
    {
        let read: S = serde_json::from_value(settings.clone()).map_err(|e| e.to_string())?;
        serde_json::to_value(read).map_err(|e| e.to_string())
    }
    match id {
        "synth" => as_stored::<synth::Settings>(settings),
        "trip" => as_stored::<trip::Settings>(settings),
        "neon" => as_stored::<neon::Settings>(settings),
        "planet" => as_stored::<planet::Settings>(settings),
        "flow" => as_stored::<flow::Settings>(settings),
        "topo" => as_stored::<topo::Settings>(settings),
        "metropolis" => as_stored::<metropolis::Settings>(settings),
        "relief" => as_stored::<relief::Settings>(settings),
        "tangle" => as_stored::<tangle::Settings>(settings),
        _ => match gloaming_core::studio::set(id) {
            Some(set) => studio::strict(set, settings).map(|s| studio::write(&s)),
            None => Err(format!("no generator {id}")),
        },
    }
}

/// "Synthwave or Planet": the titles of `kinds`, joined for a sentence.
pub fn titles(kinds: &[&Kind]) -> String {
    let titles: Vec<&str> = kinds.iter().map(|k| k.title).collect();
    match titles.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// The generators that have a time of day.
pub fn timed() -> Vec<&'static Kind> {
    kinds()
        .into_iter()
        .filter(|k| k.at_hour.is_some())
        .collect()
}

/// The generator with [`Kind::id`] `id`.
pub fn kind(id: &str) -> Option<&'static Kind> {
    kinds().into_iter().find(|k| k.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_reads_every_generator_and_says_what_is_wrong() {
        let empty = Value::Object(serde_json::Map::new());
        for kind in kinds() {
            // Nothing stored is the generator's usual scene, with every
            // field a built-in wallpaper has.
            let usual = strict(kind.id, &empty).unwrap();
            let preset = &(kind.favourites)()[0].settings;
            let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
            assert_eq!(keys(&usual), keys(preset), "{}", kind.id);
            assert_eq!(&strict(kind.id, preset).unwrap(), preset, "{}", kind.id);
        }
        let wrong = serde_json::json!({"district": "harbour", "sunrise": 8.5});
        assert!(strict("metropolis", &wrong).is_err());
        assert!(strict("nope", &empty).is_err());
    }

    #[test]
    fn titles_read_as_a_sentence() {
        assert_eq!(titles(&[]), "");
        assert_eq!(titles(&[&synth::KIND]), "Synthwave");
        assert_eq!(
            titles(&[&synth::KIND, &planet::KIND]),
            "Synthwave or Planet"
        );
        assert_eq!(
            titles(&kinds()[..9]),
            "Synthwave, Trip, Neon, Planet, Flow, Topo, Metropolis, Relief or Tangle"
        );
        assert_eq!(titles(&timed()), "Synthwave, Planet or Metropolis");
    }

    #[test]
    fn a_day_cycle_comes_with_a_time_of_day() {
        for kind in kinds() {
            // A time of day for live pictures is needed for a day cycle.
            assert!(
                kind.cycle_scene.is_none() || kind.at_hour.is_some(),
                "{}",
                kind.id
            );
        }
    }

    #[test]
    fn built_in_favourites_have_unique_names_and_render_from_their_settings() {
        for kind in kinds() {
            let favourites = (kind.favourites)();
            let mut names: Vec<&str> = favourites.iter().map(|p| p.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), favourites.len(), "{}: names repeat", kind.id);
            for preset in &favourites {
                let image = kind.job(&preset.settings)(
                    96,
                    54,
                    preset.seed,
                    None,
                    &gloaming_core::Cancel::NEVER,
                )
                .unwrap_or_else(|_| panic!("{} {}", kind.id, preset.name));
                assert_eq!(gloaming_core::pil::size(&image), (96, 54));
            }
        }
    }

    #[test]
    fn only_the_finishes_that_suit_a_generator_count() {
        let all = serde_json::json!({
            "finish": ["bloom"], "finish_bokeh": 0.5, "finish_lens": 9.0,
            "finish_haze": 1.0, "finish_retro": 0.0,
        });
        // Too much is brought within range, and 0 is none.
        assert_eq!(
            neon::KIND.finishes_of(&all),
            [
                (Finish::Bloom, 1.0),
                (Finish::Bokeh, 0.5),
                (Finish::Lens, finish::MOST)
            ]
        );
        assert_eq!(planet::KIND.finishes_of(&all), [(Finish::Bloom, 1.0)]);
        assert_eq!(trip::KIND.finishes_of(&all), []);
        for kind in kinds() {
            assert!(!kind.finishes.is_empty(), "{}", kind.id);
            // Stored and read again, they are the same.
            let set: Vec<_> = kind.finishes.iter().map(|&f| (f, 0.5)).collect();
            let stored = kind.with_finishes(all.clone(), &set);
            let mut read = kind.finishes_of(&stored);
            read.sort_by_key(|(f, _)| kind.finishes.iter().position(|k| k == f));
            assert_eq!(read, set, "{}", kind.id);
            // None leaves the settings as if there never were any.
            assert_eq!(kind.with_finishes(all.clone(), &[]), serde_json::json!({}));
        }
    }

    #[test]
    fn finishes_are_read_from_a_list() {
        let neon = &neon::KIND;
        assert_eq!(
            neon.parse_finishes(" bokeh=0.5, bloom,,bokeh=2"),
            Ok(vec![(Finish::Bloom, 1.0), (Finish::Bokeh, 2.0)])
        );
        assert_eq!(neon.parse_finishes(""), Ok(Vec::new()));
        for wrong in ["fog", "haze", "bloom=3", "bloom=nan", "bloom=much"] {
            assert!(neon.parse_finishes(wrong).is_err(), "{wrong}");
        }
    }
}
