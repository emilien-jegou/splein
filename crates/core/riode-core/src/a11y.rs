// Responsibility: The accessibility vocabulary — semantic roles and the declared accessible record.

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
}

impl Accessibility {
    /// Whether this declaration exposes nothing at all: the common case.
    pub fn is_empty(&self) -> bool {
        self.role.is_none() && self.label.is_none() && self.tab_index.is_none()
    }
}
