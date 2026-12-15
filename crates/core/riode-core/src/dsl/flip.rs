// Single responsibility: FLIP as a client-side hook — measure the move, spring back from it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::anim::spring::Spring;
use crate::anim::track::ScalarTrack;
use crate::dsl::element_ref::ElementRef;
use crate::foundation::{ResolvedRect, Transform};
use crate::reactive::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use crate::reactive::scope_identity::ScopeIdentity;
use crate::reactive::ticker::Ticker;
use crate::reactive::ReactiveRuntime;
use crate::reactive::{Effect, Readable, Signal};

/// Animates an element between the positions layout gives it, in two dimensions.
///
/// Binds a geometry handle to the element, watches a trigger for "the arrangement changed", and
/// returns the transform that carries it. Two lines at the call site, and — the part that is
/// usually wrong — it keeps working when the window changes shape.
///
/// # Why this is on the client
///
/// The FLIP technique is four steps: **F**irst position (where it was), **L**ast position (where
/// layout just put it), **I**nvert (jump the element back to First without animating), **P**lay
/// (animate that offset to zero). All four happen here. The engine lays out, publishes where
/// things went, and paints whatever transform it is handed; it has no notion of a move.
///
/// # Why the trigger exists
///
/// Position also changes when nothing was reordered. Squashing the window moves every row in the
/// list, and animating that would make a resize look like a shuffle. So the position alone is not
/// a reason to animate: the arrangement has to have changed too, and comparing the two is what
/// separates "this row swapped places" from "the whole list got shorter".
///
/// # The honest constraint
///
/// Reading geometry is a pull, not a notification, so this samples once per frame rather than
/// reacting to a measurement. It is therefore one frame behind the layout that moved the element.
/// In exchange, sampling cannot dirty a node, cannot schedule the frame that would invalidate the
/// sample, and cannot feed back into layout — a measurement that triggered layout would oscillate.
/// That trade is what makes animating a reorder safe at all.
///
/// # Lifetime
///
/// State lives in hook memory, so a rebuilt component finds its own. This is the reason it is a
/// hook and not a free function: a reactive list re-runs its builder on every reorder, and a fresh
/// spring per rebuild would sit on the new position and animate nothing.
pub(crate) fn flip_hook(
    target: ElementRef,
    trigger: impl Readable<Trigger> + 'static,
    spring: Spring,
) -> (Signal<Transform>, FlipHandle) {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);

    let cell = match scope
        .is_stable()
        .then(|| recall_value::<Rc<FlipCell>>(&scope, slot))
        .flatten()
    {
        Some(existing) => existing,
        None => {
            let fresh = Rc::new(FlipCell::new(target, spring, scope.instance.clone()));
            if scope.is_stable() {
                remember_value(&scope, slot, &fresh);
            }
            fresh
        }
    };

    // Two phases, deliberately.
    //
    // The trigger is noticed by an *effect*, which runs in the reactive drain before layout.
    // The sample and the integration happen in the *post-layout* phase, because both need the
    // boxes layout has just produced. Splitting them this way is what makes the phases line up:
    // the arrangement has changed by the time layout runs, and layout's answer is available by
    // the time the sample asks for it.
    // Stored in the cell rather than dropped here. `Effect` disposes itself on drop, so a
    // temporary would unsubscribe before the trigger ever moved and the FLIP would never fire —
    // which looks exactly like a hook that does nothing, with nothing to point at.
    //
    // Armed only on a genuine trigger change. `Effect::new` runs its action once at creation,
    // and this hook re-creates its effect on every rebuild — so an unconditional arm here
    // would go off on any rebuild that also moved boxes, animating a resize as if it were a
    // reorder and parking rows outside the window.
    cell.set_effect(Effect::new(cell.runtime(), {
        let cell = Rc::clone(&cell);
        move || {
            // Read so the effect subscribes to the trigger. The value itself is what matters:
            // only a *different* arrangement arms the next sample.
            let current = trigger.read();
            let previous = cell.last_trigger.replace(Some(current));
            if previous.is_some_and(|seen| seen != current) {
                cell.mark_moved();
            }
        }
    }));

    // Sampling and integrating, once per frame, against final geometry. The post-layout
    // callback registers only on the build that created the cell: a hook body runs
    // again on every rebuild, and a callback registered per rebuild would accumulate —
    // 24 drags in `reorder_resize_stress` grew this from 10 entries to 50.
    //
    // The keepalive ticker is the opposite case: build closes sweep superseded twins
    // (see `refresh_ticker`), so it re-registers under every new build generation.
    // Without that, a reload commit would sweep it while recalling this same cell,
    // and the offset would freeze mid-flight the moment nothing else drove frames.
    if cell.register_post_layout_once() {
        let owner = cell.owner.clone();
        cell.runtime()
            .borrow_mut()
            .register_post_layout_for(&owner, {
                let cell = Rc::clone(&cell);
                move |dt| {
                    if let Some(delta) = cell.sample() {
                        cell.invert(delta);
                    }
                    cell.advance(dt);
                }
            });
        FlipCell::refresh_ticker(&cell, true);
    } else {
        FlipCell::refresh_ticker(&cell, false);
    }

    (cell.out, FlipHandle(Rc::clone(&cell)))
}

