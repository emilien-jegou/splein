// Responsibility: Holds the content-chunk rule to the two paint-order conditions it exists for.

use super::*;

use crate::foundation::{Chain, ClipAxes, Size};

/// A box whose size does not read its content — `w="fill" h=26` — which is the boundary shape.
fn stated(arena: &mut TreeArena, children: &[NodeId]) -> NodeId {
    let mut node = LayoutNode::default();
    node.style.width = Size::Fill { weight: 1 };
    node.style.height = Size::Fixed(26.0);
    let id = arena.insert(node);
    arena.set_children(id, children.to_vec());
    id
}

/// A box that measures its content, so nothing beneath it can be baked independently.
fn measuring(arena: &mut TreeArena, children: &[NodeId]) -> NodeId {
    let mut node = LayoutNode::default();
    node.style.width = Size::Fixed(200.0);
    node.style.height = Size::Auto;
    let id = arena.insert(node);
    arena.set_children(id, children.to_vec());
    id
}

/// A leaf: nothing to bake, so a chunk around it would be bookkeeping with no content.
fn leaf(arena: &mut TreeArena) -> NodeId {
    let mut node = LayoutNode::default();
    node.style.width = Size::Fixed(8.0);
    node.style.height = Size::Fixed(8.0);
    arena.insert(node)
}

/// The child list the helper is handed, as every real caller holds one already.
fn kids_of(arena: &TreeArena, parent: NodeId) -> Vec<NodeId> {
    arena.each_child(parent).collect()
}

/// A parent with the given children, in tree order.
fn parent_of(arena: &mut TreeArena, children: &[NodeId]) -> NodeId {
    let root = arena.insert(LayoutNode::default());
    arena.set_children(root, children.to_vec());
    root
}

#[test]
fn a_stated_size_box_with_children_is_a_boundary() {
    let mut arena = TreeArena::new();
    let inner = leaf(&mut arena);
    let boxed = stated(&mut arena, &[inner]);
    let parent = parent_of(&mut arena, &[boxed]);

    let picked = content_chunk_children(&arena, parent, &kids_of(&arena, parent), false);
    assert!(
        picked.is_boundary(0),
        "a stated-size box with children is the boundary the item is about"
    );
}

/// Condition 1, the safe direction: inline content *before* a boundary paints inside the parent's
/// chunk, which is emitted before the child chunk either way, so the order is what it was.
#[test]
fn an_inline_sibling_before_a_boundary_is_left_alone() {
    let mut arena = TreeArena::new();
    let text = leaf(&mut arena);
    let inner = leaf(&mut arena);
    let boxed = stated(&mut arena, &[inner]);
    let parent = parent_of(&mut arena, &[text, boxed]);

    assert!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).is_boundary(1),
        "an inline sibling that paints first does not endanger the boundary"
    );
}

#[test]
fn a_leaf_is_not_a_boundary_because_there_is_nothing_behind_it() {
    let mut arena = TreeArena::new();
    let text = leaf(&mut arena);
    let parent = parent_of(&mut arena, &[text]);

    assert!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).is_empty(),
        "a chunk around a single node saves a walk and costs a chunk"
    );
}

#[test]
fn a_box_that_measures_its_content_is_not_a_boundary() {
    let mut arena = TreeArena::new();
    let inner = leaf(&mut arena);
    let boxed = measuring(&mut arena, &[inner]);
    let parent = parent_of(&mut arena, &[boxed]);

    assert!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).is_empty(),
        "content beneath a measuring box can move the box, so it cannot be baked independently"
    );
}

/// Condition 1, the direction that is refused: a context's own chunk is emitted before its positive-z
/// children, so an inline sibling *after* a boundary would paint under it.
#[test]
fn a_boundary_followed_by_an_inline_sibling_is_refused() {
    let mut arena = TreeArena::new();
    let inner = leaf(&mut arena);
    let boxed = stated(&mut arena, &[inner]);
    let after = leaf(&mut arena);
    let parent = parent_of(&mut arena, &[boxed, after]);

    assert!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).is_empty(),
        "the later inline sibling would paint under the boundary's content"
    );
}

/// Condition 1, the positive direction: every later sibling is a chunk root too, so tree order survives.
#[test]
fn a_run_of_boundaries_at_the_end_of_a_parent_is_allowed() {
    let mut arena = TreeArena::new();
    let first_inner = leaf(&mut arena);
    let first = stated(&mut arena, &[first_inner]);
    let second_inner = leaf(&mut arena);
    let second = stated(&mut arena, &[second_inner]);
    let parent = parent_of(&mut arena, &[first, second]);

    let picked = content_chunk_children(&arena, parent, &kids_of(&arena, parent), false);
    assert!(
        picked.is_boundary(0) && picked.is_boundary(1) && picked.count() == 2,
        "siblings that are all boundaries keep tree order among themselves"
    );
}

/// Condition 2: a `stroke=` band that stays in its parent's chunk is emitted after that chunk's
/// content but before its child chunks, so a boundary beneath it would put the band underneath.
#[test]
fn no_boundary_under_an_in_pass_band() {
    let mut arena = TreeArena::new();
    let inner = leaf(&mut arena);
    let boxed = stated(&mut arena, &[inner]);
    let parent = parent_of(&mut arena, &[boxed]);
    arena.edit_style(parent, |style| {
        style.paint.after_children = Some(Chain::default());
    });

    assert!(
        band_in_pass(&arena, parent),
        "a band with no layer and no windowed child stays in the parent's chunk"
    );
    assert!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).is_empty(),
        "the band would be painted under the boundary's content"
    );
}

/// The same band, but one child paints in a window of its own, so `layer_decision` gives the band a
/// layer over the whole subtree — and then a boundary below it is ordered correctly again.
#[test]
fn a_band_that_opens_a_layer_does_not_forbid_boundaries() {
    let mut arena = TreeArena::new();
    let inner = leaf(&mut arena);
    let boxed = stated(&mut arena, &[inner]);
    let mut clipped = LayoutNode::default();
    clipped.style.clip = ClipAxes::BOTH;
    let clipped = arena.insert(clipped);
    let parent = parent_of(&mut arena, &[boxed, clipped]);
    arena.edit_style(parent, |style| {
        style.paint.after_children = Some(Chain::default());
    });

    assert!(
        !band_in_pass(&arena, parent),
        "a windowed child forces the band into a layer, where it is a stage over everything below"
    );
    assert_eq!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).count(),
        1,
        "with the band in a layer the boundary is sound again"
    );
}

/// A band inherited from an ancestor *within the same chunk* forbids boundaries below it, and the
/// flag is what carries that: the rule itself only knows the node it is asked about.
#[test]
fn an_inherited_band_forbids_a_boundary_below_it() {
    let mut arena = TreeArena::new();
    let inner = leaf(&mut arena);
    let boxed = stated(&mut arena, &[inner]);
    let parent = parent_of(&mut arena, &[boxed]);

    assert_eq!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), false).count(),
        1
    );
    assert!(
        content_chunk_children(&arena, parent, &kids_of(&arena, parent), true).is_empty(),
        "an ancestor's in-pass band reaches this boundary too"
    );
}
