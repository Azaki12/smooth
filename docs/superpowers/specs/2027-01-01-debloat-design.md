# Debloat page

Stage 3 of 3 to have less running in the background. Approved and built.

## What it is for

One page that switches off what Windows does for Microsoft and not for the person in front of it, says what each switch costs, and can put everything back exactly.
It changes nothing by itself: every switch starts off.

**What it saves, honestly.** Memory comes from the two Edge switches and from removing apps. The others stop advertising and sending data; they free next to nothing.
The page says so, by sorting them into *Less in the background* and *Less advertising and data*.

## The switches

On means: Smooth has changed it. Off means: it is as it was. If Windows is already set that way without Smooth, the row says *Already so* and has no switch.
All are numbers (`REG_DWORD`). *Admin* means that Windows asks for permission.

| Switch | What is written | Admin | Downside that is shown | Source |
|---|---|---|---|---|
| **Edge: no startup boost** | machine, `SOFTWARE\Policies\Microsoft\Edge`, `StartupBoostEnabled` = 0 | yes | Edge opens a little slower, and says it is managed by an organisation | Edge policies, no edition named |
| **Edge: nothing after closing** | same place, `BackgroundModeEnabled` = 0 | yes | web apps and extensions of Edge send no notifications while it is closed | Edge policies |
| **Tips and ads in Start** | user, `…\Explorer\Advanced`, `Start_IrisRecommendations` = 0 | no | no tips for new apps in the Start menu of Windows | documented as a Windows setting |
| **Tips on the lock screen** | user, `…\ContentDeliveryManager`, `RotatingLockScreenOverlayEnabled` = 0 | no | no fun facts; with *Windows spotlight* as the picture some may stay | the switch is documented, its place is not (1) |
| **Apps suggested by other companies** | user policies, `…\Windows\CloudContent`, `DisableThirdPartySuggestions` = 1 | yes | those of Microsoft stay | Policy CSP, from Pro |
| **Web results in Windows search** | user, `…\SearchSettings`, `IsWebSuggestionsEnabled` = 0 | no | the search of Windows finds only what is on this computer. The one of Smooth stays as it is | the switch is documented, its place is not (1) |
| **Advertising ID** | user, `…\AdvertisingInfo`, `Enabled` = 0 | no | ads in apps stay, but do not follow you. Put back, Windows makes a new ID | documented; Windows itself can be asked whether it is off |
| **Recall snapshots** | user policies, `…\Windows\WindowsAI`, `DisableAIDataAnalysis` = 1 | yes | **deletes the snapshots there are, and putting it back does not bring them back** | Policy CSP, from Pro, 24H2 |
| **Diagnostic data to the minimum** | machine policies, `…\Windows\DataCollection`, `AllowTelemetry` = 1; 0 on Enterprise and Education | yes | Microsoft sees fewer errors; Insider builds need more than this | Policy CSP, from Pro |

(1) Microsoft documents that switch in the Settings app, but not where it is kept. Both names were found in the parts of the current Windows that use them. It is where the Settings app keeps them,
which is not promised to stay so. If it moves, the switch does nothing, and nothing breaks.

- **Policies of the user need an administrator too.** Windows lets users only read that part of their own registry.
- **Recall asks first**, because of the snapshots. The row is always there and says that only Copilot+ PCs have it, because there is no documented way to tell.
- **Web results** need the update of August 2026 (build 26100.9278 or 26200.9278). Below that the row says that Windows is too old for it.
- **Home:** Microsoft documents three of the policies (suggested apps, Recall, diagnostic data) only from Pro upwards. There the row says so and offers the page of the Settings app instead. The Edge ones have no such limit in their documentation.

### Left out, because it no longer works or never did here

| | Why |
|---|---|
| `DisableSearchBoxSuggestions`, `BingSearchEnabled` for web results | Microsoft documents the first one for the File Explorer only. The second is undocumented. |
| `ConnectedSearchUseWeb`, `DisableWebSearch` | for Windows 8.1 by the templates of Windows, or not on Pro; today's search does not read the first |
| `DisableWindowsConsumerFeatures`, `DisableSoftLanding`, `DisableWindowsSpotlightFeatures` | only Enterprise and Education by now |
| `SilentInstalledAppsEnabled` | nothing in the parts of this Windows that were searched knows that name any more |
| `SystemPaneSuggestionsEnabled`, `SubscribedContent-…` | undocumented numbers that change; `Start_IrisRecommendations` is the documented one |
| `TurnOffWindowsCopilot` | deprecated, and not for the Copilot app there is now. Removing the app is what works |
| telemetry "off" on Home and Pro | Windows takes 0 as 1 there, so the page does not claim otherwise |

Never touched: Defender, Windows Update, memory integrity, Windows Search itself, the Store, WebView2, drivers, and the files of Edge. None of them is in the list, and the list is part of the program.

