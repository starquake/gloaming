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

## When to render (each a setting, any combination)

| Trigger | What happens |
|---|---|
| Screens change | Wait until the screens settle (1 s, as now), then render for the new size. |
| Time of day | Synthwave only, in one of two ways (a setting): **live**, rendering the current hour (`--hour`, with the sun times set in the app) every 10 minutes and on wake from suspend; or **pre-rendered**, a day cycle (frames plus slideshow XML, `core::cycle`) rendered in advance at the native size, which GNOME plays by itself with cross-fades. |
| Daily | At the first chance after midnight (or at login on a new day), pick a new picture (see below). |
| On request | When the settings change in the window, or with *Set as Wallpaper*. |

With none of the automatic triggers on, the wallpaper only changes on request.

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
during the evening so it is ready at midnight. The Background page shows how
far a build is, with a way to stop it.

## What to render (a setting, one of three)

1. **One scene**: the generator, settings and seed set up in the window.
2. **Random from my choices**: which generators (and per generator which
   styles/palettes/themes) may be used; each new picture picks a generator
   and a seed itself. "Daily" makes a new pick each day; the other triggers
   keep the day's pick and only re-render it.
3. **Rotate favourites**: the built-in and saved presets you tick; "daily"
   moves to the next one.

A pick is stored (generator, settings, seed, and the day it was made), so a
re-render for new screens or a new hour keeps the same choice.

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
- Started at login with `--background` (as now). It no longer quits when
  the wallpaper is not its own if a trigger is on; it does stop managing the
  wallpaper when the user picks another one in GNOME Settings, until
  Gloaming's own wallpaper is chosen again in the window.

## The window

- A *Background* page: the trigger switches, the "what" mode and its
  choices, and a line showing the current wallpaper and when it was made.
- The preview uses the native size by default (the "screens" size), so it
  shows what the background will render.
- Saving pictures at any size and building day-cycle frames stay, for use
  outside Gloaming.

## Open details, chosen as defaults (can be changed)

- Time of day re-renders every 10 minutes.
- "Daily" turns at midnight local time.
- Random mode chooses the seed with the system's random generator (not
  derived from the date), so two machines do not show the same picture.
