// Responsibility: Reusable content — a caller's child list as a recipe each placement builds for itself.

use std::fmt;
use std::rc::Rc;

use super::core_props::CoreProps;
use super::element::{Element, ElementNode};
use super::reconcile_ctx::ReconcileCtx;
use super::super::foundation::Key;
use super::super::reactive::Cx;
use super::super::tree::{LayoutNode, NodeId};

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

    /// Wraps one placement of this content in an element that seats its own scope.
    ///
    /// `site` is what makes the placement an identity rather than an event: two placements of one
    /// `Children` are told apart by the name their author gave them, not by which happened to be built
    /// first. Under a keyed row the name is qualified by the row, so the same `site` in two rows is two
    /// placements, which is the composition this is for.
    ///
    /// Takes `&self` on purpose: a placement borrows the content, so it can appear in a re-runnable
    /// branch body without the `.clone()` a moved `Vec<Element>` needs.
    pub fn place(&self, site: &'static str) -> Element {
        Element::new(ContentElement {
            children: self.clone(),
            site,
        })
    }
}

/// One placement of a [`Children`], reconciled under a scope named by its site.
///
/// A component seats its hook scope at construction (`component_scope` → `Cx::enter`), which is why a
/// shared description shares state. This element moves that decision to reconcile time and keys it:
/// the content is built *inside* `enter_keyed(site)`, so every placement gets its own scope and a
/// rebuild at the same site finds the same one.
pub struct ContentElement {
    children: Children,
    site: &'static str,
}

impl ElementNode for ContentElement {
    /// The site *is* the key: a placement has to be paired by its name when the sibling list shifts,
    /// or the child diff hands the survivor the node of the site that just left and re-mounts it.
    fn key(&self) -> Option<Key> {
        Some(Key::from(self.site))
    }

    fn core_props(&self) -> &CoreProps {
        &CoreProps::ZERO
    }

    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        let cx = Cx::new(Rc::clone(ctx.runtime()));
        cx.enter_keyed(self.site, || {
            let built = self.children.build();
            let id = match existing {
                Some(id) if ctx.is_valid(id) => id,
                _ => ctx.insert(LayoutNode::default()),
            };
            ctx.reconcile_children(id, built);
            id
        })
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
