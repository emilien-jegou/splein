// Single responsibility: The exit declaration grammar and the leaving-node run presence drives.
//
// Presence keeps a removed node mounted until its exit animation reports done.
// The declaration (`exit="opacity 0 y -20"`) is the grammar a leaver parses;
// the run is the per-axis trajectory the engine advances each frame; the fade
// is the engine-native alpha pass the run drives. The removal decision stays
// where it always was (`reconcile_children`'s Remove arm) — presence only
// defers the purge.

use super::imports::{Chain, Ctx, Ease, Geo, Key, Mode, Pass, Signal, Transition};
use super::imports::Data;
use super::core_props::{CoreProps, HasCoreProps};
use super::element::{Element, ElementNode};
use super::reconcile_ctx::ReconcileCtx;
use riode_grammar::Finite;
use std::any::Any;
use std::rc::Rc;

/// How a removal composes with the leaver's exit.
///
/// `Wait` (the default) keeps the leaver in the parent's child order — in
/// layout — until the exit lands: siblings reflow only after it is gone.
/// `Pop` takes the leaver out of flow the moment removal is decided: siblings
/// reflow immediately while the leaver keeps animating as an engine-managed
/// ghost until the run settles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresenceMode {
    /// Exit fully, then reflow: the leaver stays in flow until it lands.
    #[default]
    Wait,
    /// Reflow immediately: the leaver leaves the child order at once and
    /// animates out of flow.
    Pop,
    /// Exit fully, then swap: the replacement does not mount until the leaver lands.
    ///
    /// What `use_exit_block` asks for. The two other modes decide where the *leaver* sits while it
    /// goes; this one decides when the *arrival* happens, which is why it is not a third flow and
    /// does not reuse their machinery — the incoming child list is parked on the parent until the
    /// departure is over.
    Block,
}

/// An element that carries a [`PresenceMode`] from a `<if presence=…>` control
/// tag to the node the engine mounts, so the removal decision (in
/// `reconcile_children`'s Remove arm) can pick the mode. Pure transport: every
/// call delegates to the inner element.
pub struct PresenceWrapped {
    inner: Element,
    mode: PresenceMode,
    /// The remover-supplied data [`use_presence_data`] reads.
    data: Option<PresenceData>,
}

impl ElementNode for PresenceWrapped {
    fn key(&self) -> Option<Key> {
        self.inner.key()
    }

    fn core_props(&self) -> &CoreProps {
        self.inner.core_props()
    }

    fn presence_mode(&self) -> Option<PresenceMode> {
        Some(self.mode)
    }

    fn reconcile(
        &self,
        ctx: &mut ReconcileCtx<'_>,
        existing: Option<crate::tree::NodeId>,
    ) -> crate::tree::NodeId {
        let runtime = ctx.runtime();
        // The leaving signal and the data slot are per-mount: a fresh signal
        // per reconcile is consistent because every context read below this
        // node re-resolves during the same rebuild; on exit nothing rebuilds,
        // so the last ones stay exactly what the leaver's bindings captured.
        let leaving = Signal::new(runtime.clone(), false);
        let leave_grant = Data::live(leaving);
        let data_grant = self
            .data
            .as_ref()
            .map(|data| Data::live(Signal::new(runtime.clone(), data.clone())));
        let mut entries = vec![(leave_grant.id(), leave_grant.reader())];
        if let Some(grant) = &data_grant {
            entries.push((grant.id(), grant.reader()));
        }
        // The descent covers the inner reconcile: the subtree's context
        // resolution walks the ambient chain while it builds.
        let _descent = crate::reactive::context_scope::enter_descent(&entries);
        let id = self.inner.reconcile(ctx, existing);
        let node = ctx.node_mut(id);
        node.state.core.leave_signal = Some(leaving);
        node.state.core.provided = Some(entries);
        id
    }
}

/// Wraps an element so the engine mounts it under `mode`'s removal contract.
pub fn presence_wrap(inner: Element, mode: PresenceMode) -> Element {
    Element::new(PresenceWrapped { inner, mode, data: None })
}

/// Wraps an element with remover-supplied data — the full form [`use_presence_data`]
/// reads inside the leaver. The reorder flow (parked, §3.7) attaches origin data
/// through this; the `<if>` control tag uses [`presence_wrap`] (no data).
pub fn with_presence_data(inner: Element, mode: PresenceMode, data: PresenceData) -> Element {
    Element::new(PresenceWrapped { inner, mode, data: Some(data) })
}

