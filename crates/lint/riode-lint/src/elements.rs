// Responsibility: Element-tree shapes in `view!` — the blocks, the opening tags and which element
// is whose child.

/// Every `view! { … }` block in `lines`, as `(first line, text)`.
///
/// Braces are what delimit a view: unlike a call, an element tree has no
/// parentheses to follow, and its whole reason for being joined is that the
/// nesting — which element is whose child — is only readable across lines.
/// Newlines are preserved rather than collapsed, so a match's byte offset still
/// maps back to the line a human has to edit.
pub(crate) fn view_blocks(lines: &[String]) -> Vec<(usize, String)> {
    const WIDEST_BLOCK: usize = 200;
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let Some(at) = lines[index].find("view!") else {
            index += 1;
            continue;
        };
        let start = index + 1;
        let mut text = String::new();
        // Everything before the macro on its own line is not part of the tree.
        text.push_str(&lines[index][at..]);
        text.push('\n');
        let mut taken = 0;
        index += 1;
        while index < lines.len() && taken < WIDEST_BLOCK {
            // A commented-out tree is documentation, not a tree: the line keeps
            // its place in the text so offsets still map to the right line, but
            // its content never reaches a matcher.
            if lines[index].trim_start().starts_with("//") {
                text.push('\n');
            } else {
                text.push_str(&lines[index]);
                text.push('\n');
            }
            taken += 1;
            index += 1;
            if braces_balanced(&text) {
                out.push((start, text));
                break;
            }
        }
    }
    out
}

/// Whether every brace in `text` is closed, ignoring braces inside strings.
fn braces_balanced(text: &str) -> bool {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut previous = ' ';
    for ch in text.chars() {
        match ch {
            '"' if previous != '\\' => in_string = !in_string,
            '{' if !in_string => depth += 1,
            '}' if !in_string => depth -= 1,
            _ => {}
        }
        previous = ch;
    }
    depth <= 0
}

/// Byte offsets of `<g>`, `<col>` and `<row>` whose **only** child is a `<text>`
/// element.
///
/// The preferred spelling is the parent's own string child — `<col>"123"</col>`
/// — which the container lowers as its own text run
/// (`IntoSplice::splice_into(…, &text::run)`): the `<text>` wrapper adds an
/// element and a layout box that say nothing the string did not.
///
/// Sole **direct** child. A `<text>` inside an `if` branch, a `for` row or a `match`
/// arm is that control node's child, not the container's — the container cannot take
/// a string it does not directly hold — and a container that *is* the direct parent is
/// a site whatever wraps it.
///
/// Sole child, not first child, and that is the rule's whole precision. A
/// `<text>` with siblings is one run among several, and one parent run cannot
/// carry three sets of typography — the facade's incident panel is a `<col>`
/// of three differently styled `<text>` rows, and flagging it would be asking
/// for a rewrite the shorthand cannot express.
pub(crate) fn text_child_sites(text: &str) -> Vec<usize> {
    const PARENTS: [&str; 3] = ["g", "col", "row"];
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(offset) = text[at..].find('<') {
        let open = at + offset;
        at = open + 1;
        let parent = PARENTS.iter().find(|parent| {
            text[open + 1..].starts_with(**parent) && tag_boundary(bytes, open + 1 + parent.len())
        });
        let Some(parent) = parent else {
            continue;
        };
        let after_name = open + 1 + parent.len();
        let Some(tag_end) = opening_tag_end(bytes, after_name) else {
            continue;
        };
        let children = text[tag_end + 1..].trim_start();
        if children.starts_with("<text")
            && !text_child_has_event(children)
            && is_sole_child(text, children, parent)
        {
            out.push(open);
        }
    }
    out
}

/// Whether the text element owns an event handler that must not move to its parent.
///
/// The shorthand replaces the `<text>` node with text owned by the container. That
/// is not semantics-preserving when the child has an event: `on:input` is dispatched
/// by the element it is written on, and a group is not an alias for its text child.
fn text_child_has_event(children: &str) -> bool {
    let bytes = children.as_bytes();
    let Some(end) = opening_tag_end(bytes, 5) else {
        return false;
    };
    let mut cursor = 5;
    while cursor < end {
        while cursor < end && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        let start = cursor;
        while cursor < end
            && !bytes[cursor].is_ascii_whitespace()
            && !matches!(bytes[cursor], b'=' | b'/' | b'>')
        {
            cursor += 1;
        }
        if start == cursor {
            cursor += 1;
            continue;
        }
        if children[start..cursor].starts_with("on:") {
            return true;
        }
        while cursor < end && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor < end && bytes[cursor] == b'=' {
            cursor += 1;
            while cursor < end && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < end && bytes[cursor] == b'{' {
                let mut depth = 0usize;
                while cursor < end {
                    match bytes[cursor] {
                        b'{' => depth += 1,
                        b'}' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                cursor += 1;
                                break;
                            }
                        }
                        b'"' => cursor = skip_quoted_value(bytes, cursor),
                        _ => {}
                    }
                    cursor += 1;
                }
            } else if cursor < end && bytes[cursor] == b'"' {
                cursor = skip_quoted_value(bytes, cursor);
            } else {
                while cursor < end && !bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
            }
        }
    }
    false
}

