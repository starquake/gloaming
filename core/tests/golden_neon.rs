//! The neon pictures against the golden pictures in golden/, with flat grain.
//! They were first rendered by the Python script neongen.py; with
//! `GLOAMING_BLESS` the test writes them from the Rust renderer
//! (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args, stage_c};
use gloaming_core::neon::{self, Palette, Params, Shape};
use gloaming_core::pil::Grain;
use gloaming_core::{Cancel, palettes};

/// The `neon` options from a MANIFEST.tsv command line.
fn params(name: &str) -> Params {
    let args = manifest_args(name);
    let mut p = Params {
        grain: Grain::Flat,
        ..Params::default()
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .unwrap_or_else(|| panic!("{name}: {flag} needs a value"))
            .as_str();
        match flag.as_str() {
            "--seed" => p.seed = value.parse().expect("seed"),
            "--palette" => match Palette::from_name(value) {
                Some(own) => p.palette = Some(own),
                None => p.shared = Some(palettes::shared(value).expect("palette")),
            },
            "--shapes" => p.shapes = Some(Shape::parse_list(value).expect("shapes")),
            "--objects" => p.objects = value.parse().expect("objects"),
            "--echo" => p.echo = value.parse().expect("echo"),
            "--size" => {
                let (w, h) = value.split_once('x').expect("size");
                (p.width, p.height) = (w.parse().unwrap(), h.parse().unwrap());
            }
            other => panic!("{name}: option {other} is not ported"),
        }
    }
    p
}

fn check(name: &str) {
    let p = params(name);
    let (img, what) = neon::render(&p, &Cancel::NEVER).unwrap();
    eprintln!("{name}: {what}");
    if bless(&[(&format!("{name}.png"), &img)]) {
        return;
    }
    let want = golden(&format!("{name}.png"));
    stage_c(name, &img, &want);
    exact(name, &img, &want);
}

macro_rules! cases {
    ($($test:ident => $name:literal $(, $slow:literal)?;)*) => {$(
        #[test]
        $(#[ignore = $slow])?
        fn $test() {
            check($name);
        }
    )*};
}

cases! {
    seed_201 => "neon-201";
    seed_202 => "neon-202";
    seed_203 => "neon-203";
    seed_204 => "neon-204";
    seed_205 => "neon-205";
    seed_206 => "neon-206";
    ice_cubes_203 => "neon-203-ice-cubes";
    full_203 => "neon-203-full", "slow: 7680x2160";
    citrus_203 => "neon-203-citrus";
    nebula_204 => "neon-204-nebula";
    dracula_205 => "neon-205-dracula";
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let p = Params {
        width: 640,
        height: 180,
        ..Params::default()
    };
    assert!(neon::render(&p, &Cancel::new(&flag)).is_err());
}
