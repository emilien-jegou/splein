// Responsibility: The availability head every toolkit hook struct carries.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::signal::Signal;

/// The availability head every toolkit hook struct carries.
///
/// Two signals, one contract: `available` says the backing daemon/protocol is
/// present and the hook's commands are live; `ready` says the first real value
/// has landed (mirrors quickshell's UPower/PipeWire `ready`, which gate until
/// the initial sync completes). Every hook struct mixes this in, so user code
/// learns availability the same way everywhere; commands on a hook no-op while
/// `available` is false.
///
/// **Reads and writes ship together here, on purpose, and the seam is one level
/// up.** The head that holds this value is what a view receives *and* what the
/// backend pushes events into (`Power::handle`, the bridge closure), so a reader
/// who can call `available()` can already call `set_available` — and closing only
/// that one door would leave `handle(&Event::Gone)` open, which lies just as
/// well. The writer belongs to the head's construction (`let (head, sink) =
/// …::new(…)`), not to this pair of flags, so the split is the head's design and
/// not something this type can decide alone.
#[derive(Clone)]
pub struct Availability {
    available: Signal<bool>,
    ready: Signal<bool>,
}

impl Availability {
    /// Creates an availability head, initially unavailable and not ready.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        Self {
            available: Signal::new(Rc::clone(&runtime), false),
            ready: Signal::new(Rc::clone(&runtime), false),
        }
    }

    /// The degraded head: daemon absent, never ready. This is what every hook
    /// constructs from when its daemon is missing — inert defaults, no panics.
    pub fn degraded(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        let head = Self::new(Rc::clone(&runtime));
        head.set_ready(false);
        head
    }

    /// Whether the backing daemon/protocol is present and commands are live.
    pub fn available(&self) -> Signal<bool> {
        self.available
    }

    /// Whether the hook's first real value has landed.
    pub fn ready(&self) -> Signal<bool> {
        self.ready
    }

    /// Marks the backing daemon/protocol present (or gone — e.g. a DBus name
    /// was lost). Commands no-op while false.
    pub fn set_available(&self, available: bool) {
        self.available.set(available);
    }

    /// Marks the hook's first real value as landed (or reverted, e.g. after a
    /// daemon reconnect wipes state).
    pub fn set_ready(&self, ready: bool) {
        self.ready.set(ready);
    }

    /// Both flags at once: the daemon is gone *and* what it told us is stale.
    ///
    /// One call because the two are one state — a `Gone` arm that clears
    /// `available` and forgets `ready` reports "absent but still synced", and
    /// that is the half-implemented loss this exists to make unwritable.
    pub fn lost(&self) {
        self.set_available(false);
        self.set_ready(false);
    }
}
