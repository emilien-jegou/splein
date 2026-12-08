// Responsibility: The monitor head's registration — a pump that ends with the head.

// `use_monitor_at` points at files this test writes, so nothing here reads a real
// /proc: what is under test is the wiring between a head, its lease and the
// registry, which is the half no code review can see.

use riode_core::reactive::{ambient_guard, Cx, ReactiveRuntime};
use riode_toolkit_common::pump::count;
use riode_toolkit_monitor::{use_monitor_at, Source};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rio-monitor-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

fn source(dir: &Path) -> Source {
    Source {
        stat: dir.join("stat").display().to_string(),
        meminfo: dir.join("meminfo").display().to_string(),
        net_dev: dir.join("net_dev").display().to_string(),
        loadavg: dir.join("loadavg").display().to_string(),
    }
}

#[test]
fn dropping_the_monitor_unregisters_its_pump() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let dir = scratch("drop");
    std::fs::write(dir.join("stat"), "cpu 1 2 3\n").ok();

    // A hook reads the ambient body now, so the test enters one: this is the same scope a
    // component body gets, which is what makes the call sites and the test agree.
    let monitor = cx.enter_keyed("monitor", || use_monitor_at(source(&dir)));
    assert_eq!(count(&runtime), 1, "the head holds one registration");
    let clone = monitor.clone();
    assert_eq!(count(&runtime), 1, "a clone shares it rather than adding one");

    drop(clone);
    assert_eq!(count(&runtime), 1, "a dropped clone is not the end of the pump");

    drop(monitor);
    assert_eq!(count(&runtime), 0, "the head owns the registration, so it ends with it");
    std::fs::remove_dir_all(&dir).ok();
}
