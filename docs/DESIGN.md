# How Smooth works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible. Scrolling has springs of its own in `smooth-motion` (`Motion::scroll`), stiffer than the rest and stiffer still for the small steps of a touchpad, and a notch goes as many lines as Windows is set to.
`Strips` in `smooth-motion` says which strips are needed: those around the target and all on the way there, and what was only needed on the way goes when the page has arrived. A jump over many pages begins two views from its end, so there are never more than a few views painted and none of them is empty.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.
A program with no icon in its file is asked for the one its window shows.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

Windows opens its own Start when Win is released and no other key came in between, so a key without a meaning is slipped in. While some games
run, even minimised, Windows takes no keys from other programs. That is tried out at every press of Win. If it fails, Windows never hears
that Win is down, and what it would have done with Win+E and the like is done by the shell (`Key::Native`). In a game only Win on its own and Alt+Tab
are taken, everything else stays with Windows.

Not everything that changes the volume is a key. A gesture on the touchpad goes straight to Explorer, which shows its bubble. When that window
appears and the volume changes at the same moment, the window is hidden and the pill speaks instead (`core/bubble.rs`). One without the other is
somebody else's business: a program that sets the volume by itself, or the brightness, which has the same window.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

The text of a picture is read by Windows (`platform/ocr.rs`), which says for every word where it is, but in the picture as it has turned it to have the lines level. The places are turned back, and
`core/written.rs` knows which word is under a point and what lies between two of them. `shell/views/words.rs` shows it, `shell/reading.rs` is the hand on it.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

A snippet is a text in the list that has a name. So the search, pasting, both windows and the encryption are the same, and only *clear everything* has to leave it alone. `core/clean.rs` holds the other ways to paste a text.

The looks of a text are what the other program left as `HTML Format`. `core/markup.rs` reads that into a small tree and lets through only what is on a list, so no script, no style sheet and nothing hidden stays. `core/rich.rs` sees the tree
as a line of letters that each look like something, and changes the tree when the letters change; what the editor does not know, such as the width of a table cell, stays in the tree and is pasted again. The packed text lies in the vault
under a name made from its content, and the list only holds that name. Pictures go into it as they are. One that is a file is read only if an Office program has copied it and it lies in the temporary folder: from any other program such an address
could be a try to get at something. Nothing is ever loaded from the web. `shell/sheet.rs` draws it, on white, because that is what it was made for.

A page can be of any size and nonsense, so reading one has limits on all there is in it and on the time it takes; beyond them only the text is kept, and that is said once a day. Reading, unpacking and decoding happen on threads
(`jobs::looks`, `jobs::clips`). Until the looks are there the preview and the editor show the letters. Somebody may write on in the meantime: `Rich::catch_up` does the same to the looks when they come, and what was pasted finds its place again
(`edit::moved`). Pasting waits for its own looks without holding anything up. The same letters with other looks are a second entry only if the first is pinned or a snippet. All looks together have a limit, and the oldest go first while their text stays.

Each paragraph begins on the side it says, or its first letter does, so a text is laid out in parts that stand below each other (`painter.rs`, `Span::side`). Signs of the old picture typefaces (Symbol, Wingdings, Webdings) become the letters
Unicode has for them (`core/signs.rs`); the others keep their typeface.

## Network by program

Windows counts what each process moves since version 24H2, and tells everybody who asks (`platform/stats.rs`). Two things have to be put right. It also counts what programs on this computer tell
each other, so those with no connection to anywhere else are left out, and nobody gets more than what the adapter has moved. And processes of the system cannot be asked, so what is left over is shown as
theirs, if it is more than the envelopes around the packets.

A computer can also be the way to the internet for others. Their traffic comes in through its adapter and goes out again, and is not its own (`own`). Two signs give it away: the part of what arrives that Windows reports as not
addressed to it or as passed on (`foreign`), and what comes in and goes out just the same while no program here has moved it (`without_passing`). The second one needs the numbers of each process, so before 24H2 only the first one helps.

