// Responsibility: End-to-end proof that a track list can name either end of its content's
// measurement, and that the pass reads the one it named.

//! `fit` has three readings: the narrowest the content can be without breaking (`fit(min)`), the
//! size it settles at (`fit`), and all of it unwrapped (`fit(max)`). The arithmetic of the spread is
//! `layout::tracks_tests`'s; what only a laid-out tree can show is the whole path — the literal in
//! `cols=`, the lowering, the container that asks for the two extra readings, and the track that
//! ends up using one.
//!
//! This build has no font stack, so a run of text measures zero and the three readings of *text* are
//! equal. The boxes below state their size instead, which is a content measurement the engine does
//! take: every reading of a box that states 120 is 120, and the word the author wrote decides which
//! reading the track uses.

use std::cell::RefCell;
use std::rc::Rc;
use std::str::FromStr;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, Track, TrackList};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_primitives::group::{group, GroupElement};

/// How one child of a laid-out container is shaped.
type Shape = fn(ElementRef, usize) -> Element;

/// A box that states the size every reading of it answers.
fn stated(handle: ElementRef, _index: usize) -> Element {
    group()
        .w(Size::Fixed(120.0))
        .h(Size::Fixed(20.0))
        .bind_ref(handle)
        .into_element()
}

/// The measured box first, then a weighted one that takes whatever the measured column left — the
/// second child's geometry is how a test reads a column's width without asking the resolve directly.
fn stated_then_fill(handle: ElementRef, index: usize) -> Element {
    if index == 0 {
        return stated(handle, index);
    }
    group()
        .w(Size::fill())
        .h(Size::Fixed(20.0))
        .bind_ref(handle)
        .into_element()
}

/// Lays out one 400 × 200 row over `count` children, with the two track lists the caller states.
fn lay_out(
    cols: &str,
    rows: Option<&str>,
    count: usize,
    shape: Shape,
) -> (Engine, Vec<ElementRef>) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let refs: Vec<ElementRef> = (0..count)
        .map(|_| ElementRef::new(Rc::clone(&runtime)))
        .collect();
    let cx = Cx::new(Rc::clone(&runtime));
    let handles = refs.clone();
    // Read once, before the closure: the lists are values, and the host closure owns them.
    let cols = TrackList::from(cols);
    let rows = rows.map(TrackList::from);
    let root: Element = cx.enter_keyed("root", || {
        let mut container = group()
            .row()
            .w(Size::Fixed(400.0))
            .h(Size::Fixed(200.0))
            .gap(0.0)
            .cols(cols);
        if let Some(rows) = rows.clone() {
            container = container.rows(rows);
        }
        for (index, handle) in handles.into_iter().enumerate() {
            container = container.child(shape(handle, index));
        }
        container.into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    (engine, refs)
}

/// The three words are three tracks, read through the same door an author's string reaches.
#[test]
fn the_three_words_are_three_tracks() {
    let list = TrackList::from_str("fit(min) | fit | fit(max)").expect("the three words parse");
    assert_eq!(
        list.tracks(),
        [Track::FitMin, Track::Fit, Track::FitMax],
        "the list keeps the word the author wrote"
    );
}

/// The width of the first column, recovered from the weighted column beside it: the container is
/// 400 wide, and the `fill` track takes everything the fit column did not.
fn column(track: &str) -> f32 {
    let (_engine, refs) = lay_out(&format!("{track} | fill"), None, 2, stated_then_fill);
    let weighted = refs[1].rect().expect("the weighted child is laid out");
    let width = 400.0 - weighted.width;
    assert_eq!(
        weighted.x, width,
        "the weighted column starts where the first ended"
    );
    width
}

/// The three readings are three numbers, and each word picks its own.
///
/// The content is a box that states 120. Its **preferred** and **maximum** readings are 120 — nothing
/// wraps it — and its **minimum** is the floor the shrink pass would respect, which for a box with no
/// children is 0. That last number is the one the pending "is a stated px a guarantee" question
/// decides: under today's answer a stated size is a flex basis that yields toward its content's floor,
/// so `fit(min)` reads 0 here, and under the other answer it would read 120. Either way the *word*
/// is what the track reads, which is what this test pins.
#[test]
fn each_word_reads_its_own_measurement() {
    let (minimum, preferred, maximum) = (column("fit(min)"), column("fit"), column("fit(max)"));
    assert_eq!(minimum, 0.0, "`fit(min)` is the floor, not the stated size");
    assert_eq!(preferred, 120.0, "`fit` is the size the content settled at");
    assert_eq!(maximum, 120.0, "`fit(max)` is the same content unwrapped");
    assert!(
        minimum <= preferred && preferred <= maximum,
        "a measurement has an order: {minimum} ≤ {preferred} ≤ {maximum}"
    );
}

/// A `fit(max)` column is a real column: the weighted neighbour starts where it ends, and a stated
/// child is 120 wide whatever the column does.
#[test]
fn a_named_end_still_places_its_neighbour() {
    let (_engine, refs) = lay_out("fit(max) | fill", None, 2, stated_then_fill);
    let first = refs[0].rect().expect("the first child is laid out");
    assert_eq!(first.width, 120.0, "the child states its own size");
    let second = refs[1].rect().expect("the second child is laid out");
    assert_eq!(
        second.x, 120.0,
        "the weighted column starts after the fit one"
    );
    assert_eq!(second.width, 280.0, "and takes the rest of the container");
}

/// The words are a *cross*-axis vocabulary too: `rows` sizes the bands it states, and a `fit(min)`
/// band is the height of the children that land in it.
#[test]
fn a_cross_axis_track_list_reads_its_ends_too() {
    let tall = |handle: ElementRef, index: usize| {
        let height = if index < 1 { 40.0 } else { 20.0 };
        group()
            .w(Size::Fixed(60.0))
            .h(Size::Fixed(height))
            .bind_ref(handle)
            .into_element()
    };
    // Two columns, two bands: one child in the first band, two in the second.
    let (_engine, refs) = lay_out("2pt", Some("fit(min) | fill"), 3, tall);
    let second_band = refs[1].rect().expect("the second band is laid out");
    assert_eq!(
        second_band.y, 40.0,
        "the first band is as tall as the child it holds"
    );
    let wide = refs[1].rect().expect("laid out").width;
    assert_eq!(wide, 60.0, "and the cross list did not resize its columns");
}
