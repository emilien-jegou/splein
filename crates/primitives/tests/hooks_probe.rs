// Responsibility: Proof that `use_window_size()`, `use_clipboard()` and `use_file_drop()` reach the engine's own facts.

//! Both hooks are one field on the runtime and one method each, and both can fail silently in the
//! same way: a signal nobody writes reports its seeded value forever, and a queued clipboard write
//! nobody drains is a Copy button that copies nothing. So a view here is a real component with a
//! real engine: the hook's value is read after a resize, and the copied payload is read back both
//! from the engine's clipboard and from the signal a view holds — the read half is what a picture
//! paste has to go through, since nothing in core can paste pixels into a run.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, Viewport};
use riode_core::input::{ClipboardPayload, FileDrop};
use riode_core::reactive::{
    use_clipboard, use_file_drop, use_window_size, Clipboard, Cx, ReactiveRuntime, Signal,
};
use riode_core::runtime::Engine;
use riode_core::scene::image::ImageSource;
use riode_primitives::group::group;

/// The handles a component body captured, so the test can read them after the fact.
#[derive(Default)]
struct Captured {
    window: Option<Signal<Viewport>>,
    clipboard: Option<Clipboard>,
    drop: Option<Signal<FileDrop>>,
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
        out.drop = Some(use_file_drop());
        group()
            .col()
            .w(Size::Fixed(320.0))
            .h(Size::Fixed(120.0))
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(320)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, captured)
}

#[test]
fn the_window_hook_reports_the_frame_it_is_drawn_in() {
    let (mut engine, captured) = harness();
    let window = captured.borrow().window.expect("the hook ran");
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
    assert_eq!(engine.clipboard_text(), None, "nothing copied yet");
    clipboard.write("https://riode.dev/invite/abc");
    // The queue is drained at the top of the next frame, which is also what pushes it to the OS.
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        engine.clipboard_text().as_deref(),
        Some("https://riode.dev/invite/abc"),
        "a copy the view asked for has to reach the engine's clipboard"
    );
}

#[test]
fn a_copied_picture_reaches_both_the_engine_and_the_reading_view() {
    let (mut engine, captured) = harness();
    let clipboard = captured.borrow().clipboard.clone().expect("the hook ran");
    let read = clipboard.read();
    assert!(read.get().is_none(), "nothing copied yet");
    clipboard.write_image(ImageSource::from_static_rgba8(
        2,
        1,
        &[1, 2, 3, 255, 4, 5, 6, 128],
    ));
    engine.advance(1.0 / 60.0);
    engine.frame();
    let engine_side = engine.clipboard_payload().expect("the picture landed");
    let view_side = read.get().expect("the view heard about it");
    assert_eq!(engine_side, view_side, "one payload, two readers");
    assert_eq!(
        view_side.image().map(|image| (image.width, image.height)),
        Some((2, 1)),
        "a picture keeps its dimensions through the queue"
    );
    assert!(
        view_side.text().is_none(),
        "a picture is not text, and a paste that treated it as text would paste nothing"
    );
}

#[test]
fn a_text_copy_replaces_a_copied_picture_because_a_clipboard_holds_one_thing() {
    let (mut engine, captured) = harness();
    let clipboard = captured.borrow().clipboard.clone().expect("the hook ran");
    clipboard.write_image(ImageSource::from_static_rgba8(1, 1, &[9, 9, 9, 255]));
    engine.advance(1.0 / 60.0);
    engine.frame();
    clipboard.write("now text");
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        engine.clipboard_payload(),
        Some(ClipboardPayload::Text("now text".to_string())),
        "the second copy is the whole clipboard, not a second slot"
    );
}

#[test]
fn a_file_selection_copies_as_paths_and_survives_the_queue() {
    let (mut engine, captured) = harness();
    let clipboard = captured.borrow().clipboard.clone().expect("the hook ran");
    clipboard.write_files(vec!["/tmp/a.png".into(), "/tmp/b.png".into()]);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let payload = engine.clipboard_payload().expect("the list landed");
    assert_eq!(
        payload.files().map(<[_]>::len),
        Some(2),
        "a file selection is one payload, not two copies"
    );
    assert!(
        payload.text().is_none() && payload.image().is_none(),
        "the three shapes are exclusive"
    );
}

#[test]
fn an_empty_file_list_never_becomes_the_clipboard() {
    let (mut engine, captured) = harness();
    let clipboard = captured.borrow().clipboard.clone().expect("the hook ran");
    clipboard.write("keep me");
    engine.advance(1.0 / 60.0);
    engine.frame();
    clipboard.write_files(Vec::new());
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        engine.clipboard_text().as_deref(),
        Some("keep me"),
        "clearing a selection must not wipe a real copy"
    );
}
