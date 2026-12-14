// Responsibility: The incident value — one failure the engine swallowed, whatever produced
// it, and the site that names where it happened.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

/// Stable identity of a recorded incident, for diffing between reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IncidentId(u64);

impl IncidentId {
    /// The id as a plain number.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for IncidentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Hands out ids in registration order.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

// Which engine run is executing on this thread; `0` is "outside every engine".
//
// A thread-local rather than a parameter because the capture sites are boundaries
// deep inside dispatch: threading a run id through every call to reach them would
// make the seam's signature the framework's business.
thread_local! {
    static THIS_THREAD_RUN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The run executing on this thread, or `0`.
pub fn current_run() -> u64 {
    THIS_THREAD_RUN.with(std::cell::Cell::get)
}

/// Enters `run` and returns the run that was active, for [`leave_run`].
pub(super) fn enter_run(run: u64) -> u64 {
    THIS_THREAD_RUN.with(|cell| cell.replace(run))
}

/// Restores the run [`enter_run`] replaced.
pub(super) fn leave_run(previous: u64) {
    THIS_THREAD_RUN.with(|cell| cell.set(previous));
}

/// Runs `body` as part of `run`, restoring the previous scope afterwards.
///
/// Restores rather than clears: an engine frame can nest (a host driving a second
/// engine's headless present inside a callback), and the outer attribution must
/// survive the inner one.
pub fn with_run<T>(run: u64, body: impl FnOnce() -> T) -> T {
    struct Restore(u64);
    impl Drop for Restore {
        fn drop(&mut self) {
            THIS_THREAD_RUN.with(|cell| cell.set(self.0));
        }
    }
    let previous = THIS_THREAD_RUN.with(|cell| cell.replace(run));
    let _restore = Restore(previous);
    body()
}

/// What kind of failure this is — the discriminator that keeps one registry useful
/// for panics, GPU validation, files and parsing alike.
///
/// Closed for extension on purpose: an app or an overlay reads every kind it renders, so a new variant
/// is not a source-compatible change — `label()` is total and an exhaustive `match` downstream would
/// break on the next one. `#[non_exhaustive]` makes that a compile error on the far side of the
/// boundary rather than a semver-major surprise, and a matcher that only renders some kinds writes the
/// `_` arm it should have written all along.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IncidentKind {
    /// A caught panic: user or framework code unwound.
    Panic,
    /// The GPU backend rejected work (validation, device loss).
    Gpu,
    /// A file, socket or bus operation failed in a way the caller cannot retry.
    Io,
    /// A value the app or a user supplied could not be read.
    Parse,
    /// A unit of off-thread work failed.
    Task,
    /// A child list carries two children with one key.
    ///
    /// Not a panic and not recoverable: the diff pairs by key, so the second child adopts the first's
    /// identity — or is dropped — and the app looks like it lost a row. Filed because the alternative
    /// is a list that is silently one item short, which no symptom names.
    Placement,
    /// A component's hook slots shifted: a hook was filed at one call site and asked for at
    /// another, so it can inherit a neighbour's state.
    ///
    /// Not a panic — the value handed back is usually the right one, because an appended hook keeps
    /// its own slot — and not silence either: the alternative is a component that quietly reads
    /// another component's counter, which no symptom names.
    Hook,
    /// A frame pass could not settle: reactive bindings kept re-dirtying themselves.
    ///
    /// Not a panic and not a panic's symptom — the engine stopped the work at its own budget and
    /// carried on with last frame's answer. It is filed because the alternative is silence: an app
    /// whose view oscillates reads as "the window is at 100% CPU", which is not a diagnosis.
    Unstable,
}

impl IncidentKind {
    /// The lowercase word a log line or an overlay row shows.
    pub fn label(self) -> &'static str {
        match self {
            Self::Panic => "panic",
            Self::Gpu => "gpu",
            Self::Io => "io",
            Self::Parse => "parse",
            Self::Task => "task",
            Self::Placement => "placement",
            Self::Hook => "hook",
            Self::Unstable => "unstable",
        }
    }
}

