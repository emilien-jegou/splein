// Responsibility: What a clipboard holds — one payload: text, rich text, raster image, or a list of
// files.

use std::path::PathBuf;

use super::imports::ImageSource;

/// The thing a clipboard carries.
///
/// One payload, not a bag of formats: a copy replaces what was there, which is what every platform
/// clipboard does and what keeps "what did I just overwrite?" answerable. A clipboard holding text
/// *and* an image at once would need a rule for which one a paste prefers, and every caller would
/// invent a different one.
///
/// Text is what typed editing consumes ([`ClipboardPayload::text`]). An image is handed to the app
/// whole ([`ClipboardPayload::image`]): nothing in core can paste pixels into a run, so the payload
/// is a value a view reads rather than something the router edits with. A list of paths is the third
/// shape a file manager puts on a clipboard ([`ClipboardPayload::files`]), and it is a value for the
/// same reason: what an app does with "these four files" is the app's decision.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipboardPayload {
    /// A string, as `Ctrl+C` copies a selection.
    Text(String),
    /// Premultiplied RGBA8 pixels in the scene's image convention.
    Image(ImageSource),
    /// File paths, as a file manager copies a selection. Never empty when the clipboard is set.
    Files(Vec<PathBuf>),
    /// Rich text: a marked-up rendering plus the plain one it degrades to.
    ///
    /// Two fields rather than one because a rich copy *is* two answers to the same question, and
    /// every platform clipboard expects both: the HTML is what a word processor pastes, and the
    /// plain rendering is what a text field, a terminal or an app that does not speak HTML gets.
    /// Deriving the second from the first would be a tag stripper in this crate, and every stripper
    /// is wrong in a different way — so the caller states both, and the engine never guesses.
    Html {
        /// The markup, as the OS stores it.
        html: String,
        /// The same content as plain text, which is what a non-HTML target pastes.
        plain: String,
    },
}

impl ClipboardPayload {
    /// The text payload, if this is one.
    ///
    /// Rich text answers with its plain rendering: a run that receives a paste takes text, so the
    /// one question "what does a text target get" has one answer here rather than at each call site.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Html { plain, .. } => Some(plain),
            Self::Image(_) | Self::Files(_) => None,
        }
    }

    /// The markup, when this payload is rich text.
    #[must_use]
    pub fn html(&self) -> Option<&str> {
        match self {
            Self::Html { html, .. } => Some(html),
            Self::Text(_) | Self::Image(_) | Self::Files(_) => None,
        }
    }

    /// The image payload, if this is one.
    #[must_use]
    pub fn image(&self) -> Option<&ImageSource> {
        match self {
            Self::Text(_) | Self::Files(_) | Self::Html { .. } => None,
            Self::Image(image) => Some(image),
        }
    }

    /// The file list, if this is one.
    #[must_use]
    pub fn files(&self) -> Option<&[PathBuf]> {
        match self {
            Self::Text(_) | Self::Image(_) | Self::Html { .. } => None,
            Self::Files(paths) => Some(paths),
        }
    }

    /// Whether this payload would paste nothing.
    ///
    /// Empty text is a real payload — a cut writes it deliberately to clear the clipboard — but it is
    /// not worth handing to the OS, where it would erase text the user may still want elsewhere.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.is_empty(),
            Self::Image(_) => false,
            Self::Files(paths) => paths.is_empty(),
            // Both halves empty is the only empty rich payload: markup with no plain rendering
            // still pastes into a word processor, so it is worth the OS round trip.
            Self::Html { html, plain } => html.is_empty() && plain.is_empty(),
        }
    }

    /// A cheap identity that changes whenever the content does.
    ///
    /// The OS sync pushes only on change, and comparing payloads by value would hash a whole image
    /// buffer every frame. Text is keyed by length and an FNV-1a digest of its bytes; an image by the
    /// buffer it shares, because every copy of an image is a fresh `Arc` — the address alone is
    /// enough, and copying the same picture twice still reads as two pastes. A file list is keyed by
    /// the paths' bytes, because two copies of the same selection *are* the same clipboard: a file
    /// manager copying twice writes the same list, and pushing it again would only re-announce it.
    #[must_use]
    pub fn revision(&self) -> (u8, usize, u64) {
        match self {
            Self::Text(text) => (0, text.len(), fnv1a(text.as_bytes())),
            Self::Image(image) => (1, image.data.len(), image.data.as_ptr() as usize as u64),
            Self::Files(paths) => {
                let mut hash = fnv1a_word(paths.len() as u64);
                for path in paths {
                    hash ^= fnv1a(path.as_os_str().as_encoded_bytes());
                }
                (2, paths.len(), hash)
            }
            Self::Html { html, plain } => (
                3,
                html.len() + plain.len(),
                fnv1a(html.as_bytes()) ^ fnv1a_word(fnv1a(plain.as_bytes())),
            ),
        }
    }
}

