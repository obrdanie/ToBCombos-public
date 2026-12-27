//! Where the app's files are. They are all in one folder that the user can see, so the program can
//! be moved or deleted together with them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub struct Files {
    /// The folder with the game's word files.
    pub words: PathBuf,
    pub settings: PathBuf,
    /// The folder for saved screenshots.
    pub captures: PathBuf,
}

impl Files {
    /// Everything is next to the `.exe`, or in the repo's root folder under `cargo run`. The word
    /// files can be in another folder, given on the command line.
    pub fn find() -> Self {
        // Cargo sets this when it runs the program. Reading it now, not when building, keeps this
        // PC's paths out of the `.exe`.
        let folder = match std::env::var_os("CARGO_MANIFEST_DIR") {
            Some(package) => Path::new(&package).join("../.."),
            None => std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_owned))
                .unwrap_or_default(),
        };
        Self::in_folder(&folder, std::env::args_os().nth(1))
    }

    fn in_folder(folder: &Path, words: Option<OsString>) -> Self {
        Self {
            words: words.map_or_else(|| folder.to_owned(), PathBuf::from),
            settings: folder.join("settings.json"),
            captures: folder.join("captures"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_word_files_can_be_elsewhere() {
        let folder = Path::new("app");
        let files = Files::in_folder(folder, None);
        assert_eq!(files.words, folder);
        assert_eq!(files.settings, folder.join("settings.json"));
        assert_eq!(files.captures, folder.join("captures"));

        let files = Files::in_folder(folder, Some("game".into()));
        assert_eq!(files.words, Path::new("game"));
        assert_eq!(files.settings, folder.join("settings.json"));
    }
}
