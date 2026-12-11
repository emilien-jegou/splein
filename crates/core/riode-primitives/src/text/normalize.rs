// Single responsibility: Line-ending normalization for the shaper input.

#[cfg(feature = "text-runtime")]
/// Normalizes line endings (`\r\n` and lone `\r` become `\n`), returning the
/// normalized text plus a map from each normalized byte offset (and one past
/// the end) to the corresponding original byte offset.
///
/// ASCII-only transformation: `\r` and `\n` are single bytes that never appear
/// inside multibyte sequences, so offsets stay on char boundaries.
#[cfg(feature = "text-runtime")]
pub(crate) fn normalize_line_endings(text: &str) -> (String, Vec<usize>) {
    let bytes = text.as_bytes();
    let mut normalized = String::with_capacity(text.len());
    let mut new_to_old = Vec::with_capacity(text.len() + 1);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            // `\r\n` collapses to one `\n` attributed to the `\r` position;
            // either original byte is safe for cluster slicing (both ASCII).
            new_to_old.push(i);
            normalized.push('\n');
            i += 1;
            if bytes.get(i) == Some(&b'\n') {
                i += 1;
            }
        } else {
            // Copy one full char: `\r`/`\n` are ASCII, so any other byte
            // starts a char boundary in valid UTF-8 input.
            let ch_len = text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            for k in 0..ch_len {
                new_to_old.push(i + k);
            }
            normalized.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    new_to_old.push(text.len());
    debug_assert_eq!(new_to_old.len(), normalized.len() + 1);
    (normalized, new_to_old)
}
