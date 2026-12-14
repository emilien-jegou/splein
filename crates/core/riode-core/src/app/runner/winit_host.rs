// Responsibility: winit as a host — the one loop implementation, and the borrowed view it lends the session.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use super::imports::{
    EventSink, Host, HostEvent, HostLoop, InputEvent, Surface, SurfaceId, Waker, WindowId,
    WindowOptions,
};
use super::winit_input::WinitInput;
use super::winit_surface::WinitSurface;
use winit::event::{Event, StartCause};
use winit::event_loop::{
    ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget,
};
use winit::window::{WindowBuilder, WindowId as PlatformWindowId};

/// winit's event loop, wearing the [`HostLoop`] the runner drives.
///
/// The whole of platform one. Everything it does that core cares about is a translation: an
/// `Event` becomes a [`HostEvent`], and the borrowed view below answers the four questions core
/// cannot know. Nothing above this file names a window.
pub struct WinitHost {
    event_loop: EventLoop<()>,
}

impl WinitHost {
    /// Takes the process's display connection.
    ///
    /// Answers the platform's own error rather than panicking, so an app entry can name the cause
    /// (see [`fail_display_init`](super::fail_display_init)).
    pub fn build() -> Result<Self, winit::error::EventLoopError> {
        EventLoopBuilder::with_user_event()
            .build()
            .map(|event_loop| Self { event_loop })
    }
}

/// What the loop and the view it lends share: the routing table and the wake handle.
///
/// The table exists because a platform event names the platform's surface, while everything above
/// [`Surface`] names a [`SurfaceId`]: [`WinitView::open`] is the only writer, and it is the only
/// place that holds both.
struct Shared {
    routes: RefCell<HashMap<PlatformWindowId, SurfaceId>>,
    proxy: EventLoopProxy<()>,
}

impl HostLoop for WinitHost {
    fn waker(&self) -> Waker {
        waker_from(self.event_loop.create_proxy())
    }

    fn run(self: Box<Self>, mut on_event: EventSink) {
        let WinitHost { event_loop } = *self;
        let shared = Shared {
            routes: RefCell::new(HashMap::new()),
            proxy: event_loop.create_proxy(),
        };
        let mut input = WinitInput::default();
        event_loop
            .run(move |event, elwt| {
                let Some(event) = translate(event, &shared, &mut input) else {
                    return;
                };
                let mut view = WinitView {
                    shared: &shared,
                    elwt,
                };
                on_event(&mut view, event);
            })
            .expect("Event loop execution failed");
    }
}

/// The borrowed capability view handed to the callback for one event.
struct WinitView<'a> {
    shared: &'a Shared,
    elwt: &'a EventLoopWindowTarget<()>,
}

impl Host for WinitView<'_> {
    fn open(&mut self, _window: WindowId, options: &WindowOptions) -> Option<Arc<dyn Surface>> {
        // Every creation-time property a declaration states, in one place: a window's chrome, its
        // floor and its icon are decided before it exists, so they are attributes rather than calls
        // on a surface the loop already has.
        let mut attributes = WindowBuilder::new()
            .with_title(&options.title)
            .with_inner_size(winit::dpi::LogicalSize::new(options.width, options.height))
            .with_fullscreen(
                options
                    .fullscreen
                    .then(|| winit::window::Fullscreen::Borderless(None)),
            )
            .with_resizable(options.resizable)
            .with_visible(options.visible)
            .with_decorations(options.decorated);
        if let (Some(width), Some(height)) = (options.min_width, options.min_height) {
            attributes = attributes.with_min_inner_size(winit::dpi::LogicalSize::new(width, height));
        }
        // An icon the platform refuses is not a reason to fail the window: it is chrome.
        if let Some(icon) = &options.icon {
            attributes = attributes.with_window_icon(winit::window::Icon::from_rgba(
                icon.rgba.clone(),
                icon.width,
                icon.height,
            )
            .ok());
        }
        let window = Arc::new(attributes.build(self.elwt).ok()?);
        let native = Arc::new(WinitSurface::new(window));
        let id = native.id();
        self.shared
            .routes
            .borrow_mut()
            .insert(native.platform(), id);
        Some(native)
    }

    fn waker(&self) -> Waker {
        waker_from(self.shared.proxy.clone())
    }

    fn exit(&mut self) {
        self.elwt.exit();
    }

    fn wake_after(&mut self, at: Option<Instant>) {
        match at {
            Some(at) => self.elwt.set_control_flow(ControlFlow::WaitUntil(at)),
            None => self.elwt.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// A [`Waker`] over winit's user-event channel.
fn waker_from(proxy: EventLoopProxy<()>) -> Waker {
    Waker::new(move || {
        _ = proxy.send_event(());
    })
}

/// winit's event as the loop's vocabulary, or `None` for what core has no business seeing.
///
/// An event naming a surface core does not know is dropped here rather than upstream: it belongs to
/// a window opened by somebody else in the process, and the loop is not the right place to guess.
fn translate(event: Event<()>, shared: &Shared, input: &mut WinitInput) -> Option<HostEvent> {
    match event {
        // The one moment a surface may be made: winit hands the loop target here and nowhere else,
        // which is why the main window is opened by the loop rather than before it.
        Event::NewEvents(StartCause::Init) => Some(HostEvent::Ready),
        Event::WindowEvent { window_id, event } => {
            let surface = *shared.routes.borrow().get(&window_id)?;
            if matches!(event, winit::event::WindowEvent::Destroyed) {
                shared.routes.borrow_mut().remove(&window_id);
                return Some(HostEvent::Gone { surface });
            }
            let event: InputEvent = input.translate(&event)?;
            Some(HostEvent::Input { surface, event })
        }
        Event::UserEvent(()) => Some(HostEvent::Wake),
        Event::AboutToWait => Some(HostEvent::AboutToWait),
        Event::Resumed => Some(HostEvent::Resumed),
        Event::LoopExiting => Some(HostEvent::Exiting),
        _ => None,
    }
}
