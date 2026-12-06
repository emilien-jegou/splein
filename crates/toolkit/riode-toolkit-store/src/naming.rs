// Responsibility: A key's file name — the injective escape between a key and one path segment.

/// A key's file name.
///
/// Percent-escaped, which the obvious sanitizer is not: folding every punctuation
/// mark to `_` maps `theme/accent`, `theme accent` and `theme?accent` onto one
/// file, so two stores silently overwrite each other. Escaping is injective *and*
/// reversible, so a storage can still hand back the keys a caller stored, and a key
/// can never contain a path separator.
pub(crate) fn file_name(key: &str) -> String {
    format!("{}.json", encode(key))
}

/// Escapes everything outside `[A-Za-z0-9._-]` as `%XX`, byte by byte.
fn encode(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for byte in key.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(byte as char),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The inverse of [`encode`]. `None` for a file this store did not write.
pub(crate) fn decode(stem: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(stem.len());
    let mut rest = stem.as_bytes().iter().copied();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let hi = rest.next()?;
        let lo = rest.next()?;
        let pair = [hi, lo];
        let text = std::str::from_utf8(&pair).ok()?;
        bytes.push(u8::from_str_radix(text, 16).ok()?);
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_differ_never_share_a_file() {
        let keys = ["theme/accent", "theme accent", "theme?accent", "theme_accent"];
        let mut names: Vec<String> = keys.iter().map(|key| file_name(key)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), keys.len(), "distinct keys must not collide");
    }

    #[test]
    fn a_file_name_round_trips_to_its_key() {
        for key in ["theme", "mail.unread", "a/b", "café", "100%", "../up"] {
            let stem = encode(key);
            assert!(!stem.contains('/'), "{stem} must stay one path segment");
            assert_eq!(decode(&stem).as_deref(), Some(key));
        }
    }
}
