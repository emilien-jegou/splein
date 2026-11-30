// Responsibility: Drives the query cache headlessly — sharing, one flight per key, invalidation.

// `cargo run -p riode-toolkit-query --example cache`. A fetch runs on a worker
// thread and is applied on the runtime's thread by `pump_tasks`, so this example
// is also the smallest honest driver of it: what an engine does at a frame seam,
// done in a loop.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{Equality, HookError, Runtime};
use riode_toolkit_query::{use_query, use_query_client, QueryStatus, Query};

fn main() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let calls = Arc::new(AtomicU32::new(0));

    // Two call sites, one key. The second must not issue a request of its own,
    // whatever work it declared.
    let (status, duplicate, broken) = cx.enter_keyed("dashboard", || {
        let counter = Arc::clone(&calls);
        let status = use_query("status")
            .fetch(move |_key, _cancel| {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok(7u32)
            })
            .call();
        let duplicate = use_query("status")
            .fetch(|_key, _cancel| Ok(99u32))
            .stale_after(Duration::from_secs(30))
            .call();
        let broken = use_query("broken")
            .fetch(|_key, _cancel| Err(HookError::Timeout))
            .call();
        (status, duplicate, broken)
    });

    wait(&runtime, || settled(&status));
    println!(
        "status: {:?} data={:?} fetching={} stale={}",
        status.status.get(),
        status.data.get(),
        status.fetching.get(),
        status.stale.get()
    );
    assert_eq!(status.data.get(), Some(7));
    assert_eq!(
        duplicate.data.get(),
        Some(7),
        "one key, one flight: the second call site reads what the first fetched"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1, "exactly one request");

    wait(&runtime, || settled(&broken));
    println!("broken: {:?} error={:?}", broken.status.get(), broken.error.get());
    assert_eq!(broken.status.get(), QueryStatus::Error);
    assert_eq!(broken.error.get(), Some(HookError::Timeout));

    // A projection: the string is allocated on every publish, the equality policy
    // is what stops every poll looking like a change.
    let shown = cx.enter_keyed("dashboard", || {
        status.select(|value| value.to_string(), Equality::Shallow)
    });
    println!("select -> {:?}", shown.get());
    assert_eq!(shown.get().as_deref(), Some("7"));

    // Invalidate, then refetch: the second request is the point of the cache
    // being a cache rather than a memo.
    let client = cx.enter_keyed("dashboard", use_query_client);
    let invalidated = client.invalidate::<&str, _>(&riode_toolkit_common::All);
    println!("invalidated {invalidated} entries");
    assert_eq!(invalidated, 2);
    status.refetch();
    wait(&runtime, || settled(&status));
    assert_eq!(calls.load(Ordering::SeqCst), 2, "refetch issues a second request");
    assert_eq!(client.get_data::<&str, u32>(&"status"), Some(7));

    println!("ok");
}

fn settled(query: &Query<u32>) -> bool {
    !query.fetching.get() && query.status.get() != QueryStatus::Pending
}

/// Applies completed work like a frame seam would, until `done` says stop.
fn wait(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..400 {
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the fetch never landed");
}
