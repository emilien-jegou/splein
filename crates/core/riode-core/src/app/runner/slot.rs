// Responsibility: One window's share of the event loop — its surface, engine, backend, input state and pacing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::clipboard::OsClipboardSync;
use super::imports::InputEvent;
use super::cursor::sync_cursor_icon;
use super::frame_flow::{drive_frame, FrameOutcome};
use super::pacing::{compute_jit_wake, compute_target_interval};
use super::pointer::PointerBridge;
use super::text_input::sync_text_input;
use super::window_input::{handle_window_input, DragState, LoopInputs};
use super::Backend;
use super::FpsLimit;
use crate::app::extension::AppExtension;
use crate::app::surface::Surface;
use crate::app::window::WindowId;
use crate::input::CursorIcon;
use crate::runtime::Engine;

/// How long a quiet window sleeps before the loop looks at it again.
///
/// The loop has one `ControlFlow` for every window, so this is the granularity at which an idle hook
/// on a sleeping window is noticed.
const IDLE_POLL: Duration = Duration::from_millis(500);

/// How long after the last event a window counts as idle, and its extensions get a turn.
const IDLE_AFTER: Duration = Duration::from_millis(300);

/// What a window event means for the loop.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum SlotEvent {
    /// Nothing the loop has to act on.
    Quiet,
    /// A frame is due now: the platform asked for one.
    Present,
    /// A frame is owed, but not from this event — the loop requests it on its next quiet moment.
    Wants,
    /// The window asked to close.
    Close,
}

/// What one window wants the loop to do next.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    /// It has asked for a frame; the request is already queued with the platform.
    Due,
    /// It will ask for one at this moment.
    Wake(Instant),
    /// A frame is still owed but the window has been quiet long enough for its extensions' idle work.
    Idle,
    /// Nothing pending, and it heard from the user too recently to count as idle.
    Quiet,
}

/// What a slot is: a declared window, or a popup hanging off one.
///
/// The loop draws both with the same machinery — a surface, an engine, a backend and a pointer — and
/// they differ in exactly two ways, both of them here: a popup has no declaration of its own, and it
/// dies with the window it belongs to.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum SlotOwner {
    /// A declared window.
    Window(WindowId),
    /// A popup, and the window whose runtime it shares and whose life it shares.
    Popup {
        /// The window it hangs off.
        parent: WindowId,
        /// The node in that window's tree that asked, packed, or `0` for an imperative ask.
        marker: u64,
    },
}

impl SlotOwner {
    /// The declaration this slot belongs to — the window itself, or the window a popup hangs off.
    pub(crate) fn window(self) -> WindowId {
        match self {
            Self::Window(id) => id,
            Self::Popup { parent, .. } => parent,
        }
    }
}

/// A window the boot has already built: the pieces a [`WindowSlot`] is made of.
///
/// A value rather than a long argument list, because every one of these comes from the same place —
/// [`super::boot::WindowBoot::open`] — and a slot is nothing but the bundle with the loop's state
/// attached.
pub(crate) struct OpenedWindow {
    /// What it is: a declared window, or a popup on one.
    pub(crate) owner: SlotOwner,
    /// The native surface.
    pub(crate) surface: Arc<dyn Surface>,
    /// The engine laying out into it, with its own runtime.
    pub(crate) engine: Engine,
    /// The rasterizer presenting into it.
    pub(crate) backend: Box<dyn Backend>,
    /// Whether it was created hidden, waiting for its first frame to be ready.
    pub(crate) hidden: bool,
    /// What to tell the app when this surface is dismissed from outside. A popup's, never a window's.
    pub(crate) dismiss: Option<std::rc::Rc<dyn Fn()>>,
}

