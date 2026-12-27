//! Choices that are kept between runs, in a small JSON file.

use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Such as `Ctrl+F9`. `None` for the usual key.
    pub scan_key: Option<String>,
}

impl Settings {
    /// Where the file belongs, or `None` if Windows does not say.
    pub fn file() -> Option<PathBuf> {
        let folder = std::env::var_os("APPDATA")?;
        Some(Path::new(&folder).join("ToBCombos").join("settings.json"))
    }

    /// A missing or damaged file gives the defaults.
    pub fn load(file: &Path) -> Self {
        let text = fs::read(file).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_vec_pretty(self)?)
    }
}
