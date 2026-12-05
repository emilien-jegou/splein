// Responsibility: The process panic hook — installed once, it captures where a panic fired for
// the boundary that will catch it, and leaves the announcement to whoever owns the process.

use super::capture::{self, Capture};
use super::labels;
use super::super::incident::{self, Incident};
use parking_lot::RwLock;
use std::panic::PanicHookInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once, OnceLock};

static INSTALL: Once = Once::new();

/// Application hooks that run *after* the engine's, in registration order.
type Guest = Arc<dyn for<'a> Fn(&PanicHookInfo<'a>) + Send + Sync>;

static GUESTS: OnceLock<RwLock<Vec<Guest>>> = OnceLock::new();

fn guests() -> &'static RwLock<Vec<Guest>> {
    GUESTS.get_or_init(|| RwLock::new(Vec::new()))
}

/// Installs the hook. Idempotent, so every boundary may call it.
///
/// The hook exists for one reason: it is the only place that can still see where
/// a panic fired and what the stack was before unwinding destroys it. That is all
/// it does. It prints nothing, decides nothing about chains, and owns no
/// deduplication — the boundary files the incident, and the incident is what gets
/// rendered, once, by whoever reads it.
///
/// ## Who announces the panic
///
/// Exactly one writer per panic, and the choice is one branch:
///
/// - **A boundary is running** on the panicking thread: the panic is about to be
///   caught, so it is a handled failure, not a crash. The hook captures it and
///   prints nothing; the block rendered from the filed incident is the only thing
///   that appears.
/// - **No boundary is running**: the panic is a process failure. The hook chains
///   the hook it replaced, which prints exactly what it printed before the engine
///   existed — the standard line, `color-eyre`'s report, the test harness's
///   record — and the app keeps whatever reporter it chose.
///
/// A panic inside a component and a panic in `main` therefore look different in
/// the terminal, on purpose, and neither of them prints twice.
///
/// An application that installs a hook *afterwards* replaces this one: compose
/// with [`install_then`], or install before creating the engine. When the engine
/// notices a boundary catching a panic it never saw, it says so once rather than
/// degrading silently.
pub fn install() {
    INSTALL.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info: &PanicHookInfo<'_>| {
            run(info, &*previous);
        }));
    });
}

/// Installs the engine hook and runs `also` after it on every panic.
///
/// The composition is a list rather than a wrapper, so it does not matter
/// whether this is called before or after the engine exists:
///
/// ```rust,no_run
/// use riode_core::runtime::panic;
///
/// panic::install_then(|info| {
///     eprintln!("forwarding {:?} to telemetry", info.location());
/// });
/// ```
///
/// A guest runs for every panic, caught or not — telemetry wants the handled ones
/// too, which is the difference between a guest and the chained hook.
pub fn install_then<F>(also: F)
where
    F: for<'a> Fn(&PanicHookInfo<'a>) + Send + Sync + 'static,
{
    guests().write().push(Arc::new(also));
    install();
}

/// The installed hook: capture for the boundary that will catch, or file and chain.
fn run(info: &PanicHookInfo<'_>, previous: &(dyn Fn(&PanicHookInfo<'_>) + Send + Sync)) {
    let location = info.location().map_or_else(
        || "unknown location".to_string(),
        |location| location.to_string(),
    );
    let thread = std::thread::current()
        .name()
        .unwrap_or("<unnamed>")
        .to_string();
    let message = capture::payload_message(info.payload());
    if labels::active() {
        // A boundary is running: it owns both the record and the announcement.
        labels::offer(Capture::of(location, thread, &message));
    } else {
        // Nobody will catch this one. File what the process died of — a sink may
        // be forwarding to telemetry, and nothing else will ever see it — and then
        // hand the announcement to the hook the engine replaced.
        file_uncaught(Capture::of(location, thread, &message), message);
        previous(info);
    }
    // Cloned under the lock and invoked outside it: a guest that blocks must not
    // hold the list, and a guest that panics cannot be helped either way — a
    // panic inside a panic hook aborts.
    let guests: Vec<Guest> = guests().read().clone();
    for guest in guests {
        guest(info);
    }
}

/// The boundary name an incident carries when no boundary caught it.
///
/// It reads as what it is in a headline — `panic@#4 — uncaught at src/main.rs:12:5`
/// — and it is a boundary name, not a chain, so both fields say the same thing:
/// nothing was running to catch this.
pub(super) const UNCAUGHT: &str = "uncaught";

/// Files the panic that is about to take the process down.
///
/// Not narrated: the chained hook prints the panic's own line, which is the whole
/// point of chaining on this path. The record exists so a `Sink` that forwards —
/// telemetry, a crash reporter — receives the one failure that mattered most, and
/// so an exit summary can count it.
pub(super) fn file_uncaught(capture: Capture, message: String) {
    // A panic raised from inside `record` must not re-enter the sink: that is a
    // deadlock at the moment the process is trying to die, and one lost record is
    // the cheaper failure.
    if incident::is_recording() {
        return;
    }
    let site = capture.site(UNCAUGHT, UNCAUGHT.to_string(), String::new());
    let record = match capture.detail() {
        Some(detail) => Incident::panic(site, message).with_detail(detail),
        None => Incident::panic(site, message),
    };
    incident::record(record);
}

/// Says once, on stderr and in the log, that a boundary caught a panic the hook
/// never saw — the application replaced it with its own `set_hook`.
///
/// The incident is still filed; only the panic's own line and stack are missing.
/// Degrading quietly here would hide exactly the detail that makes a crash
/// diagnosable, so the first occurrence names the remedy.
pub(super) fn warn_replaced() {
    static SAID: AtomicBool = AtomicBool::new(false);
    warn_once(
        &SAID,
        "riode: panic hook is not the engine's; incidents carry no location or stack.",
        "compose with runtime::panic::install_then instead of set_hook",
    );
}

/// Says once that a boundary's body caught its own panic before the boundary saw
/// it, so nothing was filed.
pub(super) fn warn_swallowed() {
    static SAID: AtomicBool = AtomicBool::new(false);
    warn_once(
        &SAID,
        "riode: a panic was swallowed inside a boundary by a nested catch_unwind; it was not filed.",
        "let the panic reach the boundary, or file it with incident::note",
    );
}

/// One warning, once per process, naming the problem and the remedy.
///
/// `eprintln!` panics when stderr is gone and a panic inside a panic hook aborts,
/// so the write is explicit and its error is dropped.
fn warn_once(seen: &AtomicBool, problem: &'static str, remedy: &'static str) {
    if seen.swap(true, Ordering::Relaxed) {
        return;
    }
    tracing::warn!("{problem} help: {remedy}");
    use std::io::Write;
    drop(writeln!(std::io::stderr(), "{problem}\n  help: {remedy}"));
}
