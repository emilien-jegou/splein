// Responsibility: A namespace prefixes its keys — the regression test for a
// cross-crate key collision.

// Two crates that pick the same key used to share one file, and the loser's
// value was simply gone. A namespace is a prefix over the scope's storage, so
// the collision cannot happen; these tests pin the prefix, the boundary
// (a key that reads like a prefix is not one), and the isolation of `keys`.
//
// Every test takes a namespace name of its own: they share a scope directory
// with the rest of this binary, so a name is what keeps them independent. The
// hooks are taken inside `enter_keyed` because a hook needs a component body.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_store::{use_cached, use_scoped, use_storage, Paths, Scope};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

#[test]
fn two_crates_with_one_key_do_not_share_a_value() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let (settings, plugin, storage) = cx.enter_keyed("app", || {
        let storage = use_storage(Scope::Session);
        (
            storage
                .namespace("collide-settings")
                .stored("theme.accent", "blue".to_string()),
            storage
                .namespace("collide-plugin")
                .stored("theme.accent", "green".to_string()),
            Rc::clone(&storage),
        )
    });

    settings.set("red".to_string());
    plugin.set("violet".to_string());
    storage.namespace("collide-settings").flush();

    assert_eq!(
        storage.namespace("collide-settings").keys().expect("keys"),
        vec!["theme.accent".to_string()],
        "the namespace reports its own keys, unprefixed"
    );
    assert_eq!(
        storage.namespace("collide-plugin").keys().expect("keys"),
        vec!["theme.accent".to_string()]
    );
    assert_eq!(settings.get(), "red");
    assert_eq!(plugin.get(), "violet");

    storage.namespace("collide-settings").remove("theme.accent");
    storage.namespace("collide-plugin").remove("theme.accent");
}

#[test]
fn a_namespace_removes_only_its_own_key() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let (settings, plugin, storage) = cx.enter_keyed("app", || {
        let storage = use_storage(Scope::Cache);
        (
            storage.namespace("remove-settings").stored("accent", 1u32),
            storage.namespace("remove-plugin").stored("accent", 2u32),
            Rc::clone(&storage),
        )
    });
    settings.set(10);
    plugin.set(20);

    let settings_space = storage.namespace("remove-settings");
    settings_space.flush();
    assert_eq!(settings_space.scope(), Scope::Cache);
    assert_eq!(settings_space.name(), "remove-settings");

    assert!(settings_space.remove("accent"));
    assert!(settings_space.keys().expect("keys").is_empty());
    assert_eq!(
        storage.namespace("remove-plugin").keys().expect("keys"),
        vec!["accent".to_string()],
        "removing one crate's key must not touch another's"
    );
    storage.namespace("remove-plugin").remove("accent");
}

#[test]
fn a_key_that_reads_like_a_prefix_does_not_cross_the_boundary() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let (root, namespaced, storage) = cx.enter_keyed("app", || {
        let storage = use_storage(Scope::Session);
        (
            use_scoped(Scope::Session, "boundary/accent", String::new()),
            storage
                .namespace("boundary")
                .stored("accent", "namespace-value".to_string()),
            Rc::clone(&storage),
        )
    });
    namespaced.set("namespace-value".to_string());
    storage.namespace("boundary").flush();

    // The root space's `boundary/accent` and the namespace `boundary`'s
    // `accent` are two files: the prefix carries a trailing slash, so the root
    // key escapes to `boundary%2Faccent` while the namespace owns
    // `boundary%2Faccent` only through its own prefix.
    assert_eq!(root.get(), "", "the namespace's write must not reach the root");
    assert_eq!(namespaced.get(), "namespace-value");
    assert_eq!(
        storage.namespace("boundary").keys().expect("keys"),
        vec!["accent".to_string()],
        "the namespace must not claim the root space's `boundary/accent`"
    );

    root.set("root-value".to_string());
    storage.flush();
    assert_eq!(
        storage.namespace("boundary").keys().expect("keys"),
        vec!["accent".to_string()],
        "a root write must not appear inside the namespace"
    );
    storage.namespace("boundary").remove("accent");
    storage.remove("boundary/accent");
}

#[test]
fn a_namespaced_cache_does_not_write_the_root_key() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let (cache, storage, root) = cx.enter_keyed("app", || {
        let storage = use_storage(Scope::Cache);
        let cache = storage
            .namespace("cache-search")
            .cached::<Vec<String>>("recent", Duration::from_secs(60));
        let root = use_cached::<Vec<String>>("recent", Duration::from_secs(60));
        (cache, Rc::clone(&storage), root)
    });
    cache.store(vec!["firefox".to_string()]);
    assert_eq!(cache.get(), Some(vec!["firefox".to_string()]));

    storage.namespace("cache-search").flush();
    assert_eq!(
        root.get(),
        None,
        "the namespace must not write the app's own `recent`"
    );

    cache.invalidate();
    assert!(storage.namespace("cache-search").keys().expect("keys").is_empty());
}

#[test]
fn a_namespaced_record_round_trips_under_the_prefix() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let (record, path, storage) = cx.enter_keyed("app", || {
        let storage = use_storage(Scope::Persistent);
        let record = storage
            .namespace("record-prefs")
            .record::<u32>("volume")
            .default(|| 5)
            .call();
        record.set(7);
        let path = Paths::detect().dir(Scope::Persistent).to_path_buf();
        (record, path, Rc::clone(&storage))
    });
    assert_eq!(record.get(), 7);
    record.flush();

    // The file is the namespace's, not the app's: one scope directory, and the
    // record landed inside the prefix.
    let name = std::fs::read_dir(&path)
        .expect("read the persistent scope")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .find(|name| name.starts_with("record-prefs"))
        .expect("the record must land under its namespace prefix");
    assert!(
        name.contains("volume"),
        "{name} must still name the key it holds"
    );
    storage.namespace("record-prefs").remove("volume");
}