## Undo

Before the first change the old value goes to the vault: the number, or that there was none. *Was there and is no number* counts as unknown, and then nothing is changed.

- **Order:** read, write down, change, read back. If writing down fails, nothing is changed. If the value read back is another one, the row says that Windows did not take it.
- **Undo** writes exactly the old number, or removes the value if there was none. Keys that were made for it and are empty stay, as they mean nothing.
- **If somebody else has changed it since,** undo does not overwrite that. The row says so, and the switch starts afresh from what is there.
- ***Undo all*** does the same for each, asks for permission at most once, and lists what did not work.
- The saved file is not trusted: an entry has to name a switch of the built-in list, and its old value has to be one that this very switch can have. Everything else is dropped. So a forged file can at most set one of these nine to a value it may have anyway.

## The helper for what needs an administrator

Smooth never runs as administrator. For one change it starts itself a second time through the question of Windows, with one argument, and that copy ends within a second. It opens no window, reads no settings and no file, and starts nothing.

```
smooth.exe --allow edge-boost:none:0
                   which      from to
```

- **Which** is one of the five names that need it. **From** and **to** are `none` or a number this switch can have. Anything else, also one letter too many, ends it with an error before anything was opened.
  All valid changes are a finite list, and the test goes through all of them. Places in the registry are in the program only.
- It changes the value **only if it is still *from***. So nothing that happened while the question was open gets overwritten.
- *Undo all* gives several of them, separated by commas, each at most once.
- **Whose settings:** if somebody else's password is typed into the question, the helper runs as that person. So it does not use "current user", but asks Windows who is signed in to this session. No name is handed over.
- It answers with a number. Smooth reads the values itself afterwards and believes only those.
- *No* to the question is no error: the switch goes back.

**What to know:** the question of Windows will say *Unknown publisher*, because Smooth has no certificate. And as for every program in a folder of the user, something harmful that already runs there could swap the file before the question.
A helper cannot prevent that; only an installation into *Program Files* could.

## Removing apps

A list of its own below the switches, for Widgets, Copilot, Teams, Clipchamp and News. Only those that are there are shown, with the memory they use now.

- *Remove* asks first, and says what goes with it: the data of that app on this computer, for Clipchamp also projects kept there. For Teams, that it is the same app for work and private.
  For Widgets, that the board and the weather in the bar of Windows go.
- It is for the current user, without an administrator, by the function of Windows for that. The package has to be one of five built-in family names.
- It is not called undo. The row then says *Removed. To have it back, install it from the Store*, with a button that opens its page there, until Smooth starts again. An update of Windows may bring some back.

## The page

```
Debloat                                                          [ Undo all ]
  Everything is off until you switch it on, and can be put back.

  Less in the background
    Edge: no startup boost                                    [shield]  ( o)
    Edge opens a little slower
    Edge: nothing after closing                               [shield]  (o )
    …
  Less advertising and data
    Advertising ID                                            Already so
    …
  Apps you can remove
    Clipchamp    64 MB                                         [ Remove… ]
```

It is read when the page opens, when the window comes to the front and after each change, as with the startup apps. Nothing watches anything. The page tells when a change counts: at once, after Edge starts again, or after signing in.

## Uninstalling Smooth

If something is switched, the uninstaller names it and asks whether to put it back: Yes, No, or Cancel. If one cannot be put back, it names that and asks whether to go on.
Apps that were removed are named there as not coming back.

## Where it goes

- `core/debloat.rs`, with tests: the list, what is allowed, switching and undoing over a `Store`, the argument of the helper, reading the saved file, editions and builds.
- `platform/debloat.rs`: the registry, who is signed in, starting the helper, removing packages.
- `shell`: the page, `--allow` handled before everything else in `main`, the uninstaller, search words, the texts in every language.
- The saved values are a new entry of the vault, encrypted like the rest.

## Tests

- Only on a store in memory: each switch on and off, old value missing, 0, 1, of another kind, changed by somebody else, writing refused, value thrown back, vault refusing, all at once with one failing.
- Forged files: unknown names, numbers that are not allowed, doubles, nonsense.
- The argument: every valid one, and thousands of damaged ones, none of which gets through.
- With `SMOOTH_TEST` changes stay in memory, the helper is never started and no app is removed. Nothing is tried on the real settings of this computer, so the question of Windows and the helper behind it need one real try by you.

## Ways not taken

- **`reg.exe` as administrator:** would show a known publisher, but takes any path, which is what a helper must not do.
- **A service or a task with rights:** no question each time, but something that runs or waits all the time, and a door for others.
- **The helper keeping the old values itself,** where only administrators can write: a second storage for the whole computer. With a closed list of values there is nothing to gain by it.
