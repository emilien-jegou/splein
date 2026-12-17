// Single responsibility: Reactive signal dependency graph, batches, and notification dispatch.

use crate::foundation::snapshot::GeometrySnapshot;
use crate::reactive::census::ResourceCensus;
use crate::reactive::id::{BuildTag, SignalId, SubscriberId};
use crate::reactive::observer::Observer;
use crate::reactive::scope_identity::ScopeIdentity;
use crate::reactive::slot::SlotEntry;
use crate::reactive::ticker::{Ticker, TickerRegistry};
use rustc_hash::{FxHashMap, FxHashSet};
use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Source of unique runtime epochs, distinguishing engines thread-safely.
///
/// Epochs only need uniqueness, not order: a stale global is harmless because
/// every runtime reads it exactly once, at construction.
static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Restores observer-stack depth when user evaluation unwinds.
pub(crate) struct ObserverGuard {
    stack: Rc<ObserverStack>,
    depth: usize,
}

/// The observer stack, in a cell of its own so unwinding can always release it.
///
/// Observer push/pop pairs are manual, so a panic between them leaves a stale
/// entry that misattributes every later read. The release therefore cannot be
/// made to depend on borrowing the runtime: during unwinding the runtime is
/// exactly what the panicking frame may still be holding, and a release that
/// bails out when it is busy silently keeps the stale observer — a defect
/// hidden in another defect's aftermath.
///
/// Its own cell makes that impossible rather than unlikely. Nothing borrows the
/// stack across user code, so the guard's release always has it, and the failure
/// mode this replaces has no way to occur.
pub(crate) struct ObserverStack(RefCell<Vec<Observer>>);

impl ObserverStack {
    fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }

    /// Pushes `observer` and answers the depth before it — the value the guard
    /// truncates back to.
    fn push(&self, observer: Observer) -> usize {
        let mut stack = self.0.borrow_mut();
        let depth = stack.len();
        stack.push(observer);
        depth
    }

    fn last(&self) -> Option<Observer> {
        self.0.borrow().last().copied()
    }

    fn depth(&self) -> usize {
        self.0.borrow().len()
    }

    fn truncate(&self, depth: usize) {
        self.0.borrow_mut().truncate(depth);
    }
}

/// The observer callbacks registered for one event kind.
type ObserverHandlers = Vec<Rc<dyn Fn(&crate::input::event::ObsEvent)>>;

impl ObserverGuard {
    pub(crate) fn push(
        runtime: &Rc<RefCell<ReactiveRuntime>>,
        observer: Observer,
    ) -> Self {
        let (stack, depth) = {
            let mut rt = runtime.borrow_mut();
            // An effect's dependency set is what its *last* run read, so a run starts by dropping
            // what the previous one held: an effect that takes a different branch must stop
            // listening to the branch it left, or an unrelated write re-runs it for good (A15).
            //
            // Effects only. A node's subscriber set is assembled by several pushes per pass — one
            // per rule it evaluates, paint and measure and so on — so resetting there would delete
            // what a sibling rule subscribed a moment earlier.
            rt.forget_exhausted_effect(observer);
            let stack = Rc::clone(&rt.observer_stack);
            let depth = rt.observer_stack.push(observer);
            (stack, depth)
        };
        Self { stack, depth }
    }
}

impl Drop for ObserverGuard {
    fn drop(&mut self) {
        self.stack.truncate(self.depth);
    }
}

/// One call-site-keyed hook slot: the filed value plus the type it was filed as.
///
/// The type name exists so a hook whose signature changed across edits fails loudly
/// with both types named, instead of silently allocating fresh state and resetting
/// the component.
pub(crate) struct KeyedSlot {
    pub(crate) value: Rc<dyn Any>,
    pub(crate) type_name: &'static str,
}

/// One value slot in the reactive store: the value plus its era.
///
/// `value` is `None` while the slot sits on the free list. The generation is
/// what makes a stale handle fail loudly instead of aliasing a reused slot.
pub(crate) struct SignalSlot {
    pub(crate) value: Option<Box<dyn Any>>,
    pub(crate) generation: u32,
}

/// Handle to a registered post-layout callback, for taking it back out.
///
/// Issued by [`ReactiveRuntime::register_post_layout`] and consumed by
/// [`ReactiveRuntime::unregister_post_layout`]. A plain `usize` would do, but the
/// newtype keeps it from being mistaken for a signal or subscriber id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PostLayoutId(pub(crate) usize);

/// Central reactive state store managing signals, derived values, and observers.
pub struct ReactiveRuntime {
    /// Unique identity of this runtime, minted once at construction.
    ///
    /// `Copy` handles name this epoch instead of holding an `Rc`: resolution
    /// matches handle epoch against runtime epoch, so cross-engine use fails
    /// loudly rather than writing into the wrong graph.
    pub(crate) epoch: u64,
    pub(crate) values: Vec<SignalSlot>,
    /// Indices of free slots; popped (LIFO) by `create_signal`.
    free_slots: Vec<usize>,
    pub(crate) subscribers: FxHashMap<SignalId, crate::reactive::subscriptions::SubscriberList>,
    /// Global input observers, notified by the engine's input pump after
    /// per-node routing (see `input::GlobalObserver`).
    pub(crate) global_observers: Vec<crate::input::event::GlobalObserver>,
    pub(crate) effects: FxHashMap<SubscriberId, Rc<dyn Fn()>>,
    pub(crate) listeners: FxHashMap<SubscriberId, Rc<dyn Fn()>>,
    pub(crate) computed_dirty: FxHashSet<SignalId>,
    /// Type-erased recompute closures for live derivations, keyed by slot.
    ///
    /// Lets a write eagerly refresh every transitive derivation in
    /// dependency-first order without calling back into user handles, so
    /// deep chains cannot overflow the call stack through nested `get()`.
    /// Entries are added by `Computed::new` and removed by `dispose_computed`.
    pub(crate) computed_recompute: FxHashMap<SignalId, Rc<dyn Fn() -> Box<dyn Any>>>,
    /// Reverse edge index: sources each live derivation currently reads.
    ///
    /// Lets `dispose_computed` unlink exactly the subscriber sets that
    /// reference the id instead of sweeping every set in the runtime, which
    /// keeps teardown of large graphs linear rather than quadratic.
    /// Recorded in `track_read` whenever the reading observer is a derivation.
    pub(crate) computed_sources: FxHashMap<SignalId, FxHashSet<SignalId>>,
    observer_stack: Rc<ObserverStack>,
    dirty_subscribers: FxHashSet<SubscriberId>,
    pending_subscribers: FxHashSet<SubscriberId>,
    batch_depth: usize,
    /// Signals written inside the current batch, collapsed to a set so
    /// repeated writes to the same signal walk the graph once.
    ///
    /// Drained with a single invalidation when the outermost batch scope
    /// exits, which is what makes a burst of writes pay marking only once
    /// instead of once per write.
    pending_roots: FxHashSet<SignalId>,
    /// Scratch buffers reused by `invalidate_roots` [STAGE0 #27] to avoid
    /// per-write `FxHashSet`+`Vec` allocation. Cleared on each use; never
    /// held across effect-body execution (bodies run after `&mut` release).
    invalidate_visited: FxHashSet<SignalId>,
    invalidate_stack: Vec<SignalId>,
    /// Membership set for the observers `invalidate_roots` has already queued.
    ///
    /// It exists because the walk used to ask a `SmallVec` whether it contained each observer, so
    /// one write to a signal that N rows read cost N²/2 comparisons before any of them was
    /// notified: 4 000 rows spent 87 ms in the tick advance where 2 000 spent 5.4 ms. The vector
    /// stays, because the order it holds is the order subscribers are notified in; this is the
    /// refusal that makes the walk linear.
    invalidate_pending: FxHashSet<Observer>,
    next_subscriber_id: usize,
    on_dirty: Option<Rc<dyn Fn()>>,
    /// The synchronous effect dispatch: queue, depth, budget.
    pub(crate) dispatcher: Dispatcher,
    /// The wake a *background* completion may call.
    ///
    /// Separate from `on_dirty` for one reason: the closure runs on a worker thread, so it has to be
    /// `Send + Sync`, and `on_dirty` is an `Rc` of a UI-thread callback. A worker that has just
    /// queued a result has not written a signal — applying it needs a frame the completion cannot
    /// otherwise ask for — so this is the one capability that crosses back without touching UI state.
    wake: Option<Arc<dyn Fn() + Send + Sync>>,

    tickers: TickerRegistry,
    /// Mount epoch stamping ticker registrations. Full-tree replacement
    /// (`Engine::switch_root`) bumps it and retires older tickers, so the
    /// previous demo's clocks and drivers stop with its tree.
    ticker_epoch: u64,
    /// Owner tags for effect registrations made during reload builds.
    ///
    /// Effects self-dispose on drop, but a reload re-runs bodies whose handles were
    /// recalled (not dropped) — without ownership the re-registered twin would run
    /// beside the original forever. Swept by generation on commit/abort.
    effect_owners: FxHashMap<SubscriberId, BuildTag>,
    /// Reverse index [STAGE0 #17/#26]: signals each effect/subscriber reads,
    /// so disposal unlinks exactly those sets instead of sweeping all.
    pub(crate) effect_sources: FxHashMap<SubscriberId, Vec<SignalId>>,
    /// Owner tags for listener registrations made during reload builds. Same sweep.
    listener_owners: FxHashMap<SubscriberId, BuildTag>,
    /// Owner tags for signal slots allocated during reload builds. Same sweep.
    ///
    /// Plain signals have no `Drop` — handles are `Copy` — so nothing disposes a
    /// slot when its owner goes away. Without this, a hook state swept by a reload
    /// would take its signals' *names* with it and leave the values behind: every
    /// rebuild of that component allocates a fresh slot and the runtime grows for
    /// its whole life. Tracking the slot against the same build tag the effects and
    /// listeners use makes disposal one rule instead of a duty each owner has to
    /// remember.
    signal_owners: FxHashMap<SignalId, BuildTag>,
    /// Monotonic generation stamping full-tree builds. Bumped when a window opens.
    build_gen: u64,
    /// Nesting depth of open build windows. Full-tree construction spans calls
    /// (the app builds the element tree, then the engine reconciles it), so windows
    /// nest: only the outermost close sweeps, and every nested part shares one generation.
    build_depth: usize,
    /// The generation tagging registrations while `build_depth > 0`.
    ///
    /// `None` outside a window — which is where normal reactive rebuilds live, so their
    /// registrations stay untracked and the non-reload paths behave exactly as before.
    build_tag: Option<u64>,
    frame_seconds: f32,

