# Gloaming as a background wallpaper generator

The goal (decided 2026-12-01): Gloaming runs in the background and makes the
wallpaper itself, always at the native resolution of the connected screens.
The window is where you choose *what* it makes and *when*; the background
service does the rest.

## What changes

Today the window renders at a size you pick (default 7680×2160), you press
*Set as Wallpaper*, and the background part only switches between that
picture and its right half when screens come and go. Day cycles are 53
frames rendered in advance.

From now on the background service renders every wallpaper itself, at the
size of the screens as they are connected at that moment. The right-half
rule is no longer needed for this (it stays for
saving pictures). Pre-rendered day cycles stay, as a choice under "Time of day".

## Native resolution

- **Settings route** (GNOME settings reachable, docs/permissions.md option B):
  render one picture for the bounding box of all screens in device pixels
  (`size::screens()`) and set it with `picture-options = spanned`. One
  screen is the same case with a box of one screen. Mirrored screens count
  once. Screens with different scale factors use the largest scale, as
  `size::screens()` already does.
- **Portal route** (no settings access): GNOME shows the same picture on
  every screen (`zoom`), so render at the size of the largest screen.

The same seed at another size is another scene (the brief's "size is part of
the picture"). The owner chose: **render anew at the native size** when the
screens change, even though the scene then differs. No cropping.

## When to render

| Trigger | What happens |
|---|---|
| Screens change | Always: wait until the screens settle (1 s), then render for the new size. Until that picture is there the desktop is black, as the old one would be stretched over the new screens. |
| Time of day | The gallery's *Time of Day* row: **Fixed** (the hour the scene has), **Live** (rendering the current hour, `--hour`, with the sun times set in the editor, every 10 minutes and on wake from suspend) or **Day Cycle** (frames plus slideshow XML, `core::cycle`, rendered in advance at the native size, which GNOME plays by itself with cross-fades). Synthwave, Planet and Metropolis scenes (the generators whose `Kind` has `at_hour`; the gallery's text is made from that list). Trip, Neon, Flow, Topo, Relief, Tangle and the studio's generators have no time of day and stay as they are. |
| Daily | The gallery's *Change* row, **Every Day**: at the first chance after midnight (or at login on a new day), the next ticked tile. Only when there is something to change to: more than one tile ticked, or Surprise Me. |
| On request | A click on a tile, *Next*, or *Use as Wallpaper* in the editor. |

### Live or pre-rendered time of day

