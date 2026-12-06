// Responsibility: The loader rules — a navigation that lands warms, and one that does not,
// does nothing at all.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use riode_core::reactive::Cx;
use riode_toolkit_common::cancel::{channel, Canceller};
use riode_toolkit_router::Guard;

use crate::harness::*;

/// A navigation to the route the shell is already on is not a navigation: it
/// moves nothing, so it starts no loader and retires no warm.
///
/// The commit used to retire the previous navigation's warms and run every loader
/// before the stack reported whether it had moved at all — so re-pushing the
/// current route cancelled a warm for a navigation that did nothing, and started
/// the loaders for a build that never happened.
#[test]
fn a_navigating_to_where_you_are_starts_no_loader_and_retires_no_warm() {
    let (runtime, _ambient) = harness();
    let runs: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let retired = Arc::new(AtomicBool::new(false));
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        let runs = Rc::clone(&runs);
        let retired = Arc::clone(&retired);
        riode_toolkit_router::use_router(Test::Bar)
            .loader(move |_route, _client| {
                runs.set(runs.get() + 1);
                let flag = Arc::clone(&retired);
                let (token, canceller) = channel();
                token.on_cancel(move || flag.store(true, Ordering::Release));
                canceller
            })
            .call()
    });

    nav.push(Test::Settings { page: "network" });
    assert_eq!(runs.get(), 1, "the landing ran the loader");

    // The shell is on `settings/network` now, so navigating there again moves
    // nothing: no second loader run, and the warm already in flight still stands.
    nav.push(Test::Settings { page: "network" });
    assert_eq!(runs.get(), 1, "a no-op navigation starts no loader");
    assert!(
        !retired.load(Ordering::Acquire),
        "and it retires the warm the shell is still using"
    );
    assert_eq!(nav.depth().get(), 2, "no entry was appended either");
}

/// A navigation parked behind a confirmation has not happened: it warms nothing,
/// and neither does answering no.
#[test]
fn a_pending_confirmation_starts_no_loader() {
    let (runtime, _ambient) = harness();
    let runs: Rc<Cell<u32>> = Rc::new(Cell::new(0));
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        let runs = Rc::clone(&runs);
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| match to {
                Test::Palette => Guard::Confirm(riode_toolkit_router::Confirm::new("Leave?")),
                _ => Guard::Allow,
            })
            .loader(move |_route, _client| {
                runs.set(runs.get() + 1);
                Canceller::default()
            })
            .call()
    });

    nav.push(Test::Palette);
    assert!(nav.pending().get().is_some(), "the question is parked");
    assert_eq!(runs.get(), 0, "a parked navigation warms nothing");

    nav.resolve(false);
    assert_eq!(runs.get(), 0, "answering no warms nothing");

    nav.push(Test::Palette);
    nav.resolve(true);
    assert_eq!(runs.get(), 1, "answering yes lands, and warms once");
    assert_eq!(nav.location_value(), Test::Palette);
}