/// The channel a presence container provides to its leavers: `true` from the frame the engine starts
/// the exit run. Keyed by `bool`, so `Ctx::<bool>::new()` names it and a leaver's task holds it.
pub const LEAVING: Ctx<bool> = Ctx::new();

/// The remover-supplied data a presence container carries, downcast by the
/// consumer's type parameter.
///
/// The `Rc` inside is not `Sync`, but the engine is single-threaded by
/// construction (the whole reactive graph is `Rc`/`RefCell` and never crosses
/// a thread boundary), so the marker-only context type is sound to share.
#[derive(Clone)]
pub struct PresenceData(pub Rc<dyn Any>);
// SAFETY: `PresenceData` only wraps `Rc`/`RefCell` values created and read on
// the UI thread (see the type docs: the reactive graph never crosses a thread
// boundary), so the `Sync` marker is never exercised across threads.
unsafe impl Sync for PresenceData {}

/// The channel a presence container carries its remover-supplied data on.
pub const PRESENCE_DATA: Ctx<PresenceData> = Ctx::new();

/// Whether this subtree is leaving: `true` from the frame the exit run
/// starts, until the node is purged.
///
/// A context marker, not an eagerly readable signal — component bodies have
/// no node, so node-bound state cannot be read there (the engine's one
/// context rule). The riode idiom is transform-and-bind:
///
/// ```ignore
/// let leaving = use_leaving();
/// <g opacity={leaving.map(|l| if l { 0.0 } else { 1.0 })} />
/// ```
pub fn use_leaving() -> Ctx<bool> {
    LEAVING.clone()
}

/// How long a departure lasts, when a component declares it with `use_exit`.
///
/// The two inputs are not trajectories: `exit=` names axes (`"opacity 0 y -20"`), and this names a
/// *lifetime*. The component paints itself from [`Exit::progress`], so the hook needs to know when
/// it is over — which is all a `Transition` and a `Duration` have to say here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExitCompletion {
    /// A transition: a timed one lasts its duration, a spring the engine's default exit length.
    ///
    /// A spring has no duration of its own — the same fact `ExitRun::between` records — so a
    /// departure timed by one runs the 0.2 s the axis builder uses, and the component's own paint
    /// carries whatever bounce it wants.
    Transition(Transition),
    /// A wall-clock length, in seconds.
    Duration(f32),
}

impl ExitCompletion {
    /// The length of the departure, in seconds.
    pub fn secs(self) -> f32 {
        match self {
            Self::Transition(transition) => match transition.mode() {
                Mode::Timed(tween) => tween.duration.max(f32::EPSILON),
                Mode::Spring(_) => 0.2,
            },
            Self::Duration(secs) => secs.max(0.0),
        }
    }
}

impl From<Transition> for ExitCompletion {
    fn from(transition: Transition) -> Self {
        Self::Transition(transition)
    }
}

impl From<std::time::Duration> for ExitCompletion {
    fn from(duration: std::time::Duration) -> Self {
        Self::Duration(duration.as_secs_f32())
    }
}

/// What a `use_exit` call files: the length it asked for and the two signals the engine writes.
///
/// Filed in the hook slot *and* registered on the runtime against the building scope, because the
/// two readers are different: the slot is what makes a rebuild keep the same signals, and the
/// runtime entry is what lets the removal — which has a node, not a scope — find the handle. A hook
/// cannot reach the node (bodies have no node) and a removal cannot reach a slot (nodes carry no
/// slots), so the registration is the join.
#[derive(Clone)]
pub struct Departure {
    /// The lifetime this component asked for, refreshed on every build so a changed argument takes
    /// effect on the next removal.
    pub completion: ExitCompletion,
    /// Whether the replacement waits for the departure instead of mounting beside it.
    ///
    /// `use_exit_block` asks for this; it is the whole difference between the two hooks, and it is a
    /// fact about the *arrival*, not about the clock.
    pub blocks: bool,
    /// `0.0` at the start of the departure, `1.0` when it lands.
    pub progress: Signal<f32>,
    /// `true` from the frame the departure lands.
    pub done: Signal<bool>,
}