/// One window: the surface, the engine laying out into it, and everything the runner keeps per window.
///
/// The state that used to be a `let mut` in the event loop closure lives here instead, one set per
/// window: the pointer bridge (per surface, because its coordinates are), the drag being hovered, the
/// cursor icon it last set, the IME permission and caret area, the copy-out clipboard mirror, the
/// pending resize, and the pacing clocks. None of it can be shared — a pointer position belongs to one
/// surface, and a frame clock that mixed two windows would pace neither.
pub(crate) struct WindowSlot {
    /// The native surface.
    pub(crate) surface: Arc<dyn Surface>,
    /// The engine laying out into it, with its own runtime.
    pub(crate) engine: Engine,
    /// The rasterizer presenting into it.
    pub(crate) backend: Box<dyn Backend>,
    /// Whether this slot is a window or a popup, and which declaration it belongs to.
    pub(crate) owner: SlotOwner,
    pointer: PointerBridge,
    drag: DragState,
    cursor: CursorIcon,
    ime_allowed: bool,
    ime_area: Option<[f32; 4]>,
    clipboard: OsClipboardSync,
    pending_resize: Option<(u32, u32)>,
    /// When this window last heard from the user, for the idle hook.
    last_activity: Instant,
    /// When it last presented, the anchor the frame budget is measured from.
    last_present: Instant,
    redraw_pending: bool,
    avg_compute: Duration,
    interval: Option<Duration>,
    /// Whether the window is still waiting to be shown, because it was declared hidden.
    hidden: bool,
    /// What to tell the app when the host dismisses this surface; `None` for a window.
    dismiss: Option<std::rc::Rc<dyn Fn()>>,
}

impl WindowSlot {
    /// Attaches the loop's per-window state to a window the boot built.
    #[must_use]
    pub(crate) fn new(opened: OpenedWindow, fps_limit: FpsLimit) -> Self {
        let interval = compute_target_interval(fps_limit, opened.surface.as_ref());
        opened.surface.request_redraw();
        Self {
            owner: opened.owner,
            surface: opened.surface,
            engine: opened.engine,
            backend: opened.backend,
            pointer: PointerBridge::new(),
            drag: DragState::default(),
            cursor: CursorIcon::Default,
            ime_allowed: false,
            ime_area: None,
            clipboard: OsClipboardSync::new(),
            pending_resize: None,
            last_activity: Instant::now(),
            last_present: Instant::now(),
            redraw_pending: true,
            avg_compute: Duration::from_millis(2),
            interval,
            hidden: opened.hidden,
            dismiss: opened.dismiss,
        }
    }

    /// Folds one window event in: input, the clipboard chords, the file drag, then the window's verdict.
    pub(crate) fn event(
        &mut self,
        input: &InputEvent,
        extensions: &mut Vec<Box<dyn AppExtension>>,
    ) -> SlotEvent {
        self.last_activity = Instant::now();
        let mut inputs = LoopInputs::new(
            &mut self.pointer,
            &mut self.engine,
            self.surface.as_ref(),
            &mut self.clipboard,
            extensions,
        );
        if handle_window_input(&mut inputs, &mut self.drag, input) {
            self.redraw_pending = true;
        }
        self.refuse_drag_out();
        self.cursor = sync_cursor_icon(self.surface.as_ref(), &self.engine, self.cursor);
        match input {
            InputEvent::Close => SlotEvent::Close,
            InputEvent::Resized { width, height } => {
                self.pending_resize = Some(((*width).max(1), (*height).max(1)));
                SlotEvent::Wants
            }
            // The physical size may be unchanged while the ratio moves (a drag between two monitors
            // of the same resolution), so the logical viewport is recomputed and a frame is forced.
            InputEvent::Rescale => {
                let size = self.surface.size();
                self.pending_resize = Some((size.0.max(1), size.1.max(1)));
                SlotEvent::Wants
            }
            InputEvent::Redraw => SlotEvent::Present,
            _ => SlotEvent::Quiet,
        }
    }

