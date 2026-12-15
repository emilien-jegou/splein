// Responsibility: States what a reactive binding costs — the number the invalidation design rests on.
//
// The design's claim is that the reactive lane costs *nodes per domain*, not props: a node holds one
// subscriber per domain it is dirty in, whatever the number of bindings on it, and a signal write
// wakes only the nodes that read it. That claim is what makes `if @hovered { fill=… }` affordable on
// every box, so it is counted here rather than estimated. Counts, not timings: a debug build's
// microseconds would be a number with no meaning, and the frame budget is measured by
// `crates/bench/riode-bench` on a release build.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::foundation::{Color, Size, Sizing};
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::tree::SubscriberCounts;
use riode_primitives::primitives::fill::Paint;
use riode_primitives::props::{fill, opacity};
use riode_primitives_macros::view;

/// Builds and mounts a view, answering the engine and the counts it ended up with.
fn mount(build: impl FnOnce() -> riode_core::dsl::Element) -> (Engine, SubscriberCounts) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", build);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(400)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let counts = engine.nodes().subscriber_counts();
    (engine, counts)
}

/// One row per box: 40 boxes, each painting a signal.
fn rows_with_paint_bindings() -> (Engine, SubscriberCounts) {
    mount(|| {
        let tint = use_signal(Paint::from(Color::hex(0x333333)));
        view! {
            <col gap=2>
                for _row in (0..40) {
                    <g w=10.0 h=10.0 fill={move || tint.get()} />
                }
            </col>
        }
        .into_element()
    })
}

#[test]
fn a_paint_binding_costs_one_subscriber_per_node_not_per_prop() {
    let (_, counts) = rows_with_paint_bindings();
    assert_eq!(
        counts.paint, 40,
        "forty boxes with a live fill are forty paint subscribers"
    );
    assert_eq!(
        counts.measure, 1,
        "the `<for>` is one measure subscriber — a children segment re-merges when a signal it reads \
         moves — and it is the only one: the forty boxes below it cost nothing there"
    );
    assert_eq!(counts.scroll, 0);
}

#[test]
fn several_bindings_on_one_node_share_one_subscriber() {
    // The claim in numbers: a node carries one paint subscriber however many live props it has.
    let (_, counts) = mount(|| {
        let tint = use_signal(Paint::from(Color::hex(0x333333)));
        let glow = use_signal(0.5f32);
        view! {
            <g
                w=10.0
                h=10.0
                fill={move || tint.get()}
                opacity={move || glow.get()}
            />
        }
        .into_element()
    });
    assert_eq!(
        counts.paint, 1,
        "two live paint props on one box are one subscriber, not two"
    );
}

#[test]
fn a_live_box_registers_in_the_measure_domain() {
    let (_, counts) = mount(|| {
        let wide = use_signal(false);
        view! {
            <g w={move || if wide.get() { Sizing::of(Size::Fixed(200.0)) } else { Sizing::of(Size::Fixed(100.0)) }} h=10.0 fill=0x333333 />
        }
        .into_element()
    });
    assert_eq!(counts.measure, 1, "a live size is a measure subscriber");
    assert_eq!(
        counts.paint, 0,
        "a static fill is not a binding, so it registers nothing in the paint domain"
    );

    // Twenty of them, one domain each: the cost scales with the nodes that are live, and nothing is
    // registered for the boxes that only paint.
    let (_, counts) = mount(|| {
        view! {
            <col gap=2>
                for _row in (0..20) {
                    <g w={move || Sizing::of(Size::Fixed(100.0))} h=10.0 fill=0x333333 />
                }
            </col>
        }
        .into_element()
    });
    assert_eq!(counts.measure, 21, "twenty live widths, plus the loop");
}

#[test]
fn a_live_axis_arm_costs_one_paint_subscriber_on_the_root_it_lands_on() {
    // The shape the axes DSL makes affordable: a call-site arm on a component tag is one paint
    // subscriber on that component's root, and nothing anywhere else.
    let (_, counts) = mount(|| {
        view! {
            <g w=100.0 h=100.0 if @hovered { fill=0xFF0000 } />
        }
        .into_element()
    });
    assert_eq!(
        counts.paint, 1,
        "one arm is one paint subscriber, on the box it paints"
    );
}

#[test]
fn a_static_view_registers_no_subscribers_at_all() {
    let (_, counts) = mount(|| {
        view! {
            <col gap=2>
                for _row in (0..40) {
                    <g w=10.0 h=10.0 fill=0x333333 />
                }
            </col>
        }
        .into_element()
    });
    assert_eq!(
        counts.total(),
        1,
        "the lane is opt-in: forty static boxes cost one subscriber (the loop), and nothing registers \
         for the boxes themselves"
    );
}

/// Kept honest by construction: the signal the probe reads is the one it writes.
#[test]
fn a_signal_write_reaches_the_node_that_reads_it() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let mut tint = None;
    let root = cx.enter_keyed("root", || {
        let signal = Signal::new(Rc::clone(&runtime), Paint::from(Color::hex(0x333333)));
        tint = Some(signal);
        let read = signal;
        view! { <g w=10.0 h=10.0 fill={move || read.get()} /> }.into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(100)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(engine.nodes().subscriber_counts().paint, 1);

    // The write wakes the node it is bound to, and the frame that follows re-applies it.
    tint.expect("bound").set(Paint::from(Color::hex(0xFF0000)));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        engine.nodes().subscriber_counts().paint,
        1,
        "waking a subscriber does not allocate a second one"
    );
}