Windows tells nobody without administrator rights what a single service has moved. So the rest is named after a service that has a connection to somewhere else, and among several after the one that has worked most in between (`platform/services.rs`). That is a good guess, not a measurement.

## Taskbar

1. `hide` writes the current state of the taskbar down in the vault, then sets it to hide itself and hides its windows. While the note
   exists there is something to put back. If it cannot be read, the taskbar comes back as Windows sets it up. The state is also put
   on the window of the taskbar, for another copy with a data folder of its own: it would find a taskbar that hides itself and take that for your wish.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it. It runs from `smooth.guard.exe`, a second name (a hard link) for the same file, so that ending
   everything called `smooth.exe` does not reach it either. The intermediate process leaves the number of the guard, and the main one
   starts another guard if that one ends.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start, also with `--try`, finds the note. `smooth --restore` ends Smooth and brings a hidden taskbar back even without one.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again.
5. Anything else may bring it back while the bar runs, such as the guard of a copy that has just been replaced. So `keep` looks now and then whether it is still hidden, and hides it
   again if not. The guard looks once more whether a bar runs before it gives the taskbar back.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

`bar.stacks` says which islands share a place, from the edge of the screen on. Where the room is shared, such a place is one thing, as wide as its widest island (`shell/layout.rs`). By hand every row is laid out by itself instead: for each
island above the first row `Aloft` keeps the row, and how far its middle is from that of the nearest one in the first row, so it goes along to a screen of another size. `fall` in `core/layout.rs` brings down who stands on nobody.
While an island is held the strip below stays as it is: windows make room once, when it is let go.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
Explorer has an arrangement of the desktop icons for every number of rows that fit, and changes to it when the free space does. So the places of the
icons are read before Smooth changes the space, and two seconds later each one that jumped is put back (`platform/icons.rs`).
When our tray host forwards an app bar message to Explorer, it re-allocates the shared `APPBARDATA` block for Explorer's process and
copies Explorer's updated rectangle back, so in-process, elevated, and third-party app bars work without spawning helper processes.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The islands are a row in the middle of the edge, and up to two more at its ends (`spread` in `core/layout.rs`).
- As soon as one is dragged, the bar is laid out *by hand* (`rest`): the islands form groups that stand beside each other, and each group has a place from 0 to 1, where 0.5 has its middle in the middle. So a place is good on any screen, and a group that gets wider stays on
  the bar. How long everybody was then is kept too (`Seen`), so each of them has a place of its own (`Bar::slots`). When an app is opened, only who is in its way steps aside, away from the middle (`hold`), and is back when it closes. On a full bar
  those that were not seen then stay away, so moving one never makes another go. While one is dragged, everything is counted from how it was before (`dropped` in `shell/layout.rs`), not from the last step, so whoever has been passed goes back to its place. A length somebody has pulled an island to is only a wish: `fit` in `views/bar.rs` leaves out
  more and more until it fits, and where the bar is full, who is longer than need be gives that up before anybody has to go.
- Holding an island (`Hold` in `shell/input.rs`) and *Customize the bar* lead to the same state, `arranging`: every island turns to and fro
  (`Glass::loosen`), and a press takes one at once. Who pulls before the time is up has taken it as well when it is, unless the pointer left the bar.
- A single app or tray icon can be held too (`LooseApp`, `loosen`). The list then shows every app without the one on the pointer, and `aim` in `core/layout.rs` says from the
  middles of the others whether it goes between two of them or onto one. Folders are entries in the same order of apps, under a key of their own (`Folder::key`); an app is
  in one at most, and a folder with one app left dissolves.
- A profile is a second `bar` section. The one in use is the live `bar`, and is written back when another takes over, so nothing else has to know about profiles.
  `core/profiles.rs` decides: an open app counts more than the time, of several times the shortest, something happens only when what is wanted changes or its time comes on another day, and the way back is remembered until the user chooses.
