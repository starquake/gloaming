# Gloaming in a Flatpak: what it asks for, and why

Proposal for phase 8 (day cycles, right halves, screen switching), written
2026-12-01 against GNOME 51 (xdg-desktop-portal 1.22, xdg-desktop-portal-gnome
51) and the current Flathub rules.

**Decided 2026-12-01: B** (portals plus GNOME's settings), falling back to A
when the settings permission is removed. Not listed in Settings > Appearance
for now; idea 10 without network traffic.

## What is already settled

- **No personal data.** The git skyline stays out of the app, and so do the
  ideas that need folders, calendars, accounts or location.
- **No Mutter permission.** The Python helper asked Mutter's display interface
  (`org.gnome.Mutter.DisplayConfig`) how many screens there are. That interface
  can also *change* the monitor setup, and GTK already tells every app which
  screens exist (`gdk_display_get_monitors`, with a signal when one is plugged
  in or out), without any permission and without an open window. Gloaming uses
  GTK. Mirrored screens have the same position, so they are counted once.
- **No systemd service and no autostart file.** The Background portal does
  both: the app asks once to keep running without a window and to start at
  login. GNOME then lists it under *Background Apps* in the quick settings,
  with a short status line ("Day cycle: Synthwave city 7") and a button to
  stop it.
- **No `flatpak-spawn --host`.** That would let the app run any command on the
  host. (HydraPaper on Flathub does this to call `gsettings`; we will not.)
- **Pictures stay in the app's own folder**
  (`~/.var/app/io.github.starquake.Gloaming/data/`). GNOME Shell runs outside
  the sandbox and can read them there. Saving a copy somewhere else goes
  through the normal file dialog (portal).

## What the portals can and cannot do on GNOME

| Want | Through portals only | Source |
|---|---|---|
| One picture as wallpaper | Yes. GNOME copies it to `~/.config/background`. | Wallpaper portal |
| Ask only once | Yes, without the preview: GNOME asks "Allow Gloaming to set backgrounds?" the first time and remembers the answer. | Wallpaper portal |
| Span one picture over two screens | **No.** GNOME's portal always sets `zoom`, so each screen shows the middle of the picture. | xdg-desktop-portal-gnome `src/wallpaper.c` |
| Day cycle (timed slideshow XML) | **Probably.** GNOME copies the file's bytes without checking them, and Shell plays any file that looks like XML as a slideshow. I checked that GIO sees our XML as `application/xml` even without a `.xml` name. Not yet tried end to end. | gnome-shell `js/ui/background.js` |
| Run in the background, start at login | Yes. | Background portal |
| Notice screens coming and going | Yes, through GTK. | GTK |
| Show the day cycle in Settings > Appearance | No. | |
| Separate light and dark wallpaper | No; the portal sets both to the same picture. | |

## Two choices

### A. Portals only (no extra permissions)

finish-args: only the usual `--socket=wayland`, `--socket=fallback-x11`,
`--share=ipc`, `--device=dri`.

- A static wallpaper is the **right half** of the picture, shown on every
  screen (the whole picture would be cut in the middle).
- A day cycle is the right halves of its frames, set as one slideshow through
  the portal. If GNOME turns out not to accept the XML that way, Gloaming
  instead stays in the background and sets the next frame at each frame time
  (53 times a day, without the cross-fade).
- Screen switching is not needed: it is always the right half.
- GNOME asks once whether Gloaming may set backgrounds.

### B. Portals plus GNOME's settings (recommended for two screens)

Everything from A, plus write access to the user's GNOME settings (dconf):

```
--talk-name=ca.desrt.dconf
--filesystem=xdg-run/dconf
--filesystem=~/.config/dconf:ro
--env=DCONF_USER_CONFIG_DIR=.config/dconf
--env=GIO_EXTRA_MODULES=/app/lib/gio/modules/
```

(The GNOME runtime no longer ships the dconf module for GSettings, so the
Flatpak builds it, with the small patch other Flathub apps use.)

This is what the Python tools did with `gsettings`. Gloaming writes exactly
three keys, all in `org.gnome.desktop.background`: `picture-uri`,
`picture-uri-dark` and `picture-options`. It buys:

- **The whole picture spanned over two screens**, which is what every
  picture is made for.
- **Screen switching**: while it runs in the background, Gloaming swaps to
  the right half (`zoom`) when one screen, or three or more, are connected, and
  back to the spanned picture with two. Only for wallpapers Gloaming set.
- Day cycles set directly, with cross-fades, no dialog, and no copy in
  `~/.config/background`.

The catch: the permission is not limited to those three keys. It lets the
app change *any* GNOME setting, and anyone who looks at the app's
permissions will see that. Flathub has
no rule against it (the linter does not flag it, and apps such as
SaveDesktop and Refine use it), but a moderator reviews every permission and
the reason has to be written in the submission. No wallpaper app on Flathub
uses it yet.

If someone removes the permission afterwards (Flatseal, or GNOME Settings >
Apps), Gloaming notices that its settings no longer reach the desktop and
falls back to A.

### Optional with either: list day cycles in Settings > Appearance

`--filesystem=xdg-data/gnome-background-properties:create` lets a day cycle
show up next to GNOME's own wallpapers, so it can be picked again later
without opening Gloaming. Flathub accepts exactly this (Dynamic Wallpaper,
`me.dusansimic.DynamicWallpaper`). If Gloaming is uninstalled with its data,
GNOME hides those entries again because their files are gone.

My suggestion: leave it out for now; it is easy to add later.

## Ideas 10 and 12 (system weather, uptime garden)

- Both run in the background through the same Background portal and redraw
  on a timer. Rewriting the wallpaper file is enough: GNOME Shell watches it
  and reloads it.
- Uptime, CPU load and memory are readable inside the sandbox
  (`/proc/uptime`, `/proc/stat`, `/proc/meminfo`) without permissions.
- **Network traffic is not.** Without `--share=network` the sandbox has its own
  network with only `lo`. With it, Gloaming would also be able to reach the
  internet, which it otherwise never needs. Proposal: leave the network "rain"
  out of idea 10, or show something else there.

## Verified (2026-12-01)

On this machine (GNOME 51, two 4K screens plus the laptop screen):

- Development build, settings route: a picture spanned over two screens, the
  right half with one, and the switch both ways when the laptop screen was
  turned on and off.
- A day-cycle XML set through the wallpaper portal plays: GNOME moved on to
  the next frame by itself.
- Flatpak (GNOME 51 runtime, dconf module): reads and writes the host's
  `org.gnome.desktop.background`; setting a wallpaper uses the settings
  route; the Background portal writes
  `~/.config/autostart/io.github.starquake.Gloaming.desktop`
  (`gloaming-app --background`); GNOME lists the windowless app under
  Background Apps with its status line; it puts the right version back after
  the wallpaper is changed to the wrong one, and quits by itself when another
  wallpaper is chosen.
- In the GNOME 51 SDK every synthwave, trip and neon golden picture is still
  pixel-identical (cairo 1.18.6, glibc 2.44).

Not seen yet: the spanned day cycle on two screens, the cross-fade itself,
and the Flatpak with two screens connected.

## Sources

- Wallpaper portal: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Wallpaper.html,
  https://github.com/flatpak/xdg-desktop-portal/blob/main/desktop-portal/wallpaper.c,
  https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/src/wallpaper.c
- Background portal: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Background.html,
  https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/main/js/ui/status/backgroundApps.js
- Settings portal (does not expose `org.gnome.desktop.background`):
  https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/src/settings.c
- Slideshows in Shell: https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/main/js/ui/background.js
- Monitors in GTK: https://gitlab.gnome.org/GNOME/gtk/-/blob/main/gdk/wayland/gdkdisplay-wayland.c
- dconf in Flatpak: https://docs.flatpak.org/en/latest/sandbox-permissions.html#dconf-access
- Flathub permissions and review: https://docs.flathub.org/docs/for-app-authors/requirements#permissions,
  https://docs.flathub.org/docs/for-app-authors/linter
- Flathub examples: https://github.com/flathub/io.github.vikdevelop.SaveDesktop,
  https://github.com/flathub/page.tesk.Refine,
  https://github.com/flathub/me.dusansimic.DynamicWallpaper,
  https://github.com/flathub/org.gabmus.hydrapaper
- What Flatpak exports from an app:
  https://github.com/flatpak/flatpak/blob/main/app/flatpak-builtins-build-finish.c
