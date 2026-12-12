// Responsibility: That a persisted read comes back on the next launch with its original age, that an
// over-age value loads as absent, and that nothing persists unless the call site asked.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, Exact, HookError, Runtime};
use riode_toolkit_query::{QueryPersister, QueryStatus, use_query, use_query_client};
use riode_toolkit_store::{Scope, Storage};

/// One key type, so a pattern can name it and its debug spelling is stable across two "launches".
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct Users;

/// A key the persister's pattern will refuse.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct Secrets;

fn unique_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("riode-query-persist-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// Frames for a fixed count: "nothing should happen" has no condition to wait on.
fn frames(runtime: &Runtime, count: usize) {
    for _ in 0..count {
        pump_all(runtime);
        pump_tasks(runtime);
        std::thread::sleep(Duration::from_millis(5));
    }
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
    panic!("it never settled");
}

#[test]
fn a_persisted_value_comes_back_on_the_next_launch_without_a_fetch() {
    let dir = unique_dir("relaunch");
    let calls = Arc::new(AtomicU32::new(0));

    // First launch: the fetch pays for the value, and the persister writes it behind.
    {
        let (runtime, _ambient) = harness();
        let cx = Cx::new(Rc::clone(&runtime));
        let store = Storage::at(dir.clone(), Scope::Cache);
        let counted = Arc::clone(&calls);
        let seeded = Rc::clone(&store);

        let query = cx.enter_keyed("panel", move || {
            QueryPersister::attach(use_query_client())
                .store(Rc::clone(&seeded))
                .call();
            use_query(Users)
                .fetch(move |_key, _cancel| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok::<Vec<String>, HookError>(vec!["ada".to_string()])
                })
                .stale_after(Duration::from_secs(60))
                .persist()
                .call()
        });
        settle(&runtime, || query.status.get() == QueryStatus::Success);
        assert_eq!(query.data.get(), Some(vec!["ada".to_string()]));
        // The write is queued; the flusher would publish it on a frame, and a shutdown drains it.
        store.flush();
        assert_eq!(store.keys().expect("a readable dir").len(), 1, "one key on disk");
    }

    // Second launch: a fresh runtime, the same directory, and a fetch that would answer something else —
    // so "the value came from disk" is provable rather than plausible.
    {
        let (runtime, _ambient) = harness();
        let cx = Cx::new(Rc::clone(&runtime));
        let store = Storage::at(dir.clone(), Scope::Cache);
        let counted = Arc::clone(&calls);
        let seeded = Rc::clone(&store);

        let query = cx.enter_keyed("panel", move || {
            QueryPersister::attach(use_query_client())
                .store(Rc::clone(&seeded))
                .call();
            use_query(Users)
                .fetch(move |_key, _cancel| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok::<Vec<String>, HookError>(vec!["grace".to_string()])
                })
                // A minute of freshness, and the value on disk is seconds old: it is served, not refetched.
                .stale_after(Duration::from_secs(60))
                .persist()
                .call()
        });

        assert_eq!(
            query.data.get(),
            Some(vec!["ada".to_string()]),
            "the value is on hand on the mount frame, before any fetch could land"
        );
        assert_eq!(query.status.get(), QueryStatus::Success);
        frames(&runtime, 10);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "one fetch in total, from the first launch: the second was served from disk"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_value_older_than_max_age_loads_as_absent() {
    let dir = unique_dir("stale");
    let calls = Arc::new(AtomicU32::new(0));

    {
        let (runtime, _ambient) = harness();
        let cx = Cx::new(Rc::clone(&runtime));
        let store = Storage::at(dir.clone(), Scope::Cache);
        let counted = Arc::clone(&calls);
        let seeded = Rc::clone(&store);

        let query = cx.enter_keyed("panel", move || {
            QueryPersister::attach(use_query_client())
                .store(Rc::clone(&seeded))
                .call();
            use_query(Users)
                .fetch(move |_key, _cancel| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok::<Vec<String>, HookError>(vec!["ada".to_string()])
                })
                .persist()
                .call()
        });
        settle(&runtime, || query.status.get() == QueryStatus::Success);
        store.flush();
    }

    {
        let (runtime, _ambient) = harness();
        let cx = Cx::new(Rc::clone(&runtime));
        let store = Storage::at(dir.clone(), Scope::Cache);
        let counted = Arc::clone(&calls);
        let seeded = Rc::clone(&store);

        let query = cx.enter_keyed("panel", move || {
            // Zero age allowed: whatever is on disk is already too old, so it loads as absent — not as a
            // stale value to paint over a spinner.
            QueryPersister::attach(use_query_client())
                .store(Rc::clone(&seeded))
                .max_age(Duration::ZERO)
                .call();
            use_query(Users)
                .fetch(move |_key, _cancel| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok::<Vec<String>, HookError>(vec!["grace".to_string()])
                })
                .persist()
                .call()
        });

        assert_eq!(query.data.get(), None, "the disk entry was refused, not softened");
        settle(&runtime, || query.status.get() == QueryStatus::Success);
        assert_eq!(query.data.get(), Some(vec!["grace".to_string()]));
        assert_eq!(calls.load(Ordering::SeqCst), 2, "the second launch fetched");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pattern_refuses_a_key_the_call_site_opted_in() {
    let dir = unique_dir("pattern");

    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let store = Storage::at(dir.clone(), Scope::Cache);
    let seeded = Rc::clone(&store);

    cx.enter_keyed("panel", move || {
        QueryPersister::attach(use_query_client())
            .store(Rc::clone(&seeded))
            // A library's ceiling over its own key space: only `Users` may persist, whatever its callers
            // wrote.
            .only(Exact(Users))
            .call();
        use_query(Secrets)
            .fetch(|_key, _cancel| Ok::<Vec<String>, HookError>(vec!["token".to_string()]))
            .persist()
            .call();
    });
    frames(&runtime, 20);
    let client = cx.enter_keyed("devtools", use_query_client);
    assert_eq!(client.keys().len(), 1, "the entry exists, only its disk copy was refused");
    store.flush();

    assert!(
        store.keys().expect("a readable dir").is_empty(),
        "the pattern said no, so nothing reached the disk"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
