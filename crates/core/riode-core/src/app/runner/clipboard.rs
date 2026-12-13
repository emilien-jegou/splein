// Single responsibility: OS clipboard exchange — push what was copied, read what should be pasted.
//
// The runner calls `sync` after each presented frame and `read` when the user asks to paste;
// headless engines never construct this, and every OS interaction is fail-soft (no display
// server, compositor denying data-control, …) — a failed push only skips the push, a failed
// read falls back to the engine's own clipboard instead of pasting nothing.
//
// A payload is text, a picture or a file list, and both directions handle all three. The picture half
// needs a conversion at the boundary and nothing else: core speaks premultiplied RGBA8, the platform
// speaks straight alpha, and `clipboard_pixels` is the one place that knows it. A file list needs no
// conversion at all: `arboard` writes it as `text/uri-list` and reads it back as paths, and what a
// path means is the app's business.

use crate::input::{ClipboardPayload, KeyCode};
use crate::runtime::Engine;
#[cfg(feature = "desktop")]
#[cfg(feature = "os-clipboard")]
use crate::scene::image::ImageSource;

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
pub fn clipboard_chord(key: &KeyCode, command: bool) -> Option<ClipboardEdit> {
    if !command {
        return None;
    }
    let KeyCode::Char(character) = key else {
        return None;
    };
    match character.to_lowercase().collect::<String>().as_str() {
        "v" => Some(ClipboardEdit::Paste),
        "x" => Some(ClipboardEdit::Cut),
        _ => None,
    }
}

/// Pushes the engine's internal clipboard to the OS clipboard on change.
pub struct OsClipboardSync {
    /// Revision of the last payload observed: bounds OS attempts to actual changes, so a
    /// denied write retries on the next new selection rather than hot-looping, and so re-reading
    /// the OS on a paste cannot bounce straight back out as a write.
    last_seen: Option<(u8, usize, u64)>,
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

    /// Pushes the engine's clipboard payload to the OS when it changed since the last call.
    /// Never panics; failures are swallowed by design.
    pub fn sync(&mut self, engine: &Engine) {
        let current = engine.clipboard_payload();
        let revision = current.as_ref().map(ClipboardPayload::revision);
        if revision == self.last_seen {
            return;
        }
        self.last_seen = revision;
        let Some(payload) = current else { return };
        if payload.is_empty() {
            // A cut clears the internal clipboard with an empty string on purpose, but pushing that
            // to the OS would erase text the user may still paste elsewhere.
            return;
        }
        #[cfg(feature = "os-clipboard")]
        {
            let Some(clipboard) = self.handle() else { return };
            // Errors (denied serial, lost focus, …) are transient far more
            // often than fatal, so the handle is kept and the next new
            // selection retries.
            match &payload {
                ClipboardPayload::Text(text) => drop(clipboard.set_text(text.clone())),
                ClipboardPayload::Image(image) => {
                    if let Some(owned) = os_image(image) {
                        drop(clipboard.set_image(owned));
                    }
                }
                ClipboardPayload::Files(paths) => drop(clipboard.set().file_list(paths)),
                // Both formats go over in one call: the platform publishes the markup and the plain
                // rendering together, so a target that speaks HTML and one that does not both paste
                // the same thing.
                ClipboardPayload::Html { html, plain } => {
                    drop(clipboard.set_html(html.clone(), Some(plain.clone())))
                }
            }
        }
    }

    /// Opens the OS clipboard handle the first time one is needed, and keeps it afterwards.
    #[cfg(feature = "os-clipboard")]
    fn handle(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }
}

impl OsClipboardSync {
    /// Reads the OS clipboard, if the platform will hand it over.
    ///
    /// Text wins over a picture when the clipboard offers both: an app pasting into a field wants
    /// the words, and the platform offering a picture beside them is a source application being
    /// generous with formats rather than the user asking for it. A file list sits between them,
    /// because a file manager copies `text/uri-list` *and* a plain-text rendering of the paths — the
    /// text is the fallback for a target that cannot take files, and for an app that has a file-drop
    /// zone it is the wrong answer.
    ///
    /// `None` is not an error to report: it sends the caller to the engine's internal clipboard,
    /// which is what a headless app has and what a denied compositor leaves as the only option.
    pub fn read(&mut self) -> Option<ClipboardPayload> {
        let found = self.read_platform();
        // A read is not a copy: the caller may hand this payload to the engine, and syncing it
        // straight back to the OS would be a write of what we just read. Recording the revision
        // here is what stops that round trip.
        if let Some(payload) = &found {
            self.last_seen = Some(payload.revision());
        }
        found
    }

    /// The platform half of [`Self::read`]: files, then text, then a picture.
    ///
    /// Files first, then markup, then text: each earlier format is one a later one also renders, so
    /// the richer answer wins. A file manager puts a `text/uri-list` *and* a plain-text rendering of
    /// the same paths on the clipboard, so a text-first read would hand an app `/home/me/a.png` as a
    /// string and never as a file; a browser copies `text/html` *and* `text/plain`, so a text-first
    /// read would silently downgrade every rich copy in the session.
    #[cfg(feature = "os-clipboard")]
    fn read_platform(&mut self) -> Option<ClipboardPayload> {
        let clipboard = self.handle()?;
        if let Ok(paths) = clipboard.get().file_list() {
            if !paths.is_empty() {
                return Some(ClipboardPayload::Files(paths));
            }
        }
        if let Ok(html) = clipboard.get().html() {
            if !html.is_empty() {
                // The plain rendering is a second read of the same clipboard: arboard exposes the
                // formats separately, and a target that wants the words should not have to strip
                // tags to get them.
                let plain = clipboard.get_text().unwrap_or_default();
                return Some(ClipboardPayload::Html { html, plain });
            }
        }
        if let Ok(text) = clipboard.get_text() {
            if !text.is_empty() {
                return Some(ClipboardPayload::Text(text));
            }
        }
        let image = clipboard.get_image().ok()?;
        Some(ClipboardPayload::Image(image_source(image)?))
    }

    /// The platform half of [`Self::read`] with no platform: a display-less build has nothing to
    /// read, and saying so once is clearer than a `cfg` inside the body above.
    #[cfg(not(feature = "os-clipboard"))]
    fn read_platform(&mut self) -> Option<ClipboardPayload> {
        None
    }
}

/// A clipboard picture as an owned layout payload: straight alpha in, premultiplied out.
#[cfg(feature = "os-clipboard")]
fn image_source(image: arboard::ImageData<'_>) -> Option<ImageSource> {
    let (width, height) = (u32::try_from(image.width).ok()?, u32::try_from(image.height).ok()?);
    ImageSource::try_from_rgba8(width, height, super::clipboard_pixels::to_premultiplied(&image.bytes))
}

/// A layout picture as an owned clipboard image: premultiplied in, straight alpha out.
#[cfg(feature = "os-clipboard")]
fn os_image(image: &ImageSource) -> Option<arboard::ImageData<'static>> {
    Some(arboard::ImageData {
        width: usize::try_from(image.width).ok()?,
        height: usize::try_from(image.height).ok()?,
        bytes: super::clipboard_pixels::to_straight(&image.data).into(),
    })
}

impl Default for OsClipboardSync {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::{clipboard_chord, ClipboardEdit};
    use crate::input::KeyCode;

    fn ch(c: &str) -> KeyCode {
        KeyCode::Char(c.chars().next().unwrap_or(' '))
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
        assert_eq!(clipboard_chord(&KeyCode::Enter, true), None);
    }
}
