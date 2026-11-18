//! Stages B and C for synthgen: the golden pictures in golden/ (rendered by
//! reference/synthgen.py with flat grain) against the Rust port.

mod common;

use common::{exact, golden, manifest_args, stage_b, stage_c};
use gloaming_core::Cancel;
use gloaming_core::pil::Grain;
use gloaming_core::synth::{self, Palette, Params, Theme};

/// synthgen.py's options from a MANIFEST.tsv command line.
fn params(name: &str) -> Params {
    let args = manifest_args(name);
    let mut p = Params {
        grain: Grain::Flat,
        ..Params::default()
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .unwrap_or_else(|| panic!("{name}: {flag} needs a value"))
                .as_str()
        };
        match flag.as_str() {
            "--theme" => p.theme = Theme::from_name(value()).expect("theme"),
            "--palette" => p.palette = Palette::from_name(value()).expect("palette"),
            "--seed" => p.seed = value().parse().expect("seed"),
            "--sun-x" => p.sun_x = value().parse().expect("sun-x"),
            "--size" => {
                let (w, h) = value().split_once('x').expect("size");
                (p.width, p.height) = (w.parse().unwrap(), h.parse().unwrap());
            }
            other => panic!("{name}: option {other} is not ported yet"),
        }
    }
    p
}

fn check(name: &str) {
    let p = params(name);
    let layers = synth::draw_layers(&p, &Cancel::NEVER).unwrap();
    let (base, glow, done) = (
        golden(&format!("{name}.base.png")),
        golden(&format!("{name}.glow.png")),
        golden(&format!("{name}.png")),
    );
    stage_b(&format!("{name} base"), &layers.base, &base);
    stage_b(&format!("{name} glow"), &layers.glow, &glow);
    let img = synth::finish(&p, &layers);
    stage_c(name, &img, &done);
    // The port is exact so far; keep it that way.
    exact(&format!("{name} base"), &layers.base, &base);
    exact(&format!("{name} glow"), &layers.glow, &glow);
    exact(name, &img, &done);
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
    ridges_2 => "synth-ridges-2";
    city_7 => "synth-city-7";
    drive_7 => "synth-drive-7";
    road_13 => "synth-road-13";
    drive_7_ember => "synth-drive-7-ember";
    drive_7_ice => "synth-drive-7-ice";
    drive_13_miami => "synth-drive-13-miami";
    road_21_vapor => "synth-road-21-vapor";
    city_7_sunleft => "synth-city-7-sunleft";
    city_7_odd_size => "synth-city-7-odd-size";
    ridges_2_full => "synth-ridges-2-full", "slow: 7680x2160";
    city_7_full => "synth-city-7-full", "slow: 7680x2160";
}
