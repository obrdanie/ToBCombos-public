//! The key that starts a scan while another program, such as the game, has the keyboard.

use std::path::PathBuf;

use eframe::egui;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::settings::Settings;

const DEFAULT: &str = "F8";

pub struct Hotkey {
    /// `None` in tests, and if Windows did not allow it.
    manager: Option<GlobalHotKeyManager>,
    /// The chosen key, even while it is not working.
    name: String,
    /// The key Windows is watching for.
    active: Option<HotKey>,
    /// Waiting for the user to press a new key.
    choosing: bool,
    error: Option<String>,
    /// Where the chosen key is kept, if anywhere.
    file: Option<PathBuf>,
}

impl Default for Hotkey {
    /// Not connected to Windows.
    fn default() -> Self {
        Self {
            manager: None,
            name: DEFAULT.to_owned(),
            active: None,
            choosing: false,
            error: None,
            file: None,
        }
    }
}

impl Hotkey {
    /// Uses the key saved in `file`, which is created if it is missing.
    ///
    /// Must be called on the thread that runs the window. `on_press` runs there too, even while
    /// the window is minimized.
    pub fn start(file: PathBuf, on_press: impl Fn() + Send + Sync + 'static) -> Self {
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed {
                on_press();
            }
        }));
        let mut hotkey = Self::saved(Some(file));
        hotkey.create_file();
        match GlobalHotKeyManager::new() {
            Ok(manager) => hotkey.manager = Some(manager),
            Err(error) => hotkey.error = Some(format!("The scan key does not work: {error}")),
        }
        hotkey.turn_on();
        hotkey
    }

    /// The key saved in `file`, or the usual one, and not connected to Windows.
    fn saved(file: Option<PathBuf>) -> Self {
        let mut hotkey = Self::default();
        let name = file.as_deref().and_then(|f| Settings::load(f).scan_key);
        if let Some(name) = name.filter(|name| name.parse::<HotKey>().is_ok()) {
            hotkey.name = name;
        }
        hotkey.file = file;
        hotkey
    }

    /// Gives the user a settings file to find and edit. Never replaces one, even a damaged one.
    fn create_file(&mut self) {
        if self.file.as_ref().is_some_and(|file| !file.exists()) {
            self.save();
        }
    }

    /// Keeps the key for next time.
    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        let settings = Settings {
            scan_key: Some(self.name.clone()),
        };
        if let Err(error) = settings.save(file) {
            self.error = Some(format!(
                "{} works, but could not be saved for next time: {error}",
                self.name
            ));
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_choosing(&self) -> bool {
        self.choosing
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Waits for a new key. The old one is off until then, so that it can be pressed again.
    pub fn choose(&mut self) {
        self.turn_off();
        self.choosing = true;
        self.error = None;
    }

    pub fn cancel(&mut self) {
        self.choosing = false;
        self.error = None;
        self.turn_on();
    }

    /// Handles a key pressed while choosing.
    pub fn pressed(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        if key == egui::Key::Escape {
            return self.cancel();
        }
        match key_name(key, modifiers) {
            Ok(name) => {
                self.name = name;
                self.cancel();
                // A key that does not work is not worth keeping.
                if self.error.is_none() {
                    self.save();
                }
            }
            Err(reason) => self.error = Some(reason),
        }
    }

    fn turn_on(&mut self) {
        let Some(manager) = &self.manager else { return };
        let result = self.name.parse::<HotKey>().map_err(|e| e.to_string());
        let result = result.and_then(|key| match manager.register(key) {
            Ok(()) => Ok(key),
            Err(Error::AlreadyRegistered(_)) => Err("another program uses it".to_owned()),
            Err(error) => Err(error.to_string()),
        });
        match result {
            Ok(key) => self.active = Some(key),
            Err(reason) => {
                self.error = Some(format!("{} cannot be used: {reason}.", self.name));
            }
        }
    }

    fn turn_off(&mut self) {
        if let (Some(manager), Some(key)) = (&self.manager, self.active.take()) {
            // Only fails if it was not on, which is what is wanted.
            let _ = manager.unregister(key);
        }
    }
}

/// The name of a key combination, or why it cannot be the scan key.
fn key_name(key: egui::Key, modifiers: egui::Modifiers) -> Result<String, String> {
    use egui::Key;
    let mut name = String::new();
    for (held, text) in [
        (modifiers.ctrl, "Ctrl+"),
        (modifiers.alt, "Alt+"),
        (modifiers.shift, "Shift+"),
    ] {
        if held {
            name += text;
        }
    }
    name += key.name();
    // The chosen key stops working everywhere else, so it must not be one used for typing.
    let is_special = matches!(
        key,
        Key::Insert | Key::Home | Key::End | Key::PageUp | Key::PageDown
    ) || (Key::F1..=Key::F24).contains(&key);
    if !is_special && !modifiers.ctrl && !modifiers.alt {
        return Err(format!(
            "{name} is needed for typing. Add Ctrl or Alt, or use a key such as F8."
        ));
    }
    match name.parse::<HotKey>() {
        Ok(_) => Ok(name),
        Err(_) => Err(format!("{name} cannot be used. Try another key.")),
    }
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers};

    use super::*;

    #[test]
    fn typing_keys_need_ctrl_or_alt() {
        for key in [Key::A, Key::Space, Key::Enter, Key::Num1, Key::Backspace] {
            assert!(key_name(key, Modifiers::NONE).is_err(), "{key:?}");
            assert!(key_name(key, Modifiers::SHIFT).is_err(), "{key:?}");
            assert!(key_name(key, Modifiers::CTRL).is_ok(), "{key:?}");
        }
        assert_eq!(key_name(Key::F8, Modifiers::NONE).unwrap(), "F8");
        assert_eq!(
            key_name(Key::S, Modifiers::CTRL | Modifiers::SHIFT).unwrap(),
            "Ctrl+Shift+S"
        );
    }

    #[test]
    fn every_offered_key_is_understood() {
        assert!(DEFAULT.parse::<HotKey>().is_ok());
        for &key in Key::ALL {
            if (Key::F1..=Key::F24).contains(&key) {
                assert!(key_name(key, Modifiers::NONE).is_ok(), "{key:?}");
            }
        }
    }

    #[test]
    fn a_chosen_key_is_kept_for_next_time() {
        let folder = std::env::temp_dir().join(format!("tob-key-test-{}", std::process::id()));
        let file = folder.join("new").join("settings.json");
        let mut hotkey = Hotkey::saved(Some(file.clone()));
        assert_eq!(hotkey.name(), DEFAULT);
        hotkey.choose();
        hotkey.pressed(Key::F9, Modifiers::CTRL);
        assert_eq!(hotkey.error(), None);
        assert_eq!(Hotkey::saved(Some(file.clone())).name(), "Ctrl+F9");

        for damaged in ["", "{", "[1]", r#"{"scan_key": "no such key"}"#] {
            std::fs::write(&file, damaged).unwrap();
            let name = Hotkey::saved(Some(file.clone())).name;
            assert_eq!(name, DEFAULT, "{damaged}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_missing_settings_file_is_created_but_never_replaced() {
        let folder = std::env::temp_dir().join(format!("tob-new-file-{}", std::process::id()));
        let file = folder.join("settings.json");
        Hotkey::saved(Some(file.clone())).create_file();
        assert_eq!(Settings::load(&file).scan_key.as_deref(), Some(DEFAULT));

        std::fs::write(&file, "{ a typing mistake").unwrap();
        Hotkey::saved(Some(file.clone())).create_file();
        assert_eq!(std::fs::read(&file).unwrap(), b"{ a typing mistake");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_bad_choice_can_be_corrected_or_cancelled() {
        let mut hotkey = Hotkey::default();
        hotkey.choose();
        hotkey.pressed(Key::A, Modifiers::NONE);
        assert!(hotkey.is_choosing() && hotkey.error().is_some());
        hotkey.pressed(Key::F9, Modifiers::NONE);
        assert!(!hotkey.is_choosing() && hotkey.error().is_none());
        assert_eq!(hotkey.name(), "F9");

        hotkey.choose();
        hotkey.pressed(Key::Escape, Modifiers::NONE);
        assert!(!hotkey.is_choosing());
        assert_eq!(hotkey.name(), "F9");
    }
}
