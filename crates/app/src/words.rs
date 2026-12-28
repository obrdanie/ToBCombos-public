//! Finds the game's word files on this PC.

use std::path::{Path, PathBuf};

use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

const FILES: [&str; 3] = ["units.json", "blacklist.txt", "cursed_words.txt"];
/// Where the word files are inside this repo, which is the app's own folder under `cargo run`.
const INSIDE_REPO: &str = "game-data";
/// Where the word files are inside the game's folder.
const INSIDE_GAME: &str = r"TowersOfBabble_Data\StreamingAssets";
/// Where the game is inside a Steam library.
const INSIDE_LIBRARY: &str = r"steamapps\common\Towers of Babble";

/// Where to look for the word files, in this order.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// The only place to look, if set.
    pub only: Option<PathBuf>,
    /// Chosen by the user.
    pub chosen: Option<PathBuf>,
    /// The app's own folder.
    pub home: PathBuf,
    /// Whether to look in Steam's libraries last.
    pub steam: bool,
}

impl Places {
    /// The first folder that has all the word files. A folder given on the command line is
    /// always returned, so that the user hears what is wrong with it.
    pub fn find(&self) -> Option<PathBuf> {
        if let Some(only) = &self.only {
            return Some(in_or_below(only).unwrap_or_else(|| only.clone()));
        }
        let near = self.chosen.iter().chain([&self.home]);
        near.filter_map(|folder| in_or_below(folder))
            .next()
            .or_else(|| self.steam.then(in_steam).flatten())
    }
}

/// The folder with the word files, if it is `folder` itself or in the usual place below it. So
/// choosing the game's own folder works too.
pub fn in_or_below(folder: &Path) -> Option<PathBuf> {
    [
        "",
        INSIDE_REPO,
        INSIDE_GAME,
        "StreamingAssets",
        INSIDE_LIBRARY,
    ]
    .iter()
    .map(|inside| match *inside {
        "" => folder.to_owned(),
        INSIDE_LIBRARY => folder.join(INSIDE_LIBRARY).join(INSIDE_GAME),
        inside => folder.join(inside),
    })
    .find(|folder| FILES.iter().all(|file| folder.join(file).is_file()))
}

fn in_steam() -> Option<PathBuf> {
    let per_user = CURRENT_USER
        .open(r"Software\Valve\Steam")
        .and_then(|key| key.get_string("SteamPath"));
    let per_pc = LOCAL_MACHINE
        .open(r"SOFTWARE\WOW6432Node\Valve\Steam")
        .and_then(|key| key.get_string("InstallPath"));
    [per_user, per_pc]
        .into_iter()
        .flatten()
        .find_map(|steam| in_libraries(Path::new(&steam)))
}

/// Looks in Steam's own folder and in every library it lists.
fn in_libraries(steam: &Path) -> Option<PathBuf> {
    let list = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf"));
    let mut libraries = vec![steam.to_owned()];
    libraries.extend(library_folders(&list.unwrap_or_default()));
    libraries.iter().find_map(|library| in_or_below(library))
}

/// The folders in Steam's list of libraries, which has lines such as `"path"  "E:\\Games"`.
fn library_folders(list: &str) -> impl Iterator<Item = PathBuf> {
    list.lines().filter_map(|line| {
        let value = line.trim().strip_prefix("\"path\"")?.trim();
        let folder = value.strip_prefix('"')?.strip_suffix('"')?;
        Some(PathBuf::from(folder.replace(r"\\", r"\")))
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Makes empty word files in a folder.
    fn fill(folder: &Path) {
        fs::create_dir_all(folder).unwrap();
        for file in FILES {
            fs::write(folder.join(file), "").unwrap();
        }
    }

    #[test]
    fn places_are_tried_in_order() {
        let root = std::env::temp_dir().join(format!("tob-places-{}", std::process::id()));
        let (chosen, home) = (root.join("chosen"), root.join("home"));
        let mut places = Places {
            chosen: Some(chosen.clone()),
            home: home.clone(),
            ..Places::default()
        };
        assert_eq!(places.find(), None);
        fill(&home.join(INSIDE_REPO));
        assert_eq!(places.find(), Some(home.join(INSIDE_REPO)));
        fill(&home);
        assert_eq!(places.find(), Some(home));
        // The game's own folder counts as chosen, although the files are further down.
        fill(&chosen.join(INSIDE_GAME));
        assert_eq!(places.find(), Some(chosen.join(INSIDE_GAME)));
        places.only = Some("missing".into());
        assert_eq!(places.find(), Some("missing".into()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_game_is_found_in_a_second_steam_library() {
        let root = std::env::temp_dir().join(format!("tob-steam-{}", std::process::id()));
        let (steam, library) = (root.join("steam"), root.join("library"));
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        assert_eq!(in_libraries(&steam), None);

        let escaped = library.display().to_string().replace('\\', r"\\");
        let list = format!(
            "\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{escaped}\"\n\t\t\"label\"\t\t\"\"\n"
        );
        fs::write(steam.join(r"steamapps\libraryfolders.vdf"), list).unwrap();
        assert_eq!(in_libraries(&steam), None);
        let words = library.join(INSIDE_LIBRARY).join(INSIDE_GAME);
        fill(&words);
        assert_eq!(in_libraries(&steam), Some(words));
        fs::remove_dir_all(root).unwrap();
    }
}
