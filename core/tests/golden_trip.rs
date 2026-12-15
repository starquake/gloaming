//! The trip pictures against the golden pictures in golden/, with flat grain.
//! They were first rendered by the Python script tripgen.py; with
//! `GLOAMING_BLESS` the test writes them from the Rust renderer
//! (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args, stage_c};
use gloaming_core::pil::Grain;
use gloaming_core::trip::{self, Colours, Look, Mirror, Params, Style};
use gloaming_core::{Cancel, palettes};

/// The `trip` options from a MANIFEST.tsv command line.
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
            "--style" => p.style = Some(Style::from_name(value).expect("style")),
            "--palette" => match Colours::from_name(value) {
                Some(own) => p.colours = Some(own),
                None => p.shared = Some(palettes::shared(value).expect("palette")),
            },
            "--look" => p.look = Some(Look::from_name(value).expect("look")),
            "--mirror" => p.mirror = Some(Mirror::from_name(value).expect("mirror")),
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
    let (img, what) = trip::render(&p, &Cancel::NEVER).unwrap();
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
    seed_101 => "trip-101";
    seed_102 => "trip-102";
    seed_103 => "trip-103";
    seed_104 => "trip-104";
    seed_105 => "trip-105";
    seed_106 => "trip-106";
    seed_107 => "trip-107";
    seed_108 => "trip-108";
    seed_109 => "trip-109";
    seed_110 => "trip-110";
    seed_111 => "trip-111";
    seed_112 => "trip-112";
    liquid_7 => "trip-7-liquid";
    plasma_7 => "trip-7-plasma";
    mandala_7 => "trip-7-mandala";
    lava_7 => "trip-7-lava";
    ripple_7 => "trip-7-ripple";
    tunnel_7 => "trip-7-tunnel";
    liquid_bands_7 => "trip-7-liquid-bands";
    liquid_tubes_7 => "trip-7-liquid-tubes";
    liquid_lines_7 => "trip-7-liquid-lines";
    liquid_smooth_7 => "trip-7-liquid-smooth";
    random_palette_xy_9 => "trip-9-random-palette-xy";
    odd_size_x_9 => "trip-9-odd-size-x";
    full_105 => "trip-105-full", "slow: 7680x2160";
    nebula_7 => "trip-7-nebula";
    tunnel_sakura_7 => "trip-7-tunnel-sakura";
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let p = Params {
        width: 640,
        height: 180,
        ..Params::default()
    };
    assert!(trip::render(&p, &Cancel::new(&flag)).is_err());
}
