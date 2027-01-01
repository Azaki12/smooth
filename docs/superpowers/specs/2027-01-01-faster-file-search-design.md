# Faster file search

Stage 2 of 3 to have less running in the background. Approved and built; what was built differs from the first draft only where it says so below.

## Why

Files take a second or more to appear today. Measured on the computer this is built on, through the same interface Smooth uses, 8 files each:

| Typed | Today: the word anywhere in the name | A word of the name starts with it |
|---|---|---|
| `report` | 1113 ms | 407 ms |
| `invoice` | 935 ms | 372 ms |
| `letter` | 606 ms | 241 ms |
| `in` | 7257 ms | 463 ms |
| nothing to find | 472 ms | 123 ms |

The index of Windows is made for the second question, and has to go through all names for the first. So there are two steps:

1. **For everybody:** ask Windows the quick question first, and the slow one of today only for what is still missing.
2. **With Everything by voidtools running:** ask that instead. It knows every file name, also where Windows does not index.

**What it saves.** Processor time of the programs of Windows Search for one question, measured here: 440 to 500 ms for the quick one, 780 to 7600 ms for the slow one. **It does not
free memory:** Windows Search takes about 180 MB here before and after, and Smooth keeps nothing. Less memory is what stages 1 and 3 are for.

## What WinRust does, and what we take from it

