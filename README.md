<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The bar over three wallpapers: its glass takes their colours while the pill shows music, a message and the volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">A shell for Windows 11: a floating bar of glass islands, and one pill that grows into whatever you need.</p>
<p align="center"><a href="https://github.com/Azaki12/smooth/releases/latest">Download</a> · <a href="https://discord.gg/ypYdthMUR6">Discord</a> · <a href="docs/GUIDE.md">Guide</a> · <a href="CHANGELOG.md">What is new</a></p>

![Dark theme: quick settings, home panel and Start above the bar](docs/images/dark.jpg)

Smooth takes the place of the taskbar, the Start menu, Alt+Tab and the quick settings. It is one native program
written in Rust, drawn by the compositor that Windows itself uses. No browser engine, no background service, no account.

> **State: 0.17, early.** It runs, and it is careful with your taskbar, but it is young, so expect
> rough edges. `smooth --try` starts it next to the normal taskbar and changes nothing.

<p align="center"><a href="https://discord.gg/ypYdthMUR6"><img src="docs/images/discord.webp" width="100%" alt="Join us on Discord: get help, show your desktop, talk to the people who build it"></a></p>

## What it does

**The bar** has one island per thing: apps, date and weather, memory, processor, graphics card, disks, network, virtual desktops, AI plan limits, GitHub
activity, screen time, wallpaper. Drag apps to reorder them. Icons grow under the pointer, windows show live
previews that can be dragged to where the window should go, a program that wants you turns amber. It appears on every
screen, at any of its four edges. It can hide by itself, always or only
while a window reaches it: touch the edge of the screen and it comes out from under the pointer, spreading to both
sides.

**Yours to arrange.** Hold an app or an island for a moment until everything shakes, as with the icons on a phone, and drag it anywhere on the bar:
it stays exactly where you put it. Pull an island by its end to make it longer or shorter, such as the list of apps. Lift one over the others and it stays there too, in up to four rows. An app dropped on another one makes a folder that you can name. *Customize the bar*, with a right-click on the bar, puts the bar at the bottom, the top, the left or the right, and chooses what is on it, such as a search box.
The space between the islands can be kept around the middle of the screen, balanced on both sides of it, the same everywhere, or whatever you make of it by hand.
At the left and the right the islands stand above each other and panels open beside them.

![Customizing the bar, with every island outlined](docs/images/customize.jpg)

![A bar with its islands stacked in two rows](docs/images/stacked.jpg)

**One bar for work, another for games.** A profile has its own apps, islands and place on the screen. Change with a click, or let it come at a time of day or with an app.
**Window layouts** remember which apps are open and where, start what is missing, and put every window back.

**Two apps side by side.** Right-click an app and choose *Side by side with…*: from then on one button opens both, each on its half of the screen. A single window goes to a half, a third or a quarter
when you drag its preview off the bar onto one of the small pictures of the screen that appear.

**Buttons of your own** open an app, a folder, a website or a command with one click.

![A bar with a profile and virtual desktops, a folder of apps, the profiles, the graphics card, and the settings for all of it](docs/images/profiles.jpg)

![The bar at the left edge, next to the home panel, quick settings and the AI limits](docs/images/side.jpg)

Hover over a player on the bar to play, pause or skip tracks from its window preview. Smooth shows the controls the
player offers to Windows when it can match the app to a single media session. Turn off *Settings → Home panel → Music*
to hide these controls.

**It answers to the touch.** Icons give way when pressed and hop when they open something, until its window is there. Buttons
light up from the point of the click, islands rise to meet the pointer. There is a calm style without the bounces, and
three speeds.

**A floating clock** for the desktop or above your windows: digital or analog, in your own typeface, colours, shape and size, on glass or on nothing at all. Under it stand the time in other cities, and the days until
something you look forward to.

![The floating clock in six of its looks, and its settings](docs/images/clock.jpg)

