use std::path::PathBuf;
use std::{error, fmt, io};

/// Why the word data could not be loaded. Always names the file at fault.
#[derive(Debug)]
pub enum LoadError {
    /// The file is missing or unreadable.
    Read { path: PathBuf, source: io::Error },
    /// The file was read but is not in the expected format.
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(f, "could not read {}: {source}", path.display())
            }
            Self::Parse { path, source } => {
                write!(
                    f,
                    "{} is not in the expected format: {source}",
                    path.display()
                )
            }
        }
    }
}

impl error::Error for LoadError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
        }
    }
}
