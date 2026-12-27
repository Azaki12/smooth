# Smooth Manager Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a manager window and a small floating widget for Smooth, and a disk panel with all partitions.

**Architecture:** `smooth --manager` and `smooth --widget` run the existing `App` in another role: same views, input and accessibility, one
window instead of overlays, no taskbar, keys, tray or lists. Settings travel through the vault: whoever saves merges into what is on disk
and tells the others to read again.

**Tech Stack:** Rust 2021, `windows` 0.62.2, Windows.UI.Composition, Direct2D; no new dependency.

**Spec:** docs/superpowers/specs/2026-12-27-smooth-manager-design.md

## Global Constraints

- Logic in `core` with a test; no Windows code there. Texts through `tr("…")` with a line in all 15 language files.
- All storage through `platform::vault`; no path or label in messages or docs.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` stay clean.
- Release file name `smooth.exe` and the answer `Smooth x.y.z` to `--version` stay.
- A role other than the shell never hides, restores or covers the taskbar by itself, takes no keys, and saves nothing but the settings.
- Local commits only. No release build, no version number.

## Review Focus

1. Settings changed in the bar and in the manager within the same second: both changes survive.
2. Smooth ends while the manager is open (crash, Quit): the manager says "stopped" by itself and Start works.
3. The widget's screen is unplugged: it comes back where it can be reached.
4. A backup that is not a settings file: refused, nothing changes.
5. "Clear everything" while Smooth runs: the running copy does not write its lists back.

## Tasks

### Task 1: All partitions in the disk panel
**Files:** `platform/src/stats.rs`, `shell/src/views/widgets.rs`, `shell/src/render.rs`
**Produces:** `stats::shown(kind: u32) -> bool` (2 removable, 3 fixed), `widgets` disk list as a scrolled `body`.
- [ ] Tests: `shown(3) && shown(2)`, not 4 (network), 5 (CD), 1, 0; with 20 disks the panel is not higher than `ctx.h - 90` and its body is
  `20 * 72` high; with 2 disks nothing scrolls.
- [ ] Implement; free and total space in one line; `files.rs` keeps `fixed()`. Render `widget-disk` with 2 and 9 drives. Commit.

### Task 2: Merging settings
**Files:** `core/src/config.rs`, `shell/src/kept.rs`
**Produces:** `Config::merge(base: &Config, mine: &Config, theirs: &Config) -> Config`; `kept::Ledger { base }` with
`new(Config)`, `push(&mut self, v: &Vault, mine: &Config) -> io::Result<(Config, bool)>` (merged, written) and
`pull(&mut self, v: &Vault, mine: &Config) -> io::Result<Config>`.
- [ ] Tests: different keys both survive; same key: mine wins; a key removed from a map stays removed; `None` against `Some`; lists are one
  value; two ledgers on one vault in turn lose nothing; an unreadable vault gives an error and writes nothing.
- [ ] Implement on `toml::Table`, with a named mutex around read-merge-write. Commit.

### Task 3: Roles and calls
**Files:** `shell/src/{win,guard,main,app,kept}.rs`
**Produces:** `win::Role { Shell, Manager, Widget }`; `win::Call { Show=1, Quit=2, Reload=3, Restart=4, Tray=5, ClearClips=6, ClearLists=7,
ClearScreen=8, ClearAll=9, Renew=10 }` with `Call::of(usize) -> Call`; `win::call(Role, Call) -> Option<u32>`, `win::there(Role) -> bool`,
`guard::alone(Role)`, `guard::running()` (shell). Every save of settings calls `Reload` on the other roles.
- [ ] Tests: `Call::of` round trip and unknown numbers → `Show`; names of the roles differ and the shell keeps its old ones.
- [ ] Implement, including clearing in the running shell. Commit.

### Task 4: Deeds without a window
**Files:** create `shell/src/deeds.rs`; `shell/src/update.rs`, `shell/src/install.rs`
**Produces:** `Deed` (see state), `deeds::{start, stop, restart, taskbar_back, backup(path), restore(path) -> Result<Config,String>, clear(Kind),
kept_things() -> Things}`; `update::{before() -> Option<Version>, go_back()}`; shortcuts and sign-in entry for the widget.
- [ ] Tests on a vault in a temp folder: clear removes exactly its labels; restore refuses text that is not settings; backup and restore give
  the same settings; after an update the old file is kept as the one before; going back swaps the two; a version ≤ 0.6.0 is not offered.
- [ ] Implement. Commit.

### Task 5: The manager window
**Files:** `shell/src/{win,overlay,app,input,acts,state,layout}.rs`, create `shell/src/views/manager.rs`, `views/settings.rs`, `compose/src/painter.rs`
**Produces:** `What::Manager(Pane)`, `Pane { Overview, Backup, Updates, Fix, Set(Page) }`, `Page::Apps`, `Menu::Sure(Deed)`, `Act::Deed(Deed)`,
`Field::Game`, `Painter::shrunk(r, k, draw)`, `Overlay::window(...)`, `Overlay::fit(...)`.
- [ ] Tests: every pane fits 820×560 in every language's longest labels without overlap of sidebar and foot; each island leads to its page;
  `Page::Apps` rows are no longer on `Page::Bar`; deeds that remove go through `Menu::Sure`; games list accepts a path or a name once.
- [ ] Implement; render every pane dark, light, running and stopped. Live check with a temp home. Commit.

### Task 6: The small widget
**Files:** create `shell/src/views/gadget.rs`; `shell/src/{app,overlay,input,kept}.rs`, `core/src/layout.rs`
**Produces:** `What::Gadget`, `Field::Find`, `layout::reachable(place, size, screens) -> (i32, i32)`, `kept::WIDGET`.
- [ ] Tests: `reachable` for a place on a missing screen, half outside, and inside (unchanged); search finds settings by title, explanation and
  page, and says so when there is nothing; folding keeps the right edge.
- [ ] Implement drag, fold, hide for full screen, sign-in entry. Render open, search, small. Live check. Commit.

### Task 7: Languages, papers, whole check
- [ ] Texts in 15 languages; README, docs/DESIGN.md, CHANGELOG; full tests, clippy, fmt; fresh review of the branch; fix; commit.
