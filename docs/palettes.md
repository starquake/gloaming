# Shared palettes

Every generator has palettes of its own, made for it: synthwave's sun and
grid, metropolis's walls and windows, a gas giant's bands. Next to those
there is one library of palettes every generator can draw with, in
`core/src/palettes.rs`. `gloaming palettes` lists them with their colours.

A shared palette is a name and a list of 3 to 32 colours, nothing more:

- `stops`: the colours, as `#rrggbb`;
- `ordered`: whether the colours are a run, from one end to the other, that
  may be blended (true for Gloaming's own and for the colour maps), or a set in no order, of
  which a generator takes whole colours;
- `credit`: author, licence and source for a palette made by someone else;
  none for Gloaming's own.

## How a generator uses one

A generator's settings keep one `palette` name. Empty, or a name that is
neither the generator's own nor shared: the seed picks one of the
generator's own palettes, as always. One of its own names: that palette. A
shared name: the shared palette. The command line takes the same names with
`--palette`, and the applications list them after the generator's own (and
after "The Seed Picks", where there is one).

In the code, each generator's `Params` keeps its own palette as it was and
has a field `shared: Option<&'static Shared>` beside it; when that is set,
the shared colours are used instead of the own palette's. What the
generator makes of them depends on how it draws:

| Generator | With a shared palette |
|---|---|
| flow, neon, trip | Take the colours as they come, as their own palettes are lists of colours; an unordered palette is used whole colour by colour. The background is the palette's own darkest hue, nearly black |
| topo | The colours from the lowest contour to the highest, rising to the palette's lightest and on to nearly white at the summits; the ground under the lines a deep shade of the palette |
| synth | The sun from the palette's lightest to a deeper colour, the grid and outlines in its three most colourful colours at full brightness, the sky its darkest hue rising to a dusk |
| metropolis | Walls, roofs and ground dark shades of the palette, neon and windows its most colourful colours brightened; water and parks keep a little blue and green. The time of day works on these as on its own palettes |
| relief | The surface a near-neutral tinted by the palette, the coloured light from its two most different bright colours, paper layers from its colours by lightness |
| tangle | The tubes in front run along the palette's colours (of an unordered one each tube takes one colour, from darker to itself and towards its nearest neighbour), those too dark to show on black left out or brightened and pale ones made more saturated; the tubes at the back take its darkest colours, duller and darker, and the ground is the palette's darkest hue, nearly black |
| swirl | Each region of strokes takes one of the palette's colours as its family, its neighbours chosen far from it (of an ordered palette too, jumping about the run rather than walking it); its strokes are shades of that colour and its nearest neighbours in hue, with now and then one of a far colour. Those too dark to show are left out, dark ones raised and pale ones made more saturated, so the paint stays vivid. The near-black strokes are the palette's darkest hue |
| planet | Gas giants (bands, poles, storm, ovals, haze, atmosphere) and suns (disc, corona, prominences, spots). Rocky worlds keep their colours, which are what kind of world they are, and moons their greys; a moon takes only its own palettes (lunar, tan, icy) |

The derivations are in the helpers of `palettes.rs` (`ascent`, `lights`,
`night`, `shade`, `dark`, `neutral` and the like). They keep to plain
arithmetic, without powers or sines, so a picture comes out the same on
every platform.

## The seed never picks a shared palette

When no palette is set, the seed draws one of the generator's own palettes,
from the same random numbers in the same order as before the library
existed. A shared palette is used only when it is named. That way every
picture made before keeps its look: a seed in a wallpaper, a built-in, a
golden picture, a day cycle on someone's desktop. Adding a palette to the
library changes no picture that does not name it.

Surprise Me does pick shared palettes: with palettes ticked it picks among
those, own or shared; with none ticked, among all of them, own and shared,
by name. That is a choice of settings, not of the seed, so it changes no
existing picture either.

## Adding a palette

1. Add an entry to `SHARED` in `core/src/palettes.rs`: a new name (one
   lowercase word that no generator uses for a palette of its own), 3 to
   32 colours, `ordered`, and a `credit` if someone else made it. Data in
   the source, nothing fetched.
2. `tools/dev cargo test -p gloaming-core palettes` checks the name and the
   colours.
3. Look at it in every generator: render a picture of each with
   `--palette <name>`. The derivations are made for a run of colours with
   some light and some dark in it; a palette of only pale or only very dark
   colours comes out flat in some generators.

No golden picture changes when a palette is added. Do not change or rename
an existing palette: settings and presets name them.

## Palettes made by others

Besides Gloaming's own, the library has well-known palettes by other
people: colour maps from science (viridis, magma, inferno, plasma,
cubehelix, cividis, turbo, cmocean's, Fabio Crameri's, Paul Tol's, Cynthia
Brewer's) and the accent colours of editor themes (Solarized, Nord,
Dracula, Catppuccin, Rosé Pine, Everforest, One Dark). The first five are
in the public domain; the others come under permissive licences that ask
for their notice to travel with the program.

Those notices are in `core/src/palette_notices.txt`, compiled into the
program: `gloaming palettes --notices` prints them and the application's
About dialog shows them under Legal. When you add a palette by someone
else, take the colours and the licence from the project's own source, give
it a `Credit`, and add its notice to that file. Leave out a palette whose
licence you cannot find: a colour list on a collection site is not a
grant.

The colour maps are nine evenly spaced samples of the published tables
(Paul Tol's and Cynthia Brewer's are their own discrete steps). A map that
is published from light to dark is stored reversed, since every generator
reads a run from dark to light. Of a theme only the accent colours are
taken, as a set in no order.
