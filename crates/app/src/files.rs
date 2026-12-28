//! Where the app's files are. They are all in one folder that the user can see, so the program can
//! be moved or deleted together with them. The game's word files are looked for in `game-data`.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Files {
    /// The folder everything below is in.
    pub home: PathBuf,
    /// A folder with word files, given on the command line. No other is tried then.
    pub words: Option<PathBuf>,
    pub settings: PathBuf,
    pub log: PathBuf,
    /// The folder for saved screenshots.
    pub captures: PathBuf,
}

impl Files {
    /// Everything is next to the `.exe`, or in the repo's root folder under `cargo run`.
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
        // Explorer does not understand `..` in a folder's name.
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        Self::in_folder(folder, std::env::args_os().nth(1).map(PathBuf::from))
    }

    fn in_folder(home: PathBuf, words: Option<PathBuf>) -> Self {
        Self {
            words,
            settings: home.join("settings.json"),
            log: home.join("tobcombos.log"),
            captures: home.join("captures"),
            home,
        }
    }
}

/// Shows a folder in Explorer. It is created first if it does not exist yet.
pub fn open_folder(folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|error| write_problem(&error))
        .and_then(|()| {
            let started = Command::new("explorer.exe").arg(folder).spawn();
            started.map(drop).map_err(|error| error.to_string())
        })
        .map_err(|reason| format!("The folder could not be opened: {reason}"))
}

/// Why something could not be written, with what to do about it.
pub fn write_problem(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            "Windows does not allow writing to the app's folder. Move the app to another folder, \
             such as Documents."
                .to_owned()
        }
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_in_one_folder() {
        let home = Path::new("app");
        let files = Files::in_folder(home.to_owned(), Some("game".into()));
        assert_eq!(files.words.as_deref(), Some(Path::new("game")));
        for file in [&files.settings, &files.log, &files.captures] {
            assert_eq!(file.parent(), Some(home));
        }
    }

    #[test]
    fn a_protected_folder_is_explained() {
        let text = write_problem(&io::ErrorKind::PermissionDenied.into());
        assert!(text.contains("Move the app"), "{text}");
    }
}
