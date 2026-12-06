// Responsibility: The cache across call sites — sharing, cancellation, and what keep_previous may not leak.

// The unit tests drive `Flight` and the client directly. These drive what a view
// does: mount, read, unmount, mount elsewhere — across two *separate* component
// scopes, which is where a cache either shares or quietly duplicates.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, Exact, HookError, Runtime};
use riode_toolkit_query::{use_query, use_query_client, QueryStatus};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// A frame seam: the bridges and the task queue, until `done` or a deadline.
fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..400 {
        pump_all(runtime);
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the fetch never settled");
}

#[test]
fn two_component_scopes_on_one_key_share_one_request() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let calls = Arc::new(AtomicU32::new(0));

    let first = {
        let counter = Arc::clone(&calls);
        cx.enter_keyed("status", || {
            use_query("mail.unread")
                .fetch(move |_key, _cancel| {
                    counter.fetch_add(1, Ordering::SeqCst);
                    Ok(3u32)
                })
                .call()
        })
    };
    settle(&runtime, || first.status.get() == QueryStatus::Success);
    assert_eq!(first.data.get(), Some(3));

    // A second component mounts later and asks for the same key. It must read the
    // value the first one already paid for, not issue its own request.
    let second = cx.enter_keyed("other-panel", || {
        use_query("mail.unread")
            .fetch(|_key, _cancel| Ok(99u32))
            .stale_after(Duration::from_secs(60))
            .call()
    });

    assert_eq!(
        second.data.get(),
        Some(3),
        "the cache is shared by key, not by scope"
    );
    assert_eq!(second.status.get(), QueryStatus::Success);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one request for one key");
}

#[test]
fn a_second_key_never_sees_the_first_keys_value() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let alpha = cx.enter_keyed("panel-a", || {
        use_query("key.alpha")
            .fetch(|_key, _cancel| Ok(1u32))
            .call()
    });
    settle(&runtime, || alpha.status.get() == QueryStatus::Success);

    // `keep_previous` is a *view* fallback for one call site. Publishing the
    // previous key's value through the shared entry would show alpha's data to
    // every reader of beta, and hand it back long after alpha was gone.
    let beta = cx.enter_keyed("panel-b", || {
        use_query("key.beta")
            .fetch(|_key, _cancel| {
                std::thread::sleep(Duration::from_millis(30));
                Ok(2u32)
            })
            .keep_previous()
            .call()
    });

    assert_eq!(beta.carried, None, "a fresh call site has no previous value");
    assert_eq!(beta.data.get(), None, "beta must not inherit alpha's value");
    settle(&runtime, || beta.status.get() == QueryStatus::Success);
    assert_eq!(beta.data.get(), Some(2));
    assert_eq!(alpha.data.get(), Some(1), "and alpha is untouched by beta");
}

#[test]
fn a_cancelled_fetch_does_not_leave_a_spinner_behind() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let slow = cx.enter_keyed("status", || {
        use_query("health")
            .fetch(|_key, cancel| {
                // Long enough that the cancel below lands first, short enough
                // that a broken cancel still fails this test rather than hanging.
                for _ in 0..200 {
                    if cancel.is_cancelled() {
                        return Err(HookError::Cancelled);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(0u32)
            })
            .call()
    });

    assert!(slow.fetching.get(), "a fetch is in flight as soon as it is armed");
    slow.cancel();

    // `fetching` clears when the worker's result is applied, not when the token
    // is set: until then the work really is still running.
    settle(&runtime, || !slow.fetching.get());

    // Cancelled is not a failure, and it must not stay Pending — a view rendering
    // from `status` would spin with nothing behind it.
    assert_eq!(slow.status.get(), QueryStatus::Idle);
    assert_eq!(slow.error.get(), None);
    assert_eq!(slow.data.get(), None);
}

#[test]
fn an_error_is_a_value_and_the_previous_data_survives_it() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let attempt = Arc::new(AtomicU32::new(0));

    let query = {
        let attempt = Arc::clone(&attempt);
        cx.enter_keyed("status", || {
            use_query("flaky")
                .fetch(move |_key, _cancel| {
                    if attempt.fetch_add(1, Ordering::SeqCst) == 0 {
                        Ok(7u32)
                    } else {
                        Err(HookError::Timeout)
                    }
                })
                .call()
        })
    };

    settle(&runtime, || query.status.get() == QueryStatus::Success);
    query.refetch();
    settle(&runtime, || query.status.get() == QueryStatus::Error);

    assert_eq!(query.error.get(), Some(HookError::Timeout));
    assert_eq!(
        query.data.get(),
        Some(7),
        "a failed refetch keeps the last good value: the screen must not blank"
    );
}

