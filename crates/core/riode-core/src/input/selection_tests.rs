// Responsibility: Proves a copy reads the live spans rather than the ids a gesture happened to touch, including across a remount.

use super::router::PointerRouter;
use super::selection::ActiveSelection;
use super::selection::ContentSpan;
use super::selection::SelectionGranularity;
use super::super::foundation::{IntrinsicSize, ResolvedRect};
use super::super::scene::PaintContext;
use super::super::tree::{
    LayoutNode, MeasureCtx, NodeId, NodeKind, NodeState, NodeStyle, Primitive, TreeArena,
};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// A selectable run with no layout and no paint.
///
/// The span lives inside the leaf rather than in the node state on purpose: it means a test can
/// place one without building a leaf slot, and it makes the remount case honest — a rebuilt node
/// carries whatever span was handed to *it*, exactly as the selection memory does.
#[derive(Default)]
pub(super) struct Run {
    text: &'static str,
    span: RefCell<Option<ContentSpan>>,
    inline: bool,
}

impl Run {
    pub(super) fn new(text: &'static str, span: Option<ContentSpan>) -> Rc<Self> {
        Rc::new(Self {
            text,
            span: RefCell::new(span),
            inline: false,
        })
    }

    /// A run that continues the line its neighbours are on, which is what a copy has to know.
    fn inline(text: &'static str, span: Option<ContentSpan>) -> Rc<Self> {
        Rc::new(Self {
            text,
            span: RefCell::new(span),
            inline: true,
        })
    }
}

impl Primitive for Run {
    fn measure(&self, _style: &NodeStyle, _state: &mut NodeState, _ctx: &MeasureCtx) -> IntrinsicSize {
        IntrinsicSize::default()
    }

