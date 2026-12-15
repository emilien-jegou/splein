// Responsibility: What in a document the vocabulary refuses — an unknown element, an attribute a tag does not have, one written twice.

//! Three spellings the `view!` macro rejects and an editor can catch before the build does. All three
//! are answered from the same committed inventory completion uses, so a diagnostic and a suggestion
//! cannot disagree: an attribute the editor offers is an attribute that is not flagged.
//!
//! The scan is hand-written for the same reason `scan.rs` is: it runs on a half-typed file on every
//! keystroke, so the question is "what did the author spell", not "is this valid `view!`". Two rules
//! keep it quiet on code it has no business judging:
//!
//! - **Only inside a `view!` body.** `<` appears in `Vec<T>`, `a < b` and comparison-heavy Rust; a
//!   document-wide scan would flag all of it.
//! - **Values are skipped, not read.** `left={width}`, `fill="a < b"` and `align=(...)` are one token
//!   each, balanced, so nothing inside them is a name.

use crate::tokens::{
    attribute_name, ident, nearest, skip_char, skip_string, skip_to_gt, skip_value,
};
use crate::vocabulary::Vocabulary;

/// One problem, in the terms the protocol reports: a range to underline and a sentence.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    /// Byte offset of the range's start.
    pub(crate) start: usize,
    /// Byte offset of the range's end.
    pub(crate) end: usize,
    /// What is wrong, phrased as the fix rather than as the refusal.
    pub(crate) message: String,
}

/// Every problem in `text`, in source order.
///
/// An empty list is the common answer, and it is the answer for any document with no `view!` in it.
pub(crate) fn diagnose(text: &str, vocabulary: &Vocabulary) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for body in view_bodies(text) {
        scan_element(text, body.clone(), vocabulary, &mut out);
    }
    out.sort_by_key(|diagnostic| diagnostic.start);
    out
}

/// The byte ranges of every `view! { … }` body.
///
/// `view!` is followed by whitespace and a brace block; the block ends at its matching brace. Strings
/// and char literals inside are skipped so a `}` in `"{a}"` does not end it, which is the one place a
/// hand-written balance would otherwise go wrong on real code.
fn view_bodies(text: &str) -> Vec<std::ops::Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut search = 0;
    while let Some(found) = text[search..].find("view!") {
        let mut i = search + found + "view!".len();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'{' {
            search = i;
            continue;
        }
        let start = i + 1;
        let mut depth = 1usize;
        i += 1;
        while i < bytes.len() && depth > 0 {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                b'"' => i = skip_string(text, i),
                b'\'' => i = skip_char(text, i),
                _ => {}
            }
            i += 1;
        }
        // `i` is one past the closing brace; the body excludes it.
        let end = i.saturating_sub(1).min(bytes.len());
        out.push(start..end);
        search = i;
    }
    out
}

/// Walks one `view!` body, element by element.
fn scan_element(
    text: &str,
    body: std::ops::Range<usize>,
    vocabulary: &Vocabulary,
    out: &mut Vec<Diagnostic>,
) {
    let bytes = text.as_bytes();
    let mut i = body.start;
    while i < body.end {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if j < body.end && (bytes[j] == b'/' || bytes[j] == b'!') {
            i = skip_to_gt(text, j, body.end);
            continue;
        }
        let (name_start, name_end) = ident(text, j, body.end);
        if name_start == name_end {
            i += 1;
            continue;
        }
        let name = &text[name_start..name_end];
        if vocabulary.tag(name).is_none() {
            out.push(Diagnostic {
                start: name_start,
                end: name_end,
                message: format!(
                    "`<{name}>` is not an element. The vocabulary has: {}",
                    nearby(vocabulary, name)
                ),
            });
        }
        j = name_end;
        j = scan_attributes(
            j,
            Element {
                text,
                end: body.end,
                tag: name,
            },
            vocabulary,
            out,
        );
        i = j.max(i + 1);
    }
}

/// The element the attribute scan is inside: the document, the end of the body, and the tag's name.
///
/// One value because the three are always read together, and a scan that mixed up `end` with `tag`'s
/// element would bound the wrong attribute list.
struct Element<'a> {
    /// The document text; offsets are byte offsets into it.
    text: &'a str,
    /// One past the element's last byte, which bounds every scan in it.
    end: usize,
    /// The tag as written, which the vocabulary is asked about.
    tag: &'a str,
}

