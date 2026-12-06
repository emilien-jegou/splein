// Responsibility: One storage per scope — the regression test for a data-losing mix-up.

// The runtime holds one shared value per *type*, so a naive `Shared<Storage>` gave
// all three scopes the first one opened: cache entries landed in the data
// directory and settings landed in the cache directory. Both directions lose
// data, and neither shows up until a restart.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_store::{use_storage, Paths, Scope};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

#[test]
fn each_scope_gets_its_own_storage_and_directory() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let (persistent, session, cache) = cx.enter_keyed("app", || {
        (
            use_storage(Scope::Persistent),
            use_storage(Scope::Session),
            use_storage(Scope::Cache),
        )
    });

    assert_eq!(persistent.scope(), Scope::Persistent);
    assert_eq!(session.scope(), Scope::Session);
    assert_eq!(cache.scope(), Scope::Cache);

    // The directory is the scope's, decided by `Paths` — the one public answer to
    // "where does a scope live", which is why `Storage` has no `dir()` of its own.
    let paths = Paths::detect();
    assert_ne!(paths.dir(Scope::Persistent), paths.dir(Scope::Cache));
    assert_ne!(paths.dir(Scope::Persistent), paths.dir(Scope::Session));
    assert!(
        !Rc::ptr_eq(&persistent, &cache),
        "a cache entry must not be written through the persistent store"
    );
}

#[test]
fn asking_twice_for_a_scope_returns_the_same_store() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let first = cx.enter_keyed("app", || use_storage(Scope::Session));
    let second = cx.enter_keyed("panel", || use_storage(Scope::Session));
    assert!(Rc::ptr_eq(&first, &second));
}
