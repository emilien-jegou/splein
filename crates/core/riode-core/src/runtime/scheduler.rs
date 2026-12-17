// Single responsibility: Multi-phase frame execution, metrics reporting, and reactive queue drainage.

use smallvec::SmallVec;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use crate::anim::clock::Clock;
use crate::foundation::{Constraints, Key, Point};
use crate::layout::{layout_node_full, LayoutResult};
use crate::reactive::{Observer, ReactiveRuntime, SubscriberId};
use crate::runtime::boundary::{collect_layout_boundaries, prune_nested_boundaries};
use crate::tree::binding::ContainerLayoutTarget;
use crate::tree::TreeArena;
use crate::tree::{DirtyFlags, NodeId, PrimitiveDirt, SubscriberRouter};

/// Execution summary of reactive updates and layout recalculations.
/// Reactive segments produced by a rebuild plus the note mark to close.
type RebuiltChildren = Option<(Vec<crate::dsl::element::Element>, Vec<Option<Key>>)>;

struct NodeBindingOutcome {
    effective: DirtyFlags,
    pending_children: RebuiltChildren,
    rebuild_open: bool,
    note_mark: usize,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    pub flags: DirtyFlags,
    pub nodes_dirtied: usize,
    pub laid_out: bool,
    pub drain_passes: usize,
    pub paint_passes: usize,
    /// Subscriber bindings evaluated by the pre-layout drain this frame, summed over its passes.
    ///
    /// The count the proportionality audit is about: a pass that walks every row in the tree costs
    /// this many evaluations whether the frame changed one row or all of them, and no other number
    /// says so. Counted at the router lookup — an entry that names no live node is not work done.
    pub reactive_bindings: usize,
    /// Bindings the post-layout paint drain evaluated: the paint-class half of the same question.
    pub paint_bindings: usize,
    /// Nodes the damage plan walked this frame, as it reported them.
    pub damage_nodes: usize,
    /// Time from the commit's first act to the start of layout — the reactive drain, the typed
    /// event rounds and the portal reconciliation.
    ///
    /// Inside what `FrameTimings::layout` used to report alone, which made the drain invisible:
    /// a frame whose bindings cost 46 ms and whose boxes cost 3 ms could not be told from the
    /// reverse.
    pub drain: std::time::Duration,
}

struct ObserverGuard<'a> {
    runtime: &'a RefCell<ReactiveRuntime>,
}

impl<'a> ObserverGuard<'a> {
    #[inline(always)]
    fn new(runtime: &'a RefCell<ReactiveRuntime>, observer: Observer) -> Self {
        runtime.borrow_mut().push_observer(observer);
        Self { runtime }
    }
}

impl<'a> Drop for ObserverGuard<'a> {
    #[inline(always)]
    fn drop(&mut self) {
        self.runtime.borrow_mut().pop_observer();
    }
}

/// Frame scheduler coordinating reactive drainage, layout boundaries, and layout caches.
pub struct FrameScheduler {
    pub arena: TreeArena,
    /// The tree's chunk-root partition, retained across frames: the structural half of the compile
    /// pass, rebuilt only when the tree's shape changes (see `pipeline::compile::partition`).
    pub(crate) partition: crate::pipeline::compile::partition::Partition,
    pub router: SubscriberRouter,
    /// The runtime every signal in this tree resolves against.
    ///
    /// Crate-only: the public door is [`Engine::runtime`](crate::Engine::runtime), which hands out
    /// the same handle with the doc that says what holding it means. A field anyone can read is a
    /// second door nobody documented and nothing keeps in step — and a caller who kept the `Rc`
    /// could outlive the engine's own borrow discipline without meeting a single check.
    pub(crate) runtime: Rc<RefCell<ReactiveRuntime>>,
    pub root: NodeId,
    pub dirty_nodes_this_frame: SmallVec<[NodeId; 16]>,
    /// External (input/engine) marks recorded at commit: nodes no subscriber
    /// owns, so the reactive drains never re-evaluate their bindings.
    external_marks: Vec<(NodeId, DirtyFlags)>,
    /// Single frame clock feeding the reactive tickers that drive userland animation.
    pub clock: Clock,
    prev_constraints: Option<Constraints>,
    /// Subscribers a frame proved unable to settle, and how many frames of damping they have left.
    ///
    /// A binding that re-dirties what it just read pays the whole drain budget every frame: sixteen
    /// passes before layout and eight after, forever, for a value that will never settle. Damping does
    /// not silence it — the report already named it — it stops *paying* for it: a damped subscriber
    /// is applied in the frame's **first** pass and never in a repeat pass, so it still follows
    /// whatever writes it from outside (a click, a pointer move, a live signal) at frame rate, and the
    /// fan it creates costs one pass instead of sixteen.
    ///
    /// The damping expires: a tree that changed under a reported signature (a rebuilt binding, a
    /// condition that stopped re-dirtying) gets its passes back, and a view that is still unstable
    /// re-reports and is damped again.
    damped: rustc_hash::FxHashMap<SubscriberId, u32>,
    /// Bindings the pre-layout drain evaluated this frame. Reset by `commit_frame`, read into
    /// `FrameStats`, and incremented where the drain resolves a subscriber to a live node.
    reactive_bindings: usize,
}


