# ToBCombos: progress

| Phase | Status | Branch |
|---|---|---|
| 1. Word finder | Done, 2026-12-26 | `phase-1-word-finder` |
| 2. Desktop app | Done, 2026-12-26; one manual check left | `phase-2-desktop-app` |
| 2b. First look at the game screen | Done, 2026-12-26 | `phase-2b-first-look` |
| 3. Capture the game window | Done, 2026-12-26 | `phase-3-capture` |
| 4. Read the letters | Done, 2026-12-26; labels not yet confirmed by the user | `phase-4-read-letters` |
| 5. Scan with one press | Done, 2026-12-26; confirmed by the user | `phase-5-live-scanning` |
| 6. Polish and release | Built, 2026-12-26; one check with the real game left | `phase-6-polish-release` |

## Phase 1: Word finder

### Built

- Cargo workspace with one crate, `crates/core` (package `tob-core`).
- `WordList::load(folder)` reads `units.json`, `blacklist.txt` and `cursed_words.txt`.
- `WordList::solve(hand)` returns the matching words in the default order.
- `LoadError` names the file at fault; its `Display` text is meant to be shown to the user.
- `cargo run --release -p tob-core --example solve -- retains`

### Decisions

- **Sorted once, at load.** Searching keeps that order, so results need no sorting.
- **Plain scan, no index.** Measured searches are well under the target.
- **All fields are loaded**, including `specials` and `deltas`, so Phase 2 can show details.
- **An unknown `kind`, or a missing required field, is a load error**, not a skipped word.
  Entries in `defaults` are ignored, including their extra `FACTORY` kind.
- **Words with characters outside a-z are dropped.** The current data has none.

### Measured (release build, i7-13700KF, 5 runs each)

| Letters | Matches | Search |
|---|---|---|
| `quixotc` | 17 | 1.9 to 2.4 ms |
| `retains` | 283 | 2.2 to 3.2 ms |
| 17 different letters | 18,948 | 2.6 to 5.7 ms |
| 35 letters, all of A-Z | 128,061 | 2.7 to 5.9 ms |

Loading takes 185 to 293 ms with the files already in the disk cache. A first load after a
restart was not measured. In a debug build, one run loaded in 1.1 s and searched in 13.4 ms.

### Checks

`cargo fmt --check`, clippy with `-D warnings`, and all 14 tests pass. The expected counts in
`MASTER_PROMPT.md` were also reproduced by a separate Python script.

### Known problems

None.

### For Phase 2

- `.cargo/config.toml` is git-ignored. In a new clone or worktree, create it again as
  described in `MASTER_PROMPT.md`, or build output will land in OneDrive.
- Loading blocks, so call it from a background thread. It reports no progress percentage.
- `solve` returns references into the `WordList`.
- `damage` exists only on `TOWER` words, so sorting by damage puts all other kinds last.

## Phase 2: Desktop app

### Built

- `crates/app` (package `tob-app`, program `tobcombos.exe`), using `eframe` 0.38.1.
- Run it with `cargo run --release -p tob-app`. An optional argument is the word data
  folder; without it, the app looks in this repo's root folder, where the word files have to be copied.
- `loader.rs` loads on a background thread, `query.rs` filters, sorts and groups, `state.rs`
  holds the app state, `details.rs` turns a word's data into text, and `ui.rs` only draws.
- Added to `tob-core`: `WordList::matches`, `LetterCounts::total` and
  `LetterCounts::has_repeat`.

### Decisions

- **Length headings appear only in the length sort.** The other sorts mix lengths.
- **Ties keep the default order** in the Scrabble and damage sorts.
- **A Damage column appears only when sorting by damage.** `-` means the word has none.
- **"Must include" counts repeats:** `ee` needs two E's.
- **Loading shows a spinner, not a percentage,** because it takes about 0.2 s.
- **Searches run on the GUI thread,** once per change. They are fast enough (see below).
- **Stat changes keep the game's words** (`add`, `mult`, `grant`), since their exact effect
  has not been confirmed.
- **Actions and qualities are one kind, `Mod`,** at the user's request (changed after Phase 3).
- **Each kind has the game's own marker:** an orange square (`FF8E16`) for towers, a green square
  (`B3D21C`) for harvesters and a red dot (`CD1863`) for mods.

### Measured (release build, no window, 440x680)

CPU time per frame, over two runs, while typing 35 letters (up to 116,702 words listed) and
scrolling 300 steps. Graphics card time is not included.

