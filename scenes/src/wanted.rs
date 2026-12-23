//! What the wallpaper should be, for the background service of every
//! application: how a scene follows the clock, the one line that names a
//! wallpaper, its day cycle and its file, and the scene a tile stands for.

use crate::config::{self, Favourite, RANDOM, RandomChoices, Scene};
use crate::generators::{self, Kind};
use crate::state::State;
use gloaming_core::cycle::{self, Cycle};
use gloaming_core::{cycle_cache, save};
use std::path::{Path, PathBuf};

/// Extra frames every this many minutes around sunrise and sunset.
pub const DENSE: u32 = 10;
/// Random scenes take a seed below this.
const MAX_SEED: i64 = 1_000_000;

/// How a scene follows the clock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Timing {
    /// It does not: one picture.
    Still,
    /// A picture for this minute of the day.
    Live(u32),
    /// A pre-rendered day cycle.
    Cycle,
}

/// What the wallpaper should be: a scene at a size, and how it follows the
/// clock. The key says all of that in one comparable line.
pub fn key(scene: &Scene, (width, height): (u32, u32), timing: Timing) -> String {
    let timing = match timing {
        Timing::Still => "still".to_owned(),
        Timing::Live(minutes) => format!("live {}", cycle::clock(minutes)),
        Timing::Cycle => "cycle".to_owned(),
    };
    format!(
        "{}|{}|{}|{width}x{height}|{timing}",
        scene.generator, scene.settings, scene.seed
    )
}

/// How a scene follows the clock with these settings. A scene without a
/// time of day (another generator, or a sun) stays still; one without a day
/// cycle of its own follows the clock with live pictures, also when Day
/// Cycle is chosen.
pub fn timing(
    kind: &Kind,
    scene: &Scene,
    time_of_day: bool,
    prerendered: bool,
    slot: u32,
) -> Timing {
    let timed = kind.has_time_of_day(&scene.settings, scene.seed);
    match (time_of_day && timed, prerendered) {
        (false, _) => Timing::Still,
        (true, true) if kind.cycle_scene.is_some() => Timing::Cycle,
        (true, _) => Timing::Live(slot),
    }
}

/// A day cycle of this scene for the background, in its own folder under
/// `cycles` (the cycle cache). `None` for a scene without a time of day.
pub fn cycle_for(
    kind: &Kind,
    scene: &Scene,
    (width, height): (u32, u32),
    cycles: &Path,
) -> Option<Cycle> {
    if !kind.has_time_of_day(&scene.settings, scene.seed) {
        return None;
    }
    let params = (kind.cycle_scene?)(&scene.settings, width, height, scene.seed);
    let mut c = Cycle {
        name: Cycle::default_name(&params),
        scene: params,
        dir: PathBuf::new(),
        dense: DENSE,
        fade: Cycle::fade_from_minutes(1.0),
        window: None,
        format: save::FileFormat::Jpeg,
        // One picture over all screens; nothing is cut.
        right_half: false,
        // One render at a time.
        jobs: 1,
        force: false,
        finish: generators::finishes(&scene.settings),
    };
    c.dir = cycle_cache::folder(cycles, &c);
    Some(c)
}

/// A file in `pictures` for a new picture: a new name every time, because
/// desktops remember pictures by name.
pub fn picture_file(
    pictures: &Path,
    kind: &Kind,
    scene: &Scene,
    (width, height): (u32, u32),
) -> PathBuf {
    let stem = (kind.file_stem)(&scene.settings, scene.seed);
    let tag = rand::random_range(0..0x100_0000);
    pictures.join(format!("{stem}-{width}x{height}-{tag:06x}.png"))
}

/// A scene made by chance, within the Surprise Me choices.
pub fn random_scene(random: &RandomChoices) -> Scene {
    let mut roll = |n: usize| rand::random_range(0..n.max(1));
    let kinds = config::random_generators(random);
    let kind = kinds[roll(kinds.len())];
    // The rest of the settings as they were last set in the editor.
    let base = State::load()
        .and_then(|state| state.settings.get(kind.id).cloned())
        .unwrap_or(serde_json::Value::Null);
    let none = generators::Allowed::new();
    let allowed = random.get(kind.id).map_or(&none, |c| &c.allowed);
    Scene {
        generator: kind.id.to_owned(),
        settings: (kind.random)(&base, allowed, &mut roll),
        seed: rand::random_range(0..MAX_SEED),
    }
}