- Before somebody goes back to an older version, `kept::keep_ahead` puts a sealed copy of the settings aside. `Config::regain` takes from it what the older one did not write down.
- Virtual desktops are read where Explorer writes them down and switched with its own shortcuts, since the interfaces for it are secret and change with every version of Windows.
- At the left and the right the same functions lay out a column, and `views/side.rs` draws it. Only what the pill says in passing lies across. Panels never grow
  out of the column: they are taller than what they would push away.
- A pill that comes out alone does so at its place in the row, so what it says is always read where the user has put it, and nothing moves
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Smooth listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The small pictures of the screen beside the card (`core/snap.rs`, `views/snap.rs`) are parts of the space for windows. A pair is a folder with exactly two apps and a mark; opening it is a saved layout of two halves.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

Saved layouts (`core/layouts.rs`, `shell/spaces.rs`) keep places as parts of the space for windows, so they fit another screen. Bringing one back gives every place an open
window of its app, one that is there already first, starts what is missing and looks again until all have come. Each window is put in its place for two and a half seconds,
since some programs move theirs once more after they have started.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Smooth has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Smooth ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

An icon names a window, a message and a number, and with a click that window gets just that, from Smooth. So a program in a sandbox could make Smooth send itself the request to end or to forget everything. An icon or a balloon for a window of Smooth is refused
(`tray::of_smooth`: the same program file, or one of its window classes), the window is looked at again with every click, and nothing below `WM_USER` is ever sent. Apart from that `Call::meant` does not end or delete anything when the second value is one a click can have. Smooth shows no icon of its own there.

## Languages from right to left

No view knows about them. `views::turned` says which ones are the other way round, and for those the painter flips every place it is given, but not letters and pictures, while `ui.rs` flips the places that can be clicked. So what is seen and what
is hit cannot differ. `Ui::fixed` keeps a part as it is, such as the buttons of a player. A text runs the way its first letter with a direction does (`painter::backwards`), and carets and marks are asked from DirectWrite.
The files of the languages share their English keys: `core/build.rs` puts those into the program only once.

## Limits and faces

Plan limits are read, never asked for. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, the history the Claude app keeps of its percentages (without when they start over; that is taken from another reading if one knows), and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Notifications are read from the list Windows keeps of them, `wpndatabase.db`. It is opened read-only, with the SQLite that comes with Windows, and only after
something was written: that shows in the size and the time of the file and its write-ahead log, which are looked at five times a second (`core/looks.rs`). First only
the numbers are read, and the rest when they are others than before. Windows itself is not asked for the list as long as that works. It took four to eight seconds for 28
notifications, and writes to the same file while it answers, so whoever asks after every change never stops asking. It would also leave out the pictures. Windows is
still asked whether reading them is allowed.

Windows shows each notification in a banner of its own, which would say the same as the pill (`platform/banners.rs`). That is one window of
`ShellExperienceHost`, always there and cloaked until it is needed. It is made transparent and lets clicks through, as long as the pill does its work: not in a
game, not without access to the notifications. The settings of Windows stay as they are: without banners there, or with *do not disturb*, notifications would lose their
sound too. The window has no name but its title, so that is read from the file Windows takes it from. Smooth takes the veil off when it ends, else the guard does.

A notification with the scenario of a call, an alarm or a reminder stays until one of its buttons is pressed, and Windows lets no other program do that. So
`platform/calls.rs` reads the hidden banner through UI Automation, as a screen reader does, and presses the button there. No key and no click is made up, and the
keyboard stays where it is. The banner can come up seconds after the notification is in the list, so it is waited for. A button is pressed a second after that at the
earliest, because Windows ignores what comes sooner, and a time to snooze is checked before the button is pressed: rather nothing happens than the wrong thing. If the banner cannot be read, has a field to write in or more than three buttons, or if a button did
nothing, the banner is let through and the pill keeps quiet (`core/banner.rs`).

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

## The manager, the widget, the clock, the clipboard and the notes

They are the same program with another role (`--manager`, `--widget`, `--clock`, `--clipboard`, `--notes`), each in a process of its own, so the first two are there while the shell is stopped and can start it.
`shell/desk.rs` holds what only they do, `deeds.rs` what can be done to Smooth from outside, `views/manager.rs` and `views/gadget.rs` what is seen.
They paint with the same loop and the same rows of settings as the shell, but take no keys, hide nothing and watch nothing.