| | Median | Worst |
|---|---|---|
| Typing, including the search | 3.7 to 4.6 ms | 13.0 ms |
| Scrolling | 0.16 to 0.18 ms | 0.8 ms |

Repeat with `cargo test --release -p tob-app -- --ignored --nocapture`. The app used 306 MB
of memory with the words loaded. The `.exe` is about 15 MB.

### Checks

- `cargo fmt --check`, clippy with `-D warnings`, and all 42 tests pass. Expected filter
  counts came from a separate Python script.
- In the real window: `retains` showed 283 words, and the damage sort and details panel worked.
- By tests that draw without a window: always on top sends the right command, the cursed
  marker, the error screen with **Try again**, and **Reset filters**.
- A small test window using the same always-on-top command did become topmost.

### Still to check by hand

- The always-on-top checkbox in the app itself. The automated click on it was interrupted.

### Known problems

- The release build still opens a console window. Phase 6 removes it.

### For later phases

- Set `state.query.hand` and call `state.refresh()` to show a new hand.
- In eframe 0.38, `App::logic` also runs while the window is hidden, if a repaint is
  requested; `App::ui` does not. Poll background work in `logic`, as the loader does.
- Cargo locks its output folder, so clippy and tests only run side by side if clippy gets its
  own: `CARGO_TARGET_DIR=C:/<another folder>/tobcombos-clippy`.

## Phase 2b: First look at the game screen

Five JPEG screenshots in `captures/early/` (git-ignored). Four show the game between waves at
2560x1440. One is a menu at 2560x1369. No app code was written.

### What each image shows

| Image | Rack | Typed word |
|---|---|---|
| `full_hand` | `TAWJYMIDNTEDDTUN`, all 16 unlocked slots full. A is amber, E is grey | None |
| `hand_with_missing_pieces` | `TINDTILI` with 6 gaps, 14 unlocked | `DIEFER`, R is grey |
| `hand_with_missing_pieces_2` | `IPPILEIII`, then 3 empty slots, 12 unlocked | None |
| `hand_with_missing_pieces_3` | `ROGIHGINTAALNOGT`, then 6 empty, 22 unlocked. All three G's are amber | None |
| `no_hand` | None: level preview menu | None |

The 6 gaps in the second image match the 6 letters typed, so tiles do leave the rack.

### Layout at 2560x1440

| Part | Position in pixels |
|---|---|
| Bottom panel | Full width, starts at y = 1176 |
| Rack area in the panel | Between dividers at about x = 684 and x = 2205 |
| First slot | x 725 to 801, y 1251 to 1327 |
| Slots | About 75 wide, repeating every 85.4; 17 columns |
| Second row | y 1337 to 1411 |
| Typed-word tiles | About 94 wide, repeating every 106.6, y 1019 to 1112 |

The typed word is centred at about x = 1325, not on the rack (about 1445).

### Colours

| Thing | Colour |
|---|---|
| Panel | `F0F0F0` |
| Cream tile | `E8DDA7` |
| Amber tile | `E5B43B` |
| Grey tile | `BDC1B0` |
| Empty, unlocked slot | `CDCDCD` |
| Locked slot | `EDEDED` |

- Colours barely changed between images, despite JPEG compression and different maps.
- Grey tiles and empty slots are close. Grey tiles are slightly green and contain a letter.
- Locked slots almost match the panel, so do not rely on seeing them.
- Letters are bold, black, sans-serif capitals. The font was not identified.
- Nothing covered the rack in these images. Tiles cast a soft shadow below them.

### Still open

See the "Unverified" list in `MASTER_PROMPT.md`. Amber may mean an upgraded letter, since all
three G's in one image were amber, but this is a guess.

### Changes to later phases

- **Phase 3:** test at two window sizes.
- **Phase 4:** find the slot grid by colour, read the typed word separately, use the tile
  values as a cross-check, and collect the letters and situations not yet seen.
- **Phase 5:** the hand is the rack plus the typed word.
- **Phases 3, 5 and 6:** an Auto / Manual switch, requested by the user (Auto was removed in Phase 5). Manual is the default:
  the app reads the game only when **Scan** or the hotkey is pressed.

## Phase 3: Capture the game window

Tested first with a stand-in window, then with the real game between waves.

### Built

- `crates/capture` (package `tob-capture`), using `windows-capture` 2.0.1.
- `Capturer::start(program, on_event)` runs a background thread. `capture_once()` takes one
  picture; `set_continuous(Some(interval))` keeps going until it is given `None`.
