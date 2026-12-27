//! The key that starts a scan while another program, such as the game, has the keyboard.

use eframe::egui;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{Error, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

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
    /// The last key that worked, which is the one worth keeping for next time.
    kept: String,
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
            kept: DEFAULT.to_owned(),
        }
    }
}

impl Hotkey {
    /// Uses the `saved` key, or the usual one if there is none or it makes no sense.
    ///
    /// Must be called on the thread that runs the window. `on_press` runs there too, even while
    /// the window is minimized.
    pub fn start(saved: Option<&str>, on_press: impl Fn() + Send + Sync + 'static) -> Self {
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed {
                on_press();
            }
        }));
        let mut hotkey = Self::saved(saved);
        match GlobalHotKeyManager::new() {
            Ok(manager) => hotkey.manager = Some(manager),
            Err(error) => hotkey.error = Some(format!("The scan key does not work: {error}")),
        }
        hotkey.turn_on();
        hotkey
    }

    /// The same, but not connected to Windows.
    fn saved(name: Option<&str>) -> Self {
        let mut hotkey = Self::default();
        if let Some(name) = name.filter(|name| name.parse::<HotKey>().is_ok()) {
            hotkey.name = name.to_owned();
            hotkey.kept = name.to_owned();
        }
        hotkey
    }

    /// The key to save for next time.
    pub fn kept(&self) -> &str {
        &self.kept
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
                    self.kept.clone_from(&self.name);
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
    fn a_saved_key_is_used_if_it_makes_sense() {
        assert_eq!(Hotkey::saved(None).name(), DEFAULT);
        assert_eq!(Hotkey::saved(Some("no such key")).name(), DEFAULT);
        let mut hotkey = Hotkey::saved(Some("Ctrl+F9"));
        assert_eq!((hotkey.name(), hotkey.kept()), ("Ctrl+F9", "Ctrl+F9"));

        hotkey.choose();
        hotkey.pressed(Key::A, Modifiers::NONE);
        assert_eq!(hotkey.kept(), "Ctrl+F9");
        hotkey.pressed(Key::F7, Modifiers::NONE);
        assert_eq!(hotkey.kept(), "F7");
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
