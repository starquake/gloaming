# Golden pictures

`golden/` holds the pictures the generators' tests compare against, pixel
for pixel. Most were rendered by the Python scripts Gloaming was ported from,
with the film grain replaced by flat grey (128) so they come out the same on
every run; the Rust renderers reproduced them exactly, and the scripts were
removed once the port was done. Since then the pictures are snapshots: a
test fails when a generator's output changes.

The tests run with the others (`tools/dev cargo test`); the 7680x2160 cases
(names ending in `-full`) are marked slow and run only with
`tools/dev cargo test --release -p gloaming-core -- --ignored`.

## On a Mac

The pictures were made on Linux on an x86 processor, and only there do the
tests ask for every pixel to be equal. On macOS the same arithmetic rounds
a few results the other way: some pictures differ in a handful of pixels
by 1 out of 255. There a picture passes when at least 99.99% of its
pixels are identical and none is off by more than 1.

The git skyline is the exception: on macOS it differs by more than that
(about 0.2% of the pixels), for a reason that has not been found out, and
its pictures are rendered there without being compared.

Write golden pictures on Linux only (in the dev container), never on a Mac.

## What is in `golden/`

| File | What it is |
|---|---|
| `MANIFEST.tsv` | One line per case: the picture's file name, a tab, then the generator's name and its options |
| `<name>.png` | The finished picture |
| `synth-*.base.png`, `synth-*.glow.png` | The two cairo layers of a synthwave scene before the post-processing (bloom, grain), checked on their own |
| `gitscape-fixture.json` | The made-up commit history the git skyline cases draw (`today` 2026-11-30, `span` 365, days oldest first) |
| `planet/` | The planet's pictures; it had no Python version, and its cases are listed in `core/tests/golden_planet.rs` instead of the manifest |
| `flow-*.png` | The flow pictures; it had no Python version either, and its pictures were first written by the Rust renderer |
| `topo-*.png` | The topo pictures, as those of flow: first written by the Rust renderer. Like flow it draws without cairo and without the system's maths functions, so its pictures come out the same on a Mac and were written there |
| `metropolis-*.png` | The metropolis pictures, as those of topo: first written by the Rust renderer, on a Mac, with nothing in them that differs between platforms; those in the cyberpunk style (`metropolis-*-cyberpunk*.png`) on Linux |
| `relief-*.png` | The relief pictures, as those of topo: first written by the Rust renderer, on a Mac, without cairo and without the system's maths functions |
| `tangle-*.png` | The tangle pictures, as those of relief: first written by the Rust renderer, on Linux, without cairo and without the system's maths functions |
| `dunes-*.png`, `karst-*.png`, `reliquary-*.png`, `bismuth-*.png`, `medusa-*.png`, `lanterns-*.png`, `vault-*.png`, `habitat-*.png`, `paradox-*.png`, `orrery-*.png`, `koi-*.png`, `silk-*.png`, `storm-*.png`, `meadow-*.png`, `ice-*.png`, `canyon-*.png`, `poster-*.png`, `atoll-*.png`, `blossom-*.png`, `circuit-*.png`, `cats-*.png`, `lasers-*.png`, `cosmos-*.png`, `outpost-*.png`, `arcade-*.png`, `voxels-*.png`, `prompt-*.png`, `terminal-*.png`, `micro-*.png`, `vacuum-*.png` | The pictures of the studio (`core/src/studio`, [studio.md](studio.md)), one in every style, first written by the Rust renderer, on Linux, without cairo and without the system's maths functions. `core/tests/golden_studio.rs` finds them in the manifest by the generator's name |
| `*-<palette>.png` with a shared palette's name (`flow-3-lagoon.png`, `planet/planet-sun-horizon-4-lava.png`) | Two cases per generator in a shared palette ([palettes.md](palettes.md)), written by the Rust renderer on Linux |

The first word after the tab names the generator the line belongs to
(`synthgen.py`, `tripgen.py`, `neongen.py`, `gitscape.py`, after the old
scripts, and `flow`, `topo`, `metropolis`, `relief`, `tangle` and the studio's, which never had one);
the tests skip it and read the options after it, which are those of
`gloaming synth`, `trip`, `neon`, `flow`, `topo`, `metropolis`, `relief`, `tangle` and so on.
A git skyline line reads `gitscape.py fixture WxH legend` (or
`nolegend`).

## When a change to a picture is meant

Run the generator's test with `GLOAMING_BLESS=1`. Instead of comparing, it
writes its pictures into `golden/` and names each file it wrote on stderr.
A picture whose pixels did not change is left alone, so only the changed
ones show up in `git status`:

```sh
GLOAMING_BLESS=1 tools/dev cargo test --release -p gloaming-core --test golden_synth -- --nocapture
```

Add a test name after `--` to write one case only, and `--ignored` for the
`-full` cases. Look at the new pictures before committing them.

## Adding a case

1. Add a line to `golden/MANIFEST.tsv`, for example
   `synth-road-13-ice.png`, a tab, `synthgen.py --theme road --seed 13 --palette ice --size 1920x540`.
   For the planet, add the case to `case()` in `core/tests/golden_planet.rs`
   instead.
2. Add the test to the `cases!` list in `core/tests/golden_synth.rs`
   (`golden_trip.rs`, `golden_neon.rs`, `golden_flow.rs`, `golden_topo.rs`, `golden_metropolis.rs`, `golden_relief.rs`, `golden_tangle.rs`; the git skyline
   and planet tests are plain functions; the studio's need only the line in the manifest), with `"slow: 7680x2160"` after
   the name for a 7680x2160 case.
3. Run that test once with `GLOAMING_BLESS=1`, look at the picture, and
   commit it.

Without the switch, a case whose picture is missing fails with a message
that says to run it with `GLOAMING_BLESS=1`.
