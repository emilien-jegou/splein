// Responsibility: The sink seam — where failures go, and the one indirection that keeps
// capturing code from knowing how they are stored.

use super::registry::default_registry;

use super::value::Incident;
use parking_lot::RwLock;
use std::sync::{Arc, OnceLock};

/// Where incidents are filed.
///
/// The engine's capturing code (`boundary`, the GPU error path, an asset loader)
/// depends on this trait and on nothing else: it builds an [`Incident`] and hands
/// it over. The default implementation is the built-in [`Registry`](super::Registry);
/// an application can install its own — a tracing bridge, a crash reporter, a test
/// spy — without touching a single capture site.
pub trait Sink: Send + Sync {
    /// Files `incident` and returns it as the sink now holds it: the assigned id
    /// and the incremented count when this is a repeat.
    fn record(&self, incident: Incident) -> Incident;

    /// Every distinct incident held, oldest first.
    fn incidents(&self) -> Vec<Incident>;
}

static INSTALLED: OnceLock<RwLock<Arc<dyn Sink>>> = OnceLock::new();

/// The sink in force: the installed one, or the built-in registry.
pub fn current() -> Arc<dyn Sink> {
    INSTALLED
        .get_or_init(|| RwLock::new(default_registry()))
        .read()
        .clone()
}

/// Replaces the sink, returning the one it replaced.
///
/// Meant to be called once, at startup, before any frame runs. The built-in
/// registry remains readable through [`default_registry`] for tests and tooling
/// that wants the engine's own record even when an app forwards elsewhere.
pub fn install_sink(sink: Arc<dyn Sink>) -> Arc<dyn Sink> {
    let slot = INSTALLED.get_or_init(|| RwLock::new(default_registry()));
    let mut slot = slot.write();
    std::mem::replace(&mut *slot, sink)
}

/// Files one incident into the sink in force.
pub fn record(incident: Incident) -> Incident {
    let _guard = Recording::enter();
    current().record(incident)
}

/// Whether this thread is already inside [`record`].
///
/// A sink takes a lock, and a panic hook must not take a lock this same thread may
/// already hold: a panic raised from inside `record` would then reach the hook,
/// which files, which locks again — a hang at the exact moment the process is
/// trying to die. The hook reads this and files nothing when it is set, which is
/// the right loss: one missing record against a wedged crash.
pub(crate) fn is_recording() -> bool {
    RECORDING.with(std::cell::Cell::get)
}

thread_local! {
    static RECORDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks the current thread as inside [`record`] for its lifetime, restoring what
/// was there before so a nested filing unwinds correctly.
struct Recording(bool);

impl Recording {
    fn enter() -> Self {
        Self(RECORDING.with(|cell| cell.replace(true)))
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        RECORDING.with(|cell| cell.set(self.0));
    }
}

/// Every distinct incident the sink in force holds, oldest first.
pub fn incidents() -> Vec<Incident> {
    current().incidents()
}
