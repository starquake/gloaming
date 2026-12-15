//! The topo pictures against the golden pictures in golden/, with flat grain.
//! Topo had no Python version: the pictures were first written by the Rust
//! renderer with `GLOAMING_BLESS` (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args};
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::topo::{self, Palette, Params, Terrain};
use gloaming_core::{Cancel, palettes};

/// The `topo` options from a MANIFEST.tsv command line.
fn params(name: &str) -> Params {
    let args = manifest_args(name);
    let mut p = Params {
        grain: Grain::Flat,
        ..Params::default()
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--no-sheet" {
            p.sheet = false;
            continue;
        }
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
            "--terrain" => p.terrain = Terrain::from_name(value).expect("terrain"),
            "--lines" => p.lines = value.parse().expect("lines"),
            "--relief" => p.relief = value.parse().expect("relief"),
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
    let (img, what) = topo::render(&p, &Cancel::NEVER).unwrap();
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
    seed_3 => "topo-3";
    seed_14 => "topo-14";
    glacier_7 => "topo-7-glacier";
    dense_smooth_9 => "topo-9-dense-smooth";
    plain_10 => "topo-10-plain";
    tall_forest_21 => "topo-21-tall-forest";
    wide_2 => "topo-2-wide";
    islands_12 => "topo-12-islands";
    highlands_4_blueprint => "topo-4-highlands-blueprint";
    abyss_3 => "topo-3-abyss";
    islands_peacock_12 => "topo-12-islands-peacock";
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let p = Params {
        width: 640,
        height: 180,
        ..Params::default()
    };
    assert!(topo::render(&p, &Cancel::new(&flag)).is_err());
    assert!(topo::render_draft(&p, 160, &Cancel::new(&flag)).is_err());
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
fn every_terrain_draws_another_picture() {
    let pictures: Vec<Vec<u8>> = Terrain::ALL
        .iter()
        .map(|&terrain| {
            let p = Params {
                width: 320,
                height: 90,
                seed: 3,
                terrain,
                grain: Grain::Flat,
                ..Params::default()
            };
            pil::bytes(&topo::render(&p, &Cancel::NEVER).unwrap().0)
        })
        .collect();
    for (i, a) in pictures.iter().enumerate() {
        for b in &pictures[i + 1..] {
            assert!(a != b, "two terrains drew the same picture");
        }
    }
}

#[test]
fn a_draft_shows_the_same_land() {
    let at = |seed| Params {
        width: 1920,
        height: 540,
        seed,
        palette: Some(Palette::Neon),
        grain: Grain::Flat,
        ..Params::default()
    };
    let (full, _) = topo::render(&at(4), &Cancel::NEVER).unwrap();
    let (draft, _) = topo::render_draft(&at(4), 480, &Cancel::NEVER).unwrap();
    let (other, _) = topo::render_draft(&at(5), 480, &Cancel::NEVER).unwrap();
    assert_eq!(pil::size(&draft), (480, 135));
    let small = pil::resize(&full, 480, 135, Resample::Bilinear);
    let same = mean_diff(&small, &draft);
    let different = mean_diff(&small, &other);
    eprintln!("draft: {same:.2} from the full render, another seed {different:.2}");
    assert!(same * 1.5 < different, "{same} vs {different}");
}