    /// The window this runtime is laying out in, written by the engine on every size or density
    /// change. A plain value as well as a signal, because the signal only exists once a view asked
    /// for one, and a late reader must not see zero.
    viewport: crate::foundation::Viewport,
    /// What `use_window_size()` hands out, created on first use and written by the engine with it.
    viewport_signal: Option<crate::reactive::Signal<crate::foundation::Viewport>>,
    /// Whether the window is focused right now.
    ///
    /// The one piece of app-level state a *policy* needs and nothing published: a query that refetches
    /// on focus, a paused animation, an idle timer. Kept beside the viewport because it is the same kind
    /// of fact — something the runner knows about the window and the tree can read.
    window_focused: bool,
    /// The signal `use_window_focused()` reads, created on first use.
    focus_signal: Option<crate::reactive::Signal<bool>>,
    /// A clipboard write a view asked for, waiting for the next frame.
    ///
    /// The router owns the clipboard and syncs it to the OS after each frame; a view cannot reach
    /// either. So the write is queued here and the engine hands it over at the top of the frame —
    /// the same shape as the queued wheel events, and for the same reason.
    clipboard_out: Option<crate::input::ClipboardPayload>,
    /// What the clipboard currently holds, written by the engine whenever the payload changes.
    ///
    /// The mirror of `clipboard_out`: that is a view writing, this is a view reading, and a paste of
    /// an image has no other way to reach one — nothing in core inserts pixels into a run.
    clipboard_signal: Option<crate::reactive::Signal<Option<crate::input::ClipboardPayload>>>,
    /// A drag a view wants to carry out of the window, waiting for the next frame.
    ///
    /// The same seam a clipboard write crosses: a view cannot start a drag — only the platform holds
    /// the pointer serial a drag begins with — so the request is queued here and the host drains it
    /// at the moment the gesture that asked for it is being handled.
    drag_out: Option<crate::input::DragPayload>,
    /// What a drag from another application is doing over this window.
    ///
    /// Written by the runner from the window's own file-drop events, read by `use_file_drop()`. One
    /// signal rather than four: a hover and a drop are the same gesture seen at two moments, and a
    /// drop zone that read the pair from two signals could draw a highlight for a drag that already
    /// landed.
    file_drop_signal: Option<crate::reactive::Signal<crate::input::FileDrop>>,
    /// Every window the app declared, shared with the other windows' runtimes.
    ///
    /// Set by the boot for every window, main one included. The hub is what a view reaches through
    /// `use_window()`: it holds the declarations a key resolves against and the queue the event loop
    /// drains, both of which must be the same objects in every window — a view in one window asks for
    /// another, and the window that opens is a fact all of them read.
    windows: Option<Rc<crate::app::window::Windows>>,
    /// The declaration this runtime belongs to, published by the boot.
    window_id: Option<crate::app::window::WindowId>,
    /// The set of open windows as `use_window()` reads it, created on first use.
    ///
    /// Per runtime rather than in the hub, because a signal belongs to one reactive graph: the runner
    /// writes whichever signal each window carries, so a view that asks late still sees the current
    /// set and every change after it.
    windows_signal: Option<crate::reactive::Signal<crate::app::window::OpenWindows>>,
    /// Motion hand-off attached to the next write of each signal, consumed once.
    ///
    /// The reactive graph stores this as an opaque number and never interprets it: only a
    /// physics adapter does. Keeping it here rather than on the signal is what lets a
    /// gesture hand its velocity to a spring without the graph knowing what a spring is.
    motion_handoff: FxHashMap<SignalId, f32>,
    /// Hook state kept per component instance, so a rebuilt component finds its own state.
    ///
    /// Keyed by the instance identity a scope was entered under, then by hook call order.
    /// A component body always calls its hooks in the same order, so the index is a stable
    /// name for "the second signal this component allocates" across rebuilds.
    pub(crate) hook_states: FxHashMap<ScopeIdentity, Vec<Option<SlotEntry>>>,
    /// Call-site-keyed hook state, for hooks that must survive conditional execution.
    ///
    /// Same instance keying as [`Self::hook_states`], but the second key is the hook's
    /// call-site identity (`file:line` or an explicit name) rather than its ordinal.
    /// A hook skipped on one build simply leaves its entry untouched, so later hooks
    /// never shift slots when an earlier one is conditional.
    pub(crate) keyed_hook_states: FxHashMap<ScopeIdentity, FxHashMap<&'static str, KeyedSlot>>,
    /// How many retained nodes each live hook scope owns.
    ///
    /// The count is the whole reason this exists rather than a flag: a keyed row may produce several
    /// top-level elements, and a scope's state may only be dropped when the *last* of them leaves.
    /// A scope appears here when its first node binds and leaves when its last node is purged; the
    /// disposal itself is `hooks::drop_instance_subtree_state`.
    ///
    /// Nodes are counted, not referenced: the tree writes the scope on the node, and reconciliation
    /// reports the transition through one verb, so the two halves cannot drift.
    scope_nodes: FxHashMap<ScopeIdentity, u32>,
    /// The departure each component declared with `use_exit`, by the scope that built it.
    ///
    /// The two sides of one join: a hook runs in a body and has no node, and a removal has a node
    /// and no slot. Overwritten on every build (so a changed argument takes effect at the next
    /// removal) and cleared when the component is purged, so it cannot outlive the instance that
    /// filed it. One entry per live component.
    component_departures: FxHashMap<ScopeIdentity, crate::dsl::presence::Departure>,
    /// The arrivals components filed with `use_enter`, by the scope that filed them. The mirror of
    /// `component_departures`, and read by the same kind of caller: the *mount* has a node and no
    /// scope, so the registration is the join.
    component_arrivals: FxHashMap<ScopeIdentity, crate::dsl::presence::Arrival>,
    /// Open `layout::transaction` windows, by depth, and whether the next layout pass must land.
    ///
    /// Session state, not thread state. As a thread-local, engine A's open window was consumed by
    /// whichever engine laid out first: A's boxes glided when they should have landed, and B's landed
    /// when they should have glided — one window, two wrong answers.
    landing_depth: u32,
    landing_pending: bool,
    /// Shared-element hand-offs: the rect an unmounting `layout-id` holder left for its successor.
    ///
    /// On the runtime rather than on the tree because the two ends are a purge and a post-layout
    /// callback, and the runtime is the per-session object both of them hold.
    layout_ids: crate::dsl::layout_id::LayoutIdRegistry,
    /// Where every element holding a geometry handle ended up this frame.
    ///
    /// The one place the reactive layer touches geometry. It is a plain table rather than a
    /// signal graph precisely because reading it must stay a read: a client asking where a row
    /// landed is not a change to anything, and turning it into a notification would let a
    /// measurement schedule the frame that invalidates the measurement.
    snapshot: GeometrySnapshot,
    /// Opaque element identities whose geometry is published each frame, because something
    /// asked to read it.
    ///
    /// Deliberately not a tree `NodeId`: the reactive layer never learns what a node is. The
    /// tree packs its generational id into the `u64` on the way in (`watch_geometry`) and
    /// unpacks it on the way out (`watched_geometry`), so generation staleness is still
    /// caught at publication time without the graph importing the arena.
    ///
    /// A set rather than a list: the publish pass writes each one into a table keyed by the same
    /// index, so the order it visits them in cannot matter, and a handle that is bound and
    /// unbound repeatedly must not grow the list.
    watched: FxHashSet<u64>,
    /// Work that has to happen after layout has placed things and before the frame is compiled.
    ///
    /// This exists for one reason: a client that reacts to where layout put something cannot use
    /// a ticker, because tickers run *before* layout. A FLIP is the case in point — it has to
    /// compare the position from last frame against the position layout just chose, and the
    /// result has to reach the transform before the frame is compiled. Sampling from a ticker
    /// would compare against a stale position and apply its answer a frame late, which shows up
    /// as the element visibly sitting at its destination for one frame before jumping back to
    /// animate.
    ///
    /// It is an ordering seam and nothing more. No animation state lives here, and the callbacks
    /// are ordinary client code: the engine runs them in a defined order because that order is
    /// part of the frame's contract, not because it wants to know what they do.
    post_layout: RefCell<PostLayout>,
    /// In-flight tasks, keyed by task id, drained by
    /// [`crate::reactive::pump_tasks`].
    ///
    /// Each entry owns the channel its worker sends on *and* the closure that
    /// consumes what arrives, so a result can only ever reach the applier that
    /// asked for it — there is no erased value to match against an id.
    pub(crate) task_slots:
        FxHashMap<crate::reactive::task::TaskId, Box<dyn crate::reactive::task::TaskSlot>>,
    /// Handed to workers as their completion stamp, so results apply in the
    /// order they were produced rather than the order they were spawned.
    pub(crate) task_clock: Arc<AtomicU64>,
    pub(crate) next_task_id: u64,
    /// Jobs the pool refused, waiting for a frame that can admit them.
    pub(crate) deferred: super::task::DeferredJobs,
    /// Tasks this session gave up on because no frame ever got them a worker.
    pub(crate) rejected_tasks: u64,
}

/// Post-layout callbacks, each under a handle so its owner can take it back out.
///
/// A callback registered by a keyed row has to leave when the row does. Without a handle
/// the list is append-only: every row that ever mounted keeps its callback forever, and a
/// long-lived list (or a hot-reload loop) grows the per-frame walk without bound. The handle
/// is what turns "insert on rebuild" into explicit cleanup plus setup.
type PostLayoutCallback = Rc<dyn Fn(f32)>;
struct PostLayout {
    next_id: usize,
    entries: Vec<(PostLayoutId, Option<ScopeIdentity>, PostLayoutCallback)>,
}

impl PostLayout {
    fn new() -> Self {
        Self {
            next_id: 0,
            entries: Vec::new(),
        }
    }

    fn insert(
        &mut self,
        owner: Option<ScopeIdentity>,
        work: Rc<dyn Fn(f32)>,
    ) -> PostLayoutId {
        let id = PostLayoutId(self.next_id);
        self.next_id += 1;
        self.entries.push((id, owner, work));
        id
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn remove(&mut self, id: PostLayoutId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(existing, _, _)| *existing != id);
        self.entries.len() != before
    }

    /// Takes out every callback owned by `root` or a scope nested inside it.
    ///
    /// Returns them rather than dropping them here: a callback owns the cell that registered it,
    /// and that cell owns an element handle, so dropping one can re-enter the runtime. Its caller
    /// drops the answer after the borrow is released.
    fn take_owned_by(&mut self, root: &ScopeIdentity) -> Vec<PostLayoutCallback> {
        let mut taken = Vec::new();
        self.entries.retain(|(_, owner, callback)| match owner {
            Some(owner) if owner.is_descendant_of(root) => {
                taken.push(Rc::clone(callback));
                false
            }
            _ => true,
        });
        taken
    }

    /// Takes every callback out, for a session that is going away.
    fn take_all(&mut self) -> Vec<PostLayoutCallback> {
        std::mem::take(&mut self.entries)
            .into_iter()
            .map(|(_, _, callback)| callback)
            .collect()
    }
}

/// How many effect actions one settle may run before it concludes it is cycling.
///
/// Generous for real work — a frame's cascade is dozens, not thousands — and small enough that a
/// cycle ends within a frame instead of growing the stack until the process dies.
const SETTLE_BUDGET: usize = 1024;

/// One effect action waiting to run, with the observer that owns it.
///
/// The owner is what makes a stalled settle *attributable*: without it the only thing a cycle can
/// say is "something looped".
pub(crate) struct Queued {
    owner: Option<SubscriberId>,
    run: Rc<dyn Fn()>,
}

impl Queued {
    pub(crate) fn owned(owner: SubscriberId, run: Rc<dyn Fn()>) -> Self {
        Self {
            owner: Some(owner),
            run,
        }
    }
}

/// The synchronous effect dispatch: one queue, one drainer, one budget.
///
/// Signal writes used to invoke the effects they dirtied on the caller's stack, so an effect that
/// wrote a signal recursed instead of settling — the scheduler's drain budget is a different path
/// and never saw it — and a body re-entering its own `EffectCell` borrow was the other exit. The
/// queue makes the recursion a loop: a nested write appends, the outermost drainer runs.
#[derive(Default)]
pub(crate) struct Dispatcher {
    queue: VecDeque<Queued>,
    /// How many drains are live. Only the one that took the depth from zero runs the queue.
    depth: u32,
    /// Actions run by the live drain.
    ran: usize,
    /// How many times each owning observer ran in the live drain.
    repeats: FxHashMap<SubscriberId, usize>,
    /// Settles that hit the budget. Monotonic, so a probe can tell a damped cycle from a slow one.
    stalled: u64,
}

