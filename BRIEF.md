# Seedscape: port the wallpaper generators to a Rust + GTK4 app

> This is the original brief for the port, kept as it was written. The port
> is done and the app is called Gloaming. `reference/` and
> `tools/make-golden.py` were removed afterwards: the pictures in `golden/`
> are now snapshot tests of the Rust renderers, and `GLOAMING_BLESS=1`
> writes them again ([docs/golden.md](docs/golden.md)).

You are picking up a personal project. A set of Python scripts generates
wallpapers for a double 4K desktop (7680x2160, two screens side by side, GNOME
on Wayland). The task is to rebuild them as one Rust application with a GTK4 +
libadwaita interface, to be released as a Flatpak.

The application is called **Seedscape** (every seed is a landscape). Use
`seedscape` for the workspace, the binaries and the command-line tool, and
`Seedscape` in the interface. On 2026-11-30 no app of that name existed on
Flathub or in the Fedora Flatpak registry.

**The pictures must come out the same.** Seed 7 of the city theme is the
owner's favourite wallpaper; after the port, seed 7 must still be that
skyline, window for window. "Same" is defined as a test in section 3.

Everything you need is in this folder:

| Path | What it is |
|---|---|
| `BRIEF.md` | This document |
| `reference/` | Frozen copy of the Python sources. **This is the specification.** |
| `rng-vectors.json` | What CPython's `random.Random` returns, call by call |
| `golden/` | Reference pictures rendered by the Python sources, plus `MANIFEST.tsv` |
| `tools/make-golden.py` | Renders `golden/`; extend it when you need more cases |
| `tools/make-rng-vectors.py` | Writes `rng-vectors.json` |
| `ideas/` | Sketches of sixteen possible future generators (section 13). Not part of the port. |

Where this brief and the Python sources disagree, the sources win. Tell the
owner about the disagreement.

## 1. What exists

| File in `reference/` | Lines | Role |
|---|---|---|
| `synthgen.py` | 916 | Synthwave scenes: themes `ridges`, `road`, `city`, `drive`; palettes `synthwave`, `miami`, `vapor`, `ember`, `ice`; optional time of day (`--hour`, `--daylight`) |
| `synthfx.py` | 472 | Nine optional extras for synthgen: `wet`, `haze`, `sky`, `palms`, `city`, `stars`, `mountain`, `retro`, `teal` |
| `synthcar.py` | 173 | Optional wireframe car on the road (`road` and `drive` only) |
| `tripgen.py` | 326 | Psychedelic abstract pictures: 6 styles, 7 palettes plus random, 4 looks, 3 mirror modes |
| `neongen.py` | 483 | Floating neon wireframe shapes over a reflecting floor: 12 shapes, 6 palettes |
| `gitscape.py` | 385 | The owner's git history as a retrowave skyline (one building per week) |
| `gnome-dynamic.py` | 331 | Builds a 24-hour GNOME day-cycle wallpaper from synthgen frames |
| `wallpaper-screens.py` | 161 | Background helper: spanned picture on two screens, right half otherwise |
| `make-favorites.sh` | 78 | The owner's eight favourite day cycles and their settings |
| `preview-video.py`, `wallsize` | | Time-lapse video and a zoom-crop script. **Out of scope.** |

Versions the reference pictures were made with: Python 3.15.2, Pillow 12.3.0,
pycairo 1.28.0, cairo 1.18.6, on Fedora 45.

Read each generator completely before porting it. They are short, and almost
every line affects the picture.

## 2. Scope

In scope, in this order (details in section 8):

1. `synthgen` with `synthfx` and `synthcar` — the acceptance gate for the whole project
2. A command-line tool with the same options as the Python scripts
3. The GTK4 application
4. `tripgen`, `neongen`, `gitscape`
5. Day cycles, right halves and the two-screen/one-screen switching
6. Flatpak packaging

Out of scope: the video script, the zoom-crop script, and new generators.
Section 13 lists ideas for new generators; they come after the port.

## 3. What "exact" means

Three stages, each with its own test. The thresholds are starting points:
tighten them when you can, and never loosen one without telling the owner why.

