// Responsibility: The function-body size scan — code lines per body, so a pass that outgrows its job
// reports a number instead of being found by a bisect six months later.

/// The budget a body's code lines are weighed against.
///
/// Not clippy's `too-many-lines` (100, and unread): the number a reviewer actually holds a body to is
/// a screen, and 80 is that screen with room for the signature. The finding is a warning, so the
/// budget is where the conversation starts rather than a gate.
pub(crate) const BODY_BUDGET: usize = 80;

/// One body that sits at or over the budget: the 1-based line its signature opens on, which is where
/// an allowance is written and where a reader looks.
pub(crate) type LongBody = usize;

/// Every body whose code lines reach `budget`, in file order.
///
/// Textual, like the rest of this tool: it must not need the workspace to type-check. The scan blanks
/// string and character literals first, so a `'{'` in a message cannot move the brace depth, and it
/// only reports a body it saw open and close — an unterminated one is a compile error, not a finding.
pub(crate) fn long_bodies(lines: &[String], budget: usize) -> Vec<LongBody> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !opens_a_body(&lines[index]) {
            index += 1;
            continue;
        }
        let Some((end, length)) = body_span(lines, index) else {
            index += 1;
            continue;
        };
        if length >= budget {
            found.push(index + 1);
        }
        index = end + 1;
    }
    found
}

/// Whether `line` opens a `fn` definition.
///
/// The needle is the keyword at a word boundary: `myfn` is not the keyword, and `fn(` in a type
/// position (`Box<dyn Fn()>`) has no name after it.
fn opens_a_body(line: &str) -> bool {
    let text = structure(line);
    let mut from = 0;
    while let Some(at) = text[from..].find("fn ") {
        let start = from + at;
        from = start + 3;
        if text[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        if text[start + 3..]
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            return true;
        }
    }
    false
}

/// Where the body opened at `line` ends, and how many code lines it spans — from the signature to its
/// closing brace, inclusive, which is the count a reviewer makes by selecting the body.
fn body_span(lines: &[String], line: usize) -> Option<(usize, usize)> {
    let mut depth = 0i32;
    let mut opened = false;
    let mut length = 0;
    let mut index = line;
    while index < lines.len() {
        let text = structure(&lines[index]);
        // A `;` before any brace is a declaration or a trait method's signature: no body to weigh.
        if !opened && text.contains(';') && !text.contains('{') {
            return None;
        }
        let opens = i32::try_from(text.matches('{').count()).unwrap_or(i32::MAX);
        let closes = i32::try_from(text.matches('}').count()).unwrap_or(i32::MAX);
        if opens > 0 {
            opened = true;
        }
        if opened && counts(&lines[index]) {
            length += 1;
        }
        depth += opens - closes;
        if opened && depth <= 0 {
            return Some((index, length));
        }
        index += 1;
    }
    None
}

/// Whether a line is code rather than a blank or a comment.
fn counts(line: &str) -> bool {
    let text = line.trim();
    !text.is_empty() && !text.starts_with("//") && !text.starts_with("/*")
}

/// The line with string literals, character literals and trailing comments blanked out.
///
/// Only the characters that move a decision are kept, so a brace or a semicolon inside a message
/// cannot open or close a body. A lifetime is not a character literal: `'static` and `&'a str` stay
/// code, which is why the quote is weighed against what follows it rather than trusted.
fn structure(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        match c {
            '/' if chars.get(index + 1) == Some(&'/') => break,
            '"' => index = skip_string(&chars, index),
            // `r"…"` and `r#"…"#`, but not the `r` of an identifier.
            'r' if !out
                .chars()
                .next_back()
                .is_some_and(|p| p.is_alphanumeric() || p == '_') =>
            {
                match skip_raw_string(&chars, index) {
                    Some(end) => index = end,
                    None => {
                        out.push(c);
                        index += 1;
                    }
                }
            }
            '\'' => match skip_char_literal(&chars, index) {
                Some(end) => index = end,
                None => {
                    out.push('\'');
                    index += 1;
                }
            },
            _ => {
                out.push(c);
                index += 1;
            }
        }
    }
    out
}

/// The index just past the string literal that opens at `open`.
fn skip_string(chars: &[char], open: usize) -> usize {
    let mut index = open + 1;
    while index < chars.len() {
        match chars[index] {
            '\\' => index += 2,
            '"' => return index + 1,
            _ => index += 1,
        }
    }
    chars.len()
}

/// The index just past the raw string that opens at `open`, if one opens there.
fn skip_raw_string(chars: &[char], open: usize) -> Option<usize> {
    let mut index = open + 1;
    let mut hashes = 0;
    while chars.get(index) == Some(&'#') {
        hashes += 1;
        index += 1;
    }
    if chars.get(index) != Some(&'"') {
        return None;
    }
    index += 1;
    while index < chars.len() {
        let closes = chars[index] == '"'
            && chars[index + 1..].iter().take(hashes).filter(|c| **c == '#').count() == hashes;
        if closes {
            return Some(index + 1 + hashes);
        }
        index += 1;
    }
    Some(chars.len())
}

/// The index just past the character literal that opens at `open`, or `None` for a lifetime.
fn skip_char_literal(chars: &[char], open: usize) -> Option<usize> {
    match chars.get(open + 1) {
        Some('\\') => {
            let mut index = open + 2;
            while index < chars.len() && chars[index] != '\'' {
                index += 1;
            }
            Some(index + 1)
        }
        // `'a'` is a literal; `'a` followed by anything but a quote is a lifetime.
        Some(_) if chars.get(open + 2) == Some(&'\'') => Some(open + 3),
        _ => None,
    }
}

#[cfg(test)]
#[path = "bodies_tests.rs"]
mod tests;
