<p align="center">
  <img src="crates/app/icon/icon.png" width="96" alt="ToBCombos icon: rows of letter tiles, longest first">
</p>

# ToBCombos

**See every word you can spell with your *Towers of Babble* hand.** Press one key while you play,
and ToBCombos reads your letters and lists the words, longest first.

<p align="center">
  <img src="docs/demo.gif" width="440" alt="Pressing Scan fills in the letters and lists the words. Clicking a word shows its stats. Clicking Score sorts by score.">
</p>

## Get started

You need Windows 11, and *Towers of Babble* installed through Steam. Windows 10 is untested.

1. Open the [Releases page](https://github.com/obrdanie/ToBCombos-public/releases) and download
   `tobcombos.exe`.
2. Put it in a folder of its own, for example `Documents\ToBCombos`. The app keeps its files there.
3. Double-click it. There is nothing to install.
4. Start the game and enter a level. When you can see your letters, press **F8**.

That's it. Your words appear in the ToBCombos window. Press F8 again whenever your letters change.

> **Did Windows say "Windows protected your PC"?** Windows shows this for small apps that are not
> signed by a registered company. If you downloaded the app from the page above and want to run it,
> click **More info**, then **Run anyway**.

## Using it

- **Scan** does the same as F8. To use another key, click **Change key** and press the one you want.
- **Letters** can also be typed in by hand, without the game running.
- **Click a word** to see its stats, such as damage, range and health.
- **Sort** the list by length, Scrabble score or damage.
- **Tower, Harvester and Mod** show or hide each kind of word.
- **Level rules** help on levels that limit your words, such as "no repeated letter".
- **Always on top**, at the bottom right, keeps the list visible over the game.

<p align="center">
  <img src="docs/word-details.png" width="440" alt="The ToBCombos window, with the word hangover selected and its stats at the bottom">
</p>

Sometimes a letter is hard to read. It then shows as a highlighted **?**, with buttons for the
likeliest letters. Click the right one.

## If something goes wrong

| What you see | What to do |
|---|---|
| **Towers of Babble was not found** | In Steam, right-click the game and choose **Manage > Browse local files** to see where it is. Then click **Choose the game's folder…** in ToBCombos and pick that folder. |
| **Game not running** | Start the game first. |
| **The game is minimized** | Bring the game's window back. It can be behind other windows, but not minimized. |
| **No rack on screen** | Your letters must be visible, so close any menu covering them and scan again. |
| **F8 cannot be used** | Another program uses that key. Click **Change key** and pick another. |
| **Windows does not allow writing to the app's folder** | Move `tobcombos.exe` to another folder, such as Documents. |
| **The word list could not be loaded** | A game update may have changed its files. Look for a newer version of ToBCombos. |
| A wrong or missing letter | Wait until the tiles stop moving and scan again. You can also correct the letters by typing. |

Still stuck? [Open an issue](https://github.com/obrdanie/ToBCombos-public/issues) and describe what
happened. The file `tobcombos.log`, next to the app, often says why. It can contain folder names from
your PC, so read it before you share it.

## Is it safe?

- It only **looks** at the game, by taking one screenshot each time you scan. It never clicks, types or
  changes anything in the game.
- It never connects to the internet.
- It keeps everything in its own folder: your settings, a small log, and any screenshots you save. To
  remove the app, delete that folder.

**Before you use it:** this is an unofficial fan project, not connected to the game's developer. The
game has online leaderboards, so check what the developer says about helper tools.

## Known limits

- Letters in the second row of the rack, and letters under a tooltip, have had little testing.
- With HDR, or display scaling other than 100%, reading the letters is untested.
- In a small game window, a Q is sometimes shown as a **?**.

---

## For developers

<details>
<summary>Build it yourself, run the tests, and find your way around</summary>

### Run from source

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools, and your own copy of the game.

`cargo run --release -p tob-app`

The game's word files are found through Steam. To use other copies, give their folder:
`cargo run --release -p tob-app -- "<path to StreamingAssets>"`

The app looks for `units.json`, `blacklist.txt` and `cursed_words.txt` in the folder you chose, then in
its own folder, then in Steam's libraries. Under `cargo run`, its own folder is this repo's root folder.

### Build an `.exe` to share

`powershell -ExecutionPolicy Bypass -File build-release.ps1`

This makes `dist\tobcombos.exe`. Unlike a plain `cargo build --release`, it has the Visual C++ runtime
built in, and leaves out your PC's folder names, which include your user name. Do not share the game's
word files with it.

### Tests

`cargo test --workspace`

Many tests need the game's word files in this repo's root folder. They are in
`TowersOfBabble_Data\StreamingAssets` in the game's folder. They belong to the game, so they are not
included here, and Git ignores them.

The letter recognition tests need pictures of the game, which are not included either. Without them,
those tests print `SKIPPED` and check nothing.

### The icon

`cargo run -p tob-app --example build_icon` draws it again.

### More

[MASTER_PROMPT.md](MASTER_PROMPT.md) is the plan, and [PROGRESS.md](PROGRESS.md) records what was built,
decided and measured.

</details>