- Events: `Status`, `Picture { image, requested }` and `RequestFailed(status)`. Pictures are
  `RgbaImage`, without the title bar and borders.
- In the app: a status line, a **Live preview** checkbox (off by default) and **Save
  screenshot**, which writes `captures/game-NNN-WIDTHxHEIGHT.png` and never overwrites a file.
- `game.rs` connects the capture thread to the app.

### Decisions

- **One extra status, `Ready`:** the game is there but nothing is being captured. Manual mode
  needs it.
- **Nothing is captured until asked.** While idle, the thread only checks the window's state.
- **A single capture always starts a new session,** because Windows sends a picture at the start
  of one even if the window is not changing.
- **The window is found by program name,** ignoring dialogs and tool windows. The largest wins.
- **The crop is measured for every frame.** The library only removes the title bar, not the
  side borders.
- **Capture restarts if the picture size stays wrong for 1 second.** The library drops the first
  frame after a resize, and a still window sends no other.
- **Alpha is always set to 255.**

### Measured with the stand-in (release build of the app)

| App state | CPU, share of one core |
|---|---|
| Game found, idle | 0.0% |
| Live preview, 2560x1421, twice a second | 2.9% |
| The same, with ToBCombos minimized | 2.6% |

- A single capture took about 155 ms, or 337 ms for the first one (debug build, small windows).
- Private memory was 501 MB idle and 539 MB with the live preview. The 306 MB in Phase 2 may
  have been measured differently.

### Checks

- `cargo fmt --check`, clippy with `-D warnings`, and all 51 ordinary tests pass.
- Five live tests also pass. They open windows, so they are ignored by default:
  `cargo test -p tob-capture -- --ignored --test-threads=1`. They cover covered, minimized,
  restored, resized, closed, reopened and maximized windows, odd widths, and the capture rate.
  Still pictures are compared pixel by pixel, except near the corners.
- The release app was driven through the same states, including 5 seconds minimized.
- To try the app without the game, build the example `standin`, copy it to a file named
  `TowersOfBabble.exe` and run that.

### Results with the real game

- **Exact:** a screenshot and a copy of the screen differed in 0.039% of pixels, all at the red
  entrance arrows on the map's left edge, which look animated. The rack area was identical.
- **Covered:** with another window over the whole game, the rack area was still identical, and
  live capture kept running.
- **ToBCombos minimized** for 5 seconds: the picture count went from 32 to 44.
- **Game minimized and restored:** the status was right and capture continued by itself.
- **Sizes:** 2560x1369 (maximized), 1600x900 and 1184x961 were all captured correctly.
- **CPU with live preview** at 2560x1369: 4.7% of one core. The game itself used about 197%.
- **Rack position:** the interface keeps its 2560x1440 layout (see Phase 2b), scaled by
  `min(width / 2560, height / 1440)`, centred sideways and fixed to the bottom edge. This matched
  the first slot at all three sizes to within about a pixel.
- **Game closed** while ToBCombos was open: the status changed to "Game not running". Checked by
  the user.
- **Not tested:** fullscreen at 2560x1440. Phase 4 needs a fixture of it anyway.

### Known problems

- Windows 11 rounds the corners of a window that is not maximized, so the outermost corner
  pixels of a picture are black. The rack is not near them.
- HDR displays were not tested. Colours could look washed out there.
- Only 100% display scaling was tested, which is what this PC uses. Other scales are handled in
  code but unproven.

### For later phases

- Use **Save screenshot** to collect the Phase 4 fixtures. Five are in `captures/` already, all of
  the hand `TONABMDQANBQ` between waves, which adds B and Q to the letters seen.
- For Phase 5, a manual scan that needs two matching reads can use `set_continuous` with a
  short interval, then stop it.
- Events arrive on the capture thread. A slow handler delays the status, but only the newest
  picture is kept, so no backlog builds.

## Phase 4: Read the letters

### Built

- `crates/vision` (package `tob-vision`). `read(&image)` gives `Reading::NoRack`, or
  `Reading::Rack` with all 34 slots (tile, empty, locked or unknown) and the typed word.
- Each `Tile` has its position, the letter (`None` if uncertain), the best and second-best guess
  with scores, and the small number if it could be read.
- `layout.rs` finds the panel and slots, `glyph.rs` cuts out letters, `templates.rs` holds the
  examples, `reader.rs` makes the decisions and `debug.rs` draws them on the picture.
- `templates.png`, built into the program. Make it again with
  `cargo run --release -p tob-vision --example build_templates`.
