// Responsibility: The occupancy rules — pinned cells first, the cross axis grows, and a refusal falls
// back to the cursor.

use super::*;
use crate::foundation::{At, Span};

fn want(main_span: usize, cross_span: usize) -> Want {
    Want {
        main_span,
        cross_span,
        at_main: None,
        at_cross: None,
    }
}

fn pinned(at_main: Option<usize>, at_cross: Option<usize>) -> Want {
    Want {
        main_span: 1,
        cross_span: 1,
        at_main,
        at_cross,
    }
}

/// The cell each child took, as `(main, cross)` pairs — the read every test below is about.
fn cells(grid: &Grid, count: usize) -> Vec<(usize, usize)> {
    (0..count)
        .map(|item| {
            let place = grid.place(item);
            (place.main, place.cross)
        })
        .collect()
}

#[test]
fn sequential_placement_fills_a_line_then_starts_the_next() {
    let grid = plan(3, None, &[want(1, 1); 5], Pack::Sequential);
    assert_eq!(
        cells(&grid, 5),
        vec![(0, 0), (1, 0), (2, 0), (0, 1), (1, 1)]
    );
    assert_eq!(grid.cross(), 2);
}

#[test]
fn a_span_takes_several_cells_and_the_next_child_goes_after_it() {
    let grid = plan(
        3,
        None,
        &[want(2, 1), want(1, 1), want(1, 1), want(1, 1)],
        Pack::Sequential,
    );
    assert_eq!(cells(&grid, 4), vec![(0, 0), (2, 0), (0, 1), (1, 1)]);
}

/// `dense` restarts the cursor, so a cell an earlier child skipped is offered to a later one; the
/// sequential cursor walks past it and leaves it for nobody.
#[test]
fn dense_reuses_a_cell_the_sequential_cursor_walked_past() {
    let wants = [pinned(Some(1), Some(0)), want(2, 1), want(1, 1)];
    let sequential = plan(3, None, &wants, Pack::Sequential);
    assert_eq!(cells(&sequential, 3), vec![(1, 0), (0, 1), (2, 1)]);
    let dense = plan(3, None, &wants, Pack::Dense);
    // The third child takes the leading cell the second one could not fit into.
    assert_eq!(cells(&dense, 3), vec![(1, 0), (0, 1), (0, 0)]);
}

#[test]
fn a_pinned_cell_is_reserved_before_automatic_placement() {
    // The third child pins the last cell, so the two automatic children take the rest of the line.
    let grid = plan(
        3,
        None,
        &[want(1, 1), want(1, 1), pinned(Some(2), Some(0))],
        Pack::Sequential,
    );
    assert_eq!(cells(&grid, 3), vec![(0, 0), (1, 0), (2, 0)]);
    assert!(grid.refusals().is_empty());
}

/// One stated coordinate places a box among its neighbours rather than ahead of them: the cursor
/// still says *when*, so the box that comes first keeps the cell beside it.
#[test]
fn one_pinned_axis_leaves_the_other_to_placement() {
    // Column zero, next free line — the first child already took column zero of line zero.
    let grid = plan(
        2,
        None,
        &[want(1, 1), pinned(Some(0), None)],
        Pack::Sequential,
    );
    assert_eq!(cells(&grid, 2), vec![(0, 0), (0, 1)]);
    // The same statement, with the pinned box first: it takes column zero of the first line.
    let grid = plan(
        2,
        None,
        &[pinned(Some(0), None), want(1, 1)],
        Pack::Sequential,
    );
    assert_eq!(cells(&grid, 2), vec![(0, 0), (1, 0)]);
}

#[test]
fn two_children_at_one_cell_refuses_the_later_one() {
    let grid = plan(
        2,
        None,
        &[pinned(Some(1), Some(0)), pinned(Some(1), Some(0))],
        Pack::Sequential,
    );
    assert_eq!(grid.place(0).main, 1);
    // The second is told, and placed by the cursor rather than on top of its sibling.
    assert_eq!(grid.refusals(), &[(1, Refusal::Taken)]);
    assert_eq!(grid.place(1).main, 0);
}

