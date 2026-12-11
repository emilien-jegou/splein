// Responsibility: The pending reveal — which stop still has to be scrolled into view, and how many frames it may take.
//
// Split out of the controller because it is the one piece of client state that is *about geometry*:
// it holds no focus opinion, it only asks a registry for a rect and asks the stop's scrollers to
// move. That also makes it testable with no focus bookkeeping at all.

use super::control::ControlKey;
use super::tab_order::Registry;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::foundation::ResolvedRect;
use super::super::scroll::ScrollHandle;
use std::cell::{Cell, RefCell};

/// Inset applied to a scroller's visible band when revealing a stop, so focus never lands flush
/// against the edge where the ring would be clipped.
pub(crate) const REVEAL_MARGIN: f32 = 8.0;

/// How many frames a nested reveal chain may take. One scroller moves per frame, so this is a
/// depth budget, not a distance one — eight levels of nesting is already pathological.
pub(crate) const REVEAL_DEPTH: u8 = 8;

/// What a reveal is aimed at.
///
/// Two arms because there are two callers with different knowledge: a focus move knows the *stop*
/// and the registry holds its scrollers, while a click or a hover knows an `ElementRef` and the
/// view that owns it holds the scrollers. Neither can be derived from the other — that is why
/// registries carry the chain instead of searching for it geometrically.
#[derive(Clone)]
enum Target {
    Stop(ControlKey),
    Element {
        node: ElementRef,
        scrollers: Vec<ScrollHandle>,
    },
}

/// The stop or element whose reveal has not reached a fixed point yet.
#[derive(Clone)]
struct Pending {
    target: Target,
    budget: u8,
}

/// The pending reveal, and how many frames it may still take.
#[derive(Default)]
pub(crate) struct RevealQueue {
    pending: RefCell<Option<Pending>>,
    reduced_motion: Cell<bool>,
}

impl RevealQueue {
    /// A queue that starts from the process-wide preference.
    ///
    /// A window opened after the boot asked the desktop agrees with it without asking again: the
    /// controller is constructed per window, and one that started at "motion on" would contradict
    /// the answer the rest of the process already honours.
    pub(crate) fn from_platform() -> Self {
        Self {
            pending: RefCell::new(None),
            reduced_motion: Cell::new(riode_core::foundation::reduced_motion()),
        }
    }

    /// Asks for a stop to be revealed, restarting the budget.
    pub(crate) fn request(&self, key: ControlKey) {
        *self.pending.borrow_mut() = Some(Pending {
            target: Target::Stop(key),
            budget: REVEAL_DEPTH,
        });
    }

    /// Asks for an element to be revealed through the scrollers its view holds, nearest first.
    ///
    /// The rect is read at resolve time, post-layout, exactly as a stop's is: a click that lands
    /// while a scroll is still settling must reveal where the row ended up, not where it was when
    /// the handler ran.
    pub(crate) fn request_element(&self, node: ElementRef, scrollers: Vec<ScrollHandle>) {
        *self.pending.borrow_mut() = Some(Pending {
            target: Target::Element { node, scrollers },
            budget: REVEAL_DEPTH,
        });
    }

    /// Cancels a pending reveal, for a focus move that should not scroll.
    pub(crate) fn cancel(&self) {
        *self.pending.borrow_mut() = None;
    }

    /// When set, reveals jump instead of gliding — the reduced-motion preference.
    pub(crate) fn set_reduced_motion(&self, reduced: bool) {
        self.reduced_motion.set(reduced);
    }

    /// Whether this queue's reveals jump rather than glide.
    pub(crate) fn reduced_motion(&self) -> bool {
        self.reduced_motion.get()
    }

    /// Runs one frame of the pending reveal, if any.
    ///
    /// One scroller moves per frame, innermost first: the outer scroller's view of the target is
    /// stale until the inner one has moved, so doing them together would overshoot. Clears once
    /// nothing moves, the stop disappears, or the depth budget runs out.
    pub(crate) fn resolve(&self, order: &Registry) {
        let Some(pending) = self.pending.borrow().clone() else {
            return;
        };
        let (rect, scrollers) = match &pending.target {
            Target::Stop(key) => {
                let Some(entry) = order.entry(*key) else {
                    self.cancel();
                    return;
                };
                (entry.node.rect(), entry.scrollers.clone())
            }
            Target::Element { node, scrollers } => (node.rect(), scrollers.clone()),
        };
        let Some(rect) = rect else {
            self.cancel();
            return;
        };
        let smooth = !self.reduced_motion.get();
        let moved = reveal_through(&scrollers, rect, smooth);
        if moved && pending.budget > 1 {
            *self.pending.borrow_mut() = Some(Pending {
                budget: pending.budget - 1,
                ..pending
            });
        } else {
            self.cancel();
        }
    }

    /// The stop awaiting a reveal. Test-only: nothing in the crate reads it, but a test that wants
    /// to assert "the request survived this frame" has no other way in.
    #[cfg(test)]
    pub(crate) fn pending_key(&self) -> Option<ControlKey> {
        match self.pending.borrow().as_ref().map(|pending| &pending.target) {
            Some(Target::Stop(key)) => Some(*key),
            _ => None,
        }
    }
}

/// Asks each scroller, nearest first, to bring `rect` into its band. One per frame in practice:
/// the outer scroller's view of the target is stale until the inner one has moved.
fn reveal_through(scrollers: &[ScrollHandle], rect: ResolvedRect, smooth: bool) -> bool {
    scrollers
        .iter()
        .any(|scroller| scroller.reveal(rect, REVEAL_MARGIN, smooth))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::focus::{Entry, TabIndex};
    use riode_core::dsl::ElementRef;
    use riode_core::reactive::ReactiveRuntime;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// An unbound handle: the "never published a rect" stand-in the tests need.
    fn unbound() -> ElementRef {
        ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())))
    }

    fn entry(key: ControlKey) -> Entry {
        Entry {
            key,
            index: TabIndex::Auto,
            node: unbound(),
            enabled: None,
            on_activate: None,
            order: None,
            scrollers: Vec::new(),
            scope: None,
        }
    }

    #[test]
    fn a_request_is_recorded_and_a_missing_stop_clears_it() {
        let queue = RevealQueue::default();
        let chip = ControlKey::mint();
        assert_eq!(queue.pending_key(), None);
        queue.request(chip);
        assert_eq!(queue.pending_key(), Some(chip));
        // A registry that never heard of the stop cannot be measured, so the request dies rather
        // than scrolling against a guess.
        queue.resolve(&Registry::default());
        assert_eq!(queue.pending_key(), None);
    }

    #[test]
    fn a_stop_with_no_published_rect_clears_the_request() {
        let order = Registry::default();
        let chip = ControlKey::mint();
        order.register(entry(chip));
        let queue = RevealQueue::default();
        queue.request(chip);
        queue.resolve(&order);
        assert_eq!(queue.pending_key(), None, "no rect means no reveal, not a blind one");
    }

    /// A view-revealed element goes through the same ladder: no published rect means no scroll.
    #[test]
    fn an_element_with_no_published_rect_clears_the_request() {
        let queue = RevealQueue::default();
        queue.request_element(unbound(), Vec::new());
        queue.resolve(&Registry::default());
        assert_eq!(queue.pending_key(), None);
        assert!(queue.pending.borrow().is_none(), "the element arm cleared too");
    }

    #[test]
    fn cancelling_forgets_the_request_without_consulting_anything() {
        let queue = RevealQueue::default();
        queue.request(ControlKey::mint());
        queue.cancel();
        assert_eq!(queue.pending_key(), None);
    }
}
