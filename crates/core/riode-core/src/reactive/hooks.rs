// Single responsibility: Component-scoped allocation of signals, clocks, timers, and playbacks.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rustc_hash::FxHashSet;

use crate::anim::transition::{ControllerHandle, Transition, TransitionCell};
use crate::foundation::{Camera, Viewport};
use crate::reactive::computed::Computed;
use crate::reactive::effect::Effect;
use crate::reactive::readable::Readable;
use crate::reactive::runtime::ReactiveRuntime;
use crate::reactive::scope_identity::{KeyId, ScopeIdentity, ScopeKey};
use crate::reactive::signal::Signal;
use crate::reactive::ticker::Ticker;

thread_local! {
    /// Context stack every component body runs inside, so hooks need no plumbing.
    static CURRENT: RefCell<Vec<HookScope>> = const { RefCell::new(Vec::new()) };

    /// Source of identities for scopes nobody named.
    ///
    /// A scope with no declared identity still needs a distinct one, or two sibling
    /// components sharing a name would share their hook slots and hand each other their
    /// state. Nothing can look state up by such an identity later, which is the point:
    /// preserving state across a rebuild requires a declared identity.
    static ANON_SEQ: Cell<usize> = const { Cell::new(0) };

    /// The container whose child list is being flattened, while it is being flattened.
    ///
    /// A list's rows are built at reconcile time, long after the body that asked for them, and the
    /// scope stack there is an anonymous one — which is why a row's scope used to be the item key
    /// alone, with nothing saying which list the key belonged to. This is that missing half: the
    /// container sets it around the flatten that builds its children, so a row is identified by
    /// `(the list it is in, its key)` rather than by a key the caller had to make globally unique.
    static LIST_OWNER: RefCell<Option<ScopeIdentity>> = const { RefCell::new(None) };
}

/// Names the container whose children are being flattened, until it is dropped.
///
/// Restores the previous owner rather than clearing it: a list inside a row of another list is a
/// container flattening its own children, and the outer one resumes when the inner one is done.
pub(crate) struct ListOwnerScope {
    previous: Option<ScopeIdentity>,
}

impl Drop for ListOwnerScope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        LIST_OWNER.with(|owner| *owner.borrow_mut() = previous);
    }
}

/// Installs `owner` as the list whose children are being built.
pub(crate) fn enter_list_owner(owner: u64) -> ListOwnerScope {
    let previous =
        LIST_OWNER.with(|current| current.borrow_mut().replace(ScopeIdentity::list(owner)));
    ListOwnerScope { previous }
}

fn next_anonymous() -> usize {
    ANON_SEQ.with(|sequence| {
        let current = sequence.get();
        sequence.set(current + 1);
        current
    })
}

/// One entry of the ambient hook scope stack.
///
/// `#[doc(hidden)]` cross-crate plumbing for `riode-dsl` (FLIP hooks allocate hook
/// state through these); not part of the app-facing API.
#[doc(hidden)]
pub struct HookScope {
    pub(crate) inner: Rc<RefCell<Inner>>,
    /// Identity this scope's hook state is filed under.
    pub(crate) instance: ScopeIdentity,
    /// Next hook slot to hand out. Reset per scope, so a component's hooks are numbered
    /// from zero every time its body runs.
    next_slot: Cell<usize>,
    /// Anonymous scopes opened directly inside this one, used to name nested components.
    children: Cell<usize>,
    /// Where the hook being allocated called [`next_slot`], for the diagnostic a shifted recall
    /// needs. Written by `next_slot` on the snapshot the hook holds, so a `recall_value` that
    /// follows it can compare "where this was filed" with "where it is asked for now" without
    /// every hook having to pass a location around.
    site: Cell<Option<&'static std::panic::Location<'static>>>,
    /// Call-site hook keys already claimed during this build.
    ///
    /// Reset per scope entry, so the set answers "was this key used twice in one
    /// body run" rather than accumulating across rebuilds. Ordinal hooks do not
    /// consult it; keyed hooks (`use_signal!`) panic on a second claim with the
    /// file location, turning hook-in-a-loop aliasing into a located error.
    keyed_used: RefCell<FxHashSet<&'static str>>,
    /// Whether this identity is reproducible, and so whether state filed under it can be
    /// recalled by a later build.
    ///
    ///
    /// Only a scope entered with [`Cx::enter_keyed`] is stable. An anonymous scope derives a
    /// stable identity *only* when it sits inside one, so a component nested in a keyed row
    /// is also reproducible. An anonymous scope at the top is not, which is deliberate: its
    /// identity cannot be reproduced, and pretending otherwise would make state carry over
    /// by position — exactly the bug that makes a reordered list hand each row the wrong
    /// history.
    pub(crate) stable: bool,
}

impl HookScope {
    /// Whether state filed under this scope's identity survives rebuilds.
    ///
    /// `#[doc(hidden)]` cross-crate read for `riode-dsl` hook authors; not app API.
    #[doc(hidden)]
    pub fn is_stable(&self) -> bool {
        self.stable
    }

    /// The runtime this scope allocates hook state on.
    ///
    /// `#[doc(hidden)]` cross-crate read for `riode-dsl` hook authors; not app API.
    #[doc(hidden)]
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.inner.borrow().runtime)
    }
}

/// Handle to the ambient component context.
///
/// Hooks allocate owned state here rather than reaching into the engine, so a component
/// declares its reactive state with this one argument and never touches the scheduler.
///
/// A context names a *runtime*, not an instance: every signal a body allocates lands on the
/// same graph the engine drains, which is what lets those signals drive nodes without the
/// component holding a reference to either.
#[derive(Clone)]
pub struct Cx(Rc<RefCell<Inner>>);

/// State shared by every clone of a [`Cx`].
pub(crate) struct Inner {
    pub(crate) runtime: Rc<RefCell<ReactiveRuntime>>,
    frame_signal: RefCell<Option<Signal<f64>>>,
}