/// How long a reported signature is denied its repeat passes, in frames (~5 s at 60 Hz).
///
/// Long enough that the fan is not re-paid every frame, short enough that a tree which changed under
/// the signature recovers on its own without a restart.
const DAMP_FRAMES: u32 = 300;

#[bon::bon]
impl FrameScheduler {
    #[builder]
    pub fn new(
        arena: TreeArena,
        router: SubscriberRouter,
        runtime: Rc<RefCell<ReactiveRuntime>>,
        root: NodeId,
    ) -> Self {
        Self {
            arena,
            partition: crate::pipeline::compile::partition::Partition::default(),
            router,
            runtime,
            root,
            dirty_nodes_this_frame: SmallVec::new(),
            external_marks: Vec::new(),
            clock: Clock::new(),
            prev_constraints: None,
            damped: rustc_hash::FxHashMap::default(),
            reactive_bindings: 0,
        }
    }

    /// Denies a reported signature its repeat passes for [`DAMP_FRAMES`] frames.
    fn damp(&mut self, stuck: &rustc_hash::FxHashSet<SubscriberId>) {
        for sub in stuck {
            self.damped.insert(*sub, DAMP_FRAMES);
        }
    }

    /// Ages the damping one frame: an expired subscriber is offered its whole budget again.
    fn age_damping(&mut self) {
        self.damped.retain(|_, frames| {
            *frames = frames.saturating_sub(1);
            *frames > 0
        });
    }

    /// The batch a repeat pass may apply: a damped subscriber is skipped, because it already had the
    /// frame's first pass.
    ///
    /// `None` means the batch was *only* the damped band: nothing in it can make progress, so the
    /// drain stops instead of walking into its budget.
    fn repeat_pass_batch(
        &self,
        dirty_subs: rustc_hash::FxHashSet<SubscriberId>,
    ) -> Option<rustc_hash::FxHashSet<SubscriberId>> {
        if self.damped.is_empty() {
            return Some(dirty_subs);
        }
        let live: rustc_hash::FxHashSet<SubscriberId> = dirty_subs
            .into_iter()
            .filter(|sub| !self.damped.contains_key(sub))
            .collect();
        (!live.is_empty()).then_some(live)
    }

