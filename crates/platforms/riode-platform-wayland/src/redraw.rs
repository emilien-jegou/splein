// Responsibility: The queue of surfaces that want a frame, and the one wake that empties it.

//! A frame request arrives from anywhere.
//!
//! A surface asks for a redraw while the loop is presenting, while it is asleep, and — on the day the
//! framework has one — from a thread that is not this one. So a request is a push onto a queue and one
//! byte down the loop's wake pipe, and the loop empties the queue at the top of its own lap. The
//! alternative, an `AtomicBool` per surface, would answer "wants a frame" but not *which* surface
//! wants one, and the loop has to say that in the event it emits.

use std::sync::{Arc, Mutex};

use riode_core::app::surface::SurfaceId;
use riode_core::app::Waker;

/// Where a redraw request goes: a queue the loop drains, and a wake that gets it to wake up.
pub(crate) struct Redraw {
    queue: Mutex<Vec<SurfaceId>>,
    waker: Waker,
}

impl Redraw {
    /// A queue that wakes the loop through `waker`.
    #[must_use]
    pub(crate) fn new(waker: Waker) -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(Vec::new()),
            waker,
        })
    }

    /// Queues one surface and wakes the loop.
    ///
    /// A surface that asked twice before the loop looked is in the queue once: the second ask is the
    /// same frame, and drawing it twice would present a picture the compositor already has.
    pub(crate) fn request(&self, surface: SurfaceId) {
        if let Ok(mut queue) = self.queue.lock() {
            if !queue.contains(&surface) {
                queue.push(surface);
            }
        }
        self.waker.wake();
    }

    /// Empty the queue, for the loop to turn each entry into an event.
    pub(crate) fn drain(&self) -> Vec<SurfaceId> {
        match self.queue.lock() {
            Ok(mut queue) => std::mem::take(&mut *queue),
            // A poisoned lock is a panic in a protocol callback, which the loop has already survived
            // by the time it gets here: what is wanted is the frames, not the poison.
            Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use riode_core::app::Waker;

    use super::Redraw;

    fn counted() -> (Arc<AtomicUsize>, Waker) {
        let counted = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&counted);
        let waker = Waker::new(move || {
            seen.fetch_add(1, Ordering::Relaxed);
        });
        (counted, waker)
    }

    /// A request is one entry and one wake: the loop has to be told there is work.
    #[test]
    fn a_request_queues_and_wakes() {
        let (woke, waker) = counted();
        let redraw = Redraw::new(waker);
        let first = riode_core::app::SurfaceId::next();
        redraw.request(first);
        assert_eq!(redraw.drain(), vec![first]);
        assert_eq!(woke.load(Ordering::Relaxed), 1, "the loop was woken");
        assert!(redraw.drain().is_empty(), "draining empties the queue");
    }

    /// The same surface twice before the loop looks is one frame.
    #[test]
    fn a_second_ask_is_the_same_frame() {
        let (_woke, waker) = counted();
        let redraw = Redraw::new(waker);
        let surface = riode_core::app::SurfaceId::next();
        redraw.request(surface);
        redraw.request(surface);
        assert_eq!(redraw.drain(), vec![surface]);
    }

    /// Two surfaces are two frames, in the order they were asked for.
    #[test]
    fn two_surfaces_are_two_frames() {
        let (_woke, waker) = counted();
        let redraw = Redraw::new(waker);
        let (a, b) = (
            riode_core::app::SurfaceId::next(),
            riode_core::app::SurfaceId::next(),
        );
        redraw.request(b);
        redraw.request(a);
        assert_eq!(redraw.drain(), vec![b, a]);
    }
}
