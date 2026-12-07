//! What the background service is asked to do, and what it last did. Kept
//! in `~/.config/gloaming/background.json` (see `docs/background.md`).

use crate::generators::{self, Allowed};
use crate::presets::Store;
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A picture except for its size: the generator, its settings and the seed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub generator: String,
    pub settings: serde_json::Value,
    pub seed: i64,
}

impl Scene {
    /// "Synthwave City 7".
    pub fn label(&self) -> String {
        match generators::kind(&self.generator) {
            Some(kind) => (kind.label)(&self.settings, self.seed),
            None => self.generator.clone(),
        }
    }
}

/// What to render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The scene set up in the window.
    #[default]
    Scene,
    /// A generator and a seed chosen by chance, within the ticked choices.
    Random,
    /// The ticked favourites, one after the other.
    Favourites,
}

/// What a random pick may use of one generator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RandomChoice {
    pub enabled: bool,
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

/// The scene chosen for a day. It is kept when only the screens or the hour
/// change, so a new render shows the same choice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub scene: Scene,
    /// The day it was made for, `2026-12-07`.
    pub day: String,
    pub mode: Mode,
    /// The favourite it is, in favourites mode.
    #[serde(default)]
    pub favourite: Option<String>,
}

/// The wallpaper Gloaming last set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    /// The picture, or the slideshow of a day cycle.
    pub file: PathBuf,
    /// Everything that decided it; the service compares this with what is
    /// wanted now.
    pub key: String,
    pub label: String,
    pub width: u32,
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
    /// For GNOME's Background Apps list and the Background page:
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // --- When to render ---
    /// Render for the new size when screens are connected or removed.
    pub on_screens: bool,
    /// Follow the clock (generators with a time of day only).
    pub time_of_day: bool,
    /// How: a day cycle rendered in advance, instead of a new picture every
    /// ten minutes.
    pub prerendered: bool,
    /// A new pick every day.
    pub daily: bool,
    /// Changes to the scene in the window go to the wallpaper.
    pub on_change: bool,

    // --- What to render ---
    pub mode: Mode,
    pub scene: Option<Scene>,
    /// Per generator id. A generator not listed may be used, with everything.
    pub random: BTreeMap<String, RandomChoice>,
    /// Keys of the ticked favourites (see [`favourites`]); none means all.
    pub favourites: Vec<String>,

    // --- What happened so far ---
    /// Gloaming makes the wallpaper. Off until it is asked to, and again
    /// when another wallpaper is chosen in GNOME's settings.
    pub managing: bool,
    pub pick: Option<Pick>,
    /// Tomorrow's pick, made in the evening to build its day cycle ahead.
    pub next: Option<Pick>,
    /// The size being rendered for.
    pub size: Option<(u32, u32)>,
    pub shown: Option<Shown>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            on_screens: true,
            time_of_day: false,
            prerendered: false,
            daily: false,
            on_change: false,
            mode: Mode::Scene,
            scene: None,
            random: BTreeMap::new(),
            favourites: Vec::new(),
            managing: false,
            pick: None,
            next: None,
            size: None,
            shown: None,
        }
    }
}

fn path() -> PathBuf {
    glib::user_config_dir()
        .join("gloaming")
        .join("background.json")
}

impl Config {
    pub fn load() -> Config {
        std::fs::read(path())
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }

    /// Whether one of the triggers that need Gloaming running is on.
    pub fn has_trigger(&self) -> bool {
        self.on_screens || self.time_of_day || self.daily
    }

    /// The generators a random pick may use.
    pub fn random_generators(&self) -> Vec<&'static generators::Kind> {
        let enabled = |id: &str| self.random.get(id).is_none_or(|c| c.enabled);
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
}

/// A preset that can be ticked for the rotation.
pub struct Favourite {
    /// `synth/builtin/City 7` or `synth/own/My Scene`.
    pub key: String,
    pub name: String,
    /// "Synthwave", or "Synthwave · yours".
    pub origin: String,
    pub scene: Scene,
}

/// Every preset there is: the built-in ones, then the user's own, in the
/// order the window shows them.
pub fn favourites() -> Vec<Favourite> {
    let store = Store::load();
    let mut list = Vec::new();
    for kind in generators::kinds() {
        let builtin = (kind.favourites)();
        let own = store.for_generator(kind.id).to_vec();
        for (preset, is_own) in builtin
            .into_iter()
            .map(|p| (p, false))
            .chain(own.into_iter().map(|p| (p, true)))
        {
            let part = if is_own { "own" } else { "builtin" };
            list.push(Favourite {
                key: format!("{}/{part}/{}", kind.id, preset.name),
                origin: if is_own {
                    format!("{} · yours", kind.title)
                } else {
                    kind.title.to_owned()
                },
                name: preset.name,
                scene: Scene {
                    generator: kind.id.to_owned(),
                    settings: preset.settings,
                    seed: preset.seed,
                },
            });
        }
    }
    list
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
        let c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c, Config::default());
        assert!(c.on_screens && !c.managing && c.has_trigger());
        let c: Config =
            serde_json::from_str(r#"{"mode": "favourites", "later": 1, "on_screens": false}"#)
                .unwrap();
        assert_eq!(c.mode, Mode::Favourites);
        assert!(!c.has_trigger());
    }

    #[test]
    fn random_uses_every_generator_unless_switched_off() {
        let mut c = Config::default();
        assert_eq!(c.random_generators().len(), 3);
        c.random.insert(
            "trip".into(),
            RandomChoice {
                enabled: false,
                ..RandomChoice::default()
            },
        );
        let ids: Vec<_> = c.random_generators().iter().map(|k| k.id).collect();
        assert_eq!(ids, ["synth", "neon"]);
        for id in ["synth", "neon"] {
            c.random.insert(
                id.into(),
                RandomChoice {
                    enabled: false,
                    ..RandomChoice::default()
                },
            );
        }
        assert_eq!(c.random_generators().len(), 3, "all off means all");
    }

    #[test]
    fn built_in_favourites_have_keys() {
        let list = favourites();
        let city = list
            .iter()
            .find(|f| f.key == "synth/builtin/City 7")
            .unwrap();
        assert_eq!(city.scene.label(), "Synthwave City 7");
        assert_eq!(city.origin, "Synthwave");
    }
}
