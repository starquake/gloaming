//! Stages B and C for the synthwave scenes: the Rust renderer against the
//! golden pictures in golden/, with flat grain. The pictures were first
//! rendered by the Python script synthgen.py, the vector layers saved as
//! `<name>.base.png` and `<name>.glow.png`; with `GLOAMING_BLESS` the test
//! writes all three from the Rust renderer (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args, stage_b, stage_c};
use gloaming_core::pil::Grain;
use gloaming_core::synth::{self, Palette, Params, Theme};
use gloaming_core::{Cancel, palettes};

/// The `synth` options from a MANIFEST.tsv command line.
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
            "--palette" => {
                let value = value();
                match Palette::from_name(value) {
                    Some(own) => p.palette = own,
                    None => p.shared = Some(palettes::shared(value).expect("palette")),
                }
            }
            "--seed" => p.seed = value().parse().expect("seed"),
            "--sun-x" => p.sun_x = value().parse().expect("sun-x"),
            "--size" => {
                let (w, h) = value().split_once('x').expect("size");
                (p.width, p.height) = (w.parse().unwrap(), h.parse().unwrap());
            }
            "--hour" => p.hour = Some(value().parse().expect("hour")),
            "--daylight" => p.daylight = Some(synth::parse_daylight(value()).expect("daylight")),
            "--car" => p.car = true,
            "--fx" => p.fx = synth::FxSet::parse(value()).expect("fx"),
            other => panic!("{name}: option {other} is not ported yet"),
        }
    }
    p
}

fn check(name: &str) {
    let p = params(name);
    let layers = synth::draw_layers(&p, &Cancel::NEVER).unwrap();
    let img = synth::finish(&p, &layers);
    if bless(&[
        (&format!("{name}.base.png"), &layers.base),
        (&format!("{name}.glow.png"), &layers.glow),
        (&format!("{name}.png"), &img),
    ]) {
        return;
    }
    let (base, glow, done) = (
        golden(&format!("{name}.base.png")),
        golden(&format!("{name}.glow.png")),
        golden(&format!("{name}.png")),
    );
    stage_b(&format!("{name} base"), &layers.base, &base);
    stage_b(&format!("{name} glow"), &layers.glow, &glow);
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
    ridges_2_h12_default_day => "synth-ridges-2-h12-default-day";
    ridges_2_h23_default_day => "synth-ridges-2-h23-default-day";
    city_7_h22_day => "synth-city-7-h22-day";
    drive_13_h03 => "synth-drive-13-h03";
    road_21_vapor_h08_40_day => "synth-road-21-vapor-h08.40-day";
    city_7_sunleft_h01 => "synth-city-7-sunleft-h01";
    drive_7_car => "synth-drive-7-car";
    city_7_fx => "synth-city-7-fx";
    drive_7_car_fx => "synth-drive-7-car-fx";
    road_13_car_fx => "synth-road-13-car-fx";
    drive_7_fx_wet => "synth-drive-7-fx-wet";
    drive_7_fx_haze => "synth-drive-7-fx-haze";
    drive_7_fx_sky => "synth-drive-7-fx-sky";
    drive_7_fx_palms => "synth-drive-7-fx-palms";
    drive_7_fx_city => "synth-drive-7-fx-city";
    drive_7_fx_stars => "synth-drive-7-fx-stars";
    drive_7_fx_mountain => "synth-drive-7-fx-mountain";
    drive_7_fx_retro => "synth-drive-7-fx-retro";
    drive_7_fx_teal => "synth-drive-7-fx-teal";
    city_7_fx_h00_00 => "synth-city-7-fx-h00.00";
    city_7_fx_h03_00 => "synth-city-7-fx-h03.00";
    city_7_fx_h07_50 => "synth-city-7-fx-h07.50";
    city_7_fx_h08_75 => "synth-city-7-fx-h08.75";
    city_7_fx_h09_50 => "synth-city-7-fx-h09.50";
    city_7_fx_h12_50 => "synth-city-7-fx-h12.50";
    city_7_fx_h15_50 => "synth-city-7-fx-h15.50";
    city_7_fx_h16_50 => "synth-city-7-fx-h16.50";
    city_7_fx_h17_25 => "synth-city-7-fx-h17.25";
    city_7_fx_h19_00 => "synth-city-7-fx-h19.00";
    city_7_fx_h22_00 => "synth-city-7-fx-h22.00";
    drive_7_car_fx_h03_00 => "synth-drive-7-car-fx-h03.00";
    drive_7_car_fx_h08_75 => "synth-drive-7-car-fx-h08.75";
    drive_7_car_fx_h12_50 => "synth-drive-7-car-fx-h12.50";
    drive_7_car_fx_h16_50 => "synth-drive-7-car-fx-h16.50";
    drive_7_car_fx_h21_00 => "synth-drive-7-car-fx-h21.00";
    city_7_fx_h16_50_full => "synth-city-7-fx-h16.50-full", "slow: 7680x2160";
    drive_7_car_fx_full => "synth-drive-7-car-fx-full", "slow: 7680x2160";
    city_7_fx_full => "synth-city-7-fx-full", "slow: 7680x2160";
    drive_7_dusk => "synth-drive-7-dusk";
    city_7_cobalt => "synth-city-7-cobalt";
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let p = Params {
        width: 192,
        height: 54,
        ..Params::default()
    };
    assert_eq!(
        synth::render(&p, &Cancel::new(&flag)).err(),
        Some(gloaming_core::RenderError::Cancelled)
    );
}