/// `use_layout` — the `<g layout>` hook: any relayout of this box animates.
///
/// [`flip_hook`] needs a trigger because "position changed" is not always an
/// arrangement change; `layout` IS that sentence — the box's move is its own
/// trigger, every post-layout sample that reports a delta plays a spring back
/// to rest. Recalls the same cell across rebuilds (position and velocity
/// survive), the same honesty [`flip_hook`] shows.
pub fn use_layout(target: ElementRef, spring: Spring) -> (Signal<Transform>, FlipHandle) {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    let cell = match scope
        .is_stable()
        .then(|| recall_value::<Rc<FlipCell>>(&scope, slot))
        .flatten()
    {
        Some(existing) => existing,
        None => {
            let fresh = Rc::new(FlipCell::new_layout(target, spring, scope.instance.clone()));
            if scope.is_stable() {
                remember_value(&scope, slot, &fresh);
            }
            fresh
        }
    };
    if cell.register_post_layout_once() {
        let owner = cell.owner.clone();
        cell.runtime()
            .borrow_mut()
            .register_post_layout_for(&owner, {
                let cell = Rc::clone(&cell);
                move |dt| {
                    if let Some(delta) = cell.sample() {
                        cell.invert(delta);
                    }
                    cell.advance(dt);
                }
            });
        FlipCell::refresh_ticker(&cell, true);
    } else {
        FlipCell::refresh_ticker(&cell, false);
    }
    (cell.out, FlipHandle(Rc::clone(&cell)))
}

/// Synchronous control over a recalled FLIP cell: reseed its offset and read
/// whether it is still gliding. Mirrors [`FollowHandle`].
///
/// Reseeding (rather than layering a second offset spring on top) is what
/// keeps exactly one displacement owner per row: the caller folds the current
/// visual offset in and the spring decays it home, so there is no second
/// motion to cancel, mask, or fight — and no cancel protocol to go stale.
#[derive(Clone)]
pub struct FlipHandle(Rc<FlipCell>);

impl FlipHandle {
    /// Folds a live offset into the spring and retargets home: position and
    /// velocity carry forward, so reseeding mid-glide is continuous.
    /// Starts the spring if it was at rest. Always unpauses: a reseed means
    /// new ownership of the motion (a release), which supersedes any freeze.
    pub fn reseed(&self, offset: Transform) {
        self.0.paused.set(false);
        let cell = &self.0;
        {
            let mut x = cell.x.borrow_mut();
            x.position = offset.tx;
            x.retarget(0.0);
            let mut y = cell.y.borrow_mut();
            y.position = offset.ty;
            y.retarget(0.0);
        }
        cell.running.set(true);
        cell.publish(offset.tx, offset.ty, offset.a, offset.d);
        FlipCell::refresh_ticker(cell, true);
    }

