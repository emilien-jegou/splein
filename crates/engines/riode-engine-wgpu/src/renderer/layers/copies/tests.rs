// Responsibility: Pins the grid a retained composite is copied on — the region's, never the slot's.

use super::*;

/// A card-sized region at `(x, y)`.
fn card(x: f32, y: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(120.0)
        .height(90.0)
        .build()
}

/// The surface, as the copy sees it: one texel per device pixel, from the origin.
fn host() -> CopyBounds {
    CopyBounds {
        origin: Point::new(0.0, 0.0),
        texels: (320, 200),
    }
}

/// The defect this file exists for: a slot is storage, and storage that remembers where it was
/// allocated moves the copy. The grid is read from the region, so a slot born at one position and
/// asked for another copies on the *asked* grid.
///
/// Before the fix the stored origin was the grid, so a card that moved by (33, 17) stored its output
/// at `Δ = (33, 17)` and every restore reproduced that offset: one patch per card, each at the
/// position it had when its slot was allocated.
#[test]
fn the_grid_is_the_region_and_not_where_the_slot_was_born() {
    let born = card(120.0, 80.0);
    let now = card(153.0, 97.0);
    let moved = CopyBounds::of_slot(now, (120, 90));

    assert_eq!(
        (moved.origin.x, moved.origin.y),
        (now.x, now.y),
        "the copy's grid followed something other than the region it was asked for"
    );
    assert_ne!(
        (moved.origin.x, moved.origin.y),
        (born.x, born.y),
        "this fixture cannot tell the two positions apart"
    );
}

/// And the consequence: the copy covers the whole region, not the part left over from the position
/// the slot was allocated at. The old grid produced `(87, 73)` here — the region minus `Δ` — which
/// is a restore that silently leaves a band of the card as whatever the frame happened to have.
#[test]
fn a_region_that_moved_is_still_copied_whole() {
    let region = card(153.0, 97.0);
    let plan = plan(region, host(), CopyBounds::of_slot(region, (120, 90))).expect("a plan");

    assert_eq!(
        plan.extent,
        (120, 90),
        "the copy was truncated to the leftover of the region's own size"
    );
    assert_eq!(
        plan.source,
        (153, 97),
        "the source is the region in the host"
    );
    assert_eq!(
        plan.destination,
        (0, 0),
        "the destination is the region's first texel in the slot"
    );
}

/// A region that starts left of its host is *clipped*, not shifted.
///
/// The old arithmetic clamped a negative offset to zero, which moves what is copied: the host's
/// first column was read as if it were the region's first column. Clipping the interval in device
/// space keeps the two ends naming the same texels, and the part that is off the host is skipped at
/// the slot end instead.
#[test]
fn a_host_clips_the_copy_rather_than_moving_it() {
    let region = ResolvedRect::builder()
        .x(-40.0)
        .y(10.0)
        .width(120.0)
        .height(90.0)
        .build();
    let plan = plan(region, host(), CopyBounds::of_slot(region, (120, 90))).expect("a plan");

    assert_eq!(
        plan.source,
        (0, 10),
        "the source starts at the host's own left edge, and at the region's y inside it"
    );
    assert_eq!(
        plan.destination,
        (40, 0),
        "the slot skips the 40 texels that are off the host"
    );
    assert_eq!(plan.extent, (80, 90), "the visible band, and nothing more");
}

/// An interval that meets nothing is no copy at all, and the caller has to hear that as `None`
/// rather than as a zero-sized copy wgpu would reject.
#[test]
fn a_region_outside_its_host_is_no_copy() {
    let region = ResolvedRect::builder()
        .x(-200.0)
        .y(0.0)
        .width(120.0)
        .height(90.0)
        .build();
    assert!(plan(region, host(), CopyBounds::of_slot(region, (120, 90))).is_none());
}