impl Cx {
    /// Builds a context over a runtime.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self(Rc::new(RefCell::new(Inner {
            runtime,
            frame_signal: RefCell::new(None),
        })))
    }

    /// Runs `body` with this context installed as the ambient one.
    ///
    /// The scope is anonymous, so hook state it allocates is reachable only for as long as
    /// the body runs. Use [`Cx::enter_keyed`] where the body may be re-run and its state has
    /// to survive.
    pub fn enter<R>(&self, body: impl FnOnce() -> R) -> R {
        // Nested inside a keyed component, this component's identity is reproducible from
        // its parent's, so its hooks are too. Otherwise it gets a fresh identity and its
        // state is not carried across builds.
        let (instance, stable) = CURRENT.with(|stack| {
            let mut stack = stack.borrow_mut();
            match stack.last_mut() {
                Some(parent) if parent.stable => {
                    let n = parent.children.get();
                    parent.children.set(n + 1);
                    (parent.instance.with_position(n), true)
                }
                _ => (ScopeIdentity::anonymous(next_anonymous()), false),
            }
        });
        self.enter_scope(instance, stable, body)
    }

    /// Runs `body` in a stable child scope named by `key`, qualified by the
    /// current scope when that scope is itself stable.
    ///
    /// This is what makes a component inside a reactive child list keep its state: the list is
    /// rebuilt by re-running its builder, and without a name the rebuild allocates fresh
    /// signals and the component silently starts over. `key` must identify the *instance*,
    /// not its position — a list that reorders must key by item identity, or a component
    /// would inherit the state of whichever item took its index.
    ///
    /// The parent is deliberately ignored when it is unstable. Reactive child lists are
    /// flattened outside a component body under a fresh anonymous scope, so its identity
    /// changes on every rebuild; qualifying the key by it would hand every row a new identity
    /// each time and silently reset its hooks (FLIP included). An unstable parent promises no
    /// recall anyway, so the key alone is the strongest identity available.
    pub fn enter_keyed<R, K: ScopeKey>(&self, key: K, body: impl FnOnce() -> R) -> R {
        self.enter_keyed_scoped(key, body).1
    }

    /// [`Cx::enter_keyed`], handing back the scope the row ran in as well as its result.
    ///
    /// The caller is the keyed child list, and it needs the identity for one reason: the elements a
    /// row produced have to name the scope that owns their hooks, or a removal has no way back to
    /// the state it is removing. Stamping is the list's job because the list is what decides that
    /// those elements are *one row*.
    pub(crate) fn enter_keyed_scoped<R, K: ScopeKey>(
        &self,
        key: K,
        body: impl FnOnce() -> R,
    ) -> (ScopeIdentity, R) {
        // The key is a value, not its text: two keys that print alike are two
        // instances, and a component whose key type changes cannot silently keep
        // the other one's state.
        let key = KeyId::new(key);
        let instance = CURRENT.with(|stack| {
            let stack = stack.borrow();
            match stack.last() {
                Some(parent) if parent.stable => parent.instance.with_key(key.clone()),
                // Outside a stable body — the normal case for a list, whose rows are built when its
                // container flattens them. The container's identity is what makes the key unique,
                // and it is a retained node, so the same list rebuilding is the same owner.
                _ => match LIST_OWNER.with(|owner| owner.borrow().clone()) {
                    Some(list) => list.with_key(key),
                    None => ScopeIdentity::keyed(key),
                },
            }
        });
        let value = self.enter_scope(instance.clone(), true, body);
        (instance, value)
    }

    /// Runs `body` as a named component, combining [`Cx::enter_keyed`] stability
    /// with [`Cx::enter`] sibling disambiguation. This is what `#[component]`
    /// expands to (with `path` = `file!()::Name`).
    ///
    /// Identity rules, in order:
    /// - Under a stable parent: the parent's positional child identity, plus the
    ///   component path for diagnostics. Same-name siblings never alias, and the
    ///   identity is stable like [`Cx::enter_keyed`].
    /// - At the root (no parent): the component path alone — the component declares
    ///   its own stability, which cascades positionally to its whole subtree.
    /// - Under an *unstable* parent: path and position, unique within this build but
    ///   not recalled later (an unstable parent promises nothing).
    pub fn enter_named<R>(&self, path: &'static str, body: impl FnOnce() -> R) -> R {
        let (instance, stable) = CURRENT.with(|stack| {
            let mut stack = stack.borrow_mut();
            match stack.last_mut() {
                Some(parent) if parent.stable => {
                    let n = parent.children.get();
                    parent.children.set(n + 1);
                    (parent.instance.named_child(n, path), true)
                }
                Some(parent) => {
                    let n = parent.children.get();
                    parent.children.set(n + 1);
                    (ScopeIdentity::detached_named(path, n), false)
                }
                None => (ScopeIdentity::named(path), true),
            }
        });
        self.enter_scope(instance, stable, body)
    }

    fn enter_scope<R>(&self, instance: ScopeIdentity, stable: bool, body: impl FnOnce() -> R) -> R {
        CURRENT.with(|stack| {
            stack.borrow_mut().push(HookScope {
                inner: Rc::clone(&self.0),
                instance,
                next_slot: Cell::new(0),
                children: Cell::new(0),
                site: Cell::new(None),
                keyed_used: RefCell::new(FxHashSet::default()),
                stable,
            })
        });
        // Restoring on unwind matters: a component body that panics must not leave a stale
        // context installed, or every later hook would allocate onto the wrong runtime.
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
        CURRENT.with(|stack| {
            stack.borrow_mut().pop();
        });
        match out {
            Ok(value) => value,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    /// The ambient context, if a component body is running.
    pub fn current() -> Option<Cx> {
        CURRENT.with(|stack| {
            stack
                .borrow()
                .last()
                .map(|scope| Cx(Rc::clone(&scope.inner)))
        })
    }

    /// The ambient context, panicking outside a component body.
    ///
    /// This is what the `use_*` hooks call, so they read like the documented API while a
    /// component that prefers explicit plumbing can take a `Cx` parameter instead.
    pub fn expect_current() -> Cx {
        Cx::current().expect("hook called outside a component body; take a `Cx` argument instead")
    }

    /// The runtime every signal this body allocates lands on.
    ///
    /// The one fact a toolkit head needs for a domain that keeps its own state: the context
    /// already carries the runtime, so a head asks the ambient scope once and hands this to the
    /// domain's constructor, instead of reading a thread-local of its own.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        Rc::clone(&self.0.borrow().runtime)
    }

    /// Allocates a signal in this context.
    pub fn signal<T: Clone + 'static>(&self, initial: T) -> Signal<T> {
        Signal::new(self.0.borrow().runtime.clone(), initial)
    }

    /// Derives a memoized signal computed from other signals.
    pub fn computed<T: Clone + 'static>(&self, compute: impl Fn() -> T + 'static) -> Computed<T> {
        Computed::new(self.0.borrow().runtime.clone(), compute)
    }

    /// The window's own geometry, as one signal the engine writes on every size or density change.
    ///
    /// Created on first use and installed on the runtime, which is how the engine finds it: the
    /// engine's next `resize` writes whichever signal the runtime carries, so a view that asks late
    /// still gets the current window and every change after it.
    pub fn window_size(&self) -> Signal<Viewport> {
        let runtime = self.0.borrow().runtime.clone();
        if let Some(existing) = runtime.borrow().viewport_slot() {
            return existing;
        }
        let current = runtime.borrow().viewport();
        let out = Signal::detached(runtime.clone(), current);
        runtime.borrow_mut().set_viewport_signal(out);
        out
    }

    /// A camera this component owns, and the plane it hands to projects through it.
    ///
    /// Thin on purpose: it is a signal today, and the door is here because a camera is state an app
    /// allocates rather than a value it passes — a plane with no `camera=` owns one of these, and the
    /// chrome around it (a zoom bar, a minimap) writes the same handle. Putting the allocation behind
    /// a hook is what lets navigation, clamping and the plane's own view attach to it later without
    /// every app changing how it creates one.
    pub fn use_camera(&self, initial: Camera) -> Signal<Camera> {
        use_signal(initial)
    }

    /// Whether the window is focused, as one signal the runner writes on every activation change.
    ///
    /// Created on first use and installed on the runtime, the same way [`Cx::window_size`] is: the
    /// runner's next focus event writes whichever signal the runtime carries, so a view that asks late
    /// still gets the current answer and every change after it.
    ///
    /// Starts `true`. An app nothing tells about activation — a headless test, a compositor that does
    /// not report it — is focused as far as its own policies are concerned, and a policy that assumed
    /// otherwise would start paused.
    pub fn window_focused(&self) -> Signal<bool> {
        let runtime = self.0.borrow().runtime.clone();
        if let Some(existing) = runtime.borrow().focus_slot() {
            return existing;
        }
        let current = runtime.borrow().window_focused();
        let out = Signal::detached(runtime.clone(), current);
        runtime.borrow_mut().set_focus_signal(out);
        out
    }

    /// What the clipboard holds, as one signal the engine writes on every copy and paste.
    ///
    /// Created on first use and installed on the runtime, the same way [`Cx::window_size`] is, so a
    /// view that asks late still sees the current payload and every change after it.
    ///
    /// Starts `None`: a fresh app has copied nothing, and an empty clipboard is a state, not an
    /// error.
    pub fn clipboard(&self) -> Signal<Option<crate::input::ClipboardPayload>> {
        let runtime = self.0.borrow().runtime.clone();
        if let Some(existing) = runtime.borrow().clipboard_slot() {
            return existing;
        }
        let out = Signal::detached(runtime.clone(), None);
        runtime.borrow_mut().set_clipboard_signal(out);
        out
    }

    /// Every window the app declared, or `None` in a runtime no app booted.
    pub fn windows(&self) -> Option<Rc<crate::app::window::Windows>> {
        self.0.borrow().runtime.borrow().windows()
    }

    /// Which declared window this runtime lays out in, or `None` in a runtime no app booted.
    ///
    /// The window's own identity, published by the boot for the same reason its size is: a view asks
    /// where it is, and the answer is not derivable from anything else it can read.
    pub fn window_id(&self) -> Option<crate::app::window::WindowId> {
        self.0.borrow().runtime.borrow().window_id()
    }

    /// The set of open windows, as one signal the runner writes on every open and close.
    ///
    /// Created on first use and installed on the runtime, the same way [`Cx::window_size`] is: the
    /// runner writes whichever signal the runtime carries, so a view that asks late still sees the
    /// current set and every change after it.
    pub fn open_windows(&self) -> Signal<crate::app::window::OpenWindows> {
        let runtime = self.0.borrow().runtime.clone();
        if let Some(existing) = runtime.borrow().windows_slot() {
            return existing;
        }
        let current = runtime
            .borrow()
            .windows()
            .map_or_else(crate::app::window::OpenWindows::default, |hub| {
                crate::app::window::OpenWindows::new(hub.open_keys())
            });
        let out = Signal::detached(runtime.clone(), current);
        runtime.borrow_mut().set_windows_signal(out);
        out
    }

    /// The signal a drop zone reads: what a drag from another application is doing over the window.
    ///
    /// Created on first use and owned by the runtime, because the writer is the runner — it is the
    /// only place that hears the window's file-drop events — and the reader is a view that may not
    /// exist yet.
    pub fn file_drop(&self) -> Signal<crate::input::FileDrop> {
        let runtime = self.0.borrow().runtime.clone();
        if let Some(existing) = runtime.borrow().file_drop_slot() {
            return existing;
        }
        let out = Signal::detached(runtime.clone(), crate::input::FileDrop::empty());
        runtime.borrow_mut().set_file_drop_signal(out);
        out
    }

    /// Signal holding monotonic seconds, advanced once per frame and shared per app.
    pub fn frame_clock(&self) -> Signal<f64> {
        if let Some(existing) = *self.0.borrow().frame_signal.borrow() {
            return existing;
        }
        let runtime = self.0.borrow().runtime.clone();
        let out = Signal::new(runtime.clone(), 0.0f64);
        runtime
            .borrow_mut()
            .register_ticker(Box::new(FrameClock { out, elapsed: 0.0 }));
        *self.0.borrow().frame_signal.borrow_mut() = Some(out);
        out
    }

    /// Runs `action` every `seconds`, starting after one full interval.
    pub fn interval(&self, seconds: f32, action: impl Fn() + 'static) {
        self.register_timer(seconds, action, true);
    }

    /// Runs `action` once after `seconds`.
    pub fn timeout(&self, seconds: f32, action: impl Fn() + 'static) {
        self.register_timer(seconds, action, false);
    }

    fn register_timer(&self, seconds: f32, action: impl Fn() + 'static, repeating: bool) {
        let ticker = Timer {
            period: seconds.max(f32::EPSILON),
            elapsed: 0.0,
            action: Rc::new(action),
            repeating,
        };
        self.0
            .borrow()
            .runtime
            .borrow_mut()
            .register_ticker(Box::new(ticker));
    }

    /// Signal alternating between `false` and `true` every `seconds`.
    pub fn interval_toggle(&self, seconds: f32) -> Signal<bool> {
        let out = self.signal(false);
        let handle = out;
        self.interval(seconds, move || {
            let next = !handle();
            handle.set(next);
        });
        out
    }

    /// Starts a self-driving playback, returning its value and a control handle.
    pub fn playback(
        &self,
        transition: Transition,
        from: f32,
        to: f32,
    ) -> (Signal<f32>, ControllerHandle) {
        let runtime = self.0.borrow().runtime.clone();
        transition.playback_on(&runtime, from, to)
    }
}

