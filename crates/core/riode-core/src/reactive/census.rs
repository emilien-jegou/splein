// Responsibility: The census of what a runtime retains — one number per registry, so an unmount can be
// measured instead of inspected.

/// What a runtime retains, counted by kind.
///
/// One value rather than a set of accessors, because the question teardown owes an answer to is not
/// "did *this* registry shrink" but "did *everything* come back". A probe compares the whole struct
/// (`before == after`), so a registry that gains a field is covered the moment the field is added, and
/// a kind that is retained but not counted here is the one thing a comparison cannot see — which is
/// why every count is a field of this one value rather than a method on the runtime. The list *is* the
/// contract: what teardown must return to zero.
///
/// `observer_links` and `computed_links` are edges, not nodes: a signal with no reader is one count,
/// and the same signal with three readers is three links. Keeping them apart is what makes "an effect
/// stopped listening" visible in a census as well as in a probe (`effect_deps_tests.rs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResourceCensus {
    /// Live signal slots. Freed slots are not counted: a pooled slot is not a resource.
    pub signals: usize,
    /// Effects registered against this runtime.
    pub effects: usize,
    /// Named listeners (`SubscriberId`s with a body).
    pub listeners: usize,
    /// Derived values that know how to recompute.
    pub computed: usize,
    /// Reader edges from signals to their observers.
    pub observer_links: usize,
    /// Reader edges from computed values to their sources.
    pub computed_links: usize,
    /// Reader edges from effects to the signals they last read.
    pub effect_links: usize,
    /// Component instances still holding hook state, counted by scope (two tables, one instance).
    pub hook_instances: usize,
    /// Call-site-keyed hook slots, across every scope.
    pub keyed_hook_slots: usize,
    /// Scopes that still own a retained node.
    pub owned_scopes: usize,
    /// Registered tickers.
    pub tickers: usize,
    /// Registered post-layout callbacks.
    pub post_layout: usize,
    /// Retained async task slots.
    pub tasks: usize,
    /// Declared departures waiting on a node that has not left yet.
    pub departures: usize,
}

impl ResourceCensus {
    /// Every count added together: the one number that is zero for a clean runtime.
    ///
    /// Kept beside the fields rather than derived in a probe so a new field cannot be forgotten here
    /// without the difference between this total and the sum being obvious in review.
    #[must_use]
    pub fn total(&self) -> usize {
        self.signals
            + self.effects
            + self.listeners
            + self.computed
            + self.observer_links
            + self.computed_links
            + self.effect_links
            + self.hook_instances
            + self.keyed_hook_slots
            + self.owned_scopes
            + self.tickers
            + self.post_layout
            + self.tasks
            + self.departures
    }
}
