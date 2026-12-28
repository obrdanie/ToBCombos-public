//! Copies the list of mods that match a building out of the installed game, for this repo's
//! `game-data` folder. Run it after a game update. It only reads the game's file.
//!
//! `cargo run -p tob-core --example copy_mod_matches -- "<path to TowersOfBabble_Data>"`

use std::path::Path;
use std::process::ExitCode;
use std::{env, fs};

/// The list's name inside the game's file.
const NAME: &[u8] = b"semantic_pairs";
/// Fewer buildings than this cannot be the whole list, which had 12,122 on 2026-12-27.
const FEWEST: usize = 5_000;

fn main() -> ExitCode {
    let Some(folder) = env::args_os().nth(1) else {
        eprintln!("usage: copy_mod_matches <path to TowersOfBabble_Data>");
        return ExitCode::FAILURE;
    };
    match copy(Path::new(&folder)) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}\nNothing was changed.");
            ExitCode::FAILURE
        }
    }
}

fn copy(folder: &Path) -> Result<String, String> {
    let source = folder.join("resources.assets");
    let assets = fs::read(&source)
        .map_err(|error| format!("could not read {}: {error}", source.display()))?;
    let text = find(&assets)?;
    let buildings = check(text, FEWEST)?;

    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game-data/mod_matches.txt");
    if fs::read(&target).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(format!(
            "mod_matches.txt is already the same as in the game, with {buildings} words."
        ));
    }
    fs::write(&target, text)
        .map_err(|error| format!("could not write {}: {error}", target.display()))?;
    Ok(format!("Wrote mod_matches.txt, with {buildings} words."))
}

/// Finds the list in a Unity file. Unity stores a text as its name and then its contents, each with
/// its length in front and filled up to a multiple of 4 bytes.
fn find(assets: &[u8]) -> Result<&str, String> {
    let mut start = (NAME.len() as u32).to_le_bytes().to_vec();
    start.extend(NAME);
    start.resize(start.len().next_multiple_of(4), 0);

    let mut places = assets.windows(start.len()).enumerate();
    let mut next = || places.find(|(_, bytes)| *bytes == start).map(|(at, _)| at);
    let at = next().ok_or_else(|| changed("it has no text named semantic_pairs"))?;
    if next().is_some() {
        return Err(changed("it has more than one text named semantic_pairs"));
    }
    let (length, rest) = assets[at + start.len()..]
        .split_first_chunk()
        .ok_or_else(|| changed("it ends too early"))?;
    let text = rest
        .get(..u32::from_le_bytes(*length) as usize)
        .ok_or_else(|| changed("semantic_pairs is longer than the file"))?;
    str::from_utf8(text).map_err(|_| changed("semantic_pairs is not text"))
}

/// Checks that each line is a word, a tab, and its mods with single spaces between them. Returns
/// how many lines there are.
fn check(text: &str, fewest: usize) -> Result<usize, String> {
    let is_word = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase());
    for (index, line) in text.lines().enumerate() {
        let good = line
            .split_once('\t')
            .is_some_and(|(word, mods)| is_word(word) && mods.split(' ').all(is_word));
        if !good {
            let what = format!("line {} of semantic_pairs is {line:?}", index + 1);
            return Err(changed(&what));
        }
    }
    match text.lines().count() {
        count if count < fewest => Err(changed(&format!("semantic_pairs has only {count} lines"))),
        count => Ok(count),
    }
}

fn changed(what: &str) -> String {
    format!("the format of the game's resources.assets has changed: {what}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with one text in it, between other things.
    fn assets(text: &str) -> Vec<u8> {
        let mut file = b"\0\x01other\0\x0e\0\0\0semantic_pairs\0\0".to_vec();
        file.extend((text.len() as u32).to_le_bytes());
        file.extend(text.as_bytes());
        file.extend(b"\0\0\x0d\0\0\0semantic_axes");
        file
    }

    #[test]
    fn the_list_is_found_unchanged() {
        let text = "castle\twhite bouncy\r\ncat\tfat\r\n";
        let file = assets(text);
        assert_eq!(find(&file), Ok(text));
        assert_eq!(check(text, 2), Ok(2));
    }

    #[test]
    fn a_changed_format_is_explained() {
        let good = assets("cat\tfat\r\n");
        let cut = &good[..good.len() - 25];
        let twice = [&good[..], &good].concat();
        for file in [&b"nothing"[..], cut, &twice, &good[..30]] {
            let error = find(file).unwrap_err();
            assert!(error.contains("has changed"), "{error}");
        }
        for text in ["", "cat", "cat\t", "cat\tfat  big", "cat\tFat", "\tfat"] {
            let error = check(text, 1).unwrap_err();
            assert!(error.contains("has changed"), "{error}");
        }
    }
}
