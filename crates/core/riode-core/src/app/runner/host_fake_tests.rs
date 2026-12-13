// Responsibility: Proof that a host other than winit drives the loop — two surfaces opened, one resized, one gone.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use super::imports::*;
use super::{
    Backend, BackendStartupInfo, FpsLimit, Present, PresentOutcome, PresentReport, Runner, Session,
    StartupReport,
};
use super::boot::WindowBoot;
use super::surface_fake_tests::FakeSurface;

/// Frames the fake rasterizer was handed. A `static` because a backend factory is a plain `fn` and
/// a value has nowhere to live: one test process, one counter.
static PRESENTED: AtomicUsize = AtomicUsize::new(0);

/// A rasterizer that rasterizes nothing.
///
/// Presenting is where a device would be, and the loop's job is to call it once per due frame — so a
/// counter here is the whole proof that a frame travelled the real path.
struct FakeBackend;

impl Backend for FakeBackend {
    fn resize(&mut self, _width: u32, _height: u32) {}

    fn tag(&self) -> &'static str {
        "fake"
    }

    fn startup_info(&self) -> BackendStartupInfo {
        BackendStartupInfo {
            renderer: self.tag().to_owned(),
            ..BackendStartupInfo::default()
        }
    }

    fn present(&mut self, _frame: Present<'_>) -> Result<PresentOutcome, BackendError> {
        PRESENTED.fetch_add(1, Ordering::Relaxed);
        Ok(PresentOutcome::Presented(PresentReport::default()))
    }
}

/// The backend factory the boot calls.
fn factory(
    _surface: Arc<dyn Surface>,
    _width: u32,
    _height: u32,
) -> Result<Box<dyn Backend>, BackendError> {
    Ok(Box::new(FakeBackend))
}

