// Single responsibility: Readonly content-selection gestures: press, drag-extend, release,
// keyboard selection, and clipboard reads.
//
// This is the ORCHESTRATION only: it walks the tree, orders selectable leaves,
// tracks the active gesture, and routes per-leaf state reads/writes through the
// [`Primitive`] content-interaction protocol. All content semantics — caret position,
// word boundaries, granularity expansion, the stored span itself — live in the leaf.

use super::router::PointerRouter;
use crate::foundation::Point;
use crate::input::event::{PointerButton, PointerEvent};
use crate::tree::TreeArena;
use crate::tree::{DirtyFlags, NodeId};

/// A selection span over one leaf's content, in byte offsets.
///
/// `anchor` is where the gesture started, `focus` where it currently ends;
/// the highlighted range is their normalized span. Pure data — the leaf
/// interprets the offsets against its own content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentSpan {
    pub anchor: usize,
    pub focus: usize,
}

impl ContentSpan {
    pub fn new(anchor: usize, focus: usize) -> Self {
        Self { anchor, focus }
    }

    /// The `(start, end)` pair ordered ascending.
    pub fn normalized(&self) -> (usize, usize) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    /// A collapsed span selects nothing (it is a caret position).
    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }
}

/// Which visual line a caret offset belongs to when the offset is a wrap boundary.
///
/// A soft wrap makes one byte offset two positions: the end of the line above and the start of the
/// line below. Nothing in the offset says which one the user means — only how they got there does.
/// Pressing Down at the end of a wrapped line must land on the line below; pressing Up must stay on
/// the line above. Without this the caret appears to flip lines between two frames, and `Up` on a
/// boundary becomes a no-op.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum CaretAffinity {
    /// The caret sits at the end of the line that ends at this offset.
    Upstream,
    /// The caret sits at the start of the line that begins at this offset.
    #[default]
    Downstream,
}

/// Granularity of a selection gesture: how far expansion snaps.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum SelectionGranularity {
    /// Character-by-character (single click / drag).
    #[default]
    Character,
    /// Whole words (double click).
    Word,
    /// Whole paragraphs (triple click).
    Paragraph,
    /// One display line: the wrapped line containing the offset, from its first to its last grapheme,
    /// excluding the break.
    ///
    /// Deliberately *not* a click rung (§13.5). A line is what a text field's triple-click means and
    /// a paragraph is what a document's means, and having both on one ladder is the ambiguity the
    /// ladder exists to remove. This exists for a caller that asks for a line by name — keyboard
    /// line selection is the case that wants it.
    Line,
}

