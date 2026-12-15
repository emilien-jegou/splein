// Responsibility: The observers one signal notifies, with the refusal that keeps registration linear.

use crate::reactive::observer::Observer;
use rustc_hash::FxHashSet;
use smallvec::SmallVec;

/// How many edges a list holds before it grows a membership index.
///
/// Below this, dedupe is a scan of at most eight `Copy` words and beats hashing; above it, the scan
/// is the whole cost, because a shared source is read by every row on the page.
const INDEX_THRESHOLD: usize = 8;

/// The observers registered against one signal.
///
/// A list rather than a set, because the order it holds is the order
/// [`invalidate_roots`](crate::reactive::runtime::ReactiveRuntime) notifies in. Most signals have
/// one or two readers, where a scan is free, so the membership index appears only once the list is
/// long enough that the scan is not — and both live here, behind doors that keep them describing
/// the same set. A parallel map beside the edge map would have been the same fix with a way to
/// drift.
///
/// The scan is what this removes, and it is measured: `frame.drain_ns` on the colour bench arm ran
/// 2.23 → 6.31 → 17.02 ms as the document ran 1 000 → 2 000 → 4 000 bound rows — 2.2 → 3.2 → 4.3 µs
/// per binding, a unit that grows with the number of bindings. Registration is the only thing in the
/// drain that touches a structure sized by the reader count, and it asked "is this observer already
/// here" by walking the readers already registered: the nth row of a page paid n comparisons, so the
/// frame paid n²/2. The refusal is the same one `invalidate_roots` needed for its own walk, and this
/// is the registration half of it.
#[derive(Debug, Default)]
pub(crate) struct SubscriberList {
    /// Registration order.
    edges: SmallVec<[Observer; 4]>,
    /// Membership, present only once it is cheaper than scanning `edges`.
    index: Option<Box<FxHashSet<Observer>>>,
}

impl SubscriberList {
    /// Registers an observer, answering whether it was new.
    ///
    /// `false` is the common repeat, not an error: one binding evaluates several rules under the
    /// same observer, so the same source is read more than once per pass and must not be recorded
    /// more than once.
    pub(crate) fn insert(&mut self, observer: Observer) -> bool {
        if let Some(index) = &mut self.index {
            if !index.insert(observer) {
                return false;
            }
            self.edges.push(observer);
            return true;
        }
        if self.edges.contains(&observer) {
            return false;
        }
        self.edges.push(observer);
        if self.edges.len() > INDEX_THRESHOLD {
            self.index = Some(Box::new(self.edges.iter().copied().collect()));
        }
        true
    }

    /// Drops every observer the predicate refuses, keeping the rest in order.
    ///
    /// The predicate sees an immutable observer on purpose: it is the key of the membership index, so
    /// an element rewritten in place would leave the index describing a set the list no longer holds.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&Observer) -> bool) {
        self.edges.retain(|observer| keep(observer));
        if let Some(index) = &mut self.index {
            index.clear();
            index.extend(self.edges.iter().copied());
            // A list that shrank back under the threshold would pay a hash per read for a scan it
            // could afford, and a signal's readers shrink for good: a subtree leaving an overlay is
            // most of its readers.
            if self.edges.len() <= INDEX_THRESHOLD {
                self.index = None;
            }
        }
    }

    /// The observers to notify, in registration order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Observer> + '_ {
        self.edges.iter().copied()
    }

    /// How many observers this signal notifies.
    pub(crate) fn len(&self) -> usize {
        self.edges.len()
    }

    /// Whether no observer reads this signal.
    pub(crate) fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// Whether the membership index is up, for the tests that pin when it appears.
    #[cfg(test)]
    pub(crate) fn indexed(&self) -> bool {
        self.index.is_some()
    }
}