**Sticky notes** float above your windows too: cards in one small window, each with its own colour, writing and paper. Give one an alarm and the bar rings when its time comes, or choose the day it should show up.
They can be checklists, repeat every day or month, carry pictures, tags and links, be locked with Windows Hello, and stand in a window of their own. **Win+Shift+N** begins a new one from anywhere.
What you complete is kept in a history by day, where you can search all of them.

![Sticky notes with a checklist and a picture, an alarm being set, what else a note can do, the history by day, and the bar when a note rings](docs/images/notes.jpg)

**The pill** in the middle shows what matters now: the music with a live sound wave, a running timer, the next event, a
notification, a volume change, a microphone or camera in use, a headset that is almost empty, a login code to copy. Click it and it becomes the home panel:

- player with seeking, timer and focus mode;
- stash: the last things you copied, and files you dropped on the pill, ready to be dragged out again into any program;
- to-do list, notifications, calendar. Before a meeting there is a button to join it. “Dentist at 3 pm tomorrow” is enough to add an event, and while you type it the field shows the day and
  the time it understands.

![What the pill can be: a message, music, a timer, a call, an alarm, the next event, the volume, a login code, an agent with a question](docs/images/pill.jpg)

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>: texts, links, colours, files, and pictures you can actually see.
Type to search, arrows to choose, and <kbd>Enter</kbd> puts it right where you were typing. What you use often can be kept for good.
Texts you type all the time become **snippets** with a name of their own: type `address`, and there it is. A right-click pastes a text in another way: in one line, in capitals, without extra spaces.

A copied text **keeps its looks**: typefaces, sizes, colours, links, tables, and the pictures in it. So a mail signature can be copied once from Outlook, saved as a snippet, and pasted into any mail as it was.
In a snippet you can change them too: bold, italic, underlined, size, typeface, colour. *Paste as… → Plain text* leaves them out.

![A mail signature kept as a snippet: in the list with its picture, and open to be changed](docs/images/snippet.jpg)

The button in its upper right corner turns it into a **floating clipboard**, which stays open until you are done: click one thing after the other and each goes where you are writing.
Nothing in it moves while your pointer is on it. Fold it into a small island when you need the room (the island keeps its place, wherever you put the open one), drag it anywhere, and pull it narrower to have only the list.

![The floating clipboard, the same pulled narrow, and folded](docs/images/board.jpg)

**A screenshot** flies into the pill and waits there for a few seconds. Drag it straight into a chat or a folder, or point at it for a
closer look, draw on it, or take the text out of it. If you do nothing, it goes away by itself, and is in the list if you need it later.

![The clipboard list and a screenshot in the pill](docs/images/clipboard.jpg)

**The text in a picture** can be marked like any other: press the letters on a picture you copied or a screenshot, drag over the words you want, and copy them, or take all of it at once.
It works in long screenshots of a whole page too, and the reading is done on your computer.

![A picture of a ticket with its booking number marked](docs/images/words.jpg)

