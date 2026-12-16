//! The swirl pictures against the golden pictures in golden/, with flat
//! grain. Swirl had no Python version: the pictures were first written by
//! the Rust renderer with `GLOAMING_BLESS` (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args};
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::swirl::{self, Palette, Params, Style};
use gloaming_core::{Cancel, palettes};

/// The `swirl` options from a MANIFEST.tsv command line.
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
            "--style" => p.style = Style::from_name(value).expect("style"),
            "--turbulence" => p.turbulence = value.parse().expect("turbulence"),
            "--detail" => p.detail = value.parse().expect("detail"),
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
    let (img, what) = swirl::render(&p, &Cancel::NEVER).unwrap();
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
    seed_7 => "swirl-7";
    tropic_3 => "swirl-3-tropic";
    calm_smooth_5 => "swirl-5-calm-smooth";
    wide_2 => "swirl-2-wide";
    silk_ocean_7 => "swirl-7-silk-ocean";
    ink_acid_7 => "swirl-7-ink-acid";
    storm_tall_ember_4 => "swirl-4-storm-tall-ember";
    orchid_9 => "swirl-9-orchid";
    viridis_7 => "swirl-7-viridis";
    storm_dracula_6 => "swirl-6-storm-dracula";
}

fn small(seed: i64) -> Params {
    Params {
        width: 320,
        height: 90,
        seed,
        grain: Grain::Flat,
        ..Params::default()
    }
}

fn picture(p: &Params) -> Vec<u8> {
    pil::bytes(&swirl::render(p, &Cancel::NEVER).unwrap().0)
}