    /// Travels from the previous holder of `layout_id` to wherever layout just put this
    /// element — the shared-element hand-off, spelled as one call after the flip.
    ///
    /// The builtin glides a box whose slot moved, but a *mount* has no previous rect to
    /// diff: the arriving node is new, and the box it replaces is already gone. That case is
    /// why the registry exists — the unmounting holder records its rect under its
    /// `layout-id=`, the arriving holder spends it — and it is the only part of FLIP the
    /// engine cannot see on its own.
    ///
    /// The hand-off is once per cell: the flag lives on the cell, so a rebuild cannot
    /// re-register the callback nor replay the travel.
    ///
    /// ```ignore
    /// let (transform, handle) = target.flip(trigger, Spring::snappy());
    /// handle.shared_from("hero");
    /// ```
    pub fn shared_from(&self, layout_id: impl Into<Box<str>>) {
        if self.0.handoff.get() != HANDOFF_IDLE {
            return;
        }
        self.0.handoff.set(HANDOFF_WAITING);
        let layout_id = layout_id.into();
        let handle = self.clone();
        let cell = Rc::clone(&self.0);
        cell.runtime()
            .borrow_mut()
            .register_post_layout(Box::new(move |_dt| {
                if cell.handoff.get() == HANDOFF_SPENT {
                    return;
                }
                // Nothing recorded yet: the old holder has not unmounted, or there was never
                // one. Keep polling — the first frame after the swap is the one that matters,
                // and a hand-off that gave up on frame one would have skipped the travel.
                let Some(rect) = cell.runtime().borrow_mut().take_layout_id(&layout_id) else {
                    return;
                };
                let Some(now) = cell.target.top_left() else {
                    return;
                };
                cell.handoff.set(HANDOFF_SPENT);
                // Old holder's centre to the new holder's centre, as a translation: the same
                // delta `reseed` folds into the spring.
                let dx = rect.x + rect.width * 0.5 - now.x;
                let dy = rect.y + rect.height * 0.5 - now.y;
                handle.reseed(Transform::from_translation(dx, dy));
            }));
    }

    /// Whether the displacement spring is still gliding.
    pub fn is_running(&self) -> bool {
        self.0.running.get()
    }

    /// Freezes the spring mid-flight: position and velocity are kept, nothing
    /// integrates and nothing inverts until [`Self::set_paused`] releases it
    /// (or [`Self::reseed`] supersedes it). Grab uses this so a row stops at
    /// the exact mid-flight position the pointer found — then tracks the hand
    /// from there with zero jump and zero drift.
    pub fn set_paused(&self, paused: bool) {
        self.0.paused.set(paused);
    }
}

/// Whether the arrangement a FLIP is watching has changed.
///
/// A revision rather than the arrangement itself: comparing a whole list of labels every frame
/// is work proportional to the list, and the only question is "is this a different arrangement
/// from the one whose positions I cached".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Trigger {
    /// Incremented by the owner whenever the arrangement changes.
    pub revision: u64,
}

impl From<u32> for Trigger {
    fn from(revision: u32) -> Self {
        Self {
            revision: revision as u64,
        }
    }
}

impl From<u64> for Trigger {
    fn from(revision: u64) -> Self {
        Self { revision }
    }
}

/// `FlipCell::handoff` — nobody asked for a shared-element hand-off.
const HANDOFF_IDLE: u8 = 0;
/// `FlipCell::handoff` — the callback is registered and still waiting for a recorded rect.
const HANDOFF_WAITING: u8 = 1;
/// `FlipCell::handoff` — a recorded rect was consumed; the hand-off is over for this cell.
const HANDOFF_SPENT: u8 = 2;

