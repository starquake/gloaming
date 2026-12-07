//! Planet: regression pictures in golden/planet/, rendered by this
//! generator itself (there is no Python reference; the prototype in
//! ideas/scripts/06_planet.py is a one-off with unseeded noise). They are
//! kept apart from golden/MANIFEST.tsv, which lists the Python pictures.
//!
//! A change to the generator's look shows up here. When the change is
//! meant, render them again with
//! `GLOAMING_BLESS=1 cargo test --release -p gloaming-core --test golden_planet`
//! and look at the new pictures before committing them.

use gloaming_core::Cancel;
use gloaming_core::pil::{self, Grain};
use gloaming_core::planet::{self, Params, View, World};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../golden/planet");

fn case(name: &str) -> Params {
    let base = Params {
        width: 480,
        height: 135,
        grain: Grain::Flat,
        ..Params::default()
    };
    match name {
        // The prototype's scene: earth, horizon, the classic light.
        "planet-earth-horizon-4127" => Params {
            seed: 4127,
            world: Some(World::Earth),
            view: Some(View::Horizon),
            ..base
        },
        // Night on a neon globe, with its own sun times.
        "planet-neon-globe-7-h21" => Params {
            seed: 7,
            world: Some(World::Neon),
            view: Some(View::Globe),
            hour: Some(21.0),
            daylight: Some((8.75, 16.0 + 29.0 / 60.0)),
            ..base
        },
        // What the seed picks, at sunrise, cloudier, without a moon.
        "planet-seed-2-h07.5" => Params {
            seed: 2,
            hour: Some(7.5),
            clouds: 0.6,
            moon: false,
            ..base
        },
        // A lava world turning into its night, by its own glow.
        "planet-lava-horizon-7-h18" => Params {
            seed: 7,
            world: Some(World::Lava),
            view: Some(View::Horizon),
            hour: Some(18.0),
            daylight: Some((8.75, 16.0 + 29.0 / 60.0)),
            ..base
        },
        // A gas giant with its storm, colours as its seed picks them; no
        // rings, so it is the picture from before rings.
        "planet-gas-globe-12" => Params {
            seed: 12,
            world: Some(World::Gas),
            view: Some(View::Globe),
            rings: Some(false),
            ..base
        },
        // A ringed giant at night: the rings lit, the planet's shadow on them.
        "planet-gas-rings-globe-7-h23" => Params {
            seed: 7,
            world: Some(World::Gas),
            view: Some(View::Globe),
            hour: Some(23.0),
            daylight: Some((8.75, 16.0 + 29.0 / 60.0)),
            rings: Some(true),
            ..base
        },
        // A sun at the limb: corona and prominences; the hour does nothing.
        "planet-sun-horizon-4" => Params {
            seed: 4,
            world: Some(World::Sun),
            view: Some(View::Horizon),
            ..base
        },
        // A moon in late light: craters in relief at the terminator.
        "planet-moon-globe-3-h16" => Params {
            seed: 3,
            world: Some(World::Moon),
            view: Some(View::Globe),
            hour: Some(16.0),
            daylight: Some((8.75, 16.0 + 29.0 / 60.0)),
            ..base
        },
        other => panic!("no case {other}"),
    }
}

fn check(name: &str) {
    let (img, what) = planet::render(&case(name), &Cancel::NEVER).unwrap();
    let path = format!("{DIR}/{name}.png");
    if std::env::var_os("GLOAMING_BLESS").is_some() {
        std::fs::create_dir_all(DIR).unwrap();
        gloaming_core::save::save(&img, std::path::Path::new(&path)).unwrap();
        eprintln!("wrote {path} ({what})");
        return;
    }
    let want = pil::open_bytes(std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")));
    assert_eq!(pil::size(&img), pil::size(&want));
    assert!(
        pil::bytes(&img) == pil::bytes(&want),
        "{name} ({what}) differs from {path}"
    );
}

#[test]
fn earth_horizon_classic_light() {
    check("planet-earth-horizon-4127");
}

#[test]
fn neon_globe_at_night() {
    check("planet-neon-globe-7-h21");
}

#[test]
fn lava_into_the_night() {
    check("planet-lava-horizon-7-h18");
}

#[test]
fn gas_giant_with_a_storm() {
    check("planet-gas-globe-12");
}

#[test]
fn ringed_gas_giant_at_night() {
    check("planet-gas-rings-globe-7-h23");
}

#[test]
fn sun_at_the_limb() {
    check("planet-sun-horizon-4");
}

#[test]
fn moon_in_late_light() {
    check("planet-moon-globe-3-h16");
}

#[test]
fn seed_picks_at_sunrise() {
    check("planet-seed-2-h07.5");
}