    #[tracing::instrument(skip_all)]
    pub(crate) fn commit_frame(
        &mut self,
        window_constraints: Constraints,
        layout_result: &mut LayoutResult,
    ) -> FrameStats {
        crate::reactive::deferred::drain_deferred_disposals();
        self.reactive_bindings = 0;
        let t_drain = Instant::now();
        // No epoch bump here by design: the abs-tx memo stays valid across
        // frames until something actually mutates geometry (every mutation
        // path bumps — marks, placements, reparenting). A per-frame bump
        // would throw away cross-frame reuse on static frames, which is the
        // common case the cache exists for.
        self.dirty_nodes_this_frame.clear();
        self.age_damping();
        let mut external_flags = DirtyFlags::NONE;
        // Every mark since the last commit — reactive bindings and direct
        // input/engine writes alike — joins the frame's dirty set. Direct
        // writes (selection highlights, focus flags) bypass the subscriber
        // drains below, so without this their nodes never reach the damage
        // plan and paint-only changes never rasterize.
        for (node, flags) in std::mem::take(&mut self.arena.dirty_outbox) {
            self.dirty_nodes_this_frame.push(node);
            if flags.contains(DirtyFlags::INTERACTION) {
                // An axis write names a fact, not a domain: the node's interaction state changed.
                // Which domains re-evaluate is the reader's business — every binding registered a
                // subscriber carrying the flags it would invalidate — so re-run this node's
                // subscribers and let each binding's own flags decide. A writer that picks a flag
                // instead is how `if @hovered { w=320 }` compiled and never moved the box.
                let subs = self.router.subscribers_of(node);
                {
                    let mut runtime = self.runtime.borrow_mut();
                    for sub in subs {
                        runtime.notify_subscriber(sub);
                    }
                }
                let rest = flags & !DirtyFlags::INTERACTION;
                if !rest.is_empty() {
                    self.external_marks.push((node, rest));
                    external_flags |= rest;
                }
                continue;
            }
            self.external_marks.push((node, flags));
            external_flags |= flags;
        }

        let mut frame_flags = self.check_constraint_change(window_constraints);
        let (react_flags, drain_passes) = self.drain_reactive_mutations();
        frame_flags |= react_flags;
        // Typed events emitted by handlers deliver here, once the arena is free, and the reactive
        // drain that follows picks up whatever the listeners wrote: an emission is a write, not a
        // frame of its own. The loop is bounded because a listener may emit — four rounds is far
        // past any honest chain, and the cap keeps a cycle from becoming a hang.
        for _ in 0..4 {
            if !crate::event::drain(&self.arena) {
                break;
            }
            frame_flags |= self.drain_reactive_mutations().0;
        }
        // Portals reconcile after the reactive drain: builders and signal
        // writes have settled, so each portal's content list is final. A
        // mount's builders may write signals, so the reactive drain re-runs
        // and the pair alternates. The round cap is the same guard the typed
        // event loop above uses: a mount that writes a signal on every pass
        // must fail loud, not hang the frame.
        for round in 0..4 {
            let portaled =
                crate::dsl::portal_ref::drain(&self.runtime, &mut self.arena, &mut self.router);
            if portaled.is_empty() {
                break;
            }
            if round == 3 {
                tracing::error!(
                    "riode: portal drain still busy after 4 rounds ({} anchors); \
                     a mount keeps writing signals",
                    portaled.len()
                );
            }
            for node in portaled {
                self.dirty_nodes_this_frame.push(node);
            }
            frame_flags |= DirtyFlags::MEASURE | DirtyFlags::LAYOUT;
            let (react_flags, _) = self.drain_reactive_mutations();
            frame_flags |= react_flags;
        }
        frame_flags |= external_flags;

        self.dirty_nodes_this_frame
            .sort_unstable_by_key(|n| n.index);
        self.dirty_nodes_this_frame.dedup();

        // The drain, the typed event rounds and the portal reconciliation are one span: they all
        // exist to turn writes into the dirty set layout is about to read, and a frame that spends
        // 46 ms here and 3 ms in boxes is a different bug from the reverse.
        let drain = t_drain.elapsed();

        let root_dirty = self.arena.get(self.root).state.core.dirty;
        let root_needs_layout =
            root_dirty.contains(DirtyFlags::LAYOUT) || root_dirty.contains(DirtyFlags::MEASURE);
        frame_flags |= root_dirty;

        let laid_out = self.execute_layout(
            window_constraints,
            root_needs_layout,
            frame_flags,
            layout_result,
        );
        let report_flags = frame_flags & !DirtyFlags::SUBTREE_DIRTY;

        FrameStats {
            flags: report_flags,
            nodes_dirtied: self.dirty_nodes_this_frame.len(),
            laid_out,
            drain_passes,
            paint_passes: 0,
            reactive_bindings: self.reactive_bindings,
            // The paint drain has not run yet: it is the caller's to report, because it happens
            // after layout, outside the commit.
            paint_bindings: 0,
            damage_nodes: 0,
            drain,
        }
    }

