// Responsibility: The router hook inside a real component scope — history and guards.

mod harness;
mod loaders;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use riode_core::reactive::Cx;
use riode_toolkit_common::cancel::{channel, Canceller};
use riode_toolkit_router::{Guard, Route};

use harness::*;

/// The missing attribute is the finding: the body was there and never ran.
#[test]
fn push_back_and_forward_move_the_location() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    assert_eq!(nav.location_value(), Test::Bar);

    nav.push(Test::Settings { page: "network" });
    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
    assert!(nav.can_go_back().get());
    assert_eq!(nav.depth().get(), 2);

    nav.back();
    assert_eq!(nav.location_value(), Test::Bar);
    assert!(!nav.can_go_back().get());
    assert!(nav.can_go_forward().get());

    nav.forward();
    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
}

#[test]
fn navigating_to_where_you_are_is_not_a_navigation() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push(Test::Bar);
    assert_eq!(nav.depth().get(), 1);

    nav.push(Test::Palette);
    nav.push(Test::Palette);
    assert_eq!(nav.depth().get(), 2);
}

#[test]
fn replace_overwrites_instead_of_growing_the_stack() {
    let (runtime, _ambient) = harness();
    let nav = router(&runtime);

    nav.push(Test::Settings { page: "network" });
    nav.replace(Test::Settings { page: "display" });
    assert_eq!(nav.depth().get(), 2);
    assert_eq!(nav.location_value(), Test::Settings { page: "display" });
}

#[test]
fn a_denied_navigation_leaves_the_location_untouched() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| {
                if matches!(to, Test::Settings { .. }) {
                    Guard::Deny
                } else {
                    Guard::Allow
                }
            })
            .call()
    });

    nav.push(Test::Settings { page: "network" });
    assert_eq!(nav.location_value(), Test::Bar);
    assert_eq!(nav.depth().get(), 1);
}

#[test]
fn a_confirm_parks_the_navigation_until_the_user_answers() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| {
                if matches!(to, Test::Palette) {
                    Guard::Confirm(riode_toolkit_router::Confirm::new("Discard draft?"))
                } else {
                    Guard::Allow
                }
            })
            .call()
    });

    nav.push(Test::Palette);
    assert_eq!(nav.location_value(), Test::Bar);
    let pending = nav.pending().get().expect("a question is waiting");
    assert_eq!(pending.confirm.prompt, "Discard draft?");

    nav.resolve(false);
    assert_eq!(nav.location_value(), Test::Bar);
    assert!(nav.pending().get().is_none());

    nav.push(Test::Palette);
    nav.resolve(true);
    assert_eq!(nav.location_value(), Test::Palette);
}

#[test]
fn a_redirect_goes_somewhere_else_entirely() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| match to {
                Test::Settings { .. } => Guard::Redirect(Test::Launcher {
                    query: "settings".to_string(),
                }),
                _ => Guard::Allow,
            })
            .call()
    });

    nav.push(Test::Settings { page: "display" });
    assert_eq!(
        nav.location_value(),
        Test::Launcher {
            query: "settings".to_string()
        }
    );
}

#[test]
fn a_loader_warms_the_cache_before_the_route_becomes_current() {
    let (runtime, _ambient) = harness();
    let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .loader(move |route, _client| {
                log.borrow_mut().push(route.to_uri());
                // A synchronous loader has nothing to cancel.
                Canceller::default()
            })
            .call()
    });

    nav.push(Test::Settings { page: "network" });
    assert_eq!(
        seen.borrow().as_slice(),
        &["riode://settings/network".to_string()]
    );
    // The loader ran for the destination, not for the route we left.
    assert_eq!(nav.location_value(), Test::Settings { page: "network" });
}


#[test]
fn a_navigation_retires_every_loader_s_in_flight_warm() {
    let (runtime, _ambient) = harness();
    let first_cancelled = Arc::new(AtomicBool::new(false));
    let second_cancelled = Arc::new(AtomicBool::new(false));
    let runs: Rc<Cell<u32>> = Rc::new(Cell::new(0));

    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .loader({
                let flag = Arc::clone(&first_cancelled);
                let runs = Rc::clone(&runs);
                move |_route, _client| {
                    // Counted on the main thread; only the flag crosses to the
                    // thread, so the spawned closure stays `Send`.
                    runs.set(runs.get() + 1);
                    // The loader hands the warm to a backend thread; the thread
                    // leaves the moment cancellation is observed (yield-spin,
                    // no sleep).
                    let flag = Arc::clone(&flag);
                    let (token, canceller) = channel();
                    thread::spawn(move || {
                        while !token.is_cancelled() {
                            thread::yield_now();
                        }
                        flag.store(true, Ordering::Release);
                    });
                    canceller
                }
            })
            .loader({
                let flag = Arc::clone(&second_cancelled);
                move |_route, _client| {
                    let flag = Arc::clone(&flag);
                    let (token, canceller) = channel();
                    // The second loader's warm registers a cancel hook.
                    token.on_cancel(move || flag.store(true, Ordering::Release));
                    canceller
                }
            })
            .call()
    });

    nav.push(Test::Settings { page: "network" });
    assert_eq!(runs.get(), 1);

    // The second navigation retires the first navigation's warm — BOTH
    // loaders' cancels, not only the last loader's. The second loader's hook
    // runs synchronously inside `cancel()`; the spawned thread observes its
    // token within a few yields.
    nav.push(Test::Palette);
    assert!(second_cancelled.load(Ordering::Acquire));
    let mut spins = 0u32;
    while !first_cancelled.load(Ordering::Acquire) {
        assert!(spins < 1_000_000, "the first loader's warm was never retired");
        spins += 1;
        thread::yield_now();
    }
}

#[test]
fn a_guard_that_builds_the_router_does_not_panic() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| {
                // Re-enters the runtime's router construction while the
                // navigation is deciding — the router must not be holding the
                // guards' cell open across the callback.
                let _router = riode_toolkit_router::use_router(Test::Bar).call();
                if matches!(to, Test::Palette) {
                    Guard::Deny
                } else {
                    Guard::Allow
                }
            })
            .call()
    });

    cx.enter_keyed("shell", || nav.push(Test::Palette));
    assert_eq!(nav.location_value(), Test::Bar);
    assert_eq!(nav.depth().get(), 1);
}

#[test]
fn a_no_op_step_clears_a_pending_confirmation() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let nav = cx.enter_keyed("shell", || {
        riode_toolkit_router::use_router(Test::Bar)
            .guard(|_from, to| {
                if matches!(to, Test::Palette) {
                    Guard::Confirm(riode_toolkit_router::Confirm::new("Close the palette?"))
                } else {
                    Guard::Allow
                }
            })
            .call()
    });

    nav.push(Test::Palette);
    assert!(nav.pending().get().is_some());

    // At the bottom of the stack `back()` is a no-op — the same treatment as
    // a landing navigation: no stale question stays armed.
    nav.back();
    assert!(nav.pending().get().is_none());

    // And a late answer has nothing left to commit.
    nav.resolve(true);
    assert!(nav.pending().get().is_none());
    assert_eq!(nav.location_value(), Test::Bar);
    assert_eq!(nav.depth().get(), 1);
}
