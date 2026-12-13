// Responsibility: Turning a portal's `file://` URI back into the path it names.

use std::path::PathBuf;

/// The path a `file://` URI names, or `None` for anything else.
///
/// The portal answers with URIs, not paths, because the same interface may one day reach a document
/// provider that is not a file. Today every answer is `file://`, and this is the whole translation:
/// drop the scheme and the authority, percent-decode the rest.
///
/// `None` — not an empty path — for a URI that is not a local file. A remote `file://host/share` and
/// an `smb://` or `content://` document are all things this function cannot honestly turn into a
/// [`PathBuf`], and a wrong path is worse than a missing one.
#[must_use]
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    // `file:///path` has no authority at all — the third slash is the root of the path, so the
    // path is everything after `file://`. `file://localhost/path` names this machine as the
    // authority; any other host is a machine we are not on, and its path means nothing here.
    let path = if rest.starts_with('/') {
        rest
    } else {
        let (host, _) = rest.split_once('/')?;
        if !matches!(host, "localhost" | "") {
            return None;
        }
        &rest[host.len()..]
    };
    if path.is_empty() {
        return None;
    }
    Some(PathBuf::from(percent_decode(path)))
}

/// Decodes `%XX` escapes, leaving everything else exactly as it stands.
///
/// Bytes, not characters: a path is a byte string on Unix, and a URI encodes the bytes it names. A
/// decoded sequence that is not valid UTF-8 is preserved as the bytes it was, which is why this
/// builds a `String` only when the result is valid and falls back to a lossy one otherwise.
fn percent_decode(encoded: &str) -> String {
    let bytes = encoded.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                out.push(high << 4 | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The value of one hexadecimal digit.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The common case: a plain path under `/`.
    #[test]
    fn a_plain_path_comes_back_unchanged() {
        assert_eq!(
            file_uri_to_path("file:///home/you/notes.txt"),
            Some(PathBuf::from("/home/you/notes.txt"))
        );
        assert_eq!(
            file_uri_to_path("file:///"),
            Some(PathBuf::from("/"))
        );
    }

    /// A space, an accent and a percent sign: the three shapes that break a naive implementation.
    #[test]
    fn escapes_are_decoded() {
        assert_eq!(
            file_uri_to_path("file:///home/you/My%20Notes.txt"),
            Some(PathBuf::from("/home/you/My Notes.txt"))
        );
        assert_eq!(
            file_uri_to_path("file:///home/you/caf%C3%A9.txt"),
            Some(PathBuf::from("/home/you/café.txt"))
        );
        assert_eq!(
            file_uri_to_path("file:///home/you/100%25.txt"),
            Some(PathBuf::from("/home/you/100%.txt"))
        );
    }

    /// A trailing `%` and an invalid escape are left alone rather than eating the character.
    #[test]
    fn a_broken_escape_is_kept_as_it_stands() {
        assert_eq!(
            file_uri_to_path("file:///home/you/50%"),
            Some(PathBuf::from("/home/you/50%"))
        );
        assert_eq!(
            file_uri_to_path("file:///home/you/%zz.txt"),
            Some(PathBuf::from("/home/you/%zz.txt"))
        );
    }

    /// `localhost` is this machine; any other host is not, and neither is another scheme.
    #[test]
    fn only_local_files_answer_a_path() {
        assert_eq!(
            file_uri_to_path("file://localhost/home/you/a.txt"),
            Some(PathBuf::from("/home/you/a.txt"))
        );
        assert_eq!(file_uri_to_path("file://otherbox/share/a.txt"), None);
        assert_eq!(file_uri_to_path("smb://share/a.txt"), None);
        assert_eq!(file_uri_to_path("content://document/42"), None);
        assert_eq!(file_uri_to_path("/home/you/a.txt"), None);
        assert_eq!(file_uri_to_path("file://"), None);
    }
}
