// Responsibility: Probes for `use_resource` — dependency-driven restarts, the state it publishes,
// and the fact that superseding a run cannot deliver a stale result.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use super::hooks::Cx;
use super::resource::{use_resource, Resource};
use super::signal::Signal;
use super::{ambient_guard, ReactiveRuntime};

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

/// A future the test releases by hand: pending until `release` is set, then ready with `value`.
struct Gate {
    release: Rc<Cell<bool>>,
    value: u32,
}

impl Future for Gate {
    type Output = Result<u32, &'static str>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.release.get() {
            Poll::Ready(Ok(self.value))
        } else {
            Poll::Pending
        }
    }
}

/// One frame's worth of driving: tickers advance, then the graph settles.
fn frame(runtime: &Rc<RefCell<ReactiveRuntime>>) {
    super::tick(runtime, 1.0 / 60.0);
}

#[test]
fn a_resource_starts_then_finishes_on_a_later_frame() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let release = Rc::new(Cell::new(false));

    let gate = Rc::clone(&release);
    let handle = cx.enter_named("Panel", move || {
        let gate = Rc::clone(&gate);
        use_resource(move || Gate {
            release: Rc::clone(&gate),
            value: 42,
        })
    });

    assert_eq!(handle.get(), Resource::Pending);
    assert!(handle.is_pending());

    frame(&runtime);
    assert_eq!(handle.get(), Resource::Pending, "still gated");

    release.set(true);
    frame(&runtime);
    assert_eq!(handle.get(), Resource::Ready(42));
    assert!(!handle.is_pending());
}

#[test]
fn a_dependency_change_restarts_the_work() {
    // The reason the hook exists: the id is read *while the future is built*, so a change to it
    // restarts the run even though the component body did not ask for anything.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let user_id = Signal::new(Rc::clone(&runtime), 1_u32);
    let started = Rc::new(Cell::new(0));

    let counting = Rc::clone(&started);
    let handle = cx.enter_named("Panel", move || {
        let counting = Rc::clone(&counting);
        use_resource(move || {
            counting.set(counting.get() + 1);
            let id = user_id.get();
            generic(id)
        })
    });
    assert_eq!(started.get(), 1);
    assert_eq!(handle.get(), Resource::Ready(1));

    user_id.set(2);
    assert_eq!(started.get(), 2, "a read dependency restarted the work");
    assert_eq!(handle.get(), Resource::Ready(2));
}

/// A ready future carrying whatever it was built with — the simplest "work" there is.
struct Generic(u32);

/// Builds a [`Generic`] future.
fn generic(value: u32) -> Generic {
    Generic(value)
}

impl Future for Generic {
    type Output = Result<u32, &'static str>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        Poll::Ready(Ok(self.0))
    }
}

#[test]
fn an_unrelated_write_does_not_restart_the_work() {
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let user_id = Signal::new(Rc::clone(&runtime), 1_u32);
    let unrelated = Signal::new(Rc::clone(&runtime), 0_u32);
    let started = Rc::new(Cell::new(0));

    let counting = Rc::clone(&started);
    let handle = cx.enter_named("Panel", move || {
        let counting = Rc::clone(&counting);
        use_resource(move || {
            counting.set(counting.get() + 1);
            generic(user_id.get())
        })
    });
    assert_eq!(started.get(), 1);

    unrelated.set(9);
    frame(&runtime);
    assert_eq!(started.get(), 1, "nothing it read moved");
    assert_eq!(handle.get(), Resource::Ready(1));
}

#[test]
fn a_rebuild_does_not_restart_the_work() {
    // A rebuild hands the instance the current closure and nothing more: the run in flight keeps
    // going, which is what makes a resource safe to declare in a body that rebuilds often.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let started = Rc::new(Cell::new(0));

    for _ in 0..3 {
        let counting = Rc::clone(&started);
        let handle = cx.enter_named("Panel", move || {
            let counting = Rc::clone(&counting);
            use_resource(move || {
                counting.set(counting.get() + 1);
                generic(7)
            })
        });
        assert_eq!(handle.get(), Resource::Ready(7));
    }
    assert_eq!(started.get(), 1, "one start for three builds");
}

#[test]
fn a_restart_clears_the_value_it_replaces() {
    // The stated policy: a restart publishes `Pending`, not the previous answer.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let release = Rc::new(Cell::new(true));

    let gate = Rc::clone(&release);
    let handle = cx.enter_named("Panel", move || {
        let gate = Rc::clone(&gate);
        use_resource(move || Gate {
            release: Rc::clone(&gate),
            value: 5,
        })
    });
    assert_eq!(handle.get(), Resource::Ready(5));

    release.set(false);
    handle.restart();
    assert_eq!(handle.get(), Resource::Pending);
    assert!(handle.is_pending());
}

#[test]
fn a_cancelled_run_never_publishes() {
    // Superseding a run cannot deliver a stale result: there is no second thread to deliver it, and
    // the future is dropped, which is the cancellation.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let release = Rc::new(Cell::new(false));

    let gate = Rc::clone(&release);
    let handle = cx.enter_named("Panel", move || {
        let gate = Rc::clone(&gate);
        use_resource(move || Gate {
            release: Rc::clone(&gate),
            value: 11,
        })
    });
    assert_eq!(handle.get(), Resource::Pending);

    handle.cancel();
    release.set(true);
    frame(&runtime);
    assert_eq!(handle.get(), Resource::Pending, "a dropped future has no result");
    assert!(!handle.is_pending());
}

#[test]
fn a_panicking_future_publishes_broken_rather_than_spinning() {
    struct Boom;

    impl Future for Boom {
        type Output = Result<u32, &'static str>;

        fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
            panic!("the work gave up");
        }
    }

    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let handle = cx.enter_named("Panel", || use_resource(|| Boom));
    match handle.get() {
        Resource::Broken(why) => assert!(why.contains("the work gave up"), "got: {why}"),
        other => panic!("a panicking future must publish `Broken`, got {other:?}"),
    }
    assert!(!handle.is_pending(), "a dead run is not a pending one");
}

#[test]
fn a_handle_reads_by_calling_it() {
    // One read spelling for every handle the app holds: `user()` is `user.get()`.
    let runtime = runtime();
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    let handle = cx.enter_named("Panel", || use_resource(|| generic(3)));
    assert_eq!(handle(), Resource::Ready(3));

    let matched = match handle() {
        Resource::Ready(value) => value,
        _ => 0,
    };
    assert_eq!(matched, 3);
    assert_eq!(handle.state().get(), Resource::Ready(3));
}
