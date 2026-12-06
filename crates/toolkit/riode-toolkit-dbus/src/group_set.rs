// Responsibility: A keyed set of property groups whose removal is its disposal.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use crate::property_group::PropertyGroup;

/// Groups keyed by the object they watch, with disposal built into removal.
///
/// The point is the invariant, not the map: a group that leaves this set is
/// disposed, so a `Gone` arm is one call rather than a sequence somebody has to
/// get right in each crate. Both defects the type was written for were that
/// sequence half-written — a device removed from a tree disposed its group while
/// the whole service going away did not, and the same omission on the other side.
///
/// A *detached* group (no collector) disposes harmlessly, so a caller that had no
/// bus to begin with loses nothing by clearing.
///
/// `Clone` is one set, shared — a head is cloned freely, and two clones must see
/// the same devices rather than one collecting on its own.
pub struct GroupSet<K> {
    groups: Rc<RefCell<HashMap<K, PropertyGroup>>>,
}

impl<K> Clone for GroupSet<K> {
    fn clone(&self) -> Self {
        Self {
            groups: Rc::clone(&self.groups),
        }
    }
}

impl<K: Eq + Hash + Clone> GroupSet<K> {
    /// An empty set.
    pub fn new() -> Self {
        Self {
            groups: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    /// Adds `group` under `key`, disposing whatever it replaced.
    ///
    /// Replace-or-insert rather than a pair of calls: the initial enumeration and
    /// the add signal race, so a key can arrive twice, and the first collector
    /// must not be left watching behind the second.
    pub fn insert(&self, key: K, group: PropertyGroup) {
        if let Some(previous) = self.groups.borrow_mut().insert(key, group) {
            previous.dispose();
        }
    }

    /// Removes and disposes one key. Reports whether it was there.
    pub fn remove(&self, key: &K) -> bool {
        match self.groups.borrow_mut().remove(key) {
            Some(group) => {
                group.dispose();
                true
            }
            None => false,
        }
    }

    /// Disposes every group it holds and empties itself. How many it disposed.
    ///
    /// This is `Gone`: the service went away, so every collector behind it stops
    /// and the next event rebuilds from scratch.
    pub fn clear(&self) -> usize {
        let groups = std::mem::take(&mut *self.groups.borrow_mut());
        let count = groups.len();
        for (_, group) in groups {
            group.dispose();
        }
        count
    }

    /// The group under `key`, if it has one.
    pub fn get(&self, key: &K) -> Option<PropertyGroup> {
        self.groups.borrow().get(key).cloned()
    }

    /// Every group, cloned out — for a caller that must dispose outside a borrow.
    pub fn groups(&self) -> Vec<PropertyGroup> {
        self.groups.borrow().values().cloned().collect()
    }

    /// How many groups it holds.
    pub fn len(&self) -> usize {
        self.groups.borrow().len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.groups.borrow().is_empty()
    }
}

impl<K: Eq + Hash + Clone> Default for GroupSet<K> {
    fn default() -> Self {
        Self::new()
    }
}