/// The handle `use_exit` and `use_exit_block` return.
///
/// A value, not a hook: it is `Copy` and carries two signals, so a handler or a child can hold it.
#[derive(Clone, Copy)]
pub struct Exit {
    progress: Signal<f32>,
    done: Signal<bool>,
}

impl Exit {
    /// How far through the departure this component is: `0.0` before it starts, `1.0` when it ends.
    ///
    /// Read it inside a prop — `opacity={exit.progress().map(|p| 1.0 - p)}` — and the box animates
    /// itself out without the call site naming a trajectory.
    pub fn progress(&self) -> Signal<f32> {
        self.progress
    }

    /// Whether the departure has landed.
    pub fn done(&self) -> Signal<bool> {
        self.done
    }
}

/// Declares this component's departure: how long it lasts when the thing holding it is removed.
///
/// The return value is the clock to paint with. This is the async form — the branch that replaces
/// the component mounts immediately and the leaver keeps painting until [`Exit::done`] — and
/// [`use_exit_block`] is the same clock with the swap waiting for it.
pub fn use_exit(completion: impl Into<ExitCompletion>) -> Exit {
    departure(completion.into(), false)
}

/// [`use_exit`] for a caller that would rather the incoming branch waited.
///
/// Same clock, different flow: the replacement is mounted when the departure lands rather than when
/// the removal is decided.
pub fn use_exit_block(completion: impl Into<ExitCompletion>) -> Exit {
    departure(completion.into(), true)
}

/// The scope both presence hooks file against.
///
/// One function because the two ask the same question, and a second spelling of it is how they would
/// start filing under different identities. A hook outside a component body has no scope to file
/// against, and `no_scope` reports that rather than inventing one.
fn building_scope() -> crate::reactive::hooks::HookScope {
    match crate::reactive::hooks::current_scope() {
        Some(scope) => scope,
        None => crate::reactive::hooks::no_scope(),
    }
}

fn departure(completion: ExitCompletion, blocks: bool) -> Exit {
    let scope = building_scope();
    let slot = crate::reactive::hooks::next_slot(&scope);
    let filed = match crate::reactive::hooks::recall_value::<Departure>(&scope, slot) {
        Some(mut filed) => {
            filed.completion = completion;
            filed.blocks = blocks;
            filed
        }
        None => {
            // Detached on purpose: the rebuild that removes the component is the one that would
            // sweep a build-tagged clock, and the departure is the one reader that outlives it.
            let runtime = scope.runtime();
            Departure {
                completion,
                blocks,
                progress: Signal::detached(Rc::clone(&runtime), 0.0_f32),
                done: Signal::detached(runtime, false),
            }
        }
    };
    crate::reactive::hooks::remember_value(&scope, slot, &filed);
    scope
        .runtime()
        .borrow_mut()
        .register_departure(scope.instance.clone(), filed.clone());
    Exit {
        progress: filed.progress,
        done: filed.done,
    }
}

/// What a `use_enter` call files: the lifetime it asked for and the two signals the engine writes.
///
/// The arrival's twin of [`Departure`], and held the same way and for the same reason: filed in the
/// hook slot so a rebuild keeps its signals, and registered on the runtime against the building scope
/// so the **mount** — which has a node, not a scope — can find it.
#[derive(Clone)]
pub struct Arrival {
    /// The lifetime this component asked for, refreshed on every build.
    pub completion: ExitCompletion,
    /// `0.0` at the frame the box mounts, `1.0` when its arrival lands.
    pub progress: Signal<f32>,
    /// `true` from the frame the arrival lands.
    pub done: Signal<bool>,
}

/// The handle `use_enter` returns.
///
/// A value, not a hook: `Copy`, and it carries two signals, so a child or a handler can hold it.
#[derive(Clone, Copy)]
pub struct Enter {
    progress: Signal<f32>,
    done: Signal<bool>,
}

impl Enter {
    /// How far through its own arrival this component is: `0.0` on the frame it mounts, `1.0` when
    /// the run lands.
    ///
    /// Read it inside a prop — `opacity={enter.progress()}` — and the box paints its own arrival. What
    /// "arrived" looks like is the component's business, exactly as it is with [`Exit::progress`];
    /// the hook only owns the clock.
    pub fn progress(&self) -> Signal<f32> {
        self.progress
    }

    /// Whether the arrival has landed.
    pub fn done(&self) -> Signal<bool> {
        self.done
    }
}