#[test]
fn a_span_wider_than_the_grid_is_trimmed_and_refused() {
    let grid = plan(3, None, &[want(4, 1)], Pack::Sequential);
    assert_eq!(grid.place(0).main_span, 3);
    assert_eq!(grid.refusals(), &[(0, Refusal::WiderThanTracks)]);
}

#[test]
fn a_pinned_line_with_no_room_is_refused_rather_than_growing_a_track() {
    // Line zero is taken, so a child pinned to it cannot be honoured: the main axis is bounded by
    // the stated list, and a line with no room is not a reason to invent one.
    let grid = plan(
        1,
        None,
        &[pinned(Some(0), Some(0)), pinned(None, Some(0))],
        Pack::Sequential,
    );
    assert_eq!(grid.refusals(), &[(1, Refusal::NoRoom)]);
    // It is placed by the cursor rather than on top of its sibling.
    assert_eq!(grid.place(1).cross, 1);
}

#[test]
fn a_row_holds_every_child_whose_cell_touches_it() {
    // One child covering two cross tracks appears in both, which is what the band pass reads.
    let grid = plan(2, None, &[want(1, 2), want(1, 1)], Pack::Sequential);
    assert_eq!(grid.row(0), &[0, 1]);
    assert_eq!(grid.row(1), &[0]);
}

/// The physical pair, projected onto a flow's axes.
#[test]
fn a_slot_is_physical_and_the_direction_decides_which_half_is_main() {
    let slot = Slot {
        span: Span::new(2, 3),
        at: At::new(Some(0), Some(1)),
    };
    let horizontal = wants(&[slot], Direction::Horizontal);
    assert_eq!((horizontal[0].main_span, horizontal[0].cross_span), (2, 3));
    let vertical = wants(&[slot], Direction::Vertical);
    assert_eq!((vertical[0].main_span, vertical[0].cross_span), (3, 2));
    assert_eq!(vertical[0].at_main, Some(1));
    assert_eq!(vertical[0].at_cross, Some(0));
}

/// A stated cross axis is a bound, and a child past it is *layout overflow* rather than a track the
/// container pretends to own.
///
/// The line still exists — a box with no line is a box that vanished — so the count is what says the
/// structure was exceeded: `cols=3 rows=3` with ten children owes exactly one overflow line.
#[test]
fn a_child_past_the_stated_cross_tracks_is_overflow() {
    let ten = [want(1, 1); 10];
    let bounded = plan(3, Some(3), &ten, Pack::Sequential);
    // Nine cells are the structure; the tenth starts on the fourth line.
    assert_eq!(bounded.place(9).cross, 3);
    assert_eq!(bounded.overflowed(), 1);
    // The same ten with no stated cross axis grow as they need to, and nothing overflowed.
    let unbounded = plan(3, None, &ten, Pack::Sequential);
    assert_eq!(unbounded.place(9).cross, 3);
    assert_eq!(unbounded.overflowed(), 0);
    // A span that *crosses* the bound overflows as soon as its cell starts there, which is the same
    // question: the structure is not tall enough for the box.
    let crossing = plan(1, Some(2), &[want(1, 2), want(1, 1)], Pack::Sequential);
    assert_eq!(crossing.overflowed(), 1);
}

/// The reading order is the tree order; `pack=` and `at=` are the two things that part them.
#[test]
fn a_pack_that_reorders_children_says_how_many_it_moved() {
    // The plain case diverges by nothing: the cells run in declaration order.
    let plain = [want(1, 1); 4];
    assert_eq!(plan(2, None, &plain, Pack::Sequential).displaced(), 0);
    // A first child pinned to the second line leaves the first line to the child after it, which is
    // then read before the box that was written before it.
    let pinned_late = [pinned(Some(0), Some(1)), want(1, 1)];
    assert!(plan(3, None, &pinned_late, Pack::Sequential).displaced() > 0);
    // `dense` fills the cell a wide child left behind, so the third child moves ahead of the second.
    let hole = [want(2, 1), want(2, 1), want(1, 1)];
    assert_eq!(plan(3, None, &hole, Pack::Sequential).displaced(), 0);
    assert!(plan(3, None, &hole, Pack::Dense).displaced() > 0);
}
