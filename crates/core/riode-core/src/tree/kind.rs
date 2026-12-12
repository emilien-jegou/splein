// Single responsibility: Node kind taxonomy and the polymorphic leaf contract.

use std::any::Any;
use std::rc::Rc;

use crate::foundation::{
    Baseline, Constraints, Direction, IntrinsicSize, Point, ResolvedRect,
};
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

/// What a leaf's reactive config change asks the frame to redo.
///
/// A leaf owns values of two weights. A colour, a shadow, an opacity are paint: re-applying one
/// redraws the same box. A run size, a weight, a wrap mode are shape: the box itself is computed
/// from them, so re-applying one has to re-measure and re-lay-out. A leaf reports which it did
/// rather than the engine guessing from the attribute name, because only the leaf knows which of
/// its inputs it reads at shaping time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrimitiveDirt {
    #[default]
    None,
    Paint,
    Shape,
}

impl PrimitiveDirt {
    /// Whether the leaf moved at all.
    pub fn changed(self) -> bool {
        self != PrimitiveDirt::None
    }

    /// The node flags the frame has to redo.
    pub fn flags(self) -> DirtyFlags {
        match self {
            PrimitiveDirt::None => DirtyFlags::NONE,
            PrimitiveDirt::Paint => DirtyFlags::PAINT,
            PrimitiveDirt::Shape => DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT,
        }
    }
}

