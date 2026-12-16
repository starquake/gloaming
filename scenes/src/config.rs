//! What the background service is asked to do, and what it last did. Kept
//! in `~/.config/gloaming/background.json` (see `docs/background.md`).
//!
//! What goes on the desktop is decided by the gallery: the ticked tiles
//! take turns, in the gallery's order. The rules for clicking, ticking and
//! moving on are methods of [`Config`] that take the gallery's keys and a
//! way to turn a key into a scene, so they can be tested without GTK.

use crate::generators::{self, Allowed};
use crate::presets::Store;
use gloaming_core::background;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The key of the "Surprise Me" tile: a random scene each time it is its
/// turn.
pub const RANDOM: &str = "random";

/// A picture except for its size: the generator, its settings and the seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// The generator's [`generators::Kind::id`].
    pub generator: String,
    /// The generator's settings, as its presets store them.
    pub settings: serde_json::Value,
    /// The seed, which picks everything the settings leave open.
    pub seed: i64,
}

impl Scene {
    /// Whether the scene changes with the hour (see
    /// [`generators::Kind::has_time_of_day`]).
    pub fn has_time_of_day(&self) -> bool {
        generators::kind(&self.generator)
            .is_some_and(|kind| kind.has_time_of_day(&self.settings, self.seed))
    }

    /// "Synthwave City 7".
    pub fn label(&self) -> String {
        match generators::kind(&self.generator) {
            Some(kind) => (kind.label)(&self.settings, self.seed),
            None => self.generator.clone(),
        }
    }
}

/// What a random pick may use of one generator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RandomChoice {
    /// Whether a random pick may use the generator at all.
    pub enabled: bool,
    /// The names it may choose from, per list of options.
    pub allowed: Allowed,
}

impl Default for RandomChoice {
    fn default() -> Self {
        RandomChoice {
            enabled: true,
            allowed: Allowed::new(),
        }
    }
}

/// The Surprise Me choices, per generator id. A generator not listed may be
/// used, with everything.
pub type RandomChoices = BTreeMap<String, RandomChoice>;

/// The generators a random pick may use.
pub fn random_generators(random: &RandomChoices) -> Vec<&'static generators::Kind> {
    let enabled = |id: &str| random.get(id).is_none_or(|c| c.enabled);
    let some: Vec<_> = generators::kinds()
        .into_iter()
        .filter(|k| enabled(k.id))
        .collect();
    // With every generator switched off there would be no picture.
    if some.is_empty() {
        generators::kinds().to_vec()
    } else {
        some
    }
}

/// Files written before every pick had a tile say `null` here.
fn null_as_empty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Option::<String>::deserialize(d).map(Option::unwrap_or_default)
}

/// The scene on the desktop, and the tile it came from. It is kept when
/// only the screens or the hour change, so a new render shows the same
/// picture (also for Surprise Me).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    /// What to show.
    pub scene: Scene,
    /// The day it was made for, `2026-12-07`.
    pub day: String,
    /// The tile: a preset's key, or [`RANDOM`].
    #[serde(default, deserialize_with = "null_as_empty")]
    pub favourite: String,
}

/// The wallpaper Gloaming last set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    /// The picture, or the slideshow of a day cycle.
    pub file: PathBuf,
    /// Everything that decided it; the service compares this with what is
    /// wanted now.
    pub key: String,
    /// What to call it: "Synthwave City 7".
    pub label: String,
    /// Width of the picture in pixels (all screens together).
    pub width: u32,
    /// Height of the picture in pixels.
    pub height: u32,
    /// Minutes after midnight the picture shows, if it follows the clock.
    #[serde(default)]
    pub minutes: Option<u32>,
    /// A pre-rendered day cycle.
    #[serde(default)]
    pub cycle: bool,
    /// When it was made, in seconds since 1970.
    pub made: i64,
}

impl Shown {
    /// For GNOME's Background Apps list and the gallery:
    /// "Synthwave City 7, 16:30, 7680×2160".
    pub fn status_line(&self) -> String {
        let when = match self.minutes {
            _ if self.cycle => ", day cycle".to_owned(),
            Some(m) => format!(", {:02}:{:02}", m / 60, m % 60),
            None => String::new(),
        };
        format!("{}{when}, {}×{}", self.label, self.width, self.height)
    }
}

/// How the wallpaper goes with the clock (generators with a time of day).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Time {
    /// The hour the scene was made with.
    Fixed,
    /// A new picture every ten minutes.
    Live,
    /// A day cycle rendered in advance, played by GNOME.
    Cycle,
}

