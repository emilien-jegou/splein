// Responsibility: Proof that a window is declared, asked for, drained and published as the app describes.

use super::{OpenWindows, WindowIcon, WindowId, WindowOptions, WindowRequest, Windows};
use super::super::config::AppConfig;
use crate::dsl::Element;
use crate::reactive::{Cx, ReactiveRuntime, Signal};
use std::cell::RefCell;
use std::rc::Rc;

fn empty_root() -> Rc<dyn Fn() -> Element> {
    Rc::new(Element::empty)
}

fn hub() -> Windows {
    let mut windows = Windows::new();
    windows.declare(
        "main",
        WindowOptions::new("Aurora", 800, 600),
        empty_root(),
    );
    windows.declare(
        "settings",
        WindowOptions::new("Settings", 480, 360),
        empty_root(),
    );
    windows
}

/// The main window is index 0, and a key resolves to the declaration it names.
#[test]
fn main_is_first_and_keys_resolve() {
    let windows = hub();
    assert_eq!(windows.id("main"), Some(WindowId::MAIN));
    assert_eq!(windows.id("main").map(WindowId::index), Some(0));
    assert_eq!(windows.id("settings").map(WindowId::index), Some(1));
    assert_eq!(windows.id("nope"), None);
    assert_eq!(
        windows.decl(WindowId::MAIN).map(|decl| decl.key),
        Some("main")
    );
    assert_eq!(windows.decls().len(), 2);
}

/// A key declared twice keeps the first: a key that resolved to two windows would make `show` a
/// coin toss.
#[test]
fn a_duplicate_key_keeps_the_first_declaration() {
    let mut windows = hub();
    let second = windows.declare(
        "settings",
        WindowOptions::new("Other settings", 1, 1),
        empty_root(),
    );
    assert_eq!(second, WindowId(1));
    assert_eq!(windows.decls().len(), 2);
    assert_eq!(
        windows.decl(second).map(|decl| decl.options.title.clone()),
        Some("Settings".to_string())
    );
}

/// Requests queue in order and are drained once: a view asks, the loop acts, nobody repeats.
#[test]
fn requests_queue_and_drain_once() {
    let windows = hub();
    let settings = windows.id("settings").expect("declared");
    windows.request(WindowRequest::Show(settings));
    windows.request(WindowRequest::Hide(WindowId::MAIN));
    assert_eq!(
        windows.take_requests(),
        vec![
            WindowRequest::Show(settings),
            WindowRequest::Hide(WindowId::MAIN)
        ]
    );
    assert!(windows.take_requests().is_empty());
}

/// The open set answers in declaration order, and only a real change is reported as one — a signal
/// written for a request that changed nothing would rebuild every view reading it.
#[test]
fn the_open_set_is_ordered_and_reports_changes() {
    let windows = hub();
    let settings = windows.id("settings").expect("declared");
    assert!(windows.note_open(settings, true));
    assert!(!windows.note_open(settings, true));
    assert!(windows.note_open(WindowId::MAIN, true));
    assert_eq!(windows.open_keys(), vec!["main", "settings"]);
    assert!(windows.note_open(WindowId::MAIN, false));
    assert!(!windows.note_open(WindowId::MAIN, false));
    assert_eq!(windows.open_keys(), vec!["settings"]);
    assert!(windows.is_open(settings));
}

/// A handle built over a runtime with the app's declarations asks for a declared key, refuses an
/// undeclared one, and reads the published set reactively.
#[test]
fn the_hook_asks_and_reads_the_published_set() {
    let windows = Rc::new(hub());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().set_windows(Rc::clone(&windows));
    let cx = Cx::new(Rc::clone(&runtime));

    let (asked, refused, before) = cx.enter_keyed("root", || {
        let handle = crate::reactive::use_window();
        (
            handle.show("settings"),
            handle.show("settigns"),
            handle.is_open("settings"),
        )
    });
    assert!(asked, "a declared key queues a request");
    assert!(!refused, "an undeclared key is refused rather than silently queued");
    assert!(!before, "nothing is open until the loop acts");
    assert_eq!(
        windows.take_requests(),
        vec![WindowRequest::Show(WindowId(1))]
    );

    // The loop's half: open it, then publish. A window that asked for the signal gets it.
    let open = windows.id("settings").expect("declared");
    windows.note_open(open, true);
    let signal: Signal<OpenWindows> = runtime
        .borrow()
        .windows_slot()
        .expect("the hook installed a signal");
    signal.set(OpenWindows::new(windows.open_keys()));

    let now = cx.enter_keyed("later", || crate::reactive::use_window());
    assert!(now.is_open("settings"));
    assert!(!now.is_open("main"));
    assert_eq!(now.open().keys(), &["settings"]);
    assert_eq!(now.declared(), vec!["main", "settings"]);
}

/// A declared window carries the options the loop builds it from.
#[test]
fn options_are_normalised_at_declaration() {
    let options = WindowOptions::new("Settings", 0, 0);
    assert_eq!((options.width, options.height), (1, 1));
    assert!(options.resizable, "a window is resizable unless said otherwise");
    assert!(options.visible, "a window appears unless said otherwise");
    assert!(!options.fullscreen);
}

/// A window's chrome is a declaration, not a call on a live surface: the default is a framed,
/// floorless window, and an app opts out of each part explicitly.
#[test]
fn the_default_window_is_decorated_and_floorless() {
    let options = WindowOptions::new("Main", 800, 600);
    assert!(options.decorated, "a window is framed unless it says otherwise");
    assert_eq!(options.min_width, None, "no floor unless one is asked for");
    assert_eq!(options.min_height, None);
    assert_eq!(options.icon, None, "no icon unless one is given");
}

/// An icon states its own size, so a buffer of the wrong length is refused where it is built rather
/// than at a platform call that answers differently on each one.
#[test]
fn an_icon_checks_its_buffer() {
    let icon = WindowIcon::new(2, 2, vec![0u8; 16]).expect("2x2 RGBA is sixteen bytes");
    assert_eq!((icon.width, icon.height), (2, 2));
    assert_eq!(icon.rgba.len(), 16);

    assert_eq!(WindowIcon::new(2, 2, vec![0u8; 15]), None, "a short buffer");
    assert_eq!(WindowIcon::new(2, 2, vec![0u8; 17]), None, "a long one");
    assert_eq!(WindowIcon::new(0, 2, Vec::new()), None, "an empty one");
}

/// What the builder is told reaches the declaration the loop opens: one path from `App::config()` to
/// `WindowOptions`, so a property cannot be honoured for the main window and dropped for a second.
#[test]
fn the_builder_reaches_the_main_windows_options() {
    let icon = WindowIcon::new(1, 1, vec![0, 0, 0, 255]).expect("1x1 RGBA");
    let options = AppConfig::new()
        .min_size(480, 320)
        .decorations(false)
        .window_icon(icon.clone())
        .main_options();

    assert_eq!((options.min_width, options.min_height), (Some(480), Some(320)));
    assert!(!options.decorated);
    assert_eq!(options.icon, Some(icon));
}