/// What the script asks the loop to do, in the words a host would use.
enum Step {
    /// Surfaces may be made from here on.
    Ready,
    /// A view's request: `windows.show(key)`.
    Show(&'static str),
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

/// A host with no window, no compositor and no device: a script, and a list of what it opened.
///
/// Everything the loop needs of a host is four answers, so this type is the whole claim that the
/// seam is driveable — if the runner asked for anything winit-shaped, it could not be written.
struct FakeHost {
    script: Vec<Step>,
    windows: Rc<Windows>,
    opened: Rc<RefCell<Vec<SurfaceId>>>,
    exited: Arc<AtomicBool>,
    woke: Arc<AtomicUsize>,
    /// The last wake handle the loop asked this host for, so a test can pull it afterwards.
    handed: Rc<RefCell<Option<Waker>>>,
    slept_until: Rc<RefCell<Vec<Option<Instant>>>>,
}

impl FakeHost {
    fn waker(&self) -> Waker {
        let woke = Arc::clone(&self.woke);
        let waker = Waker::new(move || {
            woke.fetch_add(1, Ordering::Relaxed);
        });
        *self.handed.borrow_mut() = Some(waker.clone());
        waker
    }
}

impl Host for FakeHost {
    fn open(&mut self, _options: &WindowOptions) -> Option<Arc<dyn Surface>> {
        let surface: Arc<dyn Surface> = Arc::new(FakeSurface::new(Some(60_000)));
        self.opened.borrow_mut().push(surface.id());
        Some(surface)
    }

    fn waker(&self) -> Waker {
        FakeHost::waker(self)
    }

    fn exit(&mut self) {
        self.exited.store(true, Ordering::Relaxed);
    }

    fn wake_after(&mut self, at: Option<Instant>) {
        self.slept_until.borrow_mut().push(at);
    }
}

impl HostLoop for FakeHost {
    fn waker(&self) -> Waker {
        FakeHost::waker(self)
    }

    fn run(self: Box<Self>, mut on_event: EventSink) {
        let mut host = *self;
        let script = std::mem::take(&mut host.script);
        for step in script {
            let event = match step {
                Step::Ready => HostEvent::Ready,
                Step::Show(key) => {
                    let Some(id) = host.windows.id(key) else {
                        continue;
                    };
                    host.windows.request(WindowRequest::Show(id));
                    HostEvent::AboutToWait
                }
                Step::Resize(index) => {
                    let Some(surface) = host.opened.borrow().get(index).copied() else {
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
                    let Some(surface) = host.opened.borrow().get(index).copied() else {
                        continue;
                    };
                    HostEvent::Input {
                        surface,
                        event: InputEvent::Redraw,
                    }
                }
                Step::Type(index) => {
                    let Some(surface) = host.opened.borrow().get(index).copied() else {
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
                        if host.exited.load(Ordering::Relaxed) {
                            return;
                        }
                    }
                    continue;
                }
                Step::Gone(index) => {
                    let Some(surface) = host.opened.borrow().get(index).copied() else {
                        continue;
                    };
                    HostEvent::Gone { surface }
                }
                Step::AboutToWait => HostEvent::AboutToWait,
                Step::Wake => HostEvent::Wake,
            };
            on_event(&mut host, event);
            if host.exited.load(Ordering::Relaxed) {
                return;
            }
        }
    }
}

/// Runs a two-window app on the fake host, with nothing native behind it.
#[test]
fn a_second_host_drives_the_loop_without_a_window() {
    let mut windows = Windows::new();
    windows.declare(
        "main",
        WindowOptions::new("Main", 800, 600),
        Rc::new(Element::empty),
    );
    windows.declare(
        "settings",
        WindowOptions::new("Settings", 480, 360),
        Rc::new(Element::empty),
    );
    let windows = Rc::new(windows);

    let boot = WindowBoot::new(Rc::clone(&windows), factory, Color::BLACK, None);
    let runner = Runner {
        boot,
        extensions: Vec::new(),
        fps_limit: FpsLimit::Auto,
        dev_console: DevConsole::Off,
        hot_reload: false,
        startup: StartupReport {
            title: "two windows".to_owned(),
            build_engine: None,
            watch_dir: None,
            started: Instant::now(),
        },
    };

    let exited = Arc::new(AtomicBool::new(false));
    let woke = Arc::new(AtomicUsize::new(0));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let slept = Rc::new(RefCell::new(Vec::new()));
    let handed = Rc::new(RefCell::new(None));

    let host = Box::new(FakeHost {
        script: vec![
            Step::Ready,
            Step::Show("settings"),
            Step::AboutToWait,
            Step::Wake,
            Step::Resize(0),
            Step::Resize(1),
            Step::Draw(0),
            Step::Draw(1),
            Step::Type(0),
            Step::AboutToWait,
            Step::Gone(0),
            Step::Gone(1),
        ],
        windows: Rc::clone(&windows),
        opened: Rc::clone(&opened),
        exited: Arc::clone(&exited),
        woke: Arc::clone(&woke),
        handed: Rc::clone(&handed),
        slept_until: Rc::clone(&slept),
    });

    let waker = host.waker();
    let mut session = Session::new(runner, waker);
    host.run(Box::new(move |host, event| session.event(host, event)));

    let opened = opened.borrow().clone();
    assert_eq!(opened.len(), 2, "main, and the one a view asked for");
    assert_ne!(opened[0], opened[1], "each window routes by its own surface");
    assert!(windows.decl(WindowId::MAIN).is_some(), "the host did not own the set");
    assert!(PRESENTED.load(Ordering::Relaxed) > 0, "a frame was presented");
    assert!(!slept.borrow().is_empty(), "the quiet moment asked when to wake");
    // The handle the loop took from the host is the one a worker would keep: calling it has to reach
    // the host's own channel, or a signal written off the loop thread would never draw.
    let waker = handed.borrow().clone().expect("the loop asked for a wake handle");
    waker.wake();
    assert_eq!(
        woke.load(Ordering::Relaxed),
        1,
        "a wake reached the host through the handle the loop handed out"
    );
    assert!(
        exited.load(Ordering::Relaxed),
        "the last close ends the loop through the host"
    );
    assert!(
        windows.open_keys().is_empty(),
        "every window it opened is recorded as closed"
    );
}
