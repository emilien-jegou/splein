// Responsibility: What a clipboard holds — one payload, text or a raster image.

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
/// is a value a view reads rather than something the router edits with.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipboardPayload {
    /// A string, as `Ctrl+C` copies a selection.
    Text(String),
    /// Premultiplied RGBA8 pixels in the scene's image convention.
    Image(ImageSource),
}

impl ClipboardPayload {
    /// The text payload, if this is one.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Image(_) => None,
        }
    }

    /// The image payload, if this is one.
    #[must_use]
    pub fn image(&self) -> Option<&ImageSource> {
        match self {
            Self::Text(_) => None,
            Self::Image(image) => Some(image),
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
        }
    }

    /// A cheap identity that changes whenever the content does.
    ///
    /// The OS sync pushes only on change, and comparing payloads by value would hash a whole image
    /// buffer every frame. Text is keyed by length and an FNV-1a digest of its bytes; an image by the
    /// buffer it shares, because every copy of an image is a fresh `Arc` — the address alone is
    /// enough, and copying the same picture twice still reads as two pastes.
    #[must_use]
    pub fn revision(&self) -> (u8, usize, u64) {
        match self {
            Self::Text(text) => (0, text.len(), fnv1a(text.as_bytes())),
            Self::Image(image) => (1, image.data.len(), image.data.as_ptr() as usize as u64),
        }
    }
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