/// FNV-1a over a word, so a list digest can fold a count into the same hash as its members.
fn fnv1a_word(word: u64) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in word.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// FNV-1a over a byte slice: a dependency-free digest for change detection.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

impl From<String> for ClipboardPayload {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for ClipboardPayload {
    fn from(text: &str) -> Self {
        Self::Text(text.to_string())
    }
}

impl From<ImageSource> for ClipboardPayload {
    fn from(image: ImageSource) -> Self {
        Self::Image(image)
    }
}

impl From<Vec<PathBuf>> for ClipboardPayload {
    fn from(paths: Vec<PathBuf>) -> Self {
        Self::Files(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_payload_answers_text_and_never_image() {
        let payload = ClipboardPayload::from("hello");

        assert_eq!(payload.text(), Some("hello"));
        assert!(payload.image().is_none());
        assert!(!payload.is_empty());
    }

    #[test]
    fn an_empty_string_is_a_payload_but_not_one_worth_sharing() {
        // A cut writes an empty string on purpose; the OS push skips it so a deliberate blank does
        // not wipe what the user copied in another app.
        let payload = ClipboardPayload::from("");

        assert!(payload.is_empty());
        assert_eq!(payload.text(), Some(""));
    }

    #[test]
    fn an_image_payload_answers_image_and_is_never_empty() {
        let payload = ClipboardPayload::from(ImageSource::from_static_rgba8(1, 1, &[1, 2, 3, 255]));

        assert!(payload.text().is_none());
        assert_eq!(payload.image().map(|image| image.width), Some(1));
        assert!(!payload.is_empty());
    }

    #[test]
    fn a_rich_payload_answers_both_of_its_renderings() {
        let payload = ClipboardPayload::Html {
            html: "<b>hello</b>".to_string(),
            plain: "hello".to_string(),
        };

        assert_eq!(payload.html(), Some("<b>hello</b>"));
        assert_eq!(
            payload.text(),
            Some("hello"),
            "a text target gets the plain rendering, not the markup"
        );
        assert!(payload.image().is_none());
        assert!(payload.files().is_none());
        assert!(!payload.is_empty());
    }

    #[test]
    fn mark_up_with_no_plain_rendering_is_still_worth_sharing() {
        // A word processor can paste this even though a text field cannot; the OS push is about what
        // *some* target can use, so only a payload with both halves blank is empty.
        let markup_only = ClipboardPayload::Html {
            html: "<p>x</p>".to_string(),
            plain: String::new(),
        };
        let nothing = ClipboardPayload::Html {
            html: String::new(),
            plain: String::new(),
        };

        assert!(!markup_only.is_empty());
        assert!(nothing.is_empty());
    }

    #[test]
    fn a_rich_revision_changes_with_either_half() {
        let base = ClipboardPayload::Html {
            html: "<b>a</b>".to_string(),
            plain: "a".to_string(),
        };
        let other_markup = ClipboardPayload::Html {
            html: "<i>a</i>".to_string(),
            plain: "a".to_string(),
        };
        let other_plain = ClipboardPayload::Html {
            html: "<b>a</b>".to_string(),
            plain: "b".to_string(),
        };

        assert_ne!(base.revision(), other_markup.revision());
        assert_ne!(base.revision(), other_plain.revision());
        assert_ne!(
            base.revision(),
            ClipboardPayload::from("a").revision(),
            "rich text is not the same clipboard as plain text"
        );
    }

    #[test]
    fn a_revision_changes_when_the_text_does() {
        let first = ClipboardPayload::from("one");
        let second = ClipboardPayload::from("two");
        let again = ClipboardPayload::from("one");

        assert_ne!(first.revision(), second.revision());
        assert_eq!(first.revision(), again.revision());
    }

    #[test]
    fn cloning_a_payload_shares_the_image_rather_than_copying_pixels() {
        let payload = ClipboardPayload::from(ImageSource::from_static_rgba8(1, 1, &[0, 0, 0, 0]));
        let clone = payload.clone();

        assert_eq!(payload.revision(), clone.revision());
    }

    #[test]
    fn a_fresh_copy_of_an_image_is_a_fresh_revision_even_with_identical_pixels() {
        let first = ClipboardPayload::from(ImageSource::from_static_rgba8(1, 1, &[9, 9, 9, 255]));
        let second = ClipboardPayload::from(ImageSource::from_static_rgba8(1, 1, &[9, 9, 9, 255]));

        assert_ne!(first.revision(), second.revision());
    }
}
