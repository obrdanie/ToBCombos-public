//! Loads the word data on a background thread.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use tob_core::WordList;

pub type LoadResult = Result<WordList, String>;

/// A load in progress.
pub struct Loader(Receiver<LoadResult>);

impl Loader {
    /// Starts loading. `on_done` runs on the loading thread once the result can be polled.
    pub fn start(folder: PathBuf, on_done: impl FnOnce() + Send + 'static) -> Self {
        let (sender, receiver) = channel();
        let spawned = thread::Builder::new()
            .name("word-loader".to_owned())
            .spawn(move || {
                // The receiver is only gone if the app is closing, so nobody needs the result.
                let _ = sender.send(WordList::load(&folder).map_err(|e| e.to_string()));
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
            Err(TryRecvError::Disconnected) => {
                Some(Err("the loading thread stopped unexpectedly".to_owned()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_folder_is_reported_with_the_file_name() {
        let (done, wait) = channel();
        let loader = Loader::start(PathBuf::from("no-such-folder"), move || {
            let _ = done.send(());
        });
        wait.recv().unwrap();
        let error = loader.poll().unwrap().unwrap_err();
        assert!(error.contains("blacklist.txt"), "{error}");
    }

    #[test]
    fn a_dead_thread_is_an_error_not_an_endless_wait() {
        let (sender, receiver) = channel();
        drop(sender);
        assert!(Loader(receiver).poll().unwrap().is_err());
    }
}
