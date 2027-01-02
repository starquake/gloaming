# Gloaming

[![CI](https://github.com/starquake/gloaming/actions/workflows/ci.yml/badge.svg)](https://github.com/starquake/gloaming/actions/workflows/ci.yml)

Wallpapers for wide desktops, made from a seed number: synthwave landscapes
with neon ridges, roads and skylines, psychedelic swirls of colour,
floating neon shapes over a shiny floor, planets seen from orbit,
thousands of fine glowing lines following invisible currents, marbling,
whirlpools, streams or magnetic poles, maps of invented mountain
ranges, islands and highlands in glowing contour lines, neon cities at
night seen from above, surfaces in relief: fields of metal blocks lit
from below, layers of cut paper, faceted walls, cracked stone and
hexagonal tiles, and tangles of thick tubes meandering over each other in
layers of depth. And thirty scenes in three dimensions, with light, shadow and
mist ([docs/studio.md](docs/studio.md)): sand dunes, stone towers in the
haze, glowing lattices over black water, stair-stepped crystals, jellyfish,
lantern festivals, server halls, the inside of a turning world, architecture
that cannot be, brass planetariums, koi ponds, folds of silk, thunderstorms,
flower meadows, frozen lakes, slot canyons, printed posters, atolls from the
air, blossom against the sky, circuit boards, cats on roofs and window
sills, laser shows, black holes and nebulae, outposts on other worlds,
amusement arcades, worlds built of blocks, the screens of old computers and
the computers themselves, and robot vacuums that carry on alone. The same
seed always gives the same picture.

Pictures are made for two screens side by side (7680×2160 by default). With
two screens the picture spans both; with one screen, or three, Gloaming
switches to its right half. A synthwave scene or a planet can also become a
day cycle that follows the clock, from sunrise to a moonlit night (or round to
the planet's night side and its city lights).

This is a personal project. The source is public, but I don't accept outside
issues or pull requests.

Found a bug? Post it in [Discussions](https://github.com/starquake/gloaming/discussions).

## Install

Gloaming is a GNOME app (GTK 4 and libadwaita), packaged as a Flatpak:

```sh
flatpak install --user https://starquake.github.io/gloaming/io.github.starquake.Gloaming.flatpakref
```

Updates then arrive like those of any other Flatpak. The runtime (GNOME 51)
comes from Flathub. What the app may do in its sandbox, and why, is in
[docs/permissions.md](docs/permissions.md): besides the wallpaper and
background portals it writes three of GNOME's wallpaper settings, because
spanning a picture over two screens is not possible through the portal.

There is also an **experimental** macOS application (SwiftUI, macOS 14 or
later), built from source with `mac/build.sh`: [docs/macos.md](docs/macos.md).
It works, but it has known issues; the GNOME app is the one to rely on.

## Command line

The generators also run from the command line, with the options of the
original Python scripts:

```sh
cargo run --release -p gloaming-cli -- synth --theme drive --seed 7
cargo run --release -p gloaming-cli -- trip --count 12
cargo run --release -p gloaming-cli -- neon --palette ice --shapes cube,ball,ring
cargo run --release -p gloaming-cli -- planet --world earth --view horizon --hour 17
cargo run --release -p gloaming-cli -- flow --pattern vortex --palette aurora --swirl 0.5
cargo run --release -p gloaming-cli -- topo --terrain islands --palette forest --seed 12
cargo run --release -p gloaming-cli -- metropolis --district harbour --palette ice --seed 5
cargo run --release -p gloaming-cli -- metropolis --style cyberpunk --palette neon --seed 4   # worn towers, signs, holograms and smog
cargo run --release -p gloaming-cli -- metropolis --seed 7 --fx rain,bokeh,lens   # extras: rain, haze, bokeh, searchlights, lens, chromatic-aberration
cargo run --release -p gloaming-cli -- relief --style hex --palette neon --depth 1.4
cargo run --release -p gloaming-cli -- tangle --style curls --palette candy --seed 7
cargo run --release -p gloaming-cli -- dunes --style monolith --palette mars --seed 3
cargo run --release -p gloaming-cli -- medusa --style nettle --swarm 1.5   # likewise karst, reliquary, bismuth, lanterns, vault, habitat, paradox, orrery, koi, silk, storm, meadow, ice, canyon, poster, atoll, blossom, circuit, cats, lasers, cosmos, outpost, arcade, voxels, prompt, terminal, micro, vacuum
cargo run --release -p gloaming-cli -- cycle --daylight 08:45-16:29 --dense 10 --format jpg
```

Besides its own palettes, every generator takes the shared ones
(`gloaming palettes`; [docs/palettes.md](docs/palettes.md)), and the shared
effects that suit it, laid over the finished picture by amount: a bloom, a
bokeh, the streaks of a lens, haze, or an old screen (`--finish`, listed by
`gloaming wallpaper --help`; in the editors under Effects).

The command line and the applications share the generators and the settings
they store, so the built-in wallpapers of the applications can be made here
too, and every scene with a time of day can become a day cycle:

```sh
cargo run --release -p gloaming-cli -- wallpapers
cargo run --release -p gloaming-cli -- wallpaper metropolis "Harbour Ice 5" --hour 19.5
cargo run --release -p gloaming-cli -- wallpaper relief --set style=hex --set depth=1.4
cargo run --release -p gloaming-cli -- wallpaper neon "Ice 9" --finish bokeh,bloom=0.5
cargo run --release -p gloaming-cli -- cycle --generator planet --set world=earth --seed 3
```

`gloaming --help` and `gloaming <command> --help` list everything.

## Building

| Part | Where |
|---|---|
| `core` | the generators, as a library |
| `cli` | the `gloaming` command |
| `scenes` | what the two applications share: settings, wallpapers and the gallery's rules |
| `app` | the GTK app |
| `mac` | the macOS application (experimental): a Rust library (`mac/src`) under a SwiftUI interface (`mac/Sources`) |
| `flatpak/` | the Flatpak manifest and `publish.sh` for the package repository |

The development environment is a dev container (`.devcontainer/`, Fedora with
GTK 4, libadwaita and Rust); `tools/dev cargo test` runs the tests in it, and
`tools/e2e` drives the app in a headless GNOME session there
([docs/e2e.md](docs/e2e.md)). The
Flatpak builds with `flatpak-builder` from `flatpak/io.github.starquake.Gloaming.yml`.
How a release is made, and what CI checks: [docs/releasing.md](docs/releasing.md).

## How it was made

Gloaming started as a set of Python scripts, and the Rust version reproduces
them exactly: its random numbers follow CPython's and its image operations
follow Pillow's, and every generator was checked pixel for pixel against
pictures rendered by the Python code. Those pictures stay in `golden/` as the
tests' snapshots ([docs/golden.md](docs/golden.md)); the scripts themselves
were removed once the port was done. Most of
the Rust code was written with Claude, Anthropic's AI assistant, and reviewed
and tested by me.

## Licence

GPL-3.0-or-later; see [LICENSE](LICENSE).