| Stage | Compared against | Target |
|---|---|---|
| A. Random numbers | `rng-vectors.json` | Bit-identical, every call |
| B. Vector layers (synthgen only) | `golden/<name>.base.png`, `.glow.png` | At least 99.9% of pixels identical, no channel off by more than 2 |
| C. Finished picture | `golden/<name>.png` | Mean absolute difference at most 0.5 of 255, no channel off by more than 6 |

Stage B is achievable because the port draws with the same C library (cairo),
see section 5. Stage C depends on reproducing Pillow's own arithmetic; if you
port it faithfully the result is usually bit-identical, so treat a visible
difference as a bug, not as rounding.

**Film grain.** Pillow's `Image.effect_noise` gives different noise on every
run, so the Python scripts never write the same file twice. All golden
pictures were made with the grain replaced by flat grey (value 128): the
overlay and blend steps still run. The Rust renderer needs the same switch for
its tests. For normal use it needs real grain: Gaussian noise, mean 128, with
the sigma each script passes. It does not have to match Pillow's noise.

**Text.** `gitscape.py` draws labels with cairo's `show_text` in
`sans-serif`, so its pixels depend on the installed font. Exclude the label
areas from the comparison, or compare `gitscape-fixture-nolegend.png` and mask
the month labels. In the Flatpak, pick the font explicitly.

**JPEG.** Compare decoded PNG output only. For JPEG files use quality 92 and
4:4:4 chroma (no subsampling); the bytes need not match Pillow's.

**Golden cases.** `golden/MANIFEST.tsv` lists every picture with the exact
command line. Most are 1920x540; names ending in `-full` are 7680x2160. The
gitscape cases use made-up history from `golden/gitscape-fixture.json`
(`today` 2026-11-30, `span` 365) passed straight to `render()`, days oldest
first. The order matters: repositories with equal commit counts are ranked
by first appearance.

## 4. Random numbers: the contract

Every generator is driven by `random.Random(seed)`. To get the same picture,
the port needs its own implementation of CPython's generator, not a Rust
crate with different output.

Methods used: `random`, `uniform`, `randint`, `randrange`, `choice`,
`choices` (with weights), `shuffle`, `sample`.

Seeds used:

- **Integers**: the user's seed, `4242` (city windows), `seed * 7919 + salt`
  (every extra in synthfx), `today.toordinal()` and
  `monday.toordinal() * 7 + weekday` (gitscape).
- **Floats**: `tripgen` and `neongen` seed sub-generators with
  `random.Random(rng.random())`. Measured on the reference machine: this
  equals `random.Random(abs(hash(x)))`, where `hash` is CPython's hash of a
  float. `rng-vectors.json` stores that hash for each float seed.

Do not write these algorithms from memory. Read CPython's `Lib/random.py`
(installed on this machine with Python 3.15) and `Modules/_randommodule.c`
and `Python/pyhash.c` for the float hash (not installed; fetch the 3.15
branch), and make every case in `rng-vectors.json` pass before porting any
drawing code. In the vectors, `choice_index [n]` is `choice(range(n))`,
`choices_index [weights]` is `choices(range(len(weights)), weights=…)[0]`,
`shuffle [n]` is the result of shuffling `list(range(n))`, and
`sample [n, k]` is `sample(range(n), k)`. Floats are given as `repr` and hex.

**Order matters as much as values.** Consume every random number in the same
order as the Python code, including the ones whose result is thrown away.
Examples: the star loop in `synthgen.draw` makes six calls per star before it
may skip the star; `draw_city` draws a window's colour and alpha before the
second generator decides whether that window is lit.

## 5. Libraries that exactness forces

- **Vector drawing: cairo, through `cairo-rs`.** It is the same rasteriser the
  Python code uses. Any other 2D crate will fail stage B. Flatpak runtimes may
  ship a different cairo version than 1.18.6; if stage B fails only inside the
  Flatpak, compare versions before changing code.
- **Everything Pillow does must be re-implemented to Pillow's behaviour**, not
  to the textbook definition. Check each one against Pillow 12.3's C source
  (`src/libImaging/`) and test it on its own against Python output before
  using it in a generator. `tools/make-golden.py` shows how to call the
  reference code; write similar small scripts for single operations.