/// The click ladder: how many clicks in a burst map to how much text.
///
/// §13.5, and it is a table rather than an expression on purpose — the numbers are the contract.
/// `count` is the burst count *before* this press, so the first click of a burst is 0.
///
/// `Line` is absent by design: see [`SelectionGranularity::Line`].
pub fn ladder(count: u32) -> SelectionGranularity {
    match count {
        0 => SelectionGranularity::Character,
        1 => SelectionGranularity::Word,
        // Three or more is the document, which is not a granularity: the router answers it with
        // `select_all`, because a document selection spans runs. Anything that lands here with a
        // count above two is asking for the paragraph inside one run, which is what a stale burst
        // means and what the paragraph rung already does.
        _ => SelectionGranularity::Paragraph,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ActiveSelection {
    pub(crate) anchor_node: NodeId,
    pub(crate) anchor: usize,
    pub(crate) focus_node: NodeId,
    pub(crate) focus: usize,
    pub(crate) granularity: SelectionGranularity,
    pub(crate) involved: Vec<NodeId>,
}

impl ActiveSelection {
    fn single(node: NodeId, anchor: usize, granularity: SelectionGranularity) -> Self {
        Self {
            anchor_node: node,
            anchor,
            focus_node: node,
            focus: anchor,
            granularity,
            involved: Vec::new(),
        }
    }

    fn is_single(&self) -> bool {
        self.anchor_node == self.focus_node
    }
}

#[derive(Copy, Clone, Debug)]
pub(crate) struct PendingPress {
    node: NodeId,
    granularity: SelectionGranularity,
}

impl PointerRouter {
    pub(crate) fn press_selection(&mut self, arena: &mut TreeArena, event: &PointerEvent) {
        arena.selection_memory_mut().forget_all();
        self.last_extend_trace = None;
        let target = self
            .press_chain
            .first()
            .copied()
            .filter(|id| selectable(arena, *id));
        let Some(node) = target else {
            tracing::debug!(position = ?event.position, "press hit no selectable content; clearing selection");
            self.clear_active_selection(arena);
            self.pending_collapse = None;
            self.pending_press = None;
            let viewport = self.press_chain.iter().copied().find(|id| {
                let style = &arena.get(*id).style;
                style.scrollable && style.clip.any()
            });
            self.set_focus(arena, viewport);
            return;
        };

        if content_is_empty(arena, node) {
            self.clear_active_selection(arena);
            self.pending_collapse = None;
            self.pending_press = None;
            if editable(arena, node) {
                // An empty field is still a field: the press takes focus so
                // typing can begin, with the caret collapsed at the start.
                self.set_focus(arena, Some(node));
                collapse_caret_at_start(arena, node);
            } else {
                self.set_focus(arena, None);
            }
            return;
        }

        // The ladder's top rung is the whole document, and a document selection spans runs — so it is
        // `select_all`, not a wider expansion inside this leaf. §13.5: quad-click and up.
        if self.tracker.burst_count() >= 3 && !event.shift {
            self.set_focus(arena, Some(node));
            self.pending_press = None;
            self.pending_collapse = None;
            self.select_all(arena);
            return;
        }
        let granularity = ladder(self.tracker.burst_count());
        let Some(caret) = caret_for(arena, node, event.position) else {
            tracing::debug!(node = ?arena.get(node).key, "press with no laid-out content; deferring anchor");
            self.set_focus(arena, Some(node));
            self.clear_active_selection(arena);
            self.pending_collapse = None;
            self.pending_press = Some(PendingPress { node, granularity });
            return;
        };
        self.pending_press = None;
        self.set_focus(arena, Some(node));

        if event.shift && self.try_shift_extend(arena, node, caret, granularity) {
            return;
        }

        let prev = self
            .active_selection
            .as_ref()
            .map(|a| a.involved.clone())
            .unwrap_or_default();
        self.clear_active_selection_except(arena, node);

        if granularity == SelectionGranularity::Character {
            if let Some(current) = current_selection(arena, node) {
                let (s, e) = current.normalized();
                if !current.is_collapsed() && caret > s && caret < e {
                    self.pending_collapse = Some((node, caret));
                    self.active_selection = Some(ActiveSelection {
                        anchor_node: node,
                        anchor: caret,
                        focus_node: node,
                        focus: caret,
                        granularity,
                        involved: prev,
                    });
                    return;
                }
            }
        }
        let root = self.root;
        let active = ActiveSelection::single(node, caret, granularity);
        let involved = paint_cross_selection(arena, root, &active, &prev);
        self.pending_collapse = None;
        self.active_selection = Some(ActiveSelection { involved, ..active });
    }
    fn try_shift_extend(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        caret: usize,
        granularity: SelectionGranularity,
    ) -> bool {
        let anchored = self
            .active_selection
            .as_ref()
            .filter(|a| arena.is_valid(a.anchor_node))
            .map(|a| (a.anchor_node, a.anchor, a.granularity))
            .or_else(|| {
                self.focused
                    .filter(|f| *f != node)
                    .and_then(|f| current_selection(arena, f).map(|s| (f, s.anchor, granularity)))
            })
            .or_else(|| current_selection(arena, node).map(|s| (node, s.anchor, granularity)));
        let Some((anchor_node, anchor, gran)) = anchored else {
            return false;
        };
        let prev = self
            .active_selection
            .as_ref()
            .map(|a| a.involved.clone())
            .unwrap_or_default();
        let active = ActiveSelection {
            anchor_node,
            anchor,
            focus_node: node,
            focus: caret,
            granularity: gran,
            involved: Vec::new(),
        };
        let involved = paint_cross_selection(arena, self.root, &active, &prev);
        self.pending_collapse = None;
        self.active_selection = Some(ActiveSelection { involved, ..active });
        true
    }

    pub(crate) fn extend_active_selection(&mut self, arena: &mut TreeArena, position: Point) {
        // A live text move owns the pointer: the band is the thing being carried, so a sample must not
        // extend it. This is the whole difference between dragging a selection and selecting.
        if self.drag_source.is_some() {
            return;
        }
        if self.active_selection.is_none() {
            if let Some(pending) = self.pending_press {
                if !arena.is_valid(pending.node)
                    || !selectable(arena, pending.node)
                    || self.tracker.capture().is_some_and(|c| c != pending.node)
                {
                    self.pending_press = None;
                } else {
                    let origin = self.tracker.press_origin();
                    if let Some(anchor) = caret_for(arena, pending.node, origin) {
                        if let Some(caret) = caret_for(arena, pending.node, position) {
                            self.pending_press = None;
                            let root = self.root;
                            let active = ActiveSelection {
                                anchor_node: pending.node,
                                anchor,
                                focus_node: pending.node,
                                focus: caret,
                                granularity: pending.granularity,
                                involved: Vec::new(),
                            };
                            let involved = paint_cross_selection(arena, root, &active, &[]);
                            self.active_selection = Some(ActiveSelection { involved, ..active });
                            return;
                        }
                    }
                }
            }
        }

        if self.active_selection.is_none() && self.tracker.capture().is_none() {
            if let Some(node) = self
                .chain
                .iter()
                .map(|h| h.id)
                .filter(|id| arena.is_valid(*id) && selectable(arena, *id))
                .find(|id| !content_is_empty(arena, *id))
            {
                if let Some(caret) = caret_for(arena, node, position) {
                    let granularity = SelectionGranularity::Character;
                    self.tracker.set_capture(Some(node));
                    self.set_focus(arena, Some(node));
                    let root = self.root;
                    let active = ActiveSelection::single(node, caret, granularity);
                    let involved = paint_cross_selection(arena, root, &active, &[]);
                    self.active_selection = Some(ActiveSelection { involved, ..active });
                    return;
                }
            }
            return;
        }

        let Some(active) = self.active_selection.clone() else {
            return;
        };
        if !arena.is_valid(active.anchor_node) {
            self.clear_active_selection(arena);
            return;
        }

        if self
            .tracker
            .capture()
            .is_some_and(|c| c != active.anchor_node)
        {
            return;
        }

        let focus_node = self
            .chain
            .iter()
            .map(|h| h.id)
            .filter(|id| arena.is_valid(*id) && selectable(arena, *id))
            .find(|id| !content_is_empty(arena, *id))
            .unwrap_or(active.focus_node);
        if !arena.is_valid(focus_node) {
            return;
        }

        let Some(caret) = caret_for(arena, focus_node, position) else {
            return;
        };
        if focus_node == active.focus_node && caret == active.focus {
            return;
        }

        let root = self.root;
        let next = ActiveSelection {
            focus_node,
            focus: caret,
            ..active
        };
        let involved = paint_cross_selection(arena, root, &next, &next.involved);
        self.set_focus(arena, Some(focus_node));
        self.active_selection = Some(ActiveSelection { involved, ..next });
    }

    /// X11 middle-click paste: PRIMARY goes in at the pointer, replacing that run's selection.
    ///
    /// Linux users reach for this constantly and it is the other half of select-to-primary: without
    /// it the engine publishes a selection nothing can consume.
    pub(crate) fn paste_primary(&mut self, arena: &mut TreeArena, event: &PointerEvent) -> bool {
        if event.button != PointerButton::Middle {
            return false;
        }
        let Some(text) = self.primary.clone() else {
            return false;
        };
        let Some(node) = self.chain.iter().map(|hit| hit.id).find(|id| {
            arena.is_valid(*id)
                && arena
                    .get(*id)
                    .kind
                    .primitive()
                    .is_some_and(|primitive| primitive.editable())
        }) else {
            return false;
        };
        let Some(caret) = caret_for(arena, node, event.position) else {
            return false;
        };
        self.set_focus(arena, Some(node));
        if let Some(primitive) = arena.get(node).kind.primitive_rc() {
            primitive.set_selected_span(
                &mut arena.get_mut(node).state,
                Some(ContentSpan::new(caret, caret)),
            );
        }
        self.dispatch_paste(arena, &text)
    }

    /// Re-reads PRIMARY from the live selection. Called as input arrives, before it can clear the band.
    pub(crate) fn refresh_primary(&mut self, arena: &TreeArena) {
        if let Some(text) = self.clipboard_content_for(arena) {
            if !text.is_empty() {
                self.primary = Some(text);
            }
        }
    }

    /// Arms a text move from inside a band, keeping the band where it is.
    ///
    /// Returns whether this press became a drag of the selection, so the caller knows not to collapse.
    /// Only an editable run can give up its text, so a read-only selection drags nothing and collapses
    /// the caret as it always did — the browser agrees: you cannot drag text out of a page.
    fn begin_selection_drag(&mut self, arena: &mut TreeArena, node: NodeId) -> bool {
        if !arena.is_valid(node) {
            return false;
        }
        let Some(primitive) = arena.get(node).kind.primitive_rc() else {
            return false;
        };
        if !primitive.editable() {
            return false;
        }
        let Some(span) = primitive.selected_span(&arena.get(node).state) else {
            return false;
        };
        let (start, end) = span.normalized();
        let Some(text) = primitive
            .content()
            .and_then(|content| super::clipboard::span_text(&content, start, end))
        else {
            return false;
        };
        self.drag_source = Some(crate::input::router::DragSource {
            text,
            node,
            span: (start, end),
        });
        // The band is the drag's own preview, so it must stay painted: re-anchor the active selection
        // on the span the press had just collapsed.
        let root = self.root;
        let previous = self
            .active_selection
            .as_ref()
            .map(|active| active.involved.clone())
            .unwrap_or_default();
        let active = ActiveSelection {
            anchor_node: node,
            anchor: span.anchor,
            focus_node: node,
            focus: span.focus,
            granularity: SelectionGranularity::Character,
            involved: Vec::new(),
        };
        let involved = paint_cross_selection(arena, root, &active, &previous);
        self.active_selection = Some(ActiveSelection { involved, ..active });
        true
    }

    pub(crate) fn start_selection_drag(&mut self, arena: &mut TreeArena) -> bool {
        let Some((node, _)) = self.pending_collapse.take() else {
            return false;
        };
        self.begin_selection_drag(arena, node)
    }

    /// Drops a dragged selection at `at`: lifts the text out and puts it back where the pointer is.
    ///
    /// Deliberately limited to the run the drag started in. A cross-run drop needs a *drop target* — a
    /// container that accepts a payload — and this engine has no drag-and-drop model; faking half of
    /// one would let a drag silently delete text in a run nothing could give it back to. So a drop
    /// outside the source run moves nothing, which is also what a drag that misses should do.
    ///
    /// Returns whether text moved.
    pub(crate) fn drop_drag_source(&mut self, arena: &mut TreeArena, at: Point) -> bool {
        let Some(source) = self.drag_source.take() else {
            return false;
        };
        let keep_band = |router: &mut Self, arena: &mut TreeArena| {
            let root = router.root;
            let previous = router
                .active_selection
                .as_ref()
                .map(|active| active.involved.clone())
                .unwrap_or_default();
            let active = ActiveSelection {
                anchor_node: source.node,
                anchor: source.span.0,
                focus_node: source.node,
                focus: source.span.1,
                granularity: SelectionGranularity::Character,
                involved: Vec::new(),
            };
            let involved = paint_cross_selection(arena, root, &active, &previous);
            router.active_selection = Some(ActiveSelection { involved, ..active });
        };
        if self.focused != Some(source.node) || !arena.is_valid(source.node) {
            keep_band(self, arena);
            return false;
        }
        let Some(caret) = caret_for(arena, source.node, at) else {
            keep_band(self, arena);
            return false;
        };
        let Some(target) = super::clipboard::move_destination(source.span, caret) else {
            // Dropped inside itself: nothing moved, and the band stays exactly as it was.
            keep_band(self, arena);
            return false;
        };
        let Some(primitive) = arena.get(source.node).kind.primitive_rc() else {
            keep_band(self, arena);
            return false;
        };
        // Lift: select the span and paste nothing over it, which is one undo step and leaves the caret
        // at the span's start.
        primitive.set_selected_span(
            &mut arena.get_mut(source.node).state,
            Some(ContentSpan::new(source.span.0, source.span.1)),
        );
        if !self.dispatch_paste(arena, "") {
            keep_band(self, arena);
            return false;
        }
        // Place: the caret goes to the drop point, measured in the shortened string, and the text
        // arrives there. The moved text stays selected, as it does in every editor.
        primitive.set_selected_span(
            &mut arena.get_mut(source.node).state,
            Some(ContentSpan::new(target, target)),
        );
        if !self.dispatch_paste(arena, &source.text) {
            // The lift was the preceding edit; undo it so a failed placement
            // cannot destroy the user's only copy of the selected text.
            self.dispatch_history(arena, source.node, false);
            keep_band(self, arena);
            return false;
        }
        let moved = ActiveSelection {
            anchor_node: source.node,
            anchor: target,
            focus_node: source.node,
            focus: target + source.text.len(),
            granularity: SelectionGranularity::Character,
            involved: Vec::new(),
        };
        let root = self.root;
        let involved = paint_cross_selection(arena, root, &moved, &[]);
        self.active_selection = Some(ActiveSelection { involved, ..moved });
        true
    }

    pub(crate) fn release_selection(&mut self, arena: &mut TreeArena, click: u32) {
        if click == 0 {
            self.pending_collapse = None;
            self.pending_press = None;
            return;
        }
        if let Some(pending) = self.pending_press.take() {
            if self.active_selection.is_none()
                && arena.is_valid(pending.node)
                && selectable(arena, pending.node)
                && !content_is_empty(arena, pending.node)
            {
                let at = self.tracker.press_origin();
                if let Some(caret) = caret_for(arena, pending.node, at) {
                    self.set_focus(arena, Some(pending.node));
                    self.clear_active_selection_except(arena, pending.node);
                    let root = self.root;
                    let active = ActiveSelection::single(pending.node, caret, pending.granularity);
                    let involved = paint_cross_selection(arena, root, &active, &[]);
                    self.active_selection = Some(ActiveSelection { involved, ..active });
                }
            }
        }
        if let Some((node, caret)) = self.pending_collapse.take() {
            if arena.is_valid(node) {
                let granularity = self
                    .active_selection
                    .as_ref()
                    .filter(|a| a.anchor_node == node)
                    .map(|a| a.granularity)
                    .unwrap_or(SelectionGranularity::Character);
                let root = self.root;
                let prev = self
                    .active_selection
                    .as_ref()
                    .map(|a| a.involved.clone())
                    .unwrap_or_default();
                let active = ActiveSelection::single(node, caret, granularity);
                let involved = paint_cross_selection(arena, root, &active, &prev);
                self.active_selection = Some(ActiveSelection { involved, ..active });
            }
        }
    }

    pub(crate) fn clear_active_selection(&mut self, arena: &mut TreeArena) {
        arena.selection_memory_mut().forget_all();
        if let Some(active) = self.active_selection.take() {
            clear_selection(arena, active.anchor_node);
            clear_selection(arena, active.focus_node);
            for id in active.involved {
                clear_selection(arena, id);
            }
        }
    }

    pub(crate) fn clear_active_selection_except(&mut self, arena: &mut TreeArena, except: NodeId) {
        arena.selection_memory_mut().forget_all();
        let touches = self.active_selection.as_ref().is_some_and(|a| {
            a.anchor_node == except || a.focus_node == except || a.involved.contains(&except)
        });
        if !touches {
            self.clear_active_selection(arena);
        }
    }

    pub(crate) fn apply_key_selection(
        &mut self,
        arena: &mut TreeArena,
        node: NodeId,
        sel: ContentSpan,
    ) -> bool {
        arena.selection_memory_mut().forget_all();
        self.pending_collapse = None;
        let root = self.root;
        let prev = self
            .active_selection
            .as_ref()
            .map(|a| a.involved.clone())
            .unwrap_or_default();
        let active = ActiveSelection {
            anchor_node: node,
            anchor: sel.anchor,
            focus_node: node,
            focus: sel.focus,
            granularity: SelectionGranularity::Character,
            involved: Vec::new(),
        };
        let involved = paint_cross_selection(arena, root, &active, &prev);
        self.active_selection = Some(ActiveSelection { involved, ..active });
        true
    }

    pub(crate) fn clipboard_content_for(&self, arena: &TreeArena) -> Option<String> {
        let span_slice = |node: &crate::tree::LayoutNode| -> Option<String> {
            let primitive = node.kind.primitive()?;
            let span = primitive.selected_span(&node.state)?;
            let (s, e) = span.normalized();
            let content = primitive.content()?;
            if e > s {
                content.get(s..e).map(str::to_owned)
            } else {
                None
            }
        };
        // The binding is only a guard here: what belongs to the copy is decided per node below,
        // by the span it carries, not by the id list the gesture recorded.
        let Some(_active) = self.active_selection.as_ref() else {
            let node = self.focused?;
            if !arena.is_valid(node) {
                return None;
            }
            return span_slice(arena.get(node));
        };
        let root = self.root?;
        let mut parts: Vec<(String, bool)> = Vec::new();
        for id in selectable_order(arena, root) {
            if !arena.is_valid(id) {
                continue;
            }
            // Membership by span, not by the ids the gesture happened to touch: a row destroyed
            // and rebuilt under the same key comes back with a *new* id, so an id filter would
            // silently drop it from the copy while its band is plainly on screen. The engine keeps
            // the other half of the bargain — a node leaving the selection has its span cleared
            // (`paint_cross_selection`), so a live non-collapsed span *is* membership.
            let node = arena.get(id);
            let Some(primitive) = node.kind.primitive() else {
                continue;
            };
            let carries = primitive
                .selected_span(&node.state)
                .is_some_and(|span| !span.is_collapsed());
            if !carries {
                continue;
            }
            if let Some(part) = span_slice(node) {
                parts.push((part, primitive.flows_inline()));
            }
        }
        if parts.is_empty() {
            return None;
        }
        Some(super::clipboard::join_parts(&parts))
    }

    /// The node and byte offset the live gesture's caret currently sits at.
    ///
    /// Read-only, and only meaningful while a gesture exists: this is what a client needs to follow
    /// the caret with a scroller, and the whole reason the engine publishes it rather than the leaf
    /// geometry directly.
    pub fn selection_focus(&self) -> Option<(NodeId, usize)> {
        let active = self.active_selection.as_ref()?;
        Some((active.focus_node, active.focus))
    }

    /// Selects every selectable leaf in the document, in document order.
    ///
    /// This is Ctrl+A's browser meaning, and it is deliberately *not* the per-leaf path an earlier
    /// version of the key router used: a document-wide selection has to span runs, so every leaf gets
    /// its own full span while the router records one active selection from the first leaf's start to
    /// the last leaf's end. Copy and the cross-node reads then see one continuous run.
    ///
    /// Returns whether anything was selected.
    pub(crate) fn select_all(&mut self, arena: &mut TreeArena) -> bool {
        arena.selection_memory_mut().forget_all();
        let Some(root) = self.root else {
            return false;
        };
        let order = selectable_order(arena, root);
        let (Some(&first), Some(&last)) = (order.first(), order.last()) else {
            return false;
        };
        for &id in &order {
            let len = content_len(arena, id);
            let primitive = arena.get(id).kind.primitive_rc();
            if let Some(primitive) = primitive {
                let span = ContentSpan::new(0, len);
                primitive.set_selected_span(&mut arena.get_mut(id).state, Some(span));
            }
            arena.mark_dirty(id, DirtyFlags::PAINT);
        }
        let tail = content_len(arena, last);
        self.active_selection = Some(ActiveSelection {
            anchor_node: first,
            anchor: 0,
            focus_node: last,
            focus: tail,
            granularity: SelectionGranularity::Character,
            involved: order,
        });
        self.last_extend_trace = None;
        true
    }

    pub(crate) fn set_focus(&mut self, arena: &mut TreeArena, node: Option<NodeId>) {
        let node = node.filter(|n| arena.is_valid(*n));
        if self.focused == node {
            return;
        }
        let left = self.focused.take().filter(|n| arena.is_valid(*n));
        if let Some(old) = left {
            set_leaf_focused(arena, old, false);
            super::router::write_axis_bit(arena, old, super::router::AxisTarget::Focused, false);
            // Focus-within: the old chain's ancestors learn the owner left,
            // before the new chain writes so a shared ancestor settles.
            write_focus_within(arena, old, false);
            arena.mark_dirty(old, DirtyFlags::PAINT);
        }
        self.focused = node;
        if let Some(n) = node {
            set_leaf_focused(arena, n, true);
            super::router::write_axis_bit(arena, n, super::router::AxisTarget::Focused, true);
            write_focus_within(arena, n, true);
            arena.mark_dirty(n, DirtyFlags::PAINT);
        }
        self.key_goal_x = None;
        // Told last, once the tree already reads as focused: a handler that styles, measures or
        // queries its own box would otherwise see the state it had before the change. Blur first,
        // focus second, in the DOM's order — a handler that relays "something else is active now"
        // would be wrong the other way round.
        announce_focus(arena, left, node);
    }
}

/// Tells the two nodes that focus moved.
///
/// The slot fires on the node itself and does not bubble: focus is a node's own state, and an
/// ancestor that wants it has the `focused` axis, which carries focus-within. The typed channel is
/// the bubbling half — `dispatch_up` walks the parent chain the way every other event does — so a
/// container can observe a descendant's focus without declaring a slot for it, which is the
/// "focusin" shape without a second vocabulary.
fn announce_focus(arena: &mut TreeArena, left: Option<NodeId>, entered: Option<NodeId>) {
    for (node, focused) in [(left, false), (entered, true)] {
        let Some(id) = node else { continue };
        let info = super::event::FocusInfo { focused };
        // The typed walk borrows the arena immutably and the slot needs it mutably, so the two
        // cannot share one statement: the listeners are told first, then the slot.
        super::super::event::dispatch_up(&*arena, id, &info);
        super::router::fire(arena, id, |handlers| {
            if focused {
                handlers.fire_focus(&info)
            } else {
                handlers.fire_blur(&info)
            }
        });
    }
}

/// Focus-within: the focus owner's ancestors that declare the `focused`
/// axis learn the owner is inside them. The same single write path the
/// router uses (`write_axis_bit`); an undeclared ancestor is a no-op
/// write, so the walk needs no filter.
fn write_focus_within(arena: &mut TreeArena, node: NodeId, on: bool) {
    let mut cursor = arena.parent(node);
    while let Some(id) = cursor {
        super::router::write_axis_bit(arena, id, super::router::AxisTarget::Focused, on);
        cursor = arena.parent(id);
    }
}

#[inline(always)]
pub(crate) fn selectable(arena: &TreeArena, id: NodeId) -> bool {
    arena.is_valid(id) && arena.get(id).kind.is_selectable()
}

/// Whether the node's own content accepts editing: an editable leaf is always
/// selectable (a caret needs a span), but not the other way round.
pub(crate) fn editable(arena: &TreeArena, id: NodeId) -> bool {
    arena
        .get(id)
        .kind
        .primitive()
        .is_some_and(|primitive| primitive.editable())
}

/// The subtree's first editable leaf, depth-first in document order, or the
/// node itself when it edits. This is what a wrapper box's focus request
/// resolves to: the field inside it.
pub(crate) fn first_editable_within(arena: &TreeArena, node: NodeId) -> Option<NodeId> {
    if editable(arena, node) {
        return Some(node);
    }
    for child in arena.children(node).iter() {
        if let Some(found) = first_editable_within(arena, *child) {
            return Some(found);
        }
    }
    None
}

/// Collapses the node's caret at offset 0. A fresh focus starts at the
/// field's start; the paste path and the focus-request drain both land here.
pub(crate) fn collapse_caret_at_start(arena: &mut TreeArena, node: NodeId) {
    let Some(primitive) = arena.get(node).kind.primitive_rc() else {
        return;
    };
    primitive.set_selected_span(
        &mut arena.get_mut(node).state,
        Some(ContentSpan::new(0, 0)),
    );
}

#[inline(always)]
fn content_is_empty(arena: &TreeArena, id: NodeId) -> bool {
    arena.get(id).content().is_none_or(|s| s.is_empty())
}

#[inline(always)]
fn content_len(arena: &TreeArena, id: NodeId) -> usize {
    arena.get(id).content().map_or(0, |s| s.len())
}

fn selectable_order(arena: &TreeArena, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !arena.is_valid(id) {
            continue;
        }
        if selectable(arena, id) && !content_is_empty(arena, id) {
            out.push(id);
        }
        let children = arena.children(id);
        for &child in children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

fn single_node_span(
    arena: &TreeArena,
    active: &ActiveSelection,
    id: NodeId,
) -> Option<(ContentSpan, SelectionGranularity)> {
    let node = arena.get(id);
    let primitive = node.kind.primitive()?;
    let len = primitive.content()?.len();
    let clamp = |o: usize| o.min(len);
    let anchor = primitive
        .snap_offset(&node.state, clamp(active.anchor))
        .unwrap_or_else(|| clamp(active.anchor));
    let focus = primitive
        .snap_offset(&node.state, clamp(active.focus))
        .unwrap_or_else(|| clamp(active.focus));
    let (a, f) = primitive.expand_selection(&node.state, anchor, focus, active.granularity)?;
    Some((ContentSpan::new(a, f), active.granularity))
}

fn endpoint_span(
    arena: &TreeArena,
    active: &ActiveSelection,
    id: NodeId,
    at: usize,
    edge_at_start: bool,
) -> Option<(usize, usize)> {
    let node = arena.get(id);
    let primitive = node.kind.primitive()?;
    let len = primitive.content()?.len();
    let snapped = primitive
        .snap_offset(&node.state, at.min(len))
        .unwrap_or_else(|| at.min(len));
    let (s, e) = if edge_at_start {
        let s = if active.granularity == SelectionGranularity::Word {
            primitive
                .word_span(&node.state, snapped)
                .map(|(s, _)| s)
                .unwrap_or(snapped)
        } else {
            snapped
        };
        (s, len)
    } else {
        let e = if active.granularity == SelectionGranularity::Word {
            primitive
                .word_span(&node.state, snapped)
                .map(|(_, e)| e)
                .unwrap_or(snapped)
        } else {
            snapped
        };
        (0, e)
    };
    (e > s).then_some((s, e))
}

fn cross_ranges(
    arena: &TreeArena,
    root: Option<NodeId>,
    active: &ActiveSelection,
) -> Vec<(NodeId, ContentSpan, SelectionGranularity)> {
    // Single-node expansion (no hit root, or anchor and focus in one leaf):
    // snap both endpoints, then apply the leaf's granularity expansion —
    // exactly the per-leaf math the leaf protocol provides.
    let single_node_span = |id: NodeId| single_node_span(arena, active, id);
    let Some(root) = root else {
        if arena.is_valid(active.anchor_node) {
            if let Some((span, gran)) = single_node_span(active.anchor_node) {
                return vec![(active.anchor_node, span, gran)];
            }
        }
        return vec![];
    };
    let order = selectable_order(arena, root);
    let ia = order.iter().position(|id| *id == active.anchor_node);
    let ib = order.iter().position(|id| *id == active.focus_node);
    let (Some(ia), Some(ib)) = (ia, ib) else {
        return vec![];
    };
    if active.anchor_node == active.focus_node {
        if let Some((span, gran)) = single_node_span(active.anchor_node) {
            return vec![(active.anchor_node, span, gran)];
        }
        return vec![];
    }
    let (lo, hi) = if ia <= ib { (ia, ib) } else { (ib, ia) };
    let forward = ia <= ib;
    // Multi-node path: edge leaves are clipped to their sub-range (the word
    // boundary of the snapped endpoint toward the interior), interior leaves
    // fully covered. Mirrors the endpoint math the single-node path skips.
    let endpoint_span = |id: NodeId, at: usize, edge_at_start: bool| {
        endpoint_span(arena, active, id, at, edge_at_start)
    };
    let mut out = Vec::with_capacity(hi - lo + 1);
    for (i, id) in order.iter().copied().enumerate() {
        if i < lo || i > hi {
            continue;
        }
        let len = content_len(arena, id);
        if id == active.anchor_node {
            if let Some((s, e)) = endpoint_span(id, active.anchor, forward) {
                out.push((
                    id,
                    ContentSpan::new(if forward { s } else { e }, if forward { e } else { s }),
                    SelectionGranularity::Character,
                ));
            }
        } else if id == active.focus_node {
            if let Some((s, e)) = endpoint_span(id, active.focus, !forward) {
                out.push((
                    id,
                    ContentSpan::new(if forward { s } else { e }, if forward { e } else { s }),
                    SelectionGranularity::Character,
                ));
            }
        } else if len > 0 {
            out.push((
                id,
                if forward {
                    ContentSpan::new(0, len)
                } else {
                    ContentSpan::new(len, 0)
                },
                SelectionGranularity::Character,
            ));
        }
    }
    out
}

fn paint_cross_selection(
    arena: &mut TreeArena,
    root: Option<NodeId>,
    active: &ActiveSelection,
    prev_involved: &[NodeId],
) -> Vec<NodeId> {
    let desired = cross_ranges(arena, root, active);
    if desired.len() == 1 && desired[0].0 == active.anchor_node && active.is_single() {
        let (id, span, _gran) = desired[0];
        for prev in prev_involved {
            if *prev != id && arena.is_valid(*prev) {
                clear_selection(arena, *prev);
            }
        }
        store_span(arena, id, span);
        return vec![id];
    }
    for prev in prev_involved {
        if !desired.iter().any(|(id, _, _)| id == prev) {
            clear_selection(arena, *prev);
        }
    }
    let mut involved = Vec::with_capacity(desired.len());
    for (id, span, _gran) in desired {
        store_span(arena, id, span);
        involved.push(id);
    }
    for id in [active.anchor_node, active.focus_node] {
        if !involved.contains(&id) {
            clear_selection(arena, id);
        }
    }
    involved
}

/// Stores a span on a node's leaf and dirties paint. Collapsed spans are
/// stored too (they are caret positions the leaf may render).
fn store_span(arena: &mut TreeArena, id: NodeId, span: ContentSpan) {
    if !arena.is_valid(id) {
        return;
    }
    let primitive = match arena.get(id).kind.primitive_rc() {
        Some(p) => p,
        None => return,
    };
    primitive.set_selected_span(&mut arena.get_mut(id).state, Some(span));
    arena.mark_dirty(id, DirtyFlags::PAINT);
}

pub(crate) fn current_selection(arena: &TreeArena, node: NodeId) -> Option<ContentSpan> {
    if !arena.is_valid(node) {
        return None;
    }
    let node_ref = arena.get(node);
    let primitive = node_ref.kind.primitive()?;
    primitive.selected_span(&node_ref.state)
}

fn caret_for(arena: &TreeArena, node: NodeId, position: Point) -> Option<usize> {
    let node_ref = arena.get(node);
    let primitive = node_ref.kind.primitive()?;
    let inverse = arena.node_absolute_transform(node).inverse()?;
    let local = inverse.transform_point(position);
    primitive.caret_at(&node_ref.state, local)
}

/// Reports focus ownership to the leaf, which is the only place that can paint
/// something for the caret.
fn set_leaf_focused(arena: &mut TreeArena, node: NodeId, focused: bool) {
    let primitive = match arena.get(node).kind.primitive_rc() {
        Some(p) => p,
        None => return,
    };
    primitive.set_content_focused(&mut arena.get_mut(node).state, focused);
    if !focused {
        // Leaving the caret ends any input-method composition: the text stays, the range does not.
        primitive.end_composition(&mut arena.get_mut(node).state);
    }
}

fn clear_selection(arena: &mut TreeArena, node: NodeId) {
    if !arena.is_valid(node) {
        return;
    }
    let has_selection = {
        let node_ref = arena.get(node);
        node_ref
            .kind
            .primitive()
            .is_some_and(|p| p.selected_span(&node_ref.state).is_some())
    };
    if has_selection {
        let primitive = arena.get(node).kind.primitive_rc().unwrap();
        primitive.set_selected_span(&mut arena.get_mut(node).state, None);
        arena.mark_dirty(node, DirtyFlags::PAINT);
    }
}
