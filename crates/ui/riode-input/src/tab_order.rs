// Responsibility: The ordered tab-stop registry and the walk that steps through it.
//
// Order is mount order. Registration is an upsert keyed by `Key`, and an unregistered stop leaves
// a tombstone behind rather than closing its slot — a rebuild re-registers the same control, and
// it must land where it was, not at the end. That is the whole reason this is a slot vector and
// not a `HashMap`.

use crate::focus::{Entry, TabIndex};
use riode_core::foundation::Key;
use std::cell::RefCell;

/// Where a stop sits in Tab's walk: the whole sort key, as one type.
///
/// It replaces the inline tuple `(0|1, tabindex value, order.unwrap_or(0))`. The tuple encoded two
/// facts in one `i32` lane and one in a `0`/`1` flag, so `TabIndex::Auto` and `tabindex="0"` were a
/// comparison the type system could not tell apart, and "declared order 0" was indistinguishable
/// from "declared no order". Here the tier is an enum — the lanes cannot cross — and the order is
/// named, so the one place that decides what "no order" means is this type's constructor. Mount
/// order still breaks the remaining ties: `sort_by_key` is stable, which is what the document-order
/// tier means.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    /// The tier. Derived ordering puts `Hoisted` ahead of `Document`, which is the tier rule.
    tier: Tier,
    /// The `tabindex` value inside the hoisted tier; the document tier carries none, so this stays
    /// zero there and never competes.
    value: i32,
    /// The declared order, zero when the stop declared none.
    ///
    /// Zero rather than a distinct "unset" rank on purpose: `order` is a correction for a container
    /// whose mount order is not its visual order, a mixed container already means the author wrote
    /// part of it, and the stable sort keeps the unset stops in mount order inside the zero band.
    order: i32,
}

/// The two lanes of [`Rank`]: positive `tabindex` values are hoisted ahead of document order.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    /// A positive `tabindex`, ordered by its value.
    Hoisted,
    /// Everything else, ordered by mount order.
    Document,
}

impl Rank {
    /// The rank of a stop, read from the two facts the walk sorts on.
    fn of(entry: &Entry) -> Self {
        match entry.index {
            TabIndex::Value(value) => Rank {
                tier: Tier::Hoisted,
                value,
                order: entry.order.unwrap_or(0),
            },
            _ => Rank {
                tier: Tier::Document,
                value: 0,
                order: entry.order.unwrap_or(0),
            },
        }
    }
}

/// A registration slot. `entry: None` is a tombstone: the key keeps its position so a rebuild
/// that unregisters then re-registers (which is what an effect teardown plus build does) puts the
/// control back where it was.
struct Slot {
    key: Key,
    entry: Option<Entry>,
}

/// The registered tab stops, in first-appearance order.
#[derive(Default)]
pub(crate) struct Registry {
    slots: RefCell<Vec<Slot>>,
}

impl Registry {
    /// Registers or refreshes a stop, keeping its original position.
    pub(crate) fn register(&self, entry: Entry) {
        let mut slots = self.slots.borrow_mut();
        if let Some(slot) = slots.iter_mut().find(|slot| slot.key == entry.key) {
            slot.entry = Some(entry);
            return;
        }
        slots.push(Slot {
            key: entry.key.clone(),
            entry: Some(entry),
        });
    }

    /// Removes a stop, leaving its tombstone in place.
    pub(crate) fn unregister(&self, key: &Key) {
        let mut slots = self.slots.borrow_mut();
        if let Some(slot) = slots.iter_mut().find(|slot| slot.key == *key) {
            slot.entry = None;
        }
    }

    /// The live entries, in mount order.
    fn live(&self) -> Vec<Entry> {
        self.slots
            .borrow()
            .iter()
            .filter_map(|slot| slot.entry.clone())
            .collect()
    }

    /// The stops Tab visits, in the order it visits them.
    ///
    /// Positive indices are hoisted and sorted by `(value, mount order)`; everything else follows
    /// in mount order, with an optional explicit `order` to correct a container whose mount order
    /// is not its visual order.
    /// `reachable` is the caller's answer to "may Tab land here", so the walk itself stays a pure
    /// ordering over data — a headless test can drive it without a laid-out tree.
    pub(crate) fn walk_order(&self, reachable: impl Fn(&Entry) -> bool) -> Vec<Entry> {
        let mut reachable: Vec<Entry> = self
            .live()
            .into_iter()
            // A programmatic stop is focusable by press and by `focus()`, never by Tab: that is a
            // tier fact, not a reachability one, so the walk owns it.
            .filter(|entry| entry.index != TabIndex::Programmatic)
            .filter(|entry| reachable(entry))
            .collect();
        reachable.sort_by_key(Rank::of);
        // `sort_by_key` is stable, so equal keys keep mount order — which is what the tier means.
        reachable
    }

    /// The next (or previous) stop from `from`, wrapping at both ends.
    ///
    /// `from: None` means "nothing owns focus": forward starts at the first stop, backward at the
    /// last, which is what Tab out of nowhere should do.
    pub(crate) fn step(
        &self,
        from: Option<&Key>,
        forward: bool,
        reachable: impl Fn(&Entry) -> bool,
    ) -> Option<Entry> {
        let stops = self.walk_order(reachable);
        if stops.is_empty() {
            return None;
        }
        let current = from.and_then(|key| stops.iter().position(|entry| entry.key == *key));
        let next = match (current, forward) {
            (Some(index), true) => stops[(index + 1) % stops.len()].clone(),
            (Some(index), false) => stops[(index + stops.len() - 1) % stops.len()].clone(),
            (None, true) => stops[0].clone(),
            (None, false) => stops[stops.len() - 1].clone(),
        };
        Some(next)
    }

