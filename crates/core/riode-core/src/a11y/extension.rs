// Responsibility: The accessibility AppExtension: re-sampling the tree per frame and signalling change.

use super::tree::{sample_tree, AccessibilityTree};
use super::super::app::AppExtension;
use super::super::runtime::Engine;

/// The change notification the bridge consumes: the new snapshot and the
/// generation it belongs to.
pub struct Change<'a> {
    /// Monotonic snapshot counter; two different generations never share a tree.
    pub generation: u64,
    /// The freshly sampled tree.
    pub tree: &'a AccessibilityTree,
}

/// The change callback: the extension's consumer receives the change that
/// fired it.
type OnChange = Box<dyn FnMut(&Change<'_>)>;

/// The accessibility extension: one [`AppExtension`] that keeps an
/// [`AccessibilityTree`] in sync with the retained arena and signals a change
/// whenever it actually differs from the last snapshot.
///
/// The platform bridge (see [`crate::bridge`]) consumes the notification; this
/// type owns none of the platform. Install it in the app's extension list:
///
/// ```ignore
/// app.extension(AccessibilityExtension::new().on_change(|change| {
///     bridge.publish(change.tree);
/// }));
/// ```
pub struct AccessibilityExtension {
    tree: AccessibilityTree,
    generation: u64,
    on_change: Option<OnChange>,
}

impl Default for AccessibilityExtension {
    fn default() -> Self {
        Self::new()
    }
}

impl AccessibilityExtension {
    /// An extension with an empty snapshot and no subscriber.
    pub fn new() -> Self {
        Self {
            tree: AccessibilityTree::default(),
            generation: 0,
            on_change: None,
        }
    }

    /// Subscribes a callback to snapshot changes. Called at most once per
    /// frame, and only when the tree actually differs from the last snapshot.
    pub fn on_change(mut self, on_change: impl FnMut(&Change<'_>) + 'static) -> Self {
        self.on_change = Some(Box::new(on_change));
        self
    }

    /// The current snapshot.
    pub fn tree(&self) -> &AccessibilityTree {
        &self.tree
    }

    /// The current snapshot generation; two equal generations share a tree.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Folds a sampled snapshot in: a tree that differs from the last one advances the generation
    /// and notifies the subscriber once, and an identical one does neither.
    ///
    /// The whole of [`AppExtension::on_update`] below the sampling, split out because sampling needs
    /// a mounted engine while the comparison needs nothing — a probe can drive this directly, and
    /// the rule it pins (one notification per *changed* snapshot, none for an unchanged one) is the
    /// rule a client's diffing depends on.
    pub fn absorb(&mut self, next: AccessibilityTree) {
        if next == self.tree {
            return;
        }
        self.generation += 1;
        self.tree = next;
        if let Some(on_change) = self.on_change.as_mut() {
            let change = Change {
                generation: self.generation,
                tree: &self.tree,
            };
            on_change(&change);
        }
    }
}

impl AppExtension for AccessibilityExtension {
    fn on_update(&mut self, engine: &mut Engine) -> bool {
        if let Some(next) = sample_from_engine(engine) {
            self.absorb(next);
        }
        false
    }
}

/// Samples the accessibility tree from the engine's retained arena — the same
/// surface the devtools inspector reads. `None` when no root is mounted yet.
#[tracing::instrument(skip(engine), name = "a11y_sample")]
fn sample_from_engine(engine: &Engine) -> Option<AccessibilityTree> {
    engine.nodes().with_arena(|arena, root| {
        if !arena.is_valid(root) {
            return None;
        }
        Some(sample_tree(arena, root))
    })
}

#[cfg(test)]
#[path = "extension_tests.rs"]
mod tests;
