// Responsibility: What one layout pass learns about each child before it divides the space — its
// desired main size, its floor, its stated bounds, and its cross-axis slot.

//! The prep pass for one container: gather, per child, everything the allocators and the band path
//! need, so placement never reaches back into a style mid-division.
//!
//! Nothing here divides anything. The order matters and is the contract: the cross axis is resolved
//! first (a child's main size can depend on how wide it was made), then the main-axis facts are
//! recorded against that resolved cross size — which is why a `fit` child measured at a different
//! width answers a different main size, and why this pass is the only place that may measure.
//!
//! Two facts are recorded per child that used to be applied later, at the rect: its **content
//! floor** and what its author **stated** (`min_w`/`max_w`). Both now reach the allocator, so a
//! bound takes part in the division instead of trimming the result — a `max_w` that arrives after
//! the split leaves a gap where the box stopped, and the sibling never sees the room.

use smallvec::SmallVec;

use super::allocate_cross::{
    child_alignment, child_justification, resolve_child_cross, CrossMargins,
};
use super::allocate_main::Stated;
use super::desired::{compute_child_desired, compute_child_desired_for_height};
use super::imports::*;
use super::measure::compute_intrinsic_with_constraints;
use super::min_size::compute_min_size;

pub(crate) struct AxisInput<'a> {
    pub(crate) arena: &'a mut TreeArena,
    pub(crate) normal: &'a [NodeId],
    pub(crate) dir: Direction,
    pub(crate) content: (f32, f32),
    pub(crate) pad: Padding,
    pub(crate) align: Alignment,
}

pub(crate) struct AxisPrep {
    pub(crate) cross_content: SmallVec<[f32; 8]>,
    pub(crate) cross_offset: SmallVec<[f32; 8]>,
    pub(crate) desired_main: SmallVec<[f32; 8]>,
    pub(crate) is_fills: SmallVec<[bool; 8]>,
    /// The share of the main axis each child's *size* claims (`w="fill(2)"` is 2). Zero for every
    /// intent that does not take free space.
    pub(crate) weights: SmallVec<[f32; 8]>,
    pub(crate) margins: SmallVec<[f32; 8]>,
    /// The main-axis content floor of each child, margin box included.
    pub(crate) min_mains: SmallVec<[f32; 8]>,
    /// What each child's author stated about that size (`min_w`/`max_w` on the main axis). A ceiling
    /// is what makes a bounded box hand its surplus to its siblings instead of leaving a hole.
    pub(crate) stated: SmallVec<[Stated; 8]>,
    /// Whether each child asked for the line's leftover (`self-justify`), so the allocator knows who
    /// the free space belongs to before it decides whether there is any.
    pub(crate) claims: SmallVec<[bool; 8]>,
}

/// What an author stated about a box's outer main size, from the bounds on the box itself.
///
/// An absent bound is "nobody said", never a zero or an infinity of convenience: a zero ceiling is a
/// box that may not be drawn at all, and no ceiling is a box free to take what its share gives it.
/// `min` wins over `max`, which [`Stated`] enforces once.
fn stated_outer(min: Option<f32>, max: Option<f32>, margins: f32) -> Stated {
    Stated {
        min: min.map_or(0.0, |min| min + margins),
        max: max.map_or(f32::INFINITY, |max| max + margins),
    }
}

/// The size each child would take with the main axis unbounded, its margins excluded.
///
/// The prep pass already holds the other two readings: `desired_main` is the preferred one, taken in
/// the space the container offered, and `min_mains` the minimum. This is the third — the same box
/// asked to take as much room as it wants — and it is the only one that costs a measurement of its
/// own, which is why a container asks for it only when a track names a maximum
/// (`tracks::reads_any`).
///
/// It is the child's *desired* size rather than its content's intrinsic size, because the two answer
/// different questions: a box that states 120 is 120 wide with nothing bounding it, whatever its
/// content measures. [`super::measure::intrinsic_for`] owns the other reading, which is what a box
/// states about *itself* (`w="fit(max)"`).
pub(crate) fn max_mains(
    arena: &mut TreeArena,
    normal: &[NodeId],
    dir: Direction,
    content: (f32, f32),
) -> SmallVec<[f32; 8]> {
    let (content_w, content_h) = content;
    normal
        .iter()
        .map(|&child| match dir {
            Direction::Horizontal => {
                let probe = Constraints::loose(f32::INFINITY, content_h);
                compute_child_desired(arena, child, probe, None, None)
                    .width
                    .get()
            }
            Direction::Vertical => {
                let probe = Constraints::loose(content_w, f32::INFINITY);
                compute_child_desired_for_height(arena, child, probe, Some(content_w), None)
                    .height
                    .get()
            }
        })
        .collect()
}

/// What one direction's arm needs: the tree, the children it measures, the content box, and the two
/// container settings that decide the cross axis.
///
/// One value because both arms take exactly these, and passing them as five arguments twice is the
/// warning this split answers.
struct Arm<'a> {
    /// The tree, mutably: measuring a child writes its measurement cache.
    arena: &'a mut TreeArena,
    /// The container's flow children, in authored order.
    normal: &'a [NodeId],
    /// The content box: the offer every child is measured against.
    content: (f32, f32),
    /// The container's padding, which a cross offset is relative to.
    pad: Padding,
    /// The container's cross alignment, overridden per child by `self-align`.
    align: Alignment,
}

