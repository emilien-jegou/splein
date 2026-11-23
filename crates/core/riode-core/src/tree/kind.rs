// Single responsibility: Node kind taxonomy and the polymorphic leaf contract.

use std::any::Any;
use std::rc::Rc;

use crate::foundation::{Constraints, Direction, IntrinsicSize, Point, ResolvedRect};
use crate::input::keyboard::KeyEvent;
use crate::input::selection::{ContentSpan, SelectionGranularity};
use crate::scene::context::PaintContext;

use crate::tree::binding::NodeBindings;
use crate::tree::flags::DirtyFlags;
use crate::tree::state::NodeState;
use crate::tree::style::NodeStyle;

/// Inputs to the measure phase: the offered constraints, which dimension
/// the intrinsic is probing, and whether the viewport resized within the
/// last few frames (content leaves may reuse nearby size buckets instead
/// of cold-shaping at every new width).
pub struct MeasureCtx {
    pub constraints: Constraints,
    pub for_height: bool,
    pub resize_window: bool,
}

/// What a same-type re-reconcile absorbed into a retained leaf.
///
/// `dirty` are the flags the engine must mark on the node; `clear_selection`
/// retires any interactive selection the old content carried.
#[derive(Clone, Copy, Default)]
pub struct LeafChange {
    pub dirty: DirtyFlags,
    pub clear_selection: bool,
}

/// The open leaf contract. One method per engine phase a leaf can participate
/// in — measure, layout refit, paint, reactive update, input selection,
/// reconcile. Defaults make every capability opt-in, so a minimal third-party
/// primitive implements `measure` and `paint` and nothing else.
pub trait Primitive {
    /// Measure phase: intrinsic size under the offered constraints.
    ///
    /// The leaf receives the node's declared style (a leaf's wrap policy keys
    /// off its width intent) and its per-node state (a content leaf caches its
    /// shaped layout there). Implementations must stay consistent for a given
    /// `(style, ctx)` pair: results are memoized by the caller.
    fn measure(&self, style: &NodeStyle, state: &mut NodeState, ctx: &MeasureCtx) -> IntrinsicSize;

    /// Measure phase: minimum content size along one axis, mirroring CSS
    /// flexbox's automatic minimum size. Defaults to the unconstrained measure.
    fn min_content(&self, style: &NodeStyle, axis: Direction) -> f32 {
        let size = self.measure(
            style,
            &mut NodeState::default(),
            &MeasureCtx {
                constraints: Constraints::UNCONSTRAINED,
                for_height: false,
                resize_window: false,
            },
        );
        if axis == Direction::Horizontal {
            size.width
        } else {
            size.height
        }
    }

    /// Layout phase: re-shape at the exact inline size the parent assigned.
    /// Only leaves whose content re-flows to width (e.g. paragraphs) do
    /// anything; the default is a no-op. `resize_window` carries the
    /// viewport-resize hint from [`MeasureCtx`].
    fn refit_to_width(
        &self,
        style: &NodeStyle,
        state: &mut NodeState,
        width: f32,
        resize_window: bool,
    ) {
        let _ = (style, state, width, resize_window);
    }

    /// Paint phase: emit display list commands for this leaf's content box.
    ///
    /// `bounds` is the local content rect (`(0,0,width,height)` of the resolved
    /// box). State gives access to the leaf's sidecar (selection, settle
    /// placement, cached layout); ctx carries the chunk and frame inputs.
    fn paint(
        &self,
        style: &NodeStyle,
        state: &mut NodeState,
        ctx: &mut PaintContext,
        bounds: ResolvedRect,
    );

    /// Update phase: absorb reactive bindings into the retained leaf.
    /// Returns whether anything changed (the caller clears selection and
    /// inserts paint dirty on `true`).
    fn update_bindings(&self, bindings: &NodeBindings) -> bool {
        let _ = bindings;
        false
    }

    /// Paint phase: update leaf-owned paint values from reactive bindings.
    /// Unlike `update_bindings`, this path must not invalidate measure/layout.
    fn update_paint_bindings(&self, bindings: &NodeBindings) -> bool {
        let _ = bindings;
        false
    }

    /// Input phase: whether this leaf hosts interactive content selection.
    fn selectable(&self) -> bool {
        false
    }

