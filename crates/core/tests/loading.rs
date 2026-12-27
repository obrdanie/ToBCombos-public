//! Loader behaviour on small, made-up data folders.

use std::fs;
use std::path::{Path, PathBuf};

use tob_core::{LoadError, WordList};

/// Writes a data folder for one test. `None` leaves that file out.
fn folder(
    name: &str,
    units: Option<&str>,
    blacklist: Option<&str>,
    cursed: Option<&str>,
) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in [
        ("units.json", units),
        ("blacklist.txt", blacklist),
        ("cursed_words.txt", cursed),
    ] {
        if let Some(text) = text {
            fs::write(dir.join(file), text).unwrap();
        }
    }
    dir
}

fn units(words: &[&str]) -> String {
    let entries: Vec<_> = words
        .iter()
        .map(|w| format!(r#"{{"word":"{w}","kind":"TOWER","budget":1.0,"scrabble":5}}"#))
        .collect();
    // The unknown FACTORY kind in `defaults` must not matter.
    format!(
        r#"{{"units":[{}],"defaults":[{{"kind":"FACTORY"}}]}}"#,
        entries.join(",")
    )
}

#[test]
fn filters_and_labels_ignoring_case() {
    let long_15 = "a".repeat(15);
    let long_16 = "a".repeat(16);
    let data = units(&["to", "Cat", "dog", "it's", &long_15, &long_16]);
    let dir = folder(
        "filters",
        Some(&data),
        Some("DOG\r\n\r\n"),
        Some("CAT\nnotaword\n"),
    );

    let list = WordList::load(&dir).unwrap();
    let words: Vec<_> = list
        .words()
        .iter()
        .map(|w| (w.unit.word.as_str(), w.cursed))
        .collect();
    assert_eq!(words, [(long_15.as_str(), false), ("cat", true)]);
}

#[test]
fn missing_file_is_named() {
    let data = units(&["cat"]);
    let cases = [
        ("units.json", folder("no-units", None, Some(""), Some(""))),
        (
            "blacklist.txt",
            folder("no-blacklist", Some(&data), None, Some("")),
        ),
        (
            "cursed_words.txt",
            folder("no-cursed", Some(&data), Some(""), None),
        ),
    ];
    for (file, dir) in cases {
        let error = WordList::load(&dir).unwrap_err();
        assert!(matches!(error, LoadError::Read { .. }), "{error:?}");
        assert!(error.to_string().contains(file), "{error}");
    }
}

#[test]
fn malformed_json_is_an_error() {
    let cases = [
        ("truncated", r#"{"units":[{"word":"cat""#),
        ("no-units-key", r#"{"defaults":[]}"#),
        ("missing-field", r#"{"units":[{"word":"cat"}]}"#),
        ("empty-file", ""),
    ];
    for (name, json) in cases {
        let dir = folder(name, Some(json), Some(""), Some(""));
        let error = WordList::load(&dir).unwrap_err();
        assert!(
            matches!(error, LoadError::Parse { .. }),
            "{name}: {error:?}"
        );
        assert!(error.to_string().contains("units.json"), "{error}");
    }
}
