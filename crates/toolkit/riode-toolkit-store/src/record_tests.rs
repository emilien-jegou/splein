// Responsibility: Proof that a record's read happens once per mounted record, not once per build.

use super::*;
use crate::Storage;
use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Prefs {
    name: String,
    #[serde(default)]
    seen: u32,
}

fn runtime() -> Rc<RefCell<ReactiveRuntime>> {
    Rc::new(RefCell::new(ReactiveRuntime::new()))
}

fn shared_store(tag: &str) -> (PathBuf, Rc<Storage>) {
    let dir = std::env::temp_dir().join(format!(
        "riode-record-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    let storage = Rc::new(Storage::open(dir.clone(), Scope::Session));
    (dir, storage)
}

/// A v1 → v2 record whose migration counts how often it runs.
fn build(storage: Rc<Storage>, migrations: Rc<Cell<u32>>) -> impl Fn() -> Record<Prefs> {
    move || {
        let counter = Rc::clone(&migrations);
        record_in::<Prefs>(Handle::root(Rc::clone(&storage)), "prefs".to_string())
            .version(2)
            .default(|| Prefs {
                name: "unset".to_string(),
                seen: 0,
            })
            .migrate(1, move |mut value| {
                counter.set(counter.get() + 1);
                let object = value
                    .as_object_mut()
                    .ok_or("a v1 payload is an object of fields")?;
                // v1 had only `name`; v2 also counts what has been seen.
                object.insert("seen".to_string(), serde_json::json!(0));
                Ok(value)
            })
            .call()
    }
}

#[test]
fn a_rebuild_neither_rereads_nor_remigrates_the_record() {
    let rt = runtime();
    let _ambient = ambient_guard(&rt);
    let (dir, storage) = shared_store("rebuild");
    std::fs::write(
        dir.join("prefs.json"),
        br#"{"version":1,"value":{"name":"old"}}"#,
    )
    .expect("write");
    let migrations = Rc::new(Cell::new(0));
    let cx = Cx::new(Rc::clone(&rt));

    let first = cx.enter_keyed(
        "record",
        build(Rc::clone(&storage), Rc::clone(&migrations)),
    );
    assert_eq!(
        first.get(),
        Prefs {
            name: "old".to_string(),
            seen: 0
        },
        "the stored v1 payload is migrated on the way in"
    );
    assert_eq!(migrations.get(), 1, "one build, one migration");

    // An edit that may not have reached the disk yet must survive a rebuild, and no rebuild may
    // run the migration again: the read is a first-build fact.
    first.set(Prefs {
        name: "new".to_string(),
        seen: 3,
    });
    let second = cx.enter_keyed(
        "record",
        build(Rc::clone(&storage), Rc::clone(&migrations)),
    );
    let third = cx.enter_keyed(
        "record",
        build(Rc::clone(&storage), Rc::clone(&migrations)),
    );
    assert_eq!(second.get(), third.get(), "a rebuild keeps the value");
    assert_eq!(
        third.get(),
        Prefs {
            name: "new".to_string(),
            seen: 3
        },
        "the edit survives two rebuilds"
    );
    assert_eq!(migrations.get(), 1, "three builds, one migration");

    storage.flush();
    std::fs::remove_dir_all(&dir).ok();
}
