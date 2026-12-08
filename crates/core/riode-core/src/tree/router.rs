// Single responsibility: Join table binding reactive subscribers to arena nodes and dirty categories.

use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::reactive::{ReactiveRuntime, SubscriberId};
use crate::tree::flags::DirtyFlags;
use crate::tree::id::NodeId;

/// How many reactive subscribers the tree holds, per invalidation domain.
///
/// The number a binding costs, countable: a node gets **one** subscriber per domain it is dirty in,
/// however many bindings it carries, so the cost of the reactive lane is the number of nodes that are
/// dirty in a domain rather than the number of props written. `total` sums the four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubscriberCounts {
    /// Nodes whose bindings can change a box (measure and layout).
    pub measure: usize,
    /// Nodes whose bindings can change a box's position without resizing it.
    pub layout: usize,
    /// Nodes whose bindings can change what is painted.
    pub paint: usize,
    /// Nodes whose bindings can move a scroll offset.
    pub scroll: usize,
}

impl SubscriberCounts {
    /// Every subscriber, across the four domains.
    pub fn total(&self) -> usize {
        self.measure + self.layout + self.paint + self.scroll
    }
}

/// Manages subscriber allocation and invalidation routing for arena nodes.
#[derive(Default)]
pub struct SubscriberRouter {
    subscriber_to_node: FxHashMap<SubscriberId, (NodeId, DirtyFlags)>,
    node_to_subscribers: FxHashMap<NodeId, SmallVec<[SubscriberId; 2]>>,
    node_measure_subs: FxHashMap<NodeId, SubscriberId>,
    node_layout_subs: FxHashMap<NodeId, SubscriberId>,
    node_paint_subs: FxHashMap<NodeId, SubscriberId>,
    node_scroll_subs: FxHashMap<NodeId, SubscriberId>,
}

impl SubscriberRouter {
    /// Creates a new subscriber routing table.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many subscribers each domain holds.
    ///
    /// For a tool, a benchmark, or a probe that has to state what a binding costs — the same data the
    /// inspector reads, without keeping a second tally that could drift from the tables.
    pub fn counts(&self) -> SubscriberCounts {
        SubscriberCounts {
            measure: self.node_measure_subs.len(),
            layout: self.node_layout_subs.len(),
            paint: self.node_paint_subs.len(),
            scroll: self.node_scroll_subs.len(),
        }
    }

    /// Obtains or allocates a measurement subscriber for a node.
    pub fn measure_sub(&mut self, node: NodeId, runtime: &mut ReactiveRuntime) -> SubscriberId {
        if let Some(&sub) = self.node_measure_subs.get(&node) {
            return sub;
        }
        let sub = runtime.alloc_subscriber();
        self.node_measure_subs.insert(node, sub);
        self.bind(sub, node, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
        sub
    }

    /// Obtains or allocates a layout-only subscriber.
    pub fn layout_sub(&mut self, node: NodeId, runtime: &mut ReactiveRuntime) -> SubscriberId {
        if let Some(&sub) = self.node_layout_subs.get(&node) {
            return sub;
        }
        let sub = runtime.alloc_subscriber();
        self.node_layout_subs.insert(node, sub);
        self.bind(sub, node, DirtyFlags::LAYOUT);
        sub
    }

    /// Obtains or allocates a paint subscriber for a node.
    pub fn paint_sub(&mut self, node: NodeId, runtime: &mut ReactiveRuntime) -> SubscriberId {
        if let Some(&sub) = self.node_paint_subs.get(&node) {
            return sub;
        }
        let sub = runtime.alloc_subscriber();
        self.node_paint_subs.insert(node, sub);
        self.bind(sub, node, DirtyFlags::PAINT);
        sub
    }

    /// Obtains or allocates a scroll subscriber for a node.
    ///
    /// Scroll is paint-class: it moves the node's transform without changing
    /// any box, so it never triggers layout (see `execute_layout`, which only
    /// runs on `MEASURE`/`LAYOUT`). Tracked separately from `PAINT` so the
    /// damage plan can apply the scroll rule (clip-threaded old+new/strip)
    /// instead of the repaint rule.
    pub fn scroll_sub(&mut self, node: NodeId, runtime: &mut ReactiveRuntime) -> SubscriberId {
        if let Some(&sub) = self.node_scroll_subs.get(&node) {
            return sub;
        }
        let sub = runtime.alloc_subscriber();
        self.node_scroll_subs.insert(node, sub);
        self.bind(sub, node, DirtyFlags::SCROLL);
        sub
    }

    /// Binds an existing subscriber handle to an arena node and category flags.
    pub fn bind(&mut self, sub: SubscriberId, node: NodeId, flags: DirtyFlags) {
        self.subscriber_to_node.insert(sub, (node, flags));
        self.node_to_subscribers.entry(node).or_default().push(sub);
    }

    /// Resolves which node and dirty category corresponds to a subscriber.
    #[inline(always)]
    pub fn lookup(&self, sub: SubscriberId) -> Option<(NodeId, DirtyFlags)> {
        self.subscriber_to_node.get(&sub).copied()
    }

    /// Every domain the node's bindings registered, as one flag set.
    ///
    /// Each subscriber carries the flags it would invalidate when it was bound
    /// (`measure_sub` → `MEASURE|LAYOUT`, `paint_sub` → `PAINT`, `scroll_sub` → `SCROLL`), so this
    /// is what the node actually reads. A write that dirties by *this* is a write whose domain was
    /// chosen by the reader; a write that picks a flag is the writer guessing.
    pub fn flags_of(&self, node: NodeId) -> DirtyFlags {
        let mut flags = DirtyFlags::NONE;
        if let Some(subs) = self.node_to_subscribers.get(&node) {
            for sub in subs {
                if let Some((_, sub_flags)) = self.subscriber_to_node.get(sub) {
                    flags |= *sub_flags;
                }
            }
        }
        flags
    }

    /// All subscribers currently bound to a node (diagnostics + tests).
    pub fn subscribers_of(&self, node: NodeId) -> SmallVec<[SubscriberId; 2]> {
        self.node_to_subscribers
            .get(&node)
            .cloned()
            .unwrap_or_default()
    }

    /// Unbinds and purges all subscribers associated with a node.
    pub fn unbind_node(&mut self, node: NodeId) -> Vec<SubscriberId> {
        self.node_measure_subs.remove(&node);
        self.node_layout_subs.remove(&node);
        self.node_paint_subs.remove(&node);
        self.node_scroll_subs.remove(&node);
        if let Some(subs) = self.node_to_subscribers.remove(&node) {
            for s in &subs {
                self.subscriber_to_node.remove(s);
            }
            subs.to_vec()
        } else {
            Vec::new()
        }
    }
}
