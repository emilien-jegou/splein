// Responsibility: The runtime-taking storage door — a test that proves it needs no ambient scope.
//
// `Storage::for_scope` is what `use_storage` is the ambient shorthand for. What this test is about is
// the *absence* in it: no `ambient_guard`, no `Cx`, no faked component body. Two runtimes exist at
// once here, which is the case the ambient read could not express.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_store::{Scope, Storage};

/// A cache directory of this test binary's own, so nothing lands in the developer's home.
///
/// The store follows `XDG_CACHE_HOME`, and this file is the only test in its binary, so setting it
/// here cannot race another test reading the same variable.
fn redirect_the_cache() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("riode-store-door-{}", std::process::id()));
    std::env::set_var("XDG_CACHE_HOME", &root);
    root
}

#[test]
fn the_door_takes_the_runtime_it_needs() {
    let root = redirect_the_cache();
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));

    // The whole prologue: one runtime, one call. Nothing asks the thread anything.
    let storage = Storage::for_scope(&runtime, Scope::Cache);
    let again = Storage::for_scope(&runtime, Scope::Cache);
    assert!(
        Rc::ptr_eq(&storage, &again),
        "one store per runtime and scope: the second call is the same file, queue and flusher"
    );

    // The property the ambient read could not offer: a second runtime on the same thread is a second
    // store rather than a wrong answer, because the map is keyed by the runtime it is handed.
    let other = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let elsewhere = Storage::for_scope(&other, Scope::Cache);
    assert!(
        !Rc::ptr_eq(&storage, &elsewhere),
        "the map is per runtime, so two runtimes never share one store"
    );

    drop(elsewhere);
    drop(again);
    drop(storage);
    let _ = std::fs::remove_dir_all(root);
}
