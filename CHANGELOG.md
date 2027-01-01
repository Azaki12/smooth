# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth: what they will notice, in plain words.

## Next

### New

- **Copied texts keep their looks.** Copy your mail signature in Outlook, and Win+V pastes it with its typefaces, sizes, colours, links, tables and pictures, also large tables of thousands of rows. The preview shows it as it looks. *Paste as… → Plain text* leaves the looks out.
- **Styles in snippets.** *Save as a snippet…* keeps the looks too, and the snippet window has a row to change them: bold, italic, underlined, struck through, size, typeface, colour, and an eraser that takes them away.
  Ctrl+V in a snippet pastes with the looks, Ctrl+Shift+V without them.
  What you copied before this version was kept without its looks: copy it again.

- **What starts with Windows, on one page.** *Settings → Startup apps* lists the programs that start when you sign in, with what each of them takes in memory right now. Switch off what you do not need, and your computer has less to do in the background.
  They are the same switches as in Task Manager. Nothing is deleted, and *Undo* puts everything back exactly as it was. What starts for everybody on the computer has its switches there too; for those Windows asks for an administrator.

- **Everything finds your files, if you have it.** While [Everything](https://www.voidtools.com) is running, the search in Start asks it. *Settings → Start and search* says which search is in use and can keep it to Windows. Smooth never installs it.

- **Debloat Windows, and back again.** *Settings → Debloat* has switches against what Windows does without being asked: Edge that loads in advance or goes on after you closed it, tips and ads in Start and on the lock screen, suggested apps, web results in its search, the advertising ID, snapshots of Recall, and more diagnostic data than needed.
  Nothing is switched until you do it. Each switch says what it costs and whether it asks for an administrator, and switched off again everything is exactly as it was. *Undo all* and removing Smooth put all of it back if you like.
  Below that you can remove Widgets, Copilot, Teams, Clipchamp and News. To have one back, install it from the Store.

### Better

- **Scrolling answers at once.** Settings, the manager and long panels follow the wheel in about half the time, stay right under your fingers on a touchpad, and go as far as the wheel is set to in the settings of Windows.
- **Files are found much sooner** with the search of Windows too: mostly in well under half a second instead of one or more, and with less work for the computer.
- Your own files come first in the search, then those whose name fits best. A file from somewhere else with a short name used to push them down.
- The settings in the bar show at once what you have changed in the manager.
- *Show me around* begins at the first page. It used to begin in the middle.
- A word with a number in it no longer holds up the search of Windows for half a minute, and is found in the middle of a name too: `2027` finds `IMG2027.jpg`. The name you typed comes first however old the file is, and documents on another disk are found too.
- You can paste a whole path into the search. Each file is there once, long names keep their ending, programs and scripts are marked as such, and Smooth says when something does not open.
- With a decimal comma the calculator reads `2.500` as two thousand five hundred, and writes its results with a comma.
- Smooth also starts on a new Windows that does not have the Visual C++ runtime.

### Safer

- Another program can no longer use a tray icon to make Smooth quit or delete what it keeps.
- If the file with your settings is damaged, Smooth goes on with a copy and says so. It used to begin anew without a word.
- Programs of Windows are started by their full address, so a file of the same name among your downloads is never started instead.

## 0.16.0

### New

- **Sticky notes in your style.** The brush on a note opens ten colours, five kinds of writing (plain, handwriting, pen, book, typewriter), four sizes, bold, and four papers: glass, plain, lined or squared. A new note looks like the last one you made.
- **Alarms for notes.** The bell on a note sets a day and a time. When it comes, the pill in the bar says so with a sound, also while the notes are hidden: *Complete*, *Snooze* for as long as you choose, or *Dismiss*. A note that is completed or thrown away does not ring.
  If the computer was off, it rings when Smooth is back.
- **Notes for a day.** The calendar on a note hides it until the day you choose. Until then it waits under *Planned*.
- **Completed notes.** The check mark on a note completes it. It leaves the list, but is not gone.
- **The history of your notes.** Under *History* is every note by its day: all of them, only the pending ones, or only the completed ones, and a search. A completed one can be taken up again there.
- **Checklists.** Write `[]` and a space in a note, or choose *Checklist* under its three dots, and its lines get boxes to tick. Enter makes the next one, and below it says how far you are: *3 of 5 done*.
- **Notes and alarms that repeat:** every day, Monday to Friday, every week, every month or every year. Complete one and it is back the next time, with nothing ticked.
- **A note in a window of its own.** It stays on top wherever you put it, and is the same note: what you write on it is in the list too.
- **Your own order.** Drag a note by the line at its top to another place, or keep it at the top.
- **Win+Shift+N** begins a new note from anywhere.
- **Tags.** Write `#work` or `#home` on a note, and a click on the tag above the notes shows only those.
- **Pictures on notes.** Paste or drop them, or choose a file. A click opens one. A file or a text you drop on the notes is written down.
- **Your notes for today.** In the morning the bar tells once what there is for the day. When, and whether at all, is in the settings.
- **Notes in the calendar and in the search.** The calendar in the home panel shows the notes of each day, and the search of the bar finds what is written on them.
- **Links.** An address or the path of a file on a note becomes a button that opens it.
- **Locked notes.** They show nothing until Windows Hello knows you: by PIN, fingerprint or face. They close again after five minutes, when you fold the notes, and when you lock Windows.
- **A sound for each alarm:** one of those that come with Windows, a file of your own, or none.
- **A floating battery.** It shows how full your battery is and how long it lasts, above all windows and also above films and games. Drag it anywhere, pull its edges to change its size, or let clicks go through it.
  It is there to choose on computers that have a battery: in Smooth Manager under *Floating windows*, or with a right-click on the bar.
- **Everything that floats on one page.** *Floating windows* in Smooth Manager and in the settings holds the switches of the small widget, the clock, the clipboard, the notes and the battery, and their settings. Before, they were on four pages.
  *Put back* there brings all of them to where they began, if you cannot find one.
- **Take your notes along.** *Save all notes as a file* and *Bring in notes from a file* are in the menu of the notes and in Smooth Manager. Pictures come along, and nothing is doubled. Whoever has the file can read it, and locked notes are left out unless they are open.

### Changed

- **A floating widget folds back to where its small island was.** Open the notes, the clipboard or the small widget, move it anywhere, and fold it: the island is still in its place. The open one opens where you put it the last time. Move the island, and it opens there.

### Fixed

- If the file with your notes was damaged or removed while Smooth was running, the next word you wrote replaced all of them. Now the notes that are still open are saved again.

## 0.15.0

### New

- **Stacked trays stay where you put them too.** What you lift over the bar no longer jumps to the middle of the one below it: it stays exactly there, and nothing else moves. Several fit side by side in an upper row.
  If you take away what one stands on, it comes down.
- **The folded widget, clipboard and notes look like the bar.** Instead of a plain circle they are small islands with a picture in colour, and say whether Smooth runs, or how much is in them.

### Fixed

- With stacked trays, Start and the other panels opened far up, over the whole stack. Now they open right over the row they belong to, and the trays in their way are back when they close. The previews of windows leave stacked trays free.

## 0.14.0

### New

- **Everything stays where you put it.** Drag a part of the bar to any point, and it stays exactly there. It is no longer pulled to its neighbours, the middle or an end, and the others keep their places too, also when you open and close apps. They only step aside where
  you need their room. A part you hide and show again is back in its place, and so is everything when you try another way to share the room and return to *By hand*. To have the room shared for you again, choose *Centered*, *Balanced* or *Even* in *Customize the bar*.
- **Make a part of the bar longer or shorter.** While everything shakes, pull the end of an island. With less room the list of apps puts the rest behind the three dots, and with more they stand further apart. The others leave out what matters least, such as
  the date or the graph. A right-click on an end brings the usual length back.
- **The panels do something.** In the processor, graphics card, memory and network panels, click a program to bring it to the front. A right-click also shows its file in the folder it is in, or ends it.
- **The network panel names the service.** Instead of *Windows itself* it now says which one it was, such as *Windows Update*. For services without rights to look into, that is the one that is connected and at work at that moment.
- **Snippets.** Texts you type often, such as your address, each under a name of its own. They have a tab in Win+V and in the floating clipboard, the search finds them by their name, and *Clear everything* leaves them alone.
  If you close one before you have saved it, what you wrote is still there the next time.
  Press *New snippet* there, or right-click a text you copied → *Save as a snippet…*.
- **Paste as…** in the same menu puts in a copied text without line breaks, without extra spaces, in CAPITAL LETTERS, in small letters, like a sentence or with Every Word Large.
- **Put a window on a part of the screen from the bar.** Drag the preview of a window off the bar, and small pictures of the screen appear: halves, thirds and quarters. Drop it on one.
- **Two apps side by side with one click.** Right-click an app → *Side by side with…*. Both are then behind one button that opens them next to each other.
- **Buttons of your own** for an app, a folder, a website or a command. Switch on *Your own buttons* in *Customize the bar*; what they do is under *Settings → Apps*.
- **Sticky notes.** Coloured cards in a small window that floats above the others and folds into a bubble. Right-click the bar → *Sticky notes*. They are kept encrypted, like everything else.
- **A warning before your headset or mouse is empty**, at 20 % and at 10 %, for Bluetooth devices that tell Windows how full they are. If you like, also when one is connected or gone: *Settings → Notifications*.
- **Other cities and days to count down to** under the floating clock: *Settings → Floating clock*. Towns that are not in its list are looked up at Open-Meteo, in your language.
- **Arabic**, with everything laid out from right to left. You can also write appointments and sums with Arabic digits.
- **Undo while you arrange the bar:** <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Y</kbd>, or the two arrows in *Customize the bar*.
- **A short tour** after the first start. You can see it at any time: right-click the bar → *Show me around*.

### Fixed

- **The network island counted the traffic of other devices** while your computer was their way to the internet, for example with NetControl or a shared connection. It now shows only what this computer uses.
- In Vietnamese, Japanese, Chinese and Korean, a new appointment did not understand a date with the month written out.

## 0.13.0

### New

- **Choose the words you want in a picture.** The button with the letters now opens the picture large. Drag over the words, or click twice for one word and three times for a line, and press *Copy*. *Copy all* takes everything.
  <kbd>Ctrl</kbd> and the wheel make the picture larger. A right-click on the button with the letters copies all of the text at once, as a click did before.
- **Islands can be stacked.** Hold an island until everything shakes, lift it over another one and let go: it stays on top of it. Up to four fit over each other. Drag one away to the side, and it stands in the row again.
  Windows make room for the higher bar. At the left or the right of the screen, stacked islands stand next to each other.
- **Which app uses the network.** The network panel now lists the programs that download and upload right now, as the processor panel does for its load. What Windows does by itself, such as an update, has a line of its own.
  This needs Windows 11 24H2 or newer, which counts it. Older versions show the panel as before.

### Fixed

- **The network island showed traffic while no program used the network.** It also counted what other devices call out to everybody on the same network, and now and then took a single packet for a high speed. Neither happens any more.

## 0.12.0

### New

- **A floating clipboard.** What you know from Win+V, but it stays open until you are done. Press the new button in the upper right corner of Win+V, or right-click the bar → *Floating clipboard*.
  Click something, and it goes where you were writing. Fold it into a bubble when it is in the way, drag it anywhere, and pull its edges to change its size: narrower, it is only the list.
  Nothing in it moves while your pointer is on it.
- **Copy the text in a picture** right from the list, under Win+V and in the floating clipboard: point at the picture and press the letters on it. The text is then in the list as well. Long screenshots of a whole page work too.

### Changed

- **Notifications appear where the pill is.** While the bar was hidden, the pill always came out in the middle of the screen, wherever you had put it. Now it comes out at its own place on the bar.

### Fixed

- **The floating clock goes at once when you quit Smooth.** It used to stay for another twenty seconds.

## 0.11.0

### New

- **A floating clock.** Digital or analog, with or without seconds and date, in a typeface, colour, shape and size of your own, on glass, on a colour or on nothing at all.
  It lies above your windows or on the desktop, and can let clicks through. Right-click the bar → *Floating clock*; everything about it is under *Settings → Floating clock*.
- **Search on the bar**, as Windows has it: a box or only an icon, which opens Start and search. Switch it on in *Customize the bar*.
- **Even space between the islands.** *Customize the bar* now has *Space between the islands*: keep the middle in the middle of the screen, balance the space on both sides of it, or have the same
  space between all of them. How far apart they are at least is up to you as well.
- **The small widget can be made larger or smaller.** Pull its left edge, its lower edge, or the corner between them. A right-click at its top brings back the original size.

### Fixed

- The Windows taskbar no longer shows below Smooth when the pointer reaches the edge of the screen between two islands, or in front of it after a remote connection or something else in full screen was closed. This could happen after an update: the old version gave the
  taskbar back when the new one had already hidden it. Smooth now also looks now and then whether the taskbar is still hidden.
- Switching on the small widget in Smooth Manager shows all of it. If it had been folded into a bubble before, only that bubble came back, which was easy to miss.

## 0.10.0

### New

- **Hold something on the bar to move it**, as with the icons on a phone. After a moment everything shakes, and what you hold hangs on the pointer: a single app, a
  pinned tray icon, or a part such as the clock. Let go where it belongs and move the next one right away, also into and out of the panel behind the three dots.
  To move the whole list of apps, take it by the four dots at its start or by its edge. A click anywhere else, <kbd>Esc</kbd> or *Done* ends it.
- **Folders on the bar.** While everything shakes, drop an app on another one. A click opens the folder, where you can name it and change the order.
- **Bar profiles**, such as one for work and one for games. Each has its own apps, parts and place on the screen. Change between them with a click, or let one come by
  itself at a time or while an app is open; afterwards the one before comes back. *Settings → Profiles and layouts*, or right-click the bar.
- **Window layouts.** Save which apps are open and where their windows are, and bring them all back with a click. What is closed is started first.
- **Copy the text in a screenshot** or any other copied picture, with the letters below it. Windows reads it on your computer, and the picture goes nowhere.
- **Join a meeting from the pill.** Ten minutes before an event of your calendar with a link of Teams, Zoom, Google Meet or Webex there is a button for it.
- **Three new islands**, which you switch on in *Customize the bar*: the graphics card, your virtual desktops, and the profile in use.
- **Search in the settings and in Smooth Manager**, above the pages. Just start to type, or press <kbd>Ctrl</kbd>+<kbd>F</kbd>. What was found can be changed right there, and the name above
  it leads to its page.

### Better

- Going back to the version before and then forward again keeps all settings, also those the older one does not know. This works from this version on.
- Icons, hidden apps and folders stay with an app when Windows gives it another name, as after an installer has made a shortcut for it.
- A part of the bar that is dragged goes to the nearest place. Before, a wide one could jump as soon as it was touched near its end, and others had to be pulled much further
  than it looked.

## 0.9.2

### Fixed

- **Notifications show in the pill at once.** They could come seconds after their sound. Smooth asked Windows for the whole list each time, and asking made
  Windows write to that list, which looked like news and made Smooth ask again. That never stopped, and also kept a service of Windows busy all the time.
- A call or a reminder is no longer missed by the pill when Windows is slow to bring it up, or when another one is waiting already.

## 0.9.1

### Better

- **Apps that found no room on the bar can be dragged onto it**, out of the panel behind the three dots. The last app on the bar makes room and goes into that
  panel. Dragging the other way and inside the panel works too. Let go anywhere else, or press <kbd>Esc</kbd>, and everything is as it was.

## 0.9.0

### New

- **Calls, alarms and reminders in the pill**, with their own buttons: answer or decline, snooze or dismiss, and for how long to snooze. They stay until you
  press one. What needs more than that, such as words to type, still comes up in the banner of Windows.
- **Drag through the bar**, as with the taskbar of Windows. Hold a file, a picture or a piece of text over an app on the bar, and its window comes forward
  to drop it in. If the app has several windows their previews appear; go on to the one you want.
- **Drag the small icons of background programs.** From quick settings onto the bar pins one, along the bar puts it somewhere else, and off the bar takes
  it down again. <kbd>Esc</kbd> while dragging leaves everything as it was.

### Better

- A notification shows once. While Smooth runs, its pill tells you, and the banner of Windows stays out of sight. When Smooth ends, the
  banners are back. *Settings → Notifications → Hide the banners of Windows* switches it off.
- The small widget has a button that opens Smooth Manager. Before, that was only a small picture in its corner.
- The icons on your desktop stay where you put them. Windows keeps another arrangement for every height of the desktop, and could switch to a messy one
  when Smooth started, ended or moved the bar. Smooth now puts every icon back that jumped.

## 0.8.0

### New

- **Arrange the bar as you like.** Right-click it and choose *Customize the bar*: as long as that panel is open, every island can be dragged, also away from
  the middle to either end. Outside of it islands stay where they are, so none is moved by accident.
- **The bar at the left or the right** of the screen, next to bottom and top. Islands stand above each other there, and panels open beside them.
- *New private window* when you right-click a browser, on the bar and in Start.
- *Smooth Manager* and *Small widget* are in the menu of the bar.
- AI limits: Claude Code inside Orca is read too.
- A guide for the first day: `docs/GUIDE.md` in the repository, linked from its first page.

### Better

- Choosing a file no longer freezes Smooth. While Windows was slow to open its window, the bar waited with it, until it was taken for dead and
  started again.
- An AI limit that has started over since it was last read no longer claims to be full. It has a `~`, and says that it is a guess.

## 0.7.0

### New

- **Smooth Manager**, a window of its own for everything about Smooth, also while it is stopped. Start, stop and restart it, change every
  setting and see the bar follow, save the settings to a file and bring them back, clear what Smooth remembers, look for updates or go back to the
  version before, and bring your taskbar back. It is in Start once Smooth is installed; otherwise run `smooth --manager`.
- A **small widget** that floats above other windows and finds any setting or action by a word. It folds into a bubble, leaves for games
  and films, and is off until you switch it on in the manager.
- The disks panel lists every partition, USB sticks and memory cards too, with what is free on each. Click *Disks* on the bar.
- Everything Smooth keeps is encrypted: settings, to-dos, events, the clipboard list with its pictures, screen time. Only your account on
  this computer can read it. What you have moves in by itself. `config.toml` is gone with it; `smooth --export` and `smooth --import`
  write and read the settings as a file.
- To-dos show their day when it is not today, and stand out when it has passed.
- All events of a day can be reached, and today begins with what is still to come.
- An event that starts within ten minutes shows in the pill also while music plays, and within five minutes also next to a timer.

### Better

- The taskbar also comes back when everything called `smooth.exe` is ended at once, or when the note about it is lost.
- Updates come from this fork.
- A file that is busy when Smooth starts no longer costs you your lists, and you are told when something cannot be saved.
- More login codes are found, and fewer other numbers are taken for one.
- "12 am", "noon", "31.12.", "the day after tomorrow" and more are understood as you write them, in all languages.
- "In 3 days", "next Friday", "tonight at 8", "quarter past 3", "from 2 to 3pm" and "on the 3rd" are understood too, and the field shows the
  day and the time before you press Enter. "At 3" next to a day is the afternoon. "5/1" follows the way your Windows writes dates.
- Calculations follow the usual order of signs and powers, and take `5 x 6`, `7 mod 3` and `1e3`.
- Restart and Clear also work when Smooth hangs, and "Cleared" is only said when it is true.
- A crash that ends Smooth without a word, as in a graphics driver, leaves a report too.
- Bringing back settings keeps what the file does not speak of, says what it could not read, and refuses other files.
- The small widget finds settings by other words, such as "dark mode", "startup" or "ram".
- A game can be added as "Cyberpunk 2077", without the ending or the exact spelling.
- Lists changed in the manager and on the bar at the same time keep both changes.
- Disks that are locked, or mounted in a folder, are in the list.
- Programs with fewer rights, such as those in a sandbox, can no longer end Smooth or clear its lists.
- Calendar links with time zones of other names, exceptions and rules without an end show the right days.
- A saved Wi-Fi network whose password has changed asks for the new one.
- A double click on a cross removes one thing, not two. The keyboard and screen readers stay with what they were on when a list changes.
- Enter in Start opens what was chosen, even if files or apps arrive at that moment. A file that is found comes before the web.
- Pictures that are too large for the memory are refused instead of ending Smooth.
- Updates are signed. Smooth offers and installs only what was signed with the key of this project.
- A running timer goes on after Smooth is closed, restarted or has crashed. If it ran out in between, you are told.
- Films count as screen time, even if you touch nothing while they play.
- Search finds Turkish and Vietnamese names typed without their marks, and the web stays in the list however many files are found.
- Something planned for midnight is shown at midnight, and announced, instead of lasting all day.
- A login code copied from the pill stays out of the clipboard history of Windows and does not go to other computers.
- Letters typed with Right Alt look for a window in Alt+Tab instead of closing it, and windows that close meanwhile leave the list.
- The network graph no longer jumps after you reconnect or change from cable to Wi-Fi.
- Pictures of windows appear again after a screen was added, removed or changed.
- `smooth --restore` also ends Smooth, which would have hidden the taskbar again. Two copies with a data folder each no longer leave it hiding itself.
- After a crash Smooth also comes back if the clock was set in the meantime.
- Volume, music and the microphone sign also work if the sound of Windows starts later than Smooth.

### Gone

- Smooth no longer runs `gh`, and starts programs of Windows only from the folder of Windows.

## 0.6.0

### New

- Smooth speaks 16 languages: English, Czech, German, Spanish, French, Italian, Hungarian, Polish, Portuguese, Vietnamese, Turkish,
  Russian, Japanese, Korean, and Chinese in both ways of writing. It follows the language of Windows, or the one you choose under
  Settings → General.
- "Dentist tomorrow 3pm" works in all of them, and so does a timer. Smooth also understands the languages of the keyboards you have
  installed.
- A button in the corner shows the desktop, and a second click brings your windows back. Turn on "Show desktop" under Settings → Bar →
  Islands. It can be dragged along the bar like the others.
- Win and Alt+Tab can open Smooth in full-screen games too. They follow what you chose under Settings → Shortcuts.
- Win+N opens the notifications, Win+Ctrl+V the volume of each app, and Ctrl+Esc opens Start.
- The clipboard list has a button that clears everything you did not keep, and buttons to copy, keep and delete on the chosen row.
- The limits of Claude can come from the Claude app, without Claude Code. Choose it under Settings → AI limits.
- A click on the cover or the title of a song opens its player.
- Alt+Tab shows a picture of minimized windows.
- Your own events count down in the pill, not only those from calendar links.
- The list of Wi-Fi networks has a button to look again.
- Every download comes with a checksum and a proof that it was built from the public code.

### Better

- The settings stay open next to other windows, so you can look something up while you change them.
- Login codes from notifications are not written to the disk, unless you keep one. Those that older versions kept there are removed.
- Notifications are read only while something shows them, and only when there are new ones.
- The bars of the player follow the music, also when it is quiet or plays on another output.
- Live wallpapers keep moving while a panel is open.
- Panels leave the disks and the power settings alone until something shows them, so they open faster.
- Search finds names with more accents without typing them, and knows more kinds of web addresses.
- Chinese, Japanese and Korean text is drawn inside the field while you compose it.
- Removing Smooth leaves nothing behind that it added elsewhere.
- The language no longer depends on your region. With Windows in English, Smooth is in English.

### Fixed

- The Start menu of Windows should no longer open together with ours. That happened with games like Counter-Strike 2, on a busy PC, and
  next to PowerToys. If it still does for you, tell us in which game.
- Start opens only when Win was pressed alone, not after a longer shortcut.
- The taskbar of Windows hides also when Smooth starts before it. A restart of Explorer is no longer held up, and icons in the background
  come back after it.
- With space reserved for the bar, windows end where it begins again.
- The bar stays while the menu of an icon in the background is open. Their menus open next to them, and a double click reaches them.
- Notifications of Windows make their sound again.
- Smooth joins WPA3 and older WPA networks, and keeps a saved network when joining fails.
- The brightness of a laptop screen is right on battery, and quick settings notice the charger and waking up.
- Previews of windows come back after the graphics driver was reset.
- A window closed in Alt+Tab no longer leaves a gap, and a last row that is not full stands in the middle.
- "Draw on it" opens the picture in newer versions of the Snipping Tool.
- Space on a button no longer types a space into the search field as well.
- Cleared notifications stay cleared.
- The pill names only programs that really use the microphone.
- The limits of Codex come from the newest session of the account you use.
- Events that repeat once a quarter, every two weeks or on extra dates show on the right days.
- Login codes that look like a year are found, and telephone numbers are not taken for one.
- The calculator reads 5,000 as five thousand, and a price is no longer taken for a time.
- A copy of more than 500 files is kept whole.
- "Run as administrator" keeps what a shortcut hands to its program.
- Steam games are in Start once, not twice.

More than fifty people made this version. For the languages, thank you @AlexBrin, @ltwpzhg3794-cmyk, @NikolaJyun, @giorno3247, @nazunamoe,
@networkchannel, @pavelsiller, @ardakrt, @aquirozdev, @DeadforKen, @miguepaintball, @VitorAf0nso, @luh3o, @recn1, @23xjzjdfqif123175,
@Carpethuret and @Taekominami! For everything else, thank you @4i8, @9050nasser, @AakashMutum, @adityasinha-4real, @akashsaladi,
@benoitzelsmann, @BlackSoul1337, @CJKaufman, @cremedebacuri, @Danielxpj, @daviddimi, @demacrook, @DizaDesire, @dxrk666, @fransobral,
@GOLDSTEALTH, @Hasher95, @Incognito391, @Istiak-ahamed, @lemon079, @lunar-me, @mirpri, @MMETehrani, @Normolo, @p4c1f1cu5, @pyrosensei,
@RevKM, @rudycelekli, @saltlake002, @ssh-gaurav, @uqruu8, @vijaydotin, @vladimirdeynichenko, @VoolFI71, @webtools-dotcom, @X1nDi, @Xiasts,
@yrCodem, @yuvrajsarvaiya505-lgtm, @damian5602, @melkor2193 and @brnmadalena, and everyone who wrote down what went wrong!

## 0.5.0

### New

- Icons of programs in the background can be pinned to the bar. Choose "Pin icons" in quick settings, or go to Settings → Bar → Tray
  icons.
- With a bar on every screen, each can show only the apps that have a window there. It is "Open apps" under Settings → Bar.
- Panels can float beside the bar, so nothing on it moves when they open. Turn on "Floating panels" under Settings → Bar.
- The preview of a player has buttons for previous, pause and next, and they reach that player and no other.
- The volume of each app is one click away: the arrow next to the volume in quick settings.
- The size of the app icons on the bar can be chosen, from 16 to 32 pixels.
- A middle click can close an app instead of opening a new window. There is a switch for it under Settings → Bar.
- The disk island can show how busy the disk is instead of the free space.
- The accent can be the one of Windows. That also follows programs with moving wallpapers when they set it.
- The brightness of a screen that shows HDR can be changed.

### Better

- Search finds files on all disks when Windows is set to index them.
- New programs show up in Start within seconds, and uninstalled ones leave it.
- A click on a notification opens what it is about when the program says where that is.
- The bar steps aside for more games, not only those from Steam.
- Another tab or another page of the settings changes only what is new, and the rest no longer blinks. Changing a colour or a size no
  longer takes you back to the top of the page.
- Icons in the notification area are sharp.
- A picture of the wallpaper stands in for the glass on Windows 10, and the icons there are no longer empty boxes. Smooth is still made
  for Windows 11.

### Fixed

- SourceTree and other programs that show their progress on the taskbar no longer crash at their start.
- Menus of icons in the background stay open, and the bar no longer covers their last entries.
- Pinned profiles of Chrome and Brave have their own icon, open, and keep their windows to themselves.
- The bar comes back over maximized windows that draw their own title bar.
- Programs that dim the screen or draw on it no longer make the bar go away.
- Alt+Tab goes to the previous window even when the pointer lies over another one.
- Turning off the bar on other screens no longer crashes Smooth when the settings are open on one of them.
- A laptop beside a bigger screen has its brightness back, and a screen that cannot be dimmed no longer dims another one.
- Events made in other time zones show at the right time. Events on weekdays stay away from the weekend, and those that give their length
  have one.
- "timer 1.5h" runs for an hour and a half, not for fifteen hours.
- A screenshot flies into the pill once, not twice.
- The preview of a colour stays in sight while you pick it.

Most of this was made by people who joined in since the last version. Thank you @yanexx01, @W4L0KI, @marotherwise, @ardakrt, @till-tus,
@AetherLapse, @usopp-sama, @VitorAf0nso, @desmonub, @juminai, @MihCWats, @samu-el, @Kukzze, @yrCodem, @uqruu8, @arex6240,
@Jnyananjan, @dlndaii, @n3vzery, @electr0x0 and everyone who wrote down what went wrong!

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