/// Whether the `<text>` at the start of `children` is the parent's only child.
///
/// `parent` is the container's tag name: the run has to close with `</text>`
/// and be followed by the container's own `</parent>`, whitespace aside. A
/// self-closing `<text />` has no `</text>` and is not a site — it is not a
/// string child at all.
fn is_sole_child(text: &str, children: &str, parent: &str) -> bool {
    let boundary = bytes_of(text, children);
    if !tag_boundary(boundary, 5) {
        return false;
    }
    let Some(tag_end) = opening_tag_end(boundary, 5) else {
        return false;
    };
    let Some(close) = children[tag_end..].find("</text>") else {
        return false;
    };
    let after = children[tag_end + close + "</text>".len()..].trim_start();
    after.starts_with(&format!("</{parent}"))
}

/// The byte offset of `slice` inside its parent `text` — the child text is a
/// suffix of it, so the offset is the difference in lengths.
fn bytes_of<'a>(text: &'a str, slice: &str) -> &'a [u8] {
    let offset = text.len() - slice.len();
    &text.as_bytes()[offset..]
}

/// Whether the byte at `index` ends a tag name (`>`, whitespace, `/`, or the end
/// of the line), so `<group` is not read as `<g`.
fn tag_boundary(bytes: &[u8], index: usize) -> bool {
    match bytes.get(index) {
        None => true,
        Some(byte) => byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/',
    }
}

/// The index of the `>` that closes the opening tag whose name ends at `from`.
///
/// Attributes may carry a braced expression (`w={a > b}`) or a quoted literal,
/// so both are skipped: the first `>` after the name is not always the tag's.
fn opening_tag_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut braces = 0i32;
    let mut in_string = false;
    for (offset, byte) in bytes[from..].iter().enumerate() {
        match byte {
            b'"' => in_string = !in_string,
            b'{' if !in_string => braces += 1,
            b'}' if !in_string => braces -= 1,
            b'>' if !in_string && braces == 0 => return Some(from + offset),
            _ => {}
        }
    }
    None
}

/// Byte offsets of `={…}` attributes whose braces say nothing: the value inside
/// is one expression with no top-level whitespace, so the bare spelling is the
/// same value.
///
/// The two spellings reach the setter as the same tokens (`strip_braces` unwraps
/// a block of one expression), which is exactly why nothing fails when the rule
/// is broken — the braces only make a value look like a block. What keeps its
/// braces is decided by [`braces_say_nothing`], and only attributes inside an
/// opening tag are read (a braced *text child* and a braced child block are not
/// props).
pub(crate) fn redundant_brace_sites(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(offset) = text[at..].find('<') {
        let open = at + offset;
        at = open + 1;
        let Some(name_end) = text[open + 1..]
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .map(|end| open + 1 + end)
        else {
            continue;
        };
        let Some(tag_end) = opening_tag_end(bytes, name_end) else {
            continue;
        };
        out.extend(attribute_braces(text, name_end, tag_end));
    }
    out
}

/// The `={…}` offsets inside one opening tag (`from..to`), braces that hold a
/// single literal or a single path.
fn attribute_braces(text: &str, from: usize, to: usize) -> Vec<usize> {
    let tag = &text[from..to];
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(offset) = tag[at..].find('=') {
        let equal = from + at + offset;
        at += offset + 1;
        let rest = &text[equal + 1..to];
        let Some(after) = rest.strip_prefix('{') else {
            continue;
        };
        let Some(body) = braced_body(after) else {
            continue;
        };
        if !braces_say_nothing(body) {
            continue;
        }
        // A path followed by another `{` is ambiguous: the value parser allows an
        // eager brace, so `fill=tone {..paint}` reads as the struct literal
        // `tone { ..paint }` and the next attribute disappears into it. The
        // braces are what say "the value ends here", so this site keeps them.
        if is_path(body.trim()) && followed_by_a_block(after, body) {
            continue;
        }
        out.push(equal);
    }
    out
}

/// The text inside the brace that opens `text`, up to its matching `}`.
fn braced_body(text: &str) -> Option<&str> {
    let mut depth = 1i32;
    let mut in_string = false;
    let mut previous = ' ';
    for (index, ch) in text.char_indices() {
        match ch {
            '"' if previous != '\\' => in_string = !in_string,
            '{' if !in_string => depth += 1,
            '}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[..index]);
                }
            }
            _ => {}
        }
        previous = ch;
    }
    None
}

/// Whether the attribute after the value opens a brace: the shape whose bare
/// spelling would swallow it as a struct body.
fn followed_by_a_block(after: &str, body: &str) -> bool {
    let rest = &after[body.len()..];
    let rest = rest.strip_prefix('}').unwrap_or(rest);
    rest.trim_start().starts_with('{')
}