- Read pictures, and save copies with boxes and scores drawn on them:
  `cargo run --release -p tob-vision --example scan -- --debug out picture.png`
- Save a picture of the running game without the app:
  `cargo run -p tob-capture --example snap -- out.png`

### How it works

1. Work out the layout from the window size, check that the panel is plain, and measure its two
   divider lines. If any of this fails, there is no rack.
2. In each slot, look for a plain background with one dark letter in the middle. The tile's colour
   is not used, so amber, grey, pale and darkened tiles all work.
3. Resize the letter to a standard height and compare it with the stored examples, blurred to
   match the picture's resolution.
4. Compare the best letter with every other one only where the two differ. This is what separates
   O/Q and C/G.
5. A letter is certain only if it fits well, beats every rival, has a number beside it, and that
   number does not contradict it.

### Decisions

- **Template matching was enough.** No classifier was trained.
- **Small windows have extra examples** for 13 letters, because the game draws small letters
  thinner and the tail of the Q almost disappears.
- **Numbers under 6 pixels tall are ignored:** 3 looks like 8. At 1700x1000 and below, most tiles
  therefore have no cross-check.
- **A tile without a number is uncertain.** A test showed that a B with its lower part covered
  looks exactly like an R.
- **A rack darkened by a menu is still read,** since the hand has not changed.
- **Anything over the top or bottom edge of the slot area gives "no rack",** not a partial hand.
- **Image crates are optimized in development builds** (`Cargo.toml`), to keep the tests fast.

### Fixtures

31 lossless captures in `crates/vision/tests/fixtures/`, listed in `labels.json`: 9 for
building the examples and 22 for testing. Claude collected most of them by operating the game,
with the user's permission. They cover five window sizes, a wave, tower placing, the dictionary,
the pause menu, the level-failed screen and half-typed words.

`menu-void.png` is the level menu, which has no rack.

**The pictures exist only on this PC** (38 MB) and must never be committed, because the repo is
meant to be public. Only `labels.json` is in the repo. In a copy without the pictures, the vision tests print
`SKIPPED` and pass without checking anything. Keep a backup: `templates.png` cannot be made again
without them.

The labels were compared with the tiles by Claude. **The user has not confirmed them yet.**

### Measured

- **Held-out tiles: 246 of 246 correct,** none uncertain. Every letter has at least one example.
  The fewest are K (1), C and Z (2), and W and X (3).
- **Speed** in a release build: median 11 ms, worst 20 to 29 ms per picture.
- **The closest call** is Q against O at 1600x900: 0.68, where the limit is 0.65. Expect an
  occasional uncertain Q in small windows.
- **The early JPEGs,** not counted above: all 55 tiles correct, including amber and grey ones, a
  hand of 16 and 2560x1440. The menu picture gave no rack.
- **No rack:** a lossless capture of the level menu gave no rack and no letters.

**Read these numbers with care:** the held-out pictures did not go into the examples, but the
method was adjusted while looking at them. All letters come from one font, so tiles are much
alike. The first fresh test was the user's check of real hands in Phase 5, which has no figures.

### Checks

- `cargo fmt --check`, clippy with `-D warnings`, and all ordinary tests pass.
- Tests also cover plain pictures, the map without the panel, menus painted over the rack, tiles
  partly covered in 342 ways, an empty rack, symbols that are not letters, and a second row made
  by copying tiles.

### Still needed

Save these with **Save screenshot** and add them to the fixtures:

- Letters in the second row, and amber and grey tiles. These need an upgraded rack.
- A tooltip over the rack, a typed word of 8 or more letters, and 2560x1440.

### For Phase 5

- Use `Reading::is_certain()`, then `rack_tiles()` and `typed_tiles()`. Together they are the hand.
- Tiles are missed or unknown while they move, for example in the middle of typing. Two matching
  reads are needed, as planned.
- `NoRack` means "keep the last results".

## Phase 5: Scan with one press

### Changed after the first version

The first version (commit `11b93c1`) also had an Auto mode, which took about two pictures a second.
The user tried it and found its graphics card use too high, so on 2026-12-26 it was removed, along
with **Live preview**, the only other thing that captured repeatedly. The size of that use was not
recorded.

### Built

- **Scan** and a scan key. Each press takes one screenshot, reads it and lists the words.
- `scan.rs` turns a screenshot into a hand, or a reason why there is none. `game.rs` does this on the
  capture thread. `hotkey.rs` registers the scan key with `global-hotkey` 0.11.0.