/// One element's FLIP state: the offset being animated, and the position it was last seen at.
struct FlipCell {
    target: ElementRef,
    out: Signal<Transform>,
    x: RefCell<ScalarTrack>,
    y: RefCell<ScalarTrack>,
    /// Scale compensation (A3): the box's size change as a ratio the springs
    /// settle back to 1.0 — the layout gets its final size immediately and
    /// the transform renders the growth, so a follower never re-layouts.
    sx: RefCell<ScalarTrack>,
    sy: RefCell<ScalarTrack>,
    /// Where the element sat when this was last sampled.
    last: Cell<Option<ResolvedRect>>,
    /// The arrangement last observed by the trigger effect. Compared rather than merely
    /// noticed, so recreating the effect on a rebuild that changed nothing does not arm a
    /// sample — without this, any rebuild that also moved boxes (a resize) would animate
    /// as if it were a reorder.
    last_trigger: Cell<Option<Trigger>>,
    /// Set when the arrangement changed and the next sample should be treated as a move.
    ///
    /// Cleared by the sample that consumes it, which is what keeps it from being sticky: a
    /// trigger that fires without moving anything must not leave a pending animation behind.
    owed: Cell<bool>,
    /// Whether an offset is currently being animated.
    running: Cell<bool>,
    /// Frozen by an active grab: the spring holds its position (and the sample
    /// keeps housekeeping) so the row stops exactly where the pointer found
    /// it. Cleared on every release path; reseed also clears it.
    paused: Cell<bool>,
    /// Kept alive for its subscription; see `set_effect`.
    ///
    /// An `Effect` unsubscribes when dropped, so holding it here is what makes the trigger
    /// observation outlive the call that created it.
    effect: RefCell<Option<Effect>>,
    /// The `layout` mode: every rect move is its own trigger, no external
    /// effect needed. `false` for `flip_hook` (trigger-armed).
    any_move: Cell<bool>,
    /// Whether this cell's post-layout callback has been registered.
    registered: Cell<bool>,
    /// The shared-element hand-off (`FlipHandle::shared_from`): `0` until it is asked for,
    /// `WAITING` while the callback polls the registry, `SPENT` once it has consumed a rect.
    /// On the cell, so a rebuild neither re-registers the callback nor re-arms the travel.
    handoff: Cell<u8>,
    /// Build generation the keepalive ticker was last registered under (`None`
    /// for the initial untracked registration outside any window).
    ticker_gen: Cell<Option<u64>>,
    /// The mounted scope that owns this cell.
    ///
    /// Carried because two of the three registrations a cell makes — its keepalive ticker and its
    /// post-layout sample — outlive the hook table, and a registration the runtime cannot attribute
    /// is a registration nothing can retire. Re-seeding (a pointer release) re-registers the ticker
    /// from outside any scope, so the identity has to travel on the cell.
    owner: ScopeIdentity,
}

impl FlipCell {
    fn new(target: ElementRef, spring: Spring, owner: ScopeIdentity) -> Self {
        Self::build(target, spring, owner, false)
    }

    /// The `layout` cell: every rect move animates.
    fn new_layout(target: ElementRef, spring: Spring, owner: ScopeIdentity) -> Self {
        Self::build(target, spring, owner, true)
    }

    fn build(target: ElementRef, spring: Spring, owner: ScopeIdentity, any_move: bool) -> Self {
        Self {
            out: Signal::new(target.runtime(), Transform::IDENTITY),
            x: RefCell::new(ScalarTrack::new(spring, 0.0, 0.0)),
            y: RefCell::new(spring_track(spring)),
            sx: RefCell::new(scale_track(spring)),
            sy: RefCell::new(scale_track(spring)),
            target,
            last: Cell::new(None),
            last_trigger: Cell::new(None),
            owed: Cell::new(false),
            running: Cell::new(false),
            paused: Cell::new(false),
            effect: RefCell::new(None),
            registered: Cell::new(false),
            handoff: Cell::new(HANDOFF_IDLE),
            ticker_gen: Cell::new(None),
            owner,
            any_move: Cell::new(any_move),
        }
    }

    /// True exactly once, on the build that created this cell.
    ///
    /// A hook body runs again on every rebuild, and a post-layout callback is
    /// permanent once registered (nothing sweeps it). Re-registering per rebuild
    /// would grow that list without bound — which is why this is a flag on the
    /// cell rather than a check at the call site. (The keepalive ticker is the
    /// opposite case: the build close sweeps superseded twins, so it re-registers
    /// per generation — see `refresh_ticker`.)
    fn register_post_layout_once(&self) -> bool {
        if self.registered.get() {
            return false;
        }
        self.registered.set(true);
        true
    }

