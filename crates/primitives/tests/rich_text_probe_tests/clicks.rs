// Responsibility: Tests click dispatch and handler ordering for rich-text spans.

use super::*;

fn click_engine(paragraph: Element) -> Engine {
    load_font(DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .w(Size::Fixed(300.0))
            .h(Size::Fixed(60.0))
            .child(paragraph)
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(300)
        .height(60)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// Presses and releases at one point, stepping the engine so the router runs.
fn click(engine: &mut Engine, x: f32, y: f32) {
    engine.queue_pointer_down(x, y);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.queue_pointer_up(x, y);
    engine.advance(1.0 / 60.0);
    engine.frame();
}

fn spanned_paragraph(log: &Log, handled_first: bool) -> Element {
    let a = Rc::clone(log);
    let b = Rc::clone(log);
    IntoElement::into_element(match handled_first {
        true => view! {
            <text fs=14.0 color=0xE4E4E7>
                <span on:click={move |_| a.borrow_mut().push("a")}> "Abc" </span>
                <span on:click={move |_| b.borrow_mut().push("b")}> "Xyz" </span>
            </text>
        },
        false => view! {
            <text fs=14.0 color=0xE4E4E7>
                <span fw=600> "Abc" </span>
                <span on:click={move |_| b.borrow_mut().push("b")}> "Xyz" </span>
            </text>
        },
    })
}

#[test]
fn a_click_inside_a_span_fires_its_handler() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, true));
    click(&mut engine, 4.0, 8.0);
    assert_eq!(
        *log.borrow(),
        vec!["a"],
        "a click on the span's bytes fires its handler"
    );
}

#[test]
fn a_click_outside_any_span_does_not_fire() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, true));
    click(&mut engine, 295.0, 8.0); // past both runs' bytes
    assert!(
        log.borrow().is_empty(),
        "a click outside every span keeps today's behaviour"
    );
}

#[test]
fn each_span_fires_its_own_handler() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, true));
    click(&mut engine, 4.0, 8.0);
    click(&mut engine, 30.0, 8.0); // within "Xyz"
    assert_eq!(
        *log.borrow(),
        vec!["a", "b"],
        "each span fired its own handler, once"
    );
}

#[test]
fn a_handlerless_span_never_fires() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, false));
    click(&mut engine, 4.0, 8.0); // on the unhandled "Abc"
    click(&mut engine, 40.0, 8.0); // on the handled "Xyz"
    assert_eq!(*log.borrow(), vec!["b"], "only the handled span fired");
}

#[test]
fn a_click_handler_is_not_part_of_the_shaping_cache_key() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let with = TextConfig {
        content: "Abc def".into(),
        size: 14.0,
        spans: vec![TextSpan::new(0, 3)
            .color(Color::from(0xFF0000))
            .on_click(|_| {})],
        ..Default::default()
    };
    let without = TextConfig {
        spans: vec![TextSpan::new(0, 3).color(Color::from(0xFF0000))],
        ..with.clone()
    };
    let constraints = Constraints::loose(300.0, f32::INFINITY);
    let a = ctx.shape_config(&with, constraints, false);
    let b = ctx.shape_config(&without, constraints, false);
    // The second shape hit the first one's cache entry: same retained layout.
    assert!(
        Arc::ptr_eq(&a, &b),
        "a handler must not split the shaping cache entry"
    );
}

#[test]
fn a_span_click_fires_innermost_first_then_the_text_handler() {
    let log: Log = Rc::default();
    let span = Rc::clone(&log);
    let text = Rc::clone(&log);
    let paragraph = IntoElement::into_element(view! {
        <text fs=14.0 color=0xE4E4E7 on:click={move |_| text.borrow_mut().push("text")}>
            <span on:click={move |_| span.borrow_mut().push("span")}> "Abc" </span>
            " def"
        </text>
    });
    let mut engine = click_engine(paragraph);
    click(&mut engine, 4.0, 8.0); // on the span
    assert_eq!(
        *log.borrow(),
        vec!["span", "text"],
        "span first, the node's own handler bubbles"
    );
    click(&mut engine, 30.0, 8.0); // on the plain bytes
    assert_eq!(
        *log.borrow(),
        vec!["span", "text", "text"],
        "a click elsewhere keeps the node handler only"
    );
}
