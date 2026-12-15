// Single responsibility: Signal handle with two-phase topological glitch-free dispatch.

use crate::reactive::ambient;
use crate::reactive::computed::Computed;
use crate::reactive::id::SignalId;
use crate::reactive::readable::Readable;
use crate::reactive::runtime::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

type SignalMarker<T> = (fn() -> T, *const ());

/// Reactive variable handle enabling tracked reads and notifications on write.
///
/// A `Copy` arena handle, not an `Rc`: the id names the slot (generationally),
/// the epoch names the runtime. Copy one freely into closures and props; there is
/// nothing to clone.
///
/// # Which runtime a handle means
///
/// Resolution is *ambient*, and the rule lives in one place:
/// [`crate::reactive::ambient`]. In short — the driven region's stack top wins,
/// the last runtime created or guarded on the thread serves access outside one,
/// and any epoch mismatch panics naming both engines rather than guessing. One
/// thread has one ambient engine; a handle under a different one is an error,
/// not a second meaning.
///
/// # A handle cannot leave its thread
///
/// `Copy` is what makes a handle usable in every closure a view builds; it is not
/// permission to move one to another thread. The ambient engine is a thread-local, so
/// there is nothing to resolve against there — and that is a fact about the type, not a
/// runtime detection:
///
/// ```compile_fail,E0277
/// fn send_to_a_worker<T: Send>(value: T) {
///     std::thread::spawn(move || drop(value));
/// }
///
/// fn misuse(handle: riode_core::reactive::Signal<u32>) {
///     send_to_a_worker(handle);
/// }
/// ```
///
/// Nor by reference, since sharing one needs `Sync`:
///
/// ```compile_fail,E0277
/// fn share<T: Sync>(value: &T) {
///     std::thread::scope(|scope| {
///         scope.spawn(move || drop(value));
///     });
/// }
///
/// fn misuse(handle: &riode_core::reactive::Signal<u32>) {
///     share(handle);
/// }
/// ```
///
/// What the type cannot say is *which* engine — a handle carries its runtime's epoch and
/// checks it at resolution, panicking with both epochs named. Spelling that in the type
/// would cost the handle its `Copy`, and with it every closure a view builds.
pub struct Signal<T: 'static> {
    id: SignalId,
    epoch: u64,
    // `fn() -> T` is `Copy` for every `T` (function pointers always are) and
    // keeps the handle covariant in `T`, so this stays `Copy` for `String`,
    // `Vec`, and friends. `*const ()` is the std marker that is neither `Send`
    // nor `Sync`, so the handle is `!Send` and `!Sync` while staying `Copy` —
    // the two are independent, and a `Copy` handle that can be *moved* to
    // another thread is a handle whose ambient engine is not there. It used to
    // be `Cell<()>`, which is `Send` but not `Sync`: a move across threads
    // compiled and failed later, at the read, which is exactly the distance
    // from the mistake that a type should close.
    //
    // `Clone`/`Copy` are implemented by hand: `derive` would add a `T: Copy`
    // bound the fields do not need, silently un-`Copy`ing `Signal<String>`.
    _marker: std::marker::PhantomData<SignalMarker<T>>,
}

impl<T: 'static> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> Copy for Signal<T> {}

