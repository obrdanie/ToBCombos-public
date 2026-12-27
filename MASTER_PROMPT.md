# ToBCombos: master prompt

A Rust desktop app that reads the letters in your *Towers of Babble* hand from the
game window and lists every word you can spell, longest first.

## How to use this file

Run one phase per session, in order. Open each session in this folder and send:

> Read MASTER_PROMPT.md and PROGRESS.md (if it exists). Do Phase N only, following the
> shared rules. Stop when its "Done when" list is met.

Before Phases 2b, 4 and 5, check **What you need to provide** in that phase.

| Phase | Result | Needs the game? |
|---|---|---|
| 1 | Tested word finder | No |
| 2 | Usable app: type letters, see words | No |
| 2b | First look at the game screen | Screenshots only |
| 3 | Captures the game window | Yes |
| 4 | Turns a screenshot into letters | Screenshots only |
| 5 | Scan on request, or live updates while you play | Yes |
| 6 | Settings, polish and a release `.exe` | Yes |

---

## Decision: egui or Tauri?

**Use egui, through `eframe`.** Tauri is not needed for this app.

| | egui | Tauri |
|---|---|---|
| What it is | GUI library, all Rust | Rust backend plus a web frontend |
| Languages | Rust | Rust, HTML, CSS, JS or TS |
| Tooling | Cargo only | Cargo, usually Node and a bundler |
| Rust-to-UI link | Direct function calls and channels | Commands and events, data serialized |
| Runtime needs | A working graphics driver | WebView2 (included in Windows 11) |
| Looks | Plain; custom styling takes effort | Anything CSS can do |
| Long lists | Only visible rows drawn, built in | Needs a virtual-list component |
| Always on top | Supported | Supported |
| Installer | Separate tool, or ship the `.exe` | Built in |

**Pros of Tauri:** a better-looking UI for less effort, reuse of web skills, and built-in
installers and updates.

**Cons of Tauri:** two languages, a second build system, and an extra layer between the
capture code and the UI. All of that supports one text box, a few filters and a list.

**Choose Tauri instead if** visual polish becomes a main goal, or you want to share the app
widely with an installer and automatic updates. The core is a separate crate with no GUI
code, so switching later means replacing only the UI crate.

---

## Shared rules (every phase)

### Product

1. The user is playing the game.
2. They open ToBCombos.
3. They press **Scan** or a hotkey. It finds the game window and reads the letters in their hand.
4. It lists the playable words, longest first.

That is Manual mode, the default. In Auto mode it scans by itself and updates when the hand
changes.

It must keep working while its own window is minimized or while other windows cover the
game. If the **game** is minimized there is no picture to read: show that status and keep
the last result.

### Out of scope

- No mods, code injection, game memory reading or changes to game files.
- No automated clicks or key presses in the game.
- No network requests or telemetry.

### Verified facts (checked 2026-12-26)

- The game is a Unity Mono build. Executable: `TowersOfBabble.exe`.
- Install folder: `steamapps\common\Towers of Babble` in a Steam library.
- Word data is in `TowersOfBabble_Data\StreamingAssets` under that folder. For
  development, copy `units.json`, `blacklist.txt` and `cursed_words.txt` from there into this
  repo's root. They are git-ignored.
- `units.json` is about 33 MB: `{"units": [...], "defaults": [...]}`. Ignore `defaults`.
- All 195,492 unit words are unique, lowercase and a-z only.
- Every unit has `word`, `kind`, `budget` and `scrabble`. Other fields are optional.
- `kind` is `TOWER`, `HARVESTER`, `MODIFIER_ACTION` or `MODIFIER_QUALITY`. The app
  treats the last two as one kind, `Mod`.
- `blacklist.txt` is uppercase, one word per line. Removing it leaves 195,358 words, which
  matches the count in the game's own log.
- The game accepts words of 3 to 15 letters. That leaves **195,232 playable words**.
- `cursed_words.txt` is a set of labels, **not** extra words. Only 34 of its 83 entries are
  playable. Never add the others to the results.
- Rack size changes through upgrades. The code also mentions rows, reordering, shuffling,
  rerolling and upgraded letters.
- The save files do not contain the current hand.
- The game runs at more than one size: 2560x1440 and 2560x1369 have both been seen. The second
  is the inside of a maximized window on this PC. Do not hard-code either.

Seen in five screenshots on 2026-12-26 (measurements are in `PROGRESS.md`):

- The rack is a grid of 17 columns by 2 rows in a light grey panel along the bottom. It fills
  left to right, then wraps to the second row.
- Each slot is a letter tile, empty but unlocked, or still locked. Each has its own flat colour.
- Tiles are cream, amber or grey, all with the same black letter and a small Scrabble value in
  the bottom-right corner.
