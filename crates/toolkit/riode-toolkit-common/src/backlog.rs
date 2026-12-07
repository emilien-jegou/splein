// Responsibility: A bounded inbox between a backend thread and the pump, so a fast producer cannot outgrow memory.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// A bounded queue whose overflow drops the oldest item and counts what it lost.
///
/// The visible windows the toolkit keeps (`Feed`) bound what a view *holds*; they
/// said nothing about what travelled between the producer thread and the host's
/// pump. A child that prints faster than the frame rate filled that gap with one
/// event per line, and the memory was the queue's, not the window's.
///
/// Two rules make this an inbox rather than a channel. A push owes a wake-up
/// only when none is outstanding, so a burst of N records costs one event instead
/// of N; and a drain takes everything and clears the flag, so the next push is
/// free to announce again. "Outstanding" is the condition rather than "the queue
/// was empty": a record pushed just after a drain, with older records still
/// waiting, would otherwise never be announced at all.
pub struct Backlog<T> {
    state: Arc<Mutex<State<T>>>,
    cap: usize,
}

struct State<T> {
    items: VecDeque<T>,
    /// Whether a wake-up is owed: set by the push that found the queue empty.
    owed: bool,
    /// How many items this backlog has dropped since the last drain.
    dropped: u64,
    /// How many it has dropped in its lifetime.
    lost: u64,
}

impl<T> Clone for Backlog<T> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            cap: self.cap,
        }
    }
}

impl<T> Backlog<T> {
    /// An empty inbox that keeps at most `cap` items.
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                items: VecDeque::with_capacity(cap.min(64)),
                owed: false,
                dropped: 0,
                lost: 0,
            })),
            cap: cap.max(1),
        }
    }

    /// Offers one item. Answers whether the caller owes the pump a wake-up.
    ///
    /// `true` exactly once per burst: the push that finds the queue empty. A
    /// caller that ignores the answer still cannot lose a record — the next wake
    /// drains everything — it only loses promptness.
    pub fn push(&self, item: T) -> bool {
        let mut state = self.state.lock().expect("backlog mutex");
        if state.items.len() == self.cap {
            state.items.pop_front();
            state.dropped += 1;
            state.lost += 1;
        }
        state.items.push_back(item);
        if state.owed {
            return false;
        }
        state.owed = true;
        true
    }

    /// Takes everything, clearing the wake-up flag.
    ///
    /// The count of dropped items travels with the batch, so a caller can say
    /// what it lost since the last drain rather than only that it lost something.
    pub fn drain(&self) -> (Vec<T>, u64) {
        let mut state = self.state.lock().expect("backlog mutex");
        state.owed = false;
        let items = state.items.drain(..).collect();
        let dropped = std::mem::take(&mut state.dropped);
        (items, dropped)
    }

    /// How many items this inbox has dropped in its lifetime — a number a view
    /// can show, because "some output was lost" is a fact the user deserves and
    /// not only a log line.
    pub fn lost(&self) -> u64 {
        self.state.lock().expect("backlog mutex").lost
    }

    /// How many items are waiting.
    pub fn len(&self) -> usize {
        self.state.lock().expect("backlog mutex").items.len()
    }

    /// Whether anything is waiting.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::Backlog;

    #[test]
    fn a_burst_of_pushes_owes_one_wake_up() {
        let backlog = Backlog::with_capacity(8);
        assert!(backlog.push(1), "the first push finds it empty");
        for item in 2..=5 {
            assert!(!backlog.push(item), "a push behind a full queue owes nothing");
        }
        let (items, dropped) = backlog.drain();
        assert_eq!(items, vec![1, 2, 3, 4, 5]);
        assert_eq!(dropped, 0);
        assert!(backlog.push(6), "a drained inbox owes the next wake");
    }

    /// The bound is the whole point: a producer faster than the pump drops its
    /// oldest records, and says how many.
    #[test]
    fn overflow_drops_the_oldest_and_counts_it() {
        let backlog = Backlog::with_capacity(3);
        for item in 0..10 {
            backlog.push(item);
        }
        assert_eq!(backlog.len(), 3, "the inbox never grows past its cap");
        let (items, dropped) = backlog.drain();
        assert_eq!(items, vec![7, 8, 9], "the newest records are the ones kept");
        assert_eq!(dropped, 7);
        assert_eq!(backlog.drain().1, 0, "the count is per drain, not cumulative");
    }

    #[test]
    fn a_zero_capacity_is_one_rather_than_a_panic() {
        let backlog = Backlog::with_capacity(0);
        backlog.push(1);
        backlog.push(2);
        assert_eq!(backlog.len(), 1);
        assert_eq!(backlog.drain().0, vec![2]);
    }
}