- `live.rs` tests the whole path from a window to letters.

### Decisions

- **One screenshot, not two that must match.** This is lightest on the graphics card. A scan while
  tiles are moving can miss some, so scan when they are still.
- **Uncertain letters appear as a highlighted `?`,** which the search ignores, with a button for
  each of the two likeliest letters.
- **Editing cancels a scan in progress.** A failed scan keeps the last letters, marked "(old)".
- **The scan key is F8 until changed.** **Change key** sets another, saved in
  `settings.json` next to the `.exe` (`settings.rs`, `files.rs`). Keys used for typing need Ctrl or Alt, because the chosen key stops working in other programs.
- **Repeated capture is gone from `tob-capture` too** (removed in the cleanup below).

### Measured

| | Result |
|---|---|
| Scan, with the stand-in (debug build, 4 scans that read a picture) | 0.42 to 0.73 s |
| Idle app, graphics card (release build, 15 s) | 0.00% in every sample |
| Idle app, processor | 0.06 s over the 15 s |

Graphics card use during a scan of the real game was not measured, but the user is fine with it.

### Checks

- `cargo fmt --check`, clippy with `-D warnings`, and all ordinary tests pass.
- The live test passes: `cargo test -p tob-app live -- --ignored --nocapture`. It also confirms that
  nothing is captured before a scan and that capturing stops after it.
- The release app starts, and Windows reports F8 as taken while it runs.

### Confirmed by the user, 2026-12-26

The user reported that these are fine. No figures were given.

- The comparison of 20 real hands with the game.
- Graphics card use during a scan.
- F8 as the scan key: no conflict with the game.
- Scanning with the hotkey while the game has the keyboard focus.
- Results within about 1.5 seconds.
- Scanning after ToBCombos has been minimized and restored.

If a letter is ever wrong, use **Save screenshot** before the hand changes.

### Known problems

- Windows does not let F12 be used as a scan key on its own.

### Cleanup, 2026-12-26

Leftovers of Auto mode were removed and the rest was checked for bugs.

- **Removed:** `Capturer::set_continuous` with its retry, resize and interval handling, the
  `requested` flag on pictures, `Reading::is_certain` and `Problem::NoPicture`. The notes under
  Phases 3 and 4 that mention them describe the older version.
- **Fixed:** a picture that arrived just as its capture ended was reported as a failure.
- **Fixed:** **Save screenshot** stayed disabled if the capture thread could not start.
- **Fixed:** pressing the scan key during a scan could take a second picture that was never read.
- **Fixed:** picking a letter for a `?` did not cancel a scan in progress, so the scan could undo it.
- **Faster search:** each word has a bit per letter it uses, kept in a separate small list. Most
  words are ruled out by that alone.

| Release build, 5 runs | Before | After |
|---|---|---|
| Search, `retains` | 2.2 to 2.6 ms | 0.12 to 0.21 ms |
| Search, `a` to `q` | 2.7 to 4.9 ms | 0.41 to 0.86 ms |
| Search, 35 letters | 2.5 to 4.1 ms | 3.0 to 5.2 ms |
| Frame while typing, median | 3.7 to 4.6 ms | 1.3 to 2.3 ms |

Loading and reading a picture take about as long as before. All tests passed, including the ones
that open windows. With the real game, only the "minimized" answer was checked.

### OpenGL instead of wgpu, 2026-12-26

`eframe` now draws with `glow` (OpenGL) instead of its default, `wgpu`. The user agreed to this to
make the app lighter. The features are listed in `crates/app/Cargo.toml`; `clipboard` is needed for
pasting.

| Release build, idle | wgpu | OpenGL |
|---|---|---|
| Private memory | 505 MB | 192 MB |
| `.exe` size | 15.1 MB | 8.4 MB |

Checked in the real window: it looks the same as the old build, Ctrl+V pastes, the list scrolls, the
level rules list opens, and F8 scans a stand-in window while ToBCombos is minimized. Not checked: the
real game, and other graphics cards.

### For Phase 6

- All files are already next to the `.exe`, or in the repo's root folder under `cargo run`
  (`files.rs`).
- `build-release.ps1` makes the `.exe` to share, with the Visual C++ runtime built in and this PC's
  folder names left out. It checks for both and stops if either comes back.
- The scan key is already saved. Add the other settings to `Settings` in `settings.rs`, and load and
  save it in one place, because `Hotkey` now writes the whole file.

## Phase 6: Polish and release

### Built

