# How to use Smooth

Ten minutes, from top to bottom. You can undo everything here.

## The bar, piece by piece

Each rounded piece is an *island*. Click one to see more.

| Island | Click it for |
|---|---|
| The pill (your greeting, music, a timer) | the home panel: player, timer, copied things, to-dos, notifications, calendar |
| The four dots | Start and search; the <kbd>Win</kbd> key does the same |
| App icons | the app; again to minimise it. Rest on an icon to see its windows |
| Wi-Fi, sound, battery | quick settings, with the icons other programs keep in the background |
| Date and time | the home panel |
| Disk, memory, processor, network | what is using them, and every partition |
| The ring | how much of your AI plans is left |

**The right button is the key to everything.** On an app it pins, closes or opens a new window, and for a browser a private one.
On any other island, or an empty part of one, it opens the menu of the bar:

![The menu of the bar](images/menu.png)

## Make the bar yours

**Hold an island** for about half a second. All of them begin to shake, and the one you hold hangs on the pointer: drag it where you want it and let go. As long as they
shake you can drag the others too, without holding them first. Click anywhere else, press <kbd>Esc</kbd> or choose *Done* to end it.

For more, right-click the bar → **Customize the bar**, or choose *Customize* while the islands shake. There you can:

1. **Drag an island** along the bar. Let go between two others to put it there, or near an end of the bar to have it stand at that end.
2. **Choose the edge** the bar is at: bottom, top, left or right.
3. **Switch islands off** that you never look at.

*Done* or <kbd>Esc</kbd> ends it. *Put everything back* returns to how the bar came. A short click never moves an
island, so nothing shifts by accident. App icons can always be dragged, also between the bar and the panel behind the three dots, where the apps are that found no room.

![The bar at the left edge](images/side.jpg)

## If the bar takes too much room

Try these in order:

- **Settings → Bar → Hide by itself → When in the way.** The bar leaves while a window reaches it, and maximised windows get the whole screen. Touch
  the edge of the screen to bring it back.
- **Customize the bar**, and switch off the islands you do not need. The pill, the apps and the clock always stay.
- **Put it at the left or the right.** Screens are wide, so that costs less of what you read.
- **Settings → General → Size → Small.**

## Dragging a file into another window

Drag it onto the app on the bar and hold it there for half a second: the window comes forward, and you go on into it. With several windows, their previews
appear first; hold it over one of them. Dropped on the pill instead, it waits in the stash.

## Small icons of background programs

Open quick settings and drag an icon from *In the background* onto the bar: now it is always there. Drag it along the bar to put it somewhere else, or off
the bar to take it down again.

## The manager and the small widget

- **Smooth Manager** is a window with every setting, backups, updates and repairs. It also works while Smooth is stopped. Right-click the bar → *Smooth
  Manager*, or run `smooth.exe --manager`. To find a setting, just type: the search is above the pages, there and in the settings.
- **The small widget** floats above your windows and finds any setting by a word. Right-click the bar → *Small widget*, or run `smooth.exe --widget`. Fold it
  into a bubble with the button at its top and drag it anywhere. *Open the manager* at its bottom leads to everything else. To be rid of it: Smooth Manager → *Overview* → *Show the small widget*.

## AI limits

The panel shows what is **left**, not what is used: 56 % used is 44 % left. If you would rather see what is used, change it in *Settings → AI limits*. A `~` before a
number means that the limit has started over since it was last read, so it is a guess until you use that AI again.

## Keys worth knowing

| Keys | |
|---|---|
| <kbd>Win</kbd> | Start and search. Try `timer 10`, `12*7` or the name of a file |
| <kbd>Win</kbd>+<kbd>V</kbd> | everything you copied |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>N</kbd> | notifications |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows; type to filter |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | the apps on the bar |

## When something is wrong

- **You want the Windows taskbar back:** right-click the bar → *Quit*. If the bar does not answer: Smooth Manager → *Bring my taskbar back*, or `smooth.exe --restore`.
- **A game is covered by the bar:** *Settings → General → Programs treated as games*.
- **You changed too much:** Smooth Manager → *Backup and data* resets the settings, and saves them to a file first if you like.
