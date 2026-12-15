// Responsibility: The write-behind coalescer — per-key debounce over a Backend,
// with the documented quiet-window semantics and lossless partial-failure
// accounting: a key leaves `pending` only after its put is acknowledged, so a
// transient IO error keeps (or re-inserts) the failed and later entries.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::backend::Backend;
use crate::clock::Clock;

/// A key is flushed when it has been quiet for `window` since its *last* enqueue
/// (lossy coalescing of a churned key), or when its age since the *first*
/// enqueue reaches `max_delay` — the churn escape hatch, so a key rewritten on
/// every frame still lands within `max_delay` of its first edit. Deadlines are
/// never computed as `now + delay`; they are compared as checked durations, so
/// a huge `window` or `max_delay` cannot overflow an `Instant`.
pub struct WriteBehind<B> {
    backend: B,
    window: Duration,
    max_delay: Duration,
    clock: Rc<dyn Clock>,
    pending: RefCell<HashMap<String, Vec<u8>>>,
    first: RefCell<HashMap<String, Instant>>,
    last: RefCell<HashMap<String, Instant>>,
    /// Pending keys in first-enqueue order: `due` walks this, so "stop at the
    /// first error and leave everything after it pending" is a deterministic
    /// FIFO promise, not whatever order the hash table happens to serve.
    order: RefCell<Vec<String>>,
}

#[bon::bon]
impl<B: Backend> WriteBehind<B> {
    /// A coalescer over `backend`: `window` is the quiet period after the last
    /// enqueue, `max_delay` the hard cap a churning key can be held for.
    #[builder]
    pub fn new(backend: B, window: Duration, max_delay: Duration, clock: Rc<dyn Clock>) -> Self {
        Self {
            backend,
            window,
            max_delay,
            clock,
            pending: RefCell::new(HashMap::new()),
            first: RefCell::new(HashMap::new()),
            last: RefCell::new(HashMap::new()),
            order: RefCell::new(Vec::new()),
        }
    }

    /// Queue `bytes` under `key`. A key still pending keeps its *first* enqueue
    /// time, so churn cannot postpone a flush past `max_delay`; the entry is
    /// dropped from `pending` only when the backend acknowledges the put.
    pub fn enqueue(&self, key: impl Into<String>, bytes: Vec<u8>) {
        let key = key.into();
        let now = self.clock.now();
        self.pending.borrow_mut().insert(key.clone(), bytes);
        self.first.borrow_mut().entry(key.clone()).or_insert(now);
        self.last.borrow_mut().insert(key.clone(), now);
        if !self.order.borrow().contains(&key) {
            self.order.borrow_mut().push(key);
        }
    }

    /// The keys due at `now`: quiet past `window` since their last enqueue, or
    /// aged past `max_delay` since their first.
    pub fn due(&self, now: Instant) -> Vec<String> {
        let pending = self.pending.borrow();
        self.order
            .borrow()
            .iter()
            .filter(|key| pending.contains_key(*key) && self.is_due(key, now))
            .cloned()
            .collect()
    }

    /// Put every due key; stop the pass at the first backend error, leaving
    /// the failed key and everything after it pending for the next pass.
    /// Returns how many puts were acknowledged — a failed key is never counted.
    pub fn flush(&mut self, now: Instant) -> usize {
        let mut acked = 0;
        for key in self.due(now) {
            let Some(bytes) = self.pending.borrow().get(&key).cloned() else {
                continue;
            };
            match self.backend.put(&key, &bytes) {
                Ok(()) => {
                    acked += 1;
                    self.pending.borrow_mut().remove(&key);
                    self.first.borrow_mut().remove(&key);
                    self.last.borrow_mut().remove(&key);
                    self.order.borrow_mut().retain(|k| k != &key);
                }
                Err(error) => {
                    tracing::warn!(target: "riode::toolkit", key, "store: put failed: {error}");
                    break;
                }
            }
        }
        acked
    }