    /// Re-attaches this cell's keepalive ticker when it has none for the current
    /// build generation.
    ///
    /// The ticker does no work. It exists solely so the frame loop knows an offset
    /// is still settling: `has_active_motion` is ticker-based, and a FLIP that
    /// animated without one would finish on screen only if something else happened
    /// to keep asking for frames.
    fn refresh_ticker(this: &Rc<Self>, force: bool) {
        let gen = this.runtime().borrow().current_build_gen();
        // Same generation already has this cell's ticker (including a repeat run
        // inside one window, or a windowless repeat): attaching again would stack
        // a twin the close keeps. A new generation re-registers so a reload commit
        // sweeping the old one cannot silence a recalled cell.
        if !force && this.ticker_gen.get() == gen {
            return;
        }
        this.runtime()
            .borrow_mut()
            .register_ticker_for(&this.owner, Box::new(FlipTicker(Rc::clone(this))));
        this.ticker_gen.set(gen);
    }

    /// Holds the trigger subscription for as long as this cell lives.
    fn set_effect(&self, effect: Effect) {
        // Replaced rather than asserted absent: a rebuild recalls the same cell and hands it a
        // fresh effect, and the old one must go with it rather than accumulate.
        if let Some(mut previous) = self.effect.borrow_mut().take() {
            previous.dispose();
        }
        *self.effect.borrow_mut() = Some(effect);
    }

    fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.target.runtime()
    }

    /// Notes that the arrangement changed.
    fn mark_moved(&self) {
        self.owed.set(true);
    }

    /// Samples the element and reports a delta worth inverting.
    ///
    /// Returns `None` for a resize — the element moved, but the arrangement did not — and for the
    /// first sighting, where there is no First position to invert from.
    ///
    /// While paused the sample only does housekeeping (refresh `last`, consume
    /// `owed`): the layout delta it would have reported belongs to boxes the
    /// frozen spring is deliberately ignoring, and inverting it would unfreeze
    /// by the back door. Freshness resumes on unpause because `last` never
    /// goes stale.
    fn sample(&self) -> Option<FlipDelta> {
        let now = self.target.rect();
        let previous = self.last.replace(now);
        // Consumed whatever the outcome: a trigger that fires without moving anything must not
        // leave this armed for some unrelated future sample.
        let owed = self.owed.replace(false);
        if self.paused.get() {
            return None;
        }

        let (Some(now), Some(previous)) = (now, previous) else {
            return None;
        };

        // First - Last: the offset that puts the element back where it was, in the frame layout
        // just finished. Positive when it moved left or up.
        let dx = previous.x - now.x;
        let dy = previous.y - now.y;
        // The size change as a render ratio: the previous size over the new
        // one, so at seed the rendered box covers exactly the old rect and
        // the springs grow it home (A3). Sub-epsilon resizes are identity —
        // fractional layout jitter must not scale.
        let sx = ratio_or_one(previous.width, now.width);
        let sy = ratio_or_one(previous.height, now.height);
        let moved = dx.abs() >= MOVE_EPSILON
            || dy.abs() >= MOVE_EPSILON
            || (sx - 1.0).abs() >= SCALE_EPSILON
            || (sy - 1.0).abs() >= SCALE_EPSILON;

        ((owed || self.any_move.get()) && moved).then_some(FlipDelta { dx, dy, sx, sy })
    }

    /// Inverts to `delta` and springs back to rest.
    ///
    /// A re-invert that lands mid-flight carries the in-flight position and velocity
    /// forward, so the rendered motion stays continuous across rapid swaps: seeding
    /// from rest would teleport the row back by the undecayed remainder. Velocity is
    /// preserved for the same reason — a fresh glide always starts from rest anyway.
    fn invert(&self, delta: FlipDelta) {
        let (px, py) = {
            let mut x = self.x.borrow_mut();
            x.position += delta.dx;
            x.retarget(0.0);
            let px = x.position;
            let mut y = self.y.borrow_mut();
            y.position += delta.dy;
            y.retarget(0.0);
            (px, y.position)
        };
        // The scale tracks rest at 1.0: seeding multiplies the ratio in, so a
        // re-invert mid-flight compounds instead of snapping the scale home.
        let (sx, sy) = {
            let mut sx = self.sx.borrow_mut();
            sx.position *= delta.sx;
            sx.retarget(1.0);
            let sx = sx.position;
            let mut sy = self.sy.borrow_mut();
            sy.position *= delta.sy;
            sy.retarget(1.0);
            (sx, sy.position)
        };
        self.running.set(true);
        self.publish(px, py, sx, sy);
    }

    /// Advances both axes and republishes, until they are both at rest.
    /// A paused spring holds exactly still (grab freeze); resuming picks up
    /// wherever the tracks are, with whatever velocity they kept.
    fn advance(&self, dt: f32) {
        if !self.running.get() || self.paused.get() {
            return;
        }

        let dx = {
            let mut x = self.x.borrow_mut();
            x.advance(dt);
            x.position
        };
        let dy = {
            let mut y = self.y.borrow_mut();
            y.advance(dt);
            y.position
        };
        let sx = {
            let mut sx = self.sx.borrow_mut();
            sx.advance(dt);
            sx.position
        };
        let sy = {
            let mut sy = self.sy.borrow_mut();
            sy.advance(dt);
            sy.position
        };

        if self.x.borrow().is_settled()
            && self.y.borrow().is_settled()
            && self.sx.borrow().is_settled()
            && self.sy.borrow().is_settled()
        {
            // Snap to exactly zero (and exactly 1.0 scale) rather than to wherever the
            // integrator happened to stop. A spring settles within a tolerance, and a
            // residue that never reaches zero is a row that is never quite in its slot.
            self.running.set(false);
            self.x.borrow_mut().position = 0.0;
            self.y.borrow_mut().position = 0.0;
            self.sx.borrow_mut().position = 1.0;
            self.sy.borrow_mut().position = 1.0;
            self.publish(0.0, 0.0, 1.0, 1.0);
        } else {
            self.publish(dx, dy, sx, sy);
        }
    }

    fn publish(&self, dx: f32, dy: f32, sx: f32, sy: f32) {
        self.out.set_if_changed(Transform {
            tx: dx,
            ty: dy,
            a: sx,
            d: sy,
            ..Transform::IDENTITY
        });
    }
}