impl<T: Clone + 'static> Signal<T> {
    /// Creates a new reactive signal with an initial value, outside any hook.
    ///
    /// **Not the door a view takes.** A view calls [`use_signal`](crate::reactive::hooks::use_signal),
    /// which owns the hook's ordinal slot: a signal created any other way has no slot, so it is
    /// re-created on every build and its value is lost.
    ///
    /// It exists for the code that has a runtime and no component: a toolkit head building the
    /// signals it hands to a hook, and a probe wanting a signal outside a frame. Such a signal
    /// carries its runtime's epoch, so reading it under a different engine panics with both epochs.
    #[doc(hidden)]
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>, initial: T) -> Self {
        ambient::record_creation(&runtime);
        let id = runtime.borrow_mut().create_signal(Box::new(initial));
        let epoch = runtime.borrow().epoch;
        Self {
            id,
            epoch,
            _marker: std::marker::PhantomData,
        }
    }

    /// A signal the caller owns outright: allocated without a build-generation tag.
    ///
    /// The tag exists so a rebuild can sweep the twins a re-run leaves behind. A signal that must
    /// outlive the build that made it — a departure clock, which is created by the very rebuild
    /// that removes the component — cannot carry one: the sweep would free it the moment its
    /// reader needed it. Ownership passes to the caller, who disposes it (see
    /// [`Self::try_set`] for the write a gone owner can still attempt).
    pub fn detached(runtime: Rc<RefCell<ReactiveRuntime>>, initial: T) -> Self {
        ambient::record_creation(&runtime);
        let id = runtime
            .borrow_mut()
            .create_detached_signal(Box::new(initial));
        let epoch = runtime.borrow().epoch;
        Self {
            id,
            epoch,
            _marker: std::marker::PhantomData,
        }
    }

    /// Writes `value` if the slot is still this handle's, and reports whether it landed.
    ///
    /// The write the presence step needs: a departure outlives its component's build, and a
    /// component that came back (or was replaced) may already have released the clock. A stale
    /// handle is not an incident — nobody is reading it — so this answers `false` instead of
    /// panicking the way [`Self::set`] does.
    pub fn try_set(&self, value: T) -> bool {
        let runtime = self.runtime_ref();
        if !runtime.borrow().is_live(self.id) {
            return false;
        }
        self.write_inner(&runtime, value);
        true
    }

    /// Resolves the runtime this handle names, panicking on any mismatch.
    ///
    /// One `Rc` bump per call site (not per access): callers resolve once, then
    /// borrow the runtime for the reads/writes they need.
    fn runtime_ref(&self) -> Rc<RefCell<ReactiveRuntime>> {
        ambient::resolve(self.epoch)
    }

    /// Reads the current signal value while subscribing the active observer.
    pub fn get(&self) -> T {
        let _profile_span = crate::runtime::frame_profile::signal_span(self.id, "get");
        let runtime = self.runtime_ref();
        runtime.borrow_mut().track_read(self.id);
        // Bound to a local (not the tail expression): the borrow temporary must
        // drop before `runtime` does at block end.
        let value = runtime.borrow().read_signal::<T>(self.id).clone();
        value
    }

    /// Derives a signal recomputing `f` whenever this signal changes.
    pub fn map<U: Clone + 'static>(&self, f: impl Fn(T) -> U + 'static) -> Computed<U> {
        let source = *self;
        Computed::new(self.runtime_ref(), move || f(source()))
    }

    /// Derives a value from this signal and another at once.
    ///
    /// See [`Computed::combine`]; this is the same capability from the writable side.
    pub fn combine<B2: Clone + 'static, B: Readable<B2> + Clone + 'static, U: Clone + 'static>(
        &self,
        other: B,
        f: impl Fn(T, B2) -> U + 'static,
    ) -> Computed<U> {
        // Built as a fresh derivation rather than a `map` over `self`, so both reads register as
        // dependencies and the result recomputes when *either* source changes.
        let a = *self;
        Computed::new(self.runtime_ref(), move || f(a(), other.read()))
    }

    /// Updates the signal value and dispatches two-phase invalidation notifications.
    pub fn set(&self, new_value: T) {
        self.write(new_value);
    }

    /// Updates the value while handing a physics adapter the velocity to reach it with.
    ///
    /// This is the gesture release path. A drag ends with the pointer moving at some speed,
    /// and if only the target value survives that handoff then any spring watching it starts
    /// from zero velocity and the flick visibly stops dead. Attaching the velocity to the
    /// write is what lets the value say where to go and the velocity say how fast to arrive.
    ///
    /// The hand-off is consumed by the first adapter that reads it, so it applies to this
    /// one change rather than every frame after it.
    pub fn set_with_velocity(&self, new_value: T, velocity: f32) {
        let runtime = self.runtime_ref();
        runtime.borrow_mut().set_motion_handoff(self.id, velocity);
        self.write_inner(&runtime, new_value);
    }

    /// Shared write path for both plain and velocity-carrying updates.
    ///
    /// Marks transitively affected derivations dirty over an explicit work
    /// stack rather than recursion, so arbitrarily deep chains cannot
    /// overflow the call stack on write. Evaluation itself stays lazy:
    /// `Computed::get` refreshes through `ensure_fresh`, so a burst of
    /// writes with no intermediate reads pays marking only.
    fn write(&self, new_value: T) {
        let runtime = self.runtime_ref();
        self.write_inner(&runtime, new_value);
    }

    /// Write body over an already-resolved runtime: one resolution per `set`,
    /// not one per borrow.
    fn write_inner(&self, runtime: &Rc<RefCell<ReactiveRuntime>>, new_value: T) {
        let _profile_span = crate::runtime::frame_profile::signal_span(self.id, "write");
        let effects = {
            let mut rt = runtime.borrow_mut();
            *rt.slot_mut(self.id) = Box::new(new_value);
            rt.note_write(self.id)
        };
        crate::reactive::runtime::settle(runtime, effects);
    }

    /// Modifies the signal in-place using a mutating closure.
    ///
    /// Lends a mutable reference directly into the arena slot — no clone of `T`.
    /// The closure runs while the runtime is mutably borrowed, so it must not
    /// call `.get()` or `.set()` on any signal (that would panic on re-borrow).
    /// Subscribers are notified exactly as `set` would.
    pub fn update<F: FnOnce(&mut T)>(&self, f: F) {
        let _profile_span = crate::runtime::frame_profile::signal_span(self.id, "update");
        let runtime = self.runtime_ref();
        let effects = {
            let mut rt = runtime.borrow_mut();
            let slot = rt.slot_mut(self.id);
            let val = slot.downcast_mut::<T>().expect("Signal type mismatch");
            f(val);
            rt.note_write(self.id)
        };
        crate::reactive::runtime::settle(&runtime, effects);
    }

    /// Returns the unique signal identifier.
    pub fn id(&self) -> SignalId {
        self.id
    }

    /// Returns the epoch of the runtime this handle belongs to.
    ///
    /// Handles are views, not owners: code that needs to register work should
    /// either resolve the ambient runtime or keep the `Rc` it allocated from.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The runtime this signal belongs to, for owners that need to register work.
    ///
    /// Resolves ambiently (one `Rc` bump): prefer keeping the allocating `Rc`
    /// on setup paths that already hold it; this exists for call sites that
    /// only have the handle.
    pub fn runtime(&self) -> Rc<RefCell<ReactiveRuntime>> {
        self.runtime_ref()
    }

    /// Registers a frame-driven ticker on this signal's runtime.
    ///
    /// This is how animation adapts to the reactive graph without either layer knowing
    /// about the other: the adapter is driven by time, and publishes through a signal.
    pub fn register_ticker(&self, ticker: Box<dyn crate::reactive::ticker::Ticker>) {
        self.runtime_ref().borrow_mut().register_ticker(ticker);
    }
}