#[test]
fn an_invalidation_reaches_the_stale_projection_without_a_rebuild() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let query = cx.enter_keyed("status", || {
        use_query("invited")
            .fetch(|_key, _cancel| Ok(1u32))
            .stale_after(Duration::from_secs(60))
            .call()
    });
    settle(&runtime, || query.status.get() == QueryStatus::Success);
    assert!(!query.stale.get(), "a landed value is fresh");

    let client = cx.enter_keyed("devtools", use_query_client);
    assert_eq!(client.invalidate(&Exact("invited")), 1);
    assert!(
        query.stale.get(),
        "invalidation is observed by every reader, without a rebuild"
    );

    query.refetch();
    settle(&runtime, || !query.stale.get());
    assert_eq!(query.data.get(), Some(1));
}

#[test]
fn a_seeded_value_reads_as_fresh() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let query = cx.enter_keyed("status", || {
        use_query("seeded")
            .fetch(|_key, _cancel| Ok(1u32))
            .stale_after(Duration::from_secs(60))
            .call()
    });
    settle(&runtime, || query.status.get() == QueryStatus::Success);

    let client = cx.enter_keyed("devtools", use_query_client);
    assert!(client.set_data(&"seeded", 42u32));
    assert_eq!(query.data.get(), Some(42));
    assert!(
        !query.stale.get(),
        "an optimistic write is stamped as landed, not as stale"
    );
}

/// A fetch that stays in flight until it is cancelled or half a second passes.
fn slow_fetch(
    _key: &str,
    cancel: &riode_toolkit_common::Cancel,
) -> riode_toolkit_common::HookResult<u32> {
    for _ in 0..100 {
        if cancel.is_cancelled() {
            return Err(HookError::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(7u32)
}

#[test]
fn a_second_reader_cannot_clear_the_first_readers_spinner() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let first = cx.enter_keyed("panel-a", || {
        use_query("health").fetch(|_key, cancel| slow_fetch("health", cancel))
            .call()
    });
    assert!(first.fetching.get(), "the first reader's request is out");

    // The second reader joins the flight already in flight: `fetching` is the
    // entry's, so nothing new is issued.
    let second = cx.enter_keyed("panel-b", || {
        use_query("health").fetch(|_key, cancel| slow_fetch("health", cancel))
            .call()
    });
    assert!(second.fetching.get(), "the second reader sees the same flight");

    // Its cancel is a detach: it did not start this request, so it may not abort
    // it and may not clear the spinner the first reader is waiting behind.
    second.cancel();
    assert!(
        first.fetching.get(),
        "a reader that joined someone else's flight cannot clear its spinner"
    );

    settle(&runtime, || !first.fetching.get());
    assert_eq!(
        first.data.get(),
        Some(7),
        "the request the second reader tried to cancel still answered"
    );
    assert_eq!(second.data.get(), Some(7), "and both readers see the value");
}

#[test]
fn the_owner_cancelling_ends_the_shared_flight() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let reader = cx.enter_keyed("panel-a", || {
        use_query("health").fetch(|_key, cancel| slow_fetch("health", cancel))
            .call()
    });
    assert!(reader.fetching.get());

    reader.cancel();
    assert!(
        !reader.fetching.get(),
        "the reader that started the flight ends it without waiting for the worker"
    );
    assert_eq!(reader.status.get(), QueryStatus::Idle);

    // The abandoned run must not publish: its token fired and the entry is on a
    // newer run, so the value never lands.
    settle(&runtime, || reader.status.get() == QueryStatus::Idle);
    std::thread::sleep(Duration::from_millis(60));
    pump_all(&runtime);
    pump_tasks(&runtime);
    assert_eq!(
        reader.data.get(),
        None,
        "a cancelled run cannot publish its answer"
    );
}
