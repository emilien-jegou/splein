// Responsibility: Reusable content — a caller's child list as a recipe each placement builds for itself.

use std::fmt;
use std::rc::Rc;

use super::element::Element;

/// A caller's content, as something a component can place more than once.
///
/// A `Vec<Element>` cannot do this. Element construction is where a component enters its hook scope
/// (`component_scope` → `Cx::enter`), so a description seats its state at the moment it is built: two
/// mounts of one `Rc` reconcile two nodes and share one scope, which
/// `crates/primitives/tests/placement_identity_probe.rs` measures as `(2, 1)`. A recipe has no such
/// problem, because every [`Children::build`] runs the closure again and produces descriptions that
/// were never seated before.
///
/// Deliberately small: this constructs descriptions and does nothing else. It does not reconcile, it
/// does not own a scope, and it has no opinion about placement — where the descriptions land is the
/// placement's business, and identity there comes from the enclosing keyed scope, not from here.
#[derive(Clone)]
pub struct Children(Rc<dyn Fn() -> Vec<Element>>);

impl Children {
    /// Wraps the caller's RSX as a recipe.
    pub fn new(build: impl Fn() -> Vec<Element> + 'static) -> Self {
        Self(Rc::new(build))
    }

    /// Content that is never anything.
    pub fn empty() -> Self {
        Self::new(Vec::new)
    }

    /// Builds one placement's descriptions.
    ///
    /// Fresh elements every call, which is the point: the second placement must not inherit the
    /// first's scope. Cheap for what it buys — the closure builds, and building is what the caller
    /// already paid for once.
    pub fn build(&self) -> Vec<Element> {
        (self.0)()
    }
}

impl fmt::Debug for Children {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Children")
    }
}

impl From<Vec<Element>> for Children {
    /// The distinct-description case: a list the caller built once and will only place once.
    ///
    /// Not an escape hatch for reuse — a shared `Vec<Element>` is exactly the description the recipe
    /// exists to avoid, and converting one back is how the `(2, 1)` defect returns.
    fn from(children: Vec<Element>) -> Self {
        Self::new(move || children.clone())
    }
}
