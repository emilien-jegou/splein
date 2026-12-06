// Responsibility: Proof that a caller reads the cache through a view and writes it through one
// command — `find` answers `EntryRead`, and `set_data` is the only door into a value.

// The `compile_fail` doctest on `EntryRead` is the other half of this: `fetching()`
// is a `SignalRead`, so `client.find(&key).unwrap().fetching().set(true)` does not
// compile. What a run can check is that the sanctioned write is the one that
// stamps, and that the view sees it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::SignalRead;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, HookError, Runtime};
use riode_toolkit_query::{use_query, use_query_client, QueryStatus};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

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
fn set_data_is_the_only_route_into_the_cache() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let query = cx.enter_keyed("panel", || {
        use_query("mail.unread")
            .fetch(|_key, _cancel| Ok::<u32, HookError>(3))
            .call()
    });
    settle(&runtime, || query.status.get() == QueryStatus::Success);

    let key: &str = "mail.unread";
    let client = cx.enter_keyed("devtools", use_query_client);
    let entry = client
        .find::<&str, u32>(&key)
        .expect("the entry is cached by the mount");
    assert_eq!(entry.key(), &key, "the view answers for the key it names");
    assert_eq!(entry.data().get(), Some(3), "the view reads the cache");
    assert_eq!(entry.status().get(), QueryStatus::Success);
    assert!(!entry.fetching().get());
    assert!(entry.error().get().is_none());
    assert_eq!(entry.stale_after(), Duration::ZERO, "the first mount wins");

    // The one write. It stamps `updated_at`, promotes the status and clears the
    // error, so the seeded value is fresh rather than immediately refetched over.
    assert!(client.set_data(&key, 11u32), "the entry exists");
    assert_eq!(entry.data().get(), Some(11), "the view sees the write");
    assert_eq!(entry.status().get(), QueryStatus::Success);
    assert!(
        entry.updated_at().get().is_some(),
        "the write stamped freshness, so nobody treats it as a fetch to do"
    );
    assert_eq!(client.get_data::<&str, u32>(&key), Some(11));

    // A key with no entry is not a write, and not a view.
    assert!(!client.set_data(&"never.read", 1u32));
    assert!(client.find::<&str, u32>(&"never.read").is_none());
}