/// The scene for a tile: the preset's, or a new random one.
pub fn resolve(random: &RandomChoices, presets: &[Favourite], key: &str) -> Option<Scene> {
    if key == RANDOM {
        return Some(random_scene(random));
    }
    presets
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.scene.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;

    fn cycles_dir() -> PathBuf {
        PathBuf::from("/cycles")
    }

    fn scene(generator: &str, seed: i64) -> Scene {
        Scene {
            generator: generator.into(),
            settings: serde_json::json!({}),
            seed,
        }
    }

    #[test]
    fn the_key_changes_with_everything_that_decides_the_wallpaper() {
        let a = key(&scene("synth", 7), (7680, 2160), Timing::Still);
        assert_ne!(a, key(&scene("synth", 8), (7680, 2160), Timing::Still));
        assert_ne!(a, key(&scene("neon", 7), (7680, 2160), Timing::Still));
        assert_ne!(a, key(&scene("synth", 7), (2880, 1920), Timing::Still));
        assert_ne!(a, key(&scene("synth", 7), (7680, 2160), Timing::Cycle));
        let live = |m| key(&scene("synth", 7), (7680, 2160), Timing::Live(m));
        assert_ne!(live(990), live(1000));
        assert!(live(990).ends_with("|live 16:30"));
    }

    #[test]
    fn finishes_follow_a_scene_through_the_day() {
        let earth = |finish: serde_json::Value| Scene {
            settings: serde_json::json!({"world": "earth", "time_of_day": true, "finish_bloom": finish}),
            ..scene("planet", 7)
        };
        let kind = generators::kind("planet").unwrap();
        let (plain, soft) = (earth(serde_json::json!(0.0)), earth(serde_json::json!(0.5)));
        // A picture for one hour keeps them.
        let later = (kind.at_hour.unwrap())(&soft.settings, 16.5);
        assert_eq!(
            generators::finishes(&later),
            [(gloaming_core::finish::Finish::Bloom, 0.5)]
        );
        // A day cycle has them on every frame, in a folder of its own.
        let cycle = |s: &Scene| cycle_for(kind, s, (480, 270), &cycles_dir()).unwrap();
        assert_eq!(
            cycle(&soft).finish,
            [(gloaming_core::finish::Finish::Bloom, 0.5)]
        );
        assert_eq!(cycle(&plain).finish, []);
        assert_ne!(cycle(&soft).dir, cycle(&plain).dir);
    }

    #[test]
    fn day_cycle_falls_back_to_live_pictures() {
        let kind = |id| generators::kind(id).unwrap();
        let earth = Scene {
            settings: serde_json::json!({"world": "earth"}),
            ..scene("planet", 7)
        };
        let t = |k: &Kind, s: &Scene, on, pre| timing(k, s, on, pre, 990);
        assert!(matches!(
            t(kind("planet"), &earth, true, true),
            Timing::Cycle
        ));
        assert!(matches!(
            t(kind("planet"), &earth, true, false),
            Timing::Live(990)
        ));
        assert!(matches!(
            t(kind("neon"), &scene("neon", 7), true, true),
            Timing::Still
        ));
        assert!(matches!(
            t(kind("synth"), &scene("synth", 7), false, true),
            Timing::Still
        ));
        // A time of day without a day cycle of its own: live pictures.
        let live_only = Kind {
            cycle_scene: None,
            ..*kind("planet")
        };
        assert!(matches!(
            t(&live_only, &earth, true, true),
            Timing::Live(990)
        ));
    }

    #[test]
    fn a_sun_stays_still_whatever_the_clock() {
        let planet = generators::kind("planet").unwrap();
        let sun = Scene {
            settings: serde_json::json!({"world": "sun", "time_of_day": true, "hour": 9.0}),
            ..scene("planet", 5)
        };
        for pre in [false, true] {
            assert!(matches!(
                timing(planet, &sun, true, pre, 990),
                Timing::Still
            ));
        }
        assert!(
            cycle_for(planet, &sun, (960, 540), &cycles_dir()).is_none(),
            "no day cycle for a sun"
        );
        // When the seed picks the world, the rule follows what it picks.
        let picked = (0..200)
            .map(|seed| Scene {
                settings: serde_json::json!({}),
                ..scene("planet", seed)
            })
            .find(|s| {
                let p = gloaming_core::planet::Params {
                    seed: s.seed,
                    ..Default::default()
                };
                gloaming_core::planet::resolve(&p).world == gloaming_core::planet::World::Sun
            })
            .expect("some seed picks a sun");
        assert!(matches!(
            timing(planet, &picked, true, true, 990),
            Timing::Still
        ));
    }

    #[test]
    fn random_scenes_respect_the_choices() {
        let mut random = RandomChoices::new();
        for id in [
            "trip",
            "neon",
            "planet",
            "flow",
            "topo",
            "metropolis",
            "relief",
            "tangle",
        ] {
            random.insert(
                id.into(),
                config::RandomChoice {
                    enabled: false,
                    ..Default::default()
                },
            );
        }
        let mut allowed = generators::Allowed::new();
        allowed.insert("theme".into(), vec!["drive".into()]);
        random.insert(
            "synth".into(),
            config::RandomChoice {
                enabled: true,
                allowed,
            },
        );
        for _ in 0..10 {
            let scene = random_scene(&random);
            assert_eq!(scene.generator, "synth");
            assert_eq!(scene.settings["theme"], "drive");
            assert!((0..MAX_SEED).contains(&scene.seed));
        }
    }

    #[test]
    fn tiles_resolve_to_their_scene() {
        let presets = config::presets();
        let city = resolve(&RandomChoices::new(), &presets, "synth/builtin/City 7").unwrap();
        assert_eq!(city.label(), "Synthwave City 7");
        assert!(resolve(&RandomChoices::new(), &presets, "synth/own/not there").is_none());
        let surprise = resolve(&RandomChoices::new(), &presets, RANDOM).unwrap();
        assert!(generators::kind(&surprise.generator).is_some());
    }

    #[test]
    fn a_day_cycle_has_a_folder_for_its_size() {
        let kind = generators::kind("synth").unwrap();
        let a = cycle_for(kind, &scene("synth", 7), (7680, 2160), &cycles_dir()).unwrap();
        let b = cycle_for(kind, &scene("synth", 7), (2880, 1920), &cycles_dir()).unwrap();
        assert_ne!(a.dir, b.dir);
        assert!(a.dir.starts_with(cycles_dir()));
        assert!(!a.right_half && a.jobs == 1);
        let p = cycle_for(
            generators::kind("planet").unwrap(),
            &scene("planet", 7),
            (7680, 2160),
            &cycles_dir(),
        )
        .unwrap();
        assert!(p.dir.starts_with(cycles_dir()));
        assert!(matches!(p.scene, cycle::Scene::Planet(_)));
        assert_ne!(p.dir, a.dir);
        assert!(
            cycle_for(
                generators::kind("neon").unwrap(),
                &scene("neon", 1),
                (64, 64),
                &cycles_dir(),
            )
            .is_none()
        );
    }
}