/// What one editing key did to a leaf's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditOutcome {
    /// Whether the content itself changed. Changed content must re-measure; a caret move must not.
    pub changed: bool,
    /// Where the selection is left.
    pub span: ContentSpan,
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
                for_height: axis == Direction::Vertical,
                resize_window: false,
            },
        );
        if axis == Direction::Horizontal {
            size.width.get()
        } else {
            size.height.get()
        }
    }

    /// Measure phase: the typographic baselines of this leaf's content.
    ///
    /// Both numbers are distances from the content box's top edge, because that is the only origin a
    /// parent can use: the parent knows where the box starts, not where the type inside it does. A
    /// leaf that has no type — a box, an image, an empty field — answers `None`, and a container
    /// aligning baselines then falls back to its trailing margin edge (CSS synthesises a baseline for
    /// a replaced box the same way, and a rule is better than a zero).
    ///
    /// The answer describes the leaf's *current* shaped content, so it is only meaningful after
    /// `measure`: a paragraph's baseline moves when it is re-wrapped, and the placement pass that
    /// asks this question has already measured the box at the width it is about to be given.
    fn baseline(&self, style: &NodeStyle, state: &NodeState) -> Option<Baseline> {
        let _ = (style, state);
        None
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

    /// Bounds phase: how far past its content box this leaf's paint reaches, in logical px.
    ///
    /// A glyph run is not its box: a shadow is an offset plus `3σ` plus spread, out in every
    /// direction, and the bounds the engine keeps are what decide a chunk's viewport cull and a
    /// damage rect. A leaf that paints outside its box and does not say so here is painted and then
    /// not repaired — the smear and the clipped shadow both live in that gap.
    ///
    /// It is asked here rather than read off the emitted commands because those are chunk-local and
    /// carry no transform: by the time a `DrawGlyphs` exists, the frame that could place its ink is
    /// gone.
    fn ink_reach(&self, style: &NodeStyle, state: &NodeState) -> f32 {
        let _ = (style, state);
        0.0
    }

    /// Update phase: absorb reactive bindings into the retained leaf.
    /// Returns whether anything changed (the caller clears selection and
    /// inserts paint dirty on `true`).
    fn update_bindings(&self, bindings: &NodeBindings) -> bool {
        let _ = bindings;
        false
    }

    /// Paint phase: update leaf-owned values from reactive bindings. A leaf reports whether what
    /// moved is paint or shape: drawing re-shaped glyphs into the old measured box is exactly what
    /// this return value exists to prevent.
    fn update_paint_bindings(&self, bindings: &NodeBindings) -> PrimitiveDirt {
        let _ = bindings;
        PrimitiveDirt::None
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

    /// Whether this leaf hosts clickable content (T5.3: styled spans with
    /// `on:click` handlers). Only a leaf that answers yes is a click target
    /// when it has no handlers of its own.
    fn has_clickable_content(&self) -> bool {
        false
    }

    /// Interprets a click at a leaf-local point against the leaf's content:
    /// fires the handler of the span containing the clicked byte, if any.
    /// Returns whether a handler fired; a `false` keeps today's behaviour
    /// (selection, burst counting) untouched.
    fn click_content_at(&self, state: &NodeState, local: Point, click: &crate::input::ClickInfo) -> bool {
        let _ = (state, local, click);
        false
    }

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

    /// Applies one platform composition step (an input method's preedit/commit) to this leaf.
    ///
    /// Same contract as [`Primitive::edit_content`] — `None` means "this leaf does not take typed
    /// text" — because it is the other half of the same capability: a leaf that accepts a keystroke
    /// but not a composition would be a text field that works for Latin and breaks for everything
    /// else. The composing text goes straight into the leaf's content (see [`Composition`]), so the
    /// returned span is an ordinary content offset.
    fn compose(
        &self,
        state: &mut NodeState,
        event: &crate::input::Composition,
    ) -> Option<EditOutcome> {
        let _ = (state, event);
        None
    }

    /// Records which side of a wrap boundary the caret is on.
    ///
    /// Only a leaf that wraps has an ambiguity to resolve, so the default is silence: a node that
    /// does not implement it simply never reports a different caret for the same offset.
    fn set_caret_affinity(
        &self,
        state: &mut NodeState,
        affinity: crate::input::CaretAffinity,
    ) {
        let _ = (state, affinity);
    }

    /// Undoes the run's last edit, when it keeps a history at all.
    ///
    /// `None` means "this leaf has no history", which is every readonly run and every leaf that
    /// merely displays text. `Some` with `changed: false` means the run *does* keep a history and
    /// there was nothing to undo — a `Ctrl+Z` in a fresh field is still the field's key, not the
    /// app's shortcut.
    fn undo(&self, state: &mut NodeState) -> Option<EditOutcome> {
        let _ = state;
        None
    }

    /// Re-applies an edit `undo` walked away from.
    fn redo(&self, state: &mut NodeState) -> Option<EditOutcome> {
        let _ = state;
        None
    }

    /// Ends a live composition, keeping the text it already wrote.
    ///
    /// Called when the caret leaves a leaf. The platform promises a commit before focus moves, but
    /// a window that loses focus mid-composition has nobody to ask, and a range left behind would
    /// make the *next* composition over that run replace text the user already saw committed.
    fn end_composition(&self, state: &mut NodeState) {
        let _ = state;
    }

    /// Whether this leaf accepts typed text at all.
    ///
    /// The platform asks this before opening an input method, so it must be answerable without an
    /// event: it is the leaf's own declaration, not a state of the current gesture.
    fn editable(&self) -> bool {
        false
    }

    /// Interprets an editing key against this leaf's content.
    ///
    /// Separate from [`Primitive::key_on_content`] because the two have different costs and different
    /// owners: navigation only reads, while editing *mutates* the leaf's content and must tell the
    /// caller to re-measure. `None` means "this leaf does not edit" — every readonly run, which is
    /// almost all of them.
    fn edit_content(&self, state: &mut NodeState, event: &KeyEvent) -> Option<EditOutcome> {
        let _ = (state, event);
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

    /// The caret's rect inside this leaf's content box for byte `offset`, in content-local
    /// coordinates.
    ///
    /// Read-only geometry for a client that has to follow a live caret — selection autoscroll is the
    /// case that forced it: the scroller that must move lives in the client, and only the leaf knows
    /// where a wrapped caret actually is. `None` when the leaf has no geometry for that offset.
    fn caret_geometry(&self, state: &NodeState, offset: usize) -> Option<ResolvedRect> {
        let _ = (state, offset);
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

    /// Reports whether this leaf is the live content-selection owner.
    ///
    /// A leaf that paints something for the caret needs the flag in its own
    /// state: paint runs from the retained chunk and never sees the router.
    fn set_content_focused(&self, state: &mut NodeState, focused: bool) {
        let _ = (state, focused);
    }

    /// Whether this leaf's content has finished settling (no glide, no
    /// pending placement). Drives the idle-skip backstop: unsettled content
    /// keeps re-emitting until it converges.
    fn content_settled(&self, state: &NodeState) -> bool {
        let _ = state;
        true
    }

    /// Whether this leaf continues the line its neighbours are on.
    ///
    /// Concatenation, not layout: a Riode leaf is always its own box, so nothing here moves anything.
    /// What it decides is how a document-wide copy joins this leaf to the next one — `""` for an
    /// inline run, a line break for a block — which is the one thing a copy of two styled spans in a
    /// paragraph and a copy of two paragraphs must disagree about. A block by default, because a
    /// standalone `<text>` is a block in every document that has ever used one.
    fn flows_inline(&self) -> bool {
        false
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
