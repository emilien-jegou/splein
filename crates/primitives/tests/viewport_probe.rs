// Responsibility: Proof that `<scroll axis=…>` is the viewport — the clip, the band, the four words,
// and the flow each one states.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::foundation::{Direction, Key};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives_macros::view;

#[test]
fn the_axis_states_the_viewport_and_the_flow() {
    let def = view! { <scroll axis="vertical" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.scrollable, "a viewport is scrollable");
    assert!(
        def.clip.x && def.clip.y,
        "a viewport cuts both ways, whatever it may move along"
    );
    assert_eq!(
        def.layout.direction,
        Direction::Vertical,
        "axis is the content's main axis"
    );
}

#[test]
fn horizontal_is_a_row_that_scrolls() {
    let def = view! { <scroll axis="horizontal" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert_eq!(def.layout.direction, Direction::Horizontal);
    assert!(def.scrollable);
}

#[test]
fn both_is_a_page_that_pans_both_ways() {
    // The case that used to be a word with nothing behind it: `Both` matched an empty arm and left
    // the box exactly as `horizontal` had, with no way to say which way its content flows.
    let def = view! { <scroll axis="both" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.scrollable);
    assert!(def.clip.x && def.clip.y);
    assert_eq!(
        def.layout.direction,
        Direction::Vertical,
        "a page flows down and pans sideways"
    );
}

#[test]
fn none_clips_without_being_a_viewport() {
    // `axis="none"` is overflow hidden: the box still cuts its content, but owns no offset, no
    // damage rule and no rubber band — so it must not claim to be scrollable.
    let def = view! { <scroll axis="none" w={200.0} h={100.0}>"x"</scroll> }.into_def();
    assert!(def.clip.x && def.clip.y, "it still clips");
    assert!(!def.scrollable, "but nothing may scroll it");
    assert_eq!(
        def.layout.direction,
        Direction::Horizontal,
        "`<g>`'s own flow"
    );
}

/// The band has a static path like the margin: `ContainerDef` carries the settled value, so a viewport that
/// states one does not have to open the layout drain to get it. A band that *moves* still does — the
/// value is a `Prop`, and a dynamic one is what the drain exists for.
#[test]
fn a_stated_band_reaches_the_style() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || {
        IntoElement::into_element(
            view! { <scroll key={"band"} axis="vertical" w=200.0 h=100.0 overscroll=40.0>"x"</scroll> },
        )
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let band = engine.with_arena(|arena, _root| {
        arena
            .node_for_key(&Key::from("band"))
            .map(|id| arena.get(id).style.overscroll)
    });
    assert_eq!(band, Some(40.0), "`overscroll=40` reaches the style");
    // The proof that it is the *static* path and not the drain: the box carries no group-layout
    // binding at all. Before the field existed the guard here was `overscroll.peek() != 0.0` in
    // `live_layout`, which meant a stated band bought a per-frame closure it never used.
    let bound = engine.with_arena(|arena, _root| {
        arena
            .node_for_key(&Key::from("band"))
            .is_some_and(|id| arena.get(id).has_group_layout_binding())
    });
    assert!(!bound, "a stated band is a number, not a binding");
}