/// The innermost ambient scope, or `None` outside a component body.
#[doc(hidden)]
pub fn current_scope() -> Option<HookScope> {
    CURRENT.with(|stack| {
        stack.borrow().last().map(|scope| HookScope {
            inner: Rc::clone(&scope.inner),
            instance: scope.instance.clone(),
            next_slot: Cell::new(scope.next_slot.get()),
            children: Cell::new(scope.children.get()),
            site: Cell::new(scope.site.get()),
            keyed_used: RefCell::new(FxHashSet::default()),
            stable: scope.stable,
        })
    })
}

#[doc(hidden)]
pub fn no_scope() -> ! {
    panic!("hook called outside a component body; take a `Cx` argument instead")
}

/// Allocates the next hook slot for the ambient scope.
///
/// The returned slot index is how a rebuild finds the state it allocated last time.
///
/// This advances the counter on the live scope sitting on the stack — not on the snapshot
/// `current_scope` hands out. Bumping the snapshot would increment a throwaway copy, handing
/// every hook in a body slot 0: values filed by different hooks would collide, recall would
/// miss by type on every rebuild, and each rebuild would allocate fresh state (a FLIP that
/// teleports, a counter that resets, a ticker registry that grows without bound).
#[doc(hidden)]
#[track_caller]
pub fn next_slot(scope: &HookScope) -> usize {
    // The hook implementation's own allocation site: each hook allocates in exactly one place, so
    // the location identifies the *kind* of hook a slot holds, which is what a shifted recall
    // needs to name. Recorded on the snapshot the hook holds, so the `recall_value` that follows
    // reads it without a second argument.
    scope.site.set(Some(std::panic::Location::caller()));
    CURRENT.with(|stack| {
        let stack = stack.borrow();
        match stack.last() {
            Some(live) => {
                debug_assert_eq!(
                    live.instance, scope.instance,
                    "the ambient scope changed between current_scope and next_slot"
                );
                let slot = live.next_slot.get();
                live.next_slot.set(slot + 1);
                slot
            }
            None => {
                // No live scope (body already returned); fall back to the snapshot so the
                // call still yields a deterministic slot rather than panicking.
                let slot = scope.next_slot.get();
                scope.next_slot.set(slot + 1);
                slot
            }
        }
    })
}

