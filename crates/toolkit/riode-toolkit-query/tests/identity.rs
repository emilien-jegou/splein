// Responsibility: The cache's identity — one slot per (fingerprint, types), never one per hash.

// `Hash` hashes a struct's fields and not its name, so two key types can fold to
// one `u64`. That used to be enough to make the cache answer one of them with the
// other's entry; these tests are the two halves of "identity is a value with
// equality". They drive the public cache: a mount creates the entry, `find`
// answers it, and `set_data` is what a value enters by.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, HookError, Runtime};
use riode_core::reactive::SignalRead;
use riode_toolkit_query::{use_query, use_query_client, QueryStatus};

/// Two key types whose `Hash` output is identical: `Hash` hashes a struct's
/// fields and not its name, so `Alpha(7)` and `Beta(7)` fold to one `u64`.
#[derive(Clone, Debug, Hash)]
struct Alpha(u64);

#[derive(Clone, Debug, Hash)]
struct Beta(u64);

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
fn two_key_types_that_hash_alike_do_not_share_a_slot() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let client = cx.enter_keyed("devtools", use_query_client);

    let alpha = cx.enter_keyed("alpha", || {
        use_query(Alpha(7))
            .fetch(|_key, _cancel| Ok::<u32, HookError>(1))
            .call()
    });
    let beta = cx.enter_keyed("beta", || {
        use_query(Beta(7))
            .fetch(|_key, _cancel| Ok::<u32, HookError>(2))
            .call()
    });
    settle(&runtime, || {
        alpha.status.get() == QueryStatus::Success && beta.status.get() == QueryStatus::Success
    });

    assert_eq!(client.len(), 2, "both are cached under their own identity");
    let alpha_entry = client
        .find::<Alpha, u32>(&Alpha(7))
        .expect("the first key type is cached");
    let beta_entry = client
        .find::<Beta, u32>(&Beta(7))
        .expect("the second key type is cached");
    assert_eq!(
        alpha_entry.data().get(),
        Some(1),
        "one fingerprint over two key types is two entries, not one shared slot"
    );
    assert_eq!(beta_entry.data().get(), Some(2));
}

#[test]
fn a_live_entry_is_never_overwritten_by_a_second_lookup() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let client = cx.enter_keyed("devtools", use_query_client);

    let first = cx.enter_keyed("first", || {
        use_query(Alpha(7))
            .fetch(|_key, _cancel| Ok::<u32, HookError>(3))
            .call()
    });
    settle(&runtime, || first.status.get() == QueryStatus::Success);
    assert!(client.set_data(&Alpha(7), 42u32), "the entry exists");

    // The same identity again: the cached entry answers, and nothing inserts over
    // it — an insert here would be the collision path handing one caller's value
    // to a key that never asked for it. A second mount with a window sees the
    // seeded value as fresh, so it fetches nothing of its own.
    let again = cx.enter_keyed("again", || {
        use_query(Alpha(7))
            .fetch(|_key, _cancel| Ok::<u32, HookError>(99))
            .stale_after(Duration::from_secs(60))
            .call()
    });
    assert_eq!(again.data.get(), Some(42), "the live value stands");
    assert_eq!(client.len(), 1, "one slot per identity");
    assert_eq!(client.get_data::<Alpha, u32>(&Alpha(7)), Some(42));
}