Every role has a hidden window with a class of its own. By that they find each other, and there is one of each at most: a second one brings the first to the
front. When one writes the settings, it tells the others to read them again, and each change is made to what is in the file at that moment, so two changes
at once both stay. Whether the shell runs is looked at once a second, so a crash shows as well, and so do lists that were written in the
meantime. The copies talk with one registered message. Windows keeps it from programs with fewer rights; those have a second one, which can only
show something. Whoever asks for a list to be cleared sends a number along and waits until the window of the bar carries it. After ten seconds
the bar counts as hanging: it is ended, the list is cleared from outside, and it starts again.

The manager is an ordinary window. The widget lies in an overlay like the one of the bar, on the screen its corner is on. It takes the keyboard only when its search
is clicked, and hides while something is full screen there. Its search goes through the rows of all pages and leaves out what does not
have the words, so a new setting is found without being listed anywhere. The
search in the manager and in the settings is the same one (`settings::found`), with the name of the page above what was found on it.

The widget and the clock hang from their upper right corner, which stays where it is when they are pulled at the left or the lower edge. The size is a factor on the scale of
their pair of windows, so everything in them is painted sharp at any size. The clock takes it into its own measures instead, because the settings show it as well.

The clock has a switch in the settings, and the shell starts it when that is on. It ends when the switch goes off, or a while after the shell did, so an update does not take it away.
It wakes up once a second if the seconds can be seen, and once a minute otherwise. Its width is measured with the widest figures, so it does not twitch as time goes on.
On the desktop, its windows are put right above the one with the desktop icons, and that is checked a few times a second: “show desktop” raises that window above all others.

The floating battery (`views/charge.rs`) is one more of these. It is started only while Windows reports a battery, ends ten seconds after there is none, and the bar starts it again when there is one.

The floating clipboard comes and goes the same way. It shows the list of the bar (`views/clips.rs` paints the rows of both), but only reads it: the bar owns the list, writes it down soon after each change
and says so, and the floating one reads it again. What is pinned, deleted or used there is sent to the bar as the number of the item. The bar also reads the words in a picture for it, and answers with how that went. So there is never a second writer, and nothing that was copied travels in a message.
A click pastes into the window in front, as the floating clipboard does not take the keyboard unless somebody searches in it or opens a menu; then it goes to the window that had it before.

The sticky notes have many who write them: their window, a process for each note with a window of its own (`--note <number>`), and the bar, which rings, because it is there while the notes are hidden and because the pill can ask.
Each remembers what it last knew to be on the disk. To save, it locks the entry, reads it again, and puts what it has changed since then on top, field by field (`Stickies::merge`); then it tells the others, who do the same (`App::sync_notes` in `shell/notes.rs`).
So nobody has to be there for somebody else to write, and a text is never replaced by an older one. Whether a note has rung is not written anywhere: one that is open, and whose time is over, rings until somebody answers.
Without a bar the window rings itself, once. How a note looks is in `core/stickies.rs` as names, not as typefaces, so a missing one falls back to the usual.

Checkboxes, tags and links are plain text on the note (`core/jotted.rs`), so they can be copied, searched and edited like the rest; the view draws what can be clicked over the letters. Pictures are entries of their own, and the note has their names.

A locked note is held back by the view, not by another key: its text gets no field, no label and no way into the search, the summary or the exported file until `platform/hello.rs` says who is there, and then for five minutes in that process.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Smooth does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## What starts with Windows

