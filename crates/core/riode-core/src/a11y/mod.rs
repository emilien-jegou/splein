// Responsibility: The accessibility vocabulary — semantic roles, the declared record, live focus — and the platform bridge that reads them.

//! Everything accessibility, in one module, because it is one job: a box declares a role, a label and
//! a state; the sampler projects the retained tree into [`AccessibleNode`]s; the platform bridge
//! publishes them over AT-SPI.
//!
//! Two halves, and the line between them is a dependency:
//!
//! - **The vocabulary** (`Role`, [`Accessibility`], [`ControlState`], the published focus) is core's,
//!   because `tree/style.rs` carries the declaration on every box and `tree` is core's. It names no
//!   platform and links nothing.
//! - **The bridge** ([`bridge`], [`extension`], [`tree`], and — behind feature `a11y` — [`host`] and
//!   [`socket`]) reads that vocabulary and speaks AT-SPI over `zbus`. It was `riode-a11y`, a crate
//!   whose only reason to exist was one optional dependency and one consumer
//!   (`roadmap/crate-migration.md`, C6): publishing a tree is core's own job, not a sibling's.

mod imports {
    pub(super) use crate::tree::NodeId;
}

use imports::NodeId;

pub mod bridge;
pub mod extension;
#[cfg(feature = "a11y")]
pub mod host;
#[cfg(feature = "a11y")]
pub mod socket;
pub mod tree;

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tree_tests;
#[cfg(all(test, feature = "a11y"))]
#[path = "socket_tests.rs"]
mod socket_tests;

pub use extension::AccessibilityExtension;
#[cfg(feature = "a11y")]
pub use host::{atspi_host, AtspiHost, Inbox};
#[cfg(feature = "a11y")]
pub use socket::{AtspiSocket, Item};
pub use tree::{sample_tree, AccessibleNode, AccessibilityTree};

/// The semantic role a box declares to assistive technology.
///
/// A small, honest set: only the roles a UI drawn from this DSL can actually
/// honour today. The bridge maps each onto the platform's own vocabulary
/// (AT-SPI role names on Linux); anything unmodelled stays undeclared rather
/// than lying to a screen reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// An element that activates an action on click or Enter.
    Button,
    /// A box the user types into.
    TextInput,
    /// A checked/unchecked box toggled by click.
    Checkbox,
    /// A one-of-many choice among its radio siblings.
    RadioButton,
    /// A hyperlink.
    Link,
    /// A picture.
    Image,
    /// Read-only text the screen reader announces.
    StaticText,
    /// A binary on/off control (a labelled switch).
    Toggle,
}

impl Role {
    /// The AT-SPI role name this maps to on the platform bridge.
    pub fn atspi_name(self) -> &'static str {
        match self {
            Role::Button => "push button",
            Role::TextInput => "text",
            Role::Checkbox => "check box",
            Role::RadioButton => "radio button",
            Role::Link => "link",
            Role::Image => "image",
            Role::StaticText => "static",
            Role::Toggle => "toggle button",
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.atspi_name())
    }
}

/// The interaction state a semantic control reports, as assistive technology needs it.
///
/// This is the half the record was missing: a role and a label describe *what a control is*, and a
/// screen reader that cannot ask whether the box is checked, disabled or holding a value is reading
/// a caption rather than operating a control. The fields are options where "not applicable" is a
/// real answer — a button is not unchecked, it has no checked state at all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlState {
    /// Disabled controls are announced but cannot be operated.
    pub disabled: bool,
    /// Checked / unchecked, for a checkbox or toggle.
    pub checked: Option<bool>,
    /// Selected, for a list row or a tab.
    pub selected: Option<bool>,
    /// Expanded, for a disclosure or a menu button.
    pub expanded: Option<bool>,
    /// The control's value as text: what a slider or a text input holds.
    pub value: Option<String>,
}

impl ControlState {
    /// Whether this state says nothing a reader would ask about.
    pub fn is_empty(&self) -> bool {
        !self.disabled
            && self.checked.is_none()
            && self.selected.is_none()
            && self.expanded.is_none()
            && self.value.is_none()
    }
}

/// The accessibility declaration a box carries into the retained tree.
///
/// Plain data: the tree is the record, the platform bridge is the reader.
/// Every field is optional — a box that declares nothing is simply not
/// exposed to assistive technology.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accessibility {
    /// The semantic role, or `None` when the box declares none.
    pub role: Option<Role>,
    /// The accessible name a screen reader announces, or `None`.
    pub label: Option<String>,
    /// The position in the tab order, or `None` to follow tree order.
    pub tab_index: Option<i32>,
    /// The interaction state the control reports: disabled, checked, value, and the rest.
    ///
    /// Declared by the same control that routes Enter and Space, not maintained beside it: a
    /// checkbox that projects `checked` from anywhere else is a second source of truth, and the two
    /// disagree the first time one of them is missed.
    pub state: ControlState,
}

impl Accessibility {
    /// Whether this declaration exposes nothing at all: the common case.
    pub fn is_empty(&self) -> bool {
        self.role.is_none()
            && self.label.is_none()
            && self.tab_index.is_none()
            && self.state.is_empty()
    }
}

// ── Live focus: published, not declared ────────────────────────────────────

thread_local! {
    /// The node the input layer has focus on, in this thread's tree.
    ///
    /// A `Cell` of one optional id and nothing else, because it is a *publication* and not a store:
    /// focus is a fact the input layer owns (it is the thing that routes Tab, and core cannot depend
    /// on it), so the writer is whoever routes it and the readers are the accessibility sampler and
    /// anything else that needs to say "this is the one the user is in".
    ///
    /// Not a field on [`Accessibility`]: every other member of the record is *declared* by the
    /// control, and a declared focus would be a second source of truth that goes stale the first time
    /// a Tab is handled. Not a field on [`ControlState`] either — that struct's doc says the same
    /// thing from the other side.
    static FOCUSED_NODE: std::cell::Cell<Option<NodeId>> = const { std::cell::Cell::new(None) };
}

/// Publishes which node holds focus, or `None` when nothing does.
///
/// Called by the focus router on every change, including when a focused control unmounts: a stale id
/// here would have the tree announce a node that no longer exists.
pub fn publish_focus(node: Option<NodeId>) {
    FOCUSED_NODE.with(|cell| cell.set(node));
}

/// The node the router last published as focused, if any.
#[must_use]
pub fn published_focus() -> Option<NodeId> {
    FOCUSED_NODE.with(std::cell::Cell::get)
}

/// Whether `node` is the one the router published as focused.
#[must_use]
pub fn is_focused(node: NodeId) -> bool {
    published_focus() == Some(node)
}