    /// Runs one frame and reports what it cost and whether another is owed.
    pub(crate) fn redraw(&mut self, extensions: &mut Vec<Box<dyn AppExtension>>) -> FrameOutcome {
        // Before the frame, so a drop is handled by the view in the frame it landed.
        self.drag.publish(&self.engine);
        let frame = drive_frame(
            self.surface.as_ref(),
            &mut self.engine,
            &mut *self.backend,
            extensions,
            self.pending_resize.take(),
        );
        self.avg_compute = self.avg_compute.mul_f32(0.8) + frame.compute.mul_f32(0.2);
        // Layout may have moved content under the pointer this frame.
        self.cursor = sync_cursor_icon(self.surface.as_ref(), &self.engine, self.cursor);
        (self.ime_allowed, self.ime_area) =
            sync_text_input(self.surface.as_ref(), &self.engine, self.ime_allowed, self.ime_area);
        self.last_present = Instant::now();
        self.redraw_pending = frame.wants_redraw || self.engine.has_active_motion();
        // Key events dispatched inside this frame may have set the internal clipboard (Ctrl+C):
        // push on change, fail-soft when there is no OS clipboard to take it.
        self.clipboard.sync(&self.engine);
        // A window declared `visible: false` exists for the API's sake until this moment, which is
        // the first one where there is content to show.
        if std::mem::take(&mut self.hidden) {
            self.surface.set_visible(true);
        }
        frame
    }

    /// What this window wants the loop to do, and when.
    ///
    /// The loop keeps the earliest answer across every window and hands it to
    /// `ControlFlow::WaitUntil`, which is how N windows share one timer without one starving another.
    pub(crate) fn pace(&mut self, now: Instant) -> Pace {
        if self.redraw_pending {
            let Some(interval) = self.interval else {
                self.surface.request_redraw();
                return Pace::Due;
            };
            let wake = compute_jit_wake(self.last_present, interval, self.avg_compute);
            if now >= wake {
                self.surface.request_redraw();
                Pace::Due
            } else {
                Pace::Wake(wake)
            }
        } else if self.last_activity.elapsed() >= IDLE_AFTER {
            Pace::Idle
        } else {
            Pace::Quiet
        }
    }

    /// How long a sleeping window may be ignored before it is looked at again.
    #[must_use]
    pub(crate) fn idle_poll(&self, now: Instant) -> Instant {
        now + IDLE_POLL
    }

    /// Reports a drag this view asked for and drops it, because a winit window cannot start one.
    ///
    /// `winit` has no drag source at all — no `start_drag`, no data source, no serial to pass — so
    /// there is nothing honest to do with the request. Reporting it beats a silent no-op: an app that
    /// wired a draggable row needs to know the gesture is not leaving the window on this backend, and
    /// the wayland layer-shell host is where it does.
    fn refuse_drag_out(&mut self) {
        let Some(payload) = self.engine.runtime().borrow_mut().take_drag_out() else {
            return;
        };
        tracing::warn!(
            "riode: a drag of {:?} cannot leave a winit window — winit exposes no drag source; \
             the Wayland layer-shell host serves it (see `roadmap/drag-out.md`)",
            payload.mime_types()
        );
    }

    /// The declaration this slot belongs to: the window, or the window a popup hangs off.
    pub(crate) fn window(&self) -> WindowId {
        self.owner.window()
    }

    /// The marker of the node that asked for this popup, or `None` for a window and an imperative ask.
    pub(crate) fn marker(&self) -> Option<u64> {
        match self.owner {
            SlotOwner::Popup { marker, .. } if marker != 0 => Some(marker),
            _ => None,
        }
    }

    /// Tells the app this surface went away, if it asked to be told.
    pub(crate) fn note_dismissed(&mut self) {
        if let Some(dismiss) = self.dismiss.take() {
            dismiss();
        }
    }

    /// Records that a frame is owed, without asking the platform for one yet.
    ///
    /// A resize is the caller: the platform already sent the event that will draw it, so requesting a
    /// second redraw would put two frames in flight for one resize.
    pub(crate) fn mark_redraw_pending(&mut self) {
        self.redraw_pending = true;
    }

    /// Asks the window for a frame.
    pub(crate) fn request_redraw(&self) {
        self.surface.request_redraw();
    }
}
