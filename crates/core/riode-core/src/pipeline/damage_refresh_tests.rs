// Responsibility: Proof that a paint-only frame lifts each ancestor's bounds once, over the whole set
// of dirty subtrees rather than once per dirty node.

//! The repair exists because a paint-only walk leaves `subtree_bounds` stale above the subtrees it
//! entered, and the next frame's prune reads those memos. It used to run per dirty node, which is
//! O(dirty × ancestors × siblings): the page below — one column of rows, every row changed — re-unioned
//! the same thousand children once per row. What the two tests hold is that the deduplicated pass
//! still produces the answer the expensive one did: a parent sees every dirty child, and a grandparent
//! sees the parent's new value rather than the one it had before the repair.

use super::super::imports::*;
use super::{DamageOptions, DamagePlan};

const ROWS: usize = 64;
const ROW_HEIGHT: f32 = 10.0;
const SHIFT: f32 = 30.0;

struct Page {
    arena: TreeArena,
    root: NodeId,
    column: NodeId,
    rows: Vec<NodeId>,
}

fn rect(y: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(y)
        .width(100.0)
        .height(ROW_HEIGHT)
        .build()
}

fn page() -> Page {
    let mut arena = TreeArena::new();
    arena.window = (200.0, 800.0);
    let root = arena.insert(LayoutNode::default());
    let column = arena.insert(LayoutNode::default());
    let rows: Vec<NodeId> = (0..ROWS)
        .map(|index| {
            let mut row = LayoutNode::default();
            row.resolved_rect = rect(index as f32 * ROW_HEIGHT);
            arena.insert(row)
        })
        .collect();
    arena.set_children(column, rows.clone());
    arena.set_children(root, vec![column]);
    Page {
        arena,
        root,
        column,
        rows,
    }
}

fn laid_out_frame(page: &mut Page) {
    DamagePlan::compute(
        &mut page.arena,
        page.root,
        Vec::new(),
        &[],
        DamageOptions {
            laid_out: true,
            scale_factor: 1.0,
        },
    );
}

/// Moves every row and takes the paint-only path — the frame the repair runs on.
fn every_row_moved(page: &mut Page) {
    let mut dirty = Vec::new();
    for (index, &row) in page.rows.clone().iter().enumerate() {
        page.arena
            .set_resolved_rect(row, rect(index as f32 * ROW_HEIGHT + SHIFT));
        page.arena.mark_dirty(row, DirtyFlags::PAINT);
        dirty.push(row);
    }
    DamagePlan::compute(
        &mut page.arena,
        page.root,
        Vec::new(),
        &dirty,
        DamageOptions {
            laid_out: false,
            scale_factor: 1.0,
        },
    );
}

fn subtree_bounds(page: &Page, id: NodeId) -> ResolvedRect {
    page.arena.get(id).state.paint.subtree_bounds
}

/// The gate: the column's bounds cover the last row's new position, not only the first one a pass
/// happened to look at.
#[test]
fn a_parent_covers_every_dirty_child_after_a_paint_only_frame() {
    let mut page = page();
    laid_out_frame(&mut page);
    every_row_moved(&mut page);

    let column = subtree_bounds(&page, page.column);
    let last = subtree_bounds(&page, *page.rows.last().expect("rows"));
    assert!(
        column.y + column.height >= last.y + last.height,
        "the column ends where its last row does: column {:?}, last row {:?}",
        column,
        last
    );
    assert!(
        column.height >= ROWS as f32 * ROW_HEIGHT,
        "and it spans the whole list: {:?}",
        column
    );
}

/// And the lift reaches past the parent: a grandparent's union has to see the value the repair wrote,
/// which is why the pass runs deepest first.
#[test]
fn the_lift_reaches_a_grandparent() {
    let mut page = page();
    laid_out_frame(&mut page);
    every_row_moved(&mut page);

    let column = subtree_bounds(&page, page.column);
    let root = subtree_bounds(&page, page.root);
    assert!(
        root.y + root.height >= column.y + column.height,
        "the root ends where its column does: root {:?}, column {:?}, last row {:?}",
        root,
        column,
        subtree_bounds(&page, *page.rows.last().expect("rows"))
    );
}