| Pillow operation | Used for |
|---|---|
| `resize` with `BILINEAR`, `BICUBIC`, `NEAREST`, on modes L, RGB and F | Bloom, field upscaling, masks |
| `ImageFilter.GaussianBlur` | Bloom, band-edge softening (it is an approximation built from box blurs) |
| `ImageChops.screen`, `overlay`, `multiply`, `offset` | Bloom, grain, vignette, colour fringe |
| `Image.blend`, `composite`, `alpha_composite`, `paste`, `merge`, `split`, `point`, `transpose` | Compositing |
| `Image.radial_gradient("L")` | Vignette |
| `ImageMath.lambda_eval` on mode F (32-bit float) | tripgen's colour mapping |
| `frombuffer(..., "raw", "BGRA" / "BGRa" / "BGRX")` | Reading cairo surfaces |

`LANCZOS`, `ImageDraw` and `ImageFont` are only used by `preview-video.py`,
which is out of scope.

## 6. Traps

These are the places where a straightforward port silently diverges.

**Python semantics**

- `round()` rounds halves to the even neighbour. Rust's `f64::round` does not;
  use `round_ties_even`. It matters in `tripgen` (colour tables, field size)
  and `synthfx.post` (shift and scanline pitch).
- `int(x)` truncates towards zero; `//` floors; `%` takes the sign of the
  divisor (`hour %= 24`, the moon window, the tunnel walls).
- `sum()` of floats uses compensated summation since Python 3.12. The last
  bits can differ from a plain loop.
- `sorted` is stable, and `min`/`max` return the first of equal values.
  `neongen` sorts shapes by depth with `sorted`.
- Use `f64` everywhere the Python code uses floats, and the same expression
  order. Exception: Pillow's mode F is 32-bit; `tripgen` steps 2 and 3 run in
  `f32`.

**Size is part of the picture**

- `synthgen` draws `int(900 * w * h / (7680 * 2160))` stars from the main
  generator *before* the landscape. A different size draws a different number
  of stars, which shifts every later random number: **city 7 at 1920x540 is a
  different skyline than city 7 at 7680x2160.** Line steps
  (`max(4, int(6 * s))`) and blur radii also depend on the size.
- So a preview must not be rendered at a small size. Render the full logical
  size and scale it down, or draw with a cairo scale factor while consuming
  random numbers for the full size (then only the post-processing is
  approximate). Exactness tests always run at scale 1.
- `tripgen` keeps its field at 540 rows for any picture at least that high, so
  it is nearly size-independent. `neongen` uses separate generators for stars
  and shapes.

**Global state in synthgen**

- `apply_palette` and `set_hour` rewrite module globals (`SKY`, `SUN_TOP`,
  `LINE_COLS`, …), and `set_hour` blends the sun colours starting from the
  palette's values. The Python scripts run one picture per process. In Rust,
  make the scene a value computed from (palette, hour, daylight) and passed
  in; never mutate shared colours between renders.
- `TOD is None` (no `--hour`) is its own "classic" look, not the same as any
  hour. Keep that as a separate state.

**The extras must not disturb the base picture**

- Without `--fx` and `--car`, output must be identical to the plain
  generator. Each extra has its own generator (`_rng(env, salt)`), and the
  city windows use a third one (`4242`) so the same windows stay lit as the
  night goes on. Extras stay in the same place at every hour; only their
  brightness follows the clock.

**Surfaces**

- `synthgen.surface_to_pil` reads the ARGB32 surface as plain `BGRA` and drops
  alpha. That is only correct because both layers are opaque by then; keep
  them opaque. `neongen.Layer.image` reads `BGRa` (premultiplied), which
  Pillow un-premultiplies with its own rounding.
- `Canvas.stroke` composites partly transparent strokes through a group
  clipped to the stroke extents. Reproduce the same cairo calls; a plain
  stroke with alpha looks different where a path overlaps itself.

**Day cycles**

- `gnome-dynamic.py` passes the hour to synthgen as text with six decimals
  (`f"{minutes / 60:.6f}"`). To reproduce existing frames, round the hour the
  same way before rendering.
- GNOME caches wallpaper images by file name. Frame names therefore carry a
  six-character hash of the settings; keep that idea (the exact hash need not
  match).

## 7. Architecture

A Cargo workspace with three crates:

- **`core`** — rendering library. No GTK, no file dialogs. Contains the CPython
  generator, the Pillow-compatible image operations, and one module per
  generator. Each generator is a pure function from a parameter struct to an
  RGB image, with a "flat grain" flag for tests and a cancellation flag
  checked between stages.
