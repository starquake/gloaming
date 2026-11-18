//! Shared by the golden-picture tests: loading golden/, the comparisons of
//! BRIEF.md section 3, and the MANIFEST.tsv command lines.
#![allow(dead_code)]

use gloaming_core::pil::{self, Image};

pub const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../golden");

pub fn golden(file: &str) -> Image {
    let path = format!("{GOLDEN}/{file}");
    pil::open_bytes(std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
}

/// The command line for a golden picture, split into words after the script name.
pub fn manifest_args(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(format!("{GOLDEN}/MANIFEST.tsv")).unwrap();
    let line = text
        .lines()
        .find(|l| l.split('\t').next() == Some(&format!("{name}.png")))
        .unwrap_or_else(|| panic!("{name} is not in MANIFEST.tsv"));
    line.split('\t')
        .nth(1)
        .unwrap()
        .split_whitespace()
        .skip(1)
        .map(String::from)
        .collect()
}

#[derive(Debug)]
pub struct Stats {
    pub identical_px: f64,
    pub mean: f64,
    pub max: u8,
}

/// Per-pixel and per-channel differences of two RGB images of the same size.
pub fn compare(got: &Image, want: &Image) -> Stats {
    assert_eq!(pil::mode(got), "RGB");
    assert_eq!(pil::mode(want), "RGB");
    assert_eq!(pil::size(got), pil::size(want), "size");
    let (g, w) = (pil::bytes(got), pil::bytes(want));
    let mut same_px = 0usize;
    let mut sum = 0u64;
    let mut max = 0u8;
    for (a, b) in g.as_chunks::<3>().0.iter().zip(w.as_chunks::<3>().0) {
        let mut px_same = true;
        for (x, y) in a.iter().zip(b) {
            let d = x.abs_diff(*y);
            sum += u64::from(d);
            max = max.max(d);
            px_same &= d == 0;
        }
        same_px += usize::from(px_same);
    }
    Stats {
        identical_px: same_px as f64 / (g.len() / 3) as f64,
        mean: sum as f64 / g.len() as f64,
        max,
    }
}

/// Stage B: at least 99.9% of pixels identical, no channel off by more than 2.
#[track_caller]
pub fn stage_b(what: &str, got: &Image, want: &Image) {
    let st = compare(got, want);
    eprintln!(
        "{what}: {:.4}% identical, mean {:.5}, max {}",
        100.0 * st.identical_px,
        st.mean,
        st.max
    );
    assert!(
        st.identical_px >= 0.999 && st.max <= 2,
        "stage B failed for {what}: {st:?}"
    );
}

/// Stage C: mean absolute difference at most 0.5, no channel off by more than 6.
#[track_caller]
pub fn stage_c(what: &str, got: &Image, want: &Image) {
    let st = compare(got, want);
    eprintln!(
        "{what}: {:.4}% identical, mean {:.5}, max {}",
        100.0 * st.identical_px,
        st.mean,
        st.max
    );
    assert!(
        st.mean <= 0.5 && st.max <= 6,
        "stage C failed for {what}: {st:?}"
    );
}

/// Stricter than stage B and C: every channel of every pixel equal. synthgen
/// reaches this, so its tests demand it (BRIEF.md: tighten when you can).
#[track_caller]
pub fn exact(what: &str, got: &Image, want: &Image) {
    let st = compare(got, want);
    assert!(st.max == 0, "{what} is not pixel-identical: {st:?}");
}