    fn paint(
        &self,
        _style: &NodeStyle,
        _state: &mut NodeState,
        _ctx: &mut PaintContext,
        _bounds: ResolvedRect,
    ) {
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn selectable(&self) -> bool {
        true
    }

    fn editable(&self) -> bool {
        true
    }

    fn content(&self) -> Option<String> {
        Some(self.text.to_string())
    }

    fn selected_span(&self, _state: &NodeState) -> Option<ContentSpan> {
        *self.span.borrow()
    }

    fn set_selected_span(&self, _state: &mut NodeState, span: Option<ContentSpan>) {
        *self.span.borrow_mut() = span;
    }

    fn flows_inline(&self) -> bool {
        self.inline
    }
}

#[test]
fn selected_band_drag_is_armed_only_when_drag_start_is_dispatched() {
    let (mut arena, root, ids) = document(&[("text", Some(ContentSpan::new(0, 4)))]);
    let node = ids[0];
    let mut router = PointerRouter::new();
    router.root = Some(root);
    router.pending_collapse = Some((node, 2));
    router.active_selection = Some(ActiveSelection {
        anchor_node: node,
        anchor: 0,
        focus_node: node,
        focus: 4,
        granularity: SelectionGranularity::Character,
        involved: vec![node],
    });

    assert!(router.start_selection_drag(&mut arena));
    assert_eq!(
        router.drag_source().map(|source| source.text.as_str()),
        Some("text")
    );
}

/// A root with `rows` leaves under it, in document order.
fn document(rows: &[(&'static str, Option<ContentSpan>)]) -> (TreeArena, NodeId, Vec<NodeId>) {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let mut ids = Vec::new();
    for (text, span) in rows {
        let leaf = Run::new(text, *span);
        let id = arena.insert(LayoutNode::new(NodeKind::Leaf(leaf)));
        ids.push(id);
    }
    arena.set_children(root, ids.clone());
    (arena, root, ids)
}

/// A router whose whole document is one selection from the first row to the last.
fn selecting(root: NodeId, root_ids: &[NodeId]) -> PointerRouter {
    let mut router = PointerRouter::new();
    let first = *root_ids.first().expect("a document to select");
    let last = *root_ids.last().expect("a document to select");
    router.root = Some(root);
    router.active_selection = Some(ActiveSelection {
        anchor_node: first,
        anchor: 0,
        focus_node: last,
        focus: usize::MAX,
        granularity: SelectionGranularity::Character,
        involved: root_ids.to_vec(),
    });
    router
}

/// §13.5's separator rule end to end: a paragraph made of styled runs copies as one line, and two
/// blocks copy one per line. The default `Run` is a block, so the existing tests already pin the
/// block half; this is the inline half.
#[test]
fn inline_runs_copy_as_one_line_and_blocks_do_not() {
    let mut arena = TreeArena::default();
    let root = arena.insert(LayoutNode::new(NodeKind::Group));
    let ids: Vec<NodeId> = [
        Run::inline("Hello, ", Some(ContentSpan::new(0, 7))),
        Run::inline("world", Some(ContentSpan::new(0, 5))),
        Run::new("second", Some(ContentSpan::new(0, 6))),
    ]
    .into_iter()
    .map(|run| arena.insert(LayoutNode::new(NodeKind::Leaf(run))))
    .collect();
    arena.set_children(root, ids.clone());
    let router = selecting(root, &ids);
    assert_eq!(
        router.clipboard_content_for(&arena).as_deref(),
        Some("Hello, world\nsecond"),
        "two inline runs are one line; a block after them starts a new one"
    );
}

/// §13.5's ladder, as a table: one click is a character, two a word, three a paragraph, and the
/// document is the router's answer above three — not a fourth granularity.
#[test]
fn the_click_ladder_is_character_word_paragraph() {
    assert_eq!(super::selection::ladder(0), SelectionGranularity::Character);
    assert_eq!(super::selection::ladder(1), SelectionGranularity::Word);
    assert_eq!(
        super::selection::ladder(2),
        SelectionGranularity::Paragraph,
        "a triple-click is a paragraph, unchanged from before the ladder was written down"
    );
    assert_ne!(
        super::selection::ladder(3),
        SelectionGranularity::Line,
        "line is deliberately off the ladder"
    );
}

#[test]
fn a_copy_reads_every_live_span_in_document_order() {
    let (arena, root, ids) = document(&[
        ("alpha", Some(ContentSpan::new(0, 5))),
        ("beta", Some(ContentSpan::new(1, 3))),
        ("gamma", Some(ContentSpan::new(0, 5))),
    ]);
    let router = selecting(root, &ids);
    assert_eq!(
        router.clipboard_content_for(&arena).as_deref(),
        Some("alpha\net\ngamma")
    );
}

#[test]
fn a_collapsed_span_is_a_caret_and_contributes_nothing() {
    let (arena, root, ids) = document(&[
        ("alpha", Some(ContentSpan::new(2, 2))),
        ("beta", Some(ContentSpan::new(0, 4))),
    ]);
    let router = selecting(root, &ids);
    assert_eq!(
        router.clipboard_content_for(&arena).as_deref(),
        Some("beta"),
        "a collapsed span is a caret position, not a range"
    );
}

/// The case the old id-based filter got wrong: a row that was destroyed and rebuilt under the same
/// key comes back with a *new* id. Its band is on screen, so the copy has to include it.
#[test]
fn a_remounted_row_is_copied_even_though_its_id_changed() {
    let (mut arena, root, ids) = document(&[
        ("alpha", Some(ContentSpan::new(0, 5))),
        ("beta", Some(ContentSpan::new(0, 4))),
        ("gamma", Some(ContentSpan::new(0, 5))),
    ]);
    let router = selecting(root, &ids);
    // The middle row dies and the same key comes back holding the span the memory handed it.
    let rebuilt = Run::new("beta", Some(ContentSpan::new(0, 4)));
    let new_id = arena.insert(LayoutNode::new(NodeKind::Leaf(rebuilt)));
    arena.set_children(root, vec![ids[0], new_id, ids[2]]);
    assert_ne!(new_id, ids[1], "a rebuild is a new node id");
    assert_eq!(
        router.clipboard_content_for(&arena).as_deref(),
        Some("alpha\nbeta\ngamma"),
        "the restored band is part of the selection and must copy"
    );
}

/// The other side of the same rule: a node that carries no span is not in the selection, whatever
/// the stale id list says.
#[test]
fn a_node_with_no_span_is_not_copied() {
    let (arena, root, ids) = document(&[
        ("alpha", Some(ContentSpan::new(0, 5))),
        ("beta", None),
    ]);
    let router = selecting(root, &ids);
    assert_eq!(router.clipboard_content_for(&arena).as_deref(), Some("alpha"));
}

#[test]
fn an_empty_document_copies_nothing() {
    let (arena, root, _) = document(&[("alpha", None)]);
    let mut router = PointerRouter::new();
    router.root = Some(root);
    assert_eq!(router.clipboard_content_for(&arena), None);
}

// ── Focus-within: the wrapper box sees the focus owner inside it ─────────

use super::super::dsl::axis::{AxisBits, Axes, FOCUSED};
