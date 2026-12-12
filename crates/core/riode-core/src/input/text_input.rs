// Single responsibility: Platform text input — input-method composition and clipboard paste — and its routing to the focused editable leaf.

use super::imports::*;
use super::router::PointerRouter;
use super::selection::current_selection;
use super::{CaretAffinity, KeyCode, KeyEvent};

/// One step of a platform input method's composition.
///
/// The model is deliberately *inline*: composing text lands in the leaf's content immediately and
/// the leaf remembers the range it covers. That keeps every offset the leaf protocol reports a
/// content offset, so selection, caret geometry, hit testing and copy need no second display string
/// and no mapping between the two — the mapping is where an IME usually breaks everything else.
///
/// The cost is that a composing run's `content()` includes uncommitted text. That is the honest
/// trade: the text *is* on screen, and an app that wants to distinguish can read the composition
/// range from the leaf rather than being handed a value that does not match what the user sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Composition {
    /// The composition's text so far. Replaces the live composition range, or the current
    /// selection when nothing is composing yet — an IME composing over a selection replaces it,
    /// exactly like typing does.
    Update(String),
    /// The platform committed this text: it replaces the range and ends the composition.
    Commit(String),
    /// The platform abandoned the composition; the text it covered is discarded.
    ///
    /// Not the same as committing an empty string: a cancelled composition must not leave the
    /// selection replaced, because nothing was ever typed.
    Cancel,
}

/// How a leaf takes text that is not a keystroke.
///
/// Both of them land as ordinary content edits — a composition writes text at the caret, a paste
/// writes text at the caret — so the leaf only needs the one capability it already has for typed
/// characters. This is the seam that keeps "text arrived from the platform" from becoming a second
/// mutation path with its own idea of where the caret should end up.
fn insert(router: &mut PointerRouter, arena: &mut TreeArena, node: NodeId, text: &str) -> bool {
    let Some(primitive) = arena.get(node).kind.primitive_rc() else {
        return false;
    };
    let event = KeyEvent::new(KeyCode::Text(text.to_string()));
    let Some(outcome) = primitive.edit_content(&mut arena.get_mut(node).state, &event) else {
        return false;
    };
    router.apply_edit(arena, node, outcome)
}

impl PointerRouter {
    /// Publishes an edit a leaf just made: re-measure when it changed, and move the caret.
    ///
    /// Shared by every "text arrived from the platform" path so a composition, a paste and a
    /// keystroke cannot disagree about what a changed leaf costs.
    pub(crate) fn apply_edit(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        outcome: EditOutcome,
    ) -> bool {
        if outcome.changed {
            arena.mark_dirty(node, DirtyFlags::MEASURE | DirtyFlags::PAINT);
        }
        if current_selection(arena, node) != Some(outcome.span) {
            self.apply_key_selection(arena, node, outcome.span);
        }
        true
    }

    /// Delivers one composition step to the focused node, returning whether it was consumed.
    ///
    /// Only the focused node is considered: a composition belongs to the caret, and the caret is
    /// the focused leaf's. A run that does not edit answers `None` and the step is dropped, which
    /// is what keeps a stray `Ime::Commit` in a readonly app from rewriting a label.
    pub fn dispatch_composition(&mut self, arena: &mut TreeArena, composition: &Composition) -> bool {
        let Some(node) = self.focused.filter(|n| arena.is_valid(*n)) else {
            return false;
        };
        let Some(primitive) = arena.get(node).kind.primitive_rc() else {
            return false;
        };
        let Some(outcome) = primitive.compose(&mut arena.get_mut(node).state, composition) else {
            return false;
        };
        self.apply_edit(arena, node, outcome)
    }

    /// Inserts clipboard text at the caret of the focused run, replacing any selection.
    ///
    /// Empty text is a real instruction, not a no-op: pasting nothing over a selection is how Cut
    /// deletes without needing a second capability, and over a collapsed caret it changes nothing
    /// and costs nothing.
    pub fn dispatch_paste(&mut self, arena: &mut TreeArena, text: &str) -> bool {
        let Some(node) = self.focused.filter(|n| arena.is_valid(*n)) else {
            return false;
        };
        insert(self, arena, node, text)
    }

