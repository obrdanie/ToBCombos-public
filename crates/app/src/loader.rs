//! Finds and loads the word data on a background thread.

use std::io::Read;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use flate2::read::ZlibDecoder;
use tob_core::{LoadError, WordList};

use crate::log;
use crate::words::Places;

pub type LoadResult = Result<WordList, LoadFailure>;

/// Why there are no words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadFailure {
    /// The game's files were found, but could not be used. The text is for the user.
    Unusable(String),
}

/// The game's word files as they were when this version was made, for PCs without the game. The
/// large one is packed by `build.rs`.
const UNITS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/units.json.zlib"));
const BLACKLIST: &str = include_str!("../../../words/blacklist.txt");
const CURSED: &str = include_str!("../../../words/cursed_words.txt");

/// A load in progress.
pub struct Loader(Receiver<LoadResult>);

impl Loader {
    /// Starts loading. `on_done` runs on the loading thread once the result can be polled.
    pub fn start(places: Places, on_done: impl FnOnce() + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        let spawned = thread::Builder::new()
            .name("word-loader".to_owned())
            .spawn(move || {
                // The receiver is only gone if the app is closing, so nobody needs the result.
                let _ = sender.send(load(&places));
                on_done();
            });
        // If the thread did not start, the sender is dropped and `poll` reports the failure.
        drop(spawned);
        Self(receiver)
    }

    /// The result, once there is one. Call until it returns `Some`.
    pub fn poll(&self) -> Option<LoadResult> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(LoadFailure::Unusable(
                "The loading thread stopped unexpectedly.".to_owned(),
            ))),
        }
    }
}

fn load(places: &Places) -> LoadResult {
    let Some(folder) = places.find() else {
        let result = built_in();
        log::write(match &result {
            Ok(_) => "The game's word files were not found. Using the built-in words.",
            Err(_) => "The built-in words could not be read.",
        });
        return result;
    };
    let result = match WordList::load(&folder) {
        Ok(list) if list.words().is_empty() => Err(changed("units.json has no words in it.")),
        Ok(list) => Ok(list),
        Err(error @ LoadError::Parse { .. }) => Err(changed(&format!("{error}."))),
        Err(error) => Err(LoadFailure::Unusable(format!("{error}."))),
    };
    match &result {
        Ok(list) => log::write(&format!(
            "Loaded {} words from {}.",
            list.words().len(),
            folder.display()
        )),
        Err(failure) => log::write(&format!("Loading failed: {failure:?}")),
    }
    result
}

fn built_in() -> LoadResult {
    let mut units = String::new();
    ZlibDecoder::new(UNITS)
        .read_to_string(&mut units)
        .map_err(|error| error.to_string())
        .and_then(|_| {
            WordList::from_texts(&units, BLACKLIST, CURSED).map_err(|error| error.to_string())
        })
        .map_err(|error| LoadFailure::Unusable(format!("The built-in words are damaged: {error}.")))
}

fn changed(what: &str) -> LoadFailure {
    LoadFailure::Unusable(format!(
        "A game update may have changed the word files, so check for a newer version of \
         ToBCombos.\n\n{what}"
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::state::tests::LIST;

    #[test]
    fn a_missing_folder_is_reported_with_the_file_name() {
        let places = Places {
            only: Some("no-such-folder".into()),
            ..Places::default()
        };
        let (done, wait) = channel();
        let loader = Loader::start(places, move || {
            let _ = done.send(());
        });
        wait.recv().unwrap();
        let Err(LoadFailure::Unusable(error)) = loader.poll().unwrap() else {
            panic!("should be unusable");
        };
        assert!(error.contains("blacklist.txt"), "{error}");
    }

    #[test]
    fn without_the_game_the_built_in_words_are_the_same() {
        let list = load(&Places::default()).unwrap();
        assert!(list.words() == LIST.words());
    }

    #[test]
    fn a_changed_format_is_explained() {
        let folder = std::env::temp_dir().join(format!("tob-format-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for file in ["blacklist.txt", "cursed_words.txt"] {
            fs::write(folder.join(file), "").unwrap();
        }
        let places = Places {
            home: folder.clone(),
            ..Places::default()
        };
        let renamed_kind = r#"{"units":[{"word":"cat","kind":"NEW","budget":1,"scrabble":5}]}"#;
        for units in ["", "[]", r#"{"words":[]}"#, r#"{"units":[]}"#, renamed_kind] {
            fs::write(folder.join("units.json"), units).unwrap();
            let Err(LoadFailure::Unusable(text)) = load(&places) else {
                panic!("{units:?} should be unusable");
            };
            assert!(text.contains("game update"), "{text}");
            assert!(text.contains("units.json"), "{text}");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_dead_thread_is_an_error_not_an_endless_wait() {
        let (sender, receiver) = channel();
        drop(sender);
        assert!(Loader(receiver).poll().unwrap().is_err());
    }
}
