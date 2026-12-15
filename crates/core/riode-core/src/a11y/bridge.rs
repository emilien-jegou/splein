// Responsibility: The platform bridge skeleton: the AT-SPI shape the tree snapshot publishes as.

use super::tree::{AccessibilityTree, AccessibleNode};

/// One AT-SPI object: the flat record a D-Bus `org.a11y.atspi.Accessible`
/// registration would carry for one node of the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct AtspiNode {
    /// The object path fragment the AT-SPI tree exposes this node under,
    /// derived from the retained node id (`/io/riode/node/<index>`).
    pub path: String,
    /// The AT-SPI role name (`"push button"`, `"check box"`, …).
    pub role_name: String,
    /// The accessible name; empty when the box declares no label.
    pub name: String,
    /// The declared tab position, or `None`.
    pub tab_index: Option<i32>,
    /// The interaction state names this object reports, in the protocol's spelling.
    ///
    /// Spelled the way AT-SPI states spell them (`"checked"`, `"disabled"`, `"expanded"`), because
    /// that is what a client asks for; an empty list is a control with nothing to report.
    pub states: Vec<&'static str>,
    /// Child object paths, in document order.
    pub children: Vec<String>,
}

/// The whole tree as AT-SPI would register it: one object per accessible
/// node, roots first, depth-first — the order the mapping assigns paths in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtspiTree {
    pub objects: Vec<AtspiNode>,
}

/// Maps an [`AccessibilityTree`] onto the AT-SPI shape.
///
/// This file is the whole protocol mapping — the one place a full
/// `org.a11y.atspi` bridge over D-Bus has to touch. What it still needs to
/// become that bridge: a `zbus` session connection and an
/// `org.a11y.atspi.Registry` registration (the `/org/a11y/atspi/accessible/root`
/// object plus the `GetItems`/property accessors AT-SPI clients walk), wired
/// to [`AccessibilityExtension`]'s change notification so re-registrations
/// follow the generation counter. The mapping itself is complete and pure.
pub fn to_atspi(tree: &AccessibilityTree) -> AtspiTree {
    let mut objects = Vec::new();
    for root in &tree.roots {
        map_node(tree.window, root, &mut objects);
    }
    AtspiTree { objects }
}

/// Maps one node and its subtree, appending objects depth-first.
fn map_node(window: u64, node: &AccessibleNode, objects: &mut Vec<AtspiNode>) {
    let path = object_path(window, node.id);
    let children = node
        .children
        .iter()
        .map(|c| object_path(window, c.id))
        .collect();
    objects.push(AtspiNode {
        path: path.clone(),
        role_name: node.role_name().unwrap_or("").to_string(),
        name: node.label.clone().unwrap_or_default(),
        tab_index: node.tab_index,
        states: state_names(node),
        children,
    });
    for child in &node.children {
        map_node(window, child, objects);
    }
}

/// The protocol's names for the states this control reports.
///
/// `focused` comes from the node rather than from its `ControlState`, and that asymmetry is the
/// point: every other name here is a fact the control declares about itself, and focus is the one
/// fact it cannot know (the router owns it).
fn state_names(node: &AccessibleNode) -> Vec<&'static str> {
    let state = &node.state;
    let mut names = Vec::new();
    if state.disabled {
        names.push("disabled");
    }
    match state.checked {
        Some(true) => names.push("checked"),
        Some(false) => names.push("unchecked"),
        None => {}
    }
    match state.selected {
        Some(true) => names.push("selected"),
        Some(false) => names.push("unselected"),
        None => {}
    }
    match state.expanded {
        Some(true) => names.push("expanded"),
        Some(false) => names.push("collapsed"),
        None => {}
    }
    if node.focused {
        names.push("focused");
    }
    if state.value.is_some() {
        names.push("has value");
    }
    names
}

/// The AT-SPI object path one retained node registers under.
///
/// Window, index *and* generation: an index alone is reused the moment a node is removed, so a
/// client that kept a path would address whatever took the dead node's slot. The generation is what
/// makes a remount a new object rather than the old one coming back.
fn object_path(window: u64, id: super::super::tree::NodeId) -> String {
    format!("/io/riode/w{window}/node/{}_{}", id.index, id.generation)
}

#[cfg(test)]
mod tests {
    use super::super::super::tree::NodeId;
    use super::super::tree::AccessibleNode;
    use super::super::Role;
    use super::*;

    /// One labelled button under an anonymous container.
    fn sample_tree_with_button() -> AccessibilityTree {
        let button = |id: u32| AccessibleNode {
            id: NodeId::new(id, 1),
            role: Some(Role::Button),
            label: Some("Close".into()),
            tab_index: None,
            focused: false,
            state: super::super::ControlState::default(),
            rect: crate::foundation::ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(16.0)
                .height(16.0)
                .build(),
            children: Vec::new(),
        };
        let container = |id: u32, children: Vec<AccessibleNode>| AccessibleNode {
            id: NodeId::new(id, 1),
            role: None,
            label: None,
            tab_index: None,
            focused: false,
            state: super::super::ControlState::default(),
            rect: crate::foundation::ResolvedRect::ZERO,
            children,
        };
        AccessibilityTree {
            window: 4,
            roots: vec![container(1, vec![button(2)])],
        }
    }

    #[test]
    fn the_mapping_flattens_depth_first_with_atspi_names() {
        let atspi = to_atspi(&sample_tree_with_button());
        assert_eq!(atspi.objects.len(), 2);
        assert_eq!(atspi.objects[0].path, "/io/riode/w4/node/1_1");
        assert!(atspi.objects[0].role_name.is_empty());
        assert_eq!(atspi.objects[0].children, vec!["/io/riode/w4/node/2_1"]);
        assert_eq!(atspi.objects[1].role_name, "push button");
        assert_eq!(atspi.objects[1].name, "Close");
    }
}