impl fmt::Display for IncidentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Where an incident happened, in the four coordinates that make it actionable.
///
/// `boundary` and `chain` come from the capturing boundary, `origin` from its
/// `#[track_caller]` site, and `location` from the panic hook — which is why a
/// report can name both the code that was running and the line that gave up.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Site {
    /// The innermost boundary that captured it: `component`, `frame`, `present`, `task`.
    pub boundary: &'static str,
    /// The boundary chain, outermost first: `frame > present > scene_pass`.
    pub chain: String,
    /// The boundary's own entry site — the caller's code.
    pub origin: String,
    /// Where the failure was raised: `file:line:col`, when known.
    pub location: String,
    /// The thread it happened on.
    pub thread: String,
}

impl Site {
    /// A site with no boundary, for a failure that was not a panic.
    pub fn direct(boundary: &'static str) -> Self {
        Self {
            boundary,
            chain: boundary.to_string(),
            origin: String::new(),
            location: String::new(),
            thread: String::new(),
        }
    }

    /// One line naming the failure, `chain at location`.
    pub fn describe(&self) -> String {
        match (self.location.is_empty(), self.chain.is_empty()) {
            (false, false) => format!("{} at {}", self.chain, self.location),
            (false, true) => self.location.clone(),
            (true, false) => self.chain.clone(),
            (true, true) => self.boundary.to_string(),
        }
    }
}

/// One failure the engine swallowed: what happened, where, and how often.
///
/// The engine never aborts a frame for one of these — it records it here and
/// renders less. `count` is what keeps a handler that panics every frame from
/// producing a line per frame.
#[derive(Clone, Debug)]
pub struct Incident {
    /// Stable id, assigned when the incident is first recorded.
    pub id: IncidentId,
    /// What kind of failure it is.
    pub kind: IncidentKind,
    /// Where it happened.
    pub site: Site,
    /// The failure in one line — a panic payload, an error's `Display`.
    pub message: String,
    /// The long form: a backtrace, an error chain. Captured once, on the first
    /// occurrence only.
    pub detail: Option<String>,
    /// How many times this exact failure has been recorded.
    pub count: usize,
    /// The engine run that swallowed it; `0` when no engine was running on that
    /// thread. [`crate::runtime::Engine::incidents`] filters on this, so two engines
    /// in one process no longer report each other's failures.
    pub run: u64,
}

impl Incident {
    /// A new incident with a fresh process-wide id.
    ///
    /// Ids are minted here rather than by the sink: a sink that numbered them could
    /// not be swapped mid-session without renumbering what an overlay is already
    /// showing. They are therefore process-global — two engines share one sequence.
    pub fn new(kind: IncidentKind, site: Site, message: impl Into<String>) -> Self {
        Self {
            id: IncidentId(NEXT_ID.fetch_add(1, Ordering::Relaxed)),
            kind,
            site,
            message: message.into(),
            detail: None,
            count: 1,
            run: current_run(),
        }
    }

    /// A caught panic, with the stack the hook captured for it.
    pub fn panic(site: Site, message: impl Into<String>) -> Self {
        Self::new(IncidentKind::Panic, site, message)
    }

    /// Attaches the long form — a backtrace or an error chain.
    #[must_use]
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The key repeats collapse on: same kind, same run, same site line, same message.
    ///
    /// `run` is part of it because a second engine in the same process must not
    /// increment the first one's counts — the same reason [`Self::run`] exists.
    pub(crate) fn key(&self) -> (IncidentKind, u64, &'static str, String, String) {
        (
            self.kind,
            self.run,
            self.site.boundary,
            self.site.location.clone(),
            self.message.clone(),
        )
    }

    /// One line, for a log or an overlay row: `panic ×412 — frame > present at src/x.rs:9`.
    pub fn headline(&self) -> String {
        let repeats = if self.count > 1 {
            format!(" ×{}", self.count)
        } else {
            String::new()
        };
        format!(
            "{}@{}{} — {}",
            self.kind.label(),
            self.id,
            repeats,
            self.site.describe()
        )
    }
}
