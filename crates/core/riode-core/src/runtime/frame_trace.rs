//! One opt-in, frame-correlated trace across the engine and renderer.
//!
//! Set `RIODE_TRACE_FRAME=1` before starting the app. Events are written to
//! stderr as `riode-trace frame=<n> stage=<name> ...` and stay quiet otherwise.

use std::cell::Cell;
use std::fmt::Arguments;
use std::sync::OnceLock;

thread_local! {
    static ACTIVE_FRAME: Cell<Option<u64>> = const { Cell::new(None) };
}

static ENABLED: OnceLock<bool> = OnceLock::new();

/// RAII frame context. Nested engine/backend work restores the previous frame.
pub struct FrameGuard(Option<u64>);

/// Enable tracing once, from the process environment.
pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("RIODE_TRACE_FRAME").is_some())
}

/// Associate subsequent trace events on this thread with `frame`.
pub fn enter(frame: u64) -> FrameGuard {
    FrameGuard(ACTIVE_FRAME.with(|active| active.replace(Some(frame))))
}

impl Drop for FrameGuard {
    fn drop(&mut self) {
        ACTIVE_FRAME.with(|active| active.set(self.0));
    }
}

/// Emit a structured event when the unified frame trace is enabled.
pub fn event(stage: &'static str, detail: Arguments<'_>) {
    if !enabled() {
        return;
    }
    ACTIVE_FRAME.with(|active| match active.get() {
        Some(frame) => eprintln!("riode-trace frame={frame} stage={stage} {detail}"),
        None => eprintln!("riode-trace frame=unscoped stage={stage} {detail}"),
    });
}
