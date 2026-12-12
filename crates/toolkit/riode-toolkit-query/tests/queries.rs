// Responsibility: What a group of reads answers together — and what one failing child may not do to the
// others.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, HookError, HookResult, Runtime};
use riode_toolkit_query::{use_queries, QueryStatus};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..400 {
        pump_all(runtime);
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the group never settled");
}

#[test]
fn three_reads_answer_one_status() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let dash = cx.enter_keyed("dash", || {
        use_queries((
            riode_toolkit_query::use_query("battery").fetch(|_k, _c| Ok(91u32)),
            riode_toolkit_query::use_query("weather").fetch(|_k, _c| Ok("rain".to_string())),
            riode_toolkit_query::use_query("news").fetch(|_k, _c| {
                Err::<Vec<String>, HookError>(HookError::Backend("470".to_string()))
            }),
        ))
    });

    settle(&runtime, || dash.any_error.get().is_some());

    // Two of three landed, one failed. That is a banner, not a blank dashboard.
    assert_eq!(dash.children.0.data.get(), Some(91));
    assert_eq!(dash.children.1.data.get(), Some("rain".to_string()));
    assert_eq!(dash.children.2.data.get(), None);
    assert!(
        !dash.all_ready.get(),
        "one child never landed a value, so the group is not ready"
    );
    let error = dash.any_error.get().expect("the failing child is reported");
    assert!(
        error.to_string().contains("470"),
        "the group reports the child's own failure, not a summary: {error}"
    );
    assert_eq!(dash.children.2.status.get(), QueryStatus::Error);
    assert!(!dash.fetching.get(), "nothing is in flight any more");
}

#[test]
fn a_group_is_ready_only_when_every_child_is() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let dash = cx.enter_keyed("dash", || {
        use_queries((
            riode_toolkit_query::use_query("one").fetch(|_k, _c| Ok(1u32)),
            riode_toolkit_query::use_query("two").fetch(|_k, _c| Ok(2u32)),
        ))
    });

    assert!(!dash.all_ready.get(), "nothing has landed yet");
    settle(&runtime, || dash.all_ready.get());
    assert!(dash.any_error.get().is_none());
    assert_eq!(dash.children.0.data.get(), Some(1));
    assert_eq!(dash.children.1.data.get(), Some(2));
}

#[test]
fn a_single_read_is_still_a_group() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    // The one-element tuple is the arity floor, and it is not a special case in the caller's code:
    // a pane that starts with one read grows by a comma.
    let dash = cx.enter_keyed("dash", || {
        use_queries((riode_toolkit_query::use_query("solo").fetch(|_k, _c| {
            Ok::<u32, HookError>(5)
        }),))
    });

    settle(&runtime, || dash.all_ready.get());
    assert_eq!(dash.children.0.data.get(), Some(5));
    let _: HookResult<()> = Ok(());
}
