//! The studio's pictures against the golden pictures in golden/, with flat
//! grain: every style of every set, first written by the Rust renderer
//! with `GLOAMING_BLESS` (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{GOLDEN, bless, exact, golden, manifest_args};
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::studio::{self, Params, SETS, Set};
use gloaming_core::{Cancel, palettes};
use std::sync::atomic::AtomicBool;

/// The options from a MANIFEST.tsv command line.
fn params(set: &'static Set, name: &str) -> Params {
    let mut args = manifest_args(name);
    let off = set.switch.map(|switch| format!("--{}", switch.off));
    let all = args.len();
    args.retain(|arg| Some(arg) != off.as_ref());
    let mut p = Params {
        grain: Grain::Flat,
        switch: args.len() == all,
        ..Params::new(set)
    };
    for pair in args.chunks(2) {
        let [flag, value] = pair else {
            panic!("{name}: {pair:?} needs a value")
        };
        match flag.as_str() {
            "--seed" => p.seed = value.parse().expect("seed"),
            "--palette" => match set.palette(value) {
                Some(own) => p.palette = Some(own),
                None => p.shared = Some(palettes::shared(value).expect("palette")),
            },
            "--style" => p.style = set.style(value).expect("style"),
            "--size" => {
                let (w, h) = value.split_once('x').expect("size");
                (p.width, p.height) = (w.parse().unwrap(), h.parse().unwrap());
            }
            slider => {
                let key = slider.trim_start_matches("--");
                let at = set.sliders.iter().position(|s| s.key == key);
                p.sliders[at.unwrap_or_else(|| panic!("{name}: unknown option {slider}"))] =
                    value.parse().unwrap();
            }
        }
    }
    p
}

/// Every picture of a set in the manifest.
fn check(id: &str) {
    let set = studio::set(id).unwrap();
    let manifest = std::fs::read_to_string(format!("{GOLDEN}/MANIFEST.tsv")).unwrap();
    let names: Vec<&str> = manifest
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(_, args)| args.split(' ').next() == Some(id))
        .map(|(file, _)| file.trim_end_matches(".png"))
        .collect();
    let mut styles: Vec<usize> = Vec::new();
    for name in names {
        let p = params(set, name);
        styles.push(p.style);
        let (img, what) = studio::render(&p, &Cancel::NEVER).unwrap();
        eprintln!("{name}: {what}");
        if !bless(&[(&format!("{name}.png"), &img)]) {
            exact(name, &img, &golden(&format!("{name}.png")));
        }
    }
    for (n, style) in set.styles.iter().enumerate() {
        assert!(styles.contains(&n), "{id}: no picture of {}", style.name);
    }
}

macro_rules! cases {
    ($($id:ident)*) => {
        $(#[test]
        fn $id() {
            check(stringify!($id));
        })*

        mod every_choice_is_seen {
            $(#[test]
            fn $id() {
                super::every_choice_is_seen(stringify!($id));
            })*
        }

        #[test]
        fn every_set_has_a_test() {
            assert_eq!(SETS.map(|s| s.id), [$(stringify!($id)),*]);
        }
    };
}

cases! {
    dunes karst reliquary bismuth medusa lanterns vault habitat paradox orrery
    koi silk storm meadow ice canyon poster atoll blossom circuit
    cats lasers cosmos arcade outpost voxels prompt terminal micro vacuum
}

fn small(set: &'static Set, seed: i64) -> Params {
    Params {
        width: 240,
        height: 68,
        seed,
        palette: Some(0),
        grain: Grain::Flat,
        ..Params::new(set)
    }
}

fn mean_diff(a: &pil::Image, b: &pil::Image) -> f64 {
    let (a, b) = (pil::bytes(a), pil::bytes(b));
    assert_eq!(a.len(), b.len());
    let sum: u64 = a.iter().zip(b).map(|(x, y)| u64::from(x.abs_diff(y))).sum();
    sum as f64 / a.len() as f64
}

/// Every slider, seed, style and palette changes the picture.
fn every_choice_is_seen(id: &str) {
    let set = studio::set(id).unwrap();
    let draw = |p: &Params| studio::render(p, &Cancel::NEVER).unwrap().0;
    let usual = draw(&small(set, 3));
    let differs = |what: &str, p: &Params| {
        let by = mean_diff(&usual, &draw(p));
        eprintln!("{} {what}: {by:.2}", set.id);
        assert!(by > 0.25, "{} {what}: only {by:.3}", set.id);
    };
    differs("seed", &small(set, 4));
    for style in 1..set.styles.len() {
        let name = set.styles[style].name;
        differs(
            name,
            &Params {
                style,
                ..small(set, 3)
            },
        );
    }
    for (n, own) in set.palettes.iter().enumerate().skip(1) {
        let palette = Some(n);
        differs(
            own.name,
            &Params {
                palette,
                ..small(set, 3)
            },
        );
    }
    let shared = palettes::shared("viridis");
    let palette = None;
    differs(
        "viridis",
        &Params {
            palette,
            shared,
            ..small(set, 3)
        },
    );
    for (n, slider) in set.sliders.iter().enumerate() {
        // In one style or another, if need be larger: some are about
        // detail too fine for a small picture.
        let most = |width, height| {
            (0..set.styles.len())
                .map(|style| {
                    let at = |value: f64| {
                        let mut p = Params {
                            width,
                            height,
                            style,
                            ..small(set, 3)
                        };
                        p.sliders[n] = value;
                        draw(&p)
                    };
                    mean_diff(&at(slider.min), &at(slider.max))
                })
                .fold(0.0, f64::max)
        };
        let by = most(240, 68);
        let by = if by > 0.4 { by } else { most(960, 270) };
        eprintln!("{} {}: {by:.2}", set.id, slider.key);
        assert!(by > 0.4, "{} {}: only {by:.3}", set.id, slider.key);
    }
}