- Typing a word moves its tiles out of the rack. They appear larger in a row above the panel,
  over the map, and leave empty slots behind.
- The interface scales by `min(width / 2560, height / 1440)`, centred sideways and fixed to the
  bottom edge. Checked at 2560x1369, 1600x900 and 1184x961.
- Empty slots alone do not mean a word is being typed. They also appear when no word is typed.

Seen in lossless captures on 2026-12-26 (Phase 4):

- All 26 letters. Each letter always has its normal Scrabble value, on amber and grey tiles too.
- The rack looks the same during a wave. While a tower is being placed, its tiles turn paler.
- The pause menu and the level-failed screen darken the rack evenly. The dictionary does not
  touch it.
- A tile under the mouse lifts and tilts a little.
- Submitting a word leaves empty slots, and the other tiles move left to close the gaps.

### Unverified: do not assume

- What amber and grey tiles mean. Reading the letter does not depend on it.
- What cursed tiles look like, if they exist.
- Whether wildcard tiles exist. None of the 55 tiles seen was one, so do not support them
  unless a screenshot shows one.
- What the rack looks like with letters in the second row, or with a tooltip over it.
- Whether a typed word of more than 7 letters keeps the same tile size and spacing.

### Architecture

A Cargo workspace:

```text
crates/core/     word data, solver, filters      (no GUI, no Windows code)
crates/vision/   image -> letters                (no GUI, no capture code)
crates/capture/  find and capture the game window (Windows only)
crates/app/      eframe GUI and background workers
```

Create each crate in the phase that first needs it. `vision` takes a plain image, so it can
be tested from PNG files without the game.

Crate versions seen on crates.io on 2026-12-26: `eframe`/`egui` 0.38.1, `windows-capture`
2.0.1, `image` 0.25.10, `imageproc` 0.27.0, `global-hotkey` 0.11.0, `serde_json` 1.0.157.
These APIs change often. **Read the docs for the exact version you install instead of
relying on memory.** Installed toolchain: Rust 1.100.1, `x86_64-pc-windows-msvc`.

### Working rules

- **Build output:** this repo is inside OneDrive, so keep `target` out of it. In Phase 1,
  create `.cargo/config.toml` with
  `[build] target-dir = "C:/<somewhere outside OneDrive>/tobcombos"` and git-ignore that file.
- **Git:** use a branch per phase, `phase-N-short-name`, starting from the previous phase's
  work. If that work is not merged into `main`, branch from its branch. Commit locally.
  Do not push, merge or open a pull request unless asked.
- **Privacy: this repo is meant to be public.** Never commit or push:
  - pictures of the game: screenshots, test pictures, crops or debug images. They show game
    content and the player's name. `crates/vision/templates.png` (letter shapes) is the only
    exception; ask the user before adding another, such as an app icon.
  - the game's files: `units.json`, `blacklist.txt` and `cursed_words.txt`.
  - personal details: real email addresses, names, or paths that contain a username. Commits use
    the user's GitHub no-reply address.

  This applies to every branch and pull request, since a pushed commit is hard to take back.
  `.gitignore` blocks the files above, so never use `git add -f` on one.