    fn is_due(&self, key: &str, now: Instant) -> bool {
        let (Some(first), Some(last)) = (
            self.first.borrow().get(key).copied(),
            self.last.borrow().get(key).copied(),
        ) else {
            return false;
        };
        now.duration_since(last) >= self.window
            || now
                .checked_duration_since(first)
                .is_some_and(|age| age >= self.max_delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;
    use std::cell::Cell;

    /// A backend failing from the `fail_from`-th put on; counts every put.
    struct Erroring {
        fail_from: usize,
        puts: Rc<Cell<usize>>,
    }

    impl Backend for Erroring {
        fn put(&mut self, _key: &str, _bytes: &[u8]) -> std::io::Result<()> {
            let puts = self.puts.get() + 1;
            self.puts.set(puts);
            if puts >= self.fail_from {
                Err(std::io::Error::other("disk gone"))
            } else {
                Ok(())
            }
        }
        fn get(&self, _key: &str) -> std::io::Result<Option<Vec<u8>>> {
            Ok(None)
        }
        fn remove(&mut self, _key: &str) -> bool {
            false
        }
        fn keys(&self) -> Vec<String> {
            Vec::new()
        }
    }

    /// One clock shared by the coalescer and the test: `enqueue` stamps the
    /// coalescer's own clock, so a test that drives a second one is timing a
    /// debouncer that never sees a tick.
    fn coalescer(
        fail_from: usize,
        puts: &Rc<Cell<usize>>,
        clock: &Rc<ManualClock>,
    ) -> WriteBehind<Erroring> {
        WriteBehind::builder()
            .backend(Erroring {
                fail_from,
                puts: Rc::clone(puts),
            })
            .window(Duration::from_millis(10))
            .max_delay(Duration::from_millis(100))
            .clock(Rc::clone(clock) as Rc<dyn Clock>)
            .build()
    }

    fn manual_clock() -> Rc<ManualClock> {
        Rc::new(ManualClock::new(Instant::now()))
    }

    #[test]
    fn a_failed_put_keeps_that_key_and_everything_after_it_pending() {
        let puts = Rc::new(Cell::new(0));
        let clock = manual_clock();
        let mut behind = coalescer(3, &puts, &clock);
        for (key, byte) in [("a", 1), ("b", 2), ("c", 3), ("d", 4)] {
            behind.enqueue(key, vec![byte]);
        }
        clock.advance(Duration::from_millis(10));
        // a and b ack; c fails; d is never attempted — both stay queued.
        assert_eq!(behind.flush(clock.now()), 2, "acks only for succeeded keys");
        assert!(!behind.pending.borrow().contains_key("a"));
        assert_eq!(behind.pending.borrow().len(), 2);
        assert_eq!(puts.get(), 3, "the pass stops at the first error");
        // A retry flushes what the failed pass left behind.
        puts.set(0);
        assert_eq!(behind.flush(clock.now()), 2, "a retry flushes c and d");
        assert!(behind.pending.borrow().is_empty());
    }

    #[test]
    fn a_quiet_key_flushes_after_the_window() {
        let puts = Rc::new(Cell::new(0));
        let clock = manual_clock();
        let mut behind = coalescer(usize::MAX, &puts, &clock);
        behind.enqueue("quiet", vec![1]);
        clock.advance(Duration::from_millis(9));
        assert_eq!(behind.flush(clock.now()), 0, "not yet quiet for the window");
        clock.advance(Duration::from_millis(1));
        assert_eq!(behind.flush(clock.now()), 1, "quiet for the window: flush");
    }

    #[test]
    fn a_churned_key_flushes_at_max_delay_not_every_window() {
        let puts = Rc::new(Cell::new(0));
        let clock = manual_clock();
        let mut behind = coalescer(usize::MAX, &puts, &clock);
        // Rewrite every 5 ms — half the window — so the quiet window never
        // elapses: nothing flushes until max_delay forces the key out.
        for tick in 0..19u32 {
            behind.enqueue("churn", vec![tick as u8]);
            clock.advance(Duration::from_millis(5));
            assert!(
                !behind.due(clock.now()).contains(&"churn".to_string()),
                "churn must not flush before max_delay (tick {tick})"
            );
            assert_eq!(behind.flush(clock.now()), 0);
        }
        assert_eq!(puts.get(), 0);
        // The twentieth rewrite pushes the first-enqueue age to exactly
        // max_delay: the escape hatch fires, not the quiet window.
        behind.enqueue("churn", vec![20]);
        clock.advance(Duration::from_millis(5));
        assert_eq!(
            behind.flush(clock.now()),
            1,
            "max_delay flushes a churned key"
        );
    }
}
