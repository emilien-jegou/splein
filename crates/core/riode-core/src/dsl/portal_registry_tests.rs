// Single responsibility: Tests for the portal registry — arena scoping, and a rival portal refused without a panic.

use super::imports::*;
use super::portal::portal;
use super::portal_ref::PortalRef;
use super::portal_teardown_tests::{anchored, engine_with, group, with_children};
use super::{ContainerDef, Element};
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

/// Two sessions, one registry: a drain is only ever about its own handles.
///
/// The registry is shared because a `<portal on=…>` element is dropped by the time the drain needs
/// the handle, so it is a rendezvous and not an owner. What it must never be is a place one window's
/// frame rewrites another window's bindings — which is what it did: a foreign handle used to be
/// *cleared* on sight, so the second window's first frame released the first window's anchor and its
/// content stopped mounting.
#[test]
#[ntest::timeout(30_000)]
fn one_sessions_drain_leaves_the_others_portal_bound() {
    let handle = PortalRef::new();
    let mut first = engine_with(with_children(
        group("root", 400.0, 300.0),
        vec![
            Element::new(anchored("anchor", handle.clone())),
            portal(
                handle.clone(),
                vec![Element::new(group("portaled", 40.0, 20.0))],
            ),
        ],
    ));
    assert!(first.rect(Key::from("portaled")).is_some());

    // A second session runs whole frames: its drain must not touch the first one's handle.
    let mut second = engine_with(with_children(
        group("root", 400.0, 300.0),
        vec![Element::new(group("other", 50.0, 50.0))],
    ));
    second.advance(1.0 / 60.0);
    second.frame();
    assert!(
        second.rect(Key::from("portaled")).is_none(),
        "the first window's content did not land in the second"
    );

    // And the first session still mounts its content: its anchor was never released.
    handle.mount(group("second_batch", 40.0, 20.0));
    first.advance(1.0 / 60.0);
    first.frame();
    assert!(
        first.rect(Key::from("second_batch")).is_some(),
        "a foreign drain released this session's anchor"
    );
}

/// A finished session hands its handles back.
///
/// The registry holds them strongly and cannot know an arena is gone — an id from a dead arena is
/// indistinguishable from a live one. Left to the drain, every engine ever dropped would leave its
/// handles behind for the process's life.
#[test]
#[ntest::timeout(30_000)]
fn a_dropped_session_takes_its_portal_handles_with_it() {
    use super::portal_registry::live_count;

    let baseline = live_count();
    let handle = PortalRef::new();
    assert_eq!(
        live_count(),
        baseline,
        "a minted handle joins no session: there is no tree to file it under yet"
    );

    {
        let mut engine = engine_with(with_children(
            group("root", 400.0, 300.0),
            vec![
                Element::new(anchored("anchor", handle.clone())),
                portal(
                    handle.clone(),
                    vec![Element::new(group("portaled", 40.0, 20.0))],
                ),
            ],
        ));
        assert!(engine.rect(Key::from("portaled")).is_some());
        assert_eq!(live_count(), baseline + 1, "the claiming tree filed it");
    }

    assert_eq!(
        live_count(),
        baseline,
        "the registry does not outlive the tree that bound the handle"
    );
}

/// A handle is filed by the session that claims it, once per session — and neither session's
/// registry can see, release or blank the other's filing.
///
/// That is the invariant the old mint-time filing could not express: one handle owned by nobody in
/// particular, sitting in one list every drain walked, with cross-session safety left to a filter.
#[test]
#[ntest::timeout(30_000)]
fn each_claiming_session_files_the_handle_once_and_releases_only_its_own() {
    use super::portal_registry::live_count;

    let scene = |handle: &PortalRef| {
        with_children(
            group("root", 400.0, 300.0),
            vec![
                Element::new(anchored("anchor", handle.clone())),
                portal(
                    handle.clone(),
                    vec![Element::new(group("portaled", 40.0, 20.0))],
                ),
            ],
        )
    };
    let baseline = live_count();
    let handle = PortalRef::new();

    let first = engine_with(scene(&handle));
    assert_eq!(live_count(), baseline + 1, "one session, one filing");

    let second = engine_with(scene(&handle));
    assert_eq!(
        live_count(),
        baseline + 2,
        "the second session filed the same handle under its own arena"
    );

    drop(second);
    assert_eq!(
        live_count(),
        baseline + 1,
        "a session's teardown took its own filing and left the survivor's"
    );
    drop(first);
    assert_eq!(live_count(), baseline);
}
