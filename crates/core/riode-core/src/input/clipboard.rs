// Responsibility: What a copy puts on the clipboard and what a cut must do, in order.

//! The two rules §13.5 of `ui-ux-roadmap.md` pins, kept out of the router so they can be tested
//! without a tree: how a selection spanning several runs is joined, and the ordered steps of a cut.
//!
//! The separator rule is the one that is easy to get subtly wrong and impossible to notice. A copy
//! that joins every run with a newline turns two styled spans of one sentence into two lines; a copy
//! that joins none turns two paragraphs into one. Only the run itself knows which it is — see
//! `Primitive::flows_inline`.

/// Joins the selected slices of one copy, in document order, as `(text, inline)` pairs.
///
/// - `""` between two inline runs: they are one line of text, so a copy of them is one line.
/// - `U+000A` when *either* side is a block, because a block ends the line it is on.
/// - Never a leading break and never a trailing one: a browser copies the last paragraph without a
///   newline, and a trailing one would paste as a blank line the user never selected.
/// - Never a doubled break: a run whose slice already ends (or starts) with a hard break contributes
///   its own, and the join must not add a second.
pub fn join_parts(parts: &[(String, bool)]) -> String {
    let mut out = String::new();
    for (index, (text, inline)) in parts.iter().enumerate() {
        let same_line = index > 0 && parts[index - 1].1 && *inline;
        let needs_break = index > 0 && !same_line && !out.ends_with('\n') && !text.starts_with('\n');
        if needs_break {
            out.push('\n');
        }
        out.push_str(text);
    }
    out
}

/// The span text one run contributes to a copy: its content sliced to the live span.
///
/// `None` when the run carries no span, when the span is collapsed, or when the slice does not land
/// on character boundaries — a copy is never allowed to panic on a malformed offset.
pub fn span_text(content: &str, start: usize, end: usize) -> Option<String> {
    let (start, end) = (start.min(content.len()), end.min(content.len()));
    if end <= start {
        return None;
    }
    content.get(start..end).map(str::to_string)
}

/// Where a dragged span lands once it has been lifted out, or `None` when the drop is inside itself.
///
/// The offset has to be expressed in the *post-deletion* string, because the text is removed before it
/// is reinserted (one node, one content string, no richer edit model). Dropping a span into itself is
/// not a move and must not be treated as one — re-inserting there would silently duplicate the text.
pub fn move_destination(span: (usize, usize), drop: usize) -> Option<usize> {
    let (start, end) = span;
    if end <= start {
        return None;
    }
    // Everywhere from the span's start to its end is "put it back where it was": after the lift the
    // text would be re-inserted at the identical offset, so the only honest answer is that nothing
    // moved — and reporting `None` is what stops the move from spending two undo steps on it.
    if drop >= start && drop <= end {
        return None;
    }
    Some(if drop > end { drop - (end - start) } else { drop })
}

/// What a cut needs from the run it targets, and the only thing it needs.
///
/// A cut is three facts — editable, non-collapsed, and the text — which is why it is a value here
/// rather than a sequence of calls the router has to keep in step with the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutPayload {
    pub text: String,
    /// Where the caret lands once the span is gone: the span's start.
    pub caret: usize,
}

impl CutPayload {
    /// Reads a cut off a run, or `None` when this run has nothing to cut.
    ///
    /// **Read-only is not a degraded cut, it is no cut at all — not even a copy.** The asymmetry with
    /// copy is the browser's rule and the right one: `Primary+X` says "move this", and a run that
    /// cannot lose the text has nothing to move.
    pub fn read(editable: bool, content: &str, span: Option<(usize, usize)>) -> Option<Self> {
        if !editable {
            return None;
        }
        let (anchor, focus) = span?;
        let (start, end) = if anchor <= focus {
            (anchor, focus)
        } else {
            (focus, anchor)
        };
        Some(Self {
            text: span_text(content, start, end)?,
            caret: start,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(items: &[(&str, bool)]) -> Vec<(String, bool)> {
        items.iter().map(|(t, i)| (t.to_string(), *i)).collect()
    }

    /// Two inline runs are one sentence: joining them with a break is the bug this rule prevents.
    #[test]
    fn two_inline_runs_join_without_a_break() {
        assert_eq!(join_parts(&parts(&[("Hello", true), ("world", true)])), "Helloworld");
    }

    /// Either side being a block is enough: a block ends the line it is on.
    #[test]
    fn a_block_on_either_side_breaks_the_line() {
        assert_eq!(join_parts(&parts(&[("one", false), ("two", false)])), "one\ntwo");
        assert_eq!(join_parts(&parts(&[("one", true), ("two", false)])), "one\ntwo");
        assert_eq!(join_parts(&parts(&[("one", false), ("two", true)])), "one\ntwo");
    }

    /// No trailing break, and none leading: a copy of the last line must not paste a blank line.
    #[test]
    fn the_join_never_opens_or_closes_with_a_break() {
        assert_eq!(join_parts(&parts(&[("last", false)])), "last");
        assert_eq!(join_parts(&parts(&[("a\n", false), ("b", false)])), "a\nb");
        assert_eq!(join_parts(&parts(&[("a", false), ("\nb", false)])), "a\nb");
        assert_eq!(join_parts(&parts(&[])), "");
    }

    /// A run that already ends in a hard break contributes it; the join must not add a second.
    #[test]
    fn a_hard_break_is_never_doubled() {
        assert_eq!(join_parts(&parts(&[("a\n", false), ("b", true)])), "a\nb");
        assert_eq!(join_parts(&parts(&[("a\n\n", false), ("b", false)])), "a\n\nb");
    }

    #[test]
    fn a_span_slice_is_clamped_and_never_panics() {
        assert_eq!(span_text("hello", 1, 3), Some("el".to_string()));
        assert_eq!(span_text("hello", 1, 99), Some("ello".to_string()));
        assert_eq!(span_text("hello", 3, 3), None);
        // A byte offset inside a multi-byte scalar is not a slice.
        assert_eq!(span_text("é", 0, 1), None);
    }

    /// A move lands where the pointer is, measured after the text it moved has been lifted out.
    #[test]
    fn a_moved_span_lands_where_it_was_dropped() {
        // "hello world", moving "lo wo" (3..8) to the end.
        assert_eq!(move_destination((3, 8), 11), Some(6));
        // …and to the very start.
        assert_eq!(move_destination((3, 8), 0), Some(0));
        // Dropping anywhere on the span is putting it back where it was, so nothing moves.
        assert_eq!(move_destination((3, 8), 3), None);
        assert_eq!(move_destination((3, 8), 5), None);
        assert_eq!(move_destination((3, 8), 8), None);
        // One byte past either end is outside.
        assert_eq!(move_destination((3, 8), 9), Some(4));
        // A collapsed span cannot be moved.
        assert_eq!(move_destination((4, 4), 0), None);
    }

    /// Cut is three facts, and a read-only run has none of them.
    #[test]
    fn cut_needs_an_editable_run_with_a_range() {
        assert_eq!(CutPayload::read(false, "hello", Some((0, 5))), None);
        assert_eq!(CutPayload::read(true, "hello", None), None);
        assert_eq!(CutPayload::read(true, "hello", Some((2, 2))), None);
        let cut = CutPayload::read(true, "hello", Some((4, 1))).expect("a backwards span cuts");
        assert_eq!(cut.text, "ell");
        assert_eq!(cut.caret, 1, "the caret lands at the span start, not the focus");
    }
}
