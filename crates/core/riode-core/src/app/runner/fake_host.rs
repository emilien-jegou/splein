// Responsibility: A host with no window behind it, shared by the loop's tests — a script, and the answers a host owes core.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use super::imports::*;
use super::{FpsLimit, Runner, Session, StartupReport};
use super::boot::WindowBoot;
use super::fake_host_records::{factory, Records};
use super::surface_fake_tests::FakeSurface;
/// What the script asks the loop to do, in the words a host would use.
pub(super) enum Step {
    /// Surfaces may be made from here on.
    Ready,
    /// A view's request: `windows.show(key)`.
    Show(&'static str),
    /// A view's ask for a popup on the main window, queued the way `Windows::request_popup` takes
    /// it. `marker` is the node that asked, packed — `0` asks imperatively.
    Popup(u64),
    /// A resize for the surface opened at this index, in open order.
    Resize(usize),
    /// The platform saying a frame is owed, which is what a redraw request is.
    Draw(usize),
    /// A pointer move, a press and a release, and a typed character — the input seam itself.
    Type(usize),
    /// The surface opened at this index went away.
    Gone(usize),
    /// The quiet moment between frames.
    AboutToWait,
    /// A worker woke the loop.
    Wake,
}

/// A host with no window, no compositor and no device: a script, and a record of what it opened.
///
/// Everything the loop needs of a host is four answers, so this type is the whole claim that the seam
/// is driveable — if the runner asked for anything winit-shaped, it could not be written.
pub(super) struct FakeHost {
    pub(super) script: Vec<Step>,
    pub(super) windows: Rc<Windows>,
    pub(super) records: Rc<Records>,
    /// How many surfaces one declaration becomes here — the layer-shell case, where a bar covers
    /// every screen. One unless a test asks otherwise.
    pub(super) screens: u32,
}

impl FakeHost {
    /// The same host, covering `screens` surfaces with every declaration it opens.
    pub(super) fn repeating(mut self, screens: u32) -> Self {
        self.screens = screens;
        self
    }
}

impl FakeHost {
    pub(super) fn waker(&self) -> Waker {
        let woke = Arc::clone(&self.records.woke);
        let waker = Waker::new(move || {
            woke.fetch_add(1, Ordering::Relaxed);
        });
        *self.records.handed.borrow_mut() = Some(waker.clone());
        waker
    }

    /// The surface opened at `index`, if the script got that far.
    fn surface(&self, index: usize) -> Option<SurfaceId> {
        self.records.opened.borrow().get(index).copied()
    }

    /// Hands the loop a surface and remembers it, which is what both doors onto a host do.
    fn made(&self, surface: FakeSurface) -> Arc<dyn Surface> {
        let surface: Arc<dyn Surface> = Arc::new(surface);
        self.records.opened.borrow_mut().push(surface.id());
        self.records.surfaces.borrow_mut().push(Arc::clone(&surface));
        surface
    }
}

impl Host for FakeHost {
    fn open(&mut self, _window: WindowId, _options: &WindowOptions) -> Option<Arc<dyn Surface>> {
        Some(self.made(FakeSurface::new(Some(60_000))))
    }

    fn surfaces(&self) -> u32 {
        self.screens
    }

    fn open_popup(&mut self, request: &PopupRequest) -> Option<Arc<dyn Surface>> {
        self.records.popups.borrow_mut().push(request.clone());
        Some(self.made(FakeSurface::new(Some(60_000))))
    }

    /// It makes them, so it says so: the fake host is the one that can answer `open_popup` with a
    /// surface, and a `<popup>` that read `false` here would paint itself inline and never reach it.
    fn popup_surfaces(&self) -> bool {
        true
    }

    fn waker(&self) -> Waker {
        FakeHost::waker(self)
    }

    fn exit(&mut self) {
        self.records.exited.store(true, Ordering::Relaxed);
    }

    fn wake_after(&mut self, at: Option<Instant>) {
        self.records.slept.borrow_mut().push(at);
    }
}

impl HostLoop for FakeHost {
    fn waker(&self) -> Waker {
        FakeHost::waker(self)
    }