**Start and search** open with the Windows key: apps, Steam games, settings, files, sums, a few words with a meaning
of their own (`timer 10`, `yt lo-fi`, `gh rust`), and the web. A right click on an app pins it, runs it as administrator, shows where
its file is, or uninstalls it. For a browser there is also *New private window*, on the bar too.
Files come from the index of Windows, your own first. If [Everything](https://www.voidtools.com) is running, Smooth asks that instead. A number in the middle of a name, as in `IMG2027`, is found without it too.

**Alt+Tab** shows live windows. Type to filter, press a number to jump, Delete to close.

**AI plan limits** of all your accounts are one small mark on the bar, a ring for each that empties as the plan is used,
quiet until little is left. A click shows how much of every limit is left, when it starts over, and whether it will last at
this pace. A number with `~` is a guess: that limit has started over since anybody read it. The numbers come from what other programs keep on your computer: [T3 Code](https://github.com/pingdotgg/t3code)
(every account you use in it), the Claude app, Claude Code, also inside Orca, Codex, or [any file or address of your own](#limits-from-anywhere).

**The panels of the islands** show which programs use the processor, the memory, the graphics card and the network. A click brings a program to the front, and a right-click shows where its file is or ends it. The network panel counts only what this computer uses, not what it passes on for others, and names the services of Windows.

![Panels of the islands: AI limits, disks, processor, screen time and network](docs/images/widgets.jpg)

**Agents.** If you let several of them work in T3 Code, the pill can tell you when one is done, has a question or needs your
permission, and a click opens that thread. Off until you switch it on under *Notifications*.

**Quick settings** hold Wi-Fi, Bluetooth, sound output, a volume for every app, brightness (external monitors too), power
mode, colour picker, night light, and the icons other programs keep in the notification area.

![Light theme: weather, notifications in the home panel, and search](docs/images/light.jpg)

Colours follow the wallpaper. There is a dark and a light theme, keyboard control everywhere, names and values for screen readers,
and no movement when Windows is told to show no animations.

**Languages:** English, Čeština, Deutsch, Español, Français, Italiano, Magyar, Polski, Português, Tiếng Việt, Türkçe, Русский, العربية, 日本語,
简体中文, 繁體中文 and 한국어. Smooth follows the display language of Windows, or the one you choose under *Settings → General*. In Arabic everything is laid out from right to left. A better word
or another language is [a small change](CONTRIBUTING.md#languages).

![Smooth in Arabic, laid out from right to left](docs/images/arabic.jpg)

| Keys | |
|---|---|
| <kbd>Win</kbd> or <kbd>Ctrl</kbd>+<kbd>Esc</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar; with <kbd>Shift</kbd> a new window |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>N</kbd> | notifications in the home panel |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>V</kbd> | volume of each app, and where the sound goes |
| <kbd>Win</kbd>+<kbd>B</kbd> | focus the first notification-area icon in quick settings. Use the arrows to choose one and <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key to open its menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it without pasting, <kbd>Ctrl</kbd>+<kbd>P</kbd> keeps it, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> shows only pictures, texts or files |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows |
| middle click on an app | new window by default. Turn on *Settings → Bar → Apps → Middle-click to close an app* to close all its windows instead |
| drag a file onto an app and hold it there | bring its window forward to drop the file in; with several windows, choose one of the previews |
| drag an app | put it elsewhere on the bar, or move it between the bar and the panel behind the three dots |
| hold an app or an island | everything shakes and can be arranged; pull an end to change the length; an app dropped on another one makes a folder; <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes a move back |
| drag a window's preview | move the window there, also to another screen, or drop it on a part of the small screens; <kbd>Esc</kbd> puts it back |
| right click | menu; <kbd>Shift</kbd>+right click on a notification-area icon to pin it, unpin it or end its program |

Each of these can be handed back to Windows in the settings.

With the bar at the bottom or the top, turn on *Settings → Bar → Floating panels* to open Start, search, quick settings and other panels above the bar without moving its icons.
If the bar is at the top, panels open below it. Turn the switch off to let the islands expand again.

To show the bar on the main monitor alone, turn off *Settings → Bar → On every screen*. With a bar on every screen, *Open apps* below it chooses
whether each shows all open apps or only those with a window on that screen.

Turn on *Settings → Bar → Islands → Show desktop* for a button in the corner that works like <kbd>Win</kbd>+<kbd>D</kbd>.
Click it to show the desktop and click again to bring your windows back.

While Smooth runs, notifications show once, in the pill and right when they arrive, and the banners of Windows stay out of sight. Calls, alarms and reminders keep their buttons there.
To get the banners back, turn off *Settings → Notifications → Hide the banners of Windows*.

To keep a notification-area icon on the bar, open quick settings and drag it onto the bar, or choose *Pin icons* beside *In the background*.
Drag a pinned icon along the bar to reorder it, or off the bar to unpin it.
You can also use *Settings → Bar → Tray icons*. Pinned icons appear together while their apps are running.
When space runs out, select the count to see the rest in quick settings.

![Smooth Manager, the small widget, and what it folds into](docs/images/manager.jpg)

**Smooth Manager** is a window to look after all of this, also while Smooth is stopped. It starts, stops and restarts Smooth, holds every setting next to a
picture of your bar, saves the settings to a file and reads them back, clears what Smooth remembers, updates or goes back a version, and
returns your taskbar. Start to type in it, or in the settings, and it finds what you are looking for. Right-click the bar and choose *Smooth Manager*; it is also in Start once Smooth is installed, and `smooth --manager` opens it
everywhere. The *small widget*, in the same menu, floats above other windows, finds any setting or
action by a word, and folds into a small island. Pull its edges to change its size. Switch it off again in the manager, under *Floating windows*.

![The page for everything that floats, and the floating battery](docs/images/floating.jpg)

**Everything that floats is on one page.** *Floating windows* in the manager switches the small widget, the clock, the clipboard, the notes and the battery on and off, has their settings, and puts them back where they began if you cannot find one.
The **floating battery**, for computers that have one, shows how full it is and how long it lasts above everything, also above films and games unless you switch that off.

![The page for what starts with Windows: each program with its memory, its switch, and a button to undo](docs/images/startup.jpg)

**Less in the background.** *Settings → Startup apps* lists what starts when you sign in and how much memory each program takes right now. Its switches are those of Task Manager,
nothing is ever deleted, and *Undo* puts a switch back exactly as it was. For what starts for everybody on the computer, Windows asks for an administrator.

![The page against what Windows does without being asked: each switch with what it does, its downside, and whether it asks for an administrator](docs/images/debloat.jpg)

*Settings → Debloat* stops what Windows does without being asked: Edge that loads in advance or goes on after it was closed, tips and ads in Start and on the lock screen, suggested apps,
web results in its search, the advertising ID, snapshots of Recall, and more diagnostic data than needed. Nothing is switched until you do it, every switch names its downside, and switched off again everything is
exactly as it was. The Edge switches free memory, and so does removing Widgets, Copilot, Teams, Clipchamp or News there; the others are about advertising and data. Smooth itself never runs as administrator: where one is needed, Windows asks, for that one change.

## Your taskbar always comes back

Replacing a part of the system is only acceptable if it can never leave you without one.

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Smooth quits, crashes or is killed, even together with its process tree or with
  everything called `smooth.exe`, that one puts the taskbar back. It runs under a name of its own, `smooth.guard.exe`, and if it is
  the one that is killed, Smooth starts another. After a crash it also starts Smooth again, unless it had been running for less than a minute.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: *Bring my taskbar back* in Smooth Manager, or `smooth --restore`. Both also end Smooth.

## Getting it

Download `smooth.exe` from the [latest release](https://github.com/Azaki12/smooth/releases/latest). It is one file:

```
smooth.exe --try        beside the Windows taskbar, no keys taken
smooth.exe              the real thing
smooth.exe --manager    the window to manage it from
smooth.exe --install    copies it to your programs, with a shortcut
```

The file has no certificate Windows knows, so Windows may warn about it the first time. To build it yourself, get [Rust](https://rustup.rs) and the
Visual Studio C++ build tools, and run `cargo build --release`; the program is then in `target\release`.

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it, with everything it added elsewhere. Settings, to-dos and the rest
are kept [encrypted](#what-it-keeps) and are only deleted if you say so.

Needs Windows 11 on x64. So far it has run on two builds of Windows, 26200 and 26300.

**Updates** come from inside. When there is a new version, the pill says so; a click shows what is new, and *Update now* brings
it. Smooth is back within a second or two, with the timer still running. If the new version does not start, the old one takes its place
again. Only versions signed with the key of this project are offered. Nothing is installed without that click, and *Settings → About* has a switch to stop looking.

## What it costs

Release build. The size is that of 0.17. *Fast* is a Ryzen 7 9800X3D with a Radeon RX 7900 XTX, as measured for an earlier version; *ordinary* is a computer with eight logical cores, measured with 0.13.0 in December 2026:

| | |
|---|---|
| Program file | 8.4 MB; while it runs a second name for the same file is beside it, `smooth.guard.exe` |
| From starting it to seeing the bar | ordinary: 130–200 ms (the first two of seven starts took longer, up to 2.6 s); fast: 120–150 ms |
| Private memory, one 1080p screen | 24–27 MB; 36 MB after Start has shown its apps |
| Private memory, three screens | 37 MB |
| Processor while nothing is touched | 0.4–0.9 % of one core, with the memory, processor and disk islands on |
| The guard process | under 1 MB |

The interface sleeps between events, and the compositor moves things at the refresh rate of each screen without it. Processor
time at rest comes from reading the load for the islands every two seconds, and from the sound wave while music plays.

## What it keeps

Everything Smooth saves for itself is encrypted with AES-256, in a place worked out on your computer. The key is random and Windows
keeps it for your account, so:

- another user, another computer or a stolen disk gets nothing out of these files, and copying them elsewhere does not move your settings;
- a program that runs as you and knows how Smooth works can still read them, as with everything else of yours. Names that say nothing
  only stop those who look for well-known files.

`smooth --export settings.toml` writes the settings to a file you can read, change and take along, and `smooth --import settings.toml` reads
it back while Smooth is not running. What the file does not speak of stays as it is, and what nobody can make sense of is named. That file is
not encrypted: it is yours. If it holds calendar links, whoever has it can read those calendars. Files of versions before 0.7 move in by themselves.
A copied picture that you open or drag into another program is lent to it as an ordinary file, for an hour at most.

## Privacy

There is no telemetry and no account. One thing is on from the start, and can be switched off under *Settings → About*: a few times a
day Smooth asks GitHub whether there is a new version. GitHub sees what it sees of every visitor, an address and the name of the program. Everything
else talks to the network only once you switch it on:

| | |
|---|---|
| New versions | nothing about you or your computer, to [GitHub](https://github.com/Azaki12/smooth/releases) |
| Other cities on the floating clock | the name you type, if it is not in the list, to [Open-Meteo](https://open-meteo.com) |
| Weather | what you type to find your town, then its coordinates, to [Open-Meteo](https://open-meteo.com) |
| GitHub activity | your public contributions page, once you enter a user name |
| Calendars | the `.ics` addresses you add |
| AI plan limits | the `https://` addresses you add, if any |

Login codes are found by looking at notifications on your computer, stay there, and are never written to the disk unless you
pin one. The clipboard list, pictures included, stays on your computer, encrypted. It can be switched off, and
leaves out what password managers mark as private. AI plan limits come from files T3 Code, the Claude app, Orca and Codex keep on
your computer and from the status line of Claude Code, which you can connect and disconnect in the settings; Smooth never
signs in anywhere for them. The pictures of people in notifications come from the list of notifications Windows keeps, which
is only read while the home panel, the pill or login codes need it.

## Limits from anywhere

*Settings → AI limits → Something else* takes the path of a JSON file or an `https://` address. Whatever can write this
can put a limit on the bar:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` is a percentage unless there is an `of`. `resets_at` is a date or Unix seconds, `minutes` is how long the limit runs; both
may be left out. For several accounts, give a list of these, or `{"accounts": [...]}`. The file is read again every few minutes.

## Known limits

- Win+Tab, and moving windows from one virtual desktop to another, stay with Windows.
- Night light and casting have no public interface, so those tiles open the page Windows has for them.
- While a program that runs as administrator is in front, Windows keeps its keys from normal programs, so the Windows key and
  Alt+Tab behave as usual there.
- Some parts have only been tested with made-up data, because the computer they were written on does not have the hardware:
  battery, laptop brightness, joining a Wi-Fi network.
- Not tried at all: touch screens, input method editors, games in exclusive full screen, ARM64.

## The code

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows; fully unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar |
| [`crates/shell`](crates/shell) | the program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to change it.
The film and the banner above are code too: see [`film`](film).

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used in anything, under
MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

This is a modified fork of [fursonek/smooth](https://github.com/fursonek/smooth), under the same GPL-3.0 licence. Updates come from this repository.

Smooth is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