impl Arm<'_> {
    /// An empty prep, with every lane reserved for the children an arm will push.
    fn prep(&self) -> AxisPrep {
        AxisPrep {
            cross_content: SmallVec::with_capacity(self.normal.len()),
            cross_offset: SmallVec::with_capacity(self.normal.len()),
            desired_main: SmallVec::with_capacity(self.normal.len()),
            is_fills: SmallVec::with_capacity(self.normal.len()),
            weights: SmallVec::with_capacity(self.normal.len()),
            margins: SmallVec::with_capacity(self.normal.len()),
            min_mains: SmallVec::with_capacity(self.normal.len()),
            stated: SmallVec::with_capacity(self.normal.len()),
            claims: SmallVec::with_capacity(self.normal.len()),
        }
    }
}

/// The vertical arm: the cross axis is the width, so each child is measured at the width it will get.
fn vertical_arm(arm: Arm<'_>) -> AxisPrep {
    let mut prep = arm.prep();
    let Arm {
        arena,
        normal,
        content: (content_w, content_h),
        pad,
        align,
    } = arm;
    for &child in normal {
        let (m, width_intent) = {
            let n = arena.get(child);
            // A share in a margin is a fraction of the containing block's inline size, and the
            // container's content width is that size for every child of this box.
            (n.style.margin.resolved(Some(content_w)), n.style.width)
        };
        let intrinsic_cross = if width_intent.measures_content() || width_intent.is_fold() {
            let probe = Constraints::loose(content_w, f32::INFINITY);
            compute_intrinsic_with_constraints(arena, child, probe, false)
                .width
                .get()
        } else {
            0.0
        };
        let (content, offset) = resolve_child_cross(
            child_alignment(arena, child, align),
            content_w,
            width_intent,
            intrinsic_cross,
            CrossMargins {
                start: m.left.points().get(),
                end: m.right.points().get(),
            },
        );
        prep.cross_content.push(content);
        prep.cross_offset.push(pad.left.points().get() + offset);
        let d = compute_child_desired(
            arena,
            child,
            Constraints::tight_width(content),
            Some(content_w),
            Some(content_h),
        );
        let (height_intent, margin, flex) = {
            let n = arena.get(child);
            (
                n.style.height,
                n.style.margin.resolved(Some(content_w)),
                n.style.flex(),
            )
        };
        let floor = compute_min_size(arena, child, Direction::Vertical);
        prep.desired_main
            .push(d.height.get() + margin.vertical(None));
        prep.is_fills
            .push(height_intent.is_fill() || height_intent.is_fold());
        prep.weights.push(height_intent.weight());
        prep.margins.push(margin.vertical(None));
        prep.min_mains.push(floor + margin.vertical(None));
        prep.stated.push(stated_outer(
            flex.min_height,
            flex.max_height,
            margin.vertical(None),
        ));
        prep.claims
            .push(child_justification(arena, child).is_some());
    }
    prep
}

/// The horizontal arm: the cross axis is the height, and nothing is measured across it.
fn horizontal_arm(arm: Arm<'_>) -> AxisPrep {
    let mut prep = arm.prep();
    // The cross axis is the height here, and nothing is measured across it: no padding offset and no
    // alignment, because every child fills its line's height.
    let Arm {
        arena,
        normal,
        content: (content_w, content_h),
        ..
    } = arm;
    for &child in normal {
        let d = compute_child_desired(
            arena,
            child,
            Constraints::loose(content_w, content_h),
            Some(content_w),
            Some(content_h),
        );
        let (width_intent, margin, flex) = {
            let n = arena.get(child);
            (n.style.width, n.style.margin, n.style.flex())
        };
        let floor = compute_min_size(arena, child, Direction::Horizontal);
        prep.desired_main
            .push(d.width.get() + margin.horizontal(None));
        prep.is_fills
            .push(width_intent.is_fill() || width_intent.is_fold());
        prep.weights.push(width_intent.weight());
        prep.margins.push(margin.horizontal(None));
        prep.min_mains.push(floor + margin.horizontal(None));
        prep.stated.push(stated_outer(
            flex.min_width,
            flex.max_width,
            margin.horizontal(None),
        ));
        prep.claims
            .push(child_justification(arena, child).is_some());
        prep.cross_content.push(0.0);
        prep.cross_offset.push(0.0);
    }
    prep
}

/// Reads one container's children into the numbers the main-axis allocator divides.
///
/// The two directions are two arms and nothing else: what the pass owes is that a box measured at a
/// width and one measured at a height state the same seven facts, and the arms are where they differ.
pub(crate) fn prepare_axis(input: AxisInput<'_>) -> AxisPrep {
    let AxisInput {
        arena,
        normal,
        dir,
        content,
        pad,
        align,
    } = input;
    let arm = Arm {
        arena,
        normal,
        content,
        pad,
        align,
    };
    match dir {
        Direction::Vertical => vertical_arm(arm),
        Direction::Horizontal => horizontal_arm(arm),
    }
}
