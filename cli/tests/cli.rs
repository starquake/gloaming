//! The command-line tool end to end: options as the Python script synthgen.py
//! took them, and the file it writes matches the golden picture.

// Test code: a failed unwrap or panic is a failed test.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use gloaming_core::pil;
use std::process::Command;

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../golden");

fn gloaming(args: &[&str], dir: &std::path::Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "gloaming {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn tmpdir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("gloaming-cli-test-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    // The path as the program itself sees its working directory: on macOS
    // the temporary directory is reached through a link (/var is
    // /private/var), and the program prints the real one.
    d.canonicalize().unwrap()
}

#[test]
fn synth_matches_golden_and_names_like_synthgen() {
    let dir = tmpdir("synth");
    let args = [
        "synth",
        "--theme",
        "drive",
        "--seed",
        "7",
        "--car",
        "--fx",
        "all",
        "--hour",
        "16.5",
        "--daylight",
        "08:45-16:29",
        "--size",
        "1920x540",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    let name = "synthwave-drive-car-fx-7-h16.50.png";
    assert_eq!(printed.trim(), format!("{name} (1920x540, drive, seed 7)"));
    let got = pil::open_bytes(std::fs::read(dir.join(name)).unwrap());
    let want = pil::open_bytes(
        std::fs::read(format!("{GOLDEN}/synth-drive-7-car-fx-h16.50.png")).unwrap(),
    );
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn theme_all_writes_one_file_per_theme() {
    let dir = tmpdir("all");
    let printed = gloaming(
        &[
            "synth", "--theme", "all", "--seed", "3", "--size", "96x27", "-o", "x.jpg",
        ],
        &dir,
    );
    for theme in ["ridges", "road", "city", "drive"] {
        assert!(
            printed.contains(&format!("x-{theme}.jpg (96x27, {theme}, seed 3)")),
            "{printed}"
        );
        assert!(dir.join(format!("x-{theme}.jpg")).exists());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bad_options_are_refused() {
    for args in [
        &["synth", "--fx", "sparkles"][..],
        &["synth", "--hour", "3", "--daylight", "19:00-07:00"],
        &["synth", "--size", "huge"],
        &["synth", "--theme", "space"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn trip_matches_golden_and_counts_seeds() {
    let dir = tmpdir("trip");
    let args = [
        "trip",
        "--seed",
        "9",
        "--count",
        "2",
        "--mirror",
        "x",
        "--size",
        "1367x769",
        "--flat-grain",
        "-o",
        "t.png",
    ];
    let printed = gloaming(&args, &dir);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(
        lines[0].starts_with("t-9.png (1367x769, seed 9: "),
        "{printed}"
    );
    assert!(
        lines[1].starts_with("t-10.png (1367x769, seed 10: "),
        "{printed}"
    );
    assert!(lines[0].ends_with(", mirror x)"), "{printed}");
    let got = pil::open_bytes(std::fs::read(dir.join("t-9.png")).unwrap());
    let want = pil::open_bytes(std::fs::read(format!("{GOLDEN}/trip-9-odd-size-x.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn neon_matches_golden() {
    let dir = tmpdir("neon");
    let args = [
        "neon",
        "--seed",
        "203",
        "--palette",
        "ice",
        "--shapes",
        "cube,ball,ring",
        "--objects",
        "10",
        "--echo",
        "1",
        "--size",
        "1920x540",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("neon-203.png (1920x540, seed 203: ice, "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("neon-203.png")).unwrap());
    let want = pil::open_bytes(std::fs::read(format!("{GOLDEN}/neon-203-ice-cubes.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn flow_matches_golden() {
    let dir = tmpdir("flow");
    let args = [
        "flow",
        "--seed",
        "5",
        "--lines",
        "2",
        "--swirl",
        "1.6",
        "--glow",
        "1.5",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("flow-5.png (960x270, seed 5: "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("flow-5.png")).unwrap());
    let want = pil::open_bytes(std::fs::read(format!("{GOLDEN}/flow-5-dense.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn flow_draws_a_pattern_and_names_it() {
    let dir = tmpdir("flow-pattern");
    let args = [
        "flow",
        "--pattern",
        "vortex",
        "--seed",
        "6",
        "--palette",
        "orchid",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("flow-vortex-6.png (960x270, seed 6: "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("flow-vortex-6.png")).unwrap());
    let want =
        pil::open_bytes(std::fs::read(format!("{GOLDEN}/flow-6-vortex-orchid.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn flow_refuses_bad_options() {
    for args in [
        &["flow", "--palette", "neon"][..],
        &["flow", "--pattern", "nonsense"],
        &["flow", "--lines", "3"],
        &["flow", "--swirl", "0.1"],
        &["flow", "--glow", "-1"],
        &["flow", "--glow", "lots"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .args(["--size", "64x18"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn topo_matches_golden_and_names_the_terrain() {
    let dir = tmpdir("topo");
    let args = [
        "topo",
        "--terrain",
        "islands",
        "--seed",
        "12",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("topo-islands-12.png (960x270, seed 12: forest, "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("topo-islands-12.png")).unwrap());
    let want = pil::open_bytes(std::fs::read(format!("{GOLDEN}/topo-12-islands.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn topo_refuses_bad_options() {
    for args in [
        &["topo", "--palette", "gold"][..],
        &["topo", "--terrain", "swamp"],
        &["topo", "--lines", "3"],
        &["topo", "--relief", "0.1"],
        &["topo", "--glow", "-1"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .args(["--size", "64x18"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn metropolis_matches_golden_and_names_the_district() {
    let dir = tmpdir("metropolis");
    let args = [
        "metropolis",
        "--district",
        "highrise",
        "--seed",
        "12",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("metropolis-highrise-12.png (960x270, seed 12: "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("metropolis-highrise-12.png")).unwrap());
    let want =
        pil::open_bytes(std::fs::read(format!("{GOLDEN}/metropolis-12-highrise.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn metropolis_takes_a_style_and_names_it() {
    let dir = tmpdir("metropolis-style");
    let args = [
        "metropolis",
        "--style",
        "cyberpunk",
        "--palette",
        "neon",
        "--seed",
        "4",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("metropolis-cyberpunk-4.png (960x270, seed 4: "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("metropolis-cyberpunk-4.png")).unwrap());
    let want =
        pil::open_bytes(std::fs::read(format!("{GOLDEN}/metropolis-4-cyberpunk.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn metropolis_refuses_bad_options() {
    for args in [
        &["metropolis", "--palette", "gold"][..],
        &["metropolis", "--district", "suburb"],
        &["metropolis", "--style", "vaporwave"],
        &["metropolis", "--height", "3"],
        &["metropolis", "--lights", "0"],
        &["metropolis", "--glow", "-1"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .args(["--size", "64x18"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn relief_matches_golden_and_names_the_style() {
    let dir = tmpdir("relief");
    let args = [
        "relief",
        "--style",
        "paper",
        "--seed",
        "3",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("relief-paper-3.png (960x270, seed 3: ice, "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("relief-paper-3.png")).unwrap());
    let want = pil::open_bytes(std::fs::read(format!("{GOLDEN}/relief-3-paper.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tangle_matches_golden_and_names_the_style() {
    let dir = tmpdir("tangle");
    let args = [
        "tangle",
        "--style",
        "curls",
        "--palette",
        "candy",
        "--seed",
        "7",
        "--size",
        "960x270",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert!(
        printed.starts_with("tangle-curls-7.png (960x270, seed 7: candy, "),
        "{printed}"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("tangle-curls-7.png")).unwrap());
    let want =
        pil::open_bytes(std::fs::read(format!("{GOLDEN}/tangle-7-curls-candy.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn tangle_refuses_bad_options() {
    for args in [
        &["tangle", "--palette", "rust"][..],
        &["tangle", "--style", "knots"],
        &["tangle", "--thickness", "3"],
        &["tangle", "--density", "0.1"],
        &["tangle", "--glow", "-1"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .args(["--size", "64x18"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn a_studio_command_matches_golden_and_names_the_style() {
    let dir = tmpdir("studio");
    let args = [
        "paradox",
        "--style",
        "garden",
        "--palette",
        "terracotta",
        "--seed",
        "5",
        "--size",
        "640x180",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    assert_eq!(
        printed.trim_end(),
        "paradox-garden-5.png (640x180, seed 5: terracotta, garden)"
    );
    let got = pil::open_bytes(std::fs::read(dir.join("paradox-garden-5.png")).unwrap());
    let want = pil::open_bytes(std::fs::read(format!("{GOLDEN}/paradox-5-garden.png")).unwrap());
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// Every generator of the studio has a command, with the options its
/// description says.
#[test]
fn every_studio_generator_has_a_command() {
    let dir = tmpdir("studio-help");
    for set in gloaming_core::studio::SETS {
        let help = gloaming(&[set.id, "--help"], &dir);
        for text in set.styles.iter().map(|s| s.about) {
            assert!(help.contains(text), "{}: {text}\n{help}", set.id);
        }
        for slider in &set.sliders {
            assert!(help.contains(&format!("--{} ", slider.key)), "{help}");
            let high = format!("{}", slider.max + 1.0);
            let flag = format!("--{}", slider.key);
            let said = refused(&[set.id, &flag, &high, "--size", "64x18"], &dir);
            assert!(said.contains(&flag), "{said}");
        }
        if let Some(switch) = set.switch {
            assert!(help.contains(&format!("--{}", switch.off)), "{help}");
        }
        refused(&[set.id, "--style", "nope", "--size", "64x18"], &dir);
        refused(&[set.id, "--palette", "nope", "--size", "64x18"], &dir);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn relief_refuses_bad_options() {
    for args in [
        &["relief", "--palette", "rust"][..],
        &["relief", "--style", "bricks"],
        &["relief", "--depth", "3"],
        &["relief", "--scale", "0.1"],
        &["relief", "--glow", "-1"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .args(["--size", "64x18"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn planet_matches_golden_and_names_by_world_and_hour() {
    let dir = tmpdir("planet");
    let args = [
        "planet",
        "--seed",
        "7",
        "--world",
        "neon",
        "--view",
        "globe",
        "--hour",
        "21",
        "--daylight",
        "08:45-16:29",
        "--size",
        "480x135",
        "--flat-grain",
    ];
    let printed = gloaming(&args, &dir);
    let name = "planet-neon-7-h21.png";
    assert_eq!(
        printed.trim(),
        format!("{name} (480x135, seed 7: neon, globe)")
    );
    let got = pil::open_bytes(std::fs::read(dir.join(name)).unwrap());
    let want = pil::open_bytes(
        std::fs::read(format!("{GOLDEN}/planet/planet-neon-globe-7-h21.png")).unwrap(),
    );
    assert!(
        pil::bytes(&got) == pil::bytes(&want),
        "CLI output differs from the golden picture"
    );
    // Without a world the seed's own is in the name; --count counts up.
    let printed = gloaming(
        &["planet", "--seed", "3", "--count", "2", "--size", "64x18"],
        &dir,
    );
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].starts_with("planet-") && lines[0].contains("-3.png (64x18, seed 3: "));
    assert!(lines[1].contains("-4.png (64x18, seed 4: "), "{printed}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_sun_ignores_the_hour() {
    let dir = tmpdir("sun");
    let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
        .args([
            "planet", "--world", "sun", "--seed", "4", "--hour", "9", "--size", "64x18",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(
        printed.starts_with("planet-sun-4.png (64x18, seed 4: sun ("),
        "{printed}"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("--hour is ignored"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn planet_refuses_bad_options() {
    for args in [
        &["planet", "--world", "mars"][..],
        &["planet", "--view", "close"],
        &["planet", "--clouds", "2"],
        &["planet", "--hour", "3", "--daylight", "19:00-07:00"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(args)
            .args(["--size", "64x18"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} was accepted");
    }
}

#[test]
fn neon_refuses_unknown_shapes() {
    let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
        .args(["neon", "--shapes", "cube,blob", "--size", "64x32"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown blob"));
}

#[test]
fn git_with_no_history_still_draws_a_city() {
    let dir = tmpdir("git");
    let empty = dir.join("nothing-here");
    std::fs::create_dir_all(&empty).unwrap();
    let root = empty.to_str().unwrap();
    let args = [
        "git",
        "--root",
        root,
        "--author",
        "me@example.com",
        "--size",
        "384x108",
        "--days",
        "30",
        "-o",
        "city.png",
    ];
    let printed = gloaming(&args, &dir);
    assert_eq!(
        printed.trim(),
        "city.png (384x108: 0 commits on 0 days, 0 repositories)"
    );
    let img = pil::open_bytes(std::fs::read(dir.join("city.png")).unwrap());
    assert_eq!(pil::size(&img), (384, 108));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cycle_builds_frames_and_slideshows() {
    let dir = tmpdir("cycle");
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
        .args([
            "cycle",
            "--theme",
            "drive",
            "--seed",
            "13",
            "--palette",
            "miami",
            "--size",
            "192x54",
            "--daylight",
            "08:45-16:29",
            "--dense",
            "60",
            "--flat-grain",
            "--dir",
            "frames",
        ])
        .current_dir(&dir)
        .env("HOME", &home)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let frames = dir.join("frames");
    assert!(printed.contains(&format!(
        "Rendering 24 of 24 frames into {}",
        frames.display()
    )));
    let xml = frames.join("synthwave-drive-miami-13.xml");
    assert!(printed.contains(&format!("Slideshow: {}", xml.display())));
    assert!(printed.contains("\"Synthwave Drive Miami 13 (day cycle)\""));
    assert!(printed.contains("picture-options 'spanned'"));
    let props = home.join(".local/share/gnome-background-properties/synthwave-drive-miami-13.xml");
    let listed = std::fs::read_to_string(props).unwrap();
    assert!(listed.contains(&format!("<filename>{}</filename>", xml.display())));
    assert!(frames.join("synthwave-drive-miami-13-right.xml").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// How far two pictures of one size are apart: the mean difference of
/// their bytes.
fn apart(a: &std::path::Path, b: &std::path::Path) -> f64 {
    let open = |p: &std::path::Path| pil::open_bytes(std::fs::read(p).unwrap());
    let (a, b) = (open(a), open(b));
    let (a, b) = (pil::bytes(&a), pil::bytes(&b));
    assert_eq!(a.len(), b.len());
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    sum as f64 / a.len() as f64
}

fn refused(args: &[&str], dir: &std::path::Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
        .args(args)
        .current_dir(dir)
        .env("HOME", dir)
        .output()
        .unwrap();
    assert!(!out.status.success(), "gloaming {args:?} was accepted");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn wallpapers_lists_the_built_in_ones() {
    let dir = tmpdir("wallpapers");
    let all = gloaming(&["wallpapers"], &dir);
    for generator in [
        "synth (Synthwave)",
        "trip (Trip)",
        "neon (Neon)",
        "planet (Planet)",
        "flow (Flow)",
        "topo (Topo)",
        "metropolis (Metropolis)",
        "relief (Relief)",
        "tangle (Tangle)",
        "dunes (Dunes)",
        "orrery (Orrery)",
        "circuit (Circuit)",
        "vacuum (Vacuum)",
    ] {
        assert!(all.lines().any(|l| l == generator), "{generator}:\n{all}");
    }
    let one = gloaming(&["wallpapers", "metropolis"], &dir);
    assert!(one.starts_with("metropolis (Metropolis)\n"), "{one}");
    assert!(one.contains("  Harbour Ice 5 "), "{one}");
    assert!(one.lines().count() > 5 && one.lines().count() < all.lines().count());
    assert!(refused(&["wallpapers", "nope"], &dir).contains("no generator nope"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// A built-in wallpaper is the scene its generator's command draws with
/// the same choices; only the film grain is the applications' noise.
#[test]
fn wallpaper_draws_what_the_generator_draws() {
    let dir = tmpdir("wallpaper");
    let size = ["--size", "480x270"];
    let printed = gloaming(
        &[&["wallpaper", "metropolis", "harbour ice 5"], &size[..]].concat(),
        &dir,
    );
    assert_eq!(
        printed,
        "metropolis-harbour-5.png (480x270, seed 5: Metropolis Harbour 5)\n"
    );
    let city = |seed: &'static str, out: &'static str| {
        let args = [
            &["metropolis", "--district", "harbour", "--palette", "ice"],
            &["--seed", seed, "--flat-grain", "-o", out],
            &size[..],
        ]
        .concat();
        gloaming(&args, &dir);
        dir.join(out)
    };
    let (same, other) = (city("5", "same.png"), city("6", "other.png"));
    let wallpaper = dir.join("metropolis-harbour-5.png");
    let (near, far) = (apart(&wallpaper, &same), apart(&wallpaper, &other));
    assert!(near < 4.0, "the same scene is {near:.1} apart");
    assert!(far > 12.0, "another seed is only {far:.1} apart");

    // Settings by the names the applications store them under, an hour for
    // a scene that has one, and a seed and a file name of one's own.
    let printed = gloaming(
        &[
            &[
                "wallpaper",
                "planet",
                "--set",
                "world=earth",
                "--set",
                "view=globe",
            ][..],
            &["--hour", "21", "--seed", "3"],
            &size[..],
        ]
        .concat(),
        &dir,
    );
    assert_eq!(
        printed,
        "planet-earth-3-h21.png (480x270, seed 3: Planet Earth 3)\n"
    );
    gloaming(
        &[
            &[
                "planet", "--world", "earth", "--view", "globe", "--hour", "21",
            ][..],
            &["--seed", "3", "--flat-grain", "-o", "earth.png"],
            &size[..],
        ]
        .concat(),
        &dir,
    );
    let near = apart(&dir.join("planet-earth-3-h21.png"), &dir.join("earth.png"));
    assert!(near < 4.0, "the same planet is {near:.1} apart");
    gloaming(
        &[
            &[
                "planet", "--world", "earth", "--view", "horizon", "--hour", "21",
            ][..],
            &["--seed", "3", "--flat-grain", "-o", "horizon.png"],
            &size[..],
        ]
        .concat(),
        &dir,
    );
    let far = apart(
        &dir.join("planet-earth-3-h21.png"),
        &dir.join("horizon.png"),
    );
    assert!(far > 8.0, "the other view is only {far:.1} apart");
    gloaming(
        &[
            &["wallpaper", "relief", "Hex Neon 6", "-o", "mine.png"],
            &size[..],
        ]
        .concat(),
        &dir,
    );
    assert!(dir.join("mine.png").exists());
    gloaming(
        &[
            &["wallpaper", "tangle", "Curls Candy 7", "-o", "curls.png"],
            &size[..],
        ]
        .concat(),
        &dir,
    );
    assert!(dir.join("curls.png").exists());

    // A sun has no time of day: it is drawn as it is, with a word about it.
    let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
        .args(["wallpaper", "planet", "--set", "world=sun", "--hour", "3"])
        .args(["--seed", "4", "--size", "320x180"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--hour is ignored"));
    assert!(dir.join("planet-sun-4.png").exists());

    // One setting that does not fit stops the command; it does not draw
    // the usual scene in place of the one asked for.
    let said = refused(
        &[
            "wallpaper",
            "metropolis",
            "Harbour Ice 5",
            "--set",
            "sunrise=8.5",
        ],
        &dir,
    );
    assert!(said.contains("--set sunrise=8.5: "), "{said}");
    assert!(!dir.join("metropolis-5.png").exists());

    for (args, why) in [
        (&["wallpaper", "nope"][..], "no generator nope"),
        (
            &["wallpaper", "planet", "--set", "rings=maybe"],
            "choose from yes, no",
        ),
        (
            &["wallpaper", "synth", "--set", "fx=[\"wett\"]"],
            "choose from wet",
        ),
        (
            &["wallpaper", "synth", "--set", "theme="],
            "choose from ridges",
        ),
        (
            &["wallpaper", "relief", "nope"],
            "has no wallpaper \"nope\"",
        ),
        (
            &["wallpaper", "relief", "--set", "nope=1"],
            "no such setting",
        ),
        (
            &["wallpaper", "relief", "--set", "depth=deep"],
            "expected a number",
        ),
        (
            &["wallpaper", "relief", "--set", "style=nope"],
            "choose from blocks",
        ),
        (
            &["wallpaper", "tangle", "--set", "style=nope"],
            "choose from worms",
        ),
        (&["wallpaper", "trip", "--hour", "3"], "has no time of day"),
        (
            &[
                "wallpaper",
                "planet",
                "--set",
                "world=earth",
                "--hour",
                "25",
            ],
            "from 0 to 24",
        ),
    ] {
        let said = refused(args, &dir);
        assert!(said.contains(why), "{args:?}: {said}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A day cycle of a planet and of a city, from a built-in wallpaper and
/// from settings; the synthwave options are for a synthwave scene.
#[test]
fn cycle_takes_every_generator_with_a_time_of_day() {
    let dir = tmpdir("cycle-stored");
    let cycle = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_gloaming"))
            .args(["cycle", "--size", "192x108", "--flat-grain"])
            .args(args)
            .current_dir(&dir)
            .env("HOME", &dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let frames = |sub: &str| {
        std::fs::read_dir(dir.join(sub))
            .unwrap()
            .filter(|f| {
                f.as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|e| e == "png")
            })
            .count()
    };
    let city = [
        &["--generator", "metropolis", "--wallpaper", "Harbour Ice 5"],
        &["--dir", "city", "--no-right-half"][..],
    ]
    .concat();
    let printed = cycle(&city);
    assert!(
        printed.contains("\"Metropolis Harbour 5 (day cycle)\""),
        "{printed}"
    );
    assert!(dir.join("city/metropolis-harbour-5.xml").exists());
    assert_eq!(frames("city"), 24);
    // Noon and midnight are not the same picture.
    let frame = |hour: &str| {
        std::fs::read_dir(dir.join("city"))
            .unwrap()
            .map(|f| f.unwrap().path())
            .find(|p| p.to_string_lossy().contains(&format!("-{hour}-")))
            .unwrap()
    };
    assert!(apart(&frame("1200"), &frame("0000")) > 20.0);

    let planet = [
        &[
            "--generator",
            "planet",
            "--set",
            "world=earth",
            "--seed",
            "3",
        ],
        &[
            "--daylight",
            "08:45-16:29",
            "--dir",
            "planet",
            "--no-right-half",
        ][..],
    ]
    .concat();
    let printed = cycle(&planet);
    assert!(
        printed.contains("\"Planet Earth 3 (day cycle)\""),
        "{printed}"
    );
    assert_eq!(frames("planet"), 24);
    // The sun times given are followed: at 17:30 the shortest day is over.
    let usual = [
        &[
            "--generator",
            "planet",
            "--set",
            "world=earth",
            "--seed",
            "3",
        ],
        &["--dense", "30", "--dir", "usual", "--no-right-half"][..],
    ]
    .concat();
    cycle(&usual);
    let frame_in = |sub: &str, hour: &str| {
        std::fs::read_dir(dir.join(sub))
            .unwrap()
            .map(|f| f.unwrap().path())
            .find(|p| p.to_string_lossy().contains(&format!("-{hour}-")))
            .unwrap()
    };
    let moved = apart(&frame_in("planet", "1700"), &frame_in("usual", "1700"));
    assert!(moved > 2.0, "the sun times change 17:00 by only {moved:.2}");

    // A built-in synthwave wallpaper, with its own seed.
    let printed = cycle(&[
        "--wallpaper",
        "Drive 13 Miami",
        "--dir",
        "drive",
        "--no-right-half",
    ]);
    assert!(
        printed.contains("\"Synthwave Drive Miami 13 (day cycle)\""),
        "{printed}"
    );

    for (args, why) in [
        (
            &[
                "cycle",
                "--generator",
                "planet",
                "--set",
                "world=sun",
                "--dir",
                "x",
            ][..],
            "has no time of day",
        ),
        (
            &[
                "cycle",
                "--generator",
                "metropolis",
                "--theme",
                "drive",
                "--dir",
                "x",
            ],
            "are for a synthwave scene",
        ),
        (
            &["cycle", "--generator", "trip", "--dir", "x"],
            "invalid value",
        ),
        (
            &["cycle", "--wallpaper", "nope", "--dir", "x"],
            "has no wallpaper",
        ),
    ] {
        let said = refused(args, &dir);
        assert!(said.contains(why), "{args:?}: {said}");
    }
    assert!(!dir.join("x").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// An effect is laid over the picture of a generator it suits, and refused
/// for one it does not.
#[test]
fn finishes_are_for_the_generators_they_suit() {
    let dir = tmpdir("finish");
    let size = ["--size", "192x54"];
    let draw = |finish: &str, out: &str| {
        gloaming(
            &[
                &[
                    "wallpaper",
                    "relief",
                    "Blocks Ember 3",
                    "--finish",
                    finish,
                    "-o",
                    out,
                ],
                &size[..],
            ]
            .concat(),
            &dir,
        );
        let img = pil::open_bytes(std::fs::read(dir.join(out)).unwrap());
        // The mean brightness of the top rows, which haze makes paler.
        let top = &pil::bytes(&img)[..192 * 3 * 6];
        top.iter().map(|&v| f64::from(v)).sum::<f64>() / top.len() as f64
    };
    // The film grain differs every time, but not by this much.
    let (plain, hazy) = (draw("", "plain.png"), draw("bloom=0.5,haze", "hazy.png"));
    assert!(hazy > plain + 15.0, "{plain} {hazy}");
    let said = refused(
        &[&["wallpaper", "planet", "--finish", "haze"], &size[..]].concat(),
        &dir,
    );
    assert!(
        said.contains("Planet has no finish haze; it has bloom"),
        "{said}"
    );
    let said = refused(
        &[&["wallpaper", "neon", "--finish", "bloom=3"], &size[..]].concat(),
        &dir,
    );
    assert!(said.contains("a number from 0 to 2"), "{said}");
    let said = refused(
        &[&["cycle", "--finish", "retro", "--dir", "x"], &size[..]].concat(),
        &dir,
    );
    assert!(said.contains("Synthwave has no finish retro"), "{said}");
    std::fs::remove_dir_all(dir).unwrap();
}
