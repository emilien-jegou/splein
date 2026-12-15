// Responsibility: A leaf carries the paint bundle a box does, so `rounded`, `mask` and the rest are
// written on `<img>`/`<svg>`/`<vec>` exactly as on `<g>`.

//! A leaf has no surface of its own, but it does have a layer once it asks for one, and a layer
//! carries the same bundle a node's paint does. So the four things a leaf was missing — `rounded`,
//! `shape`, `clip`, `opacity` — are props, not a `<g>` the author has to wrap a picture in:
//!
//! ```ignore
//! <img src="./avatar.png" rounded=12 />          // the corners, cropped
//! <img src="./avatar.png" w=64 h=64 mask={…} />  // a mask, and the layer it runs on
//! ```
//!
//! Two mechanisms, one per half. `clip` is a field (`PrimitiveProps::clip`) and `PrimitiveBuilder::clip` writes
//! it; every *named paint prop* rides `PrimitiveBuilder::prop`, which builds the prop's own value and
//! applies it to `PrimitiveProps::paint` — the same marker and the same `apply_group`, so a leaf and a box
//! cannot disagree about what `rounded` means.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement, PrimitiveBuilder};
use riode_core::foundation::Mask;
use riode_core::reactive::{use_signal, Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::ImageSource;
use riode_primitives::primitives::MaskBox;
use riode_primitives::props::{mask, rounded};
use riode_primitives::vector as vec;

fn picture() -> riode_primitives::image::ImageElement {
    riode_primitives::image::image(ImageSource::from_rgba8(1, 1, vec![0, 0, 0, 0]))
}

#[test]
fn a_rounded_image_carries_a_shape_and_a_layer() {
    let leaf = picture().prop::<rounded>(12.0).into_leaf();

    assert!(
        leaf.props.paint.shape.is_some(),
        "`rounded` wrote the leaf's shape slot"
    );
    assert!(
        leaf.props.has_layer,
        "and asked for the layer the shape runs on"
    );
}

#[test]
fn an_unpainted_leaf_asks_for_no_layer() {
    let leaf = picture().into_leaf();

    assert!(leaf.props.paint.shape.is_none());
    assert!(
        !leaf.props.has_layer,
        "a leaf that paints nothing pays for no layer"
    );
}

#[test]
fn a_mask_is_the_same_door() {
    let leaf = picture()
        .prop::<mask>(Mask::new(MaskBox::new(12.0)))
        .into_leaf();

    assert!(leaf.props.paint.mask.is_some());
    assert!(leaf.props.has_layer);
}

#[test]
fn a_vector_takes_the_same_prop() {
    let leaf = vec::build()
        .d("M 0 0 L 10 0")
        .prop::<rounded>(8.0)
        .into_leaf();

    assert!(leaf.props.paint.shape.is_some());
}

/// The tag spelling, which is what an author writes: the gate this probe exists for.
#[test]
fn the_tag_spelling_is_the_same_value() {
    use riode_primitives_macros::view;

    let element = view! { <vec rounded=8 d="M 0 0 L 10 0" /> };
    let _: Element = element.into_element();
}

/// A prop the leaf builder owns keeps its own setter: `clip` is a field, not a stage.
#[test]
fn clip_is_not_a_paint_prop() {
    let leaf = picture().clip(true).into_leaf();

    assert!(leaf.props.clip);
    assert!(!leaf.props.has_layer, "a clip needs no layer of its own");
}

/// A producer is kept, not read once: the same rule `<g rounded={r}>` installs.
#[test]
fn a_live_paint_prop_installs_a_rule() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let cx = Cx::new(Rc::clone(&runtime));
    let radius = cx.enter(|| use_signal(12.0f32));

    let leaf = picture().prop::<rounded>(radius).into_leaf();
    assert!(
        leaf.props.paint_rule().is_some(),
        "a live prop keeps the write instead of reading it once"
    );
    assert!(leaf.props.has_layer, "and it still asks for the layer");

    let static_leaf = picture().prop::<rounded>(12.0).into_leaf();
    assert!(
        static_leaf.props.paint_rule().is_none(),
        "a value states itself once and carries no rule"
    );
}

/// The read belongs to the drain, not to the build: a producer is evaluated per paint pass, so a
/// write reaches the layer. The counter is the assertion because the bundle's shape compares by
/// pass count (a `LayerPaint` does not carry the radius in its equality), and what has to be true
/// either way is *when* the value is read.
#[test]
fn a_live_paint_prop_is_read_on_the_drain_not_at_the_build() {
    thread_local! {
        static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    READS.with(|reads| reads.set(0));

    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let radius = cx.enter(|| use_signal(4.0f32));
    let element = cx.enter_keyed("picture", || {
        let read = move || {
            READS.with(|reads| reads.set(reads.get() + 1));
            riode_core::foundation::Length::from(radius.get())
        };
        Element::new(picture().prop::<rounded>(read).into_leaf())
    });
    assert_eq!(
        READS.with(|reads| reads.get()),
        0,
        "the build kept the write instead of reading it"
    );

    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(element)
        .width(40)
        .height(40)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let after_mount = READS.with(|reads| reads.get());
    assert!(after_mount > 0, "the first paint drain read the value");
    let layers = layer_paints(&engine);
    assert_eq!(layers.len(), 1, "the layer the shape runs on");
    assert!(layers[0].shape.is_some(), "with the shape the prop states");

    radius.set(20.0);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert!(
        READS.with(|reads| reads.get()) > after_mount,
        "a write dirtied the node and the drain read the value again"
    );
}

/// Every isolated layer or surface the compiled scene stamps, in draw order.
fn layer_paints(engine: &Engine) -> Vec<riode_core::foundation::LayerPaint> {
    let mut paints = Vec::new();
    for chunk in engine.scene().iter() {
        for command in chunk.commands.iter() {
            if let riode_core::scene::SceneCommand::BeginLayer { paint, .. }
            | riode_core::scene::SceneCommand::DrawSurface { paint, .. } = command
            {
                paints.push(paint.clone());
            }
        }
    }
    paints
}