    fn check_constraint_change(&mut self, window_constraints: Constraints) -> DirtyFlags {
        if self.prev_constraints != Some(window_constraints) {
            self.arena
                .mark_dirty(self.root, DirtyFlags::LAYOUT | DirtyFlags::MEASURE);
            self.dirty_nodes_this_frame.push(self.root);
            self.prev_constraints = Some(window_constraints);
            DirtyFlags::LAYOUT | DirtyFlags::MEASURE
        } else {
            DirtyFlags::NONE
        }
    }

    fn drain_reactive_mutations(&mut self) -> (DirtyFlags, usize) {
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::ReactiveUpdate);
        const MAX_DRAIN_PASSES: usize = 16;
        let mut frame_flags = DirtyFlags::NONE;
        let mut passes = 0;

        loop {
            let dirty_subs = self.runtime.borrow_mut().drain_dirty_subscribers();
            if dirty_subs.is_empty() {
                break;
            }
            passes += 1;
            // A repeat pass never applies the damped band: those subscribers had the frame's first
            // pass, and re-applying them is the fan this exists to stop. A batch that is only the
            // band ends the drain here rather than at the budget.
            let dirty_subs = if passes == 1 {
                dirty_subs
            } else {
                match self.repeat_pass_batch(dirty_subs) {
                    Some(live) => live,
                    None => break,
                }
            };
            if passes > MAX_DRAIN_PASSES {
                // The batch did not settle: something re-dirtied a binding it had just read, which
                // is either a value that depends on state it writes (`<Comp if @disabled {
                // disabled={false} } />`) or a feedback loop through layout or the pointer.
                //
                // The frame stays bounded either way — the requeue is what stops the work here, and
                // the next frame picks it up. What is *not* allowed is silence: an oscillation an app
                // never hears about reads as "the window is at 100% CPU", and that is not a
                // diagnosis. Filed once per distinct set of subscribers, so a view that spins every
                // frame costs one row and one count, not one line per frame.
                report_unsettled(&self.router, &dirty_subs, MAX_DRAIN_PASSES, "before layout");
                self.damp(&dirty_subs);
                self.runtime
                    .borrow_mut()
                    .requeue_dirty_subscribers(dirty_subs);
                break;
            }

            for sub in dirty_subs {
                if let Some((node, flags)) = self.router.lookup(sub) {
                    if self.arena.is_valid(node) {
                        self.reactive_bindings += 1;
                        if let Some(effective) = self.apply_node_binding(node, flags, sub) {
                            frame_flags.insert(effective);
                            self.dirty_nodes_this_frame.push(node);
                            self.arena.mark_dirty(node, effective);
                        }
                    }
                }
            }
        }
        (frame_flags, passes)
    }

    fn rebuild_segments(
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        segments: Vec<crate::dsl::children::ChildSegment>,
    ) -> (RebuiltChildren, usize) {
        let runtime = Rc::clone(runtime);
        runtime.borrow_mut().begin_build_window();
        let note_mark = crate::runtime::instances::pending_note_len();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::reactive::Cx::new(Rc::clone(&runtime))
                .enter(|| crate::dsl::children::flatten_segments(&segments))
        }));
        match outcome {
            Ok(spec) => {
                let keys: Vec<Option<Key>> = spec.iter().map(|e| e.key()).collect();
                (Some((spec, keys)), note_mark)
            }
            Err(payload) => {
                runtime.borrow_mut().end_build_window(false);
                std::panic::resume_unwind(payload);
            }
        }
    }

    fn apply_node_binding(
        &mut self,
        node: NodeId,
        flags: DirtyFlags,
        sub: SubscriberId,
    ) -> Option<DirtyFlags> {
        let bindings = self.arena.get(node).state.core.bindings.clone();
        // Evaluation node for context reads below: retained resolving closures
        // (scheduler-side bindings) resolve against this node's ancestors.
        let _eval_node = crate::reactive::context::enter_node(node, &self.arena);
        let mut outcome = NodeBindingOutcome {
            effective: DirtyFlags::NONE,
            pending_children: None,
            rebuild_open: false,
            note_mark: 0,
        };
        {
            // The guard covers binding evaluation, so signal writes are attributed to the
            // subscriber that caused them rather than to reconciliation.
            let _guard = ObserverGuard::new(&self.runtime, Observer::Subscriber(sub));

            Self::apply_layout_bindings(
                &mut self.arena,
                &self.runtime,
                node,
                flags,
                &bindings,
                &mut outcome,
            );
            Self::apply_paint_bindings(&mut self.arena, node, flags, &bindings, &mut outcome);
        }
        self.finish_node_binding(node, outcome)
    }

    #[allow(clippy::too_many_arguments)] // The scheduler hands one binding phase its full node-update context.
    fn apply_layout_bindings(
        arena: &mut TreeArena,
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        node: NodeId,
        flags: DirtyFlags,
        bindings: &crate::tree::binding::NodeBindings,
        outcome: &mut NodeBindingOutcome,
    ) {
        if !(flags.contains(DirtyFlags::MEASURE) || flags.contains(DirtyFlags::LAYOUT)) {
            return;
        }
        let n = arena.get_mut(node);
        let layout_changed = bindings.update_layout(&mut n.style);
        let group_layout_changed =
            bindings.update_group_layout(&mut ContainerLayoutTarget::of(&mut n.style));
        let content_changed = n
            .kind
            .primitive()
            .is_some_and(|primitive| primitive.update_bindings(bindings));
        if content_changed {
            if let Some(primitive) = n.kind.primitive_rc() {
                primitive.set_selected_span(&mut n.state, None);
            }
        }
        let presence_changed = bindings.update_presence(&mut n.state.core.presence);
        if layout_changed || group_layout_changed || content_changed || presence_changed {
            outcome
                .effective
                .insert(flags & (DirtyFlags::MEASURE | DirtyFlags::LAYOUT));
            if group_layout_changed || content_changed {
                outcome.effective.insert(DirtyFlags::PAINT);
            }
        }
        // Rebuild reactive child segments inside the subscriber observer, so nested reads remain
        // dependencies of this binding.
        if let Some(segments) = bindings.children_builder().cloned() {
            let (pending, mark) = Self::rebuild_segments(runtime, segments);
            outcome.note_mark = mark;
            if pending.is_some() {
                outcome.pending_children = pending;
                outcome.rebuild_open = true;
            }
        }
    }

    fn apply_paint_bindings(
        arena: &mut TreeArena,
        node: NodeId,
        flags: DirtyFlags,
        bindings: &crate::tree::binding::NodeBindings,
        outcome: &mut NodeBindingOutcome,
    ) {
        if !(flags.contains(DirtyFlags::PAINT) || flags.contains(DirtyFlags::SCROLL)) {
            return;
        }
        // Bound values commit directly; scroll is paint-class because it shifts transforms but
        // never changes a box.
        let n = arena.get_mut(node);
        let mut tx_changed =
            bindings.update_transform(n.state.core.declared_transform, &mut n.transform);
        // A camera is paint-class for the same reason a transform is: nothing re-measures, but every
        // op inside the plane has to be re-emitted, because the projection is part of the transform
        // chain the compile walks. Its answer was computed and discarded here, which is why a plane
        // kept painting the frame it was built with — a pan moved the camera and the picture did not
        // move, a zoom moved nothing at all.
        tx_changed |= bindings.update_camera(n.state.core.declared_camera, &mut n.camera);
        let paint_changed = bindings.update_paint(&mut n.style.paint);
        let leaf_dirt = if flags.contains(DirtyFlags::PAINT) {
            n.kind
                .primitive()
                .map(|primitive| primitive.update_paint_bindings(bindings))
                .unwrap_or_default()
        } else {
            PrimitiveDirt::None
        };
        let z_changed = bindings.update_z(&mut n.style.z_index);
        let visible_changed = bindings.update_visible(&mut n.style.visible);
        if tx_changed || paint_changed || z_changed || visible_changed {
            outcome
                .effective
                .insert(flags & (DirtyFlags::PAINT | DirtyFlags::SCROLL));
        }
        if leaf_dirt.changed() {
            outcome.effective.insert(leaf_dirt.flags());
        }
    }

    fn finish_node_binding(
        &mut self,
        node: NodeId,
        mut outcome: NodeBindingOutcome,
    ) -> Option<DirtyFlags> {
        // Reconciliation writes styles and marks nodes, so it runs with no observer
        // installed rather than being attributed to the subscriber that triggered it.
        if let Some((spec, keys)) = outcome.pending_children {
            // Reconcile every rebuild: equal keys can still carry changed static props, and each
            // child compares its own declaration at the write site, so the children that changed are
            // the ones that marked themselves. What the *parent* owes is therefore not an assumption
            // but the answer to one question — did this rebuild mark anything at all — and the marks
            // are the record of it. The old unconditional mark is what made a windowed page re-solve
            // itself on every frame: its list re-runs because a signal moved the window, and every
            // row it rebuilds says exactly what it said a frame ago.
            let before = self.arena.dirty_outbox.len();
            let runtime = Rc::clone(&self.runtime);
            crate::dsl::reconcile_children::reconcile_children(
                &runtime,
                &mut self.arena,
                &mut self.router,
                node,
                spec,
            );
            self.arena.get_mut(node).state.core.child_keys = keys;
            if self.arena.dirty_outbox.len() != before {
                self.arena
                    .mark_dirty(node, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
                outcome
                    .effective
                    .insert(DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
            }
        }
        // Close the generation window after reconciliation so rebuilt scopes are swept together.
        if outcome.rebuild_open {
            let rebuilt: rustc_hash::FxHashSet<Box<str>> =
                crate::runtime::instances::peek_note_instances_since(outcome.note_mark)
                    .into_iter()
                    .collect();
            // Dropped outside the borrow: the swept cells own effects whose `Drop` re-enters the
            // runtime to dispose their subscribers.
            let retired = self.runtime.borrow_mut().close_rebuilt_window(&rebuilt);
            drop(retired);
        }
        (!outcome.effective.is_empty()).then_some(outcome.effective)
    }

    /// Applies paint-class bindings that were written after layout.
    ///
    /// The reactive drain runs inside [`Self::commit_frame`], before layout, because a change to
    /// a node's style can change its size. That ordering leaves a gap: something that only
    /// becomes known *after* layout — a FLIP measuring where a row landed, a follow reading the
    /// box it was just given — writes a transform too late to be applied this frame, and the
    /// element it was written for is drawn one frame stale.
    ///
    /// Draining again here closes that gap, restricted to paint-class bindings. The
    /// restriction is what makes it safe to run after layout at all: a transform, a fill, an
    /// has already run. Anything that *could* change geometry is deliberately not reapplied —
    /// that would mean laying out twice per frame, and the second pass would need a third drain
    /// after it.
    ///
    /// Bounded like the main drain, for the same reason: a client that writes a bound signal from
    /// a post-layout callback would otherwise be able to spin here.
    pub fn drain_paint_after_layout(&mut self) -> (DirtyFlags, usize, usize) {
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::ReactiveUpdate);
        const MAX_DRAIN_PASSES: usize = 8;
        let mut frame_flags = DirtyFlags::NONE;
        let mut passes = 0;
        let mut bindings = 0;
        let mut deferred = rustc_hash::FxHashSet::default();

        // External writes first: the axis writer (hover/press/focus bits) and
        // friends mark PAINT through the outbox with no subscriber behind
        // them, so without this their conditional props never re-resolve.
        let external = std::mem::take(&mut self.external_marks);
        frame_flags |= self.apply_external_paint_bindings(&external);

        loop {
            let dirty_subs = self.runtime.borrow_mut().drain_dirty_subscribers();
            if dirty_subs.is_empty() {
                break;
            }
            passes += 1;
            let dirty_subs = if passes == 1 {
                dirty_subs
            } else {
                match self.repeat_pass_batch(dirty_subs) {
                    Some(live) => live,
                    None => break,
                }
            };
            if passes > MAX_DRAIN_PASSES {
                // The paint side of the same wall: a binding that writes what it painted from keeps
                // its own subscriber dirty. Bounded and requeued, and reported for the same reason
                // the layout drain reports — a view that never settles must be a row, not a fan.
                report_unsettled(&self.router, &dirty_subs, MAX_DRAIN_PASSES, "after layout");
                self.damp(&dirty_subs);
                deferred.extend(dirty_subs);
                break;
            }

            for sub in dirty_subs {
                // Anything that is not a pure paint/scroll subscriber is requeued for the next
                // frame's pre-layout drain, which can still act on it before layout runs.
                let Some((node, flags)) = self.router.lookup(sub) else {
                    continue;
                };
                if !flags.contains(DirtyFlags::PAINT) && !flags.contains(DirtyFlags::SCROLL) {
                    deferred.insert(sub);
                    continue;
                }
                // A subscriber that can also change geometry is left alone: reapplying it now
                // would dirty a box that layout has already placed, and the fix for that would
                // be a layout pass this frame cannot afford.
                if flags.contains(DirtyFlags::MEASURE) || flags.contains(DirtyFlags::LAYOUT) {
                    deferred.insert(sub);
                    continue;
                }
                if !self.arena.is_valid(node) {
                    continue;
                }
                bindings += 1;
                if let Some(effective) = self.apply_node_binding(node, flags, sub) {
                    frame_flags.insert(effective);
                    self.dirty_nodes_this_frame.push(node);
                    self.arena.mark_dirty(node, effective);
                }
            }
        }
        if !deferred.is_empty() {
            self.runtime
                .borrow_mut()
                .requeue_dirty_subscribers(deferred);
        }
        (frame_flags, passes, bindings)
    }

    /// Re-applies paint-class bindings for externally-dirtied nodes — input
    /// and engine writes (the axis writer among them) own no subscriber, so
    /// the reactive drains never see them. Paint-only on purpose: a write
    /// that could move a box goes through reconciliation, not this pass.
    fn apply_external_paint_bindings(&mut self, marks: &[(NodeId, DirtyFlags)]) -> DirtyFlags {
        let mut effective = DirtyFlags::NONE;
        for &(node, flags) in marks {
            if !flags.contains(DirtyFlags::PAINT) && !flags.contains(DirtyFlags::SCROLL) {
                continue;
            }
            if !self.arena.is_valid(node) || self.arena.get(node).state.core.bindings.is_static() {
                continue;
            }
            let bindings = self.arena.get(node).state.core.bindings.clone();
            let _eval_node = crate::reactive::context::enter_node(node, &self.arena);
            let n = self.arena.get_mut(node);
            if bindings.update_paint(&mut n.style.paint) {
                effective.insert(DirtyFlags::PAINT);
            }
        }
        effective
    }

    /// Drops marks recorded while the commit ran.
    ///
    /// `commit_frame` consumes the outbox first (external writes: input,
    /// engine), but the drain, reconciliation, and layout passes mark more
    /// nodes along the way — and the post-layout paint drain does too. Those
    /// are already represented: the drains push their nodes explicitly, and
    /// reconcile-time marks were invisible to the damage plan before the
    /// outbox existed. Carrying them into the *next* frame would report stale
    /// MEASURE/LAYOUT in its stats and could schedule spurious layout. Called
    /// once the post-layout drain has run, so only between-frame writes
    /// accumulate from here on.
    pub fn discard_commit_marks(&mut self) {
        self.arena.dirty_outbox.clear();
        self.external_marks.clear();
        // Except the offers layout moved: those are not a pass reporting itself, they are a fact the
        // parent's pass published, and the props they gate re-resolve at the top of the next frame.
        // Dropping them would make a breakpoint a value nobody re-reads.
        for node in std::mem::take(&mut self.arena.offer_changed) {
            if self.arena.is_valid(node) {
                self.arena
                    .dirty_outbox
                    .push((node, DirtyFlags::INTERACTION));
            }
        }
    }

    fn execute_layout(
        &mut self,
        window_constraints: Constraints,
        root_needs_layout: bool,
        frame_flags: DirtyFlags,
        layout_result: &mut LayoutResult,
    ) -> bool {
        let _probe = crate::runtime::semantic_probe(crate::runtime::Marker::LayoutResolve);
        const MAX_INDEPENDENT_SUBTREES: usize = 16;
        // The root constraints ARE the window: fixed placement (T3.2) anchors
        // against these dims wherever in the tree the fixed box sits.
        self.arena.window = (window_constraints.max_width, window_constraints.max_height);
        if root_needs_layout {
            layout_node_full(
                &mut self.arena,
                self.root,
                window_constraints,
                layout_result,
                Point::ZERO,
            );
            return true;
        }
        if !frame_flags.contains(DirtyFlags::LAYOUT) && !frame_flags.contains(DirtyFlags::MEASURE) {
            return false;
        }

        let mut boundaries =
            collect_layout_boundaries(&self.arena, self.root, &self.dirty_nodes_this_frame);
        if boundaries.len() > MAX_INDEPENDENT_SUBTREES || boundaries.contains(&self.root) {
            layout_node_full(
                &mut self.arena,
                self.root,
                window_constraints,
                layout_result,
                Point::ZERO,
            );
            return true;
        }

        prune_nested_boundaries(&self.arena, &mut boundaries);
        let mut did_layout = false;
        for boundary in boundaries {
            if !self.arena.is_valid(boundary) {
                continue;
            }
            let node = self.arena.get(boundary);
            // A boundary reruns layout on its own, so it needs the constraints it was resolved
            // under. Without them there is nothing to reuse and guessing `0×0` would lay the
            // subtree out against a box it never had, so the frame falls back to the root.
            let reusable = node.is_layout_boundary()
                || (!node.style.position.is_absolute() && !node.bounds_content());
            if reusable {
                let some_constraints = node.state.core.cache.last_constraints.or_else(|| {
                    match (node.style.width, node.style.height) {
                        (crate::foundation::Size::Fixed(w), crate::foundation::Size::Fixed(h)) => {
                            Some(Constraints::tight(w, h))
                        }
                        _ => None,
                    }
                });
                let Some(constraints) = some_constraints else {
                    layout_node_full(
                        &mut self.arena,
                        self.root,
                        window_constraints,
                        layout_result,
                        Point::ZERO,
                    );
                    return true;
                };

                // Compute boundary parent absolute origin once before descending top-down
                let parent_abs = self
                    .arena
                    .parent(boundary)
                    .map_or(Point::ZERO, |p| self.arena.node_absolute_point(p));

                layout_node_full(
                    &mut self.arena,
                    boundary,
                    constraints,
                    layout_result,
                    parent_abs,
                );
                did_layout = true;
            } else {
                layout_node_full(
                    &mut self.arena,
                    self.root,
                    window_constraints,
                    layout_result,
                    Point::ZERO,
                );
                did_layout = true;
                break;
            }
        }
        did_layout
    }
}