/// A second track for the same spring, seeded at rest.
fn spring_track(spring: Spring) -> ScalarTrack {
    ScalarTrack::new(spring, 0.0, 0.0)
}

/// A scale track for the same spring, seeded at its rest value of 1.0.
fn scale_track(spring: Spring) -> ScalarTrack {
    ScalarTrack::new(spring, 1.0, 1.0)
}

/// One layout-to-layout difference: where the box moved and by what ratio its
/// size changed, all to be undone by the transform before the springs settle.
struct FlipDelta {
    dx: f32,
    dy: f32,
    sx: f32,
    sy: f32,
}

/// A size ratio, or exactly 1.0 when either side is degenerate or the change
/// is too small to see. Guards against dividing by a zero layout and against
/// animating fractional jitter.
fn ratio_or_one(previous: f32, now: f32) -> f32 {
    let ratio = previous / now;
    if !ratio.is_finite() || (ratio - 1.0).abs() < SCALE_EPSILON {
        1.0
    } else {
        ratio
    }
}

/// Creates a geometry handle that survives being rebuilt.
///
/// A plain `ElementRef::new` per build would work, and would also re-register the node every time
/// a list reordered — and, worse, would leave the FLIP comparing against a handle that had never
/// seen a position. Filed in hook memory, one handle per component for its whole life.
pub fn use_ref() -> ElementRef {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    if scope.is_stable() {
        if let Some(existing) = recall_value::<ElementRef>(&scope, slot) {
            return existing;
        }
    }
    let runtime = scope.runtime();
    let fresh = ElementRef::new(runtime);
    if scope.is_stable() {
        remember_value(&scope, slot, &fresh);
    }
    fresh
}

impl ElementRef {
    /// The layout-shift animation for this box — [`flip_hook`], as a method on the ref it is about.
    ///
    /// `r.flip(trigger, Spring::snappy())` reads as one sentence: the ref, then what it does. The
    /// hook slot is claimed inside, so a rebuilt row finds its own state exactly as before.
    pub fn flip(
        &self,
        trigger: impl Readable<Trigger> + 'static,
        spring: Spring,
    ) -> (Signal<Transform>, FlipHandle) {
        flip_hook(self.clone(), trigger, spring)
    }

    /// The pointer-following offset for this box — [`follow_hook`], as a method on the ref.
    pub fn follow(
        &self,
        want_centre: impl Readable<Option<f32>> + 'static,
        grab_dy: impl Readable<f32> + 'static,
    ) -> (Signal<Transform>, FollowHandle) {
        follow_hook(self.clone(), want_centre, grab_dy)
    }
}