impl Dispatcher {
    /// The observer that ran most in the last stalled settle, with its count.
    pub(crate) fn worst_repeat(&self) -> Option<(usize, usize)> {
        self.repeats
            .iter()
            .max_by_key(|(_, count)| **count)
            .map(|(id, count)| (id.0, *count))
    }
}

/// Re-arms a derivation whose owner replaced its source closure.
///
/// A hook-owned derivation outlives the closure that fed it: a rebuilt component hands it a
/// new one with different captures. What the old closure read is not what the new one reads,
/// so the recorded sources are dropped first — otherwise the derivation stays subscribed to a
/// signal it no longer reads (waking for nothing) and never subscribes to the one it does
/// (never waking at all). Marking it dirty makes the next read recompute from scratch, and
/// walking its dependents is what tells a receiver that read it last build to read it again.
pub(crate) fn rearm_computed(runtime: &Rc<RefCell<ReactiveRuntime>>, id: SignalId) {
    let effects = {
        let mut rt = runtime.borrow_mut();
        rt.forget_computed_sources(id);
        rt.invalidate_roots(std::slice::from_ref(&id))
    };
    settle(runtime, effects);
}

/// Runs every queued effect action, or stops and names the cycle.
pub(crate) fn settle(runtime: &Rc<RefCell<ReactiveRuntime>>, first: Vec<Queued>) {
    {
        let mut rt = runtime.borrow_mut();
        rt.dispatcher.queue.extend(first);
        if rt.dispatcher.depth > 0 {
            // A write from inside an action: the outer drain will run this. Recursing here is the
            // stack overflow the queue exists to prevent.
            return;
        }
        rt.dispatcher.depth = 1;
        rt.dispatcher.ran = 0;
    }
    let mut drain = DrainGuard {
        runtime,
        stalled: false,
    };
    loop {
        let Some(queued) = runtime.borrow_mut().dispatcher.queue.pop_front() else {
            break;
        };
        let over = {
            let mut rt = runtime.borrow_mut();
            rt.dispatcher.ran += 1;
            if let Some(owner) = queued.owner {
                *rt.dispatcher.repeats.entry(owner).or_insert(0) += 1;
            }
            rt.dispatcher.ran > SETTLE_BUDGET
        };
        if over {
            drain.stalled = true;
            let mut rt = runtime.borrow_mut();
            rt.dispatcher.stalled += 1;
            let worst = rt.dispatcher.worst_repeat();
            if rt.dispatcher.stalled == 1 {
                match worst {
                    Some((owner, count)) => tracing::error!(
                        observer = owner,
                        runs = count,
                        budget = SETTLE_BUDGET,
                        "riode: an effect cycle did not settle — one observer re-dirtied itself \
                         until the dispatch budget ran out; the effect is disabled for this settle"
                    ),
                    None => tracing::error!(
                        budget = SETTLE_BUDGET,
                        "riode: an effect cycle did not settle within the dispatch budget"
                    ),
                }
            }
            break;
        }
        // The borrow is released: an action is user code and writes signals.
        (queued.run)();
    }
}

/// Ends a drain, on the way out and on the way out unwinding.
///
/// `depth` is what tells a nested write whether a drain is already running. Resetting it only on
/// the normal path meant one caught panic left it at one: every later write appended to the queue
/// of a drain that would never run again, so the window kept up and stopped reacting to anything.
/// What is still queued is dropped rather than run — the panic may have left the graph half
/// updated, and a stalled settle would only restart its own cycle — but it is counted and said
/// out loud, because "some of your effects did not run" is a fact the author cannot otherwise see.
struct DrainGuard<'a> {
    runtime: &'a Rc<RefCell<ReactiveRuntime>>,
    /// Set when the loop stopped because it hit its budget, which already reported itself.
    stalled: bool,
}

impl Drop for DrainGuard<'_> {
    fn drop(&mut self) {
        let mut rt = self.runtime.borrow_mut();
        let abandoned = rt.dispatcher.queue.len();
        rt.dispatcher.depth = 0;
        rt.dispatcher.ran = 0;
        rt.dispatcher.repeats.clear();
        rt.dispatcher.queue.clear();
        let unwound = !self.stalled && std::thread::panicking();
        if unwound && abandoned > 0 {
            tracing::error!(
                dropped = abandoned,
                "riode: an effect panicked, so the actions still queued behind it were discarded; \
                 the effects that would have run did not run"
            );
        }
    }
}

impl ReactiveRuntime {
    pub fn new() -> Self {
        Self {
            epoch: NEXT_EPOCH.fetch_add(1, Ordering::Relaxed),
            values: Vec::new(),
            free_slots: Vec::new(),
            subscribers: FxHashMap::default(),
            effects: FxHashMap::default(),
            listeners: FxHashMap::default(),
            global_observers: Vec::new(),
            computed_dirty: FxHashSet::default(),
            computed_recompute: FxHashMap::default(),
            computed_sources: FxHashMap::default(),
            observer_stack: Rc::new(ObserverStack::new()),
            dirty_subscribers: FxHashSet::default(),
            pending_subscribers: FxHashSet::default(),
            batch_depth: 0,
            pending_roots: FxHashSet::default(),
            next_subscriber_id: 1,
            on_dirty: None,
            dispatcher: Dispatcher::default(),
            wake: None,
            // Test mode adopted at creation: a runtime created while the
            // pending flag was set skips animation; runtimes created before
            // it never see the flag, so tests cannot race each other.

            tickers: TickerRegistry::default(),
            ticker_epoch: 0,
            effect_owners: FxHashMap::default(),
            effect_sources: FxHashMap::default(),
            invalidate_visited: FxHashSet::default(),
            invalidate_stack: Vec::new(),
            invalidate_pending: FxHashSet::default(),
            listener_owners: FxHashMap::default(),
            signal_owners: FxHashMap::default(),
            build_gen: 0,
            build_depth: 0,
            build_tag: None,
            frame_seconds: 0.0,

            viewport: crate::foundation::Viewport::ZERO,
            viewport_signal: None,
            window_focused: true,
            focus_signal: None,
            clipboard_out: None,
            clipboard_signal: None,
            file_drop_signal: None,
            drag_out: None,
            windows: None,
            window_id: None,
            windows_signal: None,
            motion_handoff: FxHashMap::default(),
            hook_states: FxHashMap::default(),
            keyed_hook_states: FxHashMap::default(),
            scope_nodes: FxHashMap::default(),
            component_departures: FxHashMap::default(),
            component_arrivals: FxHashMap::default(),
            layout_ids: crate::dsl::layout_id::LayoutIdRegistry::new(),
            landing_depth: 0,
            landing_pending: false,
            snapshot: GeometrySnapshot::new(),
            watched: FxHashSet::default(),
            post_layout: RefCell::new(PostLayout::new()),
            task_slots: FxHashMap::default(),
            task_clock: Arc::new(AtomicU64::new(0)),
            next_task_id: 0,
            deferred: super::task::DeferredJobs::default(),
            rejected_tasks: 0,
        }
    }

    /// The frame's geometry table, shared with every element handle on this runtime.
    ///
    /// Returned by value because the table is a shared view rather than the data itself: handing
    /// out a clone costs a refcount, and two callers must not be able to diverge.
    pub fn snapshot(&self) -> GeometrySnapshot {
        self.snapshot.clone()
    }

    /// Asks for an element's box to be published after every layout.
    ///
    /// Called by the reconciler when an element binds a handle. Idempotent, because a rebuild
    /// binds the same handle again. Takes the tree's packed element identity (`NodeId::packed`);
    /// the value is opaque here and unpacked by the publish pass.
    pub fn watch_geometry(&mut self, packed: u64) {
        self.watched.insert(packed);
    }

    /// Stops publishing a node that has been purged from the retained tree.
    pub fn unwatch_geometry(&mut self, packed: u64) {
        self.watched.remove(&packed);
    }

    /// Whether anything is watching geometry at all.
    ///
    /// The publish pass is skipped outright when nothing is, so the common case of a scene with
    /// no handles costs one branch.
    pub fn geometry_watched(&self) -> bool {
        !self.watched.is_empty()
    }

    /// Drops last frame's measurements, before layout writes this frame's.
    pub fn begin_geometry_frame(&mut self) {
        if self.watched.is_empty() {
            return;
        }
        self.snapshot.clear();
    }

    /// The watched indices, cloned out so publication can read the arena while iterating.
    ///
    /// Exposed as a slice-producing accessor rather than handing out the set, because the
    /// publish pass holds a borrow of the arena at the same time.
    pub fn watched_geometry(&self) -> Vec<u64> {
        self.watched.iter().copied().collect()
    }

    /// Registers work to run after layout, before the frame is compiled.
    ///
    /// Called once per owning component rather than per frame, so this list grows with the number
    /// of components that need the ordering and not with the number of frames.
    ///
    /// Returns the handle needed to take the callback back out again with
    /// [`Self::unregister_post_layout`]. A caller that never will (engine-owned work) can ignore
    /// it; a caller that re-registers on every rebuild should not, or the list grows by one per
    /// rebuild.
    pub fn register_post_layout(&self, work: impl Fn(f32) + 'static) -> PostLayoutId {
        self.post_layout.borrow_mut().insert(None, Rc::new(work))
    }

    /// Registers post-layout work that names the mounted scope it belongs to.
    ///
    /// The scope is what lets an unmount take the callback with it — which is the difference between
    /// a FLIP that stops sampling when its row goes and one that samples a dead box every frame for
    /// the life of the session. A callback registered without a scope is engine-owned and stays; a
    /// hook that re-registers must not use this and then re-register anyway, since the disposal only
    /// fires when the scope's last node leaves.
    pub(crate) fn register_post_layout_for(
        &self,
        scope: &ScopeIdentity,
        work: impl Fn(f32) + 'static,
    ) -> PostLayoutId {
        self.post_layout
            .borrow_mut()
            .insert(Some(scope.clone()), Rc::new(work))
    }

    /// Drops every post-layout callback owned by `root` or a scope nested inside it.
    ///
    /// Called by scope disposal, outside the runtime borrow: each callback owns the cell that
    /// registered it, and that cell's teardown reads and writes signals through this runtime.
    pub(crate) fn retire_post_layout(&mut self, root: &ScopeIdentity) -> Vec<PostLayoutCallback> {
        self.post_layout.borrow_mut().take_owned_by(root)
    }

    /// Drops every post-layout callback, for a session that is going away.
    pub(crate) fn take_post_layout(&mut self) -> Vec<PostLayoutCallback> {
        self.post_layout.borrow_mut().take_all()
    }

    /// Removes a previously registered post-layout callback. Returns whether one was there.
    ///
    /// Idempotent: unregistering a handle twice (or one already cleared) is a no-op, so a
    /// teardown that races a reload sweep does not have to coordinate.
    pub fn unregister_post_layout(&self, id: PostLayoutId) -> bool {
        self.post_layout.borrow_mut().remove(id)
    }

    /// A copy of the registered callbacks, sharing each one rather than moving it.
    ///
    /// The list is *not* drained: registration is permanent, and a callback that ran once has to run
    /// again next frame. Cloning the `Rc`s is what lets the borrow be released before any of them
    /// runs, so a callback that reads a signal cannot re-enter the `RefCell` this list lives in.
    fn post_layout_snapshot(&self) -> Vec<Rc<dyn Fn(f32)>> {
        self.post_layout
            .borrow()
            .entries
            .iter()
            .map(|(_, _, cb)| Rc::clone(cb))
            .collect()
    }