impl<T: PartialEq + Clone + 'static> Signal<T> {
    /// Updates the signal value only if it differs from the current value.
    pub fn set_if_changed(&self, new_value: T) {
        let runtime = self.runtime_ref();
        let changed = runtime.borrow().read_signal::<T>(self.id).clone() != new_value;
        if changed {
            self.write_inner(&runtime, new_value);
        }
    }
}

impl Signal<bool> {
    /// Flips the boolean — the `on:click={move |_| sig.toggle()}` handler shape.
    pub fn toggle(&self) {
        self.update(|v| *v = !*v);
    }

    /// Writes `true`, the `on:pointer-down={move |_| sig.set_true()}` press shape.
    pub fn set_true(&self) {
        self.set(true);
    }

    /// Writes `false`, the `on:pointer-up={move |_| sig.set_false()}` release shape.
    pub fn set_false(&self) {
        self.set(false);
    }
}

/// A signal *is* its read: `count()` is `count.get()`.
///
/// The same closure-trait shape [`Handler`](crate::input::Handler) uses, for the same reason a
/// handler is one: a handle should be callable where a value is wanted, instead of every
/// expression carrying a `.get()` that reads like a field access. Calling is a **tracked read** —
/// `.get()`'s semantics exactly, not a peek — so `count()` inside a memo, an effect or a `view!`
/// line subscribes its observer like any other read.
///
/// Nothing about writing changes: `set`, `update`, `toggle` and `increment` take `&self`, so the
/// local binding never needs `mut`. `count.set(count() + 1)` is the shape that falls out.
impl<T: Clone + 'static> FnOnce<()> for Signal<T> {
    type Output = T;

    extern "rust-call" fn call_once(self, _: ()) -> T {
        self.get()
    }
}

impl<T: Clone + 'static> FnMut<()> for Signal<T> {
    extern "rust-call" fn call_mut(&mut self, _: ()) -> T {
        self.get()
    }
}

impl<T: Clone + 'static> Fn<()> for Signal<T> {
    extern "rust-call" fn call(&self, _: ()) -> T {
        self.get()
    }
}

/// `+1` / `-1` on a counter signal — the `on:click={move |_| count.increment()}` shape.
///
/// The bound covers integer counters and float scalars; `From<u8>` supplies the
/// literal `1` because `usize: From<i32>` does not exist (orphan rule).
impl<T: Clone + std::ops::AddAssign + std::ops::SubAssign + From<u8> + 'static> Signal<T> {
    /// Adds one (or `1.0` for floats).
    pub fn increment(&self) {
        self.update(|v| *v += T::from(1u8));
    }

    /// Subtracts one (underflowing integers panic in debug, wrapping is the caller's call).
    pub fn decrement(&self) {
        self.update(|v| *v -= T::from(1u8));
    }
}