/// Reads one element's attributes, returning where the scan resumes.
fn scan_attributes(
    mut j: usize,
    element: Element<'_>,
    vocabulary: &Vocabulary,
    out: &mut Vec<Diagnostic>,
) -> usize {
    let mut scan = AttributeScan::new(element, vocabulary);
    let bytes = scan.text.as_bytes();
    while j < scan.end {
        while j < scan.end && (bytes[j].is_ascii_whitespace() || bytes[j] == b',') {
            j += 1;
        }
        if j >= scan.end {
            return j;
        }
        if bytes[j] == b'>' {
            return j + 1;
        }
        if bytes[j] == b'{' {
            // An interpolated child: `{items}`. Skip the block and keep scanning inside it.
            j += 1;
            continue;
        }
        j = scan_one_attribute(&mut scan, j, vocabulary, out);
    }
    j
}

struct AttributeScan<'a> {
    text: &'a str,
    end: usize,
    tag: &'a str,
    known: Vec<String>,
    written: Vec<String>,
}

impl<'a> AttributeScan<'a> {
    fn new(element: Element<'a>, vocabulary: &Vocabulary) -> Self {
        let known = vocabulary
            .attributes(element.tag)
            .into_iter()
            .map(|attribute| attribute.name)
            .collect();
        Self {
            text: element.text,
            end: element.end,
            tag: element.tag,
            known,
            written: Vec::new(),
        }
    }
}

fn scan_one_attribute(
    scan: &mut AttributeScan<'_>,
    j: usize,
    vocabulary: &Vocabulary,
    out: &mut Vec<Diagnostic>,
) -> usize {
    let text = scan.text;
    let end = scan.end;
    let tag = scan.tag;
    let bytes = text.as_bytes();
    let (start, stop) = attribute_name(text, j, end);
    if start == stop {
        return j + 1;
    }
    let name = &text[start..stop];
    if scan.written.iter().any(|seen| seen == name) {
        out.push(Diagnostic {
            start,
            end: stop,
            message: format!("`{name}` is written twice on this element; the second one wins."),
        });
    } else {
        scan.written.push(name.to_string());
        if vocabulary.tag(tag).is_some() && !accepts(&scan.known, vocabulary, name) {
            out.push(unknown_attribute_diagnostic(
                start,
                stop,
                tag,
                name,
                &scan.known,
            ));
        }
    }
    let mut next = stop;
    while next < end && bytes[next].is_ascii_whitespace() {
        next += 1;
    }
    if next < end && bytes[next] == b'=' {
        next = skip_value(text, next + 1, end);
    }
    next
}

fn unknown_attribute_diagnostic(
    start: usize,
    end: usize,
    tag: &str,
    name: &str,
    known: &[String],
) -> Diagnostic {
    Diagnostic {
        start,
        end,
        message: match riode_vocabulary::accepts(tag, name) {
            riode_vocabulary::Verdict::Elsewhere(mismatch) => mismatch.reason(tag, name),
            _ => match nearest(known, name) {
                Some(similar) => format!("`<{tag}>` has no `{name}`; did you mean `{similar}`?"),
                None => format!("`<{tag}>` has no `{name}`."),
            },
        },
    }
}

/// Whether a tag accepts an attribute name, namespaced or plain.
fn accepts(known: &[String], vocabulary: &Vocabulary, name: &str) -> bool {
    if let Some((prefix, member)) = name.split_once(':') {
        return vocabulary.members(prefix).iter().any(|seen| seen == member);
    }
    known.iter().any(|seen| seen == name)
}

/// The two names a reader most likely wants when an element is unknown.
fn nearby(vocabulary: &Vocabulary, name: &str) -> String {
    let names: Vec<String> = vocabulary.tags().map(|tag| tag.name.clone()).collect();
    match nearest(&names, name) {
        Some(similar) => format!("try `<{similar}>`"),
        None => "`<g>` for a box, `<row>` or `<col>` to lay children out".to_string(),
    }
}

#[cfg(test)]
#[path = "diagnose_tests.rs"]
mod diagnose_tests;