    /// Number of registered post-layout callbacks. Tests and diagnostics only.
    pub fn post_layout_count(&self) -> usize {
        self.post_layout.borrow().entries.len()
    }

    /// Attaches a motion hand-off to the next write of `id`.
    ///
    /// Used when a gesture ends: the value says where to go, and the hand-off says with what
    /// velocity to get there, which is the difference between a flick that carries and a
    /// card that stops dead.
    pub fn set_motion_handoff(&mut self, id: SignalId, velocity: f32) {
        self.motion_handoff.insert(id, velocity);
    }

    /// Takes the pending hand-off for `id`, if any, clearing it.
    ///
    /// Single-shot by design: a hand-off describes one gesture ending, so a transition must
    /// consume it once rather than reapplying the same velocity every frame.
    pub fn take_motion_handoff(&mut self, id: SignalId) -> Option<f32> {
        self.motion_handoff.remove(&id)
    }

    /// Sets global invalidation callback invoked whenever subscribers become dirty.
    pub fn set_on_dirty<F: Fn() + 'static>(&mut self, hook: F) {
        self.on_dirty = Some(Rc::new(hook));
    }

    /// Installs the wake a completed task calls from its worker thread.
    ///
    /// The application's door: it owns the event loop, so it is the only level that can ask for a
    /// frame from another thread. `Send + Sync` is the whole contract — the closure may run on any
    /// worker, it must not touch UI state, and it must schedule the session rather than pump it.
    pub fn set_wake_handle<F: Fn() + Send + Sync + 'static>(&mut self, wake: F) {
        self.wake = Some(Arc::new(wake));
    }

    /// The installed wake, for a task about to hand its result to a worker.
    pub(crate) fn wake_handle(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        self.wake.clone()
    }

    /// Whether a spawned task has not produced its result yet.
    ///
    /// An idle loop has to treat pending work as a reason to stay awake: a slot is a receiver
    /// somebody is still going to write, and nothing else in the tree knows about it.
    #[must_use]
    pub fn has_pending_tasks(&self) -> bool {
        !self.task_slots.is_empty()
    }

    /// Registers a frame-driven ticker under the current mount epoch.
    pub fn register_ticker(&mut self, ticker: Box<dyn Ticker>) {
        let epoch = self.ticker_epoch;
        let owner = self.current_build_tag();
        self.tickers.push(epoch, owner, ticker);
    }

    /// Registers a ticker that names the mounted scope it belongs to.
    ///
    /// The scope is what lets disposal retire it: a repeating timer registered from a hook body
    /// keeps ticking after nothing owns it, and the build tag cannot say whose it was because the
    /// build that registered it is still the current one.
    pub(crate) fn register_ticker_for(&mut self, scope: &ScopeIdentity, ticker: Box<dyn Ticker>) {
        let epoch = self.ticker_epoch;
        let owner = self.current_build_tag();
        self.tickers
            .push_scoped(epoch, owner, Some(scope.clone()), ticker);
    }

    /// Drops every ticker owned by `root` or a scope nested inside it, answering how many went.
    pub(crate) fn retire_tickers(&mut self, root: &ScopeIdentity) -> usize {
        self.tickers.retire_scope(root)
    }

    /// Whether a build window is currently open.
    ///
    /// Engine pairing logic only; embedders use [`Self::begin_build_window`] instead.
    pub(crate) fn build_window_open(&self) -> bool {
        self.build_depth > 0
    }

    /// The generation of the currently open build window, if any.
    ///
    /// Lets long-lived hook state re-register swept resources (e.g. keepalive
    /// tickers) under the new generation instead of running exactly once and
    /// going silent after a reload commit sweeps the old one.
    #[doc(hidden)]
    pub fn current_build_gen(&self) -> Option<u64> {
        self.build_tag
    }

    /// Opens a full-tree build window: registrations made inside it are generation-tagged.
    ///
    /// Embedder recipe for sweepable initial trees (mirroring `AppConfig::run`): open
    /// around the root factory, keep it open across the engine creation that reconciles
    /// the tree, then close with commit. The first reload's commit then sweeps the initial
    /// registrations instead of running beside their twins. Without this, initial
    /// registrations stay untracked (yesterday's behavior, unchanged) and only reload-time
    /// duplicates are swept.
    ///
    /// Windows nest — every nested part shares the outermost generation; only the
    /// outermost close sweeps.
    pub fn begin_build_window(&mut self) -> u64 {
        if self.build_depth == 0 {
            self.build_gen = self.build_gen.wrapping_add(1);
            self.build_tag = Some(self.build_gen);
        }
        self.build_depth += 1;
        self.build_gen
    }

    /// Closes the build window opened by [`Self::begin_build_window`].
    ///
    /// Inner closes only decrement the depth; `commit` is honored by the outermost close.
    /// An unmatched close (no open window) is ignored. See [`Self::begin_build_window`]
    /// for the embedder recipe.
    pub fn end_build_window(&mut self, commit: bool) {
        if self.build_depth == 0 {
            return;
        }
        self.build_depth -= 1;
        if self.build_depth > 0 {
            return;
        }
        let Some(gen) = self.build_tag.take() else {
            return;
        };
        // What this window re-registered, by instance: the only thing an older generation can be
        // superseded *by*. An older registration whose instance did not build here belongs to a tree
        // that is still standing — including the tree being adopted by a first mount, whose bodies
        // were built before the engine opened its own window. Dropping those (the old rule: commit
        // keeps this generation only) released the effect and the ticker of a component that had just
        // been mounted, which is why `use_effect` and `use_interval` censused zero.
        let keep_older = self.instances_adopted_by(gen);
        self.tickers.sweep_build(gen, commit, &keep_older);
        // Collect first: disposal mutates the maps being matched on.
        let drop_tagged = |tag: &BuildTag| match commit {
            true => tag.gen != gen && !keep_older.contains(tag.instance.as_str()),
            false => tag.gen == gen,
        };
        let stale_effects: Vec<SubscriberId> = self
            .effect_owners
            .iter()
            .filter(|(_, tag)| drop_tagged(tag))
            .map(|(id, _)| *id)
            .collect();
        for id in stale_effects {
            self.dispose_effect(id);
        }
        let stale_listeners: Vec<SubscriberId> = self
            .listener_owners
            .iter()
            .filter(|(_, tag)| drop_tagged(tag))
            .map(|(id, _)| *id)
            .collect();
        for id in stale_listeners {
            self.dispose_subscriber(id);
        }
        // Effects and listeners die with their generation because the next build re-registers its
        // own; a signal survives as long as the instance that filed it still holds hook state,
        // because the next build recalls it instead of allocating a new one.
        let stale_signals: Vec<SignalId> = self
            .signal_owners
            .iter()
            .filter(|(_, tag)| drop_tagged(tag) && !self.filed_by_live_instance(tag))
            .map(|(id, _)| *id)
            .collect();
        for id in stale_signals {
            self.release_signal(id);
        }
    }

    /// Closes a scheduler rebuild window, sweeping only rebuilt subtrees.
    ///
    /// Unlike [`Self::end_build_window`] (which drops every older-tagged registration),
    /// this drops older-tagged registrations whose instance was rebuilt in this window, plus
    /// older-tagged registrations from unstable scopes (anonymous identities can never be
    /// recalled, so their twins are always safe to drop). Live registrations from scopes
    /// that did not rebuild are untouched — that is what keeps reload-installed timers
    /// running across unrelated reactive rebuilds. Unstable hook state swept along the way
    /// is dropped too (unrecallable by construction); stable hook state is always kept.
    ///
    /// Like `end_build_window`, inner closes only decrement the depth; unmatched closes
    /// are ignored.
    ///
    /// Returns the hook cells it retired instead of dropping them: a cell owns an `Effect`, whose
    /// `Drop` disposes its subscriber through this runtime, and the caller holds the borrow this
    /// method was reached through. The caller drops the answer once it has released it — the same
    /// contract [`Self::clear_hook_state`] and [`Self::tear_down`] state, and the reason they answer
    /// with their values rather than returning `()`.
    pub(crate) fn close_rebuilt_window(
        &mut self,
        rebuilt: &FxHashSet<Box<str>>,
    ) -> Vec<Rc<dyn Any>> {
        if self.build_depth == 0 {
            return Vec::new();
        }
        self.build_depth -= 1;
        if self.build_depth > 0 {
            return Vec::new();
        }
        let Some(gen) = self.build_tag.take() else {
            return Vec::new();
        };
        // A registration dies here when a newer twin from a rebuilt scope supersedes it,
        // or when its unstable scope guarantees nothing can ever recall it.
        self.tickers.retain_owned(|owner| match owner {
            None => true,
            Some(tag) => {
                !(tag.gen != gen && (rebuilt.contains(tag.instance.as_str()) || !tag.stable))
            }
        });
        let mut dropped_unstable: FxHashSet<ScopeIdentity> = FxHashSet::default();
        let stale_effects: Vec<SubscriberId> = self
            .effect_owners
            .iter()
            .filter(|(_, tag)| {
                tag.gen != gen && (rebuilt.contains(tag.instance.as_str()) || !tag.stable)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in stale_effects {
            if let Some(tag) = self.effect_owners.get(&id) {
                if !tag.stable {
                    dropped_unstable.insert(tag.instance.clone());
                }
            }
            self.dispose_effect(id);
        }
        let stale_listeners: Vec<SubscriberId> = self
            .listener_owners
            .iter()
            .filter(|(_, tag)| {
                tag.gen != gen && (rebuilt.contains(tag.instance.as_str()) || !tag.stable)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in stale_listeners {
            if let Some(tag) = self.listener_owners.get(&id) {
                if !tag.stable {
                    dropped_unstable.insert(tag.instance.clone());
                }
            }
            self.dispose_subscriber(id);
        }
        // An unstable scope never recalls — nothing filed it, so nothing can hand it back — and its
        // twins are always garbage. A *stable* one that rebuilt recalled its state, and sweeping
        // that would hand a live component a stale id; hook state is what says so.
        let stale_signals: Vec<SignalId> = self
            .signal_owners
            .iter()
            .filter(|(_, tag)| {
                tag.gen != gen
                    && (rebuilt.contains(tag.instance.as_str()) || !tag.stable)
                    && (!tag.stable || !self.filed_by_live_instance(tag))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in stale_signals {
            self.release_signal(id);
        }
        // Collected rather than dropped here: a hook cell owns an `Effect`, whose `Drop` disposes
        // its subscriber through this same runtime, and this whole sweep runs under the caller's
        // `borrow_mut`. Dropping them in place panicked with `RefCell already borrowed` on the first
        // hot reload that swept a component's effects (`examples/draw`: the page's `Board`).
        let mut retired: Vec<Rc<dyn Any>> = Vec::new();
        for instance in dropped_unstable {
            if let Some(states) = self.hook_states.remove(&instance) {
                retired.extend(states.into_iter().flatten().map(|entry| entry.into_value()));
            }
            if let Some(slots) = self.keyed_hook_states.remove(&instance) {
                retired.extend(slots.into_values().map(|slot| slot.value));
            }
        }
        retired
    }

    /// The ownership tag for a registration made right now, if a reload build is running.
    ///
    /// Needs the ambient component scope: engine-level registrations (no scope) stay
    /// untracked even inside a build window, so the engine can never sweep its own.
    /// The build running now, if any — what `tag_effect` attaches a subscription to,
    /// and how a caller can tell whether anything will ever sweep it.
    pub(crate) fn current_build_tag(&self) -> Option<BuildTag> {
        let gen = self.build_tag?;
        let scope = crate::reactive::hooks::current_scope()?;
        Some(BuildTag {
            instance: scope.instance,
            gen,
            stable: scope.stable,
        })
    }

    /// Whether the instance that filed a signal still holds hook state.
    ///
    /// A signal cannot be re-registered by the build that follows it the way an effect can: a hook
    /// *recalls* it, so the slot has to stay live or the instance's next read panics on a stale id.
    /// Hook state and the signal table are therefore one owner, and a registration is garbage when
    /// its instance's hook state is gone — not when its generation is older. The cell hooks make
    /// this the only workable rule: `Animated`, a transition, a flip and a scroll each file a cell
    /// holding several signals, and only the cell is recallable, never the slots inside it.
    fn filed_by_live_instance(&self, tag: &BuildTag) -> bool {
        self.hook_states.contains_key(&tag.instance)
            || self.keyed_hook_states.contains_key(&tag.instance)
    }

    /// The instances whose older-generation registrations this window has to leave alone.
    ///
    /// A registration from an older generation survives a commit when its owner is still standing and
    /// did not build again here. That is the *adoption* case: a first mount takes a tree whose bodies
    /// were built before the engine opened its own build window, so their generation precedes the
    /// commit — and judging by generation alone released the effect and the ticker of a component the
    /// mount had just installed, which is why `use_effect` never subscribed and `use_interval` never
    /// ticked.
    ///
    /// The two other cases are settlement: the owner rebuilt here (its twin supersedes what it left),
    /// or the owner is gone (nothing can recall its registrations, so nothing will retire them later).
    fn instances_adopted_by(&self, gen: u64) -> FxHashSet<Box<str>> {
        let mut older: FxHashSet<Box<str>> = FxHashSet::default();
        let mut fresh: FxHashSet<Box<str>> = FxHashSet::default();
        let mut note = |tag: &BuildTag| {
            let instance: Box<str> = tag.instance.to_string().into();
            match tag.gen == gen {
                true => {
                    fresh.insert(instance);
                }
                false => {
                    older.insert(instance);
                }
            }
        };
        self.effect_owners.values().for_each(&mut note);
        self.listener_owners.values().for_each(&mut note);
        self.signal_owners.values().for_each(&mut note);
        self.tickers.owners().for_each(&mut note);
        older.retain(|instance| {
            let live = |id: &ScopeIdentity| id.as_str() == &**instance;
            !fresh.contains(instance)
                && (self.hook_states.keys().any(live) || self.keyed_hook_states.keys().any(live))
        });
        older
    }

    /// Tags an effect registration with the current reload build, if any.
    pub(crate) fn tag_effect(&mut self, id: SubscriberId) {
        if let Some(tag) = self.current_build_tag() {
            self.effect_owners.insert(id, tag);
        }
    }

    /// Retires every ticker from older mount epochs, then starts a new one.
    ///
    /// Called by full-tree replacement: the new tree re-registers its own
    /// clocks on its first frames under the fresh epoch.
    pub(crate) fn advance_ticker_epoch(&mut self) {
        self.ticker_epoch = self.ticker_epoch.wrapping_add(1);
        let epoch = self.ticker_epoch;
        self.tickers.retire_old(epoch);
    }

    /// Drops all per-component hook state (plain and call-site-keyed).
    ///
    /// Called by full-tree replacement alongside the ticker retire: hook
    /// state is keyed by component instance identity, so without this a
    /// revisited demo would recall stale signals and memoized clocks
    /// (whose tickers just died — a frozen animation). Clearing gives every
    /// visit a genuinely fresh mount.
    pub(crate) fn clear_hook_state(&mut self) -> Vec<Rc<dyn Any>> {
        let clocks: Vec<crate::dsl::presence::Departure> =
            self.component_departures.values().cloned().collect();
        self.component_departures.clear();
        for departure in clocks {
            self.release_clock(departure.progress, departure.done);
        }
        let mut removed: Vec<Rc<dyn Any>> = Vec::new();
        removed.extend(
            std::mem::take(&mut self.hook_states)
                .into_values()
                .flatten()
                .flatten()
                .map(|entry| entry.into_value()),
        );
        removed.extend(
            std::mem::take(&mut self.keyed_hook_states)
                .into_values()
                .flat_map(|slots| slots.into_values())
                .map(|slot| slot.value),
        );
        self.scope_nodes.clear();
        removed
    }

    /// Files (or refreshes) the departure a component declared this build.
    pub(crate) fn register_departure(
        &mut self,
        scope: ScopeIdentity,
        departure: crate::dsl::presence::Departure,
    ) {
        // A re-created instance releases the clock it replaced: the pair is detached, so nothing
        // else will. Same ids means the same instance rebuilding, which keeps its signals.
        let replaced = self.component_departures.get(&scope).cloned();
        if let Some(old) = replaced {
            if old.progress.id() != departure.progress.id() {
                self.release_clock(old.progress, old.done);
            }
        }
        self.component_departures.insert(scope, departure);
    }

    /// Frees a presence clock's two signal slots.
    ///
    /// Takes the pair rather than the record, because both presence hooks own one: an arrival is a
    /// departure without the flow half, and a second disposer for it would be the same three lines
    /// written twice.
    fn release_clock(
        &mut self,
        progress: crate::reactive::signal::Signal<f32>,
        done: crate::reactive::signal::Signal<bool>,
    ) {
        for id in [progress.id(), done.id()] {
            if self.is_live(id) {
                self.dispose_signal(id);
            }
        }
    }

    /// Files (or refreshes) the arrival a component declared this build.
    pub(crate) fn register_arrival(
        &mut self,
        scope: ScopeIdentity,
        arrival: crate::dsl::presence::Arrival,
    ) {
        // The same rule as a departure: a re-created instance releases the clock it replaced, since
        // the pair is detached and nothing else will.
        let replaced = self.component_arrivals.get(&scope).cloned();
        if let Some(old) = replaced {
            if old.progress.id() != arrival.progress.id() {
                self.release_clock(old.progress, old.done);
            }
        }
        self.component_arrivals.insert(scope, arrival);
    }

    /// The arrival a component declared, when a mount asks for one.
    pub(crate) fn component_arrival(
        &self,
        scope: &ScopeIdentity,
    ) -> Option<crate::dsl::presence::Arrival> {
        self.component_arrivals.get(scope).cloned()
    }

    /// Forgets a component's arrival and frees its clock, when the scope's last node goes.
    ///
    /// The mirror of [`Self::clear_departure`] and called from the same two places: a live component
    /// keeps painting from its arrival's `progress`, so the purge — not the mount that started the run
    /// — is the moment the signals stop being anyone's.
    pub(crate) fn clear_arrival(&mut self, scope: &ScopeIdentity) {
        if let Some(arrival) = self.component_arrivals.remove(scope) {
            self.release_clock(arrival.progress, arrival.done);
        }
    }

    /// The departure a component declared, when a removal asks for one.
    pub(crate) fn component_departure(
        &self,
        scope: &ScopeIdentity,
    ) -> Option<crate::dsl::presence::Departure> {
        self.component_departures.get(scope).cloned()
    }

    /// Forgets a component's departure once its node is gone.
    pub(crate) fn clear_departure(&mut self, scope: &ScopeIdentity) {
        if let Some(departure) = self.component_departures.remove(scope) {
            self.release_clock(departure.progress, departure.done);
        }
    }

    /// Counts one more retained node against `scope`.
    ///
    /// Paired with [`Self::release_scope`] through `ReconcileCtx`'s one owner-scope verb, which is
    /// the only writer of the node half, so the count cannot be edited from an element.
    pub(crate) fn retain_scope(&mut self, scope: &ScopeIdentity) {
        *self.scope_nodes.entry(scope.clone()).or_insert(0) += 1;
    }

    /// Counts one node leaving `scope`, answering whether it was the last.
    ///
    /// `true` is the signal to dispose: the scope owns no retained node any more, so nothing can
    /// recall its hook state and nothing should keep running its effects.
    pub(crate) fn release_scope(&mut self, scope: &ScopeIdentity) -> bool {
        let Some(count) = self.scope_nodes.get_mut(scope) else {
            return false;
        };
        *count = count.saturating_sub(1);
        if *count > 0 {
            return false;
        }
        self.scope_nodes.remove(scope);
        true
    }

    /// Opens a `layout::transaction` window: the moves it makes land together.
    pub(crate) fn open_landing_window(&mut self) {
        self.landing_depth += 1;
        // Armed on the way *in* as well as on the way out: a layout pass that somehow runs while the
        // window is open is inside the transaction, and a move seeded there must land too.
        self.landing_pending = true;
    }

    /// Closes one window, arming the next pass when the outermost one closes.
    ///
    /// Nesting is one window: an inner window closing while an outer is open must not re-enable
    /// gliding halfway through, which is what the depth counter is for.
    pub(crate) fn close_landing_window(&mut self) {
        self.landing_depth = self.landing_depth.saturating_sub(1);
        if self.landing_depth == 0 {
            self.landing_pending = true;
        }
    }

    /// Takes the pending window for the layout pass that is about to run.
    ///
    /// Consumed once: the frame after a transaction glides again. The frame is where this is read
    /// because it is the one place holding both the session and the tree the pass mutates.
    pub(crate) fn take_landing(&mut self) -> bool {
        std::mem::take(&mut self.landing_pending)
    }

    /// Whether a window is open right now. Tests only.
    #[cfg(test)]
    pub(crate) fn landing_window_open(&self) -> bool {
        self.landing_depth > 0
    }

    /// Files the rect an unmounting shared element leaves behind for its successor.
    pub(crate) fn record_layout_id(
        &mut self,
        id: impl Into<Box<str>>,
        rect: crate::foundation::ResolvedRect,
    ) {
        self.layout_ids.record(id, rect);
    }

    /// Spends the rect recorded for `id`, if a previous holder left one.
    pub(crate) fn take_layout_id(&mut self, id: &str) -> Option<crate::foundation::ResolvedRect> {
        self.layout_ids.take(id)
    }

    /// Takes everything a session owns out of the runtime, for a session that is ending.
    ///
    /// This is what breaks the graphs a per-unmount disposal cannot reach. A FLIP cell owns a
    /// post-layout callback, the callback owns the cell, and the cell owns an element handle that
    /// owns this runtime: a cycle, so dropping the last *outside* handle to the runtime does not run
    /// its destructor and nothing is reclaimed. Taking the registrations out first is what lets the
    /// chain unwind.
    ///
    /// Returns the values that own other things rather than dropping them: a dropped effect cell
    /// disposes through this same runtime, so its caller drops the answer after the borrow is
    /// released.
    pub(crate) fn tear_down(&mut self) -> Vec<Box<dyn Any>> {
        let mut bag: Vec<Box<dyn Any>> = Vec::new();
        for callback in self.take_post_layout() {
            bag.push(Box::new(callback));
        }
        for ticker in self.tickers.take_all() {
            bag.push(Box::new(ticker));
        }
        for states in std::mem::take(&mut self.hook_states).into_values() {
            for cell in states.into_iter().flatten() {
                bag.push(Box::new(cell));
            }
        }
        for slots in std::mem::take(&mut self.keyed_hook_states).into_values() {
            for slot in slots.into_values() {
                bag.push(Box::new(slot.value));
            }
        }
        let departures: Vec<crate::dsl::presence::Departure> =
            std::mem::take(&mut self.component_departures)
                .into_values()
                .collect();
        for departure in &departures {
            self.release_clock(departure.progress, departure.done);
        }
        let arrivals: Vec<crate::dsl::presence::Arrival> =
            std::mem::take(&mut self.component_arrivals)
                .into_values()
                .collect();
        for arrival in arrivals {
            self.release_clock(arrival.progress, arrival.done);
        }
        self.scope_nodes.clear();
        self.layout_ids = crate::dsl::layout_id::LayoutIdRegistry::new();
        self.task_slots.clear();
        bag
    }

    /// How many hook scopes still carry retained state.
    ///
    /// Diagnostics and tests only: the acceptance question "did unmounting release its resources"
    /// needs a number to look at, and this is the set every dropped component leaves behind. Counted
    /// across both tables and by scope, so a component that files one ordinal slot and one call-site
    /// slot is *one* instance, not two.
    pub fn hook_instance_count(&self) -> usize {
        let mut scopes: FxHashSet<&ScopeIdentity> = self.hook_states.keys().collect();
        scopes.extend(self.keyed_hook_states.keys());
        scopes.len()
    }

    /// Everything this runtime retains, counted by kind.
    ///
    /// The acceptance question "did unmounting release its resources" is not answerable one registry
    /// at a time: a component that allocates a cell, an effect, a ticker and a task can release three
    /// of the four and look fine from any single count. This is the whole set, so a probe compares one
    /// value against the value it took before the subtree mounted — see [`ResourceCensus`].
    #[must_use]
    pub fn census(&self) -> ResourceCensus {
        ResourceCensus {
            signals: self.values.iter().filter(|slot| slot.value.is_some()).count(),
            effects: self.effects.len(),
            listeners: self.listeners.len(),
            computed: self.computed_recompute.len(),
            observer_links: self
                .subscribers
                .values()
                .map(crate::reactive::subscriptions::SubscriberList::len)
                .sum(),
            computed_links: self.computed_sources.values().map(|sources| sources.len()).sum(),
            effect_links: self.effect_sources.values().map(|sources| sources.len()).sum(),
            hook_instances: self.hook_instance_count(),
            keyed_hook_slots: self.keyed_hook_states.values().map(FxHashMap::len).sum(),
            owned_scopes: self.scope_nodes.len(),
            tickers: self.tickers.len(),
            post_layout: self.post_layout.borrow().len(),
            tasks: self.task_slots.len(),
            departures: self.component_departures.len(),
        }
    }

    /// How many scopes are held by a retained node.
    ///
    /// Diagnostics and tests only, and the other half of the same question: an unmounted component
    /// must leave both this table and [`Self::hook_instance_count`] at their previous size.
    pub fn owned_scope_count(&self) -> usize {
        self.scope_nodes.len()
    }

    /// Whether any registered ticker still wants frames.
    pub fn has_active_tickers(&self) -> bool {
        self.tickers.has_active()
    }

    /// Number of registered tickers. Tests and diagnostics only.
    pub fn ticker_count(&self) -> usize {
        self.tickers.len()
    }

    /// Monotonic seconds advanced by the last `tick`, for components that need wall time.
    pub fn frame_seconds(&self) -> f32 {
        self.frame_seconds
    }

    /// Queues a payload for the clipboard, to be handed to the router at the top of the next frame.
    pub fn write_clipboard(&mut self, payload: crate::input::ClipboardPayload) {
        self.clipboard_out = Some(payload);
    }

    /// Takes the queued clipboard write, if a view left one.
    pub fn take_clipboard(&mut self) -> Option<crate::input::ClipboardPayload> {
        self.clipboard_out.take()
    }

    /// The signal `use_clipboard().read()` hands out, created on first use.
    pub fn clipboard_slot(&self) -> Option<crate::reactive::Signal<Option<crate::input::ClipboardPayload>>> {
        self.clipboard_signal
    }

    /// Installs the signal a view asked for, so the next clipboard change reaches it.
    pub fn set_clipboard_signal(
        &mut self,
        signal: crate::reactive::Signal<Option<crate::input::ClipboardPayload>>,
    ) {
        self.clipboard_signal = Some(signal);
    }

    /// Queues a payload to drag out of the window, for the host to start.
    pub fn write_drag_out(&mut self, payload: crate::input::DragPayload) {
        self.drag_out = Some(payload);
    }

    /// Takes the queued drag-out, if a view left one.
    pub fn take_drag_out(&mut self) -> Option<crate::input::DragPayload> {
        self.drag_out.take()
    }

    /// The signal `use_file_drop()` hands out, created on first use.
    pub fn file_drop_slot(&self) -> Option<crate::reactive::Signal<crate::input::FileDrop>> {
        self.file_drop_signal
    }

    /// Installs the signal a view asked for, so the next drag event reaches it.
    pub fn set_file_drop_signal(&mut self, signal: crate::reactive::Signal<crate::input::FileDrop>) {
        self.file_drop_signal = Some(signal);
    }

    /// The window this runtime lays out in.
    pub fn viewport(&self) -> crate::foundation::Viewport {
        self.viewport
    }

    /// Records a new window and returns the signal to write, if a view is already reading one.
    ///
    /// The caller writes the signal *after* this borrow is released: a `Signal::write` re-enters the
    /// runtime, so a value set inside this borrow would panic. Returning the handle is what keeps
    /// that ordering in one place instead of in every caller.
    pub fn note_viewport(
        &mut self,
        viewport: crate::foundation::Viewport,
    ) -> Option<crate::reactive::Signal<crate::foundation::Viewport>> {
        self.viewport = viewport;
        self.viewport_signal
    }

    /// The app's declared windows, or `None` in a runtime no app booted.
    pub fn windows(&self) -> Option<Rc<crate::app::window::Windows>> {
        self.windows.clone()
    }

    /// Installs the app's declarations, so a view can ask for another window.
    pub fn set_windows(&mut self, windows: Rc<crate::app::window::Windows>) {
        self.windows = Some(windows);
    }

    /// Which declared window this runtime lays out in, or `None` in a runtime no app booted.
    pub fn window_id(&self) -> Option<crate::app::window::WindowId> {
        self.window_id
    }

    /// Records the declaration this runtime belongs to.
    ///
    /// Written once, by the boot, and never again: a runtime is a window's, and a popup sharing one
    /// belongs to the same window its parent does.
    pub fn set_window_id(&mut self, id: crate::app::window::WindowId) {
        self.window_id = Some(id);
    }

    /// The signal `use_window().is_open()` reads, created on first use.
    pub fn windows_slot(
        &self,
    ) -> Option<crate::reactive::Signal<crate::app::window::OpenWindows>> {
        self.windows_signal
    }

    /// Installs the signal a view asked for, so the runner's next window change reaches it.
    pub fn set_windows_signal(
        &mut self,
        signal: crate::reactive::Signal<crate::app::window::OpenWindows>,
    ) {
        self.windows_signal = Some(signal);
    }

    /// The signal `use_window_size()` reads, created on first use.
    pub fn viewport_slot(
        &self,
    ) -> Option<crate::reactive::Signal<crate::foundation::Viewport>> {
        self.viewport_signal
    }

    /// Installs the signal a view asked for, so the engine's next window change reaches it.
    pub fn set_viewport_signal(
        &mut self,
        signal: crate::reactive::Signal<crate::foundation::Viewport>,
    ) {
        self.viewport_signal = Some(signal);
    }

    /// Whether the window is focused.
    ///
    /// Starts `true`: an app that never receives a focus event — a headless test, a compositor that
    /// does not report activation — is focused as far as its own policies are concerned.
    pub fn window_focused(&self) -> bool {
        self.window_focused
    }

    /// Records a focus change and returns the signal to write, if a view is already reading one.
    ///
    /// Returns the handle for the same reason [`Self::note_viewport`] does: a `Signal::set` re-enters
    /// the runtime, so the caller writes after this borrow is released.
    pub fn note_window_focus(&mut self, focused: bool) -> Option<crate::reactive::Signal<bool>> {
        self.window_focused = focused;
        self.focus_signal
    }

    /// The signal `use_window_focused()` reads, created on first use.
    pub fn focus_slot(&self) -> Option<crate::reactive::Signal<bool>> {
        self.focus_signal
    }

    /// Installs the signal a view asked for, so the runner's next focus event reaches it.
    pub fn set_focus_signal(&mut self, signal: crate::reactive::Signal<bool>) {
        self.focus_signal = Some(signal);
    }

    /// Requests a frame without changing any state.
    ///
    /// Lets an owner that mutates private state (a playback control, for instance) still
    /// wake a sleeping event loop.
    pub fn wake(&mut self) {
        if let Some(hook) = &self.on_dirty {
            let cb = Rc::clone(hook);
            cb();
        }
    }

    /// Moves the ticker registry out so it can be advanced without holding this borrow.
    ///
    /// Tickers write signals, so advancing them under a live `borrow_mut` would re-enter
    /// the same `RefCell`. Callers must pair this with [`Self::restore_tickers`].
    pub(crate) fn take_tickers(&mut self) -> TickerRegistry {
        std::mem::take(&mut self.tickers)
    }

    /// Returns a registry after ticking, keeping tickers registered during the tick.
    pub(crate) fn restore_tickers(&mut self, ticked: TickerRegistry) {
        let registered = std::mem::take(&mut self.tickers);
        self.tickers = ticked;
        self.tickers.prepend(registered);
    }

    /// Allocates a signal no build window owns; the caller disposes it.
    pub(crate) fn create_detached_signal(&mut self, initial: Box<dyn Any>) -> SignalId {
        self.allocate_signal(initial)
    }

    /// Whether a handle still names a live slot.
    pub fn is_live(&self, id: SignalId) -> bool {
        self.values
            .get(id.index)
            .is_some_and(|slot| slot.generation == id.generation && slot.value.is_some())
    }

    pub fn create_signal(&mut self, initial: Box<dyn Any>) -> SignalId {
        let owner = self.current_build_tag();
        // LIFO reuse keeps hot slots in cache; the generation bump is what keeps
        // a handle from before the free standing in for the new occupant.
        let id = self.allocate_signal(initial);
        if let Some(tag) = owner {
            self.signal_owners.insert(id, tag);
        }
        id
    }

    fn allocate_signal(&mut self, initial: Box<dyn Any>) -> SignalId {
        if let Some(index) = self.free_slots.pop() {
            let slot = &mut self.values[index];
            debug_assert!(slot.value.is_none(), "free slot holding a value");
            slot.generation = slot.generation.wrapping_add(1);
            slot.value = Some(initial);
            SignalId::new(index, slot.generation)
        } else {
            let index = self.values.len();
            self.values.push(SignalSlot {
                value: Some(initial),
                generation: 0,
            });
            SignalId::new(index, 0)
        }
    }

    /// Returns the live value for an id, panicking on stale or disposed handles.
    ///
    /// Always on, not `debug_assert`: this check *is* the safety case for handles
    /// that outlive their runtime or their slot era. One predictable branch on a
    /// path already dominated by hashing (`track_read`) and downcasting.
    pub(crate) fn slot(&self, id: SignalId) -> &Box<dyn Any> {
        match self.values.get(id.index) {
            Some(slot) if slot.generation == id.generation => slot
                .value
                .as_ref()
                .expect("SignalId names a live slot holding no value"),
            _ => panic!(
                "stale SignalId: slot {} is at generation {}, handle names {}",
                id.index,
                self.values
                    .get(id.index)
                    .map(|s| s.generation)
                    .unwrap_or(u32::MAX),
                id.generation,
            ),
        }
    }

    /// Mutable twin of [`Self::slot`], same always-on validation.
    pub(crate) fn slot_mut(&mut self, id: SignalId) -> &mut Box<dyn Any> {
        match self.values.get_mut(id.index) {
            Some(slot) if slot.generation == id.generation => slot
                .value
                .as_mut()
                .expect("SignalId names a live slot holding no value"),
            _ => panic!(
                "stale SignalId: slot {} is at generation {}, handle names {}",
                id.index,
                self.values
                    .get(id.index)
                    .map(|s| s.generation)
                    .unwrap_or(u32::MAX),
                id.generation,
            ),
        }
    }

    /// Disposes a plain signal slot, returning it to the free list.
    ///
    /// Mirrors [`Self::dispose_computed`] minus the derivation registries. Plain
    /// signals have no `Drop` (handles are `Copy`), so who disposes them is a rule,
    /// and the rule is ownership:
    ///
    /// - A slot allocated while a build window is open is tagged with that build
    ///   ([`Self::current_build_tag`]) and swept with the effects and listeners
    ///   when the window closes for a rebuilt or unstable scope. A hook's signal
    ///   therefore dies with the hook state that named it.
    /// - A slot allocated outside a window — `Signal::new`, engine-level state —
    ///   has no tag and belongs to whoever holds the runtime. Nothing sweeps it,
    ///   which is correct: there is no smaller owner to sweep with.
    ///
    /// Un-disposed slots are not a leak in the sense of unreachable memory — the
    /// value is reachable through the runtime's own table — but they are never
    /// reused, so a path that forgets shows up as a table that grows per rebuild.
    /// `a_swept_build_takes_its_signal_slots_with_it` pins the swept case.
    pub fn dispose_signal(&mut self, id: SignalId) {
        // Validate liveness first: double-dispose must fail here, not alias later.
        self.slot(id);
        self.signal_owners.remove(&id);
        self.subscribers.remove(&id);
        self.computed_dirty.remove(&id);
        self.motion_handoff.remove(&id);
        self.pending_roots.remove(&id);
        self.effect_sources.retain(|_, sources| {
            sources.retain(|source| *source != id);
            !sources.is_empty()
        });
        self.computed_sources.retain(|_, sources| {
            sources.remove(&id);
            !sources.is_empty()
        });
        if let Some(slot) = self.values.get_mut(id.index) {
            slot.value = None;
            slot.generation = slot.generation.wrapping_add(1);
            self.free_slots.push(id.index);
        }
    }

    /// Sweeps one registration collected from `signal_owners`, tolerating a slot that has moved on.
    ///
    /// The strict [`Self::dispose_signal`] validates the generation first, and that is right for a
    /// caller holding a handle. A sweep holds *map keys* instead: an owner entry can name a slot the
    /// rebuild has already recycled — a fresh allocation takes a free index and bumps its generation,
    /// while the old entry, whose owner was replaced rather than disposed, is still in the map. That
    /// entry is dead print, not a live handle, so the sweep drops its bookkeeping and leaves the slot
    /// to the owner that has it now. Panicking here took a whole hot reload down with it
    /// (`stale SignalId: slot 9 is at generation 1, handle names 0`, from `end_build_window`).
    fn release_signal(&mut self, id: SignalId) {
        if self.is_live(id) {
            self.dispose_signal(id);
        } else {
            self.signal_owners.remove(&id);
        }
    }

    /// How many signal slots currently hold a value.
    ///
    /// Test-facing: the count is what makes "a swept owner takes its slots with
    /// it" assertable, rather than inferable from timing and reuse.
    #[cfg(test)]
    pub(crate) fn live_signals(&self) -> usize {
        self.values
            .iter()
            .filter(|slot| slot.value.is_some())
            .count()
    }

    pub fn alloc_subscriber(&mut self) -> SubscriberId {
        let id = SubscriberId(self.next_subscriber_id);
        self.next_subscriber_id += 1;
        id
    }

    pub fn register_listener<F: Fn() + 'static>(&mut self, id: SubscriberId, action: F) {
        if let Some(tag) = self.current_build_tag() {
            self.listener_owners.insert(id, tag);
        }
        self.listeners.insert(id, Rc::new(action));
    }

    /// Settles that hit the dispatch budget — cycles that were damped rather than recursed.
    #[must_use]
    pub fn stalled_settles(&self) -> u64 {
        self.dispatcher.stalled
    }

    /// Open batch scopes. A depth stuck above zero swallows every later write's flush.
    ///
    /// Test-only: the depth is internal bookkeeping, and the only thing a caller outside a probe
    /// could do with it is compensate for a bug.
    #[cfg(test)]
    pub(crate) fn open_batch_scopes(&self) -> usize {
        self.batch_depth
    }

    /// Opens a batch scope. `reactive::batch` is the crate's only caller: it owns the guard that
    /// closes the scope, and a depth opened without it swallows every later write's flush.
    pub(crate) fn begin_batch(&mut self) {
        self.batch_depth += 1;
    }

    /// Closes a batch scope, answering the effects the outermost one released.
    ///
    /// The effects are [`Queued`] — engine plumbing, not a public handle — which is why this is
    /// crate-visible rather than `pub`: `reactive::batch` drains them via `settle`.
    pub(crate) fn end_batch(&mut self) -> Vec<Queued> {
        let mut effects = Vec::new();
        if self.batch_depth == 1 && !self.pending_roots.is_empty() {
            // Outermost scope exiting: coalesce writes into one invalidation.
            let roots: Vec<SignalId> = self.pending_roots.drain().collect();
            effects = self.invalidate_roots(&roots);
        }
        self.batch_depth = self.batch_depth.saturating_sub(1);
        if self.batch_depth == 0 && !self.pending_subscribers.is_empty() {
            self.dirty_subscribers
                .extend(self.pending_subscribers.drain());
            if let Some(hook) = &self.on_dirty {
                let cb = Rc::clone(hook);
                cb();
            }
        }
        effects
    }

    pub fn dispose_effect(&mut self, id: SubscriberId) {
        self.effects.remove(&id);
        self.effect_owners.remove(&id);
        if let Some(sources) = self.effect_sources.remove(&id) {
            for src in sources {
                if let Some(subs) = self.subscribers.get_mut(&src) {
                    subs.retain(|o| *o != Observer::Effect(id));
                    if subs.is_empty() {
                        self.subscribers.remove(&src);
                    }
                }
            }
        } else {
            self.subscribers.retain(|_, subs| {
                subs.retain(|o| *o != Observer::Effect(id));
                !subs.is_empty()
            });
        }
    }

    pub fn dispose_subscriber(&mut self, id: SubscriberId) {
        self.listeners.remove(&id);
        self.listener_owners.remove(&id);
        self.dirty_subscribers.remove(&id);
        self.pending_subscribers.remove(&id);
        if let Some(sources) = self.effect_sources.remove(&id) {
            for src in sources {
                if let Some(subs) = self.subscribers.get_mut(&src) {
                    subs.retain(|o| *o != Observer::Subscriber(id));
                    if subs.is_empty() {
                        self.subscribers.remove(&src);
                    }
                }
            }
        } else {
            self.subscribers.retain(|_, subs| {
                subs.retain(|o| *o != Observer::Subscriber(id));
                !subs.is_empty()
            });
        }
    }

    /// Unsubscribes a derivation from everything it read, keeping the derivation itself.
    ///
    /// The half of `dispose_computed` that a re-armed hook needs: the closure is replaced, so
    /// its dependencies are unknown again, but the slot, its identity and every observer
    /// pointed at it stay exactly as they were.
    pub(crate) fn forget_computed_sources(&mut self, id: SignalId) {
        let Some(sources) = self.computed_sources.remove(&id) else {
            return;
        };
        for source in sources {
            if let Some(subs) = self.subscribers.get_mut(&source) {
                subs.retain(|held| *held != Observer::Computed(id));
                if subs.is_empty() {
                    self.subscribers.remove(&source);
                }
            }
        }
    }

    pub fn dispose_computed(&mut self, id: SignalId) {
        self.subscribers.remove(&id);
        self.computed_dirty.remove(&id);
        self.computed_recompute.remove(&id);
        self.motion_handoff.remove(&id);
        self.pending_roots.remove(&id);
        if let Some(sources) = self.computed_sources.remove(&id) {
            for src in sources {
                if let Some(set) = self.subscribers.get_mut(&src) {
                    set.retain(|o| *o != Observer::Computed(id));
                    if set.is_empty() {
                        self.subscribers.remove(&src);
                    }
                }
            }
        }
        // Return the slot: derivation churn (long chains rebuilt per frame) is
        // exactly the workload a free list serves. Generation-guarded: a stale
        // id must never free its successor's slot.
        if let Some(slot) = self.values.get_mut(id.index) {
            if slot.generation == id.generation && slot.value.is_some() {
                slot.value = None;
                slot.generation = slot.generation.wrapping_add(1);
                self.free_slots.push(id.index);
            }
        }
    }

    pub fn push_observer(&self, observer: Observer) -> usize {
        self.observer_stack.push(observer)
    }

    pub fn pop_observer(&self) -> Option<Observer> {
        self.observer_stack.0.borrow_mut().pop()
    }

    /// Depth of the observer stack, for panic recovery.
    ///
    /// Observer push/pop pairs are manual, so a panic between them (e.g. a
    /// missing-provider read during evaluation) leaves a stale entry that
    /// would misattribute every later read. Catch sites record the depth
    /// before risky evaluation and truncate back on unwind.
    pub fn observer_depth(&self) -> usize {
        self.observer_stack.depth()
    }

    /// Drops observer entries pushed after `depth`. See [`Self::observer_depth`].
    pub fn truncate_observer_stack(&self, depth: usize) {
        self.observer_stack.truncate(depth);
    }

    /// Pushes an observer that keeps what it already listens to.
    ///
    /// The accumulating twin of [`ObserverGuard::push`], which forgets first. A resource's later
    /// polls re-read only part of what its first poll read, and a dependency read before an await
    /// must still restart the work — so those polls archive into the edge rather than replacing it.
    /// Returns the depth the caller restores with [`Self::truncate_observer_stack`].
    pub(crate) fn push_observer_accumulating(&self, observer: Observer) -> usize {
        self.observer_stack.push(observer)
    }

    /// Drops every subscription an effect's previous run recorded, so this run's reads alone define
    /// what it listens to.
    ///
    /// The index is `effect_sources` in reverse: it exists so a dispose can unlink an observer without
    /// scanning every signal, and it is exactly the list to walk when the observer is about to read a
    /// different set.
    fn forget_exhausted_effect(&mut self, observer: Observer) {
        let Observer::Effect(id) = observer else {
            return;
        };
        let Some(previous) = self.effect_sources.remove(&id) else {
            return;
        };
        for source in previous {
            if let Some(subs) = self.subscribers.get_mut(&source) {
                subs.retain(|held| *held != observer);
                if subs.is_empty() {
                    self.subscribers.remove(&source);
                }
            }
        }
    }

    pub fn track_read(&mut self, id: SignalId) {
        if untracked_active() {
            return;
        }
        if let Some(current) = self.observer_stack.last() {
            // The list refuses its own repeats, and it is written unconditionally below rather than
            // only on the fresh answer: the reverse index is what disposal walks, and healing a
            // missing entry there costs one lookup, where skipping the heal would leave an observer
            // the list notifies and the index cannot unlink.
            self.subscribers.entry(id).or_default().insert(current);
            match current {
                Observer::Computed(d) => {
                    self.computed_sources.entry(d).or_default().insert(id);
                }
                Observer::Effect(e) | Observer::Subscriber(e) => {
                    let srcs = self.effect_sources.entry(e).or_default();
                    if !srcs.contains(&id) {
                        srcs.push(id);
                    }
                }
            }
        }
    }

    pub fn read_signal<T: 'static>(&self, id: SignalId) -> &T {
        self.slot(id)
            .downcast_ref::<T>()
            .expect("Signal type mismatch")
    }

    /// Records a write for invalidation: immediately outside a batch,
    /// coalesced into `pending_roots` inside one.
    ///
    /// Returns effect bodies the caller must run after releasing the
    /// runtime borrow. Inside a batch the vector is empty — bodies run
    /// once, when the outermost scope exits.
    pub(crate) fn note_write(&mut self, id: SignalId) -> Vec<Queued> {
        if self.batch_depth > 0 {
            self.pending_roots.insert(id);
            return Vec::new();
        }
        self.invalidate_roots(std::slice::from_ref(&id))
    }

    /// Marks every transitive derivation of `roots` dirty and notifies
    /// their subscribers, over one explicit work stack.
    ///
    /// Walk, flagging, and the observer snapshot fuse into a single pass
    /// with no per-node clones (`Observer` is `Copy`); notification and
    /// action gathering follow under one exclusive borrow. Returned bodies
    /// run after the caller's borrow is released.
    pub(crate) fn invalidate_roots(&mut self, roots: &[SignalId]) -> Vec<Queued> {
        self.invalidate_visited.clear();
        self.invalidate_stack.clear();
        let mut visited = std::mem::take(&mut self.invalidate_visited);
        let mut stack = std::mem::take(&mut self.invalidate_stack);
        let mut queued = std::mem::take(&mut self.invalidate_pending);
        let mut pending: smallvec::SmallVec<[Observer; 8]> = smallvec::SmallVec::new();
        for &root in roots {
            if visited.insert(root) {
                stack.push(root);
            }
        }
        while let Some(id) = stack.pop() {
            if let Some(subs) = self.subscribers.get(&id) {
                for ob in subs.iter() {
                    match ob {
                        Observer::Computed(dep) => {
                            if visited.insert(dep) {
                                stack.push(dep);
                            }
                        }
                        _ if queued.insert(ob) => pending.push(ob),
                        _ => {}
                    }
                }
            }
            if self.computed_recompute.contains_key(&id) {
                self.computed_dirty.insert(id);
            }
        }

        let mut effects_to_run = Vec::new();
        for obs in pending {
            match obs {
                Observer::Subscriber(sub_id) => {
                    self.notify_subscriber(sub_id);
                    if let Some(action) = self.listeners.get(&sub_id) {
                        effects_to_run.push(Queued::owned(sub_id, Rc::clone(action)));
                    }
                }
                Observer::Effect(eff_id) => {
                    if let Some(action) = self.effects.get(&eff_id) {
                        effects_to_run.push(Queued::owned(eff_id, Rc::clone(action)));
                    }
                }
                Observer::Computed(_) => {}
            }
        }
        visited.clear();
        stack.clear();
        queued.clear();
        self.invalidate_visited = visited;
        self.invalidate_stack = stack;
        self.invalidate_pending = queued;
        effects_to_run
    }

    pub fn notify_subscriber(&mut self, id: SubscriberId) {
        if self.batch_depth > 0 {
            self.pending_subscribers.insert(id);
        } else {
            // The wake is a fact about the *set*, not about the member: `on_dirty` reaches the host,
            // where it queues an event for the loop. Firing it per subscriber meant a frame that
            // dirtied 4 000 rows enqueued 4 000 wakes before drawing anything — measured at ~4 µs
            // each, which is most of the 16.7 ms the tick advance cost at that size. One wake per
            // idle→dirty transition asks for exactly the same frame.
            let idle = self.dirty_subscribers.is_empty();
            self.dirty_subscribers.insert(id);
            if idle {
                if let Some(hook) = &self.on_dirty {
                    let cb = Rc::clone(hook);
                    cb();
                }
            }
        }
    }

    pub fn drain_dirty_subscribers(&mut self) -> FxHashSet<SubscriberId> {
        std::mem::take(&mut self.dirty_subscribers)
    }

    /// Returns skipped subscribers to the dirty set so the next drain pass retries them.
    pub fn requeue_dirty_subscribers(&mut self, subs: FxHashSet<SubscriberId>) {
        if subs.is_empty() {
            return;
        }
        // The set was non-empty (or is becoming so) in a way the wake cannot see: `notify_subscriber`
        // wakes on the idle→dirty transition, and a requeue fills a set that already held work. This
        // is a drain giving up on a batch it could not settle, so the frame owes the work another
        // pass — asking for it here is what keeps a requeued subscriber from sitting in a set nobody
        // was woken for.
        self.dirty_subscribers.extend(subs);
        if let Some(hook) = &self.on_dirty {
            let cb = Rc::clone(hook);
            cb();
        }
    }
}

/// Runs the work registered for after layout, with the runtime's borrow released.
///
/// `dt` is the frame's own scaled delta — not the quantized ticker total — so work that lives
/// here advances on every present, including frames too short to spend a whole quantum.
pub fn run_post_layout(runtime: &Rc<RefCell<ReactiveRuntime>>, dt: f32) {
    // Copied out before anything runs: a callback that touches a signal would otherwise re-enter
    // a `RefCell` the caller is still holding.
    let work = runtime.borrow().post_layout_snapshot();
    for entry in work {
        crate::runtime::callback_budget::measure("post_layout", || entry(dt));
    }
}

/// Advances every frame-driven ticker by `dt` seconds.
///
/// This is the single seam between the frame loop and time-based work. Tickers own
/// signals and write them here, so animation, clocks, and timers need no knowledge of
/// the frame loop, and the frame loop needs no knowledge of them.
pub fn tick(runtime: &Rc<RefCell<ReactiveRuntime>>, dt: f32) {
    let tickers = runtime.borrow_mut().take_tickers();
    if !tickers.is_empty() {
        // The registry is out of the runtime while it ticks, so putting it back is a guard, not a
        // statement after the call: a panicking ticker used to unwind through the restore and take
        // every *other* registration with it, and the next frame cannot repaint a ticker it no
        // longer has. The guard restores first and lets the panic continue afterwards.
        let mut ticking = Ticking { runtime, tickers };
        crate::runtime::callback_budget::measure("ticker", || ticking.tick(dt));
    }
    runtime.borrow_mut().frame_seconds += dt.max(0.0);
}

/// The ticker registry, held outside the runtime for the length of one tick.
struct Ticking<'a> {
    runtime: &'a Rc<RefCell<ReactiveRuntime>>,
    tickers: TickerRegistry,
}

impl Ticking<'_> {
    fn tick(&mut self, dt: f32) {
        self.tickers.tick(dt);
    }
}

impl Drop for Ticking<'_> {
    /// Restores the registry, whatever happened inside the tick.
    ///
    /// `try_borrow_mut` rather than `borrow_mut`: this runs during an unwind, and a panic here would
    /// abort the process instead of letting the original panic through.
    fn drop(&mut self) {
        let tickers = std::mem::take(&mut self.tickers);
        if let Ok(mut runtime) = self.runtime.try_borrow_mut() {
            runtime.restore_tickers(tickers);
        }
    }
}