/// Turns a tile's key into the scene to show: a preset's, or a new random
/// one for [`RANDOM`]. `None` for a key that is not (or no longer) there.
pub type Resolve<'a> = dyn FnMut(&str) -> Option<Scene> + 'a;

/// Everything in `background.json`: what the service is asked to do and
/// what it last did.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // --- When to render ---
    /// Follow the clock (generators with a time of day only).
    pub time_of_day: bool,
    /// How: a day cycle rendered in advance, instead of a new picture every
    /// ten minutes.
    pub prerendered: bool,
    /// The next ticked tile after midnight.
    pub daily: bool,

    // --- What to render ---
    /// The Surprise Me choices.
    pub random: RandomChoices,
    /// The ticked tiles. They take turns in the gallery's order, whatever
    /// the order here.
    pub favourites: Vec<String>,

    // --- What happened so far ---
    /// Gloaming makes the wallpaper. Off until a tile is clicked, and again
    /// after Stop or when another wallpaper is chosen in GNOME's settings.
    pub managing: bool,
    /// Today's pick: the scene on the desktop and its tile.
    pub pick: Option<Pick>,
    /// Tomorrow's pick, made in the evening to build its day cycle ahead.
    pub next: Option<Pick>,
    /// The size being rendered for.
    pub size: Option<(u32, u32)>,
    /// The wallpaper last set.
    pub shown: Option<Shown>,
}

fn path() -> PathBuf {
    crate::paths::config_dir().join("background.json")
}

/// Settings written before the gallery had a "Show" mode instead of ticked
/// tiles: random mode becomes the Surprise Me tile, favourites mode keeps
/// its ticks, and one scene (which has no tile) ticks nothing.
fn migrate(value: &mut serde_json::Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let Some(mode) = object.remove("mode") else {
        return;
    };
    match mode.as_str() {
        Some("random") => {
            object.insert("favourites".into(), serde_json::json!([RANDOM]));
            if let Some(pick) = object.get_mut("pick").and_then(|p| p.as_object_mut()) {
                pick.insert("favourite".into(), RANDOM.into());
            }
        }
        Some("favourites") => (),
        _ => {
            object.insert("favourites".into(), serde_json::json!([]));
        }
    }
}

impl Config {
    /// The settings from `background.json`; the defaults if it is missing
    /// or cannot be read.
    pub fn load() -> Config {
        std::fs::read(path())
            .ok()
            .and_then(|data| Config::from_json(&data))
            .unwrap_or_default()
    }

    fn from_json(data: &[u8]) -> Option<Config> {
        let mut value: serde_json::Value = serde_json::from_slice(data).ok()?;
        migrate(&mut value);
        serde_json::from_value(value).ok()
    }

    /// Write `background.json`.
    ///
    /// # Errors
    ///
    /// If the folder or the file cannot be written.
    pub fn save(&self) -> std::io::Result<()> {
        let path = path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }

    /// How the wallpaper goes with the clock, from the two switches.
    pub fn time(&self) -> Time {
        match (self.time_of_day, self.prerendered) {
            (false, _) => Time::Fixed,
            (true, false) => Time::Live,
            (true, true) => Time::Cycle,
        }
    }

    /// Set the two switches for `time`.
    pub fn set_time(&mut self, time: Time) {
        self.time_of_day = time != Time::Fixed;
        self.prerendered = time == Time::Cycle;
    }

    /// The ticked tiles that are still there, in the gallery's order.
    pub fn ticked(&self, gallery: &[String]) -> Vec<String> {
        gallery
            .iter()
            .filter(|key| self.favourites.contains(key))
            .cloned()
            .collect()
    }

    /// Whether the tile `key` is ticked.
    pub fn is_ticked(&self, key: &str) -> bool {
        self.favourites.iter().any(|k| k == key)
    }

    /// Whether there is something to move on to: more than one tile
    /// ticked, Surprise Me, which is new every time, or a tile that was
    /// clicked without joining the ticked ones.
    pub fn rotates(&self, gallery: &[String]) -> bool {
        let ticked = self.ticked(gallery);
        let shown_apart = self
            .pick
            .as_ref()
            .is_some_and(|p| !ticked.contains(&p.favourite));
        ticked.len() > 1
            || ticked.iter().any(|k| k == RANDOM)
            || (!ticked.is_empty() && shown_apart)
    }

