// Responsibility: End-to-end proof that a cross-axis track list sizes the bands it states.

//! The main-axis list (`cols` on a `<row>`) has its own evidence in `tracks_tests`. What that cannot
//! show is the *other* axis: `rows` on a `<row>` is stored on the same `LayoutConfig` and read by the
//! band pass, so a container that states it must place its second band where the list says rather
//! than under the tallest child of the first. These rows are built through the builders the demos
//! use and measured through `ElementRef`.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, TrackList};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::{group, GroupElement};

/// One handle per child, in placement order, over a container the caller shapes.
fn bands(
    container: impl FnOnce(Vec<ElementRef>) -> GroupElement,
    count: usize,
) -> (Engine, Vec<ElementRef>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let refs: Vec<ElementRef> = (0..count)
        .map(|_| ElementRef::new(Rc::clone(&runtime)))
        .collect();
    let cx = Cx::new(Rc::clone(&runtime));
    let handles = refs.clone();
    let root: Element = cx.enter_keyed("root", || container(handles.clone()).into_element());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, refs)
}

/// Four 20-px children in a two-track row. The second band starts at the first track's height, not
/// at the first child's — which is the whole difference between a track and a line band.
#[test]
fn a_row_places_its_second_band_at_the_stated_row_height() {
    let (_engine, refs) = bands(
        |refs| {
            let mut container = group()
                .row()
                .w(Size::Fixed(200.0))
                .h(Size::Fixed(200.0))
                .cols(TrackList::from(2u32))
                .rows("40pt | 80pt");
            for handle in refs {
                container = container.child(
                    group()
                        .w(Size::Fixed(20.0))
                        .h(Size::Fixed(20.0))
                        .bind_ref(handle.clone())
                        .into_element(),
                );
            }
            container
        },
        4,
    );
    let third = refs[2].rect().expect("the third child is laid out");
    assert_eq!(
        third.y, 40.0,
        "the first track states 40, so the second band starts there whatever its children measure"
    );
    let fourth = refs[3].rect().expect("the fourth child is laid out");
    assert_eq!(fourth.x, 100.0, "two equal columns of 200");
    assert_eq!(fourth.y, 40.0);
}

/// A `fill` height reads the track it lands in, not the container: the second track is 80, so the
/// child that fills it is 80 tall.
#[test]
fn a_fill_child_reads_the_cross_track_it_lands_in() {
    let (_engine, refs) = bands(
        |refs| {
            let mut container = group()
                .row()
                .w(Size::Fixed(200.0))
                .h(Size::Fixed(200.0))
                .cols(TrackList::from(2u32))
                .rows("40pt | 80pt");
            for (index, handle) in refs.into_iter().enumerate() {
                // The fourth child fills: it is the one that lands in the 80 track.
                let child = if index == 3 {
                    group().w(Size::Fixed(20.0)).h(Size::fill())
                } else {
                    group().w(Size::Fixed(20.0)).h(Size::Fixed(20.0))
                };
                container = container.child(child.bind_ref(handle.clone()).into_element());
            }
            container
        },
        4,
    );
    let fourth = refs[3].rect().expect("the fourth child is laid out");
    assert_eq!(
        fourth.height, 80.0,
        "`h=\"fill\"` is the track, not the box"
    );
}

/// The same list across a `<col>`: `cols` states the columns' widths.
#[test]
fn a_col_takes_its_cross_list_as_columns() {
    let (_engine, refs) = bands(
        |refs| {
            let mut container = group()
                .col()
                .w(Size::Fixed(200.0))
                .h(Size::Fixed(200.0))
                .rows(TrackList::from(2u32))
                .cols("40pt | 80pt");
            for (index, handle) in refs.into_iter().enumerate() {
                let child = if index == 3 {
                    group().h(Size::Fixed(20.0)).w(Size::fill())
                } else {
                    group().h(Size::Fixed(20.0)).w(Size::Fixed(20.0))
                };
                container = container.child(child.bind_ref(handle.clone()).into_element());
            }
            container
        },
        4,
    );
    let third = refs[2].rect().expect("the third child is laid out");
    assert_eq!(
        third.x, 40.0,
        "the second column starts at the first one's width"
    );
    let fourth = refs[3].rect().expect("the fourth child is laid out");
    assert_eq!(fourth.width, 80.0, "`w=\"fill\"` is the track, not the box");
}
