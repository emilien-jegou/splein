// Responsibility: The character-level reading a diagnostic needs — token spans, balanced values, and the nearest name.

/// The index just past the closing quote of a string literal starting at `i`.
pub(crate) fn skip_string(text: &str, i: usize) -> usize {
    let bytes = text.as_bytes();
    let mut j = i + 1;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => j += 2,
            b'"' => return j,
            _ => j += 1,
        }
    }
    bytes.len().saturating_sub(1)
}

/// The index just past a char literal or lifetime starting at `i`.
///
/// A lifetime (`'a`) has no closing quote, so an escaped or doubled quote is the only shape that runs
/// to the end of a literal; anything else is left alone, which costs nothing because the scan only
/// skips what it reads.
pub(crate) fn skip_char(text: &str, i: usize) -> usize {
    let bytes = text.as_bytes();
    let Some(&next) = bytes.get(i + 1) else {
        return i;
    };
    if next == b'\\' {
        bytes
            .iter()
            .enumerate()
            .skip(i + 2)
            .find(|(_, byte)| **byte == b'\'')
            .map_or(bytes.len() - 1, |(j, _)| j)
    } else {
        i
    }
}

/// The closest known spelling to `name`, when one is close enough to be worth suggesting.
///
/// A plain edit-distance bound: a suggestion more than a third of the name away is a different word,
/// and a wrong "did you mean" teaches the wrong spelling.
pub(crate) fn nearest(known: &[String], name: &str) -> Option<String> {
    let limit = (name.chars().count() / 3).max(1);
    known
        .iter()
        .map(|candidate| (distance(candidate, name), candidate))
        .filter(|(moves, _)| *moves <= limit)
        .min_by_key(|(moves, _)| *moves)
        .map(|(_, candidate)| candidate.clone())
}

/// Levenshtein distance over characters.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == *cb { 0 } else { 1 };
            current.push((previous[j] + cost).min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// The index just past an attribute's value, balanced for braces, brackets and parentheses.
pub(crate) fn skip_value(text: &str, mut j: usize, end: usize) -> usize {
    let bytes = text.as_bytes();
    while j < end && bytes[j].is_ascii_whitespace() {
        j += 1;
    }
    if j >= end {
        return j;
    }
    match bytes[j] {
        b'"' => skip_string(text, j) + 1,
        b'{' | b'(' | b'[' => {
            let (open, close) = match bytes[j] {
                b'{' => (b'{', b'}'),
                b'(' => (b'(', b')'),
                _ => (b'[', b']'),
            };
            let mut depth = 0usize;
            while j < end {
                if bytes[j] == open {
                    depth += 1;
                } else if bytes[j] == close {
                    depth -= 1;
                    if depth == 0 {
                        return j + 1;
                    }
                } else if bytes[j] == b'"' {
                    j = skip_string(text, j);
                }
                j += 1;
            }
            j
        }
        _ => {
            while j < end && !bytes[j].is_ascii_whitespace() && !matches!(bytes[j], b'>' | b'/') {
                j += 1;
            }
            j
        }
    }
}

/// The byte range of one attribute name, which may carry a namespace prefix and dashes.
pub(crate) fn attribute_name(text: &str, from: usize, end: usize) -> (usize, usize) {
    let bytes = text.as_bytes();
    let mut j = from;
    while j < end
        && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b'_' | b':' | b'@'))
    {
        j += 1;
    }
    (from, j)
}

/// The byte range of one element name: letters, digits, `-` and `_`.
pub(crate) fn ident(text: &str, from: usize, end: usize) -> (usize, usize) {
    let bytes = text.as_bytes();
    let mut j = from;
    while j < end && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b'_')) {
        j += 1;
    }
    (from, j)
}

/// The index just past the next `>` at or after `from`.
pub(crate) fn skip_to_gt(text: &str, from: usize, end: usize) -> usize {
    let bytes = text.as_bytes();
    let mut j = from;
    while j < end && bytes[j] != b'>' {
        j += 1;
    }
    (j + 1).min(end)
}
