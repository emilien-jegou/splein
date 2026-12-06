// Responsibility: Writes through the three scopes, then reads them back from a second runtime.

// `cargo run -p riode-toolkit-store --example storage`. Two runtimes over one set of
// directories is the whole claim of the crate: a value written before a restart is
// there after it, and a cache entry is not a setting.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_store::{use_cached, use_record, use_storage, use_stored, Paths, Scope};

fn main() {
    let root = std::env::temp_dir().join(format!("riode-store-example-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(&root).expect("temp root");
    // `Paths::detect` reads these once, so the example never touches the real
    // `~/.local/share` — an example that writes there is a bug.
    std::env::set_var("XDG_DATA_HOME", root.join("data"));
    std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
    std::env::set_var("XDG_RUNTIME_DIR", root.join("run"));

    write();
    read_back(&root);
    std::fs::remove_dir_all(&root).ok();
    println!("ok");
}

/// First process: set a value, count a visit, cache a search.
fn write() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    cx.enter_keyed("settings", || {
        let accent = use_stored("theme.accent", String::from("blue"));
        let visits = use_record::<u32>("stats.visits")
            .version(2)
            .default(|| 0)
            .migrate(1, Ok)
            .call();
        let recent = use_cached::<Vec<String>>("search.recent", Duration::from_secs(60));

        accent.set("green".to_string());
        visits.update(|count| *count += 1);
        recent.store(vec!["alpha".to_string(), "beta".to_string()]);
        println!("cached ttl: {:?} -> {:?}", recent.ttl(), recent.get());

        // A write is queued and coalesced; the flush is what makes it durable.
        let persistent = use_storage(Scope::Persistent);
        let cache = use_storage(Scope::Cache);
        let session = use_storage(Scope::Session);
        println!(
            "persistent={} flushed={} keys={:?}",
            Paths::detect().dir(Scope::Persistent).display(),
            persistent.flush(),
            persistent.keys()
        );
        println!("cache={} flushed={}", Paths::detect().dir(Scope::Cache).display(), cache.flush());
        println!("session={} flushed={}", Paths::detect().dir(Scope::Session).display(), session.flush());
    });
}

/// Second process: nothing is in memory, everything comes off the disk.
fn read_back(root: &Path) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));

    cx.enter_keyed("settings", || {
        let accent = use_stored("theme.accent", String::from("blue"));
        let visits = use_record::<u32>("stats.visits").version(2).default(|| 0).call();
        let recent = use_cached::<Vec<String>>("search.recent", Duration::from_secs(60));

        println!("after restart: accent={:?} visits={:?}", accent.get(), visits.get());
        println!("after restart: recent={:?} error={:?}", recent.get(), visits.error().get());
        assert_eq!(accent.get(), "green", "a persistent value survives the process");
        assert_eq!(visits.get(), 1, "a record counts across restarts");
        assert_eq!(recent.get(), Some(vec!["alpha".to_string(), "beta".to_string()]));
        assert!(visits.error().get().is_none(), "a readable record reports no error");
    });

    let cache_file: PathBuf = root.join("cache");
    assert!(cache_file.exists(), "both scopes have a directory of their own");
}
