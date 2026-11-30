// Responsibility: Hermetic process-hook tests — real binaries, no engine, no DBus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_io::Process;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn spawn(command: &[&str]) -> Process {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    Process::spawn(Rc::clone(&runtime), command)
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
fn stdout_lines_land_in_order_and_the_exit_follows() {
    let p = spawn(&["/bin/sh", "-c", "echo first; echo second"]);
    assert!(wait_for(|| p.pump(), Duration::from_secs(5), || p.exit().get().is_some()));
    assert_eq!(p.stdout().get(), vec!["first".to_string(), "second".to_string()]);
    assert_eq!(p.exit().get().map(|e| e.code), Some(Some(0)));
    assert!(!p.running().get());
}

#[test]
fn a_nonzero_exit_is_the_process_exit_code() {
    let p = spawn(&["/bin/sh", "-c", "exit 3"]);
    assert!(wait_for(|| p.pump(), Duration::from_secs(5), || p.exit().get().is_some()));
    assert_eq!(p.exit().get().and_then(|e| e.code), Some(3));
}

#[test]
fn stderr_lines_arrive_on_the_stderr_signal() {
    let p = spawn(&["/bin/sh", "-c", "echo oops 1>&2"]);
    assert!(wait_for(|| p.pump(), Duration::from_secs(5), || !p.stderr().get().is_empty()));
    assert_eq!(p.stderr().get(), vec!["oops".to_string()]);
    assert!(p.stdout().get().is_empty(), "stderr never lands on stdout");
}

#[test]
fn kill_ends_the_process_without_an_exit_code() {
    let p = spawn(&["/bin/sh", "-c", "sleep 30"]);
    assert!(p.running().get());
    p.kill();
    assert!(wait_for(|| p.pump(), Duration::from_secs(5), || !p.running().get()));
    // SIGKILL → no exit code, by the ProcessExit contract.
    assert_eq!(p.exit().get().map(|e| e.code), Some(None));
}

#[test]
fn a_missing_binary_degrades_to_unavailable() {
    let p = spawn(&["/nonexistent-binary-riode-toolkit-test"]);
    assert!(!p.running().get());
    assert!(!p.availability().available().get());
    assert_eq!(p.exit().get(), None);
}

#[test]
fn a_long_living_child_streams_lines_live() {
    let p = spawn(&["/bin/sh", "-c", "echo a; sleep 0.2; echo b"]);
    assert!(wait_for(|| p.pump(), Duration::from_secs(5), || p.stdout().get().len() == 2));
    assert_eq!(
        p.stdout().get(),
        vec!["a".to_string(), "b".to_string()],
        "lines land incrementally, in order"
    );
}

#[test]
fn an_empty_argv_degrades_instead_of_panicking() {
    let p = spawn(&[]);
    assert!(!p.running().get());
    assert!(!p.availability().available().get());
    assert_eq!(p.exit().get(), None);
}