/// A pointer-driven offset for an element, measured rather than accumulated.
///
/// The offset is "where the pointer wants this element's centre, minus the centre its box
/// already has". Those two move together when the window changes shape, so a resize mid-drag is
/// corrected by the next derivation instead of having to be noticed and compensated for — which
/// is the failure this replaces, where a distance accumulated from the grab stayed put while the
/// slot underneath it moved.
///
/// Recomputed in the post-layout phase for the same reason [`flip_hook`] samples there: the box it
/// reads is the one layout has just produced.
pub(crate) fn follow_hook(
    target: ElementRef,
    want_centre: impl Readable<Option<f32>> + 'static,
    grab_dy: impl Readable<f32> + 'static,
) -> (Signal<Transform>, FollowHandle) {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);

    let cell = match scope
        .is_stable()
        .then(|| recall_value::<Rc<FollowCell>>(&scope, slot))
        .flatten()
    {
        Some(existing) => existing,
        None => {
            let fresh = Rc::new(FollowCell::new(
                target,
                want_centre,
                grab_dy,
                scope.instance.clone(),
            ));
            if scope.is_stable() {
                remember_value(&scope, slot, &fresh);
            }
            fresh
        }
    };

    // Follow needs a frame every time the pointer moves, and no ticker expresses that: the
    // pointer is not a signal. Registering one keeps the frame loop asking while a drag is live,
    // which is what stops a slow drag from stalling between pointer samples.
    // The ticker re-registers per build generation like `FlipCell`'s (a reload commit
    // sweeps the old one); the post-layout callback has no sweep and stays once-ever.
    if cell.register_post_layout_once() {
        let owner = cell.owner.clone();
        cell.runtime()
            .borrow_mut()
            .register_post_layout_for(&owner, {
                let cell = Rc::clone(&cell);
                move |_dt| cell.resolve()
            });
        FollowCell::refresh_ticker(&cell, true);
    } else {
        FollowCell::refresh_ticker(&cell, false);
    }

    (cell.out, FollowHandle(Rc::clone(&cell)))
}

/// Synchronous access to a follow offset, for moments that cannot wait for
/// the post-layout phase.
///
/// The offset only materializes in `resolve()`, which runs post-layout. A
/// gesture that reads the composed transform *before* any frame ran since
/// the last pointer sample — a grab-whip-release inside one frame — would
/// read a stale zero and seed whatever follows (a release glide) from
/// nothing, teleporting the row. Calling `resolve_now()` first recomputes
/// from current intent and boxes, so the read sees this frame's truth.
#[derive(Clone)]
pub struct FollowHandle(Rc<FollowCell>);

impl FollowHandle {
    /// Recomputes the offset now and returns it.
    pub fn resolve_now(&self) -> Transform {
        self.0.resolve();
        (self.0.out)()
    }
}

/// One element's pointer-driven offset.
struct FollowCell {
    target: ElementRef,
    want_centre: Box<dyn Readable<Option<f32>>>,
    /// Retained for call-site compatibility; the gesture already folds the grab offset
    /// into `want_centre`, so resolving reads the desired centre directly.
    #[allow(dead_code)]
    grab_dy: Box<dyn Readable<f32>>,
    /// Whether a pointer is currently asking for this row, mirrored out of the signal.
    ///
    /// Mirrored rather than read because the frame loop asks "is anything still moving" from
    /// inside a borrow of the runtime, and reading the signal there would re-enter it.
    dragging: Cell<bool>,
    /// Whether this cell's post-layout callback has been registered.
    registered: Cell<bool>,
    /// Build generation the keepalive ticker was last registered under. See
    /// `FlipCell::ticker_gen`.
    ticker_gen: Cell<Option<u64>>,
    /// The mounted scope that owns this cell. See [`FlipCell::owner`].
    owner: ScopeIdentity,
    out: Signal<Transform>,
}

