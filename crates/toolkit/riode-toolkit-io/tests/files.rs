// Responsibility: Hermetic tests for FileView and JsonConfig — temp files, no engine.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_io::{FileView, JsonConfig};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct BarConfig {
    height: f32,
    #[serde(default)]
    label: String,
}

fn unique_dir(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("rio-io-test-{}-{tag}", std::process::id()))
}

fn runtime() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let guard = ambient_guard(&runtime);
    (runtime, guard)
}

fn wait_for(pump: impl Fn() -> usize, deadline: Duration, condition: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < deadline {
        pump();
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    pump();
    condition()
}

#[test]
fn a_file_read_lands_as_contents() {
    let (_runtime, _guard) = runtime();
    let dir = std::env::temp_dir().join(format!("rio-io-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("note.txt");
    std::fs::write(&path, "hello").unwrap();

    let file = FileView::read(_runtime.clone(), &path);
    assert!(wait_for(|| file.pump(), Duration::from_secs(5), || file.contents().get().is_some()));
    assert_eq!(file.contents().get(), Some("hello".to_string()));
    assert!(file.error().get().is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_missing_file_reports_an_error_not_a_panic() {
    let (_runtime, _guard) = runtime();
    let file = FileView::read(_runtime.clone(), "/nonexistent/rio-test");
    assert!(wait_for(|| file.pump(), Duration::from_secs(5), || file.error().get().is_some()));
    assert_eq!(file.contents().get(), None);
    assert!(!file.availability().available().get());
}

#[test]
fn an_atomic_write_round_trips() {
    let (_runtime, _guard) = runtime();
    let dir = unique_dir("write");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");

    let config: JsonConfig<BarConfig> =
        JsonConfig::open(_runtime.clone(), &path, BarConfig { height: 48.0, label: String::new() });
    assert_eq!(config.value().get().height, 48.0, "default when the file is absent");

    config.set(BarConfig { height: 32.0, label: "left".into() }).unwrap();
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert_eq!(config.value().get(), serde_json::from_str(&on_disk).unwrap());
    // no temp files left behind
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains("rio-tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temp files are renamed, never left behind");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_oversized_file_reports_an_error_not_memory() {
    // A caller-selected path is untrusted: a gigabyte of log must be a message
    // on `error()`, not a gigabyte of `contents()`. The metadata check refuses it
    // before the allocation, which is why the read never starts.
    let (_runtime, _guard) = runtime();
    let dir = unique_dir("oversized");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("huge.txt");
    std::fs::write(&path, vec![b'x'; 2 * 1024 * 1024]).unwrap();

    let file = FileView::read(_runtime.clone(), &path);
    assert!(wait_for(|| file.pump(), Duration::from_secs(5), || file.error().get().is_some()));
    let reason = file.error().get().expect("an error, not a panic");
    assert!(reason.contains("over the"), "{reason}");
    assert_eq!(file.contents().get(), None, "nothing was materialised");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_superseded_config_edit_queues_once() {
    // Two edits land between pumps. The watcher's slot holds the newest text and
    // one wake-up, so the host drains once and parses the last edit — it does not
    // walk a queue of superseded copies.
    let (_runtime, _guard) = runtime();
    let dir = unique_dir("superseded");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");
    std::fs::write(&path, r#"{"height": 10.0, "label": "first"}"#).unwrap();

    let config: JsonConfig<BarConfig> =
        JsonConfig::open(_runtime.clone(), &path, BarConfig { height: 48.0, label: String::new() });
    assert!(wait_for(
        || config.pump(),
        Duration::from_secs(5),
        || config.value().get().height == 10.0
    ));

    std::fs::write(&path, r#"{"height": 20.0, "label": "second"}"#).unwrap();
    // Long enough for one watcher tick to see the first edit and announce it.
    std::thread::sleep(Duration::from_millis(700));
    std::fs::write(&path, r#"{"height": 30.0, "label": "third"}"#).unwrap();
    // And long enough for the second tick, which replaces the pending text
    // instead of queueing another wake-up.
    std::thread::sleep(Duration::from_millis(700));

    assert_eq!(config.pump(), 1, "one drained wake-up, not one per edit");
    assert_eq!(config.value().get().height, 30.0, "the newest edit wins");
    assert_eq!(config.value().get().label, "third");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_external_edit_lands_live() {
    let (_runtime, _guard) = runtime();
    let dir = unique_dir("ext-live");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");

    let config: JsonConfig<BarConfig> =
        JsonConfig::open(_runtime.clone(), &path, BarConfig { height: 48.0, label: String::new() });
    config.set(BarConfig { height: 40.0, label: String::new() }).unwrap();

    // An external writer (another process, an editor) rewrites the file.
    let external = r#"{"height": 64.0, "label": "edited"}"#;
    std::fs::write(&path, external).unwrap();

    assert!(wait_for(|| config.pump(), Duration::from_secs(5), || config.value().get().height == 64.0));
    assert_eq!(config.value().get().label, "edited");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_broken_external_edit_keeps_the_last_good_value() {
    let (_runtime, _guard) = runtime();
    let dir = unique_dir("ext-broken");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");

    let config: JsonConfig<BarConfig> =
        JsonConfig::open(_runtime.clone(), &path, BarConfig { height: 48.0, label: String::new() });
    config.set(BarConfig { height: 40.0, label: String::new() }).unwrap();

    std::fs::write(&path, "{not json").unwrap();
    assert!(
        wait_for(|| config.pump(), Duration::from_secs(5), || config.error().get().is_some()),
        "the parse failure is surfaced"
    );
    assert_eq!(
        config.value().get().height,
        40.0,
        "a parse failure never turns the config unreadable"
    );
    assert!(config.error().get().is_some(), "the failure is surfaced");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_config_that_exists_on_disk_is_loaded_at_open() {
    // FileView::read is async and the mtime watcher fires only on a change,
    // so the file's content must be read explicitly at open — without it
    // `value` stays `default` forever even though the file parses fine.
    let (_runtime, _guard) = runtime();
    let dir = unique_dir("preexisting");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");
    std::fs::write(&path, r#"{"height": 24.0, "label": "disk"}"#).unwrap();

    let config: JsonConfig<BarConfig> =
        JsonConfig::open(_runtime.clone(), &path, BarConfig { height: 48.0, label: String::new() });
    assert!(
        wait_for(|| config.pump(), Duration::from_secs(5), || config.value().get().height == 24.0),
        "the on-disk value must replace the default"
    );
    assert_eq!(config.value().get().label, "disk");
    std::fs::remove_dir_all(&dir).ok();
}
