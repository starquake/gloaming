//! The metropolis pictures against the golden pictures in golden/, with flat
//! grain. Metropolis had no Python version: the pictures were first written by the Rust
//! renderer with `GLOAMING_BLESS` (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use common::{bless, exact, golden, manifest_args};
use gloaming_core::metropolis::{self, District, Fx, FxSet, Palette, Params};
use gloaming_core::pil::{self, Grain, Resample};
use gloaming_core::{Cancel, palettes};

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
            "--palette" => match Palette::from_name(value) {
                Some(own) => p.palette = Some(own),
                None => p.shared = Some(palettes::shared(value).expect("palette")),
            },
            "--district" => p.district = District::from_name(value).expect("district"),
            "--height" => p.height_scale = value.parse().expect("height"),
            "--lights" => p.lights = value.parse().expect("lights"),
            "--glow" => p.glow = value.parse().expect("glow"),
            "--hour" => p.hour = Some(value.parse().expect("hour")),
            "--fx" => p.fx = FxSet::parse(value).expect("fx"),
            "--daylight" => {
                let hm = |t: &str| {
                    let (h, m) = t.split_once(':').expect("hh:mm");
                    h.parse::<f64>().unwrap() + m.parse::<f64>().unwrap() / 60.0
                };
                let (rise, set) = value.split_once('-').expect("daylight");
                p.daylight = Some((hm(rise), hm(set)));
            }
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
    noon_6 => "metropolis-6-noon";
    harbour_dusk_5 => "metropolis-5-harbour-dusk";
    small_hours_8 => "metropolis-8-small-hours";
    cyber_3 => "metropolis-3-cyber";
    harbour_twilight_dusk_5 => "metropolis-5-harbour-twilight-dusk";
    all_extras_7 => "metropolis-7-fx";
    harbour_rain_3 => "metropolis-3-harbour-rain-bokeh";
    highrise_haze_noon_3 => "metropolis-3-highrise-haze-noon";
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

/// No extra is ever without effect either: each changes the picture in
/// every district, by night, at noon and in the small hours, with and
/// without the glow. And each has its own dice: with all the others on it
/// still changes the picture, and none of them is drawn without being set.
#[test]
fn every_extra_changes_the_picture_everywhere() {
    // Upright and low-built too, where a searchlight is hardest to find.
    for &district in District::ALL {
        for seed in [6, 7, 15] {
            for hour in [None, Some(12.0)] {
                let base = Params {
                    width: 270,
                    height: 480,
                    seed,
                    district,
                    hour,
                    height_scale: 0.5,
                    grain: Grain::Flat,
                    ..Params::default()
                };
                let plain = picture(&base);
                for fx in Fx::ALL {
                    let one = picture(&Params {
                        fx: FxSet::NONE.with(fx),
                        ..base.clone()
                    });
                    assert!(
                        one != plain,
                        "{} changes nothing in an upright {} {seed} at {hour:?}",
                        fx.name(),
                        district.name()
                    );
                }
            }
        }
    }
    for &district in District::ALL {
        for hour in [None, Some(12.0), Some(3.5)] {
            for glow in [1.0, 0.0] {
                let base = Params {
                    district,
                    hour,
                    glow,
                    ..small(6)
                };
                let plain = picture(&base);
                let all = picture(&Params {
                    fx: FxSet::ALL,
                    ..base.clone()
                });
                for fx in Fx::ALL {
                    let what = format!(
                        "{} in {} at {hour:?}, glow {glow}",
                        fx.name(),
                        district.name()
                    );
                    let one = picture(&Params {
                        fx: FxSet::NONE.with(fx),
                        ..base.clone()
                    });
                    assert!(one != plain, "{what} changes nothing");
                    let others = Fx::ALL
                        .into_iter()
                        .filter(|f| *f != fx)
                        .fold(FxSet::NONE, FxSet::with);
                    let rest = picture(&Params {
                        fx: others,
                        ..base.clone()
                    });
                    assert!(rest != all, "{what} changes nothing among the others");
                }
            }
        }
    }
}