    /// `Primary+X`: copy the focused run's span, then delete it as one history step.
    ///
    /// The steps are ordered (§13.5) so a cut can never leave the clipboard and the text disagree:
    /// read the payload, put it on the clipboard, replace the span with nothing — which is the paste
    /// path, so it inherits one undo step, a caret at the span start and a cleared selection — and
    /// only then report. A read-only run cuts *nothing at all*, not even a copy.
    pub(crate) fn cut_focused(&mut self, arena: &mut TreeArena, node: NodeId) -> bool {
        let Some(primitive) = arena.get(node).kind.primitive_rc() else {
            return false;
        };
        let Some(content) = primitive.content() else {
            return false;
        };
        let span = primitive
            .selected_span(&arena.get(node).state)
            .map(|span| (span.anchor, span.focus));
        let Some(cut) =
            crate::input::clipboard::CutPayload::read(primitive.editable(), &content, span)
        else {
            return false;
        };
        if !self.dispatch_paste(arena, "") {
            return false;
        }
        self.clipboard = Some(crate::input::ClipboardPayload::Text(cut.text));
        true
    }

    /// Records which side of a wrap boundary the caret is on, from the key that just moved it.
    ///
    /// Only a vertical move is ambiguous: `Up` means "the line above", so the caret belongs to the
    /// end of the line it is leaving, and `Down` to the start of the one it enters. Every other key
    /// clears it, because a horizontal move or an edit leaves the caret at the start of what
    /// follows — which is also what the leaf does to itself on any edit.
    pub(crate) fn record_affinity(&self, arena: &mut TreeArena, node: NodeId, key: &KeyEvent) {
        let affinity = match key.code {
            KeyCode::Up => CaretAffinity::Upstream,
            KeyCode::Down => CaretAffinity::Downstream,
            _ => CaretAffinity::Downstream,
        };
        if let Some(primitive) = arena.get(node).kind.primitive_rc() {
            primitive.set_caret_affinity(&mut arena.get_mut(node).state, affinity);
        }
    }

    /// Steps the focused run's history, returning whether the run keeps one at all.
    ///
    /// Distinct from [`PointerRouter::dispatch_paste`] in what `false` means: a paste into nothing
    /// is not an error, but a `Ctrl+Z` the run does not claim has to keep travelling, because a
    /// window-level undo (a document view, a table) owns that chord when no field does.
    pub(crate) fn dispatch_history(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        forward: bool,
    ) -> bool {
        let Some(primitive) = arena.get(node).kind.primitive_rc() else {
            return false;
        };
        let outcome = if forward {
            primitive.redo(&mut arena.get_mut(node).state)
        } else {
            primitive.undo(&mut arena.get_mut(node).state)
        };
        let Some(outcome) = outcome else {
            return false;
        };
        self.apply_edit(arena, node, outcome);
        true
    }

    /// Undoes the focused run's last edit, for an app that has an Edit menu instead of a key.
    pub fn undo_focused(&mut self, arena: &mut TreeArena) -> bool {
        let Some(node) = self.focused.filter(|n| arena.is_valid(*n)) else {
            return false;
        };
        self.dispatch_history(arena, node, false)
    }

    /// Re-applies the focused run's last undone edit.
    pub fn redo_focused(&mut self, arena: &mut TreeArena) -> bool {
        let Some(node) = self.focused.filter(|n| arena.is_valid(*n)) else {
            return false;
        };
        self.dispatch_history(arena, node, true)
    }

    /// Whether the focused node accepts typed text.
    ///
    /// The platform needs this *before* it opens an input method on the window, so it has to be a
    /// question about focus rather than something discovered from an event. `false` covers both
    /// "nothing focused" and "focused on something readonly", which is the same answer to the
    /// platform's question.
    pub fn edits_focused_content(&self, arena: &TreeArena) -> bool {
        self.focused
            .filter(|n| arena.is_valid(*n))
            .is_some_and(|n| arena.get(n).kind.primitive().is_some_and(|p| p.editable()))
    }
}
