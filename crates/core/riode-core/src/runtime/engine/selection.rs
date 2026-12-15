// Responsibility: What a view can select, edit and copy — the content-selection verbs, the caret
// geometry an autoscroller needs, and the clipboard they share with the router.

use super::imports::*;

use super::Engine;

impl Engine {
    /// Current selection span on a keyed content node, if it holds one.
    pub fn selected_range(&self, key: impl Into<Key>) -> Option<ContentSpan> {
        self.with_arena(|arena, _| {
            let id = arena.node_for_key(&key.into())?;
            let node = arena.get(id);
            let primitive = node.kind.primitive()?;
            primitive.selected_span(&node.state)
        })
    }

    /// Selected substring on a keyed content node, empty when collapsed or absent.
    pub fn selected_content(&self, key: impl Into<Key>) -> Option<String> {
        self.with_arena(|arena, _| {
            let id = arena.node_for_key(&key.into())?;
            let node = arena.get(id);
            let primitive = node.kind.primitive()?;
            let span = primitive.selected_span(&node.state)?;
            let (s, e) = span.normalized();
            primitive.content_in_range(&node.state, s, e)
        })
    }

    /// Selected substrings across all painted runs, in document order.
    ///
    /// Single-run selections yield one entry; cross-run drags yield one entry
    /// per covered run (edge runs clipped to their sub-range, interior runs
    /// whole). Empty when nothing is highlighted.
    pub fn combined_selected_content(&self) -> Vec<String> {
        self.with_arena(|arena, root| {
            let mut out = Vec::new();
            let mut stack = vec![root];
            // Preorder DFS with reversed pushes keeps document order. The
            // per-node child collect below is the one owned copy the reverse
            // walk needs (CSR links are forward-only).
            while let Some(id) = stack.pop() {
                if !arena.is_valid(id) {
                    continue;
                }
                {
                    let node = arena.get(id);
                    if let Some(primitive) = node.kind.primitive() {
                        if primitive.selectable() {
                            if let Some(span) = primitive.selected_span(&node.state) {
                                let (s, e) = span.normalized();
                                if let Some(part) = primitive.content_in_range(&node.state, s, e) {
                                    if !part.is_empty() {
                                        out.push(part);
                                    }
                                }
                            }
                        }
                    }
                }
                let children = arena.children(id);
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
            out
        })
    }

    /// Programmatically sets (or clears) a keyed content node's selection.
    ///
    /// Offsets snap to content boundaries; the node repaints but never
    /// re-lays out. Returns false when the key resolves to no selectable node.
    pub fn set_selected_range(
        &mut self,
        key: impl Into<Key>,
        selection: Option<ContentSpan>,
    ) -> bool {
        let id = self.with_arena(|arena, _| arena.node_for_key(&key.into()));
        let Some(id) = id else { return false };
        let selectable = self
            .scheduler
            .arena
            .get(id)
            .kind
            .primitive()
            .is_some_and(|p| p.selectable());
        if !selectable {
            return false;
        }
        let primitive = self.scheduler.arena.get(id).kind.primitive_rc();
        if let Some(p) = primitive {
            p.set_selected_span(&mut self.scheduler.arena.get_mut(id).state, selection);
        }
        self.scheduler.arena.mark_dirty(id, DirtyFlags::PAINT);
        true
    }

    /// Selects every selectable leaf in the document — what Ctrl+A means.
    ///
    /// The chord is routed by the key chain (which returns `true` when it acts), so a client binding
    /// that wants to own the shortcut can claim it first; this is the programmatic half.
    pub fn select_all(&mut self) -> bool {
        // The router learns the root from the first event it dispatches, which makes this
        // programmatic half a silent no-op until something has been clicked or typed. An Edit menu
        // has no such event, so the root is primed here from the arena the engine already owns.
        let root = self.with_arena(|_, root| root);
        self.input.pointer.router_mut().set_root(root);
        self.input
            .pointer
            .router_mut()
            .select_all(&mut self.scheduler.arena)
    }

    /// Undoes the focused editable run's last edit.
    ///
    /// The keyboard path (`Ctrl+Z`) is the same code; this is for an Edit menu that has no key to
    /// synthesise. `false` means nothing undid — no leaf, no history, or nothing left to undo.
    pub fn undo(&mut self) -> bool {
        self.input
            .pointer
            .router_mut()
            .undo_focused(&mut self.scheduler.arena)
    }

    /// Re-applies the focused editable run's last undone edit.
    pub fn redo(&mut self) -> bool {
        self.input
            .pointer
            .router_mut()
            .redo_focused(&mut self.scheduler.arena)
    }

    /// Where the live selection's caret is, in window coordinates.
    ///
    /// The seam a client-side autoscroller needs (E4): the drag state and the wrapped caret geometry
    /// both live here, and the scrollers that would have to move live in the client, so this is the
    /// only value that lets the two meet. `None` when nothing is selected, the leaf has no caret
    /// geometry yet, or the node is gone.
    pub fn selection_caret_rect(&self) -> Option<ResolvedRect> {
        self.with_arena(|arena, _| {
            let (node, offset) = match self.input.pointer.router().selection_focus() {
                Some(focus) => focus,
                None => {
                    let node = self.input.pointer.router().focused()?;
                    if !arena.is_valid(node) {
                        return None;
                    }
                    let span = arena
                        .get(node)
                        .kind
                        .primitive()?
                        .selected_span(&arena.get(node).state)?;
                    (node, span.focus)
                }
            };
            if !arena.is_valid(node) {
                return None;
            }
            let layout_node = arena.get(node);
            let local = layout_node
                .kind
                .primitive()?
                .caret_geometry(&layout_node.state, offset)?;
            let origin = arena
                .node_absolute_transform(node)
                .transform_point(Point::new(local.x, local.y));
            Some(
                ResolvedRect::builder()
                    .x(origin.x)
                    .y(origin.y)
                    .width(local.width.max(1.0))
                    .height(local.height.max(1.0))
                    .build(),
            )
        })
    }

    /// Key of the content node owning keyboard focus, if any.
    pub fn focused_content(&self) -> Option<Key> {
        self.with_arena(|arena, _| {
            let id = self.input.pointer.router().focused()?;
            if !arena.is_valid(id) {
                return None;
            }
            arena.get(id).key.clone()
        })
    }

    /// What the internal clipboard holds, text or image, if anything was copied.
    ///
    /// The whole payload, not just the text: a paste from another app can be a picture, and this is
    /// how an app reads one.
    pub fn clipboard_payload(&self) -> Option<ClipboardPayload> {
        self.input.pointer.router().clipboard().cloned()
    }

    /// The copied text, if the clipboard holds text. `None` for an image, and for nothing copied.
    pub fn clipboard_text(&self) -> Option<String> {
        self.input
            .pointer
            .router()
            .clipboard_text()
            .map(str::to_string)
    }

    /// Replaces the clipboard, the way a copy of a picture does.
    ///
    /// Exposed because the platform reads the OS clipboard and core cannot: the runner hands what it
    /// found here, and every view reading [`use_clipboard`](crate::prelude::use_clipboard) hears it.
    pub fn set_clipboard(&mut self, payload: impl Into<ClipboardPayload>) {
        self.input.pointer.router_mut().set_clipboard(payload);
        self.publish_clipboard();
    }

    /// Copies the live selection into the internal clipboard, the way `Ctrl+C` does.
    ///
    /// Exposed because cut is copy-then-delete, and because an app with its own Edit menu needs the
    /// copy half without synthesising a key.
    pub fn copy_selection(&mut self) -> bool {
        let Some(copied) = self
            .input
            .pointer
            .router()
            .clipboard_content_for(&self.scheduler.arena)
        else {
            return false;
        };
        if copied.is_empty() {
            return false;
        }
        self.input.pointer.router_mut().set_clipboard(copied);
        true
    }

    /// Whether the focused node accepts typed text, and so whether the platform should open an
    /// input method on this window.
    ///
    /// Read once per frame by the runner: focus moves without a window event, so a value pushed
    /// only on key or pointer events would leave an IME open over a readonly view.
    pub fn wants_text_input(&self) -> bool {
        self.input
            .pointer
            .router()
            .edits_focused_content(&self.scheduler.arena)
    }

    /// Cursor shape for the platform: I-beam while hovering selectable content.
    pub fn cursor_icon(&self) -> CursorIcon {
        self.input
            .pointer
            .router()
            .cursor_icon(&self.scheduler.arena)
    }
}
