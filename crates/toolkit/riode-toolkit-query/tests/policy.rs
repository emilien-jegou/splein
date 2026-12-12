// Responsibility: That a policy fires on the edge it names — once — and not on every frame it spends
// waiting.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime, Signal};
use riode_toolkit_common::{pump_all, Runtime};
use riode_toolkit_query::{use_query, QueryStatus};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// Frames until `done`, or a deadline: bridges, then the task queue, then a breath.
fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..400 {
        pump_all(runtime);
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("it never settled");
}

/// Frames for a fixed count, for "nothing should happen" — a `settle` waiting on a condition that is
/// deliberately never met would only measure the timeout.
fn frames(runtime: &Runtime, count: usize) {
    for _ in 0..count {
        pump_all(runtime);
        pump_tasks(runtime);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_triggered_refetch_fires_once_per_rising_edge() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let calls = Arc::new(AtomicU32::new(0));

    // The trigger this crate must not know about: connectivity, a config flag, anything the app owns.
    let online: Signal<bool> = cx.signal(false);

    let query = {
        let calls = Arc::clone(&calls);
        let gate = online;
        cx.enter_keyed("panel", move || {
            use_query("mail.unread")
                .fetch(move |_key, _cancel| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok::<u32, riode_toolkit_common::HookError>(3)
                })
                .refetch_when(move || gate.get())
                .call()
        })
    };

    settle(&runtime, || query.status.get() == QueryStatus::Success);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "a mount is the first fetch");

    // The world comes back: one more fetch, and only one.
    online.set(true);
    settle(&runtime, || calls.load(Ordering::SeqCst) == 2);
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    // Still true — not an edge, so nothing. A policy that fired while true would poll the server at
    // frame rate, which is the bug this whole shape exists to prevent.
    frames(&runtime, 10);
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    // And a second edge is a second fetch: the policy does not latch.
    online.set(false);
    frames(&runtime, 10);
    online.set(true);
    settle(&runtime, || calls.load(Ordering::SeqCst) == 3);
}

#[test]
fn focus_is_an_edge_and_a_mount_is_not_one() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let calls = Arc::new(AtomicU32::new(0));
    let focused = cx.window_focused();

    let query = {
        let calls = Arc::clone(&calls);
        cx.enter_keyed("panel", move || {
            use_query("inbox")
                .fetch(move |_key, _cancel| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok::<u32, riode_toolkit_common::HookError>(1)
                })
                .refetch_on_focus()
                .call()
        })
    };

    // The window is focused while this mounts. Mounting into a focused window is not a focus change,
    // so the mount fetches once and the policy stays quiet.
    settle(&runtime, || query.status.get() == QueryStatus::Success);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    focused.set(false);
    frames(&runtime, 10);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "losing focus is not a trigger");

    focused.set(true);
    settle(&runtime, || calls.load(Ordering::SeqCst) == 2);
    assert_eq!(calls.load(Ordering::SeqCst), 2, "coming back is");
}

#[test]
fn an_interval_policy_does_not_fire_synchronously() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let calls = Arc::new(AtomicU32::new(0));

    // An hour between ticks: the point of this test is that arming a ticker fetches nothing by itself,
    // so what it asserts is the mount and only the mount.
    let query = {
        let calls = Arc::clone(&calls);
        cx.enter_keyed("panel", move || {
            use_query("stats")
                .fetch(move |_key, _cancel| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok::<u32, riode_toolkit_common::HookError>(1)
                })
                .refetch_every(Duration::from_secs(3_600))
                .call()
        })
    };

    settle(&runtime, || query.status.get() == QueryStatus::Success);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
