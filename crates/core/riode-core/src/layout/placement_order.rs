// Responsibility: Which absolute child is placed first, and which cannot be placed at all.

//! The flow is placed before this pass runs, so a coordinate that reads a flow box is already
//! answered. What is left is the bucket itself: two absolute children can read each other, and only
//! the order decides whether the second one sees the first one's geometry from *this* pass or from
//! the last one. So the bucket is walked in dependency order — a box is placed after the boxes its
//! coordinates name — and a box already on the current path closes a loop: it is left where it was for
//! that pass, and one incident names the loop.
//!
//! The edge is per *member*, not per node. A box that follows something inside another absolute
//! child's subtree depends on that child, because the subtree is measured inside its own placement
//! step — which is why the walk climbs from the node a coordinate names until it reaches a member of
//! the bucket. Nothing iterates and nothing reads the previous frame: the order comes from the stated
//! coordinates alone.

use super::imports::*;

/// The bucket, split into the boxes to place and the loops that were withheld.
pub(crate) struct Order {
    /// The members to place, each after everything it reads.
    pub(crate) sequence: Vec<NodeId>,
    /// One path per cycle, in the order the walk closed it — every member on the loop.
    pub(crate) cycles: Vec<Vec<NodeId>>,
}

/// Where a member stands in the walk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// Not reached yet.
    Unvisited,
    /// On the path being walked: meeting it again closes a loop.
    OnPath,
    /// Placed in the sequence, or withheld as part of a loop.
    Settled,
}

/// Everything the walk carries from one member to the next.
///
/// One value rather than three arguments, because the three are the walk: a member's standing, the
/// path it was reached by, and the sequence being built. They are read and written together at every
/// step, and `withhold` needs all three to record a loop.
struct Walk<'a> {
    /// Where each member stands in the walk.
    standing: Vec<Standing>,
    /// The path being explored, as member indexes.
    path: Vec<usize>,
    /// The answer being built.
    order: &'a mut Order,
}

/// Orders `absolute` so that a box is placed after the boxes its coordinates read.
pub(crate) fn resolve(arena: &TreeArena, absolute: &[NodeId]) -> Order {
    let mut order = Order {
        sequence: Vec::with_capacity(absolute.len()),
        cycles: Vec::new(),
    };
    let mut walk = Walk {
        standing: vec![Standing::Unvisited; absolute.len()],
        path: Vec::new(),
        order: &mut order,
    };
    for member in 0..absolute.len() {
        visit(arena, absolute, member, &mut walk);
    }
    order
}

/// Files one incident per cycle, naming the boxes in it.
///
/// A cycle has no correct placement, so the report is the whole answer: silence would leave a box
/// standing wherever the last frame happened to put it, which reads as a layout that worked.
pub(crate) fn report(arena: &TreeArena, order: &Order) {
    for cycle in &order.cycles {
        let names: Vec<String> = cycle.iter().map(|id| label(arena, *id)).collect();
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Parse,
            "layout",
            format!(
                "`left`/`right`/… cycle: {} read each other's geometry, so none of them was placed \
                 this pass — state a number on one of them, or drop a coordinate",
                names.join(" → ")
            ),
        );
    }
}

/// Walks one member depth-first, appending it once everything it reads is in the sequence.
fn visit(arena: &TreeArena, absolute: &[NodeId], member: usize, walk: &mut Walk<'_>) {
    match walk.standing[member] {
        Standing::Settled => return,
        Standing::OnPath => {
            withhold(absolute, member, walk);
            return;
        }
        Standing::Unvisited => {}
    }
    walk.standing[member] = Standing::OnPath;
    walk.path.push(member);
    let style = &arena.get(absolute[member]).style;
    // A boundary is a dependency like a coordinate is: a box kept inside another box's rect has to be
    // placed after that box, and `a within b` with `b within a` is a loop the walk already knows how
    // to refuse. The window is not: it is measured by the frame, so it names no member.
    let sources = style
        .insets
        .sources()
        .chain(style.within.as_ref().and_then(|within| within.source()));
    for source in sources {
        // A coordinate may name anything; only a member's own placement decides when its subtree is
        // measured, so the edge is to the member the reading lands in.
        let Some(dependency) = member_of(arena, absolute, source) else {
            continue;
        };
        visit(arena, absolute, dependency, walk);
    }
    // A loop closed while walking this member's dependencies already settled it — and truncated the
    // path past it — so the pop and the push only happen for a member that finished its own walk.
    if walk.path.last() == Some(&member) {
        walk.path.pop();
    }
    if walk.standing[member] != Standing::OnPath {
        return;
    }
    walk.standing[member] = Standing::Settled;
    walk.order.sequence.push(absolute[member]);
}

/// Records the loop the walk just closed — from `closed` to the end of the path — and settles it.
///
/// Settling rather than revisiting is what keeps the pass finite: a box on a loop is placed by nobody,
/// so there is nothing left to order it against.
fn withhold(absolute: &[NodeId], closed: usize, walk: &mut Walk<'_>) {
    let Some(at) = walk.path.iter().position(|member| *member == closed) else {
        return;
    };
    let cycle: Vec<usize> = walk.path.split_off(at);
    for &member in &cycle {
        walk.standing[member] = Standing::Settled;
    }
    walk.order
        .cycles
        .push(cycle.into_iter().map(|member| absolute[member]).collect());
}

/// The bucket member that is `node`, or its nearest ancestor that is one.
fn member_of(arena: &TreeArena, absolute: &[NodeId], node: NodeId) -> Option<usize> {
    let mut current = Some(node);
    while let Some(id) = current {
        if let Some(member) = absolute.iter().position(|candidate| *candidate == id) {
            return Some(member);
        }
        current = arena.parent(id);
    }
    None
}

/// A box in an incident message: its key when it has one, its id otherwise.
fn label(arena: &TreeArena, id: NodeId) -> String {
    match arena.get(id).key() {
        Some(key) => format!("`{key}`"),
        None => format!("{id:?}"),
    }
}