impl ReactiveRuntime {
    /// Notifies every global input observer matching `kinds` — the engine's
    /// input pump calls this after per-node routing.
    pub fn observer_actions(
        &self,
        event: &crate::input::event::ObsEvent,
    ) -> ObserverHandlers {
        let kinds = match event {
            crate::input::event::ObsEvent::Pointer(_) => crate::input::event::POINTER_KIND,
            crate::input::event::ObsEvent::Wheel(_) => crate::input::event::WHEEL_KIND,
        };
        self.global_observers
            .iter()
            .filter(|observer| observer.kinds & kinds != 0)
            .map(|observer| Rc::clone(&observer.action))
            .collect()
    }
}

impl Default for ReactiveRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ReactiveRuntime {
    fn drop(&mut self) {
        // The recompute registry owns closures that own further handles;
        // dropping them here would nest handle drops that re-enter this
        // half-dropped struct. In normal operation the registry is already
        // empty (every handle disposes on drop), so forgetting a leftover
        // only abandons teardown-time state the process is exiting anyway.
        let abandoned = self.abandon_leftovers();
        if abandoned > 0 {
            // Not silent any more. The ordinary path is zero; a number here
            // means a handle outlived the runtime that owns it, and the count is
            // the size of what teardown could not reclaim. What those closures
            // hold is a computed's recompute body — a signal graph's own nodes,
            // never a file, a socket or a lock — which is why abandoning them is
            // safe at exit and why it is worth knowing rather than assuming.
            tracing::warn!(
                target: "riode::reactive",
                abandoned,
                "runtime teardown abandoned recompute closures: handles outlived their runtime"
            );
        }
    }
}

