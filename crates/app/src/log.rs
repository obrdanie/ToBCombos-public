//! A small log file, for finding out what went wrong. It never contains pictures or letters.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use windows::Win32::System::SystemInformation::GetLocalTime;

/// At this size the log becomes the old log, replacing the one before. So the two together never
/// take more than about twice this.
const MAX_SIZE: u64 = 256 * 1024;

static LOG: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// Logs to `file` from now on, including crashes, which nobody would see without a console.
pub fn start(file: PathBuf) {
    if LOG.set(Mutex::new(file)).is_err() {
        return;
    }
    write(&format!("ToBCombos {} started.", env!("CARGO_PKG_VERSION")));
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&format!("Crashed: {info}"));
        usual(info);
    }));
}

/// Adds a line. Does nothing before [`start`], and problems with the log itself are ignored.
pub fn write(message: &str) {
    if let Some(file) = LOG.get() {
        // The lock keeps lines from different threads apart.
        let file = file.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = append(&file, &format!("{} {message}", now()));
    }
}

fn append(file: &Path, line: &str) -> io::Result<()> {
    if fs::metadata(file).is_ok_and(|data| data.len() >= MAX_SIZE) {
        fs::rename(file, file.with_extension("old.log"))?;
    }
    let mut file = File::options().create(true).append(true).open(file)?;
    writeln!(file, "{line}")
}

fn now() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_stays_small() {
        let folder = std::env::temp_dir().join(format!("tob-log-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("tobcombos.log");
        let line = "x".repeat(10_000);
        for _ in 0..100 {
            append(&file, &line).unwrap();
        }
        append(&file, "last").unwrap();
        assert!(fs::read_to_string(&file).unwrap().ends_with("last\n"));
        let sizes: Vec<u64> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().metadata().unwrap().len())
            .collect();
        assert_eq!(sizes.len(), 2);
        assert!(sizes.iter().all(|&size| size < MAX_SIZE + 20_000));
        fs::remove_dir_all(folder).unwrap();
    }
}
