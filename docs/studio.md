# The studio: scenes in three dimensions

Thirty generators share one renderer, `core/src/studio`: dunes, karst,
reliquary, bismuth, medusa, lanterns, vault, habitat, paradox, orrery, koi,
silk, storm, meadow, ice, canyon, poster, atoll, blossom, circuit, cats,
lasers, cosmos, outpost, arcade, voxels, prompt, terminal, micro and vacuum. Each
is a scene in space, seen through a camera, with light, shadow, mist
and reflections.

## How a picture is made

1. **Building.** From the seed, the style and the four sliders a scene is
   built: where things stand, the camera, the light (`build` in the scene's
   file, which returns a `Stage`).
2. **Light.** For every pixel a ray is walked into the scene
   (`light::march`). Surfaces are described by their distance (signed
   distance fields), or by a height field, or worked out directly. Where a
   ray lands, `Skin::lit` gives the light of the lamps, `shadow` and
   `open_sky` what reaches the place, and one more ray what it mirrors.
   Mist, shafts of light and halos are added along the way. Pixels that
   differ from their neighbours get four more rays.
3. **Developing.** `develop.rs` turns that light into a picture, the same
   way for every scene: depth of field, bloom, exposure, a film curve that
   lets bright colours pale instead of clipping, darker edges, and grain.
   A picture that is ink on paper (`Look::print`, poster) keeps its colours
   as they are instead.

`marks.rs` holds what several scenes draw with: `Strokes` finds the nearest
of many lines (branches, lightning, tracks on a circuit board) quickly, and
`cell` divides a plane into irregular pieces (pebbles, floes, scales).
`solid.rs` lights a scene that is described by distances only: a scene says
how far the nearest thing is and what it is made of (`Solid`), and `seen`
does the walking, the shadows, the mist and the reflections. `Around` finds
the few of many things that are near a place.
`pixels.rs` has a font of eight by eight dots, a `Page` of coloured
characters, pictures of dots, and the glass of an old screen (`tube`).
`games.rs` draws the screens of six games and `cat.rs` a cat in three poses;
the cats of cats, micro and vacuum are the same one.

All text, names and games on the screens are made up in the source. Nothing
is read from the computer a picture is made on, and nothing in them is the
name or the look of a real product.

The pictures are laid out for the whole width: with two screens the scene
has something to look at on each, with one it is composed again for that
shape.

## The same picture everywhere

`maths.rs` has its own sine, power, logarithm and noise in plain
arithmetic, so the golden pictures match exactly on every platform. Do not
use `f32::sin`, `powf` or `mul_add` in a scene.

## Adding one

1. Write `core/src/studio/<name>.rs` with a `static SET: Set`: the id, a
   title, four styles, five palettes, four sliders and `build`. The palette's
   names must be used by no other generator's or shared palette, or a test
   says so. A slider's key becomes an option of the command, so it cannot be
   one every command has (`size`, `count`, `seed`, `style`, `palette`).
   Something in the scene that can be left out may have a `switch`, like the
   person in reliquary and vault: a switch in the editors, an option such as
   `--no-person` for the command. Draw its random numbers either way, so the
   rest stays the same.
2. Add it to `SETS` in `core/src/studio/mod.rs`.
3. In `scenes/src/generators/studio.rs` add it to `KINDS` and give it eight
   built-in wallpapers in `FAVOURITES`.
4. Give it an icon in `mac/Sources/Gloaming/AppModel.swift`.
5. Add a line for every style to `golden/MANIFEST.tsv` and its name to
   `cases!` in `core/tests/golden_studio.rs`, and write the pictures
   ([golden.md](golden.md)).
6. Add a scene for it to `SCENES` in `e2e/test_parity.py`.

Both editors and the command line build their controls from the `Set`; they
need no change.
