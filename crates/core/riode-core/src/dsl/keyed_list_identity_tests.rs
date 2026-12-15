// Responsibility: Proof that a keyed list's rows are identified by their own list as well as their
// item key — the "identity domains" half of session isolation.

//! A row's scope used to be the item key alone. That is enough for one list and wrong for two: a row
//! is keyed by its *item*, and an item id is only unique within the list that owns it. Two lists
//! showing the same ids therefore filed one row's state under the other row's identity, and the
//! second list's row woke up holding the first one's signal — a bug that needs two lists of the same
//! ids to see at all, which is why nothing caught it.
//!
//! The owner is the container whose children the list builds. It is a real identity rather than a
//! counter: a node survives the rebuilds that re-run the list's builder, and a remount that would
//! reuse its index also changes its generation, so "same list" and "same row" are both answered by
//! the tree instead of by a naming convention the caller has to invent.

use super::super::reactive::hooks::{use_signal, Cx};
use super::super::reactive::Signal;
use super::imports::*;
use super::unmount_disposal_tests::boxed;
use super::{ChildSegment, ContainerDef, Element};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// Every row signal allocated this build, in build order: which list it belongs to, which item
    /// it was built for, and the signal itself.
    ///
    /// The row closure runs inside the scope under test, so this is the only way to see the identity
    /// a row was actually filed under — the signal ids are the answer.
    static ROWS: RefCell<Vec<(&'static str, u32, Signal<u32>)>> = const { RefCell::new(Vec::new()) };
}

/// One keyed list over `ids`, tagged so the test can tell whose rows it is looking at.
fn list(tag: &'static str, ids: Vec<u32>) -> Element {
    let rows = ChildSegment::keyed(
        ids,
        |id: &u32| *id,
        move |_index, id| {
            let value = use_signal(0u32);
            ROWS.with(|rows| rows.borrow_mut().push((tag, id, value)));
            vec![ChildSegment::Static(vec![Element::new(boxed("row"))])]
        },
    );
    let mut def = boxed("list");
    def.child_segments = vec![rows];
    Element::new(def)
}

/// A page holding both lists, side by side.
fn page(children: Vec<Element>) -> Element {
    let mut def = boxed("page");
    def.width = Some(Sizing::of(Size::Fixed(240.0)));
    def.height = Some(Sizing::of(Size::Fixed(200.0)));
    def.child_segments = vec![ChildSegment::Static(children)];
    Element::new(def)
}

/// Builds one page with two lists of the same ids, answering each row's signal slot.
fn build(runtime: &Rc<RefCell<ReactiveRuntime>>) -> Vec<(&'static str, u32, usize)> {
    ROWS.with(|rows| rows.borrow_mut().clear());
    let cx = Cx::new(Rc::clone(runtime));
    let element = cx.enter_keyed("page", || {
        page(vec![list("left", vec![7, 8]), list("right", vec![7, 8])])
    });
    // Reconciling is what flattens a list's segment, so it is also what enters the row scopes: the
    // build alone would record nothing.
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(runtime))
        .root(element)
        .width(240)
        .height(200)
        .call();
    engine.advance(1.0 / 60.0);
    engine.frame();
    ROWS.with(|rows| {
        rows.borrow()
            .iter()
            .map(|(tag, id, signal)| (*tag, *id, signal.id().index))
            .collect()
    })
}

#[test]
#[ntest::timeout(30_000)]
fn two_lists_of_the_same_item_ids_do_not_share_their_rows() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let rows = build(&runtime);
    assert_eq!(rows.len(), 4, "two lists of two rows each: {rows:?}");

    for (tag, id, slot) in &rows {
        let rival = rows
            .iter()
            .find(|(other_tag, other_id, _)| other_tag != tag && other_id == id)
            .expect("the collision needs a rival row to be visible at all");
        assert_ne!(
            *slot, rival.2,
            "row {id} of `{tag}` and row {id} of `{}` are one instance's state",
            rival.0
        );
    }
}
