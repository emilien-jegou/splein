// Responsibility: Regression tests for the per-signal observer list and the refusal that keeps it linear.

use super::id::{SignalId, SubscriberId};
use super::observer::Observer;
use super::subscriptions::SubscriberList;

fn subscriber(index: usize) -> Observer {
    Observer::Subscriber(SubscriberId(index))
}

fn derivation(index: usize) -> Observer {
    Observer::Computed(SignalId::new(index, 0))
}

#[test]
fn a_repeat_registration_is_refused_and_the_order_holds() {
    let mut list = SubscriberList::default();
    assert!(list.insert(subscriber(1)));
    assert!(list.insert(subscriber(2)));
    assert!(!list.insert(subscriber(1)), "the same reader twice is one edge");
    assert!(!list.insert(subscriber(2)));
    assert_eq!(
        list.iter().collect::<Vec<_>>(),
        vec![subscriber(1), subscriber(2)],
        "notification order is registration order"
    );
    assert_eq!(list.len(), 2);
}

#[test]
fn repeats_stay_refused_across_the_index_threshold() {
    let mut list = SubscriberList::default();
    for index in 0..12 {
        assert!(list.insert(subscriber(index)));
    }
    assert!(list.indexed(), "a long reader list keeps an index");
    // Both halves of the threshold: an observer registered before the index was built and one
    // registered after it must be refused the same way, or the fix would only cover half a list.
    for index in 0..12 {
        assert!(!list.insert(subscriber(index)), "repeat {index} refused");
    }
    assert_eq!(list.len(), 12);
}

#[test]
fn a_retained_out_observer_can_be_registered_again() {
    let mut list = SubscriberList::default();
    for index in 0..12 {
        list.insert(subscriber(index));
    }
    list.retain(|observer| *observer != subscriber(3));
    assert_eq!(list.len(), 11);
    assert!(!list.iter().any(|observer| observer == subscriber(3)));
    assert!(
        list.insert(subscriber(3)),
        "the index must have forgotten what the list dropped"
    );
    assert_eq!(list.len(), 12);
    assert!(!list.insert(subscriber(3)), "and then refuse it again");
}

#[test]
fn a_list_that_shrinks_back_under_the_threshold_drops_its_index() {
    let mut list = SubscriberList::default();
    for index in 0..12 {
        list.insert(subscriber(index));
    }
    assert!(list.indexed(), "a list of twelve keeps an index");
    list.retain(|observer| match observer {
        Observer::Subscriber(id) => id.0 < 4,
        _ => true,
    });
    assert!(!list.indexed(), "a short list scans again rather than hashes");
    assert_eq!(list.len(), 4);
    assert!(!list.insert(subscriber(0)));
    assert!(list.insert(subscriber(9)));
    assert_eq!(list.len(), 5);
}

#[test]
fn a_derivation_and_a_subscriber_over_one_signal_are_two_edges() {
    // The two kinds of observer are distinct keys, so one signal read by a derivation and by the
    // binding above it holds two edges and notifies each once.
    let mut list = SubscriberList::default();
    assert!(list.insert(derivation(1)));
    assert!(list.insert(subscriber(1)));
    assert!(!list.insert(derivation(1)));
    assert_eq!(list.len(), 2);
}
