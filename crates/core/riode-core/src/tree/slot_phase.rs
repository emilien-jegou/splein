// Responsibility: The phase a live slot is in, derived from the runs the node carries.

use super::node::LayoutNode;

/// What a live slot is doing this frame.
///
/// Derived, never stored. The three ways a node can have work in flight — a layout offset
/// while it is drawn away from its slot, an enter run on a fresh mount, an exit run on a
/// removed-but-mounted node — are already `Option`s on the node, and the arena used to keep a
/// `Vec<NodeId>` beside each one. Those lists were the same fact written twice: every walk had
/// to re-check `is_valid` because a purged node could leave an entry behind, and the presence
/// step had to re-push what it could not purge.
///
/// The phase reads the fields instead, so a slot whose node is gone is not in any phase at all
/// (`None` from [`SlotPhase::of_live`]) and the walks cannot visit it. The arena keeps one tally
/// per category so the frame loop can ask "is anything in flight?" without a scan; that tally is
/// maintained by comparing phases before and after a run edit (see `TreeArena::edit_runs`), so it
/// summarises these fields rather than duplicating them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SlotPhase {
    /// Running its exit: still mounted, out of interaction, purged when the run lands.
    Leaving,
    /// Running its enter: live everywhere, dropped when the axes land.
    Entering,
    /// Drawn away from its slot while layout catches up on it.
    Moving,
    /// Nothing in flight.
    Live,
}

/// Which work tally a phase belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WorkKind {
    /// An exit or an enter: the presence step advances it.
    Presence,
    /// A layout offset: the motion step advances it.
    Motion,
}

impl WorkKind {
    /// The category a phase counts under, or `None` when the phase has no work in flight.
    #[inline(always)]
    pub(crate) fn of(phase: SlotPhase) -> Option<Self> {
        match phase {
            SlotPhase::Leaving | SlotPhase::Entering => Some(WorkKind::Presence),
            SlotPhase::Moving => Some(WorkKind::Motion),
            SlotPhase::Live => None,
        }
    }
}

impl SlotPhase {
    /// The phase of a slot's node, `None` while the slot is free.
    ///
    /// A free slot keeps the node it last held, runs included, so the liveness of the slot has to
    /// be part of the answer: reading a run off a freed slot would schedule work for a node that
    /// no longer exists. The precedence is a leaver, then an enterer, then a mover: a box can be
    /// gliding into place while an ancestor leaves, and the exit walk must still see it.
    #[inline(always)]
    pub(crate) fn of_live(node: &LayoutNode) -> SlotPhase {
        let core = &node.state.core;
        if core.leaving.is_some() {
            SlotPhase::Leaving
        } else if core.entering.is_some() {
            SlotPhase::Entering
        } else if node.layout_offset.is_some() {
            SlotPhase::Moving
        } else {
            SlotPhase::Live
        }
    }
}
