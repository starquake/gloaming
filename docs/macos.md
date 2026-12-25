# Gloaming on macOS

> **Experimental.** The macOS application runs, but it has known issues. The
> GNOME application is the one to rely on.

The macOS application is the GNOME one made again with what macOS offers: a
SwiftUI interface (`mac/Sources`) on the same Rust that renders the scenes
and decides what the wallpaper should be. It needs macOS 14 or later.

## Building

It needs Rust, Xcode (or its command line tools) and cairo:

```sh
brew install cairo
mac/build.sh
open mac/build/Gloaming.app
```

`mac/build.sh --standalone` copies cairo and the libraries it needs into
the application, so it also runs on a Mac without Homebrew. The application
is signed for the Mac it was built on only; giving it to others needs a
Developer ID and Apple's notary service.

Only `cargo` commands with `-p` work on a Mac (`cargo test -p gloaming-mac
-p gloaming-scenes -p gloaming-core`): the `app` crate needs GTK.

Without a Mac, `tools/dev tools/lint-macos` compiles the Rust side for
macOS and runs Clippy on it. It cannot run the tests or build the
application.

## How it is put together

| Part | Where | What it does |
| --- | --- | --- |
| `gloaming-core` | `core/` | The generators and the day cycle. |
| `gloaming-scenes` | `scenes/` | Everything both applications share that needs no toolkit: the generators' settings, the built-in and your own wallpapers, the rules of the gallery and of saving, which wallpaper is wanted when. |
| `gloaming-mac` | `mac/src/` | A static library with a small C interface (`mac/Sources/CGloaming/include/gloaming.h`): questions and commands as JSON, rendering to RGB bytes, exporting, and the background service. |
| The application | `mac/Sources/Gloaming/` | SwiftUI: the gallery, the editor, the menus, the Settings window, the menu bar item, and everything that touches the desktop. |

The controls of a generator's settings are described by the Rust side
(`mac/src/controls.rs`) and drawn by one SwiftUI form, so a new setting
needs no Swift.

## What is the same, and what macOS does differently

The gallery (Surprise Me, the built-in wallpapers, your own, New
Wallpaper), the tick boxes that let wallpapers take turns, Fixed, Live and
Day Cycle, Only When I Say and Every Day, the editor with its preview,
variations and settings, saving to the gallery, and exporting a picture or a
day cycle all work as in the GNOME application, and the files for your own
wallpapers and settings have the same format (in
`~/Library/Application Support/Gloaming`).

| GNOME | macOS |
| --- | --- |
| Header bar with a menu button | Toolbar, and a menu bar with keyboard shortcuts (File, View, Wallpaper) |
| Side pane with the desktop's settings | Inspector at the right (⌥⌘I) |
| Settings of a scene in a side pane | Inspector with a grouped form |
| Toasts | A message over the bottom of the window, with Show in Finder |
| Runs in the background through the portal | Stays running when its window closes while it makes the wallpaper; Settings has Open at Login and Show in Menu Bar |
| One picture spanned over the screens by GNOME | One picture made for all screens together; each screen is given its part, since macOS has a wallpaper per screen |
| Day Cycle played by GNOME with cross-fades | Day Cycle played by macOS: Gloaming gives each screen one dynamic wallpaper (a HEIC file with every frame and its time), and macOS fades from frame to frame by itself, also when Gloaming is not running |
| Export Day Cycle writes a slideshow file for GNOME | It can also write a dynamic wallpaper: one HEIC file macOS plays by itself once it is added in System Settings > Wallpaper |
| Another wallpaper chosen in GNOME Settings stops Gloaming | The same for System Settings; Resume puts Gloaming's back |
| A new picture every hour on battery saver | The same in Low Power Mode |
| Restarts itself after a Flatpak update | Not needed |

### Day Cycle

A day cycle is first rendered as its frames, as on GNOME. Gloaming then
writes them into one HEIC file for each screen, with the time of day of
every frame, as macOS's own dynamic wallpapers have, and sets those files
as the wallpaper. From then on macOS changes the picture at each frame's
time, with a fade, and goes on doing so when Gloaming is closed. Making the
files takes a moment after the frames are there; the frame for the current
time is on the desktop until then. When the files cannot be made, Gloaming
changes the picture itself at each frame's time, without a fade, and only
while it runs. The files are in `background/dynamic` in Gloaming's data
folder.

### Spaces

The way macOS offers applications to set a wallpaper reaches only the
Space that is showing. For the other Spaces Gloaming uses what macOS uses
itself: the client of the wallpaper agent, `WPSWallpaperServicesClient` in
the private framework WallpaperServices, which sets the picture of a Space
by its name. Every Space of the connected screens has the picture before
you get there, and nothing flashes.

Apple does not document that class. Gloaming looks it up while it runs
and uses it only when its two methods are there in the shape it knows;
on a macOS where they are not, a Space gets the picture the public way, a
moment after it comes up. `mac/Sources/Gloaming/SpaceWallpapers.swift` is
that code. An application in the Mac App Store may not use a private
framework.

## Trying it without touching the desktop

```sh
HOME=/tmp/gloaming-home GLOAMING_DRY_RUN=1 mac/build/Gloaming.app/Contents/MacOS/Gloaming
```

With another `HOME` the settings and pictures go there, and with
`GLOAMING_DRY_RUN` the desktop is left alone: the files for it are made and
their names printed. `GLOAMING_SCREENSHOT=<file.png>` writes a picture of
the window after `GLOAMING_WAIT` seconds (8) and quits; with
`GLOAMING_GENERATOR=<synth|trip|neon|planet|flow|topo|metropolis|relief|tangle|dunes|…>` the editor is open.
`GLOAMING_VERBOSE` prints what Gloaming does to the desktop.