impl FollowCell {
    fn new(
        target: ElementRef,
        want_centre: impl Readable<Option<f32>> + 'static,
        grab_dy: impl Readable<f32> + 'static,
        owner: ScopeIdentity,
    ) -> Self {
        Self {
            out: Signal::new(target.runtime(), Transform::IDENTITY),
            target,
            want_centre: Box::new(want_centre),
            grab_dy: Box::new(grab_dy),
            dragging: Cell::new(false),
            registered: Cell::new(false),
            ticker_gen: Cell::new(None),
            owner,
        }
    }

    /// True exactly once, on the build that created this cell. See `FlipCell`'s.
    fn register_post_layout_once(&self) -> bool {
        if self.registered.get() {
            return false;
        }
        self.registered.set(true);
        true
    }

    /// Re-attaches this cell's keepalive ticker when it has none for the current
    /// build generation. See `FlipCell::refresh_ticker`: a reload commit sweeps
    /// the old generation's ticker while recalling this same cell.
    fn refresh_ticker(this: &Rc<Self>, force: bool) {
        let gen = this.runtime().borrow().current_build_gen();
        if !force && this.ticker_gen.get() == gen {
            return;
        }
        this.runtime()
            .borrow_mut()
            .register_ticker_for(&this.owner, Box::new(FollowTicker(Rc::clone(this))));
        this.ticker_gen.set(gen);
    }

    fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.target.runtime()
    }

    /// Recomputes the offset from the current pointer intent and the current box.
    fn resolve(&self) {
        // `None` when nothing is held, which is what makes the offset fall to exactly zero on
        // release rather than to whatever the last pointer position implied.
        let Some(centre) = self.want_centre.read() else {
            // Released. Mirrored here rather than in the gesture so that the flag can only ever
            // disagree with the offset in one direction: released means the offset is zero.
            self.dragging.set(false);
            self.out.set_if_changed(Transform::IDENTITY);
            return;
        };
        self.dragging.set(true);
        let Some(rect) = self.target.rect() else {
            return;
        };

        // `centre` is already the desired centre in window coordinates: the gesture
        // subtracted the grab offset once, when it formed it.
        let want = centre;
        let have = rect.y + rect.height * 0.5;
        let ty = want - have;
        self.out
            .set_if_changed(Transform::from_translation(0.0, ty));
    }
}

/// Keeps the frame loop asking while a drag is live.
struct FollowTicker(Rc<FollowCell>);

impl Ticker for FollowTicker {
    fn advance(&mut self, _dt: f32) -> bool {
        true
    }

    fn is_active(&self) -> bool {
        // Active only while the pointer is asking for something. A follow that ran forever would
        // keep the redraw loop awake over a static list, which is the one cost a per-frame
        // measurement must not pay.
        //
        // Read through the cached `Cell`, not through `Readable::read`, because this is called
        // from inside a borrow of the runtime — `has_active_motion` reaches the ticker registry
        // through one — and a signal read borrows the same `RefCell` again. A `read` here would
        // re-enter a borrow that is already held, and it would also subscribe whatever observer
        // happened to be installed, which is not what this question is.
        self.0.dragging.get()
    }
}

/// Below this, a move is not worth animating.
///
/// Sub-pixel jitter is routine — fractional layout, then a rounding difference on the way to the
/// screen — and animating it puts a visible twitch on a list that is supposed to be sitting still.
/// A tenth of a pixel is well under anything a viewer can see.
const MOVE_EPSILON: f32 = 0.1;

/// Below this, a size ratio counts as unchanged: the same sub-pixel jitter
/// `MOVE_EPSILON` guards against for moves, expressed as a ratio.
const SCALE_EPSILON: f32 = 0.002;

/// Reports whether a FLIP offset is still settling, and does no work itself.
///
/// The distinction is the point: the sampling and integration happen post-layout, where the
/// geometry is final, while this only answers the frame loop's question of whether another frame
/// is worth drawing.
struct FlipTicker(Rc<FlipCell>);

impl Ticker for FlipTicker {
    fn advance(&mut self, _dt: f32) -> bool {
        true
    }

    fn is_active(&self) -> bool {
        // A paused spring holds still by design; reporting active would keep
        // frames spinning for motion that is intentionally frozen (tap-hold
        // with no drag). Drags drive their own frames via the follow path.
        self.0.running.get() && !self.0.paused.get()
    }
}
