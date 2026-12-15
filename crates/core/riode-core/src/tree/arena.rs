// Single responsibility: Generational arena managing node allocation, hierarchy, and invalidation.

use crate::foundation::{Key, MeasuredElement, Point, ResolvedRect, Transform};
use crate::pipeline::layout_motion::LayoutOffset;
use crate::tree::flags::DirtyFlags;
use crate::tree::id::NodeId;
use crate::tree::invalidation::mark_node_dirty;
use crate::tree::node::LayoutNode;
use crate::tree::registry::KeyRegistry;
use crate::dsl::presence_exit::ExitRun;
use crate::tree::slot_phase::{SlotPhase, WorkKind};
use smallvec::SmallVec;

/// Frames the viewport-resize window stays open after a resize (see
/// `note_viewport_resize`).
const RESIZE_HINT_FRAMES: u8 = 6;

struct Slot {
    node: LayoutNode,
    generation: u32,
    is_active: bool,
    parent: Option<NodeId>,
    /// First child in document order [S2-3 CSR]: siblings chain through
    /// `next_sibling`. No per-parent heap allocation (was `Vec<NodeId>`).
    first_child: Option<NodeId>,
    next_sibling: Option<NodeId>,
}

/// Borrowed child iterator over CSR sibling links: `Copy` ids, no allocation.
/// Same borrow rules as the old child slice (immutable arena borrow for the
/// loop). For reversed or indexed access use `children_vec`.
#[derive(Clone)]
pub struct ChildIter<'a> {
    arena: &'a TreeArena,
    next: Option<NodeId>,
}

impl<'a> Iterator for ChildIter<'a> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        let cur = self.next?;
        self.next = self.arena.slots[cur.index as usize].next_sibling;
        Some(cur)
    }
}

/// Generational arena managing retained layout node lifecycles.
pub struct TreeArena {
    slots: Vec<Slot>,
    free_indices: Vec<u32>,
    /// On-screen bounding boxes of nodes unmounted since the last paint pass.
    pub(crate) removed_damage: Vec<ResolvedRect>,
    /// How many live slots are running an exit or an enter, and how many are gliding to their
    /// slot, as a summary of [`SlotPhase`] over the slots.
    ///
    /// A tally, not a list: the membership is the node's own run fields, and a list of ids beside
    /// them was a second copy that a purge could leave stale — which is why every walk over it
    /// used to carry an `is_valid` guard, and why the presence step re-pushed what it could not
    /// purge. The steps now ask [`Self::nodes_in_phase`] for the live slots in a phase, so a
    /// dead slot cannot be walked at all; these two counters exist only so the frame loop can ask
    /// "is anything in flight?" in O(1) on an idle frame
    /// ([`Engine::has_active_motion`](crate::runtime::Engine::has_active_motion)).
    ///
    /// They are maintained in one place — [`Self::edit_runs`], which compares the phase before
    /// and after each run edit — so they cannot disagree with the fields they summarise without
    /// `audit_phase_tallies` failing loudly in a debug build.
    presence_in_flight: u32,
    motion_in_flight: u32,
    /// Stable key index used to reach retained nodes across frames.
    keys: KeyRegistry,
    /// Every node marked dirty since the last frame commit, with its flags.
    ///
    /// Input and engine writes mark arena flags directly, bypassing the
    /// reactive drains — without this outbox their nodes never reached
    /// `dirty_nodes_this_frame`, so the damage plan walked an empty list on
    /// input-only frames and paint-only highlights never rasterized (state
    /// set, scene recompiled, pixels unchanged). `commit_frame` drains this
    /// alongside the reactive mutations and dedups. Entries for nodes
    /// removed mid-commit are skipped by validity checks downstream.
    pub(crate) dirty_outbox: SmallVec<[(NodeId, DirtyFlags); 8]>,
    /// Nodes whose `@available` offer the layout pass moved this frame.
    ///
    /// A mark pushed from inside layout dies with `discard_commit_marks`, which is right for every
    /// other mark — the passes represent themselves — and wrong for this one: the offer is a fact the
    /// *parent's* pass produced, and the props it gates have to resolve before the next layout or a
    /// breakpoint never repaints. So the pass records the moves here and the scheduler re-publishes
    /// them as interaction marks after the commit.
    pub(crate) offer_changed: SmallVec<[NodeId; 4]>,
    /// Frame stamp for `LayoutNode::abs_tx` caching [STAGE1 #15].
    /// See `bump_tx_frame` for the invalidation discipline.
    pub(crate) tx_frame: u64,
    /// What the mutation doors reported since the partition last asked: the tree's *shape* epoch.
    ///
    /// Separate from `tx_frame` on purpose — that one is bumped by every geometry mark, so it moves
    /// on any animated frame and would tell the partition nothing. See `tree/shape_watch.rs`.
    shape: crate::tree::shape_watch::ShapeWatch,
    /// The shape epoch at which every node's `chunk_owner` was written; zero if never.
    ///
    /// The staleness answer for the owner map, and it has to be exact: an owner read on a tree
    /// whose shape moved since describes a boundary that may no longer exist, and a mark that
    /// trusted it would stop short of the chunk that really emits the node. Zero is not a valid
    /// stamp, so a tree nobody has partitioned answers "no owner" rather than "owner is the root".
    chunk_owner_epoch: u64,
    /// Set when compile observed unfinished content glide; gates the idle
    /// settle walk so idle frames do not scan the whole arena.
    has_unsettled_content: bool,
    /// Set when any node declares a scroll-driven timeline (`from=` + `timeline=`),
    /// for the same reason `has_unsettled_content` exists: the timeline step scans
    /// the slots to find them, and a tree with none must pay nothing for the scan.
    ///
    /// A flag rather than a list of ids — unlike `leavers`, a timeline lives for the
    /// node's whole life, so a list would need registration on mount, deduplication on
    /// every rebuild and pruning on purge: three places to get wrong, to save one scan
    /// the page already pays for by scrolling.
    has_scroll_timeline: bool,
    /// Frames remaining in the viewport-resize window. While non-zero,
    /// content measures against nearby size buckets instead of cold-shaping
    /// at every new width (see `MeasureCtx::resize_window`).
    resize_window: u8,
    /// The window surface in logical px, as `(w, h)`. Set by the scheduler each
    /// layout pass from the root constraints; `Position::Fixed` placement
    /// resolves its anchor against this instead of the parent's content box.
    pub(crate) window: (f32, f32),
    /// Process-unique identity, assigned once at construction.
    ///
    /// Node ids are only unique *within* an arena, so anything that outlives one
    /// arena and holds an id — a portal handle, for one — has to be able to tell
    /// "this id belongs to the arena in front of me" from "this id happens to
    /// carry the same index and generation in a different arena".
    id: u64,
    /// Deferred typed emissions belong to this arena, never to the thread.
    event_queue: crate::event::queue::EventQueue,
    /// Spans whose nodes died under a live selection, remembered by this tree alone.
    selection_memory: crate::input::selection_memory::SelectionMemory,
    /// Whether the pass that is running must land its moves instead of gliding them.
    ///
    /// Set from the session's pending `layout::transaction` window at the top of the layout pass and
    /// cleared after it. It lives here because the placement code that seeds motion holds the tree
    /// and nothing else: reaching the runtime from inside `place_child` would thread a session
    /// parameter through the whole solver to answer one bit.
    landing: bool,
    /// Boxes a gesture asked layout to read as new, waiting for the next layout pass.
    forget_queue: crate::runtime::DeferredNodes,
    /// Fields a handler asked the router to focus, waiting for the end of that dispatch.
    focus_queue: crate::runtime::DeferredNodes,
}

