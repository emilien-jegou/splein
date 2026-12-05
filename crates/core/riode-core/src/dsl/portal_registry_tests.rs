// Single responsibility: Tests for the portal registry — arena scoping, and a rival portal refused without a panic.

use super::imports::*;
use super::portal::portal;
use super::portal_ref::PortalRef;
use super::portal_teardown_tests::{anchored, engine_with, group, with_children};
use super::{Element, GroupDef};
use std::rc::Rc;

/// Node ids are unique within an arena, not across arenas. A handle that
/// outlived its engine must be forgotten, not reinterpreted: an index plus
/// generation can be re-issued, so reading the stale id would write the old
/// content into an unrelated node of the new tree.
#[test]
#[ntest::timeout(30_000)]
fn a_handle_from_another_engine_does_not_write_into_this_one() {
    let handle = PortalRef::new();
    let first = with_children(
        group("root", 400.0, 300.0),
        vec![
            Element::new(anchored("anchor", handle.clone())),
            portal(
                handle.clone(),
                vec![Element::new(group("portaled", 40.0, 20.0))],
            ),
        ],
    );
    let mut a = engine_with(first);
    assert!(a.rect(Key::from("portaled")).is_some());
    drop(a);

    // A producer that outlived its engine (a task, a gesture) still writes to
    // the handle: that write must not resurrect the dead arena's ids.
    handle.mount(group("late", 30.0, 30.0));

    // A second engine indexes the same slots from the same generation, so the
    // stale owner id is *valid* in it unless the handle is arena-scoped.
    let mut b = Engine::headless(400, 300);
    b.mount(with_children(
        group("root", 400.0, 300.0),
        vec![
            Element::new(group("fresh_a", 50.0, 50.0)),
            Element::new(group("fresh_b", 50.0, 50.0)),
            Element::new(group("fresh_c", 50.0, 50.0)),
            Element::new(group("fresh_d", 50.0, 50.0)),
        ],
    ));
    b.advance(1.0 / 60.0);
    b.frame();
    b.advance(1.0 / 60.0);
    b.frame();

    assert!(
        b.rect(Key::from("portaled")).is_none(),
        "a stale handle wrote its content into a different arena"
    );
    assert!(
        b.rect(Key::from("late")).is_none(),
        "a write from a dead engine's producer landed in this arena"
    );
    assert!(b.rect(Key::from("fresh_a")).is_some());
}

/// A rival `<portal>` is refused with a log, not a panic: the rival renders
/// nothing of its own, so blanking its parent for a mistake the console already
/// names would be collateral damage. Repeated rebuilds stay refused.
#[test]
#[ntest::timeout(30_000)]
fn a_rival_portal_is_refused_without_taking_the_tree_down() {
    let handle = PortalRef::new();
    let scene = || {
        with_children(
            group("root", 400.0, 300.0),
            vec![
                Element::new(anchored("anchor", handle.clone())),
                with_children(
                    group("first_site", 100.0, 40.0),
                    vec![portal(
                        handle.clone(),
                        vec![Element::new(group("first", 40.0, 20.0))],
                    )],
                ),
                with_children(
                    group("second_site", 100.0, 40.0),
                    vec![portal(
                        handle.clone(),
                        vec![Element::new(group("second", 40.0, 20.0))],
                    )],
                ),
            ],
        )
    };
    let mut engine = engine_with(scene());
    for _ in 0..3 {
        engine.mount(scene());
        engine.advance(1.0 / 60.0);
        engine.frame();
    }

    // The whole tree survives: both sites are still laid out.
    assert!(engine.rect(Key::from("first_site")).is_some());
    assert!(engine.rect(Key::from("second_site")).is_some());
    assert!(engine.rect(Key::from("first")).is_some());
    assert!(
        engine.rect(Key::from("second")).is_none(),
        "the rival must never mount"
    );
}