Looked at because of its quick search (https://github.com/HuhDept/WinRust, `rust-search`, MIT or Apache 2.0). Read only, not run. No code is taken from it.

It keeps its own list of all names: read from the file table of the disk, kept up to date from the change journal of NTFS, answered through a pipe.
That is quick, and it is not for Smooth:

- Opening a disk that way needs administrator rights, so it runs one process per disk as SYSTEM from the start of the computer. Smooth never runs as admin.
- It is one more thing that always runs, and it switches Windows Search off. This stage is there to have less running, and Windows Search stays.
- The same without admin would be a list of our own of the user's folders. There are over 900,000 names in the profile here, and about 560,000 without
  `AppData`, `node_modules` and the like. Reading those took 10 to 20 seconds in a simple trial, and the list would have to be kept in memory and up to date all day.

What is good in it and fits here:

- **Order by what fits best**, not by length alone: see *What is shown*.
- **Folders full of parts** (`node_modules`, `site-packages`, `__pycache__`, `.git`) come last.
- **Leave things out in the question**, not only in the answer. Otherwise a big folder nobody wants uses up the places of the files that are wanted.

## What is seen

On the page *Search*, below *Find files* and only while that is on:

    Find files with                        ( Automatic | Windows Search only )
    In use now                                       Everything 1.4.1

*In use now* says one of: *Everything* and its version, *Windows Search*, or *Windows Search* with the reason below it: Everything is still
reading the disks, or it did not answer. Nothing is installed or started, and nothing about Windows Search is changed.
The results in Start look as before.

## Who is asked

    something is typed, 120 ms pass
      Windows Search only, or no Everything window  -> Windows Search
      Everything is there
        its list is not loaded, it refuses, 1 s is over, or the answer makes no sense  -> Windows Search
        it finds none of the user's own files                                          -> Windows Search as well
        otherwise                                                                      -> its answer

- **Windows Search** is asked in two steps. First `System.FileName:$<"word"` for every word, which is shown at once. If that is fewer than 8, then
  the question of today, `System.FileName:~="word"`, and what is new is added below. So `port` still finds `report`, a moment later. If something else was typed
  in the meantime, the second step is not asked at all. The rest of that code stays.
- "It finds none" is for disks Everything was not told to read: an empty answer does not mean that there is no file.
- After a failure the next minute goes straight to Windows Search, so nobody waits a second per letter. That is a time that is compared
  at the next search, not a timer.
- Whether Everything runs is looked up with every search (`FindWindow`), and when the page *Search* opens. There is no polling.

## How Everything is asked

From the IPC page of voidtools, and `everything_ipc.h` and `Everything.c` in the SDK that page links to. We write our own code from the
documented numbers; neither their DLL nor their source is used, and no dependency is added.

| Step | Documented as |
|---|---|
| Find it | window class `EVERYTHING_TASKBAR_NOTIFICATION` |
| Version, and is the list loaded | `WM_USER` with 0, 1, 2 and with 401 (while it loads, every search finds nothing) |
| Ask | `WM_COPYDATA` 18, `EVERYTHING_IPC_QUERY2` in Unicode: reply window, our number, flags 0, offset 0, at most 500, name and path (3), newest first (14), text |
| Answer | `WM_COPYDATA` with our number, `EVERYTHING_IPC_LIST2`, then items of flags and an offset to the texts |

- The question needs Everything 1.4.1 or newer. Older ones refuse it, which is a failure like any other.
- The alphas of 1.5 use another window name, which the documentation does not give. They are not found, and Windows Search is used. The beta that
  is offered now has dropped that name.
- All sending is `SendMessageTimeout`, on the thread of the search, with a window of its own that lives as long as the question.

**The text.** Every word goes in quotes, so that `|`, `!` and `<` mean nothing, and without the characters no file name can have (`\ / : * ? " < > |`);
so nobody gets into functions like `content:`, which would read whole disks.

    own files:   "C:\Users\me\" !"\AppData\" !"\Start Menu\" "harbour" "plan"
    elsewhere:   !"C:\Users\" !"C:\Windows\" !"\$Recycle.Bin\" !"\AppData\" !"\Start Menu\" "harbour" "plan"

## What is shown

- Of 32 found by Windows, and of up to 500 found by Everything, the best are shown. Both are asked for the newest. (First 8 and 100; more costs no time, and without it the newest parts of a program leave no room.)
- Own files first. Only if there are fewer than 8, the rest is filled from elsewhere, as today.
- **A fault of today goes with it:** files all have the same rank in the list and are then sorted by the length of their name, so a file from elsewhere with
  a short name stands above the user's own.
- Among the own files, and among the others: folders full of parts last; then the name is what was typed, starts with it, has a word that starts with it,
  has it anywhere; then the newest. What is added later goes below what is already there, so nothing jumps away under the mouse.
- The exclusions stay: `AppData` and `Start Menu`, now whatever their case.
- New, because Everything knows more than Windows Search tells: the folders of **other people on this computer** (Windows hides those, Everything does not),
  the Windows folder and the recycle bin are left out. `C:\Users\Public` is left out with them.
- Only fixed disks, as today. That also keeps a path like `\\server\share` in an answer from making Smooth connect to it just to draw an icon.

## Old and wrong answers

- Every search has a number (`QUERY`, as today). An answer is sent on only if nothing newer was typed, and dropped once more in the window if the text
  there is another one.
- An answer is data from another program and is not trusted: wrong number, sizes or offsets outside of the message, more items than asked for, text
  without an end, or flags we did not ask for make the whole answer invalid. Every path is checked again against the rules above.

## Where it lives

- `core/everything.rs`, with tests: the bytes of the question and reading the answer. `core/files.rs`, with tests: the text, which paths are shown, their order, and who is asked next.
- `platform/everything.rs`: the window, sending and waiting. `platform/files.rs`: the two steps of Windows Search.
- `core/config.rs`: `search.finder`, *Automatic* by default. Old settings keep working.
- `shell`: the thread, the two lines on the page and a sentence about what Everything is, all texts in all 17 languages.

## How it is tested

- Unit tests for everything in `core`, with damaged and cut off answers.
- A window in the test itself that plays Everything, with a class name of its own: a good answer, a slow one, none, refusal, nonsense, still loading.
- Live with `--try` on the hidden desktop against a small stand-in with the real class name, which only that desktop sees. Typing on while it is slow must
  never show an old answer. Processor time of an idle copy before and after.
- The two steps of Windows Search measured again in Smooth itself, before and after, with the same words.
- Not covered by that: the real Everything, which is not on the computer this is built on.

## Not in this stage

Searching in the content of files, search words of Everything such as `ext:`, named instances, its run counts, a button to get Everything,
a list of folders to leave out, and finding what was typed with the wrong keyboard language (both are in WinRust and could come later).