- **`cli`** — command-line tool with the options of the Python scripts
  (same names and defaults; see each script's `main()`), so pictures can be
  scripted and compared.
- **`app`** — the GTK4 + libadwaita application.

Tests live in `core`: stage A from `rng-vectors.json`, stages B and C from
`golden/`. Keep them runnable with one `cargo test`; mark the `-full` cases as
slow.

## 8. Phases and acceptance

Stop and report at the end of each phase.

0. **Setup.** Workspace, the CPython generator, stage A passing.
1. **Image operations.** Each Pillow operation from section 5 ported and
   tested alone against Python output.
2. **synthgen, classic look.** Four themes, five palettes. All `synth-*`
   golden cases without `-fx`, `-car` or an hour (`-h12`, `-h16.50`) in the name
   pass stages B and C.
3. **Time of day.** `--hour` and `--daylight`. The `-h…` cases pass.
4. **Car and extras.** All remaining `synth-*` cases pass, including the
   single-extra cases and the `-full` ones (the favourites at 7680x2160).
5. **CLI.** Same options as `synthgen.py`. Render the eight favourites from
   `reference/make-favorites.sh` and show them to the owner.
6. **Application** with the synthwave generator (section 9).
7. **tripgen, neongen, gitscape**, each to its golden cases, then into the app.
8. **Day cycles and screens** (section 10).
9. **Flatpak** (section 10).

## 9. The application

The owner gave no interface design; this is a proposal. Show a first version
early and adjust.

**Layout.** One window (`AdwApplicationWindow`): a sidebar with the four
generators, a large preview in the middle, a settings panel on the right. The
preview keeps the picture's aspect ratio and can show a thin line where the
two screens meet.

**Common controls**

- Seed: number field, "random" button, previous/next
- Size: the connected screens' total, 7680x2160, 3840x2160, 5120x1440, custom
- "Variations": a grid of thumbnails for a run of seeds, click one to open it.
  This is how the owner picked every favourite so far.
- Presets: the eight favourites from `make-favorites.sh`, plus saving your own

**Per generator** (names and defaults from each script's `main()`)

| Generator | Controls |
|---|---|
| Synthwave | Theme; palette; sun position (0–1, default 0.72); car (only for `road`, `drive`); nine extras with all/none; time of day on/off with an hour slider 0–24; sunrise and sunset |
| Trip | Style, palette, look, mirror, each with a "the seed picks" choice |
| Neon | Palette ("the seed picks" by default); objects (22); shapes to use; echo (0–1, default 0.3) |
| Git skyline | Folder to search (`~/src`); depth (8); author e-mail; days (365); legend on/off |

**Actions**: save as PNG or JPEG; set as wallpaper; for Synthwave, build a day
cycle (with progress, and cancel).

**Rendering rules**

- Never render on the main thread. Use worker threads and deliver the result
  to the main loop.
- Changing a control cancels the render in progress and starts a new one
  after a short pause (about 150 ms).
- The preview shows the same scene the export will produce (see "Size is part
  of the picture").
- Follow the GNOME Human Interface Guidelines and the system light/dark style.

## 10. Day cycles, screens and the sandbox

What the Python tools do today, outside any sandbox:

- **Day cycle**: 53 frames per wallpaper (hourly, plus every 10 minutes around
  sunrise and sunset; see `frame_times`), a GNOME timed-slideshow XML
  (`slideshow_xml`), and a registration file in
  `~/.local/share/gnome-background-properties/` so it shows up in Settings.
  The owner's setting in `make-favorites.sh` is the shortest day in the
  Netherlands, `08:45-16:29`; without it synthgen uses its own keyframes
  (sunrise about 06:45, sunset about 19:30).
- **Right halves**: the right half of every frame in a `right/` folder and a
  second XML `<name>-right.xml`.
- **Screen switching** (`wallpaper-screens.py`): listens to Mutter's
  `MonitorsChanged` D-Bus signal and to changes of the wallpaper setting.
  Exactly two screens: whole picture, `spanned`. One screen, or three and
  more: right half, `zoom`. Runs as a systemd user service.
- **Setting the wallpaper**: writes `picture-uri`, `picture-uri-dark` and
  `picture-options` in `org.gnome.desktop.background`.

Inside a Flatpak each of these needs a decision. The notes below are from
memory and **must be checked against current documentation** before you
design around them:

- The wallpaper portal probably accepts one image file and cannot set a
  slideshow XML or `spanned`. Day cycles and spanning would then need access
  to the host's settings, which Flathub reviewers ask you to justify.
- Writing the registration file needs a filesystem permission for that folder.
- A Flatpak cannot install a systemd user unit. Screen switching would have to
  run inside the app in the background (background portal) with permission to
  talk to Mutter's display interface.
- `git` is not in the GNOME runtime. For the git skyline, bundle it or read
  repositories with a Rust library, and ask for access to the chosen folder.
- Cutting right halves is plain image cropping; do it in Rust, not with
  ImageMagick.

Propose a permission set to the owner before implementing phase 8, with a
fallback that works through portals only (static wallpaper, no spanning).

## 11. Tooling on the owner's machine

Checked on 2026-11-30: `rustc`, `cargo`, `meson`, `flatpak-builder`,
`blueprint-compiler` and the GTK4/libadwaita/cairo development files are
**not installed**. Flatpak 1.18.4 is, with the `org.gnome.Platform` runtimes
50 and 51 but no SDK.

Ask the owner before installing anything, and say what you need. Do not pin
crate or runtime versions from memory; look up the current ones.

Python 3 with Pillow and pycairo is installed, so you can run the reference
scripts and `tools/make-golden.py` whenever you need another comparison.
There is no pip and no numpy on the system Python.

## 12. Decisions for the owner

Ask these once, together, before phase 6:

- Application ID for Seedscape (it needs a domain or forge account the owner
  controls, for example `io.gitlab.<account>.Seedscape`)
- Licence
- Where the repository lives
- Whether the git skyline and the screen switching are worth the extra
  Flatpak permissions

## 13. Ideas for later generators

Not part of the port. Sixteen ideas were sketched as quick previews; build
none of them until phases 0 to 9 are done, and then only the ones the owner
picks. They matter now for one reason: design the `core` crate and the app's
sidebar so that adding a generator is one new module and one new entry.

`ideas/` holds a 3840x1080 preview of each (`overview.jpg` shows all sixteen)
and, in `ideas/scripts/`, the throwaway Python script that drew it. These
scripts are sketches, not specifications: there is no exactness requirement
and no golden picture, and a Rust version may be designed freely. Previews 13
to 16 use made-up data; 10 to 12 read real machine values but fake the
"heavy load" half and the garden's growth stages.

| # | Idea | Needs beyond a seed |
|---|---|---|
| 1 | Strange attractor: glowing smoke-like ribbons from chaos formulas | — |
| 2 | Flow field: thousands of fine lines following invisible currents | — |
| 3 | Attractor and flow field combined: silky repeating swirls | — |
| 4 | Reaction-diffusion: neon labyrinths like coral or fingerprints | — |
| 5 | Neon circuit board with traces and chips | — |
| 6 | A generated planet seen from orbit, with clouds and city lights on the night side | — |
| 7 | Topographic map of an invented mountain range in glowing contour lines | — |
| 8 | Isometric neon city from above | — |
| 9 | Daily tile: a pattern generated from today's date, different every day | Today's date; a daily redraw |
| 10 | System weather: CPU load is the wind, memory the water level, network traffic the rain | Live machine values; periodic redraw |
| 11 | Disk as a city: folders are districts sized by what is in them | Read access to the chosen folders |
| 12 | Uptime garden: plants that grow while the machine stays up | Uptime; periodic redraw |
| 13 | Today's calendar as a road, with a tunnel per meeting and a car at the current time | Calendar access; periodic redraw |
| 14 | The sprint as a mountain, with a climber showing progress | Issue-tracker access |
| 15 | Build status lighthouse: calm sea when the pipeline passes, red beam and storm when it fails | CI access; periodic redraw |
| 16 | The synthwave city follows the real weather: rain, fog, snow on the roofs | Weather data (network); periodic redraw |

The owner's favourites are 7, 12 and 15. Ideas 1 to 8 are pure generators and
fit the app as it is. Ideas 9 to 16 need live data or a redraw on a timer,
which inside a Flatpak means extra permissions and a background process; the
same questions as in section 10 apply.