/// Files the one incident a spinning frame owes, once per distinct set of stuck bindings.
///
/// The message is deliberately fixed and the varying part — which nodes, which flags — rides the
/// detail: the registry collapses repeats on `(kind, site, message)`, so a view that oscillates every
/// frame costs one row with a count, while two *different* loops stay two rows because their node
/// lists (and so their messages) differ.
/// Files the one row a frame that cannot settle is allowed.
///
/// `drain` names *which* of the two drains stopped — the layout one runs before layout and the paint
/// one after it — because the two have different causes and the same shape: a loop that stops before
/// layout is a value reading what it writes, one that stops after it is a paint that does the same.
/// The row used to be identical for both, so two different loops collapsed into one line and a reader
/// could not tell which end of the frame was spinning.
fn report_unsettled(
    router: &SubscriberRouter,
    stuck: &rustc_hash::FxHashSet<SubscriberId>,
    budget: usize,
    drain: &str,
) {
    let mut nodes: Vec<String> = stuck
        .iter()
        .filter_map(|sub| router.lookup(*sub))
        .map(|(node, flags)| format!("node {} {:?}", node.index, flags))
        .collect();
    nodes.sort();
    let message = format!(
        "the frame did not settle {drain}: reactive bindings were still dirty after {budget} drain \
         passes — a value that depends on state it writes, or a feedback loop through layout or the \
         pointer. The frame stopped at its budget and the next frame picks it up; nothing here \
         settles by itself"
    );
    crate::runtime::incident::record(
        crate::runtime::incident::Incident::new(
            crate::runtime::incident::IncidentKind::Unstable,
            crate::runtime::incident::Site::direct("frame"),
            message,
        )
        .with_detail(nodes.join("\n")),
    );
}
