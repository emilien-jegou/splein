// Responsibility: The incident registry facade — one place every swallowed failure lands,
// whatever produced it.

//! # Incidents
//!
//! An [`Incident`] is one failure the engine swallowed instead of dying of it: a
//! panic in a component, a task, a frame pass or a present; a GPU validation
//! error; a file or parse failure the caller cannot retry. They all land in the
//! same registry, with the same attribution, the same repeat collapsing, and the
//! same overlay row — that is what makes it *unified*.
//!
//! ## The seam
//!
//! Capturing code depends on [`Sink`] and on nothing else. It builds an
//! [`Incident`] and calls [`record`]; it never learns where the value goes. The
//! built-in [`Registry`] is the default, and an application can
//! [`install_sink`] its own — a tracing bridge, a crash reporter, a test spy —
//! without touching a capture site.
//!
//! Two rules keep the seam honest:
//!
//! - **Capture builds, the sink decides.** Deduplication, ids, capacity and
//!   retention are the sink's policy, not the caller's.
//! - **One registry per run, read, not pushed.** A dev overlay polls
//!   [`incidents`] per frame; nothing needs to subscribe, and no lifetime of a
//!   UI element can hold the registry hostage.
//!
//! ## Cost
//!
//! Recording is a lock, a linear scan of a list bounded at 64, and a clone —
//! once per *first* occurrence, and one increment per repeat. Nothing here runs
//! on a path that does not already handle an error.

mod registry;
mod report;
mod sink;
mod value;
#[cfg(test)]
mod incident_tests;

pub use registry::{default_registry, Registry};

/// Files a failure that is **not** a panic, wherever incidents go.
///
/// The seam's public entry for everything else — a GPU validation error, an
/// unreadable file, a parse the caller cannot retry — so they land in the same
/// registry, with the same dedupe and the same overlay row, as a caught panic.
///
/// It files and does not narrate. Only a panic writes a block to the terminal
/// (`runtime::panic` renders it: the panic's own line, the boundary chain, the
/// stack), because only a panic is a failure the developer did not choose and
/// cannot see any other way. A GPU error or a failed read is reported by the code
/// that knows what it means, through `tracing`, at the place that can add context.
pub fn note(kind: IncidentKind, boundary: &'static str, message: impl Into<String>) -> Incident {
    record(Incident::new(kind, Site::direct(boundary), message))
}

/// Serialises the tests that read or clear the process-wide registry.
#[cfg(test)]
pub(crate) fn serial() -> parking_lot::MutexGuard<'static, ()> {
    static SERIAL: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    SERIAL.lock()
}
pub use report::{assert_no_incidents, summary, totals};
pub use sink::{current, incidents, install_sink, record, Sink};
pub use value::{current_run, with_run, Incident, IncidentId, IncidentKind, Site};

/// Whether this thread is already filing, for the panic hook that must not re-enter
/// the sink. Crate-internal: it describes a hazard inside `record`, not a facility.
pub(crate) use sink::is_recording;

/// Attributes every incident recorded while it is alive to one engine run.
///
/// A guard rather than a plain function so an early return or a panic in a frame
/// cannot leave the next engine's work attributed to this one.
pub struct RunScope(u64);

impl RunScope {
    /// Enters `run` for the rest of the scope.
    pub fn new(run: u64) -> Self {
        Self(value::enter_run(run))
    }
}

impl Drop for RunScope {
    fn drop(&mut self) {
        value::leave_run(self.0);
    }
}