/// Returns the signal this instance already allocated at `slot`, if the type still matches.
///
/// The type check is what makes a changed hook signature visible at the first rebuild instead of
/// handing back a signal of the wrong shape and failing somewhere unrelated; a miss reports once
/// and re-allocates (see the body).
fn recall<T: Clone + 'static>(scope: &HookScope, slot: usize) -> Option<Signal<T>> {
    recall_value(scope, slot)
}

fn remember<T: Clone + 'static>(scope: &HookScope, slot: usize, signal: &Signal<T>) {
    remember_value(scope, slot, signal);
}

/// Returns whatever this instance filed at `slot`, if the type still matches.
///
/// Not restricted to signals: a hook's state does not have to be one. A transition hook files
/// the cell that owns its spring and its ticker, and a FLIP hook files a handle plus the
/// position it last saw, because those are the things that have to survive a rebuild.
///
/// The type check is what makes a changed hook signature visible at the first rebuild instead of
/// handing back a signal of the wrong shape and failing somewhere unrelated.
#[doc(hidden)]
pub fn recall_value<T: Clone + 'static>(scope: &HookScope, slot: usize) -> Option<T> {
    let runtime = Rc::clone(&scope.inner.borrow().runtime);
    let borrow = runtime.borrow();
    let states = borrow.hook_states.get(&scope.instance)?;
    let stored = states.get(slot)?.as_ref()?;
    let site = scope.site.get();
    if stored.get::<T>().is_none() {
        // The slot holds a different kind of hook. Neither alternative is free: handing back the
        // stored value is impossible (wrong type), and panicking takes the whole component down —
        // the engine catches it, so the author's window keeps running with a blank node in place of
        // a component that could have kept rendering. So this degrades: the slot is reported once,
        // `None` re-allocates, and the hook starts over at this build. `remember_value` overwrites
        // the slot on the way out, so the *next* build recalls the new kind and the report is
        // written once rather than every frame.
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Hook,
            "hook",
            stored.mismatch_report(&scope.instance, slot, std::any::type_name::<T>(), site),
        );
        return None;
    }
    if stored.shifted_from(site) {
        // Same type, different place. The value may well be the right one — an appended hook keeps
        // its own slot — so this is filed rather than raised: the cost of being wrong is state from
        // a neighbour, and a report names both sites instead of taking the window down over it.
        let (filed, wanted) = stored.sites(site);
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Hook,
            "hook",
            format!(
                "hook #{slot} of component `{}` was filed at {filed} and is asked for at {wanted}; \
                 a hook that moved can inherit another hook's state",
                scope.instance
            ),
        );
    }
    stored.get::<T>()
}

/// Files a value under this instance's `slot`.
#[doc(hidden)]
pub fn remember_value<T: Clone + 'static>(scope: &HookScope, slot: usize, value: &T) {
    let runtime = Rc::clone(&scope.inner.borrow().runtime);
    let entry = super::slot::SlotEntry::new(
        Rc::new(value.clone()) as Rc<dyn Any>,
        std::any::type_name::<T>(),
        scope.site.get(),
    );
    let mut borrow = runtime.borrow_mut();
    let states = borrow
        .hook_states
        .entry(scope.instance.clone())
        .or_default();
    if states.len() <= slot {
        states.resize_with(slot + 1, || None);
    }
    states[slot] = Some(entry);
}

/// Drops the hook state of a keyed row that left the tree, and everything nested inside it.
///
/// React semantics: a keyed item that unmounts takes its state with it; re-adding it mounts
/// a fresh instance rather than resurrecting the old one. State that should survive a round
/// trip out of the list belongs in props, not in the component's own hook memory.
///
/// Dropping the slot is also what disarms the row's effects: an effect cell owns its
/// `Effect`, so losing the last `Rc` runs the cell's teardown and disposes the subscriber.
/// The cells are therefore collected first and dropped *after* the runtime borrow is
/// released — a teardown may read or write signals, and `Effect::drop` disposes through this
/// same runtime.
///
/// `root` is the `enter_keyed` scope identity. Structural identity makes the match exactly
/// "root or descendant": a row keyed `"a"` can never sweep a sibling keyed `"ab"`.
pub(crate) fn drop_instance_subtree_state(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    root: &ScopeIdentity,
) {
    let (removed, keyed, callbacks) = {
        let mut rt = runtime.borrow_mut();
        // Both registries, because an instance may have filed only keyed state: a component whose
        // hooks are all keyed has no `hook_states` entry at all, and discovering scopes through the
        // ordinal table alone left its slots behind — a remount then recalled state from an instance
        // that had already been unmounted.
        let doomed: Vec<ScopeIdentity> = rt
            .hook_states
            .keys()
            .chain(rt.keyed_hook_states.keys())
            .filter(|key| key.is_descendant_of(root))
            .cloned()
            .collect::<FxHashSet<ScopeIdentity>>()
            .into_iter()
            .collect();
        let mut taken = Vec::with_capacity(doomed.len());
        let mut keyed: Vec<crate::reactive::runtime::KeyedSlot> =
            Vec::with_capacity(doomed.len());
        for key in doomed {
            if let Some(states) = rt.hook_states.remove(&key) {
                taken.push(states);
            }
            // Taken, not left to drop with the `remove`: a keyed slot owns a cell exactly as an
            // ordinal one does, and dropping it here ran its teardown under this borrow.
            if let Some(slots) = rt.keyed_hook_states.remove(&key) {
                keyed.extend(slots.into_values());
            }
        }
        // The two registries a hook can file into that are *not* hook state, and the reason a
        // component's death has to reach them: a FLIP cell owns a post-layout callback and a
        // keepalive ticker, and both outlive the hook table because they are what keeps running.
        // A repeating timer is the same shape. Retiring them here — rather than leaving the
        // callback to notice its box is gone — is what makes the disposal total.
        let callbacks = rt.retire_post_layout(root);
        rt.retire_tickers(root);
        (taken, keyed, callbacks)
    };
    // Outside the borrow: each dropped cell runs its teardown, and its `Effect` disposes
    // itself through the runtime. The callbacks are dropped with them and for the same reason.
    drop(removed);
    drop(keyed);
    drop(callbacks);
}

/// Publishes elapsed seconds into a signal once per frame.
struct FrameClock {
    out: Signal<f64>,
    elapsed: f64,
}

impl Ticker for FrameClock {
    fn advance(&mut self, dt: f32) -> bool {
        self.elapsed += dt.max(0.0) as f64;
        self.out.set_if_changed(self.elapsed);
        true
    }
}

/// Fires an action on a fixed period.
struct Timer {
    period: f32,
    elapsed: f32,
    action: Rc<dyn Fn()>,
    repeating: bool,
}

impl Ticker for Timer {
    fn advance(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        if self.elapsed < self.period {
            return true;
        }
        // Subtract rather than clear, so a long frame does not lose accumulated periods.
        self.elapsed -= self.period;
        (self.action)();
        self.repeating
    }

