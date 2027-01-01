# Startup apps

Stage 1 of 3 to have less running in the background. Approved and built.

**Changed since:** the entries for everybody can be switched too, as asked for after the real try of stage 3. See [below](#for-everybody). Where this document says *read only* about them, that is how it was first.

## Why

Every program that starts at sign-in takes memory and time for the whole day. Task Manager can switch them off, but it is out of the way
and does not say what each of them costs right now. Smooth shows both in one place.

## What is seen

A page *Startup apps* in the settings of Smooth and in the manager, between *Apps* and *Profiles and layouts*.

    Startup apps                                          [Undo all]  [Refresh]
    Yours
      [icon] Harbour Mail                  not running            ( off )
             C:\Program Files\Harbour Mail\mail.exe
      [icon] Tide Table                    84 MB now     [Undo]   (  on )
             C:\Program Files\Tide Table\tides.exe
    For everybody on this computer                       [Open Task Manager]
      [icon] Sound Driver                  61 MB now                 on
             C:\Program Files\Sound Driver\tray.exe
    Apps from the Store are in the settings of Windows.       [Open settings]

- The name is the one the program gives itself (its file description), else that of the entry. Two entries of one file get the name of the entry as well.
- *Undo* appears only at what was switched here, *Undo all* only if there is any.
- An entry whose file is gone says so and can still be switched off.
- Nothing is deleted, and there is no button that could.

## Where entries come from

| Entries | Switch is kept in | Here |
|---|---|---|
| `HKCU\...\CurrentVersion\Run` | `HKCU\...\Explorer\StartupApproved\Run` | switch |
| Startup folder of the user | `HKCU\...\StartupApproved\StartupFolder` | switch |
| `HKLM\...\CurrentVersion\Run` | `HKLM\...\StartupApproved\Run` | read only |
| `HKLM\SOFTWARE\WOW6432Node\...\Run` | `HKLM\...\StartupApproved\Run32` | read only |
| Startup folder of everybody | `HKLM\...\StartupApproved\StartupFolder` | read only |

There is no WOW6432Node list for the user: Microsoft documents `HKCU\Software` as shared between 32 and 64 bit.

**The format.** Microsoft does not document `StartupApproved`. What follows was read on Windows 11 25H2 and agrees with what others describe:
12 bytes, binary. The first byte is even for on (`02`, `06`) and odd for off (`03`, `07`), bytes 4 to 11 are the time it was switched off or
zero. No value means on. The name of the value is that of the entry, or of the file in the Startup folder. Task Manager names the same keys in its own
file. `install.rs` already reads the switch of Smooth itself this way. We write `02` and zeros, or `03` and the time.
A value that is not binary or not 12 bytes long is one nobody can make sense of: shown as it is, and read only.

## How it works

- `core/startup.rs`, with tests: reading and writing the 12 bytes, program and arguments from a command line (`removal::split`), names, order, which running
  processes belong to an entry, and undo. It talks to a small trait (`get`, `set`, `remove` of one value), which is a list in memory in the tests.
- `platform/startup.rs`: the two registry roots, both folders, shortcuts, file descriptions, memory. It can only write below the two `HKCU` keys above, and
  only for an entry that is in the list at that moment.
- `shell`: the page, and a thread that reads and answers with a message, so a slow disk holds nothing up.

**When it is read.** When the page opens, after a switch, with *Refresh*, and when the window comes to the front again, such as after Task Manager. There is no
timer. The list is forgotten when the page closes. The search of the settings finds the page by its name, and does not read the list for that.

**Memory** is that of all running processes of the same file, counted as in Smooth's list of the hungriest programs. Helpers in files of their own are
not in it. Nothing is said instead of a wrong number: for programs many things run in (`rundll32`, `cmd`, `powershell`…), and where Windows gives no answer.
The link of a Store app (`...\WindowsApps\MSTeams_…\ms-teams.exe`) is matched with its package, because the process runs from another folder.

**Paths** on other computers (`\\server\…`) are shown but never touched, since asking there would sign in.

## Undo

Before the first change to an entry, its value is written to the vault: the bytes, or that there was none. Only then is it changed, and read back.
If either fails, the page says so and shows what is really there.

*Undo* puts exactly that back, and *Undo all* does it for every entry. If somebody else has changed the switch since, for example Task Manager,
it is left alone and the page says that.

What is read from the vault is checked like a stranger's: only the two `HKCU` keys, only entries that are in the list, only 12 bytes or none. So a forged
one could at most switch an entry the user can switch anyway. *Clear everything* forgets it. Removing Smooth names what was switched off here and offers to switch it on again; what is left stays written down if the data is kept.

## For everybody

The same switch and *Undo* as for the user's own, with a shield, and *Open Task Manager* stays. Nothing is deleted.

**Changed on 1 January 2027.** The first design let a raised copy of Smooth do it, which heard only the SHA-256 sum of a name. That kept the order harmless, but nobody could see in the question which entry was meant, and the file of Smooth could be replaced. Now
[programs of Windows](2027-01-01-debloat-design.md#what-needs-an-administrator) write the switch, and the question shows the key, the name of the entry and the 12 bytes.

- **What they get.** One of the three keys, the real name, and 12 bytes or the order to take the value out. Only if the switch is what it was, looked up just before the question.
- **Strange names.** One that means something to `cmd.exe` gets a question for itself, and one that `reg.exe` could misread is refused.
- **One question.** *Undo all* puts back the user's own first, then asks once for all the others. *No* is no error.
- **The saved file** may name such entries now. A forged one can at most make *Undo all* switch an entry that is there, after the question of Windows.

## Must not

- Delete or change an entry, a shortcut or a file. No administrator rights for Smooth itself, no polling.
- Hide that something is missing: Store apps, services, scheduled tasks, `RunOnce` and entries set by a policy are not listed, and the page says where to look.

## Approaches

1. **The switch of Task Manager (chosen).** Both always show the same, and nothing is lost.
2. Taking the entry out and keeping it ourselves. Needs no undocumented format, but whoever removes Smooth would lose the entry. Ruled out by the task.
3. The documented `StartupTask` interface. Only works for an app's own entry.

## Tests

- `core`: all values above and damaged ones; on, off and back to exactly the same bytes, and to none; changed by somebody else in between; forged undo; command lines with
  and without quotes, with variables and short names; same file twice; Store links; names from right to left.
- `platform`: writes only to a key of its own made for the test. The user's real entries are only read.
- With `--try` on a desktop that is not shown: with `SMOOTH_TEST` the page reads the real entries, but its changes stay in memory.
- Pictures dark and light, German, Russian and Arabic, and a narrow window. Processor time of an idle copy before and after.
- `Taskmgr.exe /7 /Startup` is how the system configuration of Windows (`msconfig.exe`) opens that page. It is not documented; should it change, Task Manager opens where it was last.

## Left to the builder

Wording, icons and spacing; whether the time *Undo* goes back to is shown.
