// Responsibility: Proofs of the run-time handoff — one slot, newest tree served, and a teardown that ends the thread.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::*;
use super::super::tree::AccessibleNode;
use super::super::ControlState;
use super::super::super::foundation::ResolvedRect;
use super::super::super::tree::NodeId;

/// A tree that differs from its siblings only in the label it announces.
fn tree(label: &str) -> AccessibilityTree {
    AccessibilityTree {
        window: 1,
        roots: vec![AccessibleNode {
            id: NodeId::new(2, 1),
            role: None,
            label: Some(label.into()),
            tab_index: None,
            focused: false,
            state: ControlState::default(),
            rect: ResolvedRect::ZERO,
            children: Vec::new(),
        }],
    }
}

/// Waits (briefly) for the sink to have seen `count` trees.
///
/// Bounded rather than generous: the worker's only wait is on this inbox, so a probe that has to
/// spin for a second is a probe looking at a bug.
fn wait_for(len: &Arc<AtomicUsize>, count: usize) {
    for _ in 0..400 {
        if len.load(Ordering::Acquire) >= count {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the sink did not see {count} trees");
}

/// Two publishes and one take is the second tree. An older snapshot is never served: a client
/// diffing it against the newest would announce a tree that no longer exists.
#[test]
fn the_newest_snapshot_wins_and_the_older_one_is_never_served() {
    let inbox = Inbox::new();
    inbox.publish(tree("first"));
    inbox.publish(tree("second"));

    let served = inbox.take().expect("a published tree is served");
    assert_eq!(served.roots[0].label.as_deref(), Some("second"));
    assert!(inbox.slot.lock().is_none(), "the slot was emptied by the take");
}

/// The drain loop keeps what it can and collapses what it cannot: two trees that arrived while it
/// was busy become one publish of the newest, and the ordering it does see is arrival order.
#[test]
fn the_drain_loop_serves_arrivals_in_order_and_closes() {
    let inbox = Arc::new(Inbox::new());
    let seen = Arc::new(AtomicUsize::new(0));
    let labels = Arc::new(Mutex::new(Vec::new()));

    let worker = {
        let inbox = Arc::clone(&inbox);
        let seen = Arc::clone(&seen);
        let labels = Arc::clone(&labels);
        std::thread::spawn(move || {
            drain(
                |tree| {
                    labels.lock().push(tree.roots[0].label.clone().unwrap_or_default());
                    seen.fetch_add(1, Ordering::Release);
                },
                &inbox,
            )
        })
    };

    inbox.publish(tree("one"));
    wait_for(&seen, 1);
    inbox.publish(tree("two"));
    wait_for(&seen, 2);

    inbox.close();
    worker.join().expect("the drain loop ends when the inbox closes");
    assert_eq!(labels.lock().as_slice(), ["one".to_owned(), "two".to_owned()]);
}

/// A closed inbox ends the loop instead of publishing into the void, and a take on a closed inbox
/// returns rather than waiting forever — the shape a teardown relies on.
#[test]
fn a_closed_inbox_ends_the_loop_and_refuses_later_publishes() {
    let inbox = Inbox::new();
    inbox.publish(tree("before"));
    inbox.close();

    assert_eq!(
        inbox.take().map(|tree| tree.roots[0].label.clone()),
        Some(Some("before".to_owned())),
        "a tree published before the close is still served"
    );
    assert!(inbox.take().is_none(), "a drained closed inbox ends the loop");

    inbox.publish(tree("after"));
    assert!(inbox.slot.lock().is_none(), "a post-teardown publish is dropped, not queued");
}

/// The host's disposal is the application leaving the bus: dropping it closes the inbox, ends the
/// worker and joins it, so no `riode-a11y` thread outlives the extension that spawned it.
#[test]
fn dropping_the_host_closes_the_handoff_and_joins_its_thread() {
    let host = AtspiHost::spawn();
    let handoff = Arc::clone(&host.inbox);
    host.publish(&tree("mounted"));
    assert!(!handoff.closed.load(Ordering::Acquire), "a live host accepts snapshots");

    // No accessibility bus in this environment: the worker takes the first tree, fails to register
    // and returns. Either way the drop below must be what ends it.
    drop(host);

    assert!(handoff.closed.load(Ordering::Acquire), "the drop closed the handoff");
    assert!(
        handoff.take().is_none(),
        "nothing is served after teardown, and nothing waits"
    );
}