    fn is_active(&self) -> bool {
        self.repeating || self.elapsed < self.period
    }

    fn trace_name(&self) -> &'static str {
        if self.repeating {
            "use_interval"
        } else {
            "use_timeout"
        }
    }
}

/// A clipboard handle: `clip.write("…")` copies text the way `Ctrl+C` would,
/// `clip.write_image(bytes)` copies a picture, `clip.write_files(paths)` copies a file selection, and
/// `clip.read()` is what is there now.
///
/// The write is queued, not immediate: the router owns the clipboard and syncs it to the OS after
/// each frame, and a view cannot borrow either. Queuing keeps that ownership where it is while
/// making the one thing a view needs — "copy this" — a method call.
///
/// Reading is a signal rather than a getter because a paste arrives from outside the view: pressing
/// `Ctrl+V` over a picture readies a payload the app draws, and the app has to hear about it.
#[derive(Clone)]
pub struct Clipboard {
    runtime: Rc<RefCell<ReactiveRuntime>>,
    read: Signal<Option<crate::input::ClipboardPayload>>,
}

impl Clipboard {
    /// Queues `text` for the system clipboard.
    pub fn write(&self, text: impl Into<String>) {
        self.runtime
            .borrow_mut()
            .write_clipboard(crate::input::ClipboardPayload::Text(text.into()));
    }

    /// Queues a picture for the system clipboard.
    ///
    /// The image is in the scene's own convention — premultiplied RGBA8 — and is converted on the
    /// way out; nothing here needs to know what the platform prefers.
    pub fn write_image(&self, image: crate::scene::image::ImageSource) {
        self.runtime
            .borrow_mut()
            .write_clipboard(crate::input::ClipboardPayload::Image(image));
    }

    /// Queues a file selection for the system clipboard.
    ///
    /// This is the file manager's copy: the platform hands other applications the paths, not the
    /// bytes, so a paste in another app is a paste of *references*. An empty list is ignored — it
    /// would clear a real selection.
    pub fn write_files(&self, paths: Vec<std::path::PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.runtime
            .borrow_mut()
            .write_clipboard(crate::input::ClipboardPayload::Files(paths));
    }

    /// Queues rich text: the markup a word processor pastes, and the plain rendering everything
    /// else gets.
    ///
    /// Both are required, and that is the whole contract. A rich copy that named only its markup
    /// would paste as nothing into a text field, and one that named only its plain rendering would
    /// not be rich at all — so the two travel together and no call site has to remember the second.
    pub fn write_html(&self, html: impl Into<String>, plain: impl Into<String>) {
        self.runtime
            .borrow_mut()
            .write_clipboard(crate::input::ClipboardPayload::Html {
                html: html.into(),
                plain: plain.into(),
            });
    }

    /// What the clipboard holds, as a signal: updated by a copy, and by a paste from another app.
    pub fn read(&self) -> Signal<Option<crate::input::ClipboardPayload>> {
        self.read
    }
}

/// The clipboard, for a copy button that has no selection to copy, and for reading a pasted picture.
pub fn use_clipboard() -> Clipboard {
    let cx = Cx::expect_current();
    let runtime = Rc::clone(&cx.0.borrow().runtime);
    let read = cx.clipboard();
    Clipboard { runtime, read }
}

/// A drag this view starts, carrying a payload out of the window.
///
/// The other half of [`use_file_drop`]: that one is what another application drags *in*, this is what
/// the app drags *out*. Both are one gesture seen from two sides, and neither implies the other — a
/// drop area needs no drag source, and a draggable row needs no drop zone.
///
/// ```ignore
/// let drag = use_drag_out();
/// let files: Vec<PathBuf> = selection.iter().cloned().collect();
/// // inside the handler for the press that begins the gesture
/// <g on:press={move |_| { drag.files(files.clone()); }}>"Drag me"</g>
/// ```
///
/// It is a *request*, not a running drag: the payload is queued and the platform starts the drag at
/// the press that asked for it, because only the platform holds the pointer serial a drag begins
/// with. So the call belongs in the handler of the press or the release that begins the gesture — not
/// in an effect, not on the frame after.
///
/// Backends differ, and the difference is honest: a Wayland layer surface serves the drag itself
/// (`wl_data_device.start_drag`), and the winit window backend cannot start one at all — `winit`
/// exposes no drag source. There, the request is reported and dropped, which is why the app-facing
/// shape is a request the host may refuse rather than a call that claims success.
pub fn use_drag_out() -> DragOut {
    DragOut {
        runtime: Cx::expect_current().runtime(),
    }
}

/// The handle [`use_drag_out`] hands out: one method per payload a drag can carry.
#[derive(Clone)]
pub struct DragOut {
    runtime: Rc<RefCell<ReactiveRuntime>>,
}

impl DragOut {
    /// Drags `paths` out of the window, as a file selection.
    ///
    /// An empty list queues nothing: a drag that carries no files would still take over the pointer
    /// and then drop nothing, which reads as a broken app.
    pub fn files(&self, paths: impl IntoIterator<Item = std::path::PathBuf>) {
        let paths: Vec<std::path::PathBuf> = paths.into_iter().collect();
        if paths.is_empty() {
            return;
        }
        self.runtime
            .borrow_mut()
            .write_drag_out(crate::input::DragPayload::Files(paths));
    }

    /// Drags `text` out of the window, as UTF-8.
    pub fn text(&self, text: impl Into<String>) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.runtime
            .borrow_mut()
            .write_drag_out(crate::input::DragPayload::Text(text));
    }
}

/// What a drag from another file-carrying application is doing over this window.
///
/// The desktop hands a window *incoming* drags only: a file manager starts the gesture, the
/// compositor notices the pointer entered with data, and this signal says so. There is no outgoing
/// half — a drag that leaves your window needs a drag source the window backend does not expose.
///
/// ```ignore
/// let drop = use_file_drop();
/// let highlighted = drop.map(|state| state.is_hovering());
/// use_effect(move || {
///     if let Some(path) = drop().dropped().first() {
///         open(path.clone());
///     }
/// });
/// ```
///
/// Read it in an effect rather than in the view body: a body runs once per mount, so a drop that
/// arrives later would never be handled there. `is_hovering()` is the exception — it is state, and a
/// view that maps it repaints the highlight.
pub fn use_file_drop() -> Signal<crate::input::FileDrop> {
    Cx::expect_current().file_drop()
}

