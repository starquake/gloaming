//! Building a day cycle on disk: frames, right halves, slideshow XML, and
//! what a second run keeps.

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use gloaming_core::Cancel;
use gloaming_core::cycle::{self, Cycle, Progress, Scene};
use gloaming_core::metropolis;
use gloaming_core::pil::{self, Grain};
use gloaming_core::planet;
use gloaming_core::save::FileFormat;
use gloaming_core::synth::{self, Theme};
use std::sync::Mutex;

fn cycle(dir: &std::path::Path) -> Cycle {
    let scene = Scene::Synth(synth::Params {
        width: 192,
        height: 54,
        seed: 7,
        theme: Theme::City,
        daylight: Some(synth::parse_daylight("08:45-16:29").unwrap()),
        grain: Grain::Flat,
        ..synth::Params::default()
    });
    Cycle {
        name: Cycle::default_name(&scene),
        scene,
        dir: dir.to_path_buf(),
        dense: 0,
        fade: Cycle::fade_from_minutes(1.0),
        window: None,
        format: FileFormat::Png,
        right_half: true,
        jobs: 3,
        force: false,
        finish: Vec::new(),
    }
}

/// The synthwave scene of a cycle made by [`cycle`].
fn synth_scene(c: &Cycle) -> synth::Params {
    match &c.scene {
        Scene::Synth(s) => s.clone(),
        other => panic!("not synthwave: {other:?}"),
    }
}