| | Live | Pre-rendered |
|---|---|---|
| CPU during the day | a render every 10 minutes | none; GNOME plays the slideshow |
| Gloaming must be running | yes | no (only to re-render when screens change or a new day's pick comes) |
| Cross-fades | no (each new picture replaces the last) | yes |
| Waiting before it shows | one render (seconds) | the whole cycle first (53 frames at 7680×2160: a few minutes) |
| Disk | one picture | the frames (about 130 MB as JPEG) |
| Sun times | can change at any moment | a change renders the cycle again |

Pre-rendered cycles are kept per screen size (the last few sizes), so going
back to a known setup, such as docking and undocking a laptop, switches
straight to the cycle already made. For a new size, Gloaming first renders
the frame for the current time, sets it, and then builds the cycle and
switches to it when it is done. With "daily", the next day's cycle is built
during the evening so it is ready at midnight. The gallery shows how far a
build is, with a way to stop it.

## What to render: the ticked tiles

The gallery has a tile for every wallpaper: *Surprise Me*, the built-in
favourites, and your own presets. A tile is ticked when it takes turns on
the desktop; the ticked tiles take turns in the gallery's order.

- **Click** a tile (its picture or its name): it is the wallpaper now. With
  fewer than two tiles ticked it becomes the only one ticked. With two or
  more the ticks stay: a ticked tile is just shown, an unticked one is
  shown without joining them, and *Next* and the daily change go on with
  the ticked ones from the first. A click on a tick box only ticks or
  unticks; it never shows the tile.
- **Tick** a tile: it joins the rotation; what is showing stays. The first
  tick (with nothing ticked) puts it on the desktop.
- **Untick** the one showing: the next ticked one shows. Untick the last
  one, or press *Stop*: Gloaming no longer makes the wallpaper, and nothing
  is ticked.
- **Surprise Me** is a tile like the others: when it is its turn, a random
  scene is made within its choices (which generators, and per generator
  which styles, palettes or themes; the rest of the settings as last used
  in the editor). *Next* with only Surprise Me ticked makes a new surprise.
- A deleted preset leaves the rotation; an edited one shows its new
  settings.

The pick is stored (the tile, the scene with its seed, and the day it was
made), so a re-render for new screens or a new hour keeps the same picture,
also for Surprise Me. Settings files of earlier versions are read as ticks:
"random" mode ticks Surprise Me, "favourites" mode keeps its ticks, "one
scene" ticks nothing.

## Running in the background

- Rendering happens on a worker thread at low priority (nice 10), one render
  at a time; a newer request cancels the one in progress (`Cancel`).
- In power-saver mode (`GPowerProfileMonitor`, no permission needed) the
  time-of-day trigger slows to hourly.
- Every render gets a new file name (GNOME caches pictures by name); the
  previous one is deleted after the new one is set. Files live in the app's
  data folder, as now.
- A full 7680×2160 synthwave render takes about 6 s and several hundred MB of
  memory at its peak; memory is returned after each render.
- The Background portal status line says what is showing, e.g.
  "Synthwave City 7, 16:30, 7680×2160".
- Started at login with `--background` (as now). It keeps running while it
  makes the wallpaper, and quits at once when it does not. It stops when the
  user picks another wallpaper in GNOME Settings; the ticks are kept, and
  *Resume* in the gallery (or choosing Gloaming's picture again in
  Settings) starts it again.

## After an update

`flatpak update` installs the new version, but the Gloaming that runs in
the background is still the old one. Flatpak puts a file `/app/.updated` in
the sandbox of a running app once it is updated (or removed); Gloaming
watches for it, and also looks at its ticks and when the window closes.

- **No window open:** Gloaming restarts into the new version at once.
- **Window open:** a banner under the header bar says "Gloaming was
  updated", with *Restart*. Restart opens the new version's window. With
  changes in the editor it asks "Discard Changes?" first; *Cancel* keeps
  them and the old version. Closing the window restarts into the background
  when Gloaming makes the wallpaper, and just quits when it does not (the
  next start is the new version).
- **How:** the application allows replacement, and the new instance is
  started through the Flatpak portal (`org.freedesktop.portal.Flatpak`,
  `Spawn` with "latest version") with `--gapplication-replace`, plus
  `--background` without a window. It takes the application's name on the
  bus; the old one is told it lost the name and quits. If the new one
  cannot be started (Gloaming was removed, for one), the old one carries on
  and does not try again; with `GLOAMING_LOG` it says so on stderr.
- `GLOAMING_UPDATED_FILE` (`app/src/dev.rs`) stands in for `/app/.updated`
  outside a Flatpak; the program is then started again itself.

## The window

- It opens on the **gallery**: on the left a sidebar of categories (*All*,
  then one per generator) under its own header bar with the main menu; in
  a narrower window it slides over the tiles, with a button at the start of
  the header to show it. The category stays while Gloaming runs. A
  *Search* button at the start of that header (or Ctrl+F, or typing in
  the gallery) opens a search bar above the categories: while it has text,
  the gallery shows the tiles of every category whose name or generator
  contains it, titled "Search Results" (or "No Wallpapers Found"), without
  *Surprise Me* and *New Wallpaper*. No category is selected meanwhile;
  emptying or closing the search (Escape) brings the category back, and
  choosing a category ends the search. In a narrow window the categories
  slide in with the bar. The
  content's header bar is titled after the category ("All Wallpapers",
  "Planet"), with *New* at its start and the pane button at its end, over
  the tiles and, on the right, a utility pane (F9 shows or hides it; in a
  narrow window it slides over the tiles). The pane has *On Your Desktop* (what is showing, e.g. "Synthwave
  City 7, 18:10, 2880×1920 · made today 18:11", the size it renders at,
  *Next* and *Stop*, or *Resume*, and a day cycle's build with its *Stop*),
  then *Time of Day* and *Change* as radio rows, each explaining itself.
  With more than one tile ticked, *On Your Desktop* says how many take
  turns.
- A tile shows the part of the picture that belongs to one screen (the
  rightmost), cut to 16:10. Each tile has an *Edit* button (a built-in
  favourite opens as a copy; for Surprise Me, its choices), and a right
  click opens a menu with *Edit*, *Duplicate* (one of your own with the
  same scene under the next free name, such as "Synthwave City 7" for the
  built-in City 7 or "Evening 2" for your Evening; not ticked, not put on
  the desktop, and the gallery keeps its category or search), and *Delete*
  for your own. A category
  shows that generator's tiles; *Surprise Me* is only in *All*, and its
  caption says when it makes a new scene ("every day", or "when you click
  Next"), with the last one in its tooltip. The last tile, *New Wallpaper*,
  is in every category; it takes no turns. In *All* it and *New* offer the
  generators; in a category they open the editor for that generator at
  once.
- **New** or **Edit** opens the **editor** for one generator. Its preview
  is always at the native size, so it shows what the background renders.
  *Use as Wallpaper* saves the scene to the gallery and makes it the
  wallpaper, as a click on its tile would. Its menu has *Save to
  Gallery…*, and *Export Picture…* and *Export Day Cycle…*, which ask for
  a size (the screens, each screen, common sizes or your own) for use
  outside Gloaming, and, for one of your own, *Delete from Gallery* (asked
  first, as on its tile; then back to the gallery).
- **Saving** never replaces one of your own wallpapers without asking. A
  new scene, or a built-in favourite opened with Edit, is saved as a new
  wallpaper named after the scene (*Save to Gallery…* asks for the name
  first). From then on the editor has your own wallpaper open. Whether it
  changed is decided by comparing the scene (generator, settings, seed)
  with the one opened or last saved. Unchanged, *Use as Wallpaper* only
  shows it and *Save to Gallery…* is off. Changed, both ask "Save
  Changes?": *Save as New* (the default) keeps the original and saves the
  scene under the next free name ("Evening 2", then "Evening 3"; a name
  made from the scene follows the scene, so "Synthwave City 7" with seed 8
  becomes "Synthwave City 8"), *Replace* saves over it (its ticks stay),
  *Cancel* saves nothing and stays in the editor. After *Save as New* the
  new one is what the editor has open, and what *Use as Wallpaper* puts
  on the desktop.
- **Leaving the editor** with changes that are not saved (*Back*, Escape,
  Alt+←, the back mouse button, or closing the window) asks "Discard
  Changes?" first; *Cancel* is the default. Without changes it just goes.
  While there are changes the swipe back gesture is off.

## Open details, chosen as defaults (can be changed)

- Time of day re-renders every 10 minutes.
- "Daily" turns at midnight local time.
- Random mode chooses the seed with the system's random generator (not
  derived from the date), so two machines do not show the same picture.