/// The app's windows: ask for one by key, and read which are on screen.
///
/// One window per process used to be a fact, so a settings pane, an about box or a detached tool
/// window had nowhere to go. Now the app declares them and a view asks for one:
///
/// ```ignore
/// App::config()
///     .title("Aurora")
///     .size(800, 600)
///     .window("settings", WindowOptions::new("Settings", 480, 360), || Settings())
///     .run(|| Page());
///
/// // …and inside `Page`, however deep:
/// let windows = use_window();
/// let open = windows.is_open("settings");     // reactive: repaints when it opens
/// let show = move |_| { windows.show("settings"); };
/// ```
///
/// `show` and `hide` *queue* a request — a view cannot open a native surface, the event loop owns
/// the only thing that can — so the answer they return is about the key, not the window.
/// `is_open` is the fact to read, and it is a signal: reading it in a body subscribes that view.
///
/// Windows are opened lazily: a declared window costs nothing until it is asked for, and its state
/// is dropped when it closes, so reopening rebuilds it from scratch.
///
/// A key nobody declared is reported and does nothing: an app that asks for `"settigns"` finds out,
/// rather than getting a silent no-op.
pub fn use_window() -> crate::app::window::WindowHandle {
    let cx = Cx::expect_current();
    let windows = cx.windows().unwrap_or_else(|| {
        tracing::warn!("riode: use_window() in a runtime no app booted; no window is declared");
        thread_local! {
            static NONE: Rc<crate::app::window::Windows> =
                Rc::new(crate::app::window::Windows::new());
        }
        NONE.with(Rc::clone)
    });
    crate::app::window::WindowHandle::new(windows, cx.open_windows(), cx.window_id())
}

/// The window's geometry: logical size, device-pixel ratio, and the band the platform reserves.
///
/// One signal rather than four hooks, because the four are read at the same moment and from the
/// same fact — and because a responsive decision that read two of them from two signals could see
/// the pair torn between two frames.
pub fn use_window_size() -> Signal<Viewport> {
    Cx::expect_current().window_size()
}

/// A camera this component owns — the state a plane projects through.
///
/// The value is plain: `Camera` is two numbers, so sharing, saving and interpolating it need no
/// machinery. The door exists because a camera is *state* an app allocates rather than a value it
/// passes, and because navigation, clamping and the plane's own resolved view will attach to that
/// allocation later without every app changing how it creates one.
pub fn use_camera(initial: Camera) -> Signal<Camera> {
    Cx::expect_current().use_camera(initial)
}

/// Whether the window is focused, as a signal — `true` again on the frame the user comes back.
///
/// This is the *window's* focus, not a widget's: a text field's focus is `use_focus` and has nothing to
/// do with whether the app is in front. It is what a "refetch when I come back" policy reads, and what
/// an animation pauses on.
pub fn use_window_focused() -> Signal<bool> {
    Cx::expect_current().window_focused()
}

/// Signal of monotonic seconds, driven by the frame clock.
pub fn use_frame_clock() -> Signal<f64> {
    Cx::expect_current().frame_clock()
}

/// Signal counting frames, one step each.
///
/// The frame clock is *continuous*: a step derived from it moves at its declared rate whatever the
/// frame rate is, so on a fast window most frames land inside no step at all and do nothing. A step
/// counter is the discrete driver a frame-stepped workload needs — a sweep, a simulation, a typing
/// probe — where the thing being measured is per-frame work rather than work per second.
///
/// The tick is [`use_interval`] at the shortest period the timer will take, so this inherits its one
/// condition: register it in a component that builds once, or every build registers another ticker.
pub fn use_frame_steps() -> Signal<u64> {
    let cx = Cx::expect_current();
    let steps = cx.signal(0u64);
    let handle = steps;
    cx.interval(0.0, move || handle.update(|count| *count = count.wrapping_add(1)));
    steps
}

/// Signal alternating every `seconds`.
pub fn use_interval_toggle(seconds: f32) -> Signal<bool> {
    Cx::expect_current().interval_toggle(seconds)
}

/// Runs `action` every `seconds`.
pub fn use_interval(seconds: f32, action: impl Fn() + 'static) {
    Cx::expect_current().interval(seconds, action);
}

/// Runs `action` once after `seconds`.
pub fn use_timeout(seconds: f32, action: impl Fn() + 'static) {
    Cx::expect_current().timeout(seconds, action);
}

/// Allocates a signal in the ambient component context, recalled by call order (ordinal).
///
/// This is the *internal fast path*: the hook is identified as "the Nth hook that ran", so a
/// build that skips or reorders hooks shifts every later slot and hands each one the wrong
/// state. **Prefer [`use_signal!`](crate::use_signal)** for anything that can reorder, sit
/// behind a conditional, or follow an early return — that is the default recommendation.
/// Reach for ordinal `use_signal` only when the hook's position is fixed for the
/// component's whole life (top of the body, unconditional).
///
/// Inside a scope entered with [`Cx::enter_keyed`], the second call in the same component
/// returns the same signal as the first call did on the previous build, so the component's
/// state survives being rebuilt. `initial` is only used the first time.
#[track_caller]
pub fn use_signal<T: Clone + 'static>(initial: T) -> Signal<T> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    // Recalling from an unreproducible identity could only ever hit by coincidence, and when
    // it did it would hand a component someone else's state.
    if scope.stable {
        if let Some(existing) = recall::<T>(&scope, slot) {
            return existing;
        }
    }
    let out = Signal::new(Rc::clone(&scope.inner.borrow().runtime), initial);
    if scope.stable {
        remember(&scope, slot, &out);
    }
    out
}

/// Allocates a signal keyed by call-site identity rather than call order — the **default**
/// recommendation for any hook that can reorder, sit behind a conditional, or follow an
/// early return.
///
/// Unlike ordinal [`use_signal`], which recalls by "the Nth hook that ran", this recalls by
/// `key` — so a hook inside a conditional or after an early return keeps its state even on
/// builds where an earlier hook is skipped. Prefer the [`use_signal!`](crate::use_signal)
/// macro, which namespaces the key with `file!()` so you write only the name.
///
/// Stability still requires a reproducible scope ([`Cx::enter_keyed`]), exactly like
/// ordinal hooks. A changed type on an existing key resets that hook's state and reports it
/// once, rather than taking the component down.
#[track_caller]
pub fn use_signal_keyed<T: Clone + 'static>(key: &'static str, initial: T) -> Signal<T> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let claimed = claim_key(&scope, key);
    // Recalling from an unreproducible identity could only ever hit by coincidence,
    // and when it did it would hand a component someone else's state.
    if scope.stable && claimed {
        if let Some(existing) = recall_keyed::<Signal<T>>(&scope, key) {
            return existing;
        }
    }
    let out = Signal::new(Rc::clone(&scope.inner.borrow().runtime), initial);
    if scope.stable && claimed {
        remember_keyed(&scope, key, &out);
    }
    out
}

/// Claims a call-site key for this build, returning whether the caller owns a slot under it.
///
/// A keyed hook used twice in one body run — a copy-paste collision, or a hook in a loop where
/// every iteration shares the call site — would otherwise alias one slot across two owners. The
/// second claim reports once and is then *unstable*: it allocates fresh state each build instead of
/// aliasing the first claim's. Losing state every build is the honest failure (it is what the hook
/// asked for: one slot, two callers), and it keeps the window up; the alternative that reads
/// better, giving the second claim its own slot, would need an identity the call site does not
/// have — which is precisely what a keyed list supplies.
#[track_caller]
fn claim_key(scope: &HookScope, key: &'static str) -> bool {
    let site = std::panic::Location::caller();
    CURRENT.with(|stack| {
        let stack = stack.borrow();
        // The snapshot `current_scope` hands out carries a throwaway set; the claim
        // has to land on the live scope or the second claim would never see the first.
        let target = match stack.last() {
            Some(live) => {
                debug_assert_eq!(
                    live.instance, scope.instance,
                    "the ambient scope changed between current_scope and claim_key"
                );
                &live.keyed_used
            }
            // No live scope (body already returned); record on the snapshot so the
            // call still has deterministic behavior.
            None => &scope.keyed_used,
        };
        if target.borrow_mut().insert(key) {
            return true;
        }
        crate::runtime::incident::note(
            crate::runtime::incident::IncidentKind::Hook,
            "hook",
            duplicate_key_report(scope, key, site),
        );
        false
    })
}

