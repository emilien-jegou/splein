// Responsibility: Panic boundaries — run code the engine does not own, keep the app alive, and
// file what died as one incident.

//! # Panic boundaries
//!
//! A component body, an event handler, a task, a frame pass and a present all run
//! code the framework does not own. A panic there is a *bug in the caller*, not a
//! reason to take the process down — but it must be visible, attributed, and it
//! must leave the tree in a state the next frame can recover from.
//!
//! [`boundary`] is that seat belt. It:
//!
//! 1. pushes its `label` on a thread-local stack, so the recorded incident names
//!    the chain that was running (`frame > present > component "Card"`);
//! 2. catches the unwinding panic and hands back an [`Incident`] instead;
//! 3. fills that incident from the capture the hook offered to *its own frame* —
//!    the location and the stack of the line that gave up;
//! 4. files it through [`super::incident::record`] — one registry for every kind
//!    of swallowed failure, collapsing repeats into a count — and narrates it,
//!    once, if it is the first of its kind;
//! 5. pops the label, on unwind too, so a caught panic leaves nothing behind.
//!
//! ## Three layers, one decision each
//!
//! - the **hook** knows only what std knows: where, on which thread, on what
//!   stack. It never prints, and it never learns about boundaries;
//! - the **boundary** knows only what the engine knows: the label chain, the
//!   `#[track_caller]` origin, and the fold into one incident;
//! - the **renderer** knows only how a filed incident looks.
//!
//! Which is why a panic prints exactly once: a boundary is running, so the hook
//! captures instead of announcing, and the block rendered from the incident is
//! the only writer. A panic *no* boundary will catch is a process failure, and
//! the hook chains whatever it replaced — the app's own reporter, unchanged.
//!
//! ## What a caller does with it
//!
//! - A **component** returns a blank element: the component and its children are
//!   not built, so nothing is displayed and nothing below it runs.
//! - A **frame pass** keeps the last good scene and schedules a full repaint.
//! - A **present** skips the present; the next frame tries again.
//! - A **task** drops the job: the worker survives and the next job runs.
//!
//! ## Cost
//!
//! Zero on the happy path: `catch_unwind` compiles to a landing pad, not to
//! instructions on the call path, and the label stack is a thread-local `Vec`
//! push/pop. Wrap code that is *entered* — a component build, an event, a task, a
//! frame — and not the engine's per-item hot paths (a signal read, a measured
//! node, a glyph lookup), where the push/pop would land per item.
//!
//! A caught panic costs one string for the chain, one record, and — only the first
//! time that `(location, payload)` is seen on that thread — one stack walk.

mod capture;
mod hook;
mod labels;
mod narrate;
#[cfg(test)]
mod narrate_tests;
#[cfg(test)]
mod panic_tests;
mod repeat;
mod surface;

pub use hook::{install, install_then};
pub use surface::{install_surface, placeholder, PanicSurface};

use super::incident::{record, Incident, Site};
use capture::Capture;
use std::any::Any;
use std::panic::AssertUnwindSafe;

/// Runs `body` behind a panic boundary named `label`.
///
/// `Ok` is a clean run. `Err` is the filed incident — already logged, already
/// counted — so the caller only decides what the *absence* of a value means
/// (a blank element, a skipped present, a dropped task).
///
/// `#[track_caller]` records the boundary's own call site in
/// [`Site::origin`], which is how an incident says *your* handler rather than
/// "something in dispatch".
#[track_caller]
pub fn boundary<T>(label: &'static str, body: impl FnOnce() -> T) -> Result<T, Box<Incident>> {
    install();
    let origin = std::panic::Location::caller().to_string();
    let frame = labels::enter(label);
    let outcome = std::panic::catch_unwind(AssertUnwindSafe(body));
    match outcome {
        // The guard pops the label, and warns if the body swallowed a panic of its
        // own: a `catch_unwind` inside a component leaves a capture no one files.
        Ok(value) => {
            drop(frame);
            Ok(value)
        }
        Err(payload) => {
            // Read before the guard drops: the chain has to name this boundary, and
            // the capture belongs to the frame that stopped the unwinding.
            let chain = labels::describe();
            let captured = labels::take_capture();
            drop(frame);
            Err(Box::new(file(label, chain, origin, captured, &*payload)))
        }
    }
}

/// [`boundary`] for a body whose failure has an obvious stand-in.
///
/// `fallback` is a closure rather than a value because most callers build the
/// empty thing more cheaply than they can clone it.
#[track_caller]
pub fn boundary_or<T>(
    label: &'static str,
    fallback: impl FnOnce() -> T,
    body: impl FnOnce() -> T,
) -> T {
    boundary(label, body).unwrap_or_else(|_| fallback())
}

/// Whether a boundary is running on this thread.
///
/// A panic with no boundary around it is a process failure, not a component
/// failure; this is how a reporter tells the two apart.
pub fn inside_boundary() -> bool {
    labels::active()
}

/// Folds the payload and the hook's capture into the incident the registry keeps,
/// and narrates it — the block once, then one line per milestone.
///
/// Only panics narrate. Every other kind ([`super::incident::note`] — a GPU
/// validation error, an unreadable file, a parse the caller cannot retry) is
/// filed and left silent on the terminal, because there is no panic block to
/// shape and the caller that knows what the error means is the one that logs it.
fn file(
    label: &'static str,
    chain: String,
    origin: String,
    captured: Option<Capture>,
    payload: &(dyn Any + Send),
) -> Incident {
    let site: Site = match captured.as_ref() {
        Some(capture) => capture.site(label, chain, origin),
        None => {
            // The hook did not run for this panic: the application installed its
            // own, the engine's was replaced, or the payload was resumed without
            // ever being raised. The payload message and the chain survive; the
            // panic's own line and stack do not.
            hook::warn_replaced();
            capture::orphan_site(label, chain, origin)
        }
    };
    let message = capture::payload_message(payload);
    let detail = captured.as_ref().and_then(Capture::detail);
    let incident = match detail {
        Some(detail) => Incident::panic(site, message).with_detail(detail),
        None => Incident::panic(site, message),
    };
    let held = record(incident);
    match repeat::occasion(&held) {
        repeat::Occasion::First => narrate::report(&held),
        repeat::Occasion::Milestone(total) => narrate::report_repeat(&held, total),
        repeat::Occasion::Silent => {}
    }
    held
}
