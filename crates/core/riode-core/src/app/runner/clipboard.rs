// Single responsibility: OS clipboard exchange — push what was copied, read what should be pasted.
//
// The runner calls `sync` after each presented frame and `read` when the user asks to paste;
// headless engines never construct this, and every OS interaction is fail-soft (no display
// server, compositor denying data-control, …) — a failed push only skips the push, a failed
// read falls back to the engine's own clipboard instead of pasting nothing.

use crate::runtime::Engine;
#[cfg(feature = "desktop")]
use winit::keyboard::Key;

/// A clipboard operation a key chord asked for.
#[cfg(feature = "desktop")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardEdit {
    Paste,
    Cut,
}

/// Maps a logical key to the clipboard chord it spells, given whether a command modifier is held.
///
/// Here rather than in the pointer bridge because this is the clipboard's own vocabulary: the bridge
/// reads modifiers, this decides what a modifier plus a letter means. Pure, so the mapping is
/// testable without a window — winit's `KeyEvent` carries crate-private platform data and no test
/// can construct one.
#[cfg(feature = "desktop")]
pub fn clipboard_chord(key: &Key, command: bool) -> Option<ClipboardEdit> {
    if !command {
        return None;
    }
    let Key::Character(character) = key else {
        return None;
    };
    match character.to_lowercase().as_str() {
        "v" => Some(ClipboardEdit::Paste),
        "x" => Some(ClipboardEdit::Cut),
        _ => None,
    }
}

/// Pushes the engine's internal clipboard to the OS clipboard on change.
pub struct OsClipboardSync {
    /// Last clipboard payload observed: bounds OS attempts to actual changes, so a
    /// denied write retries on the next new selection rather than hot-looping.
    last_seen: Option<String>,
    #[cfg(feature = "os-clipboard")]
    clipboard: Option<arboard::Clipboard>,
}

impl OsClipboardSync {
    /// Creates an idle sync with no OS connection yet (lazy on first change).
    pub fn new() -> Self {
        Self {
            last_seen: None,
            #[cfg(feature = "os-clipboard")]
            clipboard: None,
        }
    }

    /// Pushes `engine.clipboard_content()` to the OS when it changed since the
    /// last call. Never panics; failures are swallowed by design.
    pub fn sync(&mut self, engine: &Engine) {
        let current = engine.clipboard_content();
        if current == self.last_seen {
            return;
        }
        self.last_seen = current.clone();
        let Some(payload) = current else { return };
        if payload.is_empty() {
            return;
        }
        #[cfg(feature = "os-clipboard")]
        {
            if self.clipboard.is_none() {
                self.clipboard = arboard::Clipboard::new().ok();
            }
            if let Some(clipboard) = self.clipboard.as_mut() {
                // Errors (denied serial, lost focus, …) are transient far more
                // often than fatal, so the handle is kept and the next new
                // selection retries.
                drop(clipboard.set_text(payload));
            }
        }
    }
}

impl OsClipboardSync {
    /// Reads the OS clipboard, if the platform will hand it over.
    ///
    /// `None` is not an error to report: it sends the caller to the engine's internal clipboard,
    /// which is what a headless app has and what a denied compositor leaves as the only option.
    pub fn read(&mut self) -> Option<String> {
        let mut text = None;
        #[cfg(feature = "os-clipboard")]
        {
            if self.clipboard.is_none() {
                self.clipboard = arboard::Clipboard::new().ok();
            }
            if let Some(clipboard) = self.clipboard.as_mut() {
                if let Ok(payload) = clipboard.get_text() {
                    if !payload.is_empty() {
                        text = Some(payload);
                    }
                }
            }
        }
        text
    }
}

impl Default for OsClipboardSync {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::{clipboard_chord, ClipboardEdit};
    use winit::keyboard::{Key, NamedKey};

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    #[test]
    fn the_two_text_chords_are_recognised() {
        assert_eq!(clipboard_chord(&ch("v"), true), Some(ClipboardEdit::Paste));
        assert_eq!(clipboard_chord(&ch("x"), true), Some(ClipboardEdit::Cut));
    }

    #[test]
    fn the_chord_is_case_insensitive_because_caps_lock_is_not_a_different_key() {
        assert_eq!(clipboard_chord(&ch("V"), true), Some(ClipboardEdit::Paste));
        assert_eq!(clipboard_chord(&ch("X"), true), Some(ClipboardEdit::Cut));
    }

    #[test]
    fn without_a_command_modifier_a_letter_is_just_typed() {
        assert_eq!(clipboard_chord(&ch("v"), false), None);
        assert_eq!(clipboard_chord(&ch("x"), false), None);
    }

    #[test]
    fn copy_is_not_here_because_the_engine_already_owns_it() {
        assert_eq!(clipboard_chord(&ch("c"), true), None);
        assert_eq!(clipboard_chord(&Key::Named(NamedKey::Enter), true), None);
    }
}