/// The report a second claim of one key earns: the key, the component instance, both sites and
/// the two remedies (a rename, or a keyed list, which gives each row its own instance).
fn duplicate_key_report(
    scope: &HookScope,
    key: &'static str,
    site: &'static std::panic::Location<'static>,
) -> String {
    format!(
        "duplicate hook key `{key}` in one build of component `{}`, claimed again at {}:{}; \
         a keyed hook is one slot per component, so call it once per build — rename one, or put \
         repeatable behaviour in a keyed list, where each row is its own instance. The second \
         claim allocates fresh state on every build instead of sharing the first one's",
        scope.instance,
        site.file(),
        site.line()
    )
}

/// Returns the signal this instance filed under `key`, if the type still matches.
///
/// A type mismatch is a changed hook signature: the slot is reported once and the hook
/// re-allocates, so the component keeps rendering with that one hook's state reset instead of
/// disappearing behind a caught panic. `remember_keyed` overwrites the slot, so the next build
/// recalls the new type.
fn recall_keyed<T: Clone + 'static>(scope: &HookScope, key: &'static str) -> Option<T> {
    use crate::reactive::runtime::KeyedSlot;
    let runtime = Rc::clone(&scope.inner.borrow().runtime);
    let borrow = runtime.borrow();
    let slots = borrow.keyed_hook_states.get(&scope.instance)?;
    let slot: &KeyedSlot = slots.get(key)?;
    match slot.value.downcast_ref::<T>() {
        Some(value) => Some(value.clone()),
        None => {
            crate::runtime::incident::note(
                crate::runtime::incident::IncidentKind::Hook,
                "hook",
                format!(
                    "use_signal!: hook `{key}` of component `{}` changed type (was {}, now {}); \
                     its state is reset rather than reused — update the hook or rename the key",
                    scope.instance,
                    slot.type_name,
                    std::any::type_name::<T>(),
                ),
            );
            None
        }
    }
}

/// Files a value under this instance's call-site `key`.
fn remember_keyed<T: Clone + 'static>(scope: &HookScope, key: &'static str, value: &T) {
    use crate::reactive::runtime::KeyedSlot;
    let runtime = Rc::clone(&scope.inner.borrow().runtime);
    let mut borrow = runtime.borrow_mut();
    let slots = borrow
        .keyed_hook_states
        .entry(scope.instance.clone())
        .or_default();
    slots.insert(
        key,
        KeyedSlot {
            value: Rc::new(value.clone()) as Rc<dyn Any>,
            type_name: std::any::type_name::<T>(),
        },
    );
}

/// Allocates a signal with call-site identity — the **default** way to hold component state.
///
/// The key must be an explicit literal namespaced by file — stable across
/// moves, unlike the removed `file!():line!()` derivation, which silently
/// reset the hook's state every time the line shifted. Reach for this over
/// ordinal [`use_signal`] whenever the hook can sit inside a conditional, follow
/// an early return, or live in a list that reorders — builds that skip an earlier
/// hook still recall correctly. Ordinal [`use_signal`] is the fast path for a
/// hook whose position is fixed for the component's whole life.
///
/// The key must be unique per component build: a hook in a loop shares its
/// call site across iterations and panics naming the key, as does a pasted
/// duplicate. Use keyed lists for repeated hooks.
#[macro_export]
macro_rules! use_signal {
    ($key:literal, $init:expr) => {
        $crate::reactive::use_signal_keyed(concat!(file!(), "#", $key), $init)
    };
}

/// The body of [`Transition::bind`](crate::anim::Transition::bind) — a transition whose
/// animated value survives being rebuilt.
///
/// [`Transition::drive`](crate::anim::Transition::drive) seeds its output at the target's
/// current value. That is right for a
/// one-shot and wrong for a row in a reactive list: the list re-runs its builder whenever its
/// order changes, so a plain `on` hands the rebuilt row a brand-new spring already sitting on its
/// new slot. `animated - current` is then zero on the frame the move lands, and an animation that
/// looks like it should be a FLIP is a teleport instead.
///
/// This recalls the cell the component used last time, so the row keeps its position *and* its
/// velocity across the rebuild and simply retargets. The source is swapped every build, because
/// the derived handed in is itself a new object each time.
///
/// Outside a keyed scope there is nothing to recall, so this behaves exactly like `drive`
/// rather than panicking — an anonymous component's state was never going to survive anyway.
pub(crate) fn bind_transition(
    transition: Transition,
    target: impl Readable<f32> + 'static,
) -> Signal<f32> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);

    if scope.stable {
        if let Some(cell) = recall_value::<Rc<TransitionCell>>(&scope, slot) {
            let reader: Rc<dyn Readable<f32>> =
                Rc::from(Box::new(target) as Box<dyn Readable<f32>>);
            cell.retarget_source(reader);
            return cell.out();
        }
    }

    let cell = transition.cell(target);
    // Attached once per hook slot, for the life of the component. A ticker registered per
    // rebuild would never be retired — `advance` returns true unconditionally, since the target
    // may move again at any time — so the registry would grow on every list change.
    cell.out()
        .attach(Box::new(TransitionTicker(Rc::clone(&cell))));
    if scope.stable {
        remember_value(&scope, slot, &cell);
    }
    cell.out()
}

/// Drives one recalled transition once per frame.
struct TransitionTicker(Rc<TransitionCell>);

impl Ticker for TransitionTicker {
    fn advance(&mut self, dt: f32) -> bool {
        self.0.advance(dt);
        true
    }

    fn is_active(&self) -> bool {
        !self.0.settled()
    }
}

/// What an effect body returns: a one-shot that undoes its run.
pub type Teardown = Box<dyn FnOnce()>;

/// Hook state for [`use_effect`]: the body, the teardown of the run in flight, and the
/// [`Effect`] that drives it.
///
/// The cell — not a local — owns the `Effect`, for the same reason `use_flip` stores its
/// effect in a cell: an effect held only for the duration of the hook call disposes itself
/// on drop, subscribing for exactly one build and never firing again. A `Rc` so
/// `recall_value`/`remember_value` can share it across rebuilds.
struct EffectCell {
    body: Box<dyn FnMut() -> Teardown>,
    teardown: Option<Teardown>,
    effect: Option<Effect>,
}

impl Drop for EffectCell {
    fn drop(&mut self) {
        // Runs before the fields below, so teardown fires before `Effect::drop` disposes the
        // subscriber. This *is* the unmount path: a keyed row leaving the tree has its hook
        // state dropped (`drop_instance_subtree_state`), the last `Rc` to this cell goes, and
        // the pending teardown runs here.
        if let Some(t) = self.teardown.take() {
            t();
        }
    }
}