    /// Whether the choice between a fixed hour, live pictures and a day
    /// cycle changes anything: the wallpaper shown, one of the ticked ones
    /// or one Surprise Me may make has a time of day. With no wallpaper
    /// chosen yet it may still come to matter.
    pub fn time_applies(&self, presets: &[Favourite]) -> bool {
        let none_chosen = self.pick.is_none() && self.favourites.is_empty();
        let shown = self
            .pick
            .as_ref()
            .is_some_and(|p| p.scene.has_time_of_day());
        let ticked = presets
            .iter()
            .any(|f| self.is_ticked(&f.key) && f.scene.has_time_of_day());
        let surprise = self.is_ticked(RANDOM)
            && random_generators(&self.random)
                .iter()
                .any(|kind| kind.at_hour.is_some());
        none_chosen || shown || ticked || surprise
    }

    /// The tile on the desktop now, while Gloaming makes the wallpaper.
    pub fn showing(&self) -> Option<&str> {
        self.pick
            .as_ref()
            .filter(|_| self.managing)
            .map(|p| p.favourite.as_str())
    }

    /// A click on a tile: it becomes the wallpaper now. With fewer than two
    /// tiles ticked it becomes the only one ticked; with two or more the
    /// ticks stay as they are, so a click never undoes a set of ticks. An
    /// unticked tile is then shown without joining them: Next and the daily
    /// change go on with the ticked ones, from the first.
    pub fn show(&mut self, key: &str, scene: Scene, day: &str, gallery: &[String]) {
        if self.ticked(gallery).len() < 2 {
            self.favourites = vec![key.to_owned()];
        }
        self.managing = true;
        self.pick = Some(Pick {
            scene,
            day: day.to_owned(),
            favourite: key.to_owned(),
        });
        self.next = None;
    }

    /// A tile's tick box. Ticking adds it to the rotation without changing
    /// what is showing; the very first tick puts it on the desktop, since
    /// there is nothing else to show. Unticking the one that is showing
    /// moves on to the next ticked one; unticking the last stops.
    pub fn toggle(&mut self, key: &str, gallery: &[String], day: &str, resolve: &mut Resolve<'_>) {
        // Tomorrow's pick may not be tomorrow's any more.
        self.next = None;
        let ticked = self.ticked(gallery);
        if !self.is_ticked(key) {
            if ticked.is_empty() {
                if let Some(scene) = resolve(key) {
                    self.show(key, scene, day, gallery);
                }
            } else {
                self.favourites.push(key.to_owned());
            }
            return;
        }
        let after = background::next_favourite(&ticked, Some(key)).map(str::to_owned);
        self.favourites.retain(|k| k != key);
        if self.ticked(gallery).is_empty() {
            self.stop();
            return;
        }
        let showing = self.pick.as_ref().is_some_and(|p| p.favourite == key);
        if let (true, Some(after)) = (showing, after) {
            self.pick = resolve(&after).map(|scene| Pick {
                scene,
                day: day.to_owned(),
                favourite: after,
            });
        }
    }

    /// "Next": the ticked tile after the one showing, now. With only
    /// Surprise Me ticked, a new surprise.
    pub fn next(&mut self, gallery: &[String], day: &str, resolve: &mut Resolve<'_>) {
        let ticked = self.ticked(gallery);
        let last = self.pick.as_ref().map(|p| p.favourite.as_str());
        let Some(key) = background::next_favourite(&ticked, last).map(str::to_owned) else {
            return;
        };
        if let Some(scene) = resolve(&key) {
            self.pick = Some(Pick {
                scene,
                day: day.to_owned(),
                favourite: key,
            });
            self.next = None;
        }
    }

    /// "Stop": Gloaming no longer makes the wallpaper, and nothing is
    /// ticked. The picture on the desktop stays there.
    pub fn stop(&mut self) {
        self.favourites.clear();
        self.managing = false;
        self.pick = None;
        self.next = None;
    }