/// Declares this component's **arrival**: how long it takes to settle when it mounts.
///
/// The mirror of [`use_exit`], and it exists because `enter=` is an element declaration: a component
/// that wants to paint its own arrival — one that reads a clock rather than naming axes on a tag —
/// has no node to write it on. This is that door. The component is in flow from its first frame (an
/// arrival never holds anything back, which is why there is no `use_enter_block`); the hook owns when
/// it has settled, and `progress()` is where it is.
pub fn use_enter(completion: impl Into<ExitCompletion>) -> Enter {
    let scope = building_scope();
    let slot = crate::reactive::hooks::next_slot(&scope);
    let completion = completion.into();
    let filed = match crate::reactive::hooks::recall_value::<Arrival>(&scope, slot) {
        Some(mut filed) => {
            filed.completion = completion;
            filed
        }
        None => {
            // Detached on purpose, the same reason a departure's is: the arrival is read after the
            // build that created it, and a build-tagged signal would be swept by the next rebuild.
            let runtime = scope.runtime();
            Arrival {
                completion,
                progress: Signal::detached(Rc::clone(&runtime), 0.0_f32),
                done: Signal::detached(runtime, false),
            }
        }
    };
    crate::reactive::hooks::remember_value(&scope, slot, &filed);
    scope
        .runtime()
        .borrow_mut()
        .register_arrival(scope.instance.clone(), filed.clone());
    Enter {
        progress: filed.progress,
        done: filed.done,
    }
}

/// The data the remover attached with [`with_presence_data`], downcast to
/// `T`. `None` when the remover supplied none (or a different type).
pub fn use_presence_data<T: 'static>() -> Ctx<Option<Rc<T>>> {
    PRESENCE_DATA
        .clone()
        .get_or(PresenceData(Rc::new(())))
        .map(|data| data.0.downcast::<T>().ok())
}

/// The remover-side pair of [`use_presence_data`]: what
/// [`with_presence_data`] stores and the container provides.
pub fn provide_presence_data<T: 'static>(data: Rc<T>) -> PresenceData {
    PresenceData(data as Rc<dyn Any>)
}

/// Which axis an exit segment drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExitAxisKind {
    Alpha,
    OffsetX,
    OffsetY,
    Scale,
}

/// Where each exitable axis lands when the node leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExitTargets {
    /// Final alpha. `None` — the default — leaves alpha alone.
    pub opacity: Option<f32>,
    /// Final x offset, in logical px, relative to where the node sat.
    pub x: Option<f32>,
    /// Final y offset, in logical px, relative to where the node sat.
    pub y: Option<f32>,
    /// Final draw scale about the box's own centre. `None` leaves the size
    /// alone — the same meaning as `Some(1.0)`, spelled either way.
    pub scale: Option<f32>,
}

/// The parsed `exit=` / `enter=` declaration: where to go and how.
///
/// Both phase grammars share one word language — `prop value` pairs, plus the
/// timing words `ease <secs> <name?>` (overriding the element's `transition=`
/// for this phase) and `stagger <secs>` (a per-child delay the engine applies
/// by child index at mount; meaningful on `enter=`). Unknown words and
/// unparseable values invalidate the whole declaration — the node does
/// nothing rather than guessing.
#[derive(Clone, Debug, PartialEq)]
pub struct ExitDeclaration {
    /// How the axes glide — the element's `transition=`, or ease-out 200 ms.
    pub transition: Transition,
    pub targets: ExitTargets,
    /// Per-child delay in seconds, from the `stagger` word.
    pub stagger: Option<f32>,
}

impl ExitDeclaration {
    /// Parses the phase grammar — one implementation, in `riode-grammar`.
    ///
    /// The two consumers are this function and the proc macro that expands
    /// `exit="…"`/`enter="…"`: same parser, same vocabulary, so a declaration
    /// that compiles cannot fail here. The parameter is the element's own
    /// `transition=`, which is why this stays a run-time call — the phase
    /// transition is a fact of the element, not of the string.
    ///
    /// A failure answers `None` (the node does nothing) and says so once per
    /// process: silence was the old failure mode, and a declaration that is
    /// simply ignored is the hardest kind of bug to see.
    pub fn parse(s: &str, transition: Transition) -> Option<Self> {
        match riode_grammar::phases::parse(s) {
            Ok(spec) => Some(Self::from_spec(&spec, transition)),
            Err(error) => {
                warn_invalid("phase declaration", s, &error);
                None
            }
        }
    }

