// Responsibility: What paging must get right — accumulation, the cursor that ends the list, a refresh
// that replaces, and a reload that does not start the list over.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, pump_tasks, ReactiveRuntime};
use riode_toolkit_common::{pump_all, Cancel, HookError, HookResult, Runtime};
use riode_toolkit_query::{use_infinite_query, use_query_client, Page, QueryStatus};

fn harness() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    (runtime, ambient)
}

/// A frame seam: the bridges and the task queue, until `done` or a deadline.
fn settle(runtime: &Runtime, done: impl Fn() -> bool) {
    for _ in 0..400 {
        pump_all(runtime);
        pump_tasks(runtime);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the page never settled");
}

/// Three pages of two rows each, cursors `"2"`, `"4"`, then the end — what a server that pages by
/// offset answers, and the shape every wrong `has_more` comes from.
fn three_pages(cursor: Option<&str>, _cancel: &Cancel) -> HookResult<Page<u32>> {
    Ok(match cursor {
        None => Page::new(vec![1, 2], "2"),
        Some("2") => Page::new(vec![3, 4], "4"),
        Some("4") => Page::last(vec![5, 6]),
        Some(other) => return Err(HookError::Backend(format!("bad cursor {other}"))),
    })
}

#[test]
fn pages_accumulate_and_the_last_cursor_ends_the_list() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let feed = cx.enter_keyed("feed", || {
        use_infinite_query("feed.all")
            .page(three_pages)
            .call()
    });

    settle(&runtime, || feed.status.get() == QueryStatus::Success);
    assert_eq!(feed.all_items.get(), vec![1, 2]);
    assert!(feed.has_more.get());

    assert!(feed.next_page());
    settle(&runtime, || feed.all_items.get().len() == 4);
    assert_eq!(feed.all_items.get(), vec![1, 2, 3, 4]);

    assert!(feed.next_page());
    settle(&runtime, || feed.all_items.get().len() == 6);
    assert_eq!(feed.all_items.get(), vec![1, 2, 3, 4, 5, 6]);
    assert!(
        !feed.has_more.get(),
        "the last page carried no cursor, so the list is complete"
    );

    // Nothing left to ask for, and the hook says so rather than issuing a request that answers empty.
    assert!(!feed.next_page());
    assert_eq!(feed.pages.get().expect("the list landed").len(), 3);
}

#[test]
fn a_refresh_replaces_the_list_instead_of_appending_the_first_page_to_it() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let feed = cx.enter_keyed("feed", || {
        use_infinite_query("feed.two")
            .page(three_pages)
            .call()
    });
    settle(&runtime, || feed.status.get() == QueryStatus::Success);
    feed.next_page();
    settle(&runtime, || feed.all_items.get().len() == 4);

    // The bug every hand-rolled list ships once: refresh appends page one to the pages it already has,
    // so the first rows appear twice.
    feed.refresh();
    settle(&runtime, || feed.pages.get().is_some_and(|pages| pages.len() == 1));
    assert_eq!(feed.all_items.get(), vec![1, 2]);
    assert!(!feed.fetching_next.get(), "one page up and nothing more coming");
}

/// A list that is already on screen is not the same as a list being loaded: the two spinners are
/// different questions, and "loading more" is the one a footer needs.
#[test]
fn fetching_next_is_only_true_when_a_list_is_already_up() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let slow = Arc::new(AtomicU32::new(0));

    let feed = cx.enter_keyed("feed", || {
        let slow = Arc::clone(&slow);
        use_infinite_query("feed.slow")
            .page(move |_cursor: Option<&str>, _cancel: &Cancel| {
                slow.fetch_add(1, Ordering::SeqCst);
                // A small wait, so "in flight" is observable before it lands.
                std::thread::sleep(Duration::from_millis(30));
                Ok(Page::<u32>::last(vec![1]))
            })
            .call()
    });

    assert!(!feed.fetching_next.get(), "nothing is up yet");
    settle(&runtime, || feed.status.get() == QueryStatus::Success);
    assert!(!feed.fetching_next.get(), "and nothing is in flight now");
    assert_eq!(slow.load(Ordering::SeqCst), 1);
}

/// Two call sites on one key share the pages: the second one is not a second list, and its `next_page`
/// continues the list the first one started.
#[test]
fn a_second_call_site_reads_the_pages_the_first_one_paid_for() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let first = cx.enter_keyed("panel-a", || {
        use_infinite_query("feed.shared").page(three_pages).call()
    });
    settle(&runtime, || first.status.get() == QueryStatus::Success);

    let second = cx.enter_keyed("panel-b", || {
        use_infinite_query("feed.shared").page(three_pages).call()
    });
    settle(&runtime, || second.status.get() == QueryStatus::Success);
    assert_eq!(second.all_items.get(), vec![1, 2], "no second first page");

    // The second panel pages on. Its plan is built from the pages the cache holds, so the request it
    // makes continues the shared list rather than restarting it.
    assert!(second.next_page());
    settle(&runtime, || first.all_items.get().len() == 4);
    assert_eq!(first.all_items.get(), vec![1, 2, 3, 4]);

    let client = cx.enter_keyed("devtools", use_query_client);
    assert_eq!(client.keys().len(), 1, "one key, one entry");
}

/// A server that answers the cursor it was given would make "load more" spin forever, one identical
/// page at a time. The list ends instead.
#[test]
fn a_cursor_that_never_advances_ends_the_list() {
    let (runtime, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    let feed = cx.enter_keyed("feed", || {
        use_infinite_query("feed.stuck")
            // Always the same cursor, whatever it was asked for.
            .page(|_cursor: Option<&str>, _cancel: &Cancel| Ok(Page::new(vec![1u32], "same")))
            .call()
    });
    settle(&runtime, || feed.status.get() == QueryStatus::Success);
    assert!(feed.has_more.get(), "the first page did name a cursor");

    assert!(feed.next_page());
    settle(&runtime, || feed.all_items.get().len() == 2);
    assert!(
        !feed.has_more.get(),
        "the answered cursor is the one it asked for, so the list is over"
    );
    assert!(!feed.next_page());
}
