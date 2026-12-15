// Responsibility: Gate that `<popup>` lowers from the `view!` macro into the one request the loop can open.

//! The macro has to answer "what is this tag?" before it lowers a single attribute, and `<popup>` is the
//! second runtime element — it lowers by its item (`dsl::popup`), keeps its children as segments, and
//! hands them back through a factory. This file proves the lowering an author writes, not the loop that
//! answers it (`popup_fake_tests` in core covers that) and not the leaf's own rules (`dsl/popup_tests`).

use std::cell::RefCell;
use std::rc::Rc;

use riode::app::popup::{PopupAnchor, PopupSide};
use riode::app::window::{WindowId, WindowOptions, Windows};
use riode::dsl::Element;
use riode::prelude::*;
use riode::reactive::ReactiveRuntime;
use riode::runtime::Engine;

thread_local! {
    /// Set by the dismissal callback the tag carries, so the test can prove the closure survived the
    /// lowering rather than being dropped on the floor.
    static DISMISSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The popup's content, as one box: a surface is one rectangle, so the tag refuses a list.
mod menu {
    use super::*;

    #[component]
    pub fn Rename() -> impl IntoElement {
        view! {
            <popup
                anchor={PopupAnchor::Rect {
                    x: 40.0,
                    y: 16.0,
                    w: 120.0,
                    h: 28.0,
                }}
                side="above"
                shift={(0.0, -8.0)}
                w=240
                h=180
                dismiss={move || DISMISSED.with(|flag| flag.set(true))}
            >
                <col gap=2>
                    <text>"Rename"</text>
                </col>
            </popup>
        }
    }
}

/// The app the popup is asked from: declarations published, a window id, no surface.
fn app() -> (Rc<RefCell<ReactiveRuntime>>, Rc<Windows>) {
    let mut windows = Windows::new();
    windows.declare(
        "main",
        WindowOptions::new("Main", 800, 600),
        Rc::new(Element::empty),
    );
    // The host this probe stands in for makes popup surfaces, which is the shape whose ask carries the
    // placement. What the tag lowers to when it cannot is `dsl/popup_tests`' own subject.
    windows.set_popup_surfaces(true);
    let windows = Rc::new(windows);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().set_windows(Rc::clone(&windows));
    runtime.borrow_mut().set_window_id(WindowId::MAIN);
    (runtime, windows)
}

#[test]
fn the_tag_lowers_into_one_popup_ask() {
    let (runtime, windows) = app();
    let cx = Cx::new(Rc::clone(&runtime));
    runtime.borrow_mut().begin_build_window();
    let root = cx.enter_keyed("root", || menu::Rename().into_element());
    runtime.borrow_mut().end_build_window(true);
    let _engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(300)
        .call();

    let asked = windows.take_popup_requests();
    assert_eq!(asked.len(), 1, "one `<popup>`, one surface");
    let ask = &asked[0];
    assert_eq!(ask.request.parent, WindowId::MAIN);
    assert_eq!(
        ask.request.side,
        PopupSide::Above,
        "`side=\"above\"` reached the request"
    );
    assert_eq!(ask.request.offset, (0.0, -8.0));
    assert_eq!(
        ask.request.size,
        (240, 180),
        "`w=` and `h=` reached the request"
    );
    assert!(matches!(
        ask.request.anchor,
        PopupAnchor::Rect { w: 120.0, .. }
    ));
    assert!(ask.request.grab);
    assert_ne!(ask.marker, 0, "the ask names the node that declared it");

    let dismiss = ask.dismiss.as_ref().expect("`dismiss=` reached the ask");
    assert!(!DISMISSED.with(std::cell::Cell::get));
    dismiss();
    assert!(
        DISMISSED.with(std::cell::Cell::get),
        "the closure the author wrote is the one the ask carries"
    );
}
