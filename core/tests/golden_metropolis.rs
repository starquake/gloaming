//! The metropolis pictures against the golden pictures in golden/, with flat
//! grain. Metropolis had no Python version: the pictures were first written by the Rust
//! renderer with `GLOAMING_BLESS` (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args};
use gloaming_core::Cancel;
use gloaming_core::metropolis::{self, District, Palette, Params};
use gloaming_core::pil::{self, Grain, Resample};

/// The `metropolis` options from a MANIFEST.tsv command line.
fn params(name: &str) -> Params {
    let args = manifest_args(name);
    let mut p = Params {
        grain: Grain::Flat,
        ..Params::default()
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--no-traffic" => p.traffic = false,
            "--no-flying" => p.flying = false,
            "--no-hyperloop" => p.hyperloop = false,
            _ => {}
        }
        if flag.starts_with("--no-") {
            continue;
        }
        let value = it
            .next()
            .unwrap_or_else(|| panic!("{name}: {flag} needs a value"))
            .as_str();
        match flag.as_str() {
            "--seed" => p.seed = value.parse().expect("seed"),
            "--palette" => p.palette = Some(Palette::from_name(value).expect("palette")),
            "--district" => p.district = District::from_name(value).expect("district"),
            "--height" => p.height_scale = value.parse().expect("height"),
            "--lights" => p.lights = value.parse().expect("lights"),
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
    let (img, what) = metropolis::render(&p, &Cancel::NEVER).unwrap();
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
    seed_3 => "metropolis-3";
    seed_14 => "metropolis-14";
    ice_7 => "metropolis-7-ice";
    tall_bright_9 => "metropolis-9-tall-bright";
    plain_10 => "metropolis-10-plain";
    tall_toxic_21 => "metropolis-21-tall-toxic";
    wide_2 => "metropolis-2-wide";
    highrise_12 => "metropolis-12-highrise";
    harbour_4_mono => "metropolis-4-harbour-mono";
}

fn small(seed: i64) -> Params {
    Params {
        width: 480,
        height: 270,
        seed,
        grain: Grain::Flat,
        ..Params::default()
    }
}

fn picture(p: &Params) -> Vec<u8> {
    pil::bytes(&metropolis::render(p, &Cancel::NEVER).unwrap().0)
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    let p = small(1);
    assert!(metropolis::render(&p, &Cancel::new(&flag)).is_err());
    assert!(metropolis::render_draft(&p, 160, &Cancel::new(&flag)).is_err());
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
fn every_district_draws_another_picture() {
    let pictures: Vec<Vec<u8>> = District::ALL
        .iter()
        .map(|&district| {
            picture(&Params {
                district,
                ..small(3)
            })
        })
        .collect();
    for (i, a) in pictures.iter().enumerate() {
        for b in &pictures[i + 1..] {
            assert!(a != b, "two districts drew the same picture");
        }
    }
}

/// No control is ever without effect, so none has to be dimmed: in every
/// district each of them changes the picture.
#[test]
fn every_setting_changes_the_picture_in_every_district() {
    for &district in District::ALL {
        let base = Params {
            district,
            ..small(6)
        };
        let usual = picture(&base);
        let changed = [
            (
                "height",
                Params {
                    height_scale: 1.6,
                    ..base.clone()
                },
            ),
            (
                "lights",
                Params {
                    lights: 1.0,
                    ..base.clone()
                },
            ),
            (
                "glow",
                Params {
                    glow: 0.0,
                    ..base.clone()
                },
            ),
            (
                "traffic",
                Params {
                    traffic: false,
                    ..base.clone()
                },
            ),
            // What the Traffic switch of the apps does.
            (
                "all traffic",
                Params {
                    traffic: false,
                    flying: false,
                    ..base.clone()
                },
            ),
            (
                "flying",
                Params {
                    flying: false,
                    ..base.clone()
                },
            ),
            (
                "hyperloop",
                Params {
                    hyperloop: false,
                    ..base.clone()
                },
            ),
            (
                "palette",
                Params {
                    palette: Some(Palette::Mono),
                    ..base.clone()
                },
            ),
        ];
        for (what, p) in changed {
            assert!(
                picture(&p) != usual,
                "{what} changes nothing in {district:?}"
            );
        }
    }
}

#[test]
fn a_draft_shows_the_same_city() {
    let at = |seed| Params {
        width: 1920,
        height: 540,
        seed,
        palette: Some(Palette::Neon),
        grain: Grain::Flat,
        ..Params::default()
    };
    let (full, in_full) = metropolis::render(&at(4), &Cancel::NEVER).unwrap();
    let (draft, in_draft) = metropolis::render_draft(&at(4), 480, &Cancel::NEVER).unwrap();
    let (other, _) = metropolis::render_draft(&at(5), 480, &Cancel::NEVER).unwrap();
    assert_eq!(pil::size(&draft), (480, 135));
    assert_eq!(in_full, in_draft, "the draft counts another city");
    let small = pil::resize(&full, 480, 135, Resample::Bilinear);
    let same = mean_diff(&small, &draft);
    let different = mean_diff(&small, &other);
    eprintln!("draft: {same:.2} from the full render, another seed {different:.2}");
    assert!(same * 1.5 < different, "{same} vs {different}");
}

/// Between the tallest towers no street is in sight, and the cars in them
/// alone would change nothing: the apps' Traffic switch takes what flies too.
#[test]
fn the_traffic_shows_among_the_tallest_towers() {
    for seed in [1, 3, 4, 5, 6, 7, 8, 11] {
        let with = Params {
            district: District::Highrise,
            height_scale: 1.6,
            ..small(seed)
        };
        let without = Params {
            traffic: false,
            flying: false,
            ..with.clone()
        };
        let (a, _) = metropolis::render(&with, &Cancel::NEVER).unwrap();
        let (b, _) = metropolis::render(&without, &Cancel::NEVER).unwrap();
        assert!(
            pil::bytes(&a) != pil::bytes(&b),
            "seed {seed}: no traffic in sight"
        );
    }
}

/// Among the towers of Highrise a tube near the ground would be out of
/// sight, and its switch would change nothing: there it runs over the roofs.
#[test]
fn the_hyperloop_shows_among_the_tallest_towers() {
    for seed in [12, 30, 40, 43] {
        let with = Params {
            district: District::Highrise,
            height_scale: 1.6,
            ..small(seed)
        };
        let without = Params {
            hyperloop: false,
            ..with.clone()
        };
        let (a, _) = metropolis::render(&with, &Cancel::NEVER).unwrap();
        let (b, _) = metropolis::render(&without, &Cancel::NEVER).unwrap();
        assert!(
            pil::bytes(&a) != pil::bytes(&b),
            "seed {seed}: no hyperloop in sight"
        );
    }
}

/// A picture far wider than any desktop is still a city from edge to edge.
#[test]
fn a_very_wide_picture_is_filled() {
    let p = Params {
        width: 4000,
        height: 40,
        glow: 0.0,
        ..small(5)
    };
    let (img, _) = metropolis::render(&p, &Cancel::NEVER).unwrap();
    let bytes = pil::bytes(&img);
    // The brightest pixel of the last tenth: a lit window or a lamp.
    let brightest = (0..40usize)
        .flat_map(|y| (3600..4000usize).map(move |x| (y * 4000 + x) * 3))
        .map(|at| bytes[at].max(bytes[at + 1]).max(bytes[at + 2]))
        .max()
        .unwrap();
    assert!(brightest > 120, "the right end is dark ({brightest})");
}

#[test]
fn any_size_and_shape_can_be_drawn() {
    for (width, height) in [(4, 4), (16, 16), (2000, 16), (16, 2000), (4000, 4)] {
        let p = Params {
            width,
            height,
            ..small(2)
        };
        let (img, _) = metropolis::render(&p, &Cancel::NEVER).unwrap();
        assert_eq!(pil::size(&img), (width, height));
        metropolis::render_draft(&p, 8, &Cancel::NEVER).unwrap();
    }
}
