// Responsibility: The capture — what the process hook can say about a panic at its origin, and
// the budget that decides when a stack is worth symbolising.

use super::super::incident::Site;
use rustc_hash::{FxHashSet, FxHasher};
use std::any::Any;
use std::backtrace::Backtrace;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};

/// What the hook saw while the panic was still at its origin.
///
/// This is the only thing a boundary needs from the hook, and the hook knows
/// nothing about boundaries: it offers a capture to the frame that is running, a
/// boundary takes it from its own frame. That is why a report can name both the
/// code that was running (the boundary chain) and the line that gave up (the
/// location here), and why neither side has to know how the other works.
pub(super) struct Capture {
    /// Where `panic!` fired, as `file:line:col`.
    location: String,
    /// The thread that panicked.
    thread: String,
    /// The stack, rendered once — captured only for a failure this thread had not
    /// symbolised before.
    detail: Option<String>,
}

impl Capture {
    /// A capture with no stack yet.
    pub(super) fn new(location: String, thread: String) -> Self {
        Self {
            location,
            thread,
            detail: None,
        }
    }

    /// What std tells us about a panic, with a stack when this thread has not
    /// already symbolised this failure.
    ///
    /// The budget is read here rather than at the renderer because symbolising is
    /// capture work: the stack has to be taken before unwinding, whether or not
    /// anything ever prints it.
    pub(super) fn of(location: String, thread: String, message: &str) -> Self {
        let capture = Self::new(location, thread);
        if first_sighting(&capture.location, message) {
            return capture.with_detail(full_stack());
        }
        capture
    }

    /// Attaches the stack, rendered at the origin.
    pub(super) fn with_detail(mut self, detail: String) -> Self {
        self.detail = Some(detail);
        self
    }

    /// The site this capture names, completed by the boundary that caught it.
    pub(super) fn site(&self, boundary: &'static str, chain: String, origin: String) -> Site {
        Site {
            boundary,
            chain,
            origin,
            location: self.location.clone(),
            thread: self.thread.clone(),
        }
    }

    /// The captured stack as text.
    pub(super) fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }
}

/// How many distinct failures one thread will symbolise before it stops.
///
/// The message half of the key carries payload text, which routinely embeds user
/// data (`{path}` did not parse, `{key}` missing). A loop failing with a fresh
/// message would otherwise symbolise a stack per iteration *and* grow this set
/// without limit, from inside panic recovery — the worst possible moment to
/// allocate unboundedly. Saturation is silent by design: the registry still
/// counts every occurrence, and the incident is still filed, only without a
/// stack.
const SYMBOLISE_LIMIT: usize = 64;

thread_local! {
    /// Keys this thread has already symbolised.
    ///
    /// Per thread rather than per process on purpose: a symbolisation budget is
    /// a property of the stack that keeps failing, and one thread's runaway must
    /// neither silence nor be silenced by another's — which is also what keeps
    /// two tests that panic through the same code from sharing an answer.
    static SYMBOLISED: RefCell<FxHashSet<u64>> = RefCell::new(FxHashSet::default());
}

/// Whether this failure's stack is worth symbolising: once per
/// `(location, payload)`, per thread.
pub(super) fn first_sighting(location: &str, message: &str) -> bool {
    let mut hasher = FxHasher::default();
    location.hash(&mut hasher);
    message.hash(&mut hasher);
    let key = hasher.finish();
    SYMBOLISED.with(|symbolised| {
        let mut symbolised = symbolised.borrow_mut();
        if symbolised.len() >= SYMBOLISE_LIMIT {
            return false;
        }
        symbolised.insert(key)
    })
}

/// The whole stack, captured once per distinct failure.
///
/// Symbolisation is the expensive half of a backtrace and it happens exactly
/// once per distinct failure on this thread, never on a clean frame. Clipping it
/// here would be clipping the wrong layer: the terminal report folds frames for
/// readability, `RUST_BACKTRACE` and a crash reporter want all of them, and the
/// incident's `detail` is what an app forwards.
pub(super) fn full_stack() -> String {
    format!("{}", Backtrace::force_capture())
}

/// The site a boundary reports when no hook captured anything — an application
/// installed its own hook, the panic was resumed from a payload that never ran
/// through a hook, or it came from somewhere that skipped ours.
pub(super) fn orphan_site(boundary: &'static str, chain: String, origin: String) -> Site {
    Site {
        boundary,
        chain,
        origin,
        location: "unknown location".to_string(),
        thread: std::thread::current()
            .name()
            .unwrap_or("<unnamed>")
            .to_string(),
    }
}

/// The panic payload as text, whatever shape the panicking code used.
pub(super) fn payload_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_string())
}