fn files(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn build_render_reuse_and_rerender() {
    let dir = std::env::temp_dir().join(format!("gloaming-cycle-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let c = cycle(&dir);
    let seen = Mutex::new(Vec::new());
    let report = |p: Progress| seen.lock().unwrap().push(p);

    let built = cycle::build(&c, &Cancel::NEVER, &report).unwrap();
    assert_eq!((built.frames, built.rendered, built.removed), (24, 24, 0));
    assert_eq!(built.title, "Synthwave City 7 (day cycle)");
    assert_eq!(built.xml, dir.join("synthwave-city-7.xml"));
    let progress = seen.lock().unwrap().clone();
    assert_eq!(progress.first(), Some(&Progress { done: 0, total: 24 }));
    assert_eq!(
        progress.last(),
        Some(&Progress {
            done: 24,
            total: 24
        })
    );

    // 24 frames, 2 slideshows, the settings stamp, and right/
    let names = files(&dir);
    let pngs = names.iter().filter(|n| {
        std::path::Path::new(n)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    });
    assert_eq!(pngs.count(), 24);
    assert!(names.contains(&"synthwave-city-7-right.xml".to_string()));
    assert_eq!(files(&dir.join("right")).len(), 24);

    // A frame is the scene at that hour, rounded as gnome-dynamic.py passed it
    let frame = names.iter().find(|n| n.contains("-1500-")).unwrap();
    let got = pil::open_bytes(std::fs::read(dir.join(frame)).unwrap());
    let want = synth::render(
        &synth::Params {
            hour: Some(15.0),
            ..synth_scene(&c)
        },
        &Cancel::NEVER,
    )
    .unwrap();
    assert!(pil::bytes(&got) == pil::bytes(&want));
    let half = pil::open_bytes(std::fs::read(dir.join("right").join(frame)).unwrap());
    assert!(pil::bytes(&half) == pil::bytes(&cycle::right_half(&want)));

    let xml = std::fs::read_to_string(&built.xml).unwrap();
    assert!(xml.contains(&format!("<file>{}</file>", dir.join(frame).display())));
    let right = std::fs::read_to_string(built.right_xml.unwrap()).unwrap();
    assert!(right.contains(&format!(
        "<file>{}</file>",
        dir.join("right").join(frame).display()
    )));

    // Again with the same settings: nothing to render
    let again = cycle::build(&c, &Cancel::NEVER, &|_| {}).unwrap();
    assert_eq!((again.rendered, again.removed), (0, 0));

    // Other sun times: every frame again, under new names; the old ones go
    let c2 = Cycle {
        scene: Scene::Synth(synth::Params {
            daylight: Some(synth::parse_daylight("05:20-22:00").unwrap()),
            ..synth_scene(&c)
        }),
        dense: 30,
        ..c.clone()
    };
    let moved = cycle::build(&c2, &Cancel::NEVER, &|_| {}).unwrap();
    assert!(moved.frames > 24);
    assert_eq!((moved.rendered, moved.removed), (moved.frames, 24));
    assert_eq!(files(&dir.join("right")).len(), moved.frames);

    // Without right halves, right/ goes away
    let flat = Cycle {
        right_half: false,
        ..c2.clone()
    };
    let built = cycle::build(&flat, &Cancel::NEVER, &|_| {}).unwrap();
    assert_eq!(built.right_xml, None);
    assert!(!dir.join("right").exists());
    assert!(!dir.join("synthwave-city-7-right.xml").exists());

    // Squeezed into working hours: its own XML next to the others
    let windowed = Cycle {
        window: Some(cycle::Window::parse("8-17", "6-22").unwrap()),
        ..flat
    };
    let built = cycle::build(&windowed, &Cancel::NEVER, &|_| {}).unwrap();
    assert_eq!(built.name, "synthwave-city-7-0800-1700");
    assert!(built.title.ends_with(" (8-17)"));
    assert!(dir.join("synthwave-city-7-0800-1700.xml").exists());

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn cancel_stops_a_build() {
    let dir = std::env::temp_dir().join(format!("gloaming-cycle-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let flag = std::sync::atomic::AtomicBool::new(true);
    let r = cycle::build(&cycle(&dir), &Cancel::new(&flag), &|_| {});
    assert!(matches!(r, Err(cycle::Error::Cancelled)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_planet_has_a_day_cycle_too() {
    let dir = std::env::temp_dir().join(format!("gloaming-cycle-planet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let planet = planet::Params {
        width: 96,
        height: 27,
        seed: 5,
        world: Some(planet::World::Ocean),
        daylight: Some((8.75, 16.5)),
        grain: Grain::Flat,
        ..planet::Params::default()
    };
    let scene = Scene::Planet(planet.clone());
    let c = Cycle {
        name: Cycle::default_name(&scene),
        scene,
        right_half: false,
        ..cycle(&dir)
    };
    let built = cycle::build(&c, &Cancel::NEVER, &|_| {}).unwrap();
    assert_eq!((built.frames, built.rendered), (24, 24));
    assert_eq!(built.title, "Planet Ocean 5 (day cycle)");
    assert_eq!(built.xml, dir.join("planet-ocean-5.xml"));
    assert_eq!(c.built(), Some(built.xml.clone()));
    let frame = files(&dir)
        .into_iter()
        .find(|n| n.contains("-2100-"))
        .unwrap();
    let got = pil::open_bytes(std::fs::read(dir.join(frame)).unwrap());
    let (want, _) = planet::render(
        &planet::Params {
            hour: Some(21.0),
            ..planet
        },
        &Cancel::NEVER,
    )
    .unwrap();
    assert!(pil::bytes(&got) == pil::bytes(&want));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_city_has_a_day_cycle_too() {
    let dir = std::env::temp_dir().join(format!("gloaming-cycle-city-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let city = metropolis::Params {
        width: 96,
        height: 54,
        seed: 5,
        district: metropolis::District::Harbour,
        daylight: Some((8.75, 16.5)),
        grain: Grain::Flat,
        ..metropolis::Params::default()
    };
    let scene = Scene::Metropolis(city.clone());
    let c = Cycle {
        name: Cycle::default_name(&scene),
        scene,
        right_half: false,
        ..cycle(&dir)
    };
    let built = cycle::build(&c, &Cancel::NEVER, &|_| {}).unwrap();
    assert_eq!((built.frames, built.rendered), (24, 24));
    assert_eq!(built.title, "Metropolis Harbour 5 (day cycle)");
    assert_eq!(built.xml, dir.join("metropolis-harbour-5.xml"));
    assert_eq!(c.built(), Some(built.xml.clone()));
    // A frame is the picture of its hour, with the sun times of the cycle.
    let frame = files(&dir)
        .into_iter()
        .find(|n| n.contains("-2100-"))
        .unwrap();
    let got = pil::open_bytes(std::fs::read(dir.join(frame)).unwrap());
    let (want, _) = metropolis::render(
        &metropolis::Params {
            hour: Some(21.0),
            ..city
        },
        &Cancel::NEVER,
    )
    .unwrap();
    assert!(pil::bytes(&got) == pil::bytes(&want));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A city in another style has a cycle of its own, under its own name, and
/// one in the usual style keeps the tag it had before there were styles.
#[test]
fn a_style_has_its_own_day_cycle() {
    let dir = std::env::temp_dir().join(format!("gloaming-cycle-style-{}", std::process::id()));
    let of = |style| {
        let scene = Scene::Metropolis(metropolis::Params {
            width: 96,
            height: 54,
            seed: 5,
            style,
            grain: Grain::Flat,
            ..metropolis::Params::default()
        });
        Cycle {
            name: Cycle::default_name(&scene),
            scene,
            right_half: false,
            ..cycle(&dir)
        }
    };
    let (classic, cyberpunk) = (
        of(metropolis::Style::Classic),
        of(metropolis::Style::Cyberpunk),
    );
    assert_eq!(classic.name, "metropolis-5");
    assert_eq!(cyberpunk.name, "metropolis-cyberpunk-5");
    assert_eq!(cyberpunk.title(), "Metropolis Cyberpunk 5 (day cycle)");
    assert_ne!(classic.tag(), cyberpunk.tag());
}
