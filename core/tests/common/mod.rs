//! Shared by the golden-picture tests: loading golden/, writing it again
//! with `GLOAMING_BLESS`, the comparisons of BRIEF.md section 3, and the
//! MANIFEST.tsv command lines. docs/golden.md explains the pictures.
#![allow(dead_code)]

use gloaming_core::pil::{self, Image};

pub(crate) const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../golden");

/// The switch that makes a golden test write its pictures instead of
/// comparing them.
pub(crate) const BLESS: &str = "GLOAMING_BLESS";

pub(crate) fn golden(file: &str) -> Image {
    let path = format!("{GOLDEN}/{file}");
    let data = std::fs::read(&path).unwrap_or_else(|e| {
        panic!("{path}: {e} (a new case? run the test with {BLESS}=1 to write it)")
    });
    pil::open_bytes(data)
}

/// With `GLOAMING_BLESS` set: write each picture as `golden/<file>`, say so
/// on stderr, and return true, so the test skips its comparison. A golden
/// picture with the same pixels is left alone (our PNG encoder writes other
/// bytes than Pillow's, which would show as a change). Without the switch,
/// return false and write nothing.
pub(crate) fn bless(pictures: &[(&str, &Image)]) -> bool {
    if std::env::var_os(BLESS).is_none() {
        return false;
    }
    for (file, img) in pictures {
        let path = std::path::Path::new(GOLDEN).join(file);
        if let Ok(data) = std::fs::read(&path) {
            let old = pil::open_bytes(data);
            if pil::mode(&old) == pil::mode(img)
                && pil::size(&old) == pil::size(img)
                && pil::bytes(&old) == pil::bytes(img)
            {
                eprintln!("{BLESS}: golden/{file} is unchanged");
                continue;
            }
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).unwrap();
        }
        gloaming_core::save::save(img, &path).unwrap_or_else(|e| panic!("{file}: {e}"));
        eprintln!("{BLESS}: wrote golden/{file}");
    }
    true
}

/// The command line for a golden picture, split into words after the first
/// (the generator's name, which the tests do not read).
pub(crate) fn manifest_args(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(format!("{GOLDEN}/MANIFEST.tsv")).unwrap();
    let line = text
        .lines()
        .find(|l| l.split('\t').next() == Some(&format!("{name}.png")))
        .unwrap_or_else(|| panic!("{name}.png is not in golden/MANIFEST.tsv"));
    line.split('\t')
        .nth(1)
        .unwrap()
        .split_whitespace()
        .skip(1)
        .map(String::from)
        .collect()
}

#[derive(Debug)]
pub(crate) struct Stats {
    pub identical_px: f64,
    pub mean: f64,
    pub max: u8,
}

/// Per-pixel and per-channel differences of two RGB images of the same size.
pub(crate) fn compare(got: &Image, want: &Image) -> Stats {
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
pub(crate) fn stage_b(what: &str, got: &Image, want: &Image) {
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
pub(crate) fn stage_c(what: &str, got: &Image, want: &Image) {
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

/// Stricter than stage B and C: every channel of every pixel equal. Every
/// generator reached this against the Python pictures, so the tests demand
/// it (BRIEF.md: tighten when you can).
///
/// On macOS the demand is [`NEARLY`] instead: the golden pictures were made
/// on Linux on an x86 processor, and on a Mac a few results of the same
/// arithmetic are rounded the other way (docs/golden.md).
#[track_caller]
pub(crate) fn exact(what: &str, got: &Image, want: &Image) {
    let st = compare(got, want);
    if cfg!(target_os = "macos") {
        assert!(
            st.identical_px >= NEARLY && st.max <= 1,
            "{what} is not nearly pixel-identical: {st:?}"
        );
    } else {
        assert!(st.max == 0, "{what} is not pixel-identical: {st:?}");
    }
}

/// The share of pixels that must be identical on macOS, where no channel
/// may be off by more than 1. The pictures that differ there do so in at
/// most 7 pixels in a million; this allows 100 in a million.
pub(crate) const NEARLY: f64 = 0.9999;
