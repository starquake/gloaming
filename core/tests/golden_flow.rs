//! The flow pictures against the golden pictures in golden/, with flat grain.
//! Flow had no Python version: the pictures were first written by the Rust
//! renderer with `GLOAMING_BLESS` (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args};
use gloaming_core::flow::{self, Palette, Params, Pattern};
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::{Cancel, palettes};

/// The `flow` options from a MANIFEST.tsv command line.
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
            "--pattern" => p.pattern = Pattern::from_name(value).expect("pattern"),
            "--lines" => p.lines = value.parse().expect("lines"),
            "--swirl" => p.swirl = value.parse().expect("swirl"),
            "--glow" => p.glow = value.parse().expect("glow"),
            "--size" => {
                let (w, h) = value.split_once('x').expect("size");
                (p.width, p.height) = (w.parse().unwrap(), h.parse().unwrap());
            }
            other => panic!("{name}: unknown option {other}"),
        }
    }
    p
}

fn check(name: &str) {
    let p = params(name);
    let (img, what) = flow::render(&p, &Cancel::NEVER).unwrap();
    eprintln!("{name}: {what}");
    if bless(&[(&format!("{name}.png"), &img)]) {
        return;
    }
    let want = golden(&format!("{name}.png"));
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
    seed_3 => "flow-3";
    seed_7 => "flow-7";
    frost_12 => "flow-12-frost";
    dense_5 => "flow-5-dense";
    lazy_pastel_9 => "flow-9-lazy-pastel";
    tall_aurora_21 => "flow-21-tall-aurora";
    full_2 => "flow-2-full", "slow: 7680x2160";
    marble_4 => "flow-4-marble";
    vortex_orchid_6 => "flow-6-vortex-orchid";
    streams_gold_8 => "flow-8-streams-gold";
    magnet_ember_10 => "flow-10-magnet-ember";
    lagoon_3 => "flow-3-lagoon";
    streams_fusion_8 => "flow-8-streams-fusion";
    viridis_5 => "flow-5-viridis";
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let p = Params {
        width: 640,
        height: 180,
        ..Params::default()
    };
    assert!(flow::render(&p, &Cancel::new(&flag)).is_err());
    assert!(flow::render_draft(&p, 160, &Cancel::new(&flag)).is_err());
}

/// Mean difference per channel of two RGB pictures of the same size.
fn mean_diff(a: &pil::Image, b: &pil::Image) -> f64 {
    let (a, b) = (pil::bytes(a), pil::bytes(b));
    let sum: u64 = a
        .iter()
        .zip(&b)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    sum as f64 / a.len() as f64
}

#[test]
fn every_pattern_draws_another_picture() {
    let pictures: Vec<Vec<u8>> = Pattern::ALL
        .iter()
        .map(|&pattern| {
            let p = Params {
                width: 320,
                height: 90,
                seed: 3,
                pattern,
                grain: Grain::Flat,
                ..Params::default()
            };
            pil::bytes(&flow::render(&p, &Cancel::NEVER).unwrap().0)
        })
        .collect();
    for (i, a) in pictures.iter().enumerate() {
        for b in &pictures[i + 1..] {
            assert!(a != b, "two patterns drew the same picture");
        }
    }
}

#[test]
fn a_draft_shows_the_same_field() {
    let at = |seed| Params {
        width: 1920,
        height: 540,
        seed,
        grain: Grain::Flat,
        ..Params::default()
    };
    let (full, _) = flow::render(&at(4), &Cancel::NEVER).unwrap();
    let (draft, _) = flow::render_draft(&at(4), 480, &Cancel::NEVER).unwrap();
    let (other, _) = flow::render_draft(&at(5), 480, &Cancel::NEVER).unwrap();
    assert_eq!(pil::size(&draft), (480, 135));
    let small = pil::resize(&full, 480, 135, Resample::Bilinear);
    let same = mean_diff(&small, &draft);
    let different = mean_diff(&small, &other);
    eprintln!("draft: {same:.2} from the full render, another seed {different:.2}");
    assert!(same * 2.5 < different, "{same} vs {different}");
}