/// Whether `value` is a path — the one lone shape an eager brace can extend.
fn is_path(value: &str) -> bool {
    !value.starts_with('"')
        && !value.starts_with('\'')
        && !matches!(value, "true" | "false")
        && !value.chars().next().is_some_and(|c| c.is_ascii_digit())
        && value.split("::").all(|segment| {
            !segment.is_empty() && segment.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
        })
}

/// Whether an attribute's braces say nothing: the body is one expression whose
/// top level carries no whitespace, no `;` and no `{`.
///
/// Each exclusion is a fact about how the value would read without the braces, not
/// a matter of taste:
///
/// - **a top-level space** is what a struct literal, an `if`, a `match`, a range and
///   a closure need — the bare spelling would end at the space;
/// - **a top-level `;`** is a block of statements, which is not one value;
/// - **a top-level `{`** is the `{{ … }}` field shorthand (`glass={{ frost: 20.0 }}`)
///   and a struct literal written without the space, and the eager-brace guard in
///   [`attribute_braces`] already protects the path case;
/// - **`&`, `*` and `.`** are the three prefixes whose bare form either has never been
///   shown to parse or is not an expression at all: `.id` is the `key=` projection
///   shorthand, which the braces are part of (`key={.id}` compiles, `key=.id` is
///   "unsupported child node").
///
/// Whitespace inside a nested `( … )`, `[ … ]` or `{ … }` is not top level: `w=[1, 2]`
/// is one bracketed value and drops its braces like any other.
fn braces_say_nothing(body: &str) -> bool {
    let body = body.trim();
    if body.is_empty() {
        return false;
    }
    if body.starts_with('&') || body.starts_with('*') || body.starts_with('.') {
        return false;
    }
    let mut depth = 0i32;
    let mut in_string = false;
    let mut previous = ' ';
    for ch in body.chars() {
        match ch {
            '"' if previous != '\\' => in_string = !in_string,
            _ if in_string => {}
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '{' if depth == 0 => return false,
            '{' => depth += 1,
            '}' => depth -= 1,
            ';' if depth == 0 => return false,
            c if c.is_whitespace() && depth == 0 => return false,
            _ => {}
        }
        previous = ch;
    }
    true
}

/// Byte offsets of attribute names written with underscores: `max_lines=`, `on:pointer_down=`.
///
/// Every attribute is kebab. The underscore is the *Rust* spelling of the same word — the setter an
/// attribute reaches is `max_lines` — so both used to parse and only the convention chose between
/// them. The macro refuses the underscore spelling now; this rule names it before the compiler has
/// to, and it covers the whole vocabulary rather than the `on:` namespace alone, which is where the
/// rule was first written down.
///
/// A site is a name at the depth of the tag itself. The scan skips braced values, so `{let a_b = 1}`
/// inside an attribute is code rather than a name, and it skips quoted values, so a `>` inside a
/// string does not end the tag. A conditional write (`if @x { max_lines=3 }`) is inside a brace and
/// is left to the compiler, which refuses it by name.
pub(crate) fn snake_attribute_sites(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            i = scan_tag_attributes(text, i, &mut out);
        } else {
            i += 1;
        }
    }
    out
}

fn scan_tag_attributes(text: &str, opening: usize, sites: &mut Vec<usize>) -> usize {
    let bytes = text.as_bytes();
    let mut cursor = opening + 1;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    if cursor < bytes.len() && bytes[cursor] == b'/' {
        return cursor;
    }

    let mut depth = 0usize;
    let mut expect_name = true;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'{' => {
                depth += 1;
                expect_name = false;
            }
            b'}' => depth = depth.saturating_sub(1),
            b'"' => {
                cursor = skip_quoted_value(bytes, cursor);
                expect_name = false;
                continue;
            }
            b'>' if depth == 0 => return cursor + 1,
            b'=' if depth == 0 => expect_name = true,
            b' ' | b'\t' | b'\n' | b'\r' if depth == 0 => expect_name = true,
            byte if depth == 0 && expect_name && (byte.is_ascii_alphabetic() || byte == b'@') => {
                cursor = scan_attribute_name(text, cursor, sites);
                expect_name = false;
                continue;
            }
            _ => {}
        }
        cursor += 1;
    }
    cursor
}

fn skip_quoted_value(bytes: &[u8], quote: usize) -> usize {
    let mut cursor = quote + 1;
    while cursor < bytes.len() && bytes[cursor] != b'"' {
        cursor += 1;
    }
    cursor + 1
}

fn scan_attribute_name(text: &str, start: usize, sites: &mut Vec<usize>) -> usize {
    let bytes = text.as_bytes();
    let mut end = start;
    while end < bytes.len()
        && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-' | b':' | b'@'))
    {
        end += 1;
    }
    let mut after = end;
    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
        after += 1;
    }
    if after < bytes.len() && bytes[after] == b'=' && text[start..end].contains('_') {
        sites.push(start);
    }
    end
}

#[cfg(test)]
#[cfg(test)]
#[path = "elements_tests.rs"]
mod tests;
