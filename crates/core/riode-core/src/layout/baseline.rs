// Responsibility: Where a line's type sits — the ascent and descent a baseline group needs, and where
// each box in it starts.

//! `items="baseline"` is the one cross-axis word a size cannot answer. `center` compares boxes; a
//! baseline is *inside* the box, at a distance only the type knows, so placing a 14 px run beside a
//! 24 px one on a shared baseline needs each box's own metric before anything moves.
//!
//! The rule is CSS's, stated once here so the three placement paths agree:
//!
//! - A box **publishes** a baseline (a leaf's shaped content does; a plain box does not).
//! - A line's group is the children whose effective alignment is `baseline` or `baseline(last)` *and*
//!   that publish one. The group's **ascent** is the furthest baseline below the line's start; its
//!   **descent** is the furthest anything reaches below that baseline.
//! - A participant's border box starts where its own baseline lands on the group's.
//! - A box that publishes nothing takes the fallback: its **trailing** margin edge sits on the
//!   group's baseline, which is the synthesized baseline CSS gives a replaced box.
//! - A line where nothing publishes has no group, and every box keeps its own alignment.
//!
//! Two layers, and the split is what makes the rule testable: [`Contender`] and [`Line`] are
//! arithmetic over facts, and [`group`] / [`offset`] / [`room`] are the arena adapters that gather
//! those facts from a real tree.
//!
//! Only the cross axis of a vertical flow has a baseline to share (a `<row>`, or a `<col>`'s band): a
//! horizontal baseline is a writing-mode question this engine does not ask yet.

use smallvec::SmallVec;

use super::allocate_cross::child_alignment;
use super::imports::*;

/// What one box says about its own type, in its own coordinates.
///
/// Everything a line needs to place one child, gathered once: the box's cross size, its margins, and
/// where its baseline sits inside the border box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Contender {
    /// The border-box cross size.
    pub(crate) border: f32,
    /// Margin above and below, which the baseline comparison includes.
    pub(crate) before: f32,
    pub(crate) after: f32,
    /// Which baseline this box asks for, or `None` when it did not ask (or publishes nothing).
    pub(crate) baseline: Option<f32>,
}

impl Contender {
    /// The margin-box cross size: what the line's extent has to hold.
    fn outer(self) -> f32 {
        self.before + self.border + self.after
    }

    /// How far the baseline sits below the margin box's start.
    fn baseline_offset(self) -> Option<f32> {
        self.baseline.map(|baseline| self.before + baseline)
    }
}

/// One line's baseline geometry, in cross-axis pixels from the line's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line {
    /// From the line's cross start down to the shared baseline.
    pub(crate) ascent: f32,
    /// From the shared baseline down to the lowest trailing margin edge.
    pub(crate) descent: f32,
    /// The containing block's inline size, carried so [`offsets`] asks the same question [`group`]
    /// answered instead of being handed the number a second time.
    pub(crate) against: Option<f32>,
}

impl Line {
    /// The group a line's boxes form, or `None` when none of them publishes a baseline.
    ///
    /// A box that publishes nothing is *not* in the group and does not drag its group down: it takes
    /// the fallback edge instead. A line where nobody publishes has no baseline to share at all, and
    /// `None` is how the caller knows to keep its ordinary alignment.
    pub(crate) fn of(contenders: &[Contender], against: Option<f32>) -> Option<Self> {
        let mut ascent = 0.0_f32;
        let mut descent = 0.0_f32;
        let mut found = false;
        for contender in contenders {
            let Some(start) = contender.baseline_offset() else {
                continue;
            };
            ascent = ascent.max(start);
            descent = descent.max(contender.outer() - start);
            found = true;
        }
        found.then_some(Self {
            ascent,
            descent,
            against,
        })
    }

    /// The cross extent the group itself needs — what a container has to allow for.
    pub(crate) fn extent(self) -> f32 {
        self.ascent + self.descent
    }

    /// Where this box's border box starts, measured from the line's cross start.
    ///
    /// A participant lands its own baseline on the group's; a box with no baseline puts its trailing
    /// margin edge there instead, which can be a negative offset — that is the rule, not an accident,
    /// and clamping it would move a box off the line it was told to sit on.
    pub(crate) fn offset(self, contender: Contender) -> f32 {
        match contender.baseline {
            Some(baseline) => self.ascent - baseline,
            None => self.ascent - contender.border - contender.after,
        }
    }
}