    /// The first reachable stop inside `scope`, in walk order.
    ///
    /// What autofocus asks for. Walk order rather than mount order, so a scope with positive
    /// `tabindex` values focuses the stop Tab would visit first, not the one built first.
    pub(crate) fn first_in(&self, scope: crate::keymap::ScopeId) -> Option<Entry> {
        self.walk_order(|entry| entry.is_reachable() && entry.scope == Some(scope))
            .into_iter()
            .next()
    }

    /// The live entry for a key, if it is registered.
    pub(crate) fn entry(&self, key: &Key) -> Option<Entry> {
        self.slots
            .borrow()
            .iter()
            .find(|slot| slot.key == *key)
            .and_then(|slot| slot.entry.clone())
    }

    /// Whether a key is currently registered.
    pub(crate) fn contains(&self, key: &Key) -> bool {
        self.slots
            .borrow()
            .iter()
            .any(|slot| slot.key == *key && slot.entry.is_some())
    }

    /// Live stop count, for diagnostics.
    pub(crate) fn len(&self) -> usize {
        self.slots.borrow().iter().filter(|slot| slot.entry.is_some()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::dsl::ElementRef;
    use riode_core::reactive::ReactiveRuntime;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// An unbound handle: the "never published a rect" stand-in the tests need.
    fn unbound() -> ElementRef {
        ElementRef::new(Rc::new(RefCell::new(ReactiveRuntime::new())))
    }

    fn entry(name: &'static str, index: TabIndex, order: Option<i32>) -> Entry {
        Entry {
            key: Key::from(name),
            index,
            node: unbound(),
            enabled: None,
            on_activate: None,
            order,
            scrollers: Vec::new(),
            scope: None,
        }
    }

    fn names(entries: &[Entry]) -> Vec<String> {
        entries.iter().map(|entry| entry.key.as_str().to_string()).collect()
    }

    #[test]
    fn mount_order_is_the_default_walk() {
        let registry = Registry::default();
        for name in ["a", "b", "c"] {
            registry.register(entry(name, TabIndex::Auto, None));
        }
        assert_eq!(names(&registry.walk_order(|_| true)), ["a", "b", "c"]);
    }

    #[test]
    fn positive_indices_are_hoisted_then_followed_by_mount_order() {
        let registry = Registry::default();
        registry.register(entry("a", TabIndex::Auto, None));
        registry.register(entry("b", TabIndex::Value(2), None));
        registry.register(entry("c", TabIndex::Value(1), None));
        registry.register(entry("d", TabIndex::Auto, None));
        assert_eq!(names(&registry.walk_order(|_| true)), ["c", "b", "a", "d"]);
    }

    /// The tier is a lane of its own, not a number the value tier could collide with: a positive
    /// `tabindex` and `tabindex="0"` both hoist nothing but a positive one, and the document tier
    /// keeps mount order behind it.
    #[test]
    fn the_document_tier_never_outranks_a_hoisted_value() {
        let registry = Registry::default();
        registry.register(entry("auto", TabIndex::Auto, Some(-9)));
        registry.register(entry("hoisted", TabIndex::Value(0), Some(9)));
        assert_eq!(names(&registry.walk_order(|_| true)), ["hoisted", "auto"]);
    }

    /// The declared order corrects a container whose mount order is not its visual order, inside
    /// one tier — that is what the rank keeps, and what the tuple's shared `i32` lane lost.
    #[test]
    fn the_declared_order_sorts_inside_its_own_tier() {
        let registry = Registry::default();
        registry.register(entry("a", TabIndex::Auto, Some(2)));
        registry.register(entry("b", TabIndex::Auto, None));
        registry.register(entry("c", TabIndex::Auto, Some(1)));
        assert_eq!(names(&registry.walk_order(|_| true)), ["b", "c", "a"]);
    }

    #[test]
    fn programmatic_stops_are_skipped_and_unreachable_ones_filtered() {
        let registry = Registry::default();
        registry.register(entry("a", TabIndex::Auto, None));
        registry.register(entry("menu", TabIndex::Programmatic, None));
        registry.register(entry("b", TabIndex::Auto, None));
        let only_a = registry.walk_order(|entry| entry.key.as_str() != "b");
        assert_eq!(names(&only_a), ["a"]);
    }

    #[test]
    fn stepping_wraps_and_starts_at_both_ends() {
        let registry = Registry::default();
        for name in ["a", "b", "c"] {
            registry.register(entry(name, TabIndex::Auto, None));
        }
        let key = |name| Key::from(name);
        assert_eq!(registry.step(None, true, |_| true).unwrap().key, key("a"));
        assert_eq!(registry.step(None, false, |_| true).unwrap().key, key("c"));
        assert_eq!(registry.step(Some(&key("c")), true, |_| true).unwrap().key, key("a"));
        assert_eq!(registry.step(Some(&key("a")), false, |_| true).unwrap().key, key("c"));
    }

    #[test]
    fn a_rebuild_keeps_its_place_through_its_tombstone() {
        let registry = Registry::default();
        for name in ["a", "b", "c"] {
            registry.register(entry(name, TabIndex::Auto, None));
        }
        // An effect teardown followed by a rebuild's registration is exactly this pair.
        registry.unregister(&Key::from("a"));
        registry.register(entry("a", TabIndex::Auto, None));
        assert_eq!(names(&registry.walk_order(|_| true)), ["a", "b", "c"]);
    }

    #[test]
    fn an_emptied_registry_steps_nowhere() {
        let registry = Registry::default();
        assert!(registry.step(None, true, |_| true).is_none());
    }
}
