//! Choices that are kept between runs, in a small JSON file.

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::files::write_problem;
use crate::log;
use crate::query::{Filters, Sort};
use tob_core::ComboOrder;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Such as `Ctrl+F9`. `None` for the usual key.
    pub scan_key: Option<String>,
    pub always_on_top: bool,
    pub sort: Sort,
    pub combo_order: ComboOrder,
    pub filters: Filters,
    /// The folder the user chose for the game's word files.
    pub words_folder: Option<PathBuf>,
    pub window: Option<Window>,
    pub board: Board,
}

/// Where the window was, in egui's points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The settings file and what is in it.
#[derive(Default)]
pub struct Store {
    /// `None` in tests.
    file: Option<PathBuf>,
    saved: Settings,
    error: Option<String>,
}

impl Store {
    /// Reads `file`, or creates it so that the user can find it. A damaged file gives the
    /// defaults, and is kept under another name.
    pub fn open(file: PathBuf) -> Self {
        let mut store = Self::default();
        match read(&file) {
            Ok(settings) => store.saved = settings,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    log::write(&format!("settings.json was not used: {error}"));
                    let _ = fs::rename(&file, file.with_extension("damaged.json"));
                }
                store.error = write(&file, &store.saved).err().map(explain);
            }
        }
        store.file = Some(file);
        store
    }

    pub fn saved(&self) -> &Settings {
        &self.saved
    }

    /// Why the settings could not be saved.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Writes the settings if they changed.
    pub fn save(&mut self, settings: Settings) {
        if settings == self.saved {
            return;
        }
        if let Some(file) = &self.file {
            self.error = write(file, &settings).err().map(explain);
        }
        self.saved = settings;
    }
}

fn explain(error: io::Error) -> String {
    let text = format!("Settings were not saved: {}", write_problem(&error));
    log::write(&text);
    text
}

fn read(file: &Path) -> io::Result<Settings> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

fn write(file: &Path, settings: &Settings) -> io::Result<()> {
    fs::write(file, serde_json::to_vec_pretty(settings)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Building;
    use crate::query::{LetterRule, Pattern, RepeatRule};
    use tob_core::{Effect, Resource};

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("tob-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn every_setting_is_kept_for_next_time() {
        let folder = folder("settings");
        let file = folder.join("settings.json");
        let mut store = Store::open(file.clone());
        assert!(file.exists());
        assert_eq!(*store.saved(), Settings::default());

        let settings = Settings {
            scan_key: Some("Ctrl+F9".to_owned()),
            always_on_top: true,
            sort: Sort::DamagePerSecond,
            combo_order: ComboOrder::LongestWords,
            filters: Filters {
                min_len: 5,
                max_len: 9,
                max_scrabble: 20,
                must_include: "QU".to_owned(),
                repeats: RepeatRule::NoRepeats,
                starts_with: "re".to_owned(),
                ends_with: "s".to_owned(),
                first_letter: LetterRule::Vowel,
                last_letter: LetterRule::Consonant,
                pattern: Pattern::SameEnds,
                effects: Effect::ALL.to_vec(),
                resources: Resource::ALL.to_vec(),
                ..Filters::default()
            },
            words_folder: Some("some folder".into()),
            window: Some(Window {
                x: -5.0,
                y: 20.0,
                width: 500.0,
                height: 700.0,
            }),
            board: Board {
                buildings: ["dense", "bouncy"]
                    .map(|name| Building {
                        word: "ere".to_owned(),
                        harvester: name == "bouncy",
                        mods: vec![name.to_owned()],
                    })
                    .to_vec(),
                not_placed: vec!["dense".to_owned()],
            },
        };
        store.save(settings.clone());
        assert_eq!(store.error(), None);
        assert_eq!(*Store::open(file).saved(), settings);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_file_gives_the_defaults_and_is_kept() {
        let folder = folder("damaged");
        let file = folder.join("settings.json");
        for damaged in ["", "{", "[1, 2]", r#"{"sort": "no such sort"}"#] {
            fs::write(&file, damaged).unwrap();
            assert_eq!(*Store::open(file.clone()).saved(), Settings::default());
            let kept = fs::read_to_string(folder.join("settings.damaged.json")).unwrap();
            assert_eq!(kept, damaged);
            assert!(read(&file).is_ok());
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_from_an_older_version_keeps_its_choices() {
        let folder = folder("older");
        let file = folder.join("settings.json");
        // Everything that version 1.0.0 saved before Phase 7.
        let old = r#"{"scan_key": "F7", "always_on_top": false, "sort": "damage", "filters": {
            "kinds": {"tower": true, "harvester": true, "mods": false}, "min_len": 6,
            "hide_cursed": true, "must_include": "a", "repeats": "no_repeats",
            "min_scrabble": 2}, "words_folder": null, "window": null}"#;
        fs::write(&file, old).unwrap();
        let store = Store::open(file.clone());
        assert_eq!(store.saved().sort, Sort::Damage);
        assert_eq!(store.saved().combo_order, ComboOrder::FewestWords);
        assert_eq!(store.saved().filters.repeats, RepeatRule::NoRepeats);
        assert!(!store.saved().filters.kinds.mods);
        assert!(store.saved().filters.effects.is_empty());
        assert_eq!(store.saved().filters.pattern, Pattern::Any);
        assert_eq!(store.saved().filters.max_len, Filters::default().max_len);
        assert_eq!(
            store.saved().filters.max_scrabble,
            Filters::default().max_scrabble
        );
        assert!(store.saved().board.is_empty());

        fs::write(&file, r#"{"scan_key": "F7", "filters": {"min_len": 6}}"#).unwrap();
        let store = Store::open(file);
        assert_eq!(store.saved().scan_key.as_deref(), Some("F7"));
        assert_eq!(store.saved().filters.min_len, 6);
        assert!(store.saved().filters.kinds.tower);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_reported() {
        let store = Store::open("no-such-folder/settings.json".into());
        assert!(store.error().unwrap().contains("not saved"));
    }
}
