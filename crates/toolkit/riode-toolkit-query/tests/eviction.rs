// Responsibility: When the cache may forget an entry — and the fact that a mounted component outranks
// every clock.

// The rest of the toolkit tests drive what a view does with a value. These drive the other half of a
// cache: an entry nobody reads is a leak, and an entry somebody reads is not. The two rules are one
// mechanism — a claim per scope — so each test states which side of it it is on.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use riode_core::reactive::hooks::Cx;
use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::{set_clock, Clock, ManualClock, Runtime};
use riode_toolkit_query::{use_query, use_query_client};

/// A runtime on a clock a test moves by hand, and the harness that keeps it ambient.
fn harness() -> (Runtime, ManualClock, impl Drop) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let clock = ManualClock::new(Instant::now());
    set_clock(&runtime, clock.clone());
    let ambient = ambient_guard(&runtime);
    (runtime, clock, ambient)
}

fn load(_key: &String, _cancel: &riode_toolkit_common::Cancel) -> riode_toolkit_common::HookResult<u32> {
    Ok(7)
}

#[test]
fn an_entry_a_component_reads_is_never_collected_however_old_the_value_is() {
    let (runtime, clock, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));

    cx.enter_keyed("panel", || {
        // A one-second window, so any age at all would be enough to collect it.
        use_query("mail.unread".to_string())
            .fetch(load)
            .stale_after(Duration::from_secs(1))
            .gc_after(Duration::from_secs(1))
            .call()
    });

    // An hour later, and the component is still reading it: an entry's eviction window is about
    // readers, not about how long ago the value landed.
    clock.advance(Duration::from_secs(3_600));
    let client = cx.enter_keyed("devtools", use_query_client);
    assert_eq!(client.observers::<String, u32>(&"mail.unread".to_string()), Some(1));
    assert_eq!(client.sweep(clock.now()), 0, "a live reader protects its entry");
    assert_eq!(
        client.find::<String, u32>(&"mail.unread".to_string()).map(|entry| entry.key().clone()),
        Some("mail.unread".to_string())
    );
}

#[test]
fn a_rebuild_takes_no_second_claim() {
    let (runtime, _clock, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let key = "panel.two".to_string();

    // Two builds of the same keyed scope. The claim lives in a hook slot, so the rebuild recalls it
    // rather than taking another — otherwise every rebuild of a busy panel would leak a claim and its
    // entry would never be collectible.
    for _ in 0..2 {
        cx.enter_keyed("panel", || {
            use_query(key.clone()).fetch(load).call()
        });
    }
    let client = cx.enter_keyed("devtools", use_query_client);
    assert_eq!(
        client.observers::<String, u32>(&key),
        Some(1),
        "one scope, one claim — a second would make the entry uncollectible forever"
    );
}

#[test]
fn releasing_an_extra_claim_starts_the_window_rather_than_end_it() {
    let (runtime, clock, _ambient) = harness();
    let cx = Cx::new(Rc::clone(&runtime));
    let key = "panel.three".to_string();

    cx.enter_keyed("panel", || {
        use_query(key.clone())
            .fetch(load)
            .gc_after(Duration::from_secs(30))
            .call()
    });
    let client = cx.enter_keyed("devtools", use_query_client);

    // A second reader — a devtools panel, or a second component on the same key.
    let extra = client
        .observe::<String, u32>(&key)
        .expect("the entry exists");
    assert_eq!(client.observers::<String, u32>(&key), Some(2));

    drop(extra);
    assert_eq!(client.observers::<String, u32>(&key), Some(1));

    // The scope's claim is the one still standing, so an old clock collects nothing.
    clock.advance(Duration::from_secs(3_600));
    assert_eq!(client.sweep(clock.now()), 0);
}