impl TreeArena {
    /// Creates a new empty tree arena.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_indices: Vec::new(),
            removed_damage: Vec::new(),
            presence_in_flight: 0,
            motion_in_flight: 0,
            keys: KeyRegistry::new(),
            dirty_outbox: SmallVec::new(),
            offer_changed: SmallVec::new(),
            tx_frame: 1,
            shape: crate::tree::shape_watch::ShapeWatch::default(),
            chunk_owner_epoch: 0,
            has_unsettled_content: false,
            has_scroll_timeline: false,
            resize_window: 0,
            window: (0.0, 0.0),
            id: next_arena_id(),
            event_queue: crate::event::queue::EventQueue::default(),
            selection_memory: crate::input::selection_memory::SelectionMemory::new(),
            landing: false,
            forget_queue: crate::runtime::DeferredNodes::new(),
            focus_queue: crate::runtime::DeferredNodes::new(),
        }
    }

    pub(crate) fn event_queue(&self) -> crate::event::queue::EventQueue {
        self.event_queue.clone()
    }

    /// Records whether this pass lands its moves. Set once per pass by the frame, from the session's
    /// pending transaction window.
    pub(crate) fn set_landing(&mut self, landing: bool) {
        self.landing = landing;
    }

    /// Boxes queued for a layout forget.
    pub(crate) fn forget_queue(&self) -> crate::runtime::DeferredNodes {
        self.forget_queue.clone()
    }

    /// Fields queued for a content focus.
    pub(crate) fn focus_queue(&self) -> crate::runtime::DeferredNodes {
        self.focus_queue.clone()
    }

    /// The spans this tree remembers for its live selection.
    pub fn selection_memory(&self) -> &crate::input::selection_memory::SelectionMemory {
        &self.selection_memory
    }

    /// The spans this tree remembers, for a caller that files or spends one.
    pub fn selection_memory_mut(&mut self) -> &mut crate::input::selection_memory::SelectionMemory {
        &mut self.selection_memory
    }

    /// This arena's process-unique identity.
    #[inline(always)]
    pub fn arena_id(&self) -> u64 {
        self.id
    }

    /// The window surface in logical px, as `(w, h)`.
    ///
    /// The fields beside this one — the damage list, the presence lists, the dirty outbox, the
    /// transform epoch, the window itself — are crate-only (`roadmap/audit.md` H1): they are the
    /// scheduler's and the presence step's bookkeeping, and a crate outside the tree that wrote them
    /// could make a frame skip work it still owes. What an outside reader legitimately wants is the
    /// viewport, so that is the verb.
    #[inline(always)]
    pub fn window_size(&self) -> (f32, f32) {
        self.window
    }

    /// The axes handle a node's element declared, with the bits the router has written into it.
    ///
    /// `None` for a node whose element declares no axes. A read verb because the axis mask is
    /// otherwise part of `InputState`, which is crate-only (`roadmap/audit.md` H3) — and because the
    /// question "what does this box react to" is one a probe, an inspector or a test can ask without
    /// being handed the state group.
    #[inline(always)]
    pub fn axes_of(&self, id: NodeId) -> Option<&crate::dsl::axis::AxisBits> {
        self.get(id).state.input.axes.as_ref()
    }

    /// Whether any presence work is in flight: a node running its exit or its enter.
    ///
    /// The frame loop asks this to decide whether another frame is worth drawing. It used to read
    /// two `Vec<NodeId>` lists through public fields, which is how a caller could also *empty*
    /// them — and how they could drift from the runs they listed.
    #[inline(always)]
    pub fn is_settling_presence(&self) -> bool {
        self.presence_in_flight > 0
    }

    /// Whether any box is still gliding to its slot.
    #[inline(always)]
    pub fn has_layout_motion(&self) -> bool {
        self.motion_in_flight > 0
    }

    /// Every live slot in `phase`, in slot order.
    ///
    /// The one way a step reaches the nodes it advances. Reading the phase off the slot means an
    /// entry cannot outlive the node it names, so the caller walks ids that are live *now* and
    /// does not re-check them (the one exception is a whole subtree teardown, which can kill a
    /// node an earlier id already handed out — see the presence step).
    pub(crate) fn nodes_in_phase(&self, phase: SlotPhase) -> SmallVec<[NodeId; 8]> {
        self.audit_phase_tallies();
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_active && SlotPhase::of_live(&slot.node) == phase)
            .map(|(index, slot)| NodeId::new(u32::try_from(index).unwrap_or(u32::MAX), slot.generation))
            .collect()
    }

    /// Whether anything *inside* this node still has presence work in flight.
    ///
    /// The node itself is excluded: the question is asked on behalf of a node whose own run has
    /// landed, and the answer decides whether the purge may go ahead. A departure is inherited, so
    /// a subtree can still be animating out after the box the parent removed has arrived — purging
    /// on the outer run's settle would truncate every inner one.
    pub(crate) fn descendants_departing(&self, id: NodeId) -> bool {
        let mut stack: SmallVec<[NodeId; 8]> = self.each_child(id).collect();
        while let Some(current) = stack.pop() {
            if !self.is_valid(current) {
                continue;
            }
            let phase = SlotPhase::of_live(self.get(current));
            if matches!(phase, SlotPhase::Leaving | SlotPhase::Entering) {
                return true;
            }
            stack.extend(self.each_child(current));
        }
        false
    }

    /// Runs `edit` against a node's runs, keeping the phase tallies honest.
    ///
    /// Every write to a run field goes through here. Comparing the phase *before and after* the
    /// edit — rather than incrementing at each write site — is what makes the tally a summary of
    /// the fields instead of a second copy of them: a box that starts leaving while it is still
    /// gliding moves from `Moving` to `Leaving`, both of which are work in flight, so the totals
    /// only shift by the difference in *category*.
    pub(crate) fn edit_runs(&mut self, id: NodeId, edit: impl FnOnce(&mut LayoutNode)) {
        let before = SlotPhase::of_live(self.get(id));
        edit(self.get_mut(id));
        let after = SlotPhase::of_live(self.get(id));
        self.retally(before, after);
    }

    /// Moves the tallies from one phase to another.
    fn retally(&mut self, before: SlotPhase, after: SlotPhase) {
        if before == after {
            return;
        }
        match WorkKind::of(before) {
            Some(WorkKind::Presence) => self.presence_in_flight -= 1,
            Some(WorkKind::Motion) => self.motion_in_flight -= 1,
            None => {}
        }
        match WorkKind::of(after) {
            Some(WorkKind::Presence) => self.presence_in_flight += 1,
            Some(WorkKind::Motion) => self.motion_in_flight += 1,
            None => {}
        }
    }

    /// Proves the tallies still summarise the slots, in a debug build only.
    ///
    /// The failure this catches is the one the deleted lists used to cause silently: a run written
    /// straight onto a node, or a freed slot that kept its runs. Both leave the frame loop
    /// believing there is nothing left to draw.
    #[cfg(debug_assertions)]
    fn audit_phase_tallies(&self) {
        let (mut presence, mut motion) = (0u32, 0u32);
        for slot in &self.slots {
            if !slot.is_active {
                continue;
            }
            match WorkKind::of(SlotPhase::of_live(&slot.node)) {
                Some(WorkKind::Presence) => presence += 1,
                Some(WorkKind::Motion) => motion += 1,
                None => {}
            }
        }
        assert_eq!(presence, self.presence_in_flight, "presence tally disagrees with the slots");
        assert_eq!(motion, self.motion_in_flight, "motion tally disagrees with the slots");
    }

    /// Proves the tallies still summarise the slots, in a release build: a no-op.
    #[cfg(not(debug_assertions))]
    #[inline(always)]
    fn audit_phase_tallies(&self) {}

    /// Opens (or refreshes) the viewport-resize window: content reshapes
    /// against nearby size buckets for the next few frames.
    pub fn note_viewport_resize(&mut self) {
        self.resize_window = RESIZE_HINT_FRAMES;
    }

    /// Ages the viewport-resize window by one frame.
    pub fn tick_resize_window(&mut self) {
        self.resize_window = self.resize_window.saturating_sub(1);
    }

    /// Whether the viewport resized within the last few frames.
    #[inline(always)]
    pub fn resize_window_active(&self) -> bool {
        self.resize_window > 0
    }

    /// Inserts a layout node and returns its generational identifier.
    pub fn insert(&mut self, node: LayoutNode) -> NodeId {
        self.shape.note_structural();
        // A node may arrive mid-run (a leaver revived under the same id by a re-reconcile), so the
        // phase it enters in is the phase it counts under from here on.
        let arriving = SlotPhase::of_live(&node);
        if let Some(idx) = self.free_indices.pop() {
            let slot = &mut self.slots[idx as usize];
            slot.node = node;
            slot.is_active = true;
            slot.parent = None;
            slot.first_child = None;
            slot.next_sibling = None;
            let generation = slot.generation;
            self.retally(SlotPhase::Live, arriving);
            NodeId::new(idx, generation)
        } else {
            let idx = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
            self.slots.push(Slot {
                node,
                generation: 1,
                is_active: true,
                parent: None,
                first_child: None,
                next_sibling: None,
            });
            self.retally(SlotPhase::Live, arriving);
            NodeId::new(idx, 1)
        }
    }

    /// Removes a node and all recursive children from the arena, invoking a visitor on each.
    ///
    /// The top node is unlinked from its parent once; descendants die with
    /// it and never pay a sibling scan of their own. Children are taken
    /// (not cloned) and the subtree drains over an explicit stack, so deep
    /// trees cannot overflow the call stack and teardown allocates nothing.
    ///
    /// The visitor also receives the node's reconciliation key: a keyed row's hook state is
    /// filed under an instance name the node never carries, so removal — which is only
    /// observable here, by node — needs the key to look the instance back up.
    pub fn remove_with<F: FnMut(NodeId, Option<Key>)>(&mut self, id: NodeId, mut on_remove: F) {
        if !self.is_valid(id) {
            return;
        }
        self.shape.note_structural();
        // Capture the surviving parent up front: the loop below kills slots
        // (and their generations), so re-deriving it afterwards is unsound.
        let live_parent = self.slots[id.index as usize]
            .parent
            .filter(|&p| self.is_valid(p));
        // Unlink the top node from its sibling chain (order-preserving).
        if let Some(parent) = live_parent {
            let mut prev: Option<NodeId> = None;
            let mut cur = self.slots[parent.index as usize].first_child;
            while let Some(c) = cur {
                let next = self.slots[c.index as usize].next_sibling;
                if c == id {
                    if let Some(p) = prev {
                        self.slots[p.index as usize].next_sibling = next;
                    } else {
                        self.slots[parent.index as usize].first_child = next;
                    }
                    break;
                }
                prev = Some(c);
                cur = next;
            }
        }
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            if !self.is_valid(cur) {
                continue;
            }
            // Drain children through the sibling chain (no allocation beyond
            // the explicit stack): unlink each child as it is pushed.
            let mut child = self.slots[cur.index as usize].first_child;
            self.slots[cur.index as usize].first_child = None;
            while let Some(c) = child {
                child = self.slots[c.index as usize].next_sibling;
                self.slots[c.index as usize].next_sibling = None;
                stack.push(c);
            }
            let key = self.slots[cur.index as usize].node.key.clone();
            on_remove(cur, key);
            self.keys.unbind(cur);

            if let Some(bounds) = self.slots[cur.index as usize]
                .node
                .state
                .paint
                .last_painted_bounds
            {
                self.removed_damage.push(bounds);
            }
            // The runs die with the slot. Carrying them into the free list would leave a phase on
            // a slot nothing owns, and the next `insert` reuses it for an unrelated node — the
            // exact stale-membership failure the per-phase id lists used to have.
            let dying = SlotPhase::of_live(&self.slots[cur.index as usize].node);
            let slot = &mut self.slots[cur.index as usize];
            slot.node.state.core.leaving = None;
            slot.node.state.core.entering = None;
            slot.node.layout_offset = None;
            slot.is_active = false;
            slot.generation += 1;
            slot.parent = None;
            slot.first_child = None;
            slot.next_sibling = None;
            // Children were unlinked above; nothing left to clear.
            self.free_indices.push(cur.index);
            self.retally(dying, SlotPhase::Live);
        }
        // The surviving parent's child list changed, so the box it paints is a different box.
        if let Some(parent) = live_parent {
            if self.is_valid(parent) {
                self.note_rect_write(parent);
            }
        }
    }

    /// Drains all accumulated damage from unmounted nodes.
    #[inline(always)]
    pub fn drain_removed_damage(&mut self) -> Vec<ResolvedRect> {
        std::mem::take(&mut self.removed_damage)
    }

    /// Idle backstop for content settling: collects repaint regions for content
    /// runs that still need observation to reach their baseline.
    ///
    /// Pure read, no state change: observation itself only runs during
    /// compile (where absolute positions are live). On otherwise-idle
    /// frames this reports the runs mid-glide so the frame forces a
    /// recompile instead of freezing them mid-nudge. Bounded: a glide
    /// converges in a frame or two, then this reports nothing and idle
    /// stays idle. Regions are the last painted bounds expanded by the
    /// max single-frame nudge, covering old and new pixels.
    pub fn unsettled_content_bounds(&mut self) -> SmallVec<[ResolvedRect; 4]> {
        if !self.has_unsettled_content {
            return SmallVec::new();
        }
        self.has_unsettled_content = false;
        let mut out = SmallVec::new();
        for slot in &self.slots {
            if !slot.is_active {
                continue;
            }
            // Only leaves carry settle-able content; groups never glide.
            let primitive = match slot.node.kind.primitive() {
                Some(p) => p,
                None => continue,
            };
            if primitive.content_settled(&slot.node.state) {
                continue;
            }
            if let Some(b) = slot.node.state.paint.last_painted_bounds {
                out.push(b.expand(2.0));
            }
        }
        out
    }

    /// Records that a node declares a scroll-driven timeline, arming the step's scan.
    ///
    /// Sticky on purpose: a node can stop declaring one on a later rebuild, and the scan
    /// re-reads every slot anyway, so the flag only ever answers "is a scan worth doing".
    pub fn note_scroll_timeline(&mut self) {
        self.has_scroll_timeline = true;
    }

    /// Every live node declaring a scroll-driven timeline, in slot order.
    ///
    /// Empty without a scan when nothing in this arena ever declared one.
    pub fn scroll_timeline_nodes(&self) -> SmallVec<[NodeId; 4]> {
        if !self.has_scroll_timeline {
            return SmallVec::new();
        }
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_active && slot.node.style.scroll_timeline.is_some())
            .map(|(index, slot)| NodeId::new(u32::try_from(index).unwrap_or(u32::MAX), slot.generation))
            .collect()
    }

    /// Records that compilation left a content glide in flight.
    pub fn mark_unsettled_content(&mut self) {
        self.has_unsettled_content = true;
    }

    /// Clears the settle hint at the start of a compile pass.
    pub fn clear_unsettled_content(&mut self) {
        self.has_unsettled_content = false;
    }

    /// Checks if a node handle refers to an active, non-stale arena slot.
    #[inline(always)]
    pub fn is_valid(&self, id: NodeId) -> bool {
        self.slots
            .get(id.index as usize)
            .is_some_and(|s| s.is_active && s.generation == id.generation)
    }

    /// Immutably accesses a validated layout node.
    #[inline(always)]
    pub fn get(&self, id: NodeId) -> &LayoutNode {
        assert!(self.is_valid(id), "Accessing dangling NodeId");
        &self.slots[id.index as usize].node
    }

    /// Mutably accesses a validated layout node.
    ///
    /// Crate-only, and that is the point (`roadmap/audit.md` H2): a `&mut LayoutNode` reaches the
    /// node's identity, its reactive handles, its leaf state and every dirty flag, so handing it to
    /// another crate makes the tree's invariants advisory. Outside code edits a node's *style*
    /// through [`edit_style`](Self::edit_style), which cannot reach the rest.
    #[inline(always)]
    /// A node's state, without reporting a shape touch.
    ///
    /// The watch exists for the facts the *partition* reads, and every one of them lives in the style
    /// (`shape_watch::shape_facts`). `NodeState` cannot reach the style — it is a sibling field of a
    /// node whose halves are borrowed separately — so a write through this door provably cannot move
    /// the shape epoch. That matters because the damage walk writes four paint memos per node it
    /// visits, and the comparison the watch then owes per written node was **0.3 ms** of an 8 000-row
    /// frame: the epoch was paying to re-prove that a paint memo is not a shape.
    pub(crate) fn state_mut(&mut self, id: NodeId) -> &mut crate::tree::state::NodeState {
        assert!(self.is_valid(id), "Mutating dangling NodeId");
        &mut self.slots[id.index as usize].node.state
    }

    pub(crate) fn get_mut(&mut self, id: NodeId) -> &mut LayoutNode {
        assert!(self.is_valid(id), "Mutating dangling NodeId");
        let node = &self.slots[id.index as usize].node;
        self.shape.note_touch(id, node);
        &mut self.slots[id.index as usize].node
    }

    /// Edits a node's style through a closure — the one mutation an outside crate may perform.
    ///
    /// The style is what a declaration actually writes: width, layout, appearance, accessibility.
    /// Identity, kind, reactive handles, leaf state and the dirty flags stay inside the tree, which
    /// is what an edit here cannot corrupt. It does **not** mark anything dirty: the caller owns the
    /// flags its edit implies, exactly as every writer inside this module does.
    ///
    /// Returns `false` when the id is dangling, so a caller patching a node it does not own can
    /// find out instead of panicking.
    #[inline]
    pub fn edit_style(&mut self, id: NodeId, edit: impl FnOnce(&mut crate::tree::NodeStyle)) -> bool {
        if !self.is_valid(id) {
            return false;
        }
        let node = &self.slots[id.index as usize].node;
        self.shape.note_touch(id, node);
        edit(&mut self.slots[id.index as usize].node.style);
        true
    }

    /// Marks a node dirty and propagates invalidation up to containing layout boundaries.
    ///
    /// Epoch discipline (not walks): every mark bumps `tx_frame`, invalidating
    /// all cached absolute transforms in O(1). A per-mark subtree walk would
    /// cost O(K) plus an allocator hit on the hottest path in the engine
    /// (animated content marks per leaf per frame); the memo re-fills during the
    /// damage/compile passes that follow, where queries cluster and nothing
    /// mutates geometry anymore. Paint-only marks bump too — one increment
    /// is cheaper than proving paint didn't move anything, and a stale cache
    /// is never worth the case analysis.
    pub fn mark_dirty(&mut self, node_id: NodeId, flags: DirtyFlags) {
        self.bump_tx_frame();
        mark_node_dirty(self, node_id, flags);
    }

    /// The tree's shape epoch: how many times the structure or a shape-bearing style fact has moved.
    ///
    /// Folds in what the doors reported since the last call, so the cost is one comparison per
    /// *written* node rather than a walk over the whole tree. A caller that caches structural work
    /// against this number rebuilds only on a frame that earned it.
    /// How many nodes the mutation doors handed out since the last epoch query.
    ///
    /// The epoch's cost is proportional to this and to nothing else, so a frame that reports a large
    /// one is a frame where some walk wrote through a door it did not need.
    pub(crate) fn shape_touched(&mut self) -> usize {
        self.shape.take_query_tally()
    }

    pub(crate) fn shape_epoch(&mut self) -> u64 {
        let mut shape = std::mem::take(&mut self.shape);
        let epoch = shape.epoch(self);
        self.shape = shape;
        epoch
    }

    /// Declares every node's `chunk_owner` current as of `epoch`, once a partition has stamped them.
    pub(crate) fn stamp_chunk_owners(&mut self, epoch: u64) {
        self.chunk_owner_epoch = epoch;
    }

    /// The chunk root whose stream carries `node`'s own commands, when that answer can be trusted.
    ///
    /// Two ways it cannot be, and both answer `None` rather than a guess: nobody has stamped the
    /// tree yet, or its shape moved after they did — a boundary that appeared or vanished means the
    /// node that used to own it may not open a chunk at all any more. The caller's fallback (lift the
    /// content mark to the root) is the conservative one, so `None` costs a re-bake and never pixels.
    ///
    /// Takes the arena mutably because trusting the stamps means folding the shape doors first, and
    /// that fold is the whole check: it is one comparison per written node, and empty on a frame that
    /// wrote nothing.
    pub(crate) fn chunk_owner(&mut self, node: NodeId) -> Option<NodeId> {
        let epoch = self.shape_epoch();
        if epoch == 0 || epoch != self.chunk_owner_epoch {
            return None;
        }
        self.get(node)
            .state
            .scene
            .chunk_owner
            .filter(|owner| self.is_valid(*owner))
    }

    /// Advances the absolute-transform cache epoch, invalidating every cached
    /// entry at once. Call after any geometry mutation (marks, placements,
    /// reparenting): O(1), always safe, occasionally conservative. Never
    /// worse than no cache — queries simply re-walk once per chain per epoch.
    pub fn bump_tx_frame(&mut self) {
        self.tx_frame = self.tx_frame.wrapping_add(1).max(1);
    }

    /// Writes a node's layout rect and stamps it: the one door for a geometry write.
    ///
    /// A box's drawn rect has two readers that cannot re-derive it — the compile pass places the
    /// box, and the damage walk decides whether the pixels it left behind are still its own — so a
    /// write here is also the report the damage walk prunes on (`RectEpoch`). Keeping the write and
    /// the report in one function is the point: a caller that sets `resolved_rect` directly would
    /// leave the stale pixels the epoch exists to prevent, and the type system has no way to say so.
    pub(crate) fn set_resolved_rect(&mut self, id: NodeId, rect: ResolvedRect) {
        self.get_mut(id).resolved_rect = rect;
        self.note_rect_write(id);
    }

    /// Reports that `id`'s drawn box moved, and lifts that fact to its ancestors.
    ///
    /// The lift is what makes the damage walk's prune O(1) at the node it asks about instead of a
    /// fold over the children it is trying not to visit. It is a full walk to the root: every stamp
    /// is larger than every earlier one, so no ancestor can already be ahead of this one.
    ///
    /// Every door that moves a box comes through here — a placement, a cached size, an animated
    /// offset, a structural change — and the debug cross-check in `pipeline::damage` fails a frame
    /// that moves one without saying so.
    pub(crate) fn note_rect_write(&mut self, id: NodeId) {
        self.bump_tx_frame();
        let epoch = self.tx_frame;
        let mut current = Some(id);
        while let Some(node_id) = current {
            self.get_mut(node_id).state.core.rect_epoch.note(epoch);
            current = self.parent(node_id);
        }
    }

    /// Seeds a layout offset for a box layout just moved, and puts it on the
    /// step list.
    ///
    /// Called from the one place that places a child (`layout::engine::place_child`), which both
    /// the flow allocator and the band pass use — with the origin the box had before the write. Doing it there rather than in a later walk is what
    /// makes the builtin costless when nothing moves, and the delta is
    /// parent-space, which is the whole point: a subtree that moved rigidly
    /// seeds exactly one offset, at its root, and its children — whose own
    /// origins did not change — seed none. Closing one row of a long list
    /// therefore animates one spring per row that shifted, not one per row that
    /// exists.
    ///
    /// Seeding accumulates, so a layout pass that places the same child twice
    /// in one frame telescopes to the total delta instead of compounding it.
    pub fn seed_layout_offset(&mut self, id: NodeId, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        self.seed_motion(id, dx, dy);
    }

    /// The seeding rule itself: the transaction window, the resize window, the
    /// box's own policy, and the write.
    ///
    /// Split from [`Self::seed_layout_offset`] so a caller can prove what one
    /// of those refusals does without arranging a whole layout pass around it.
    pub(crate) fn seed_motion(&mut self, id: NodeId, dx: f32, dy: f32) {
        // A layout transaction lands its writes: the boxes it moved were moved
        // on purpose, in one step, and gliding them would draw the arrangement
        // the author just ruled out (`crate::layout::transaction`).
        if self.landing {
            return;
        }
        // A viewport resize moves every box at once and is not an arrangement
        // change; gliding through it would smear the layout across the window.
        // Refused here rather than cleared later so a resize cannot leave a
        // stale offset for the first frame after it ends.
        if self.resize_window_active() {
            return;
        }
        let node = self.get_mut(id);
        // `layout::forget(&r)` — the box was moved by something that owns it,
        // so its previous slot is not a position it ever held on screen: this
        // move is an arrival. The flag is consumed here, because "the next
        // diff" is this one.
        if std::mem::take(&mut node.forget_layout) {
            return;
        }
        // A box that is not drawn, or opted out with `layout="none"`, jumps.
        if !node.style.layout_motion || !node.contributes_paint() {
            return;
        }
        // The write goes through `edit_runs` so the motion tally learns about the first seed of a
        // box; a box that was already gliding only accumulates, so its phase does not change.
        self.edit_runs(id, |node| match node.layout_offset.as_mut() {
            Some(offset) => offset.seed(dx, dy),
            None => node.layout_offset = Some(LayoutOffset::new(dx, dy)),
        });
        self.note_rect_write(id);
    }

    /// Drops every layout offset in flight, landing each box on its slot.
    ///
    /// A viewport resize moves every box at once, so gliding through it would
    /// smear the layout across the window; the motion step calls this for the
    /// duration of the resize window.
    pub fn clear_layout_offsets(&mut self) {
        for id in self.nodes_in_phase(SlotPhase::Moving) {
            self.set_layout_offset(id, None);
        }
    }

    /// Lands a box on its slot, or puts it in flight: the one door for a layout offset.
    ///
    /// Every writer of `layout_offset` comes through here — the seeding above, the motion step
    /// retiring an arrived box, and `layout::forget` landing one — so the motion tally is a
    /// consequence of the write instead of something each site has to remember.
    pub(crate) fn set_layout_offset(&mut self, id: NodeId, offset: Option<LayoutOffset>) {
        self.edit_runs(id, |node| node.layout_offset = offset);
        // A box off its slot is drawn somewhere `resolved_rect` does not state, so this write is a
        // geometry door like any other and reports itself as one.
        self.note_rect_write(id);
    }

    /// Starts a node's exit run: the store-and-count half of "keep this node mounted until it
    /// lands".
    pub(crate) fn begin_leave(&mut self, id: NodeId, run: ExitRun) {
        self.edit_runs(id, |node| node.state.core.leaving = Some(run));
    }

    /// Starts a node's enter run.
    pub(crate) fn begin_enter(&mut self, id: NodeId, run: ExitRun) {
        self.edit_runs(id, |node| node.state.core.entering = Some(run));
    }

    /// Ends a node's enter run: the axes landed, so the node is plain live again.
    pub(crate) fn end_enter(&mut self, id: NodeId) {
        self.edit_runs(id, |node| node.state.core.entering = None);
    }

    /// Ends a node's exit run because it was taken back: the node is live again, wearing what it
    /// wore before it departed.
    ///
    /// The counterpart of [`Self::end_enter`], and the half of [`Self::begin_leave`] that was
    /// missing. A run captures the paint it departs from ([`ExitRun::base`]), so reviving is
    /// restoring that base and dropping the run: no call site has to know what the node looked
    /// like, and `Leaving` cannot outlive the removal it was started for. Without it a reused node
    /// kept its run, so the presence step went on advancing it over a node that was live again and
    /// purged a child its parent had taken back — on the `a → false → true` flip.
    ///
    /// The signal is cleared only when a run was actually dropped, so a reuse of a node that never
    /// departed does not wake the subtree that watches it.
    pub(crate) fn end_leave(&mut self, id: NodeId) {
        let leaving = self.get(id).state.core.leave_signal;
        let mut revived = false;
        let mut departure = None;
        self.edit_runs(id, |node| {
            if let Some(run) = node.state.core.leaving.take() {
                node.style.paint.composite = run.base.composite;
                node.transform = run.base.transform;
                departure = run.departure;
                revived = true;
            }
        });
        if !revived {
            return;
        }
        if let Some(signal) = leaving {
            signal.set(false);
        }
        // The clock is cancelled with the run: a component that comes back is not leaving, and it
        // paints itself from these two.
        if let Some(departure) = departure {
            departure.progress.try_set(0.0);
            departure.done.try_set(false);
        }
        self.mark_dirty(id, DirtyFlags::PAINT | DirtyFlags::INTERACTION);
    }

    /// Advances a node's exit run by `dt`, returning the run and whether it has landed.
    ///
    /// `None` when the node is not leaving — a teardown got there first. One borrow, one answer: the
    /// version this replaces advanced the run through `get_mut`, then borrowed the node *again* to
    /// clone it, with an `expect("just checked")` standing in for the promise that nothing had
    /// changed in between.
    pub(crate) fn advance_leaving(&mut self, id: NodeId, dt: f32) -> Option<(ExitRun, bool)> {
        let run = self.get_mut(id).state.core.leaving.as_mut()?;
        let done = run.advance(dt);
        Some((run.clone(), done))
    }

    /// Advances a node's enter run by `dt`, returning the run and whether its axes have landed.
    pub(crate) fn advance_entering(&mut self, id: NodeId, dt: f32) -> Option<(ExitRun, bool)> {
        let run = self.get_mut(id).state.core.entering.as_mut()?;
        let done = run.advance(dt);
        Some((run.clone(), done))
    }

    /// Records a node's reconciliation key and indexes it for stable lookup.
    pub fn bind_key(&mut self, key: Option<Key>, node: NodeId) {
        self.get_mut(node).key = key.clone();
        match key {
            // A refused binding is still the node's own key — reconciliation diffs siblings by it —
            // but the index keeps the first claimant, so a lookup cannot silently re-point.
            Some(key) => {
                self.keys.bind(key, node);
            }
            None => self.keys.unbind(node),
        }
    }

    /// Publishes each watched node's geometry, plus its children's, into the frame's table.
    pub fn publish_watched(
        &self,
        watched: impl IntoIterator<Item = NodeId>,
        mut put: impl FnMut(u64, MeasuredElement),
    ) {
        for node in watched {
            if !self.is_valid(node) {
                // A purged node leaves a stale handle behind. Skipping it is what lets a handle
                // outlive the element it was bound to without ever reading a dead slot.
                continue;
            }
            // Tight layout boxes projected through current absolute transforms, not visual
            // bounds: handles are a measurement path (slot tables match on exact heights,
            // FLIP compares deltas), and paint padding would corrupt both.
            let children: Box<[ResolvedRect]> = self
                .children(node)
                .iter()
                .filter(|&&c| self.is_valid(c))
                .map(|&c| self.node_absolute_layout_rect(c))
                .collect();
            put(
                node.packed(),
                MeasuredElement {
                    rect: self.node_absolute_layout_rect(node),
                    children,
                },
            );
        }
    }

    /// Resolves a stable key to a retained node that is still alive.
    /// Resolves a stable key to a retained node that is still alive.
    pub fn node_for_key(&self, key: &Key) -> Option<NodeId> {
        let id = self.keys.resolve(key)?;
        self.is_valid(id).then_some(id)
    }

    /// Attaches child nodes to a parent container.
    pub fn set_children(&mut self, parent: NodeId, new_children: Vec<NodeId>) {
        assert!(self.is_valid(parent));
        self.shape.note_structural();
        let mut first: Option<NodeId> = None;
        let mut prev: Option<NodeId> = None;
        for &child in &new_children {
            assert!(self.is_valid(child));
            self.slots[child.index as usize].parent = Some(parent);
            self.slots[child.index as usize].next_sibling = None;
            if let Some(p) = prev {
                self.slots[p.index as usize].next_sibling = Some(child);
            } else {
                first = Some(child);
            }
            prev = Some(child);
        }
        self.slots[parent.index as usize].first_child = first;
        // Structure changed: the union this node paints is not the union it painted, and
        // reparenting rewrote the absolute chains below. One report covers both, and it is the
        // same report a move makes, so the damage walk prunes on it without knowing which happened.
        self.note_rect_write(parent);
    }

    /// Iterates immediate child node IDs in document order (no allocation).
    #[inline(always)]
    pub fn each_child(&self, id: NodeId) -> ChildIter<'_> {
        let next = if self.is_valid(id) {
            self.slots[id.index as usize].first_child
        } else {
            None
        };
        ChildIter { arena: self, next }
    }

    /// Collects child IDs into a stack-resident buffer (spills to heap past
    /// 8 children). For indexed loops and borrow-conflicting bodies that the
    /// borrowed [`Self::each_child`] iterator cannot serve.
    #[inline(always)]
    pub fn children_vec(&self, id: NodeId) -> SmallVec<[NodeId; 8]> {
        self.each_child(id).collect()
    }

    /// Returns the immediate child node IDs of a parent container.
    ///
    /// Compatibility shim over [`Self::children_vec`]: prefer `each_child`
    /// (borrowed iteration) or `children_vec` (owned) at new call sites.
    #[inline(always)]
    pub fn children(&self, id: NodeId) -> SmallVec<[NodeId; 8]> {
        self.children_vec(id)
    }

    /// Returns the parent node ID of a child if attached.
    #[inline(always)]
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        if !self.is_valid(id) {
            return None;
        }
        self.slots[id.index as usize].parent
    }

    /// Returns the nearest named component boundary containing `id`.
    ///
    /// Components are recorded only at their retained root nodes, so this
    /// walks ancestors. Nodes outside a named component return `None` and
    /// remain eligible for the shared/unattributed bucket.
    pub fn component_owner(&self, id: NodeId) -> Option<&crate::tree::node::ComponentOwner> {
        if !self.is_valid(id) {
            return None;
        }
        let mut current = Some(id);
        while let Some(node) = current {
            if !self.is_valid(node) {
                break;
            }
            let retained = self.get(node);
            if let Some(owner) = retained.component_owner.as_ref() {
                return Some(owner);
            }
            current = self.parent(node);
        }
        None
    }

    /// Computes the absolute screen-space transformation matrix for a node.
    /// Uses a per-frame memo on each node [STAGE1 #15]: the walk stops at
    /// the nearest ancestor whose `abs_tx` is current, then fills the cache
    /// on the way back down, so M queries over depth D cost O(M+D).
    pub fn node_absolute_transform(&self, id: NodeId) -> Transform {
        if !self.is_valid(id) {
            return Transform::IDENTITY;
        }
        if self.get(id).abs_tx_frame.get() == self.tx_frame {
            return self.get(id).abs_tx.get();
        }
        let mut path = SmallVec::<[NodeId; 16]>::new();
        let mut curr = Some(id);
        while let Some(n) = curr {
            if self.get(n).abs_tx_frame.get() == self.tx_frame {
                break;
            }
            path.push(n);
            curr = self.parent(n);
        }
        let mut tx = curr
            .map(|n| self.get(n).abs_tx.get())
            .unwrap_or(Transform::IDENTITY);
        // path is leaf-up; iterate reversed to go top-down. The per-node cache is
        // behind `Cell`, so writing it through this shared borrow remains sound.
        let order: SmallVec<[NodeId; 16]> = path.iter().rev().copied().collect();
        let frame = self.tx_frame;
        for &node_id in &order {
            let node = self.get(node_id);
            tx = tx.multiply(&Transform::from_translation(
                node.resolved_rect.x,
                node.resolved_rect.y,
            ));
            let local_tx = node.effective_transform();
            if local_tx != Transform::IDENTITY {
                tx = tx.multiply(&local_tx);
            }
            node.abs_tx.set(tx);
            node.abs_tx_frame.set(frame);
        }
        tx
    }

    /// Computes the absolute screen-space origin point of a node.
    pub fn node_absolute_point(&self, id: NodeId) -> Point {
        if !self.is_valid(id) {
            return Point::ZERO;
        }
        let tx = self.node_absolute_transform(id);
        tx.transform_point(Point::new(0.0, 0.0))
    }

    /// Computes the absolute screen-space bounding box of a node.
    ///
    /// The box is projected, not rebuilt from its origin and its local size. An earlier version
    /// took the absolute origin point and paired it with the node's untransformed width and
    /// height, which is only correct while the accumulated transform is a pure translation: under
    /// rotation or scale it reported a box in the wrong place with the wrong extent. Sizing from
    /// the same transform the paint pass uses keeps this the axis-aligned envelope of what is
    /// actually drawn, which is what a caller asking for absolute bounds expects.
    pub fn node_absolute_rect(&self, id: NodeId) -> ResolvedRect {
        if !self.is_valid(id) {
            return ResolvedRect::ZERO;
        }
        let tx = self.node_absolute_transform(id);
        self.get(id).compute_visual_bounds(&tx, None)
    }

    /// Tight layout box in absolute window coordinates, projected through the live transform
    ///
    /// The measurement counterpart to [`node_absolute_rect`](Self::node_absolute_rect):
    /// settled, it equals the stored layout box the snapshot publishes; in flight, it tracks
    /// the transform. Node queries use this so handles and the engine agree.
    /// The box's own slot in window coordinates: ancestors' transforms applied, its own not.
    ///
    /// The difference from [`TreeArena::node_absolute_layout_rect`] is the whole reason this method
    /// exists. A box that paints its own pose has two rectangles — the slot layout gave it and the
    /// box it draws — and anything *measuring* such a box has to read the first. Measuring the
    /// second makes the measurement depend on the answer it is used to produce: a scrub would chase
    /// its own offset, one frame behind, for as long as the box stayed on screen.
    ///
    /// Ancestors still count, deliberately: a scrolling viewport moves its content through an
    /// ancestor's transform, and that movement is exactly what a scroll-driven motion measures.
    pub fn node_slot_rect(&self, id: NodeId) -> ResolvedRect {
        if !self.is_valid(id) {
            return ResolvedRect::ZERO;
        }
        let node = self.get(id);
        let ancestor = self
            .parent(id)
            .map_or(Transform::IDENTITY, |parent| self.node_absolute_transform(parent));
        let tx = ancestor.multiply(&Transform::from_translation(
            node.resolved_rect.x,
            node.resolved_rect.y,
        ));
        node.compute_layout_bounds(&tx)
    }

    pub fn node_absolute_layout_rect(&self, id: NodeId) -> ResolvedRect {
        if !self.is_valid(id) {
            return ResolvedRect::ZERO;
        }
        let tx = self.node_absolute_transform(id);
        self.get(id).compute_layout_bounds(&tx)
    }
}

impl Drop for TreeArena {
    fn drop(&mut self) {
        self.event_queue.clear();
        self.forget_queue.clear();
        self.focus_queue.clear();
        // Portal handles are the one registration a session makes outside itself — they live in a
        // registry shared with every other window on the thread, because a `<portal on=…>` element is
        // gone by the time the drain needs the handle. Interpreting an id after its arena is gone is
        // the failure this prevents, so a dying tree releases its own and nobody else's.
        crate::dsl::portal_registry::forget_arena(self.id);
    }
}

impl Default for TreeArena {
    fn default() -> Self {
        Self::new()
    }
}

/// Hands out arena identities. Single-threaded by construction, like the rest of
/// the engine, so one counter is the whole authority.
fn next_arena_id() -> u64 {
    thread_local! {
        static LAST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    LAST.with(|last| {
        let next = last.get() + 1;
        last.set(next);
        next
    })
}

#[cfg(test)]
#[path = "arena_tests.rs"]
mod tests;
