// Responsibility: What a view drags out of the window — the payload, and the bytes each MIME type gets.

use std::path::{Path, PathBuf};

/// What a drag carries when it leaves this window.
///
/// Two payloads, because those are the two things a desktop drag is for: a file selection (the file
/// manager gesture) and a piece of text (dragging a row, a tag, a link). Both are *references* — the
/// receiving application is handed paths or a string, never bytes this app has to keep serving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DragPayload {
    /// Paths, offered as a URI list. The receiver decides whether it copies or moves.
    Files(Vec<PathBuf>),
    /// Text, offered as UTF-8.
    Text(String),
}

impl DragPayload {
    /// The MIME types this payload offers, best first.
    ///
    /// A target picks the one it understands; offering only one would make a drag refuse to land in
    /// applications that speak the other spelling of the same thing. The order is a preference, not a
    /// promise: nothing here assumes the receiver takes the first.
    #[must_use]
    pub fn mime_types(&self) -> &'static [&'static str] {
        match self {
            // RFC 2483's list is what file managers read. The GNOME spelling carries the intended
            // action ("copy") in the payload itself, which some targets check before they accept a
            // drop at all.
            Self::Files(_) => &["text/uri-list", "x-special/gnome-copied-files"],
            Self::Text(_) => &["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"],
        }
    }

    /// The bytes to send when the receiver asks for `mime`, or `None` if it may not have that one.
    ///
    /// `None` — not an empty payload — for a type this drag never offered: answering an unexpected
    /// request with silence is what the protocol expects, and answering it with something plausible
    /// is how a drag pastes the wrong thing.
    #[must_use]
    pub fn bytes_for(&self, mime: &str) -> Option<Vec<u8>> {
        match self {
            Self::Files(paths) if mime == "text/uri-list" => {
                Some(uri_list(paths).into_bytes())
            }
            Self::Files(paths) if mime == "x-special/gnome-copied-files" => {
                Some(gnome_copied_files(paths).into_bytes())
            }
            Self::Text(text) if accepts_text(mime) => Some(text.clone().into_bytes()),
            _ => None,
        }
    }

    /// The chosen paths, empty for a text drag.
    #[must_use]
    pub fn paths(&self) -> &[PathBuf] {
        match self {
            Self::Files(paths) => paths,
            Self::Text(_) => &[],
        }
    }

    /// The dragged text, empty for a file drag.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Files(_) => "",
            Self::Text(text) => text,
        }
    }
}

/// Whether `mime` is one of the text spellings this payload answers.
fn accepts_text(mime: &str) -> bool {
    matches!(mime, "text/plain" | "UTF8_STRING") || mime.starts_with("text/plain;")
}

/// The paths as RFC 2483's `text/uri-list`: one absolute `file://` URI per line, CRLF-terminated.
///
/// A relative path is skipped rather than resolved: a relative URI in this list is meaningless to the
/// receiver, and guessing a directory would hand it a file the user did not name.
fn uri_list(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for path in paths {
        if let Some(uri) = file_uri(path) {
            out.push_str(&uri);
            out.push_str("\r\n");
        }
    }
    out
}

/// The GNOME file-manager spelling: the action on the first line, then the same URIs.
fn gnome_copied_files(paths: &[PathBuf]) -> String {
    let mut out = String::from("copy\n");
    for path in paths {
        if let Some(uri) = file_uri(path) {
            out.push_str(&uri);
            out.push('\n');
        }
    }
    out
}

/// One absolute path as a `file://` URI, percent-encoded where the path is not URI-safe.
///
/// `None` for a relative path. Everything outside the unreserved set is escaped, including a space,
/// a `#` and a `%` — a `%` left raw would be read as the start of an escape by the receiver.
#[must_use]
pub fn file_uri(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if !text.starts_with('/') {
        return None;
    }
    let mut out = String::with_capacity(text.len() + 7);
    out.push_str("file://");
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(char::from(byte));
            }
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "drag_out_tests.rs"]
mod drag_out_tests;
