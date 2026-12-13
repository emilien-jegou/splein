// Responsibility: What the cursor is completing — the enclosing tag, the prefix being typed, and the attributes already written.

/// Where the cursor sits, as far as completion is concerned.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Context {
    /// Inside a tag name: `<co|`.
    TagName {
        /// The letters already typed, which the item list is filtered by.
        prefix: String,
    },
    /// Inside an element, at an attribute position: `<row ga|`.
    Attribute {
        /// The tag whose attributes these are.
        tag: String,
        /// The attribute name being typed, empty when the cursor follows whitespace.
        prefix: String,
        /// The attribute names the element already states, so they are not offered twice.
        written: Vec<String>,
    },
    /// Not a position where an attribute or a tag belongs — a text body, a closed element, inside a
    /// string value, or outside any element at all.
    None,
}

/// Classifies the position `offset` in `text`.
///
/// A hand-written scan rather than a parser, because completion runs on every keystroke over a
/// half-typed file: the question is not "is this valid `view!`" but "what is the author in the middle
/// of spelling", and the answer only needs the last unclosed `<`. Two rules earn their keep:
///
/// - A `>` between that `<` and the cursor closes the element, so the cursor is in the children.
/// - An odd number of quotes since the `<` means the cursor is inside a value, where an attribute
///   name would be wrong to suggest.
///
/// A closing tag (`</`) has no attributes, so it answers [`Context::None`].
pub(crate) fn context(text: &str, offset: usize) -> Context {
    let head = &text[..offset.min(text.len())];
    let Some(open) = head.rfind('<') else {
        return Context::None;
    };
    let inside = &head[open + 1..];
    if inside.contains('>') {
        return Context::None;
    }
    // `</row` — a closing tag carries a name and nothing else.
    if inside.starts_with('/') {
        return Context::None;
    }
    if odd_quotes(inside) {
        return Context::None;
    }
    let Some(tag) = leading_identifier(inside) else {
        return Context::TagName {
            prefix: inside.to_string(),
        };
    };
    if !inside.contains(char::is_whitespace) {
        return Context::TagName {
            prefix: inside.to_string(),
        };
    }
    let area = &inside[tag.len()..];
    let prefix = trailing_identifier(inside);
    // The area up to the prefix, so the half-typed name is not reported as already written.
    let settled = &area[..area.len().saturating_sub(prefix.len())];
    Context::Attribute {
        tag: tag.to_string(),
        prefix,
        written: written_attributes(settled),
    }
}

/// The identifier `text` starts with, if it starts with one.
fn leading_identifier(text: &str) -> Option<&str> {
    let end = text
        .find(|c: char| !is_identifier_char(c))
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    Some(&text[..end])
}

/// The identifier run the cursor is at the end of, empty when it follows whitespace.
fn trailing_identifier(text: &str) -> String {
    let run: String = text
        .chars()
        .rev()
        .take_while(|c| is_identifier_char(*c))
        .collect();
    run.chars().rev().collect()
}

/// Whether a character can be part of a tag or attribute name — including the `:` that splits a
/// namespaced attribute, so `text:fs` completes as one token.
fn is_identifier_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '-' | '_' | ':')
}

/// Whether `text` holds an unterminated string, which means the cursor is inside a value.
fn odd_quotes(text: &str) -> bool {
    text.matches('"').count() % 2 == 1
}

/// Every attribute name already stated in an element's attribute area.
///
/// Read as "an identifier immediately followed by `=`", which is what distinguishes a name from a bare
/// flag like `clip` — and a bare flag is offered again only if it was not written, so both spellings are
/// found here.
fn written_attributes(area: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut token = String::new();
    let mut inside_quotes = false;
    // Set when the token just flushed was followed by `=`: the identifier after it is a *value*
    // (`gap=8`), not another attribute name.
    let mut after_equals = false;
    for character in area.chars() {
        if character == '"' {
            inside_quotes = !inside_quotes;
            token.clear();
            after_equals = false;
            continue;
        }
        if inside_quotes {
            continue;
        }
        if is_identifier_char(character) {
            if !after_equals {
                token.push(character);
            }
            continue;
        }
        if !token.is_empty() {
            // A name is a name whether or not it takes a value: `clip` and `gap` are both attributes.
            if !out.iter().any(|written| written == &token) {
                out.push(std::mem::take(&mut token));
            } else {
                token.clear();
            }
        }
        if character == '=' {
            after_equals = true;
        } else if character.is_whitespace() {
            after_equals = false;
        }
    }
    if !token.is_empty() && !after_equals && !out.iter().any(|written| written == &token) {
        out.push(token);
    }
    out
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod scan_tests;