    /// The declaration a parsed [`Spec`](riode_grammar::phases::Spec) means,
    /// with the element's transition as the phase's own.
    ///
    /// `ease <secs> [curve]` overrides it; nothing else touches the timing.
    fn from_spec(spec: &riode_grammar::phases::Spec, transition: Transition) -> Self {
        let transition = match spec.ease {
            Some((seconds, curve)) => {
                Transition::ease_with(seconds.get(), Ease::from(curve.ease()))
            }
            None => transition,
        };
        Self {
            transition,
            targets: ExitTargets {
                opacity: spec.targets.opacity.map(Finite::get),
                x: spec.targets.x.map(Finite::get),
                y: spec.targets.y.map(Finite::get),
                scale: spec.targets.scale.map(Finite::get),
            },
            stagger: spec.stagger.map(Finite::get),
        }
    }
}

/// Says once that a declaration was refused, naming the offset.
///
/// Once per process, not once per build: `build_into` runs on every rebuild, and
/// a repeated warning is a warning nobody reads. `kind` is what the string was
/// supposed to be — the phase grammar and the timeline grammar both land here,
/// and the sentence has to name the right one.
pub(super) fn warn_invalid(kind: &str, declaration: &str, error: &riode_grammar::Error) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!(
        "riode: `{declaration}` is not a {kind}: {error} — the node will not animate"
    );
}

/// One segment of a running exit: a timed glide from the value the node sat
/// The engine-native alpha multiply a leaver paints through.
///
/// Core cannot reference `riode-primitives`' user-facing `Opacity` (the
/// dependency points the other way), and presence is engine machinery, so the
/// engine ships its own — identical body, one lane of uniforms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExitFade(pub f32);

/// The presence exit fade: the run's own colour, scaled by the layer's opacity.
///
/// A body, not a `…_WGSL`: core carries program text without naming the language it is in.
pub const EXIT_FADE_BODY: &str = r#"
fn pass_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    (*payload).color = (*payload).color * uniforms.x;
}
"#;

impl Pass for ExitFade {
    fn body(&self) -> &'static str {
        EXIT_FADE_BODY
    }

    fn param_lanes(&self) -> usize {
        4
    }

    fn params(&self, _geo: &Geo, lanes: &mut [f32]) {
        if let Some(slot) = lanes.first_mut() {
            *slot = self.0;
        }
    }
}

/// The transform that draws a box of `rect` at `scale`, about its own centre.
///
/// Centred, not top-left: an entrance that grows from the corner reads as a
/// bug, and every CSS `transform: scale()` on a box with a centre origin does
/// what this does. The rect is the node's *own* box in its own space, so the
/// caller passes geometry it already has — no ancestors, no viewport.
pub fn scaled_about_centre(scale: f32, rect: crate::foundation::ResolvedRect) -> crate::foundation::Transform {
    let (cx, cy) = (rect.width * 0.5, rect.height * 0.5);
    crate::foundation::Transform::from_translation(cx, cy)
        .multiply(&crate::foundation::Transform::from_scale(scale, scale))
        .multiply(&crate::foundation::Transform::from_translation(-cx, -cy))
}

/// Appends the exit fade to a paint bundle's composite chain, preserving every
/// pass already there.
pub fn faded_composite(base: &Option<Chain>, alpha: f32) -> Chain {
    let mut passes: Vec<std::sync::Arc<dyn Pass>> = base
        .as_ref()
        .map(|c| c.passes.as_ref().clone())
        .unwrap_or_default();
    passes.push(std::sync::Arc::new(ExitFade(alpha)));
    // Debt marker: `Chain::passes` is an `Arc<Vec<Arc<dyn Pass>>>` (owned by
    // foundation::chain); the type is single-threaded today, so clippy
    // objects, but the Arc spelling stays until the chain contract decides.
    #[allow(clippy::arc_with_non_send_sync)]
    Chain {
        passes: std::sync::Arc::new(passes),
    }
}

#[cfg(test)]
#[path = "presence_scale_tests.rs"]
mod presence_scale_tests;
#[cfg(test)]
#[path = "presence_stagger_tests.rs"]
mod presence_stagger_tests;
#[cfg(test)]
#[path = "presence_tests.rs"]
mod tests;