/// With the extras on a day still fades from frame to frame, through
/// midnight too, and a draft shows the picture of the full size.
#[test]
fn the_extras_follow_the_clock_smoothly() {
    let at = |hour: f64| {
        metropolis::render(
            &Params {
                district: District::Harbour,
                hour: Some(hour),
                fx: FxSet::ALL,
                ..small(3)
            },
            &Cancel::NEVER,
        )
        .unwrap()
        .0
    };
    let mut hour = 0.0;
    while hour < 24.0 {
        let step = mean_diff(&at(hour), &at(hour + 1.0 / 6.0));
        assert!(step < 10.0, "{hour:.2}: ten minutes change {step:.2}");
        hour += 0.5;
    }
    assert_eq!(pil::bytes(&at(0.0)), pil::bytes(&at(24.0)));
    let p = Params {
        width: 1920,
        height: 1080,
        fx: FxSet::ALL,
        ..small(3)
    };
    let full = metropolis::render(&p, &Cancel::NEVER).unwrap().0;
    let draft = metropolis::render_draft(&p, 480, &Cancel::NEVER).unwrap().0;
    let shrunk = pil::resize(&full, 480, 270, Resample::Bilinear);
    let off = mean_diff(&draft, &shrunk);
    assert!(off < 6.0, "the draft is {off:.2} from the picture");
    // Colour fringes are as slight in a draft as in the picture.
    let fringed = Params {
        fx: FxSet::NONE.with(Fx::Aberration),
        hour: Some(12.0),
        ..p.clone()
    };
    let plain = Params {
        fx: FxSet::NONE,
        ..fringed.clone()
    };
    let gap = |p: &Params| {
        let full = metropolis::render(p, &Cancel::NEVER).unwrap().0;
        let draft = metropolis::render_draft(p, 480, &Cancel::NEVER).unwrap().0;
        mean_diff(&draft, &pil::resize(&full, 480, 270, Resample::Bilinear))
    };
    let (with, without) = (gap(&fringed), gap(&plain));
    assert!(
        with < without + 1.0,
        "fringes: {with:.2} against {without:.2}"
    );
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

/// How bright a picture is: the mean of its bytes.
fn brightness(p: &Params) -> f64 {
    let bytes = picture(p);
    bytes.iter().map(|&b| f64::from(b)).sum::<f64>() / bytes.len() as f64
}

/// The hour is the city's light: bright at noon, lit in the evening, dark
/// and mostly asleep in the small hours; without one it is the classic
/// night, which no hour gives.
#[test]
fn the_hour_lights_the_city() {
    for &district in District::ALL {
        let at = |hour: f64| Params {
            district,
            hour: Some(hour),
            ..small(7)
        };
        let (noon, evening, small_hours) = (
            brightness(&at(12.0)),
            brightness(&at(21.0)),
            brightness(&at(3.5)),
        );
        assert!(
            noon > evening * 1.4,
            "{district:?}: noon {noon:.1}, evening {evening:.1}"
        );
        assert!(
            evening > small_hours * 1.15,
            "{district:?}: evening {evening:.1}, small hours {small_hours:.1}"
        );
        let classic = picture(&Params {
            district,
            ..small(7)
        });
        for hour in [0.0, 3.5, 12.0, 21.0] {
            assert!(
                picture(&at(hour)) != classic,
                "{district:?}: {hour} is the classic"
            );
        }
        // The day ends where it began.
        assert_eq!(picture(&at(0.0)), picture(&at(24.0)));
    }
}

/// Ten minutes change the picture a little everywhere on the clock, and
/// nowhere a lot: a day cycle fades from frame to frame.
#[test]
fn the_hours_run_smoothly() {
    let at = |hour: f64| {
        metropolis::render(
            &Params {
                hour: Some(hour),
                ..small(3)
            },
            &Cancel::NEVER,
        )
        .unwrap()
        .0
    };
    let mut hour = 0.0;
    while hour < 24.0 {
        let step = mean_diff(&at(hour), &at(hour + 1.0 / 6.0));
        assert!(step < 10.0, "{hour:.2}: ten minutes change {step:.2}");
        hour += 0.5;
    }
    assert!(mean_diff(&at(12.0), &at(0.0)) > 40.0);
}

/// A late sunset does not make midnight a jump, and a quarter of an hour
/// switches windows on and off without rebuilding a tower.
#[test]
fn midnight_and_a_quarter_of_an_hour_are_small_steps() {
    let at = |hour: f64, daylight| {
        metropolis::render(
            &Params {
                district: District::Highrise,
                hour: Some(hour),
                daylight,
                glow: 0.0,
                ..small(3)
            },
            &Cancel::NEVER,
        )
        .unwrap()
        .0
    };
    let late = Some((3.5, 23.0));
    let jump = mean_diff(&at(23.999, late), &at(0.001, late));
    assert!(jump < 0.05, "midnight changes {jump:.3}");
    let quarter = mean_diff(&at(22.0, None), &at(22.25, None));
    assert!(quarter < 1.2, "a quarter of an hour changes {quarter:.2}");
}

/// The sun times move the day: at 17:00 it is light with the default
/// ones and dark on the shortest day.
#[test]
fn the_sun_times_are_followed() {
    let at = |daylight| Params {
        hour: Some(17.5),
        daylight,
        ..small(3)
    };
    let (summer, winter) = (brightness(&at(None)), brightness(&at(Some((8.75, 16.5)))));
    assert!(
        summer > winter * 1.8,
        "default {summer:.1}, shortest day {winter:.1}"
    );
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
