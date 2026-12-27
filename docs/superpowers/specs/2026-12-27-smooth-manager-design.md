# Smooth Manager and the small widget

Approved on 2026-12-27 from a clickable mockup, with one addition: the disk island opens a panel with **all** partitions.

## Why

Smooth is set up in its own panel, and what goes wrong is put right with command line switches. The owner of this fork wants a program to
edit the settings from and to look after Smooth with, and something small that floats and is always at hand.

## What it must do

**Manager**, a normal window (title bar, minimise, maximise, close), with its own shortcut "Smooth Manager".

- Sidebar: Overview, Backup and data, Updates, Fix a problem; then the settings: General, Appearance, Bar, Apps, Home panel, Start and
  search, Notifications, Shortcuts, AI limits, Weather and accounts, Privacy. Below them, always: running or stopped, Restart/Stop/Start.
- A live picture of the screen above Overview, General, Appearance, Bar, Apps, Home panel, Notifications and AI limits. It shows the real
  bar with the settings as they are now. A click on a part of the bar opens the page about it. "Hide picture" puts it away. On Home panel
  the panel is in the picture too. While Smooth is stopped the picture shows a plain Windows taskbar.
- Overview: state and since when, Start with Windows, "Show the small widget", version and check, back up, "Bring my taskbar back".
- Backup and data: save settings to a file, restore, reset; clear the clipboard list, to-dos and events, screen time, everything.
- Updates: check, look by itself, go back to the version before.
- Fix a problem: taskbar back, restart, start beside the taskbar, the last crash report to read and copy.
- "Programs treated as games" can be edited (it could not anywhere).
- Changes take effect at once in a running Smooth. Everything works while Smooth is stopped.
- What removes something asks first.

**Small widget**: about 344 wide, above other windows except when something is full screen, dragged by its top edge, folds into a bubble
with a green or yellow dot. A search through all settings and actions; Taskbar back, Back up, Updates; theme, icon size and do not
disturb; Restart/Stop/Start; a button for the manager. Off until switched on, comes back at sign-in, remembers its place.

**Disks**: a click on the disk island shows every partition, removable ones too, with free and total space. It scrolls when there are many.

## Must not

- Closing the manager must not stop Smooth. Smooth's own settings panel stays.
- No plain files: everything kept goes through the vault. The one readable file is the backup, which the user saves where they choose.
- Nothing is sent anywhere that was not sent before.

## Approaches

1. **Part of `smooth.exe`, drawn with Smooth's own views (chosen).** One update, one encryption, the picture is the real bar and the pages
   are the ones Smooth has. Costs work on a normal window for an engine made for overlays.
2. A separate program in Flutter or a browser view. Quick to draw, but a second program to update, a second copy of every setting and an
   imitation of the bar, which would soon be wrong.
3. Making the existing panel larger. Little work, but it is gone exactly when it is needed: when Smooth is stopped or has crashed.

## Choices left to the builder

- Manager and widget are processes of their own (`--manager`, `--widget`), so that they survive Smooth.
- Whoever saves settings merges its own changes into what is on disk, so no copy overwrites another one's change.
- The widget steps aside for anything full screen, not only for games.
- The file of the version before stays beside the program after an update. Going back is offered only to versions that can read the
  encrypted data.