/// Subscribes `cell`'s body to the reactive drain, replacing whatever effect it already held.
///
/// The stored action holds only a `Weak` back to the cell — a strong one would be
/// `cell → effect → action → cell`, an uncollectable cycle that leaks every effect on every
/// rebuild.
///
/// The action runs the *previous* teardown before the next body run, so a rebuild that
/// re-arms the effect does explicit cleanup + setup rather than piling a second registration
/// on top of the first. `Effect::new` runs this action once at creation, which is what arms
/// the mount/rebuild run.
fn arm_effect(cell: &Rc<RefCell<EffectCell>>, scope: &HookScope, slot: usize) {
    let weak = Rc::downgrade(cell);
    let owner = scope.instance.to_string();
    let fresh = Effect::new(scope.runtime(), move || {
        let Some(cell) = weak.upgrade() else {
            return;
        };
        let label = format!("hook:use_effect:{owner}:slot={slot}");
        let _span = crate::runtime::frame_profile::enabled()
            .then(|| tracing::info_span!("hook", bench_label = label.as_str()).entered());
        let mut c = cell.borrow_mut();
        if let Some(t) = c.teardown.take() {
            t();
        }
        let td = (c.body)();
        c.teardown = Some(td);
    });
    // Replaced rather than asserted absent, exactly as `use_flip::set_effect` does it: a
    // rebuild recalls the same cell and hands it a fresh effect, and the old one must be
    // disposed rather than left subscribed.
    if let Some(mut previous) = cell.borrow_mut().effect.take() {
        previous.dispose();
    }
    cell.borrow_mut().effect = Some(fresh);
}

/// Runs `body` on mount and whenever its tracked reads change, and owns the teardown of each
/// run.
///
/// `body` returns a one-shot that undoes it. That teardown runs before the *next* run of
/// `body` (so a rebuild does explicit cleanup + setup instead of overwriting), and once more
/// when the component unmounts: a keyed row leaving a list has its hook state dropped, the
/// cell falls out, and the pending teardown fires. React semantics throughout — unmount
/// destroys state, re-adding the same key mounts a fresh instance.
///
/// What it absorbs is the "insert into the registry on rebuild" half of the `motion_reorder`
/// mirror-signal hack: registration and its unregister ride the same teardown, so a rebuilt
/// row re-registers exactly once instead of stacking a new callback per rebuild (24 drags
/// took that list from 10 entries to 50), and a removed row takes its callback with it.
///
/// ```ignore
/// use_effect(move || {
///     let id = register_post_layout(mirror);
///     move || unregister(id)
/// });
/// ```
///
/// A body that has nothing to undo returns a no-op: `move || {}`.
///
/// The effect re-runs on every rebuild of a *stable* scope — that is how a body that began
/// reading a different signal re-subscribes to it, since read tracking happens when the
/// effect runs. (In an anonymous scope there is nothing to recall, so state is not filed and
/// the effect lives only for the duration of the call; put effects in a `#[component]` or a
/// keyed scope.)
#[track_caller]
pub fn use_effect<T, F>(mut body: F)
where
    F: FnMut() -> T + 'static,
    T: FnOnce() + 'static,
{
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);

    let fresh: Box<dyn FnMut() -> Teardown> = Box::new(move || Box::new(body()) as Teardown);

    match scope
        .is_stable()
        .then(|| recall_value::<Rc<RefCell<EffectCell>>>(&scope, slot))
        .flatten()
    {
        Some(cell) => {
            // Swap the body only; `arm_effect` below runs it (after the old teardown) by
            // way of `Effect::new`'s one-time action.
            cell.borrow_mut().body = fresh;
            arm_effect(&cell, &scope, slot);
        }
        None => {
            let cell = Rc::new(RefCell::new(EffectCell {
                body: fresh,
                teardown: None,
                effect: None,
            }));
            arm_effect(&cell, &scope, slot);
            if scope.is_stable() {
                remember_value(&scope, slot, &cell);
            }
        }
    }
}

/// Runs `work` on a worker thread and exposes its result as [`AsyncValue`].
///
/// `work` must be `Send + 'static` and must not touch signals or tree state. The
/// result is applied on the UI thread when [`crate::reactive::pump_tasks`] runs,
/// then written into the returned signal. Re-running the owning component
/// cancels the previous task and starts the new one; unmount cancels it.
///
/// ```ignore
/// let user = use_async(move || fetch_user(id));
/// match user() {
///     AsyncValue::Loading => view! { <Spinner /> },
///     AsyncValue::Ready(user) => view! { <Profile user=user /> },
///     AsyncValue::Failed(error) => view! { <Error message=error /> },
/// }
/// ```
pub fn use_async<T, F>(work: F) -> Signal<crate::reactive::task::AsyncValue<T>>
where
    T: Clone + Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let state = use_signal(crate::reactive::task::AsyncValue::Loading);
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let runtime = scope.runtime();
    let pending = Rc::new(RefCell::new(Some(work)));
    use_effect(move || {
        let Some(work) = pending.borrow_mut().take() else {
            return Box::new(|| {}) as Teardown;
        };
        let set = state;
        let handle = crate::reactive::spawn_task_with(&runtime, work, move |value| {
            set.set(crate::reactive::task::AsyncValue::Ready(value));
        });
        let slot = Rc::new(RefCell::new(Some(handle)));
        let teardown_slot = Rc::clone(&slot);
        Box::new(move || {
            if let Some(handle) = teardown_slot.borrow_mut().take() {
                handle.cancel();
            }
        }) as Teardown
    });
    state
}

/// [`use_effect`]'s post-layout slot: `frame` runs once per frame, after layout has produced
/// the boxes and before the frame is compiled.
///
/// The phase is in the name rather than smuggled in as a magic registration, because the two
/// slots have different lifetimes: the effect body runs once per mount/rebuild, `frame` runs
/// every frame until it is torn down. Registration and its unregister ride the same teardown,
/// so a rebuilt row re-registers exactly once instead of stacking a new callback per rebuild,
/// and a removed row takes its callback with it — the explicit version of the "insert into
/// the registry on rebuild" pattern this hook exists to absorb.
///
/// ```ignore
/// use_effect_post_layout(move |dt| {
///     displayed_sig.set_if_changed(displayed());
/// });
/// ```
pub fn use_effect_post_layout(frame: impl FnMut(f32) + 'static) {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let runtime = scope.runtime();
    let owner = scope.instance.to_string();
    // `frame` outlives any one registration (a rebuild makes a fresh one), so it is shared
    // rather than moved into the first callback the body hands to the registry.
    let frame = Rc::new(RefCell::new(frame));

    use_effect(move || {
        let body = Rc::clone(&frame);
        let owner = owner.clone();
        let id = runtime.borrow().register_post_layout(move |dt| {
            let label = format!("hook:use_effect_post_layout:{owner}");
            let _span = crate::runtime::frame_profile::enabled()
                .then(|| tracing::info_span!("hook", bench_label = label.as_str()).entered());
            body.borrow_mut()(dt)
        });
        let rt = Rc::clone(&runtime);
        move || {
            rt.borrow().unregister_post_layout(id);
        }
    });
}