#[test]
fn cancel_stops_a_render() {
    let flag = std::sync::atomic::AtomicBool::new(true);
    for &style in Style::ALL {
        let p = Params { style, ..small(1) };
        assert!(swirl::render(&p, &Cancel::new(&flag)).is_err());
        assert!(swirl::render_draft(&p, 160, &Cancel::new(&flag)).is_err());
    }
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
fn every_style_draws_another_picture() {
    let pictures: Vec<Vec<u8>> = Style::ALL
        .iter()
        .map(|&style| picture(&Params { style, ..small(3) }))
        .collect();
    for (i, a) in pictures.iter().enumerate() {
        for b in &pictures[i + 1..] {
            assert!(a != b, "two styles drew the same picture");
        }
    }
}

/// No control is ever without effect, so none has to be dimmed: in every
/// style each of them changes the picture, at both ends of its range. At a
/// size where the streaks show.
#[test]
fn every_setting_changes_the_picture_in_every_style() {
    let (w, h) = (480, 270);
    for &style in Style::ALL {
        for seed in [6, 7] {
            let base = Params {
                style,
                palette: Some(Palette::Neon),
                width: w,
                height: h,
                ..small(seed)
            };
            let usual = picture(&base);
            let changed = [
                (
                    "calmer",
                    Params {
                        turbulence: swirl::TURBULENCE.0,
                        ..base.clone()
                    },
                ),
                (
                    "wilder",
                    Params {
                        turbulence: swirl::TURBULENCE.1,
                        ..base.clone()
                    },
                ),
                (
                    "no streaks",
                    Params {
                        detail: swirl::DETAIL.0,
                        ..base.clone()
                    },
                ),
                (
                    "more streaks",
                    Params {
                        detail: swirl::DETAIL.1,
                        ..base.clone()
                    },
                ),
                (
                    "no glow",
                    Params {
                        glow: swirl::GLOW.0,
                        ..base.clone()
                    },
                ),
                (
                    "more glow",
                    Params {
                        glow: swirl::GLOW.1,
                        ..base.clone()
                    },
                ),
                (
                    "palette",
                    Params {
                        palette: Some(Palette::Ember),
                        ..base.clone()
                    },
                ),
                (
                    "seed",
                    Params {
                        seed: seed + 100,
                        ..base.clone()
                    },
                ),
            ];
            for (what, p) in changed {
                let other = pil::from_bytes("RGB", w, h, &picture(&p));
                let diff = mean_diff(&pil::from_bytes("RGB", w, h, &usual), &other);
                assert!(diff > 0.3, "{what} changes too little in {style:?}: {diff}");
            }
        }
    }
}

/// Every palette gives its own picture in every style.
#[test]
fn every_palette_draws_another_picture() {
    for &style in Style::ALL {
        let pictures: Vec<Vec<u8>> = Palette::ALL
            .iter()
            .map(|&palette| {
                picture(&Params {
                    style,
                    palette: Some(palette),
                    ..small(4)
                })
            })
            .collect();
        for (i, a) in pictures.iter().enumerate() {
            for b in &pictures[i + 1..] {
                assert!(a != b, "two palettes drew the same {style:?}");
            }
        }
    }
}

#[test]
fn a_draft_shows_the_same_paint() {
    for &style in Style::ALL {
        let at = |seed| Params {
            width: 1920,
            height: 540,
            seed,
            style,
            palette: Some(Palette::Neon),
            grain: Grain::Flat,
            ..Params::default()
        };
        let (full, in_full) = swirl::render(&at(4), &Cancel::NEVER).unwrap();
        let (draft, in_draft) = swirl::render_draft(&at(4), 480, &Cancel::NEVER).unwrap();
        let (other, _) = swirl::render_draft(&at(5), 480, &Cancel::NEVER).unwrap();
        assert_eq!(pil::size(&draft), (480, 135));
        assert_eq!(in_full, in_draft, "the draft counts other eyes");
        let small = pil::resize(&full, 480, 135, Resample::Bilinear);
        let same = mean_diff(&small, &draft);
        let different = mean_diff(&small, &other);
        eprintln!("{style:?} draft: {same:.2} from the full render, another seed {different:.2}");
        assert!(same * 1.5 < different, "{style:?}: {same} vs {different}");
    }
}

/// One screen shows the left half of what two screens show: the paint is
/// laid out in units of the picture's height, from the left.
#[test]
fn one_screen_is_the_left_half_of_two() {
    for &style in Style::ALL {
        let at = |width| Params {
            width,
            height: 180,
            seed: 9,
            style,
            palette: Some(Palette::Ocean),
            grain: Grain::Flat,
            ..Params::default()
        };
        let (one, _) = swirl::render(&at(320), &Cancel::NEVER).unwrap();
        let (two, _) = swirl::render(&at(640), &Cancel::NEVER).unwrap();
        // Away from the edges.
        let left = pil::crop(&two, 100, 40, 220, 140);
        let middle = pil::crop(&one, 100, 40, 220, 140);
        let (other, _) = swirl::render(
            &Params {
                seed: 10,
                ..at(320)
            },
            &Cancel::NEVER,
        )
        .unwrap();
        let same = mean_diff(&left, &middle);
        let different = mean_diff(&pil::crop(&other, 100, 40, 220, 140), &middle);
        eprintln!("{style:?}: {same:.2} between one screen and two, another seed {different:.2}");
        assert!(same * 2.0 < different, "{style:?}: {same} vs {different}");
    }
}

#[test]
fn any_size_and_shape_can_be_drawn() {
    for &style in Style::ALL {
        for (width, height) in [(4, 4), (16, 16), (2000, 16), (16, 2000), (4000, 4)] {
            let p = Params {
                width,
                height,
                style,
                ..small(2)
            };
            let (img, _) = swirl::render(&p, &Cancel::NEVER).unwrap();
            assert_eq!(pil::size(&img), (width, height));
            swirl::render_draft(&p, 8, &Cancel::NEVER).unwrap();
        }
    }
}

/// Wide and tall pictures are filled with paint from edge to edge: no
/// end of them is one flat colour.
#[test]
fn a_wide_picture_is_filled() {
    for &style in Style::ALL {
        let p = Params {
            width: 2400,
            height: 60,
            style,
            ..small(5)
        };
        let (img, _) = swirl::render(&p, &Cancel::NEVER).unwrap();
        let bytes = pil::bytes(&img);
        let end: Vec<u8> = (10..50usize)
            .flat_map(|y| (2000..2390usize).map(move |x| (y * 2400 + x) * 3))
            .map(|at| bytes[at].max(bytes[at + 1]).max(bytes[at + 2]))
            .collect();
        let (lo, hi) = (end.iter().min().unwrap(), end.iter().max().unwrap());
        assert!(hi - lo > 40, "{style:?}: the right end is flat ({lo}-{hi})");
    }
}
