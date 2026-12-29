<p align="center">
  <img src="crates/app/icon/icon.png" width="96" alt="ToBCombos icon: rows of letter tiles, longest first">
</p>

# ToBCombos

**See every word you can spell with your *Towers of Babble* hand.** Press one key while you play,
and ToBCombos reads your letters and lists the words, longest first.

<p align="center">
  <img src="docs/demo.gif" width="440" alt="Pressing Scan fills in the letters and lists the words. Pointing at a word picks out its letters in the hand. The word trap is looked up and played. My board then lists it with a matching mod, sink.">
</p>

## Get started

You need Windows 11. Windows 10 is untested. To read your letters from the screen, you also need
*Towers of Babble* running. Without the game, you can type letters yourself.

1. Open the [Releases page](https://github.com/obrdanie/ToBCombos-public/releases) and download
   the newest `ToBCombos` zip file, such as `ToBCombos-1.1.0.zip`.
2. Right-click it, choose **Extract All**, and pick a place for it, for example `Documents`. The app
   keeps its files in the extracted `ToBCombos` folder.
3. Open that folder and double-click `tobcombos.exe`. There is nothing to install.
4. Start the game and enter a level. When you can see your letters, press **F8**.

That's it. Your words appear in the ToBCombos window. Press F8 again whenever your letters change.

> **Did Windows say "Windows protected your PC"?** Windows shows this for small apps that are not
> signed by a registered company. If you downloaded the app from the page above and want to run it,
> click **More info**, then **Run anyway**.

## Using it

- **Scan** does the same as F8. To use another key, open the **•••** menu, click
  **Change scan key** and press the one you want.
- **Your hand** can also be typed in, without the game running.
- **Point at a word** to see which of your letters it uses.
- **Effect**, in the list, is what a word does, such as *splash*, or what a harvester gathers, such as
  *ore*. **+1** means that it does one more thing.
- **Click a word** to see everything it does and its stats. Click one of the effects there to list the
  words in your hand that have it. Click it again to go back.
- **Played it**, next to a word's stats, takes its letters out of your hand, so you see what you can
  still make, and adds the word to **My board**. For a mod, click the building you put it on, or **Skip**.
  **Undo** takes all of it back. This changes nothing in the game, and the next scan reads your hand again.
- **Combos** lists sets of words that together use up your letters. Those that leave the fewest letters
  come first, then those with the **Fewest words** or the **Longest words**, as you choose. A long hand
  is searched for up to 5 seconds, and the list says if there may be better ones.
- **+2** after a word in a combo means that two more words have the same letters. Click the word to see
  them and its stats. **Combos**, next to the stats, lists only combos with that word.
- **One more letter**, called **+1 letter** in a narrow window, shows how many words each extra letter would add, and the longest of them.
- **Look up** searches all words of the game and leaves your hand as it is. It says whether what you type
  is a playable word, and lists the words that start with it or contain it. Under each word you see which
  letters your hand still needs. Leave the box empty to list every word that passes the filters, such as
  all ore harvesters.
- **My board** lists what you have built, with the mods on each building. The app cannot see the board in
  the game, so the list has only what you noted. **Add to board**, in Look up, adds a word without using
  your hand, such as a piece from the Inventory. Click a mod to put it on another building or remove it.
  **Remove** is for a building you sold, and **Clear board** for a new level. Both can be undone. The list
  is kept when you scan again or close the app.
- **Matches in your hand**, under a building on **My board**, are the matching mods you can spell with your
  whole hand, without those already noted on it. Point at one to see its letters. The other way round,
  click a mod in a list of words to see which of your buildings it matches.
- **Matching mods**, in the stats of a tower or harvester, are mods that fit its meaning, such as *bouncy*
  for *castle*. The game gives a bonus for that. Mods that are **spelled along with** the building need only
  the letters left after it, one mod at a time. Others can be spelled **only if it is already built**. Point
  at one to see its letters in your hand and what it does. The list is the game's own, but short: other mods
  may also give a bonus.
- **Sort** the list by length, A–Z, Scrabble score, damage, damage per second, range, health or harvest
  rate. Damage per second, shown as **Damage/s**, leaves out crits and other abilities.
- **Tower, Harvester and Mod** show or hide each kind of word.
- **Filters** has the rest. Filters also apply to combos and to one more letter. Scroll down in it to see them all. In a wide window it is always open, at
  the side.
- **Clear filters**, at the top of the filters, sets them all back to their defaults, including Tower,
  Harvester and Mod.
- **Effect** can be several at once. Words with any of them are listed.
- **Harvests** can also be several at once. A harvester must gather all of them to be listed.
- **Min and Max length** and **Min and Max score** keep words within a range. Score is the Scrabble score.
- **Hide cursed** leaves cursed words out, and **Only cursed** shows nothing else.
- **Repeated letters, First letter and Last letter** help on levels that limit your words. Y counts as a
  consonant. **Quest pattern** finds palindromes and other words that quests ask for.
- **Always on top**, in the **•••** menu, keeps the list visible over the game. The menu can also save a
  screenshot of the game.

<p align="center">
  <img src="docs/word-details.png" width="440" alt="The ToBCombos window, with the word overhang selected, its letters picked out in the hand, and its stats at the bottom">
</p>

Sometimes a letter is hard to read. It then shows as a highlighted **?**, with buttons for the
likeliest letters. Click the right one.

## If something goes wrong

| What you see | What to do |
|---|---|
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

## Good to know

- This is an unofficial fan project, not connected to the game's developer. The game has online
  leaderboards, so check what the developer says about helper tools.
- To remove the app, delete its folder. Everything it saves is in there.
- The words and their stats come from your installed game, so they stay current. Without it, the app
  uses a built-in copy, which can be older than the latest game update. The matching mods always come from
  a built-in copy.

## Known limits

- Letters in the second row of the rack, and letters under a tooltip, have had little testing.
- With HDR, or display scaling other than 100%, reading the letters is untested.
- In a small game window, a Q is sometimes shown as a **?**.

---

## For developers

<details>
<summary>Build it yourself, run the tests, and find your way around</summary>

### Run from source

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

`cargo run --release -p tob-app`

The game's word files are found through Steam. To use other copies, give their folder:
`cargo run --release -p tob-app -- "<path to StreamingAssets>"`

The app looks for `units.json`, `blacklist.txt` and `cursed_words.txt` in the folder you chose, then in
its own folder, then in Steam's libraries. If they are nowhere, it uses the copy that was
built in. Under `cargo run`, it uses the ones in this repo's
[game-data](game-data) folder.

### After a game update

Copy those three files from `TowersOfBabble_Data\StreamingAssets` in the game's folder over the ones in
this repo's [game-data](game-data) folder, commit them and build again. The build packs them into the `.exe`. They are the
work of the game's developer, not of this project.

The matching mods are in `mod_matches.txt` in the same folder. The game keeps them inside a larger file, so
a tool copies them out. It only reads the game's file, and stops if the format has changed:

`cargo run -p tob-core --example copy_mod_matches -- "<path to TowersOfBabble_Data>"`

### Build an `.exe` to share

`powershell -ExecutionPolicy Bypass -File build-release.ps1`

This makes `dist\tobcombos.exe`. Unlike a plain `cargo build --release`, it has the Visual C++ runtime
built in, and leaves out your PC's folder names, which include your user name.

It also makes `dist\THIRD-PARTY-NOTICES.txt`, with the licenses of the libraries and fonts in the
`.exe`. Put both files in the zip.

### Tests

`cargo test --workspace`

The letter recognition tests need pictures of the game, which are not included. Without them,
those tests print `SKIPPED` and check nothing.

### The icon

`cargo run -p tob-app --example build_icon` draws it again.

</details>

---

## License

The code is licensed under either the [MIT license](LICENSE-MIT) or the
[Apache License 2.0](LICENSE-APACHE), at your option (`MIT OR Apache-2.0`).

This does not cover material from *Towers of Babble*, which belongs to the game's developer:

- the files `units.json`, `blacklist.txt`, `cursed_words.txt` and `mod_matches.txt` in
  [game-data](game-data), including the copy built into the `.exe`
- the letter shapes in [templates.png](crates/vision/templates.png), which come from pictures of the game

Unless you say otherwise, any contribution you submit to this project is licensed under both licenses
above, with no other terms.
