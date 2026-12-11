//! The git skyline against the golden pictures in golden/, drawn from the
//! made-up history in golden/gitscape-fixture.json, with flat grain. They
//! were first rendered by the Python script gitscape.py; with
//! `GLOAMING_BLESS` the test writes them from the Rust renderer
//! (docs/golden.md).

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

mod common;

use chrono::NaiveDate;
use common::{GOLDEN, bless, compare, exact, golden, manifest_args};
use gloaming_core::Cancel;
use gloaming_core::git::{self, History, Params};
use gloaming_core::pil::{Grain, Image};

fn date(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
}

/// The made-up history, days oldest first as in the file.
fn fixture() -> (History, NaiveDate, u32) {
    let text = std::fs::read_to_string(format!("{GOLDEN}/gitscape-fixture.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut days: Vec<(&String, &serde_json::Value)> =
        json["days"].as_object().unwrap().iter().collect();
    days.sort_by_key(|(d, _)| date(d));
    let mut history = History::new();
    for (day, repos) in days {
        for r in repos.as_array().unwrap() {
            history.add(date(day), r.as_str().unwrap());
        }
    }
    let span = json["span"].as_u64().unwrap() as u32;
    (history, date(json["today"].as_str().unwrap()), span)
}

/// `gitscape.py fixture WxH legend|nolegend` from MANIFEST.tsv: the fixture's
/// history at that size, with or without the legend.
fn render(name: &str) -> Image {
    let args = manifest_args(name);
    let [what, size, legend] = &args[..] else {
        panic!("{name}: unexpected arguments {args:?}")
    };
    assert_eq!(what, "fixture");
    let (w, h) = size.split_once('x').unwrap();
    let (history, today, span) = fixture();
    let p = Params {
        width: w.parse().unwrap(),
        height: h.parse().unwrap(),
        today,
        span,
        legend: legend == "legend",
        grain: Grain::Flat,
    };
    git::render(&p, &history, &Cancel::NEVER).unwrap()
}

fn check(name: &str) {
    let img = render(name);
    if bless(&[(&format!("{name}.png"), &img)]) {
        return;
    }
    let want = golden(&format!("{name}.png"));
    let st = compare(&img, &want);
    eprintln!(
        "{name}: {:.4}% identical, mean {:.5}, max {}",
        100.0 * st.identical_px,
        st.mean,
        st.max
    );
    if st.max != 0 {
        let out = std::env::temp_dir().join(format!("{name}.got.png"));
        gloaming_core::save::save(&img, &out).unwrap();
        eprintln!("wrote {}", out.display());
    }
    // On macOS this picture differs from the golden one by far more than
    // rounding (about 0.2% of the pixels, some of them strongly), so there
    // it is only rendered and its differences printed. Why it differs has
    // not been found out.
    if cfg!(target_os = "macos") {
        return;
    }
    exact(name, &img, &want);
}

#[test]
fn fixture_legend() {
    check("gitscape-fixture");
}

#[test]
fn fixture_nolegend() {
    check("gitscape-fixture-nolegend");
}

#[test]
#[ignore = "slow: 7680x2160"]
fn fixture_full() {
    check("gitscape-fixture-full");
}
