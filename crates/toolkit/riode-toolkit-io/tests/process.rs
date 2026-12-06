// Responsibility: Hermetic process-hook tests — a scripted spawner, no engine, no binaries.

// Nothing here shells out. The hook asks the runtime's spawner for its child, and these tests
// install one whose children are cursors over bytes the test wrote: what the hook does with lines,
// exits and kills is then a property of this crate, not of what the machine has in `/bin`.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{set_spawner, ScriptedChild, ScriptedSpawner};
use riode_toolkit_io::Process;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A process hooked to `child`, with a spawner that hands it over.
fn spawn(child: ScriptedChild) -> (Process, ScriptedSpawner) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let spawner = ScriptedSpawner::new(child);
    set_spawner(&runtime, spawner.clone());
    let process = Process::spawn(Rc::clone(&runtime), &["fake", "--flag"]);
    (process, spawner)
}

/// Pumps until `condition` holds, yielding rather than sleeping: the only thing being waited on is
/// the reaper thread's next poll and the reader threads' next line.
fn wait_for(pump: impl Fn() -> usize, condition: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        pump();
        if condition() {
            return true;
        }
        std::thread::yield_now();
    }
    pump();
    condition()
}

#[test]
fn stdout_lines_land_in_order_and_the_exit_follows() {
    let (process, _) = spawn(ScriptedChild::new("first\nsecond\n", "", 0));
    assert!(wait_for(|| process.pump(), || process.exit().get().is_some()));
    assert_eq!(
        process.stdout().get().items().to_vec(),
        vec!["first".to_string(), "second".to_string()]
    );
    assert_eq!(process.exit().get().map(|e| e.code), Some(Some(0)));
    assert!(!process.running().get());
}

#[test]
fn a_nonzero_exit_is_the_process_exit_code() {
    let (process, _) = spawn(ScriptedChild::new("", "", 3));
    assert!(wait_for(|| process.pump(), || process.exit().get().is_some()));
    assert_eq!(process.exit().get().and_then(|e| e.code), Some(3));
}

#[test]
fn stderr_lines_arrive_on_the_stderr_signal() {
    let (process, _) = spawn(ScriptedChild::new("", "oops\n", 0));
    assert!(wait_for(|| process.pump(), || !process.stderr().get().is_empty()));
    assert_eq!(process.stderr().get().items().to_vec(), vec!["oops".to_string()]);
    assert!(
        process.stdout().get().is_empty(),
        "stderr never lands on stdout"
    );
}

#[test]
fn kill_ends_the_process_without_an_exit_code() {
    let (process, _) = spawn(ScriptedChild::hanging());
    assert!(process.running().get(), "a hanging child starts out running");
    process.kill();
    assert!(wait_for(|| process.pump(), || !process.running().get()));
    // SIGKILL → no exit code, by the ProcessExit contract.
    assert_eq!(process.exit().get().map(|e| e.code), Some(None));
}

#[test]
fn the_spawner_was_asked_for_the_argv_it_was_given() {
    let (_, spawner) = spawn(ScriptedChild::new("", "", 0));
    assert_eq!(
        spawner.asked(),
        vec![vec!["fake".to_string(), "--flag".to_string()]],
        "the hook passes argv through untouched — it never builds a shell line"
    );
}

#[test]
fn an_empty_argv_degrades_instead_of_panicking() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let process = Process::spawn(Rc::clone(&runtime), &[]);
    assert!(!process.running().get());
    assert!(!process.availability().available().get());
}

#[test]
fn an_unterminated_record_is_bounded() {
    // A child that never emits a newline used to grow the reader's `Vec` for as
    // long as it talked. The record cap makes it one dropped record instead, and
    // the feed is untouched.
    let (process, _) = spawn(ScriptedChild::new(&"x".repeat(200_000), "", 0));
    assert!(wait_for(|| process.pump(), || process.exit().get().is_some()));
    assert!(
        process.stdout().get().is_empty(),
        "an overrun record never lands"
    );
}

#[test]
fn stdout_history_is_capped() {
    // 600 lines into a 512-record window: the oldest are dropped, so a chatty
    // child cannot grow the state a view holds.
    let stream: String = (0..600).map(|index| format!("line{index}\n")).collect();
    let (process, _) = spawn(ScriptedChild::new(&stream, "", 0));
    let newest = || process.stdout().get().last().map(String::as_str) == Some("line599");
    assert!(wait_for(|| process.pump(), newest));
    let feed = process.stdout().get();
    assert_eq!(feed.len(), 512, "the window is the cap, not the whole stream");
    assert_eq!(feed.items().first().map(String::as_str), Some("line88"));
}
