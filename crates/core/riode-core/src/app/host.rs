// Responsibility: The loop's vocabulary — the events a host hands core, and the four things core asks of one.

use super::imports::*;

/// A wake handle a host can hand out freely.
///
/// The loop's runtime keeps one per window: a signal written on a worker thread, a finished task or
/// the terminal's key reader all need to say "there is work" from somewhere that is not the loop
/// thread. A `Waker` is that one call and nothing else — no window, no surface, no proxy type an
/// embedder has to name.
#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    /// Wraps whatever the host does to wake its loop.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    /// Asks the host for one pass over its loop.
    pub fn wake(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Waker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Waker")
    }
}

/// One thing that happened, in the loop's words rather than a windowing system's.
///
/// This is the whole of what a host says. Everything above it — which window a frame belongs to,
/// what a close means, when to sleep — is core's, so a second host reuses those decisions instead
/// of writing them again.
pub enum HostEvent {
    /// The host can make surfaces now. Whatever it hands out later, it can hand out from here on.
    Ready,
    /// A surface the OS had withdrawn is available again (a resume, a remap). Asks for a frame.
    Resumed,
    /// Something outside the loop needs a pass: a worker, a task, a console key.
    Wake,
    /// Between frames. The moment requests are drained and the host is told when to wake up.
    AboutToWait,
    /// Input for one surface.
    Input {
        /// The surface the event names.
        surface: SurfaceId,
        /// The event itself, in riode's words.
        event: InputEvent,
    },
    /// A surface is gone: the user closed it, or the OS withdrew it.
    Gone {
        /// The surface that went away.
        surface: SurfaceId,
    },
    /// The loop is ending.
    Exiting,
}

/// What core asks of a host, borrowed for the length of one callback.
///
/// Deliberately small. A host supplies a surface, a wake handle, an exit and a sleep — the four
/// things core cannot know — and the loop above it stays the same for a window manager, a layer
/// shell and an activity that the OS pauses.
pub trait Host {
    /// Makes a surface for a declaration, or answers `None` when the platform refuses one.
    fn open(&mut self, options: &WindowOptions) -> Option<Arc<dyn Surface>>;

    /// A handle that wakes this loop from anywhere.
    fn waker(&self) -> Waker;

    /// Ends the loop once the current event is done.
    fn exit(&mut self);

    /// Sleeps until `at`, or until something wakes the loop when `at` is `None`.
    fn wake_after(&mut self, at: Option<Instant>);
}

/// What a host calls for each event: the borrowed view, and the event.
pub type EventSink = Box<dyn FnMut(&mut dyn Host, HostEvent)>;

/// The loop a host owns, and the callback core hands it.
///
/// Separate from [`Host`] because the two cannot be one type: the host is borrowed mutably for the
/// duration of its own loop, so the callback is called with a short-lived view rather than with the
/// loop itself. A runner builds the host, builds a [`Session`](crate::app::runner::Session), and
/// passes the session as the callback — `host.run(Box::new(move |host, event| session.event(host,
/// event)))`.
pub trait HostLoop {
    /// A handle that wakes this loop from anywhere, valid before the loop starts.
    fn waker(&self) -> Waker;

    /// Drives the loop, calling `on_event` for each [`HostEvent`] and ending when the host exits.
    fn run(self: Box<Self>, on_event: EventSink);
}
