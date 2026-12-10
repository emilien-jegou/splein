// Responsibility: The accessible-tree model: sampling role/label declarations out of the retained arena.

use riode_core::a11y::{Accessibility, ControlState, Role};
use riode_core::foundation::ResolvedRect;
use riode_core::tree::{NodeId, TreeArena};

/// One accessible box: the platform-facing projection of a retained node's
/// accessibility declaration, in absolute window coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibleNode {
    /// The retained node this projection came from.
    pub id: NodeId,
    /// The declared role, if any.
    pub role: Option<Role>,
    /// The declared accessible name, if any.
    pub label: Option<String>,
    /// The declared tab position, if any.
    pub tab_index: Option<i32>,
    /// The interaction state the control reports: disabled, checked, selected, expanded, value.
    pub state: ControlState,
    /// Whether this is the node the input layer currently has focus on.
    ///
    /// Projected at sample time from the published focus, never declared: a control does not know it
    /// has focus, and a declared field would go stale the first time a Tab was handled (see
    /// `riode_core::a11y::publish_focus`). Exactly one node in a tree reports it, or none when
    /// nothing is focused.
    pub focused: bool,
    /// The box's absolute layout rect: what a screen reader highlights.
    pub rect: ResolvedRect,
    /// The accessible descendants, in document order.
    pub children: Vec<AccessibleNode>,
}

impl AccessibleNode {
    /// The role name the platform's protocol spells (AT-SPI on Linux).
    pub fn role_name(&self) -> Option<&'static str> {
        self.role.map(Role::atspi_name)
    }
}

/// A snapshot of every accessible box in one window, in document order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessibilityTree {
    /// Which session's tree this was sampled from.
    ///
    /// It travels with the snapshot because an object path has to name it: a node id is unique
    /// inside one arena, and two windows index their own trees from zero. Without it, a client that
    /// kept a path across a window change would address whatever now lives at that index.
    pub window: u64,
    /// The accessible roots; usually the one window root.
    pub roots: Vec<AccessibleNode>,
}

impl AccessibilityTree {
    /// Depth-first pre-order visit over every accessible box.
    pub fn visit(&self, mut at: impl FnMut(&AccessibleNode)) {
        for root in &self.roots {
            visit_node(root, &mut at);
        }
    }
}

fn visit_node(node: &AccessibleNode, at: &mut impl FnMut(&AccessibleNode)) {
    at(node);
    for child in &node.children {
        visit_node(child, at);
    }
}

/// Samples the accessibility tree from the retained arena.
///
/// The same surface the devtools inspector reads: a depth-first walk from the
/// root. A node enters the tree when it declares anything accessible; plain
/// containers stay out of the projection but still thread their children
/// through, so a labelled button inside unlabeled boxes is still reachable.
/// Subtrees that are not painted (`visible = false`) or have an empty rect
/// are skipped: what a screen reader cannot see is not announced.
pub fn sample_tree(arena: &TreeArena, root: NodeId) -> AccessibilityTree {
    // The root is sampled like any other node, not skipped: a window whose root declares a role or
    // a label (a dialog, an application frame) has semantics of its own, and starting at its
    // children was silently dropping them.
    let roots = sample_node(arena, root).into_iter().collect();
    AccessibilityTree {
        window: arena.arena_id(),
        roots,
    }
}

fn sample_node(arena: &TreeArena, id: NodeId) -> Option<AccessibleNode> {
    let node = arena.get(id);
    // The predicate the renderer uses, not only `visible`: a node that contributes no paint — mid
    // presence-exit, or hidden by an ancestor's flag — is drawn nowhere, so announcing it would
    // describe a box the user cannot find.
    if !node.style.visible || !node.contributes_paint() {
        return None;
    }
    let rect = node.absolute_rect;
    let declared = &node.style.accessibility;
    let declared_something = !declared.is_empty();

    let mut children = Vec::new();
    for child in arena.children(id) {
        if let Some(sampled) = sample_node(arena, child) {
            children.push(sampled);
        }
    }

    // A container with nothing of its own dissolves into its accessible
    // children; a leaf with nothing to say is simply not announced.
    if !declared_something {
        return match children.len() {
            0 => None,
            1 => Some(children.swap_remove(0)),
            2.. => Some(AccessibleNode {
                id,
                role: None,
                label: None,
                tab_index: None,
                state: ControlState::default(),
                focused: riode_core::a11y::is_focused(id),
                rect,
                children,
            }),
        };
    }

    let Accessibility {
        role,
        label,
        tab_index,
        state,
    } = declared.clone();
    Some(AccessibleNode {
        id,
        role,
        label,
        tab_index,
        state,
        focused: riode_core::a11y::is_focused(id),
        rect,
        children,
    })
}