    fn run(self: Box<Self>, mut on_event: EventSink) {
        let mut host = *self;
        for step in std::mem::take(&mut host.script) {
            let event = match step {
                Step::Type(index) => {
                    let Some(surface) = host.surface(index) else {
                        continue;
                    };
                    for event in [
                        InputEvent::PointerMoved(Point::new(120.0, 60.0)),
                        InputEvent::PointerButton {
                            button: Button::Primary,
                            down: true,
                        },
                        InputEvent::PointerButton {
                            button: Button::Primary,
                            down: false,
                        },
                        InputEvent::Mods(Mods::default()),
                        InputEvent::Key {
                            code: KeyCode::Char('a'),
                            down: true,
                            repeat: false,
                        },
                    ] {
                        on_event(&mut host, HostEvent::Input { surface, event });
                        if host.records.exited.load(Ordering::Relaxed) {
                            return;
                        }
                    }
                    continue;
                }
                // A popup ask is queued by the view that wants one, which in a script is the test:
                // the host's job is only to say when the loop should act on it.
                Step::Popup(marker) => {
                    let dismiss = Arc::clone(&host.records.dismissed);
                    host.windows.request_popup(
                        PopupAsk::new(
                            PopupRequest::against(
                                WindowId::MAIN,
                                PopupAnchor::Rect {
                                    x: 40.0,
                                    y: 24.0,
                                    w: 96.0,
                                    h: 32.0,
                                },
                                (240, 120),
                            ),
                            Element::empty,
                        )
                        .at_node(marker)
                        .on_dismiss(move || {
                            dismiss.fetch_add(1, Ordering::Relaxed);
                        }),
                    );
                    HostEvent::AboutToWait
                }
                Step::Ready => HostEvent::Ready,
                Step::Show(key) => {
                    let Some(id) = host.windows.id(key) else {
                        continue;
                    };
                    host.windows.request(WindowRequest::Show(id));
                    HostEvent::AboutToWait
                }
                Step::Resize(index) => {
                    let Some(surface) = host.surface(index) else {
                        continue;
                    };
                    HostEvent::Input {
                        surface,
                        event: InputEvent::Resized {
                            width: 640,
                            height: 480,
                        },
                    }
                }
                Step::Draw(index) => {
                    let Some(surface) = host.surface(index) else {
                        continue;
                    };
                    HostEvent::Input {
                        surface,
                        event: InputEvent::Redraw,
                    }
                }
                Step::Gone(index) => {
                    let Some(surface) = host.surface(index) else {
                        continue;
                    };
                    HostEvent::Gone { surface }
                }
                Step::AboutToWait => HostEvent::AboutToWait,
                Step::Wake => HostEvent::Wake,
            };
            on_event(&mut host, event);
            if host.records.exited.load(Ordering::Relaxed) {
                return;
            }
        }
    }
}

/// A running session over the fake host, kept alive after the script so a test can look at what the
/// loop left behind.
pub(super) struct Fixture {
    /// The loop, behind a cell because the host hands it a `'static` callback: a session dropped with
    /// the script would release every surface itself, and any claim about what the loop let go would
    /// be about the drop instead.
    session: Rc<RefCell<Session>>,
    pub(super) windows: Rc<Windows>,
    pub(super) records: Rc<Records>,
}

impl Fixture {
    /// Builds an app over the fake host: the declarations it names, and the script it will play.
    pub(super) fn new(
        declared: &[(&'static str, WindowOptions)],
        script: Vec<Step>,
    ) -> (Self, FakeHost) {
        let mut windows = Windows::new();
        for (key, options) in declared {
            windows.declare(key, options.clone(), Rc::new(Element::empty));
        }
        let windows = Rc::new(windows);
        let boot = WindowBoot::new(Rc::clone(&windows), factory, Color::BLACK, None);
        let runner = Runner {
            boot,
            extensions: Vec::new(),
            fps_limit: FpsLimit::Auto,
            dev_console: DevConsole::Off,
            hot_reload: false,
            startup: StartupReport {
                title: "fake host".to_owned(),
                build_engine: None,
                watch_dir: None,
                started: Instant::now(),
            },
        };
        let records = Rc::new(Records::default());
        let waker = Waker::new(|| {});
        let host = FakeHost {
            script,
            windows: Rc::clone(&windows),
            records: Rc::clone(&records),
            screens: 1,
        };
        let fixture = Self {
            session: Rc::new(RefCell::new(Session::new(runner, waker))),
            windows,
            records,
        };
        (fixture, host)
    }

    /// Runs the script to its end, through the session the loop would call.
    pub(super) fn run(&self, host: FakeHost) {
        let session = Rc::clone(&self.session);
        Box::new(host).run(Box::new(move |host, event| {
            session.borrow_mut().event(host, event);
        }));
    }
}