/// The baseline a box publishes, as a distance from its **border-box** start.
///
/// Two answers, because two kinds of box carry type:
///
/// - A **leaf** answers from its own shaped content (`Primitive::baseline`), padding included.
/// - A **group** forwards the baseline of its first in-flow child, since a group has no type of its
///   own. This is what makes `<g self-align="baseline">` mean anything: the container aligns the
///   *first* thing inside the box, which is the line a reader sees.
///
/// The forwarded answer assumes that first child starts at the group's content start — true for the
/// group's default alignment and for a box sized to its content, and the one approximation here. A
/// group that centres a shorter child inside a taller one relates to where that child *would* start,
/// not where it ended up; getting that exact would mean laying the subtree out before deciding where
/// it goes, which is the cycle this pass exists to avoid.
fn published(
    arena: &TreeArena,
    node: NodeId,
    align: Alignment,
    against: Option<f32>,
) -> Option<f32> {
    let node_ref = arena.get(node);
    let pad_top = node_ref.style.padding.top.resolve(against).get();
    if let Some(found) = node_ref
        .kind
        .primitive()
        .and_then(|primitive| primitive.baseline(&node_ref.style, &node_ref.state))
    {
        let inner = if align.wants_last_baseline() {
            found.last
        } else {
            found.first
        };
        return Some(pad_top + inner);
    }
    if !node_ref.kind.is_group() {
        return None;
    }
    let first = first_in_flow(arena, node)?;
    let inner = published(arena, first, align, against)?;
    Some(pad_top + arena.get(first).style.margin.top.resolve(against).get() + inner)
}

/// The first child a group actually lays out: not an absolutely positioned one, not a reservation,
/// and nothing a presence rule has removed.
fn first_in_flow(arena: &TreeArena, group: NodeId) -> Option<NodeId> {
    arena.each_child(group).find(|child| {
        let style = &arena.get(*child).style;
        !style.position.is_absolute()
            && !style.reserve
            && arena.get(*child).state.core.presence.occupies_space()
    })
}

/// What one child of a line contributes, or `None` when it did not ask for a baseline.
fn contender(
    arena: &TreeArena,
    container: Alignment,
    child: NodeId,
    border: f32,
    against: Option<f32>,
) -> Option<Contender> {
    let align = child_alignment(arena, child, container);
    if !align.is_baseline() {
        return None;
    }
    let margin = arena.get(child).style.margin;
    Some(Contender {
        border,
        before: margin.top.resolve(against).get(),
        after: margin.bottom.resolve(against).get(),
        baseline: published(arena, child, align, against),
    })
}

/// Every child of a line that asked for a baseline, paired with its index.
fn contenders(
    arena: &TreeArena,
    container: Alignment,
    children: &[NodeId],
    border: &[f32],
    against: Option<f32>,
) -> SmallVec<[(usize, Contender); 8]> {
    children
        .iter()
        .zip(border)
        .enumerate()
        .filter_map(|(index, (child, border))| {
            contender(arena, container, *child, *border, against).map(|found| (index, found))
        })
        .collect()
}

/// The group one line's children form, or `None` when no child publishes a baseline.
///
/// `border` is each child's resolved border-box cross size, in the same order as `children` — the one
/// input this pass does not read from the arena, because it is what the caller has just computed and
/// must not recompute.
pub(crate) fn group(
    arena: &TreeArena,
    container: Alignment,
    children: &[NodeId],
    border: &[f32],
    against: Option<f32>,
) -> Option<Line> {
    let asked = contenders(arena, container, children, border, against);
    let facts: SmallVec<[Contender; 8]> = asked.iter().map(|&(_, fact)| fact).collect();
    Line::of(&facts, against)
}

/// The cross extent a line needs for its baseline group: `0.0` when it has none.
///
/// The measuring twin of [`group`], for the intrinsic pass — a row of mixed type is taller than its
/// tallest box, and a parent that did not allow for that would place its children below its own box.
pub(crate) fn room(
    arena: &TreeArena,
    container: Alignment,
    children: &[NodeId],
    border: &[f32],
    against: Option<f32>,
) -> f32 {
    group(arena, container, children, border, against).map_or(0.0, Line::extent)
}

/// Where each child that takes part in `line` starts, by index. Children absent from the answer keep
/// their ordinary alignment.
pub(crate) fn offsets(
    arena: &TreeArena,
    container: Alignment,
    children: &[NodeId],
    border: &[f32],
    line: Line,
) -> SmallVec<[(usize, f32); 8]> {
    contenders(arena, container, children, border, line.against)
        .into_iter()
        .map(|(index, fact)| (index, line.offset(fact)))
        .collect()
}

#[cfg(test)]
#[path = "baseline_tests.rs"]
mod tests;
