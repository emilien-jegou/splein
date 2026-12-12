// Responsibility: That the cache scope's byte ceiling evicts by write time, and that it can never reach a
// scope whose values are the app's data rather than a cache.

use std::time::Duration;

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use std::cell::RefCell;
use std::rc::Rc;

use crate::scope::Scope;
use crate::storage::Storage;

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("riode-store-budget-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn runtime() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    (runtime, guard)
}

/// Backdates a key's file: the order the budget evicts in is the order the files were written, so a test
/// has to be able to say when each one was.
fn backdate(dir: &std::path::Path, key: &str, by: Duration) {
    let path = dir.join(crate::naming::file_name(key));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("the key's file");
    file.set_modified(std::time::SystemTime::now() - by)
        .expect("backdate");
}

#[test]
fn the_oldest_written_entries_go_first_and_only_until_the_budget_fits() {
    let dir = scratch("evict");
    let (_runtime, _guard) = runtime();
    let store = Storage::at(dir.clone(), Scope::Cache);

    // Three entries of a hundred bytes each, written an hour, a minute and a second ago.
    for (key, age) in [
        ("oldest", Duration::from_secs(3_600)),
        ("middle", Duration::from_secs(60)),
        ("newest", Duration::from_secs(1)),
    ] {
        store.write_json(key, &vec!["x".repeat(120)]);
        store.flush();
        backdate(&dir, key, age);
    }
    assert_eq!(store.keys().expect("a readable dir").len(), 3);

    // Room for two of the three (each is about 124 bytes): the entry nobody has rewritten for an hour
    // goes, and nothing else.
    store.set_byte_budget(Some(250));
    let report = store.flush_report();
    assert_eq!(report.evicted, 1, "one entry was enough to fit");

    let left = store.keys().expect("a readable dir");
    assert!(!left.iter().any(|key| key == "oldest"), "the oldest went: {left:?}");
    assert!(left.iter().any(|key| key == "middle"));
    assert!(left.iter().any(|key| key == "newest"));

    // And a value written after the ceiling is in force is kept: the drain evicts the coldest, never the
    // key it just published.
    store.write_json("just-written", &vec!["y".repeat(120)]);
    let report = store.flush_report();
    assert!(report.evicted >= 1, "the ceiling still applies");
    assert!(
        store.keys().expect("a readable dir").iter().any(|key| key == "just-written"),
        "the newest write is the last thing to be evicted"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_budget_cannot_evict_from_a_scope_whose_values_are_data() {
    let dir = scratch("persistent");
    let (_runtime, _guard) = runtime();
    let store = Storage::at(dir.clone(), Scope::Persistent);

    for key in ["volume", "theme"] {
        store.write_json(key, &"set".to_string());
        store.flush();
    }

    // Asking is legal and does nothing: deleting a setting to make room for a cache is not a trade this
    // store offers.
    store.set_byte_budget(Some(1));
    let report = store.flush_report();
    assert_eq!(report.evicted, 0);
    assert_eq!(store.keys().expect("a readable dir").len(), 2);
    std::fs::remove_dir_all(&dir).ok();
}