- **Errors:** no `unwrap` or `expect` on file, capture or image failures. Show a clear message.
- **Checks:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` must pass.
- **Honesty:** never report something as working if it was not run. List what still needs a
  manual check with the game open.
- **Scope:** do only the current phase. If a fact above proves wrong, correct it here.
- **Handoff:** finish by updating `PROGRESS.md` with what was built, decisions and reasons,
  measured results, known problems, and what the next phase needs to know.

---

## Phase 1: Word finder

**Goal:** given some letters, return every playable word, correctly and quickly.

**Build**
- The workspace, `.gitignore`, build-output setting and `crates/core`.
- A loader that takes a folder path, reads the three data files, removes blacklisted words,
  keeps lengths 3 to 15 and marks cursed words. Compare case-insensitively.
- A 26-entry letter count stored for each word. A word matches if none of its counts exceeds
  the hand's. Scan the whole list; add an index only if measurements show a need.
- Default sort: length descending, then Scrabble score descending, then alphabetical.
- Input cleanup: ignore case, spaces and anything outside A-Z.
- A small command-line example: `cargo run -p tob-core --example solve -- retains`.
  Name the packages `tob-core`, `tob-vision`, `tob-capture` and `tob-app`, because `core`
  clashes with Rust's built-in crate.

**Tests against the real data**

| Letters | Matches | Check |
|---|---|---|
| (whole list) | 195,232 | 34 are cursed |
| `quixotc` | 17 | Longest: `coqui`, `quoit`, `toxic` |
| `retains` | 283 | Nine 7-letter words, including `nastier` |
| `aaabbbc` | 9 | Longest is `abaca` |
| `zzzzzzz` | 1 | `zzz` |

Also test empty input, a blacklisted word, a missing file and malformed JSON.

**Done when**
- [x] All tests and shared checks pass.
- [x] Release-build load and search times are recorded in `PROGRESS.md`. Aim for searches
      under 20 ms.

---

## Phase 2: Desktop app with typed letters

**Goal:** a useful app before any screen reading exists.

**Build**
- `crates/app` using `eframe`, with a compact window that opens before the data finishes
  loading. Load on a background thread and show progress.
- An editable letters box. Results update as it changes.
- A virtualized results list grouped by length: word, length, Scrabble score, kind, and a
  cursed marker.
- Filters: kind, minimum length, hide cursed, and "must include letters".
- Level-rule filters, off by default: no repeated letter, must repeat a letter, and minimum
  Scrabble score. The game applies rules like these on some levels.
- Sort choices: length (default), Scrabble score and damage. Words without damage go last.
- Details for the selected word, showing only the fields it has.
- An always-on-top toggle and a match count.
- Clear empty, loading and error states.

Keep state and logic separate from drawing code so they can be unit tested.

**Done when**
- [x] The app was launched and `retains` shows 283 words.
- [x] Typing and scrolling stay smooth in a release build.
- [x] Filters and sorts have tests.

---

## Phase 2b: First look at the game screen

**Goal:** learn what the rack really looks like before building capture and recognition.
This phase is planning only: no app code.

**What you need to provide**

Put 3 to 5 ordinary screenshots in `captures/early/` (Win+Shift+S or Steam's F12 is fine):
- A normal hand.
- A half-typed word.
- The largest rack you have.
- A menu or other screen with no rack.
- Any highlighted, cursed or upgraded tiles, if you have them.

If the images are missing, stop and ask for them. Do not guess what the screen looks like.

**Do**
- View every image. In `PROGRESS.md`, describe the rack's position, size, wrapping, tile
  shape, colours, font and anything that overlaps it.
- Go through the "Unverified" list. Move what the images prove to the verified facts, with
  the date, and leave the rest.
- Update Phases 3 to 5 if the findings change the approach.

These images may be cropped, scaled or compressed. Do not use them as Phase 4 fixtures or to
measure accuracy; those need lossless PNGs from the app's own capture.

**Done when**
- [x] Every image was viewed and described.
- [x] Each "Unverified" item is either settled or listed as still open.
- [x] Phases 3 to 5 match what the images show.

---

## Phase 3: Capture the game window

**Goal:** get a clean image of the game's window, even when it is covered.

**Build**
- `crates/capture`, using Windows Graphics Capture through `windows-capture`.
- Find the window by process name, `TowersOfBabble.exe`. Do not rely on the title alone.
- Return plain RGBA images. Support both a single capture on request and continuous capture
  about twice a second, not at full frame rate. Phase 5 uses the first for Manual mode and the
  second for Auto mode.
- States: not running, minimized, capturing and failed. Recover by itself when the game
  starts, closes, resizes or is restored.
- Correct handling of display scaling, row padding in frames, and window borders.
- Turn off the capture border and cursor where Windows allows it.
- In the app: a status line, a small preview, and a **Save screenshot** button that writes a
  lossless PNG to `captures/`. Git-ignore that folder.
- Run capture on its own thread. It must not depend on the GUI redrawing, which can stop
  while the app is minimized.

**Done when**
- [x] Tested with the game visible, covered, minimized, restored, resized and closed.
- [x] Tested with ToBCombos minimized.
- [x] Tested at two window sizes, one of them not 16:9.
- [x] A saved PNG matches the game and is not black, skewed or washed out.
- [x] CPU use while capturing is recorded.

If the game is not open, build what you can, list the remaining checks and ask the user to
run them. Do not tick them.

---

## Phase 4: Read the letters

**Goal:** turn a screenshot into the correct letters. This is the riskiest phase.

**What you need to provide**

Use **Save screenshot** to put 10 to 20 PNGs in `crates/vision/tests/fixtures/`. They stay on this
PC and are git-ignored. Cover:
- Every letter A-Z at least once, across all the images. C, K, S, V, X and Z have not
  been seen on a tile yet.
- Different rack sizes, including one with letters in the second row.
- A rack during a wave, and one with a menu or tooltip open over the game.
- An empty or nearly empty rack, and a half-typed word.
- Amber and grey tiles, and any other colour you come across.
- A menu or other screen with no rack.
- A second window size.

**Start by looking.** View the images, describe the rack and tiles in `PROGRESS.md`, and
resolve whatever Phase 2b left on the "Unverified" list. If the images are missing, stop and ask for them.

**Build**
- `crates/vision` with one main entry point: image in; letters, positions, confidence and
  rack state out.
- `labels.json` with the expected letters for each fixture. Have the user confirm the labels.
- Rack detection using proportions and tile appearance, not fixed pixel positions. Find the
  panel and slot grid first, then sort each slot into tile, empty or locked by its colour.
- Detection of the typed-word row above the panel. It sits on the map, whose colours change,
  and its tiles are about 1.25 times larger. Report these letters separately from the rack.
- Use the small number on each tile as a cross-check. It separates I/J, O/Q, C/G, E/F, M/N
  and U/V, but not I/L, which are both worth 1.
- Per tile: crop, normalize size and contrast, then compare with stored A-Z templates.
- Report the best and second-best scores. A close result is **uncertain**, not a guess.
- Tell "no rack on screen" apart from "rack is empty". An empty rack still shows its slots.
- A debug command that saves an image with tile boxes, letters and scores drawn on it.

Try template matching first. Only if measured accuracy is too low, train a small classifier
on tile crops, and explain why in `PROGRESS.md`.

**Test fairly:** build templates from some fixtures and measure on others. Pay attention to
I/L, O/Q, C/G, E/F, M/N and U/V. Report any letter with no held-out example.

**Done when**
- [x] At least 99% of held-out tiles are correct, with a per-letter breakdown.
- [x] No wrong letter is reported as confident.
- [x] Screens without a rack never produce letters.
- [x] Recognition takes under 100 ms per image in a release build.

If a target is missed, report the real numbers and the failing tiles. Do not lower the target.

---

## Phase 5: Scanning and live updates

**Goal:** the full product flow, with no typing.

**What you need to provide:** the game open in a level, and a few minutes to play and
compare the app with your hand.

**Build**
- A pipeline on background threads: capture, recognize, solve, update the GUI. Keep only the
  newest frame so a slow step never builds a backlog.
- Skip recognition when the rack area has not changed.
- An **Auto / Manual** switch. **Manual is the default.** Both modes use the same pipeline.
- Manual mode: read the game only when the user presses **Scan** or the hotkey. Capture nothing
  between scans. A scan replaces the letters, including any the user edited.
- Auto mode: follow the game. Editing the letters pauses it, and a **Resume** button continues.
  Never overwrite the user's edits while paused.
- Accept a hand only after two matching reads in a row, so animations cause no wrong letters.
  A manual scan captures until two reads match, then stops. If none match within about 2
  seconds, or no rack is visible, say so and keep the last results.
- Highlight uncertain letters and make them quick to correct.
- The hand is the rack plus the typed word. Typing only moves tiles between the two, so it
  must not change the results.
- When no rack is visible, keep the last results and mark them as old.
- A global hotkey to scan, in either mode. It must be configurable, because the game uses the letter keys,
  Space and Enter.

**Done when**
- [ ] First run starts in Manual, and nothing is captured until **Scan** or the hotkey is used.
- [ ] The hotkey scans while the game has the keyboard focus.
- [ ] A manual scan shows its results within about 1.5 seconds.
- [ ] In Auto, the list updates within about 1.5 seconds of the hand changing.
- [ ] Twenty different hands were compared with the game, and the results recorded.
- [ ] It works after ToBCombos has been minimized and restored.
- [ ] It ran in Auto for 30 minutes without growing memory or a visible effect on the game.

---

## Phase 6: Polish and release

**Goal:** something you can double-click and forget about.

**Build**
- Saved settings: Auto or Manual, filters, sort, always on top, hotkey, window position and data folder.
  A damaged settings file falls back to defaults.
- Find the word data in this order: chosen folder, then Steam's library folders, then the
  repo copies during development. Reading the game's own files picks up its word updates.
- If the word files change format, explain the problem instead of crashing.
- A log file with a size limit. No screenshots unless the user saves one.
- Release builds save screenshots in a `captures` folder next to the `.exe`, found at run time.
  Development builds keep using the repo's `captures/`. If the folder cannot be written to, as in
  Program Files, say so and suggest moving the app.
- An **Open folder** button beside **Save screenshot**.
- An app icon, a version number, and no console window in release builds.
- A short `README.md`: what it does, how to run and build it, known limits, and a note to
  check the developer's position on helper tools, since the game has online leaderboards.
- An optimized, self-contained `.exe` with the templates embedded and the game's word files
  left out.

**Done when**
- [ ] The release `.exe` runs from a folder outside the repo.
- [ ] From there, a screenshot is saved next to the `.exe` and **Open folder** shows it.
- [ ] First run works with no settings file, and shows a folder picker if the game is not found.
- [ ] The full flow was tested once more with the release build.
- [ ] `PROGRESS.md` lists the final accuracy, speed, file size and known problems.
