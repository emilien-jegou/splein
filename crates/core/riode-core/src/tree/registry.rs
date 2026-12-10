// Single responsibility: Bidirectional index resolving stable element keys to retained nodes.

use rustc_hash::FxHashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::foundation::Key;
use crate::tree::id::NodeId;

/// Whether the "two nodes, one key" diagnostic has been said.
///
/// Once per process, like the other one-shot warnings: the mistake is made by an author, and the
/// thousandth copy of the line does not make it more true.
static DUPLICATE_SAID: AtomicBool = AtomicBool::new(false);

/// Bidirectional index pairing stable element keys with retained node handles.
#[derive(Default)]
pub struct KeyRegistry {
    by_key: FxHashMap<Key, NodeId>,
    by_node: FxHashMap<NodeId, Key>,
}

impl KeyRegistry {
    /// Creates an empty key index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the handle recorded for a key, without checking liveness.
    #[inline(always)]
    pub fn resolve(&self, key: &Key) -> Option<NodeId> {
        self.by_key.get(key).copied()
    }

    /// Pairs a node with a key, releasing both sides of any stale pairing.
    ///
    /// Answers whether the key was filed. It is not filed when a *different* live node already holds
    /// it: this index is what `engine.rect(key)` and the node query answer from, and a second claim
    /// used to win — the first node lost its key while staying live, so a lookup started naming a
    /// node the caller never addressed, and the caller had no way to observe it. Keeping the first
    /// claim and saying so is the honest half: a shared key is a collision in the tree, and quietly
    /// re-pointing the name does not resolve it, it hides it.
    ///
    /// A node re-keying itself (`K1` → `K2`) is not a collision: its own pairing is released first.
    pub fn bind(&mut self, key: Key, node: NodeId) -> bool {
        self.unbind(node);
        if let Some(existing) = self.by_key.get(&key) {
            if *existing != node {
                if !DUPLICATE_SAID.swap(true, Ordering::Relaxed) {
                    tracing::warn!(
                        key = %key.as_str(),
                        "riode: two live elements claim one key; the first keeps it, and \
                         `engine.rect` / the node query will answer with that one — give each \
                         element its own key"
                    );
                }
                return false;
            }
        }
        self.by_key.insert(key.clone(), node);
        self.by_node.insert(node, key);
        true
    }

    /// Drops every key held by a node leaving the arena.
    #[inline(always)]
    pub fn unbind(&mut self, node: NodeId) {
        if let Some(key) = self.by_node.remove(&node) {
            self.by_key.remove(&key);
        }
    }
}