/// A set's switch takes something out and leaves the rest as it is.
#[test]
fn a_switch_takes_out_one_thing() {
    for set in SETS.into_iter().filter(|s| s.switch.is_some()) {
        let mut seen = 0;
        for seed in 1..=4 {
            let at = |switch| Params {
                width: 960,
                height: 270,
                switch,
                ..small(set, seed)
            };
            let draw = |p: &Params| studio::render(p, &Cancel::NEVER).unwrap().0;
            let (with, without) = (draw(&at(true)), draw(&at(false)));
            let (with, without) = (pil::bytes(&with), pil::bytes(&without));
            let clearly = with
                .iter()
                .zip(without)
                .filter(|(a, b)| a.abs_diff(*b) > 8)
                .count() as f64
                / with.len() as f64;
            eprintln!("{} {seed}: {:.3}% differs", set.id, clearly * 100.0);
            assert!(clearly < 0.02, "{} {seed}: {clearly}", set.id);
            seen += i32::from(clearly > 0.0002);
        }
        assert!(seen >= 3, "{}: seen in {seen} of 4 pictures", set.id);
    }
}

/// A draft is the same picture, smaller.
#[test]
fn a_draft_looks_like_the_full_render() {
    for set in SETS {
        let at = |seed| Params {
            width: 960,
            height: 270,
            ..small(set, seed)
        };
        let (full, in_full) = studio::render(&at(4), &Cancel::NEVER).unwrap();
        let (draft, in_draft) = studio::render_draft(&at(4), 480, &Cancel::NEVER).unwrap();
        let (other, _) = studio::render_draft(&at(5), 480, &Cancel::NEVER).unwrap();
        assert_eq!(pil::size(&draft), (480, 135));
        assert_eq!(in_full, in_draft);
        let half = pil::resize(&full, 480, 135, Resample::Bilinear);
        let (same, different) = (mean_diff(&half, &draft), mean_diff(&half, &other));
        eprintln!(
            "{}: {same:.2} from the full render, another seed {different:.2}",
            set.id
        );
        assert!(same * 1.5 < different, "{}: {same} vs {different}", set.id);
    }
}

#[test]
fn any_size_and_shape_can_be_drawn() {
    for set in SETS {
        for style in 0..set.styles.len() {
            for (width, height) in [(4, 4), (16, 16), (600, 16), (16, 600), (1200, 4)] {
                let p = Params {
                    width,
                    height,
                    style,
                    ..small(set, 2)
                };
                let (img, _) = studio::render(&p, &Cancel::NEVER).unwrap();
                assert_eq!(pil::size(&img), (width, height));
                studio::render_draft(&p, 8, &Cancel::NEVER).unwrap();
            }
        }
    }
}

/// Every built-in slider place gives a picture: not black, not white, and
/// not of one colour.
#[test]
fn the_ends_of_the_sliders_still_give_a_picture() {
    for set in SETS {
        for style in 0..set.styles.len() {
            for low in [true, false] {
                let p = Params {
                    style,
                    sliders: set
                        .sliders
                        .each_ref()
                        .map(|s| if low { s.min } else { s.max }),
                    ..small(set, 11)
                };
                let (img, _) = studio::render(&p, &Cancel::NEVER).unwrap();
                let bytes = pil::bytes(&img);
                let mean = bytes.iter().map(|b| f64::from(*b)).sum::<f64>() / bytes.len() as f64;
                let spread = bytes
                    .iter()
                    .map(|b| (f64::from(*b) - mean).abs())
                    .sum::<f64>()
                    / bytes.len() as f64;
                let name = set.styles[style].name;
                eprintln!("{} {name} {low}: {mean:.0} ± {spread:.0}", set.id);
                assert!(
                    (4.0..235.0).contains(&mean),
                    "{} {name} {low}: {mean}",
                    set.id
                );
                assert!(spread > 3.0, "{} {name} {low}: ± {spread}", set.id);
            }
        }
    }
}

#[test]
fn a_cancelled_render_stops() {
    let flag = AtomicBool::new(true);
    for set in SETS {
        assert!(studio::render(&small(set, 1), &Cancel::new(&flag)).is_err());
    }
}
