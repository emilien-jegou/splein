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
    ///
    /// The declaration is named because a host may need to say which one a surface belongs to: a popup
    /// hangs off a *window*, and the loop asks for it by name rather than by surface — a menu opened
    /// from a bar on three screens belongs to the bar, not to one of its surfaces.
    fn open(&mut self, window: WindowId, options: &WindowOptions) -> Option<Arc<dyn Surface>>;

    /// Makes a popup surface parented to a window, or answers `None` when the platform has no such thing.
    ///
    /// A host that cannot draw one need not write anything: the default is `None`, and a caller above
    /// answers it by painting the popup as an overlay inside the parent's rect. That fallback cannot
    /// leave the window, which is the whole reason this member exists — but it is a picture, not a crash.
    fn open_popup(&mut self, request: &PopupRequest) -> Option<Arc<dyn Surface>> {
        let _ = request;
        None
    }

    /// How many surfaces one declaration becomes on this host.
    ///
    /// One, for a window: a window is a thing a person moves, and a second surface would not be the
    /// same window. A layer shell covering every output is the case that answers more — the app is
    /// one bar, every screen shows it, and a screen has its own size, so each surface is laid out
    /// separately. Core builds that many slots for the one declaration, each with its own runtime,
    /// its own engine and its own backend, all of them showing the declaration's root.
    ///
    /// A host that answers `n` is asked to [`open`](Self::open) `n` times per declaration, in order,
    /// and each answer is one surface. Nothing else in the seam changes: an event names a surface, so
    /// the third screen's pointer needs no new event and no new shape.
    fn surfaces(&self) -> u32 {
        1
    }

    /// Whether [`Self::open_popup`] has an answer to give.
    ///
    /// Not the same question twice: `open_popup` is asked when a popup is wanted and names one
    /// surface, and this is asked before the declaration is built, by a view that has to know which
    /// of two shapes to lower itself to — a surface of its own, or the overlay inside the parent that
    /// the DSL builds. The default is `false`, because a host that writes neither member has no
    /// popup path, and a view that guessed otherwise would paint nothing at all.
    ///
    /// `false` is a promise of a picture, not of an absence: the fallback is what every host gets for
    /// free, and it holds the popup inside the window it belongs to.
    fn popup_surfaces(&self) -> bool {
        false
    }

    /// A handle that wakes this loop from anywhere.
    fn waker(&self) -> Waker;

    /// Ends the loop once the current event is done.
    fn exit(&mut self);

    /// Sleeps until `at`, or until something wakes the loop when `at` is `None`.
    fn wake_after(&mut self, at: Option<Instant>);

    /// Hands a drag this app queued out to the platform, from the surface it started on.
    ///
    /// A view asks to drag a row out (`use_drag_out`), and the payload lands in the window's runtime
    /// because a view owns no platform object. The loop is where it leaves: the serial a drag begins
    /// at exists only in the press that started it, and the host is the only thing that saw that
    /// press — which is why this member takes the payload rather than a serial.
    ///
    /// `false` is the honest default and winit's answer: a winit window has no drag source, so
    /// nothing leaves it. A host that answers `true` has taken the payload and serves it.
    fn drag_out(&mut self, _surface: SurfaceId, _payload: DragPayload) -> bool {
        false
    }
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
