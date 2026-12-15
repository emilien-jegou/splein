// Responsibility: The practice rules' textual matchers — the needle-level
// questions the table's matchers ask, one function each.

use std::collections::HashSet;

/// Arguments whose meaning cannot be read at the call site.
pub(super) const OPAQUE_ARGUMENTS: &[&str] = &[
    "true",
    "false",
    "None",
    "vec![]",
    "Vec::new()",
    "Default::default()",
    "\"\"",
    "&[]",
];

/// The names of fields declared as `Signal<T>` in this file.
pub(super) fn signal_fields(lines: &[String]) -> HashSet<String> {
    lines
        .iter()
        .filter_map(|line| {
            let code = code_line(line);
            let at = code.find("Signal<")?;
            let declaration = code[..at].trim_end();
            if declaration.contains("->")
                || declaration.contains("fn ")
                || declaration.contains("let ")
                || declaration.contains('(')
                || declaration.contains('=')
            {
                return None;
            }
            let colon = declaration.find(':')?;
            let field = declaration[..colon]
                .trim_end()
                .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .next()?;
            identifier(field).then(|| field.to_string())
        })
        .collect()
}

/// The names of methods in this file whose return type is a `Signal<T>`.
pub(super) fn signal_methods(lines: &[String]) -> HashSet<String> {
    let source = lines
        .iter()
        .map(|line| code_line(line))
        .collect::<Vec<_>>()
        .join("\n");
    let mut methods = HashSet::new();
    for (at, _) in source.match_indices("fn ") {
        let start = at + 3;
        let Some(open) = source[start..].find('(').map(|offset| start + offset) else {
            continue;
        };
        let name = source[start..open].trim();
        if !identifier(name) {
            continue;
        }
        let Some(close) = matching_close(&source, open) else {
            continue;
        };
        let tail = source[close + 1..].trim_start();
        let Some(return_type) = tail.strip_prefix("->") else {
            continue;
        };
        let end = return_type
            .find(|ch| ch == '{' || ch == ';')
            .unwrap_or(return_type.len());
        let return_type = return_type[..end].trim();
        if return_type
            .split_whitespace()
            .next()
            .and_then(|ty| ty.rsplit("::").next())
            .is_some_and(|ty| ty.starts_with("Signal<"))
        {
            methods.insert(name.to_string());
        }
    }
    methods
}

/// Finds an immediate second call on a signal field or a method returning a signal.
///
/// The declaration catalog is lexical across scanned source files; it avoids suggesting `.get()`
/// for fields whose names have no signal declaration, though same-name declarations can collide.
pub(super) fn double_signal_call(
    line: &str,
    fields: &HashSet<String>,
    methods: &HashSet<String>,
) -> bool {
    let code = code_line(line);
    for (close, _) in code.match_indices(')') {
        let Some((next_open, next_close)) = empty_call_after(&code, close) else {
            continue;
        };
        let Some(open) = matching_open(&code, close) else {
            continue;
        };
        let before = code[..open].trim_end();
        let method = before
            .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .next()
            .unwrap_or_default();
        if methods.contains(method) && before[..before.len() - method.len()].ends_with('.') {
            return true;
        }

        let field_path = code[open + 1..close].trim();
        if open < next_open
            && next_close > next_open
            && plain_path(field_path)
            && fields.contains(field_path.rsplit('.').next().unwrap_or_default())
        {
            return true;
        }
    }
    false
}

fn empty_call_after(line: &str, close: usize) -> Option<(usize, usize)> {
    let tail = line[close + 1..].trim_start();
    let open = line.len() - tail.len();
    let inner = tail.strip_prefix('(')?.trim_start();
    let end = line.len() - inner.len();
    (inner.starts_with(')')).then_some((open, end))
}

fn matching_close(source: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, ch) in source[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn matching_open(source: &str, close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, ch) in source[..=close].char_indices().rev() {
        match ch {
            ')' => depth += 1,
            '(' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

fn before_line_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (at, ch) in line.char_indices() {
        if ch == '"' && !escaped {
            quoted = !quoted;
        }
        if !quoted && line[at..].starts_with("//") {
            return &line[..at];
        }
        escaped = ch == '\\' && !escaped;
        if ch != '\\' {
            escaped = false;
        }
    }
    line
}

fn code_line(line: &str) -> String {
    let line = before_line_comment(line);
    let mut code = String::with_capacity(line.len());
    let mut quoted = false;
    let mut escaped = false;
    for ch in line.chars() {
        if ch == '"' && !escaped {
            quoted = !quoted;
            code.push(' ');
        } else if quoted {
            code.push(' ');
        } else {
            code.push(ch);
        }
        escaped = ch == '\\' && !escaped;
        if ch != '\\' {
            escaped = false;
        }
    }
    code
}

fn plain_path(path: &str) -> bool {
    !path.is_empty()
        && path
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
}

fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Whether `line` bounds a type parameter by `Display` or `ToString`.
///
/// The needle is the bound sign in front of the word, not the word: `fmt::Display`
/// and `riode::Display` are paths, and a plain substring rule would report every
/// one of them as an identity by rendering.
pub(super) fn binds_identity_to_display(line: &str) -> bool {
    ["Display", "ToString"].iter().any(|word| {
        line.match_indices(word).any(|(at, _)| {
            let after = &line[at + word.len()..];
            if after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                return false; // `DisplayList` is another word
            }
            let before = line[..at].trim_end();
            match before.chars().next_back() {
                Some('+') => true,
                Some(':') => !before[..before.len() - 1].trim_end().ends_with(':'),
                _ => false,
            }
        })
    })
}

/// Whether `line` parses one of `needle`'s grammars from a string literal.
pub(super) fn parses_a_literal(line: &str, needle: &str) -> bool {
    line.match_indices(needle).any(|(at, _)| {
        let Some(rest) = line[at + needle.len()..].strip_prefix('(') else {
            return false;
        };
        is_literal(rest.trim_start())
    })
}

/// Whether `text` opens with a string literal, raw (`r"…"`, `r#"…"#`) or not.
fn is_literal(text: &str) -> bool {
    text.starts_with('"') || text.starts_with("r\"") || text.starts_with("r#")
}

/// Whether an argument's meaning is unreadable at the call site.
pub(super) fn is_opaque(argument: &str) -> bool {
    OPAQUE_ARGUMENTS.contains(&argument.trim())
}

/// Whether `callee`'s last path segment is a hook.
pub(super) fn is_hook(callee: &str) -> bool {
    last_segment(callee).starts_with("use_")
}

/// The last segment of a path callee: `riode::use_layout` reports `use_layout`.
pub(super) fn last_segment(callee: &str) -> &str {
    callee.rsplit("::").next().unwrap_or(callee)
}