impl ReactiveRuntime {
    /// Takes the leftover recompute closures and answers how many there were.
    ///
    /// Split out of `Drop` so the ordinary case is assertable: a test can ask a
    /// live runtime how many it would abandon, which is a fact about the graph,
    /// instead of an untestable silence in a destructor.
    pub(crate) fn abandon_leftovers(&mut self) -> usize {
        let leftover = std::mem::take(&mut self.computed_recompute);
        let count = leftover.len();
        std::mem::forget(leftover);
        count
    }
}

#[cfg(test)]
mod teardown_tests {
    use super::*;

    /// The ordinary case: every handle disposed, so teardown reclaims everything
    /// and has nothing to abandon. This is the claim the `Drop` comment made and
    /// nobody could check.
    #[test]
    fn a_runtime_whose_handles_disposed_abandons_nothing() {
        let mut runtime = ReactiveRuntime::new();
        assert_eq!(runtime.abandon_leftovers(), 0);
        assert_eq!(
            runtime.abandon_leftovers(),
            0,
            "taking nothing twice is still nothing"
        );
    }

    /// And the exceptional one is counted rather than silent, so a log line says
    /// how much teardown could not reclaim.
    #[test]
    fn a_handle_that_outlived_the_runtime_is_counted() {
        let mut runtime = ReactiveRuntime::new();
        let body: Rc<dyn Fn() -> Box<dyn std::any::Any>> = Rc::new(|| Box::new(()) as Box<_>);
        runtime
            .computed_recompute
            .insert(SignalId::new(0, 0), body);
        assert_eq!(runtime.abandon_leftovers(), 1);
        assert!(
            runtime.computed_recompute.is_empty(),
            "the registry is empty afterwards: a second drop abandons nothing"
        );
    }
}

thread_local! {
    /// Non-zero while an untracked read is in progress (see [`untracked`]).
    static UNTRACKED_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn untracked_active() -> bool {
    UNTRACKED_DEPTH.with(|depth| depth.get() > 0)
}

/// Runs `read` without registering a dependency on anything it touches.
///
/// Replaces the observer stack with "nothing is watching" for the duration, so a `get` inside `read`
/// reads the value and subscribes to nothing. This is the read a *question* uses — a devtools panel
/// asking a signal its value, a `Prop::peek`, an `Axis::peek` — and it is the only way to ask without
/// making the asker a dependent of the answer.
///
/// Re-entrant, so a peek inside a peek restores depth correctly.
pub fn untracked<T>(read: impl FnOnce() -> T) -> T {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            UNTRACKED_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
        }
    }
    UNTRACKED_DEPTH.with(|depth| depth.set(depth.get() + 1));
    let _restore = Restore;
    read()
}
