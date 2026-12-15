// Responsibility: Gate that a track list the view rewrites re-partitions the box — a table's columns, a split pane's ratio.

//! `missing-features.md` files "a partition the view can rewrite" at High, and the reason is a frozen
//! table: the header and the body are two containers, so the body's `cols` must be re-stated whenever a
//! column moves, and a column resize has to be able to move one. Static tracks make both impossible.
//!
//! `IntoProp` already has a blanket lane for `Signal<T>` and `Computed<T>`, so `cols={columns}` compiles
//! — that was never the question. The question this file answers is whether the *engine* notices: a
//! live track list has to re-count, re-widen against the container's own content box, and move the
//! children, which means the intrinsic cache and the partition resolve against the new list rather than
//! the one that existed at mount.
//!
//! Written from outside the crates: the surface under test is what an app writes.

use std::cell::RefCell;
use std::rc::Rc;

use riode::foundation::TrackList;
use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;

thread_local! {
    /// The probe's grip on the signal: the component owns it, the test moves it.
    static COLUMNS: RefCell<Option<Signal<TrackList>>> = const { RefCell::new(None) };
    /// The same, for a live *count* — `cols={n}` rather than a list.
    static COUNT: RefCell<Option<Signal<u32>>> = const { RefCell::new(None) };
}

/// The view under test, in a module of its own: a `#[component]` publishes a dispatch macro named after
/// the function, so a second one in the same scope collides with it.
mod table {
    use super::*;

    /// A three-column row whose partition is a signal.
    #[component]
    pub fn Body() -> impl IntoElement {
        let columns = use_signal(TrackList::from("100pt | fill | 60pt"));
        COLUMNS.with(|slot| *slot.borrow_mut() = Some(columns));
        view! {
            <row key="body" cols={columns} h=40.0>
                <g key="a" />
                <g key="b" />
                <g key="c" />
            </row>
        }
    }

    /// The frozen-table shape: one signal, two containers — a header and a body — so a column that
    /// moves in one moves in the other on the same frame.
    #[component]
    pub fn Pair() -> impl IntoElement {
        let columns = use_signal(TrackList::from("80pt | clamp(120pt, fill, 200pt) | 40pt"));
        COLUMNS.with(|slot| *slot.borrow_mut() = Some(columns));
        view! {
            <col key="page" w=400.0>
                <row key="head" cols={columns} w=400.0 h=20.0>
                    <g key="ha" />
                    <g key="hb" />
                    <g key="hc" />
                </row>
                <row key="body" cols={columns} w=400.0 h=20.0>
                    <g key="ba" />
                    <g key="bb" />
                    <g key="bc" />
                </row>
            </col>
        }
    }

    /// A row partitioned by a live *count*.
    #[component]
    pub fn Counted() -> impl IntoElement {
        let count = use_signal(2u32);
        COUNT.with(|slot| *slot.borrow_mut() = Some(count));
        view! {
            <row key="counted" cols={count} h=40.0>
                <g key="a" />
                <g key="b" />
                <g key="c" />
            </row>
        }
    }
}

/// Lays one view out at `400`×`100` and runs one frame.
fn laid_out(build: impl FnOnce() -> Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", build);
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(400)
        .height(100)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

fn columns() -> Signal<TrackList> {
    COLUMNS.with(|slot| slot.borrow().clone().expect("the view ran"))
}

fn count() -> Signal<u32> {
    COUNT.with(|slot| slot.borrow().clone().expect("the view ran"))
}

fn rect(engine: &Engine, key: &'static str) -> (f32, f32) {
    let at = engine
        .nodes()
        .flow_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"));
    (at.x, at.width)
}

/// The whole rect, for the one assertion that cares which *line* a cell is on.
fn placed(engine: &Engine, key: &'static str) -> riode::foundation::ResolvedRect {
    engine
        .nodes()
        .flow_rect(key)
        .unwrap_or_else(|| panic!("`{key}` was laid out"))
}

#[test]
fn a_track_list_from_a_signal_partitions_the_box() {
    let engine = laid_out(|| table::Body().into_element());
    assert_eq!(rect(&engine, "a"), (0.0, 100.0), "a stated 100 px track");
    assert_eq!(
        rect(&engine, "c"),
        (340.0, 60.0),
        "and a stated 60 px one at the end"
    );
    assert_eq!(
        rect(&engine, "b"),
        (100.0, 240.0),
        "the `fill` takes what is left"
    );
}

#[test]
fn rewriting_the_list_repartitions_the_children() {
    let mut engine = laid_out(|| table::Body().into_element());
    columns().set(TrackList::from("fill | 100pt"));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        rect(&engine, "a"),
        (0.0, 300.0),
        "a two-track list against 400 px: the fill is 300 and the third child has no cell"
    );
    assert_eq!(rect(&engine, "b"), (300.0, 100.0));
    let third = placed(&engine, "c");
    assert_eq!(
        (third.x, third.width),
        (0.0, 300.0),
        "a third child past a two-column list starts a new line in the fill track — `cols` bounds \
         the columns and the rows are implicit — it does not invent a third track"
    );
}

#[test]
fn a_live_count_is_a_partition_too() {
    let mut engine = laid_out(|| table::Counted().into_element());
    assert_eq!(rect(&engine, "b"), (200.0, 200.0), "two equal tracks");
    count().set(4);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        rect(&engine, "a"),
        (0.0, 100.0),
        "four equal tracks over 400 px"
    );
    assert_eq!(rect(&engine, "b"), (100.0, 100.0));
}

#[test]
fn a_wider_track_moves_its_neighbours_and_not_the_container() {
    let mut engine = laid_out(|| table::Body().into_element());
    let before = rect(&engine, "body");
    columns().set(TrackList::from("140pt | fill | 60pt"));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        rect(&engine, "body"),
        before,
        "the row's own box does not move"
    );
    assert_eq!(
        rect(&engine, "b"),
        (140.0, 200.0),
        "the middle track starts later"
    );
}

/// The frozen-table case: one signal, two containers, and both move on the same frame — for a fixed
/// track, a clamped `fill`, and a fixed one at the end.
#[test]
fn one_signal_drives_two_containers_together() {
    let mut engine = laid_out(|| table::Pair().into_element());
    // 400 px: 80 fixed, the clamp takes what is left inside 120..200, then 40 fixed.
    assert_eq!(rect(&engine, "ha"), (0.0, 80.0));
    assert_eq!(
        rect(&engine, "hb"),
        (80.0, 200.0),
        "240 px is available, so the clamp lands on its maximum"
    );
    assert_eq!(rect(&engine, "hc"), (280.0, 40.0));
    assert_eq!(
        rect(&engine, "bb"),
        (80.0, 200.0),
        "the body agrees with the header"
    );

    columns().set(TrackList::from("160pt | clamp(120pt, fill, 200pt) | 40pt"));
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(rect(&engine, "ha"), (0.0, 160.0), "the first column grew");
    assert_eq!(
        rect(&engine, "hb"),
        (160.0, 200.0),
        "so the middle starts later"
    );
    assert_eq!(rect(&engine, "hc"), (360.0, 40.0));
    assert_eq!(
        (
            rect(&engine, "ba"),
            rect(&engine, "bb"),
            rect(&engine, "bc")
        ),
        (
            rect(&engine, "ha"),
            rect(&engine, "hb"),
            rect(&engine, "hc")
        ),
        "the two containers never disagree about a track, on the frame the list changed"
    );
}