    /// Input phase: the substring this leaf presents for a selection range.
    fn content(&self) -> Option<String> {
        None
    }

    // --- Content-interaction protocol -----------------------------------
    //
    // The engine routes pointer/key/focus events; the LEAF interprets them
    // against its own content (caret hit-testing, word boundaries, visual
    // lines — all geometry the engine never sees). Every method defaults to
    // "not supported"; a leaf opts in per capability. Selection state itself
    // lives in the leaf's opaque [`NodeState::leaf_state`] slot.

    /// Maps a local point to a byte offset into this leaf's content.
    fn caret_at(&self, state: &NodeState, local: Point) -> Option<usize> {
        let _ = (state, local);
        None
    }

    /// Expands an anchor/focus pair to the selection span the leaf's
    /// granularity rules produce (word/paragraph snapping).
    fn expand_selection(
        &self,
        state: &NodeState,
        anchor: usize,
        focus: usize,
        granularity: SelectionGranularity,
    ) -> Option<(usize, usize)> {
        let _ = (state, anchor, focus, granularity);
        None
    }

    /// Snaps an offset to the nearest content boundary (grapheme edge).
    fn snap_offset(&self, state: &NodeState, offset: usize) -> Option<usize> {
        let _ = (state, offset);
        None
    }

    /// The word span containing `offset`.
    fn word_span(&self, state: &NodeState, offset: usize) -> Option<(usize, usize)> {
        let _ = (state, offset);
        None
    }

    /// Interprets a key event against this leaf's content (arrow navigation,
    /// word edges, line boundaries, select-all). Returns the new selection
    /// span plus the vertical-navigation goal x to remember (`None` resets
    /// it). `None` return: the key is not content navigation.
    fn key_on_content(
        &self,
        state: &NodeState,
        event: &KeyEvent,
        goal_x: Option<f32>,
    ) -> Option<(ContentSpan, Option<f32>)> {
        let _ = (state, event, goal_x);
        None
    }

    /// The selection span this leaf currently stores, if any.
    fn selected_span(&self, state: &NodeState) -> Option<ContentSpan> {
        let _ = state;
        None
    }

    /// Stores (or clears) this leaf's selection span.
    fn set_selected_span(&self, state: &mut NodeState, span: Option<ContentSpan>) {
        let _ = (state, span);
    }

    /// Whether this leaf's content has finished settling (no glide, no
    /// pending placement). Drives the idle-skip backstop: unsettled content
    /// keeps re-emitting until it converges.
    fn content_settled(&self, state: &NodeState) -> bool {
        let _ = state;
        true
    }

    /// The substring of this leaf's content in a normalized byte range.
    fn content_in_range(&self, state: &NodeState, start: usize, end: usize) -> Option<String> {
        let _ = (state, start, end);
        None
    }

    /// Reconcile phase: absorb a same-type replacement, returning the change
    /// it represents. `None` means "not the same type — replace the instance".
    /// Same-type detection is `as_any`-based and lives here, never in the engine.
    fn reconcile(&self, next: &dyn Primitive) -> Option<LeafChange> {
        let _ = next;
        None
    }

    /// Erased self view for same-type reconciliation.
    fn as_any(&self) -> &dyn Any;
}

#[derive(Default)]
pub enum NodeKind {
    #[default]
    Group,
    Leaf(Rc<dyn Primitive>),
}

impl NodeKind {
    #[inline(always)]
    pub fn is_group(&self) -> bool {
        matches!(self, Self::Group)
    }

    #[inline(always)]
    pub fn is_leaf(&self) -> bool {
        matches!(self, Self::Leaf(_))
    }

    #[inline(always)]
    pub fn primitive(&self) -> Option<&dyn Primitive> {
        match self {
            Self::Leaf(p) => Some(&**p),
            Self::Group => None,
        }
    }

    #[inline(always)]
    pub fn primitive_rc(&self) -> Option<Rc<dyn Primitive>> {
        match self {
            Self::Leaf(p) => Some(Rc::clone(p)),
            Self::Group => None,
        }
    }

    pub fn is_selectable(&self) -> bool {
        self.primitive().is_some_and(|p| p.selectable())
    }

    pub fn content(&self) -> Option<String> {
        self.primitive().and_then(|p| p.content())
    }
}