    /// The scene to show on `day`, making a new pick when one is due: there
    /// is none, its tile was deleted, or it is a new day and the picks
    /// change daily with something to change to. A tile that was clicked
    /// without being ticked stays until then. (Unticking the tile showing
    /// moves on in [`Config::toggle`].) A preset's pick
    /// takes the preset as it is now, so an edit reaches the desktop.
    pub fn ensure_pick(
        &mut self,
        gallery: &[String],
        day: &str,
        resolve: &mut Resolve<'_>,
    ) -> Option<Pick> {
        let ticked = self.ticked(gallery);
        if ticked.is_empty() {
            self.pick = None;
            self.next = None;
            return None;
        }
        let daily = self.daily && self.rotates(gallery);
        let last = self.pick.as_ref().map(|p| p.favourite.clone());
        let current = self.pick.take().filter(|p| gallery.contains(&p.favourite));
        let due = background::pick_is_due(current.as_ref().map(|p| p.day.as_str()), day, daily);
        let mut pick = if due {
            // Tomorrow's pick was made in the evening, with its day cycle.
            let ahead = self
                .next
                .take()
                .filter(|next| next.day == day && ticked.contains(&next.favourite));
            ahead.or_else(|| {
                let key = background::next_favourite(&ticked, last.as_deref())?.to_owned();
                Some(Pick {
                    scene: resolve(&key)?,
                    day: day.to_owned(),
                    favourite: key,
                })
            })
        } else {
            // Today's pick from now on, also when it stays because there was
            // nothing to change to: ticking a second tile later today does
            // not change the wallpaper.
            current.map(|p| Pick {
                day: day.to_owned(),
                ..p
            })
        };
        if let Some(pick) = pick.as_mut().filter(|p| p.favourite != RANDOM)
            && let Some(scene) = resolve(&pick.favourite)
        {
            pick.scene = scene;
        }
        self.pick.clone_from(&pick);
        pick
    }

    /// Tomorrow's pick: the tile after today's. `None` when the picks do
    /// not change daily or there is nothing to change to.
    pub fn pick_ahead(
        &self,
        gallery: &[String],
        tomorrow: &str,
        resolve: &mut Resolve<'_>,
    ) -> Option<Pick> {
        if !(self.daily && self.rotates(gallery)) {
            return None;
        }
        let ticked = self.ticked(gallery);
        let last = self.pick.as_ref().map(|p| p.favourite.as_str());
        let key = background::next_favourite(&ticked, last)?.to_owned();
        Some(Pick {
            scene: resolve(&key)?,
            day: tomorrow.to_owned(),
            favourite: key,
        })
    }
}

/// A preset as a tile of the gallery.
#[derive(Clone, Debug)]
pub struct Favourite {
    /// `synth/builtin/City 7` or `synth/own/My Scene`.
    pub key: String,
    /// The preset's name, shown on the tile.
    pub name: String,
    /// One of the user's own, which can be overwritten and deleted.
    pub own: bool,
    /// What it shows.
    pub scene: Scene,
}

/// The key of a preset tile.
pub fn preset_key(generator: &str, own: bool, name: &str) -> String {
    let part = if own { "own" } else { "builtin" };
    format!("{generator}/{part}/{name}")
}

/// The generator and name of one of the user's own presets, from its key.
pub fn own_preset(key: &str) -> Option<(&str, &str)> {
    let mut parts = key.splitn(3, '/');
    let (generator, part, name) = (parts.next()?, parts.next()?, parts.next()?);
    (part == "own").then_some((generator, name))
}

/// Every preset there is, in the gallery's order: the built-in ones of all
/// generators, then the user's own.
pub fn presets() -> Vec<Favourite> {
    let store = Store::load();
    let mut list = Vec::new();
    for own in [false, true] {
        for kind in generators::kinds() {
            let presets = if own {
                store.for_generator(kind.id).to_vec()
            } else {
                (kind.favourites)()
            };
            list.extend(presets.into_iter().map(|preset| Favourite {
                key: preset_key(kind.id, own, &preset.name),
                name: preset.name,
                own,
                scene: Scene {
                    generator: kind.id.to_owned(),
                    settings: preset.settings,
                    seed: preset.seed,
                },
            }));
        }
    }
    list
}

