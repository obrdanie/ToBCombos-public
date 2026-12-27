# ToBCombos

A Windows desktop app, written in Rust, that lists every word you can spell with your
*Towers of Babble* hand, longest first.

Press **Scan**, or F8 while playing (**Change key** picks another key). The app takes one screenshot of the game, reads your letters and
lists the words. It captures nothing in between. You can also type letters in yourself. Scanning is
new and still being tested with the real game.
It only looks at the screen. It never clicks, types or changes anything in the game.

This is an unofficial fan project, not connected to the game's developer. Before using it, check
the developer's position on helper tools, since the game has online leaderboards.

## Run it

You need [Rust](https://rustup.rs) and your own copy of the game.

1. Find the game's word files. In Steam, right-click the game, choose **Manage > Browse local
   files**, and open `TowersOfBabble_Data\StreamingAssets`.
2. Copy `units.json`, `blacklist.txt` and `cursed_words.txt` into this repo's root folder. They
   belong to the game, so they are not included here, and Git ignores them.
3. Run `cargo run --release -p tob-app`.

Instead of copying the files, you can also give the app their folder:
`cargo run --release -p tob-app -- "<path to StreamingAssets>"`

## Tests

`cargo test --workspace`

Many tests need the word files from step 2, and fail with a message without them. The letter
recognition tests need pictures of the game, which are not included. Without them, those tests
print `SKIPPED` and check nothing.

## More

[MASTER_PROMPT.md](MASTER_PROMPT.md) is the plan and [PROGRESS.md](PROGRESS.md) records what was
built, decided and measured.