`platform/startup.rs` reads the `Run` keys of the user and of the computer, the one for 32-bit programs, and both Startup folders. An entry is never touched. Whether it
starts is a value of the same name below `Explorer\StartupApproved`: 12 bytes, which Microsoft does not document. The first is even for on and odd for off, the last eight
are the time of switching off, and no value means on. Anything else is shown as it is and cannot be switched. Smooth itself can write only the two keys of the user. The three for everybody are written by [programs of Windows](#what-needs-an-administrator).

`core/startup.rs` decides, over a `Store` of `get`, `set` and `remove`, which is a list in memory in the tests. What an entry was goes to the vault before it is changed for
the first time, and is read back after. To undo means to put exactly that there again, or nothing if there was nothing, and only if the value is still the one
that was written here. What comes out of the vault is believed no more than a stranger would be: only entries that are there count, and only 12 bytes or none.

The list is read on a thread when its page opens, when its window comes to the front again, after every change, and with *Refresh*. Nothing watches it, and it is forgotten with the page.
Several programs are asked for their names at once, because a virus scanner may read each of them whole the first time. Paths on other computers are not asked for anything.
With `SMOOTH_TEST` the changes stay in memory.

A record goes as soon as the page is read and the switch is what it was before, and one that somebody else has overtaken never counts again: Task Manager writes the same bytes, so a value alone does not say who wrote it.
Only while it is open what comes of a question of Windows (at most ten minutes) it stays as it is, because the other copy of Smooth may be reading the page.

What an entry takes is that of the processes of its file, with the slashes, short names and junctions on the way resolved, and App Paths for a bare name. `Update.exe --processStart X` stands for every `X` below its folder.
Where the line does not say where the path ends, or many things run in the program, nothing is said. Several entries of one file say *together*.

**For everybody on this computer** a program of Windows writes the switch. It gets one of the three keys, the real name of the entry, and 12 bytes or the order to take the value out; on and off is all that is ever asked for.
What is wanted is written down first, then Windows asks once for all of it while nobody has to wait for the vault, and then it is looked what has become of it.

## What needs an administrator

Smooth never runs as administrator, and never starts itself as one: it lies in a folder its user can write to, so a program there could replace it just before the question. Programs of Windows do it instead. The question then names Microsoft, and its details show what is changed.

- **One change** is `reg.exe add` or `delete` (`core/orders.rs` puts the line together, `platform/helper.rs` starts it). **Several** are one line for `cmd.exe /d /v:off /e:on /c`, with one question for all of them. Both with their full path, and with System32 as their folder.
- **Names.** Keys come from lists in the program. The name of an entry could be anything: if it means something to `cmd.exe` (`%`, `"`, `^`, `!`, or a `-` or `/` at the front), it gets `reg.exe` and a question for itself. `reg.exe` drops spaces at the ends of a name and would switch another entry, so such a name,
  one with control characters and a very long one are refused, and the page points to the Task Manager. Tests take every line apart again by the rules of Windows.
- **Before each question** it is looked whether the values still are what they were when this was planned. `reg.exe` cannot look itself, so a change somebody else makes while the question is open is overwritten. But Smooth looks at the values until the answer is there, and what the other one has written is what *Undo* puts back. If it was the same change, it is theirs and there is nothing to undo.
- **Afterwards** only what is in the registry counts. How a program ended is only for the words. If it takes longer than half a minute, what it was before stays written down, as it may still be done.

## Debloat

`core/debloat.rs` has the nine switches as an enum: the value of each, what may be in it, the editions and builds it works in. Everything is decided there over a `Store`, which is a list in memory in the tests.
`platform/debloat.rs` is the registry. Which of them Microsoft documents, and which were left out, is in [the design](superpowers/specs/2027-01-01-debloat-design.md).

- **Written down first.** What a value was, or that there was none, goes to the vault before it is changed, and if that fails nothing is changed. Then it is read back, and only that counts. To undo writes exactly the old one, and only
  if the value is still the one that was written here. As with the startup apps, a record goes once the value is what it was, and is not trusted again once somebody else has changed it.
- **The key goes too** if it was made for the value, which is in the record, and nothing else is in it by then. Records of older versions do not say that, so there it stays.
- **If the record cannot be read** or was damaged, a switch that is set does not say *Already so*, the page says what is missing, and the uninstaller asks whether to go on.
- **Whose settings.** With the password of somebody else, the program of Windows runs as that person. So the policies of a user are written below `HKEY_USERS` with the SID Smooth itself runs with. They need an administrator as well: Windows lets people only read those.
- **The saved file is not trusted.** It can name only these switches, and only values that the switch can have. A forged one can at most set one of the nine to something it may have anyway.
- **Apps** are five family names in the program, removed for the user by `PackageManager`. There is no way back but the Store, so the page does not call it undo, and asks.

It is read like the page for what starts with Windows: when it opens, when its window comes to the front, after a change. With `SMOOTH_TEST` changes stay in memory, nothing is started, and no app is removed.

## Finding files

`core/files.rs` decides who is asked and what of it is shown, over an `Ask` that is played in the tests. `platform/files.rs` asks Windows, `platform/everything.rs` Everything.

- **Windows in steps.** Its index is made for words that *start* with what was typed (`$<`), and that also finds what follows a sign, as in `IMG_2027`, though not always after a hyphen. A part in the middle (`~=`) makes it go through all names: half a second to 15 seconds, and as much processor time.
  So that is asked only while there are fewer than eight, and never about a word with a digit: for those it takes half a minute, and nobody on the computer gets an answer from the index meanwhile. The same goes for the beginning (`~<`) and the whole (`=`) of a name.
- **The folders themselves** (`walk` in `platform/files.rs`) are gone through for such a word, if there are fewer than eight files and Everything has not answered: first those of the user, then the other disks, without folders of programs, parts, caches (`CACHEDIR.TAG`), hidden ones and links.
  The upper folders come first, six threads share the work, and it ends after six seconds, after one if there is enough, or when something else is typed. Nothing is kept of it, and nothing runs when nobody searches.
- **One question at a time.** One thread asks (`Latest` in `shell/jobs.rs`). When somebody types on, the question that is running is cancelled, and the next one waits until it has ended.
- **The very name first.** Both are asked for the newest, so where there are very many the right one may be missing. Everything is first asked for what is called just that, with any ending; Windows when it had more to tell than it was asked for. Folders full of parts, such as `node_modules`, are left out of the question to Everything, and Windows is asked for more where they took all the places.
- **The user's own** are their folder and the known folders of Windows, wherever those are. Only good names (the name itself, its beginning, the beginning of a word) fill the places at once; weaker ones wait until the other disks were asked as well.
- **A whole path** that is on a built-in disk is all there is to say. Links on the way are read and not followed, so no other computer is asked. That is also how the same file found in two ways is shown once.
- **Everything** is asked through its documented IPC: a question as `WM_COPYDATA` to its window, the answer the same way to a window that lives as long as the question. Whether it runs is `FindWindow` at each search; nothing
  waits for it or looks for it in between. It gets a second. After a failure the next minute belongs to Windows, which is a time compared at the next search and no timer. No files of the user may also mean that it does not read that disk, so then Windows is asked too.
- **It is told nothing before Windows vouches for it.** Any program can open a window of that name, also a page in a browser that was broken out of. So the process has to have at least the ordinary integrity level and must not be in an app container. Of one that runs as administrator Windows
  does not tell that, but it keeps a message away from it. This is no help against a program that runs with the rights of the user: that one could write down the keys as well.
- **Its answer is not trusted.** One wrong length or offset in `core/everything.rs` makes all of the answer worthless, and a path has to be on a built-in disk and outside of
  what belongs to others: it knows more than Windows lets people see, and a path to another computer would be visited for its icon.
- **A name can lie.** Marks that turn the direction of writing around are left out of what is shown, a long gap becomes an ellipsis, a name that is too long loses its middle and not its ending, and programs, scripts and shortcuts are called that. What is a folder is asked from the disk again when it is opened.
- **The order is made once**, when files are found, and `search::file_hit` keeps it. Later ones go below, so that nothing moves under the pointer.

There is no index of our own. Reading the names straight from the disk needs an administrator, and a list made by walking through the folders would have to be kept in memory and up to date all day.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Smooth looks for a new version 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `smooth.exe` in this repository with a
SHA-256 sum, and a signature. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. The signature
(ECDSA with P-256, `platform/sign.rs`) covers the version and the sum, and is in the notes of the release as a comment that GitHub does not show.
Its public key is `KEY` in `core/release.rs`. The private one is on the computer releases are made on, encrypted, and never on GitHub, so somebody who
gets into the account there cannot send anybody a program, nor offer an old version as a new one.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `smooth.new.exe`, and has to answer `--version` with `Smooth x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `smooth.old.exe`, the new one to `smooth.exe`.
3. `smooth.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy renames `smooth.old.exe` to `smooth.before.exe` once that is over, for those who want to go back. Its SHA-256 sum was taken down
   before the update; a file of that name with another sum is neither offered nor started.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

Smooth starts programs of Windows by their full address and takes the libraries of Windows from the folder of Windows only. Otherwise
anything called `cmd.exe` or `version.dll` in the folder it was downloaded to would run with it. At its start it also leaves the folder it was started in for the one of Windows, and so does the copy the installer starts.

The C runtime is linked into the program (`.cargo/config.toml`, and once more in `tools/release.ps1`, whose flags take the place of those), because a new Windows does not have it.

## Files

`platform/vault.rs` is the only place that writes what Smooth keeps. Each entry has a label in the program and is one file: a random nonce,
the content under AES-256-GCM (Windows does the work, through CNG), and the tag. The label is part of what the tag covers, so one file cannot
stand in for another. The key is random and sealed by DPAPI for the user. Folder and file names are worked out from the computer, the user
and the label, and look like any other GUID; there is no header, and nothing prints the address. The entries:

| | |
|---|---|
| settings | a wrong value falls back alone, an unreadable text is set aside |
| the settings once more | written just before them. If they are damaged, or gone without having been cleared, this one takes their place, and Smooth says so once. If it is damaged as well, or older than they were, the clipboard history and the look for new versions are off until they are switched on again |
| to-dos, events, sticky notes, the clipboard list, screen time | your data |
| pictures | one entry for each picture that was copied, or is on a sticky note |
| calendars | the last copy of each calendar link |
| the taskbar | there only while it is hidden |
| the timer | there only while one is running, so that it goes on after a restart or a crash |
| startup apps | how the switches were before they were changed here. It stays when Smooth is removed and the data is kept |
| debloat | how the settings of Windows were before they were changed here. *Clear* leaves it alone, as there would be no way back |
| updates | which version ran last, and which one you have been told about |
| Claude | the last plan limits Claude Code reported |
| the manager, the widget, the clock, the floating clipboard, the battery, the windows of the notes | where they were, how large, and whether they were folded |
| the last crash | if there was one. A panic writes it down itself; for anything harder the guard notes the exit code. `smooth --crash` prints it, and it is not sent anywhere |

Every file is written next to the old one, encrypted as well, and then swapped in, so a power cut leaves either the old or the new version.
An entry that exists but cannot be read, because another program holds the file for a moment, is not written either until it has been
read: an empty list must never replace a full one. Smooth tries again, and says so.

Files of versions before 0.7 are taken in at the first start and then removed. Other programs cannot read the vault, so a picture that
is dragged, opened or drawn on is lent as an ordinary file with a neutral name in the folder for temporary files; what was drawn is
taken back, and the file goes after an hour or when Smooth ends.

## Trying things

- `smooth --try` starts beside the taskbar and takes no keys.
- `smooth --render <view> out.png [light] [pl|ru] [scale=1.5] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `pill-call`, `pill-alarm`, `update`, `updating`, `manager-backup`, `gadget`, `gadget-icon`, `board`, `board-pictures`…
- `smooth --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `python tools/pictures.py [name…]` makes the pictures of the README and the guide from those views. Nothing of the computer it runs on is in them.
- `SMOOTH_HOME` is a folder to keep everything in instead, encrypted all the same. Two copies with different folders can run at once.
- `SMOOTH_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SMOOTH_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard, leaves the taskbar alone as with `--try`, and does not change what starts with Windows.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs keys, a renderer for answers, and a good reason to be in a shell.
- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
