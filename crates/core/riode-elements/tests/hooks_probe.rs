// Responsibility: Proof that `use_window_size()` and `use_clipboard()` reach the engine's own facts.

//! Both hooks are one field on the runtime and one method each, and both can fail silently in the
//! same way: a signal nobody writes reports its seeded value forever, and a queued clipboard write
//! nobody drains is a Copy button that copies nothing. So a view here is a real component with a
//! real engine: the hook's value is read after a resize, and the copied text is read back out of
//! the engine's own clipboard after a frame.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, Viewport};
use riode_core::reactive::{use_clipboard, use_window_size, Clipboard, Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_elements::group::group;

/// The handles a component body captured, so the test can read them after the fact.
#[derive(Default)]
struct Captured {
    window: Option<Signal<Viewport>>,
    clipboard: Option<Clipboard>,
}

fn harness() -> (Engine, Rc<RefCell<Captured>>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let captured = Rc::new(RefCell::new(Captured::default()));
    let sink = Rc::clone(&captured);
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        let mut out = sink.borrow_mut();
        out.window = Some(use_window_size());
        out.clipboard = Some(use_clipboard());
        group()
            .col()
            .w(Size::Fixed(320.0))
            .h(Size::Fixed(120.0))
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 320, 120);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, captured)
}

#[test]
fn the_window_hook_reports_the_frame_it_is_drawn_in() {
    let (mut engine, captured) = harness();
    let window = captured.borrow().window.clone().expect("the hook ran");
    assert_eq!(window.get(), Viewport::new(320.0, 120.0, 1.0));
    engine.resize(800, 600);
    engine.set_scale_factor(2.0);
    assert_eq!(
        window.get(),
        Viewport::new(800.0, 600.0, 2.0),
        "a resize and a density change both have to reach the signal the view holds"
    );
}

#[test]
fn a_clipboard_write_lands_in_the_engines_clipboard() {
    let (mut engine, captured) = harness();
    let clipboard = captured.borrow().clipboard.clone().expect("the hook ran");
    assert_eq!(engine.clipboard_content(), None, "nothing copied yet");
    clipboard.write("https://riode.dev/invite/abc");
    // The queue is drained at the top of the next frame, which is also what pushes it to the OS.
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        engine.clipboard_content().as_deref(),
        Some("https://riode.dev/invite/abc"),
        "a copy the view asked for has to reach the engine's clipboard"
    );
}
