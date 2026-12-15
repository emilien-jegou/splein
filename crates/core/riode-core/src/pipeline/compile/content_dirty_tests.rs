// Responsibility: Proof that a mark re-bakes the one chunk whose stream carries it, and replays the rest.

use super::imports::*;
use super::partition::Partition;
use super::{CompileRequest, CompileResult, CompileView};
use crate::foundation::{ClipAxes, Size, ZIndex};

fn boxed(y: f32) -> LayoutNode {
    let mut node = LayoutNode::default();
    node.resolved_rect = ResolvedRect::builder()
        .x(10.0)
        .y(y)
        .width(60.0)
        .height(20.0)
        .build();
    node
}

/// The page under test, and the three nodes whose owner the tests ask about.
///
/// One box of each kind the boundary rule can produce, because the lift has to stop at a different
/// node for each: `inline` is emitted by the root's own chunk, `windowed` clips and so opens a chunk
/// of its own, and `content` opens one on the content rule (a size its content cannot change) rather
/// than on a window. Its order is the rule's own constraint made visible: the inline box comes first,
/// because a boundary may not have an inline sibling painted after it.
struct Page {
    arena: TreeArena,
    root: NodeId,
    inline: NodeId,
    windowed: NodeId,
    content: NodeId,
    /// One child of each, so an edit can land inside a box rather than on it.
    inline_leaf: NodeId,
    windowed_leaf: NodeId,
    content_leaf: NodeId,
}

fn page() -> Page {
    let mut arena = TreeArena::new();
    arena.window = (200.0, 200.0);
    let mut root = boxed(0.0);
    root.style.width = Size::Fill { weight: 1 };
    root.style.height = Size::Fill { weight: 1 };
    let root = arena.insert(root);

    let inline = arena.insert(boxed(0.0));
    let mut windowed = boxed(30.0);
    windowed.style.clip = ClipAxes::BOTH;
    let windowed = arena.insert(windowed);
    let mut content = boxed(60.0);
    content.style.width = Size::Fill { weight: 1 };
    content.style.height = Size::Fixed(20.0);
    let content = arena.insert(content);

    let inline_leaf = arena.insert(boxed(5.0));
    let windowed_leaf = arena.insert(boxed(35.0));
    let content_leaf = arena.insert(boxed(65.0));
    arena.set_children(inline, vec![inline_leaf]);
    arena.set_children(windowed, vec![windowed_leaf]);
    arena.set_children(content, vec![content_leaf]);
    arena.set_children(root, vec![inline, windowed, content]);

    Page {
        arena,
        root,
        inline,
        windowed,
        content,
        inline_leaf,
        windowed_leaf,
        content_leaf,
    }
}

fn compile(page: &mut Page) -> CompileResult {
    let mut partition = Partition::default();
    compile_with(page, &mut partition)
}

fn compile_with(page: &mut Page, partition: &mut Partition) -> CompileResult {
    let mut damage = crate::render::DamageRegion::new();
    let mut scene = Scene::new();
    let result = CompileResult::compile(CompileRequest {
        arena: &mut page.arena,
        partition,
        root: page.root,
        scene: &mut scene,
        damage: &mut damage,
        view: CompileView {
            viewport: ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(200.0)
                .height(200.0)
                .build(),
            resize_window: false,
            density: 1.0,
        },
    });
    result
}

fn content_dirty(page: &Page, node: NodeId) -> bool {
    page.arena
        .get(node)
        .state
        .core
        .dirty
        .contains(DirtyFlags::CONTENT_DIRTY)
}

/// The lift lands on the chunk that emits the node, and on no ancestor of it.
///
/// This is the whole of the change: before it, a mark reached the root and every chunk above the
/// change re-emitted.
#[test]
fn a_change_stops_at_the_chunk_that_emits_it() {
    let mut page = page();
    compile(&mut page);

    page.arena.mark_dirty(page.content_leaf, DirtyFlags::PAINT);
    assert!(content_dirty(&page, page.content), "the chunk that emits it");
    assert!(!content_dirty(&page, page.root), "and nothing above it");

    compile(&mut page);
    page.arena.mark_dirty(page.inline_leaf, DirtyFlags::PAINT);
    assert!(content_dirty(&page, page.root), "an inline leaf is the root's chunk");
    assert!(!content_dirty(&page, page.content), "and not a sibling chunk's");

    compile(&mut page);
    page.arena.mark_dirty(page.windowed_leaf, DirtyFlags::PAINT);
    assert!(content_dirty(&page, page.windowed));
    assert!(!content_dirty(&page, page.root));
}

/// Nothing has told the tree which chunk owns what, so the mark takes the answer it cannot get wrong.
#[test]
fn a_mark_before_any_partition_lifts_to_the_root() {
    let mut page = page();
    page.arena.mark_dirty(page.content_leaf, DirtyFlags::PAINT);
    assert!(content_dirty(&page, page.content_leaf));
    assert!(content_dirty(&page, page.root), "the conservative lift");
}

/// The owner map is only as good as the shape it was stamped from: a boundary that moved makes it
/// describe a chunk that may no longer exist, so the frame that moved it marks conservatively and the
/// next compile — which rebuilds and re-stamps — goes back to stopping at the chunk.
#[test]
fn a_shape_change_makes_the_marks_of_that_frame_conservative() {
    let mut page = page();
    let mut partition = Partition::default();
    compile_with(&mut page, &mut partition);

    // A shape fact the boundary rule reads: this box becomes a stacking context of its own.
    page.arena
        .edit_style(page.content, |style| style.z_index = ZIndex(2));
    page.arena.mark_dirty(page.content_leaf, DirtyFlags::PAINT);
    assert!(
        content_dirty(&page, page.root),
        "the owner map predates the boundary that moved"
    );

    compile_with(&mut page, &mut partition);
    page.arena.mark_dirty(page.content_leaf, DirtyFlags::PAINT);
    assert!(content_dirty(&page, page.content));
    assert!(!content_dirty(&page, page.root));
}

/// The gate: a change inside a child chunk re-bakes that chunk while its parent's is served from
/// retention — a frame that replays one chunk while a descendant re-emits, which the old gate refused
/// by construction: every ancestor of a marked node carried the flag it read.
#[test]
fn the_replayed_chunk_is_the_parent_and_the_rebuilt_one_is_the_child() {
    let mut page = page();
    let mut partition = Partition::default();
    let first = compile_with(&mut page, &mut partition);
    assert_eq!(first.cached_chunks_reused, 0, "nothing is retained yet");

    page.arena.mark_dirty(page.content_leaf, DirtyFlags::PAINT);
    let mut damage = crate::render::DamageRegion::new();
    let mut scene = Scene::new();
    let second = CompileResult::compile(CompileRequest {
        arena: &mut page.arena,
        partition: &mut partition,
        root: page.root,
        scene: &mut scene,
        damage: &mut damage,
        view: CompileView {
            viewport: ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(200.0)
                .height(200.0)
                .build(),
            resize_window: false,
            density: 1.0,
        },
    });

    assert!(
        second.cached_chunks_reused >= 2,
        "the root and the untouched sibling replay: {}",
        second.cached_chunks_reused
    );
    let freshness = |node: NodeId| {
        scene
            .iter()
            .find(|chunk| chunk.trace_owner == Some(node.packed()))
            .unwrap_or_else(|| panic!("no chunk for {node:?}"))
            .fresh
    };
    assert!(!freshness(page.root), "the page chunk replayed");
    assert!(!freshness(page.windowed), "so did the untouched sibling");
    assert!(freshness(page.content), "and the changed box re-emitted");
}