- `settings.rs` keeps the scan key, filters, sort, always on top, window place and chosen folder in
  `settings.json`. `Store` is the only thing that reads or writes it.
- `words.rs` finds the word files: chosen folder, the app's folder, then Steam's libraries, which it
  gets from the registry and `libraryfolders.vdf`.
- `log.rs` writes `tobcombos.log`, including crashes. At 256 KB it becomes `tobcombos.old.log`.
- **Open folder**, a folder picker for when the game is not found, and advice when the app's folder
  cannot be written to.
- Version 1.0.0, in the window title and the `.exe`. No console window in release builds. If the
  window cannot open, a message box says so.
- The icon: rows of letter tiles, longest first. `examples/build_icon.rs` draws it.
- `README.md` rewritten for people who are not technical, with pictures in `docs/`.

### Decisions

- **Settings are saved after they have stayed the same for 1 second,** and on closing.
- **A damaged settings file is kept** as `settings.damaged.json`, and the defaults are used.
- **The window is only restored if its title bar would be on a screen.** The size of a maximized
  window is not kept.
- **Choosing the game's own folder works,** not only the folder the word files are in.
- **The log never has letters or pictures,** but it has folder names, so Git ignores it.
- **The README pictures show only ToBCombos,** never the game. The words come from a scan of a test
  picture. The mouse pointer in `demo.gif` was drawn in, and the pauses are not real timings.

### Final numbers

| | Result |
|---|---|
| Accuracy | 246 of 246 held-out tiles (Phase 4, reader unchanged) |
| Scan, start to letters (debug build, stand-in, 3 scans) | 168 to 253 ms |
| Reading a picture, release build (Phase 4) | median 11 ms |
| `.exe` size | 8.7 MB |
| Private memory, words loaded | 191 MB |

### Checks

- `cargo fmt --check`, clippy with `-D warnings`, all ordinary tests and the 6 live tests pass.
- The release `.exe`, in a folder outside the repo with no other files, and a stand-in window showing
  a picture of the game: it found the word files in the second Steam library, scanned with the button
  and with F8 while minimized, saved a screenshot next to itself, and **Open folder** showed it.
- After a restart, the window's place and size and **Always on top** came back.
- A damaged settings file, and a folder without write permission.
- Game not found: checked in a debug build with the Steam search turned off, since the game is
  installed here. A wrong folder was refused and the game's folder worked.

### Still to check by hand

- One scan of the real game with `dist\tobcombos.exe`.

### Known problems

- The `.exe` is not signed, so Windows may warn about it. The README explains this.
- The README links to the Releases page, which is empty until a release is published. The repo is
  also still private.
- Untested: Windows 10, HDR, display scaling other than 100%, a second screen, and other graphics
  cards.

## Redesign of the window, 2026-12-27

- **The look comes from the icon:** cream letter tiles on ink, with amber as the only accent. Coral is
  only for things that need attention. Colours, type sizes and motion are in `theme.rs`, and the app's
  own controls in `widgets.rs`.
- **The hand is still a normal text field.** It draws nothing itself: `hand_field` draws tiles, cursor
  and selection in its place. The letters of the word under the pointer are picked out.
- **The filters are behind one button,** which counts those in use. From 760 points wide, the filters
  and the word's stats are in a side panel instead.
- **Always dark.** Before, the window followed the light or dark setting of Windows.
- **Bahnschrift, from Windows' own fonts,** in two weights. Without it, egui's font is used.
- **Motion stops if Windows is set to show no animations.** Nothing moves while the app is idle.
- **Smallest window:** 360 x 480, was 360 x 420.

| Release build | Result |
|---|---|
| Frame while typing, median | 1.9 ms |
| Frame while scrolling, median | 0.2 ms |
| Idle app, processor | 0.00 s over 10 s |
| Private memory, words loaded | 195 MB |

Not checked: the real game.

`docs/demo.gif` shows the new window. It was recorded from a temporary copy of the app with a scripted
pointer, scanning a test picture. The mouse pointer was drawn in.

## Built-in words, 2026-12-27

- **The app works without the game,** except for scanning. If no word files are found, it uses the copy
  that was built in.
- **The three word files are in the repo's root folder,** unchanged from the game, and are no longer
  ignored by Git. This was the user's decision. `build.rs` packs `units.json` from 33 MB to about 3 MB.
- **The player's own game files still come first,** because they are current. Newer files next to the
  `.exe` also come before the built-in ones.
- **After a game update,** copy the three files over the old ones and build again.
- "Towers of Babble was not found" is gone, because it can no longer happen.