/// The keys of every tile, in order: Surprise Me, then the presets.
pub fn gallery(presets: &[Favourite]) -> Vec<String> {
    std::iter::once(RANDOM.to_owned())
        .chain(presets.iter().map(|f| f.key.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown() -> Shown {
        Shown {
            file: PathBuf::from("/d/x.png"),
            key: String::new(),
            label: "Synthwave City 7".into(),
            width: 7680,
            height: 2160,
            minutes: Some(16 * 60 + 30),
            cycle: false,
            made: 0,
        }
    }

    fn scene(generator: &str, seed: i64) -> Scene {
        Scene {
            generator: generator.into(),
            settings: serde_json::json!({}),
            seed,
        }
    }

    const A: &str = "synth/builtin/A";
    const B: &str = "synth/builtin/B";
    const C: &str = "synth/own/C";

    fn gallery() -> Vec<String> {
        [RANDOM, A, B, C].map(String::from).to_vec()
    }

    /// Presets resolve to a scene with a seed of their own; every random
    /// pick has a new seed, counting up from 100.
    fn resolver() -> impl FnMut(&str) -> Option<Scene> {
        let mut surprises = 100;
        move |key| match key {
            RANDOM => {
                surprises += 1;
                Some(scene("neon", surprises))
            }
            A => Some(scene("synth", 1)),
            B => Some(scene("synth", 2)),
            C => Some(scene("synth", 3)),
            _ => None,
        }
    }

    fn showing(cfg: &Config) -> (Option<&str>, Vec<String>) {
        (cfg.showing(), cfg.ticked(&gallery()))
    }

    #[test]
    fn status_lines() {
        assert_eq!(shown().status_line(), "Synthwave City 7, 16:30, 7680×2160");
        let cycle = Shown {
            cycle: true,
            minutes: None,
            ..shown()
        };
        assert_eq!(
            cycle.status_line(),
            "Synthwave City 7, day cycle, 7680×2160"
        );
        let still = Shown {
            minutes: None,
            ..shown()
        };
        assert_eq!(still.status_line(), "Synthwave City 7, 7680×2160");
    }

    #[test]
    fn an_old_or_empty_file_gives_the_defaults() {
        let c = Config::from_json(b"{}").unwrap();
        assert_eq!(c, Config::default());
        assert!(!c.managing);
        // Fields of older versions are ignored.
        let c = Config::from_json(br#"{"later": 1, "on_screens": false, "on_change": true}"#);
        assert_eq!(c, Some(Config::default()));
    }

    #[test]
    fn the_old_modes_become_ticks() {
        let old = br#"{
            "mode": "random", "managing": true, "favourites": ["synth/builtin/City 7"],
            "scene": {"generator": "synth", "settings": {}, "seed": 7},
            "pick": {"scene": {"generator": "neon", "settings": {}, "seed": 5},
                     "day": "2026-12-06", "mode": "random", "favourite": null}
        }"#;
        let c = Config::from_json(old).unwrap();
        assert_eq!(c.favourites, [RANDOM]);
        assert_eq!(c.pick.unwrap().favourite, RANDOM);
        assert!(c.managing);

        let old = br#"{"mode": "favourites", "favourites": ["synth/builtin/City 7"]}"#;
        let c = Config::from_json(old).unwrap();
        assert_eq!(c.favourites, ["synth/builtin/City 7"]);

        let old = br#"{"mode": "scene", "favourites": ["synth/builtin/City 7"],
            "pick": {"scene": {"generator": "synth", "settings": {}, "seed": 7},
                     "day": "2026-12-06", "mode": "scene"}}"#;
        let c = Config::from_json(old).unwrap();
        assert_eq!(c.favourites, Vec::<String>::new());
        assert_eq!(c.pick.unwrap().favourite, "");
    }

    #[test]
    fn time_of_day_has_three_settings() {
        let mut c = Config::default();
        assert_eq!(c.time(), Time::Fixed);
        for time in [Time::Live, Time::Cycle, Time::Fixed] {
            c.set_time(time);
            assert_eq!(c.time(), time);
        }
        c.prerendered = true;
        assert_eq!(c.time(), Time::Fixed, "a cycle only with the clock on");
    }

    #[test]
    fn a_click_with_fewer_than_two_ticked_ticks_only_it() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        assert_eq!(showing(&cfg), (Some(A), vec![A.to_owned()]));
        assert!(cfg.managing);
        cfg.show(C, scene("synth", 3), "d1", &gallery());
        assert_eq!(showing(&cfg), (Some(C), vec![C.to_owned()]));
        assert_eq!(cfg.pick.as_ref().unwrap().scene.seed, 3);
        // A tick box first, then a click on another tile: one tick.
        let mut cfg = Config::default();
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        assert_eq!(showing(&cfg), (Some(A), vec![A.to_owned()]));
    }

    #[test]
    fn a_click_keeps_two_or_more_ticks() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        let both = vec![A.to_owned(), B.to_owned()];
        // A ticked tile is just shown.
        cfg.show(B, scene("synth", 2), "d1", &gallery());
        assert_eq!(showing(&cfg), (Some(B), both.clone()));
        // An unticked one is shown without joining them.
        cfg.show(C, scene("synth", 3), "d1", &gallery());
        assert_eq!(showing(&cfg), (Some(C), both.clone()));
        assert!(cfg.rotates(&gallery()));
        // It stays for the day; it is not replaced by a ticked one.
        let pick = cfg.ensure_pick(&gallery(), "d1", &mut resolve).unwrap();
        assert_eq!(pick.favourite, C);
        // Next goes on with the ticked ones, from the first.
        cfg.next(&gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (Some(A), both.clone()));
        cfg.next(&gallery(), "d1", &mut resolve);
        assert_eq!(cfg.showing(), Some(B));
    }

    #[test]
    fn the_daily_change_goes_on_from_an_unticked_tile_with_the_ticked_ones() {
        let mut cfg = Config {
            daily: true,
            ..Config::default()
        };
        let mut resolve = resolver();
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        cfg.show(C, scene("synth", 3), "d1", &gallery());
        let ahead = cfg.pick_ahead(&gallery(), "d2", &mut resolve).unwrap();
        assert_eq!(ahead.favourite, A);
        let pick = cfg.ensure_pick(&gallery(), "d2", &mut resolve).unwrap();
        assert_eq!((pick.favourite.as_str(), pick.day.as_str()), (A, "d2"));
        assert_eq!(cfg.ticked(&gallery()), [A, B]);
    }

    #[test]
    fn with_one_tick_left_an_unticked_tile_showing_still_moves_on() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        cfg.show(C, scene("synth", 3), "d1", &gallery());
        // Unticking one that is not showing changes nothing on the desktop.
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (Some(C), vec![B.to_owned()]));
        // There is still somewhere to go: the one ticked.
        assert!(cfg.rotates(&gallery()));
        cfg.next(&gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (Some(B), vec![B.to_owned()]));
        assert!(!cfg.rotates(&gallery()));
        // With fewer than two ticked a click ticks only the tile again.
        cfg.show(C, scene("synth", 3), "d1", &gallery());
        assert_eq!(showing(&cfg), (Some(C), vec![C.to_owned()]));
        // Unticking the last stops, also with a tile showing apart.
        let mut cfg = Config::default();
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        cfg.show(C, scene("synth", 3), "d1", &gallery());
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (None, vec![]));
        assert!(!cfg.managing);
    }

    #[test]
    fn ticking_adds_to_the_rotation_without_changing_the_wallpaper() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        // The first tick has nothing to rotate with: it goes on the desktop.
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (Some(B), vec![B.to_owned()]));
        assert!(!cfg.rotates(&gallery()));
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        // In the gallery's order, whatever the order of ticking.
        assert_eq!(showing(&cfg), (Some(B), vec![A.to_owned(), B.to_owned()]));
        assert!(cfg.rotates(&gallery()));
    }

    #[test]
    fn unticking_the_one_showing_moves_on_and_the_last_one_stops() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        cfg.toggle(C, &gallery(), "d1", &mut resolve);
        // Not the one showing: nothing else changes.
        cfg.toggle(C, &gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (Some(A), vec![A.to_owned(), B.to_owned()]));
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (Some(B), vec![B.to_owned()]));
        assert_eq!(cfg.pick.as_ref().unwrap().scene.seed, 2);
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        assert_eq!(showing(&cfg), (None, vec![]));
        assert!(!cfg.managing && cfg.pick.is_none());
    }

    #[test]
    fn next_goes_round_and_surprise_me_is_new_every_time() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        cfg.show(B, scene("synth", 2), "d1", &gallery());
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        cfg.next(&gallery(), "d1", &mut resolve);
        assert_eq!(cfg.showing(), Some(A), "B was last; round to A");
        cfg.next(&gallery(), "d1", &mut resolve);
        assert_eq!(cfg.showing(), Some(B));

        let mut cfg = Config::default();
        cfg.show(RANDOM, scene("neon", 1), "d1", &gallery());
        cfg.next(&gallery(), "d1", &mut resolve);
        let first = cfg.pick.clone().unwrap();
        cfg.next(&gallery(), "d1", &mut resolve);
        let second = cfg.pick.clone().unwrap();
        assert_eq!(
            (first.favourite.as_str(), second.favourite.as_str()),
            (RANDOM, RANDOM)
        );
        assert_ne!(first.scene, second.scene);
    }

    #[test]
    fn stop_unticks_everything() {
        let mut cfg = Config::default();
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        cfg.stop();
        assert_eq!(showing(&cfg), (None, vec![]));
        assert_eq!(cfg.ensure_pick(&gallery(), "d1", &mut resolver()), None);
    }

    #[test]
    fn daily_moves_on_only_when_there_is_something_to_rotate() {
        let mut cfg = Config {
            daily: true,
            ..Config::default()
        };
        let mut resolve = resolver();
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        // One tile: the same tomorrow.
        assert_eq!(
            cfg.ensure_pick(&gallery(), "d2", &mut resolve)
                .unwrap()
                .favourite,
            A
        );
        cfg.toggle(B, &gallery(), "d2", &mut resolve);
        let pick = cfg.ensure_pick(&gallery(), "d2", &mut resolve).unwrap();
        assert_eq!(pick.favourite, A, "still the same day");
        let pick = cfg.ensure_pick(&gallery(), "d3", &mut resolve).unwrap();
        assert_eq!((pick.favourite.as_str(), pick.day.as_str()), (B, "d3"));
        let pick = cfg.ensure_pick(&gallery(), "d4", &mut resolve).unwrap();
        assert_eq!(pick.favourite, A);
        // Not daily: it stays, whatever the day.
        cfg.daily = false;
        assert_eq!(
            cfg.ensure_pick(&gallery(), "d9", &mut resolve)
                .unwrap()
                .favourite,
            A
        );
    }

    #[test]
    fn surprise_me_keeps_its_scene_until_it_is_due() {
        let mut cfg = Config {
            daily: true,
            ..Config::default()
        };
        let mut resolve = resolver();
        cfg.toggle(RANDOM, &gallery(), "d1", &mut resolve);
        let first = cfg.ensure_pick(&gallery(), "d1", &mut resolve).unwrap();
        // Another look on the same day (new screens, a new hour): the same.
        assert_eq!(
            cfg.ensure_pick(&gallery(), "d1", &mut resolve),
            Some(first.clone())
        );
        let second = cfg.ensure_pick(&gallery(), "d2", &mut resolve).unwrap();
        assert_eq!(second.favourite, RANDOM);
        assert_ne!(second.scene, first.scene);
    }

    #[test]
    fn deleted_presets_are_skipped_and_edits_are_picked_up() {
        let mut cfg = Config::default();
        let mut resolve = resolver();
        cfg.show(C, scene("synth", 99), "d1", &gallery());
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        // The preset was saved again since: its scene as it is now.
        assert_eq!(
            cfg.ensure_pick(&gallery(), "d1", &mut resolve)
                .unwrap()
                .scene
                .seed,
            3
        );
        // C is gone from the gallery.
        let without: Vec<String> = [RANDOM, A, B].map(String::from).to_vec();
        let pick = cfg.ensure_pick(&without, "d1", &mut resolve).unwrap();
        assert_eq!(pick.favourite, A);
        assert!(!cfg.rotates(&without));
    }

    #[test]
    fn the_pick_made_ahead_is_used_at_midnight() {
        let mut cfg = Config {
            daily: true,
            ..Config::default()
        };
        let mut resolve = resolver();
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        assert_eq!(
            cfg.pick_ahead(&gallery(), "d2", &mut resolve),
            None,
            "nothing to rotate"
        );
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        let ahead = cfg.pick_ahead(&gallery(), "d2", &mut resolve).unwrap();
        assert_eq!((ahead.favourite.as_str(), ahead.day.as_str()), (B, "d2"));
        cfg.next = Some(ahead.clone());
        assert_eq!(
            cfg.ensure_pick(&gallery(), "d1", &mut resolve)
                .unwrap()
                .favourite,
            A
        );
        assert_eq!(cfg.ensure_pick(&gallery(), "d2", &mut resolve), Some(ahead));
        assert_eq!(cfg.next, None);
    }

    #[test]
    fn random_uses_every_generator_unless_switched_off() {
        let mut random = RandomChoices::new();
        assert_eq!(random_generators(&random).len(), 10);
        let off = RandomChoice {
            enabled: false,
            ..RandomChoice::default()
        };
        random.insert("trip".into(), off.clone());
        let ids: Vec<_> = random_generators(&random).iter().map(|k| k.id).collect();
        assert_eq!(
            ids,
            [
                "synth",
                "neon",
                "planet",
                "flow",
                "topo",
                "metropolis",
                "relief",
                "tangle",
                "swirl"
            ]
        );
        for id in [
            "synth",
            "neon",
            "planet",
            "flow",
            "topo",
            "metropolis",
            "relief",
            "tangle",
            "swirl",
        ] {
            random.insert(id.into(), off.clone());
        }
        assert_eq!(random_generators(&random).len(), 10, "all off means all");
    }

    #[test]
    fn built_in_presets_have_keys_and_come_first() {
        let list = presets();
        let city = list
            .iter()
            .find(|f| f.key == "synth/builtin/City 7")
            .unwrap();
        assert_eq!(city.scene.label(), "Synthwave City 7");
        assert!(!city.own);
        let keys = super::gallery(&list);
        assert_eq!(keys[0], RANDOM);
        assert_eq!(keys[1], "synth/builtin/Ridges 2");
    }

    #[test]
    fn trip_and_neon_favourites_follow_synthwave_in_the_gallery() {
        let keys = super::gallery(&presets());
        let position = |key: &str| keys.iter().position(|k| k == key);
        let (trip, neon) = (position("trip/builtin/"), position("neon/builtin/"));
        assert!(trip.is_none() && neon.is_none(), "no empty names");
        let first = |prefix: &str| keys.iter().position(|k| k.starts_with(prefix)).unwrap();
        let count = |prefix: &str| keys.iter().filter(|k| k.starts_with(prefix)).count();
        assert_eq!((count("trip/builtin/"), count("neon/builtin/")), (12, 12));
        assert!(first("synth/builtin/") < first("trip/builtin/"));
        assert!(first("trip/builtin/") < first("neon/builtin/"));
        assert_eq!(count("planet/builtin/"), 14);
        assert!(first("neon/builtin/") < first("planet/builtin/"));
        assert_eq!(count("flow/builtin/"), 20);
        assert!(first("planet/builtin/") < first("flow/builtin/"));
        assert_eq!(count("topo/builtin/"), 16);
        assert!(first("flow/builtin/") < first("topo/builtin/"));
        assert_eq!(count("metropolis/builtin/"), 16);
        assert!(first("topo/builtin/") < first("metropolis/builtin/"));
        assert_eq!(count("relief/builtin/"), 16);
        assert!(first("metropolis/builtin/") < first("relief/builtin/"));
        assert_eq!(count("tangle/builtin/"), 16);
        assert!(first("relief/builtin/") < first("tangle/builtin/"));
        assert_eq!(count("swirl/builtin/"), 16);
        assert!(first("tangle/builtin/") < first("swirl/builtin/"));
        for key in [
            "planet/builtin/Lava 7",
            "planet/builtin/Gas Giant 99",
            "planet/builtin/Sun 11",
        ] {
            assert!(keys.iter().any(|k| k == key), "{key}");
        }
        assert_eq!(keys[0], RANDOM);
    }

    #[test]
    fn own_presets_by_key() {
        assert_eq!(preset_key("synth", true, "A/B"), "synth/own/A/B");
        assert_eq!(own_preset("synth/own/A/B"), Some(("synth", "A/B")));
        assert_eq!(own_preset("synth/builtin/City 7"), None);
        assert_eq!(own_preset(RANDOM), None);
    }
    #[test]
    fn time_of_day_applies_only_with_a_timed_wallpaper_in_use() {
        let fav = |key: &str, scene: Scene| Favourite {
            key: key.into(),
            name: key.into(),
            own: false,
            scene,
        };
        let sun = Scene {
            generator: "planet".into(),
            settings: serde_json::json!({"world": "sun"}),
            seed: 1,
        };
        let presets = [
            fav(A, scene("synth", 1)),
            fav(B, scene("trip", 2)),
            fav(C, sun.clone()),
        ];

        // Nothing chosen yet: it may still come to matter.
        let mut cfg = Config::default();
        assert!(cfg.time_applies(&presets));

        cfg.show(B, scene("trip", 2), "d1", &gallery());
        assert!(!cfg.time_applies(&presets), "a Trip wallpaper");
        cfg.show(C, sun, "d1", &gallery());
        assert!(!cfg.time_applies(&presets), "a sun");
        cfg.show(A, scene("synth", 1), "d1", &gallery());
        assert!(cfg.time_applies(&presets), "a Synthwave wallpaper");

        // One of the ticked ones is enough, whatever is shown.
        let mut resolve = |key: &str| match key {
            B => Some(scene("trip", 2)),
            _ => Some(scene("synth", 1)),
        };
        let mut cfg = Config::default();
        cfg.toggle(B, &gallery(), "d1", &mut resolve);
        assert!(!cfg.time_applies(&presets));
        cfg.toggle(A, &gallery(), "d1", &mut resolve);
        assert!(cfg.time_applies(&presets));

        // Surprise Me may make a timed scene.
        let mut cfg = Config::default();
        cfg.toggle(RANDOM, &gallery(), "d1", &mut resolve);
        assert!(cfg.time_applies(&presets));

        cfg.stop();
        assert!(cfg.time_applies(&presets), "stopped: nothing chosen again");
    }
}
