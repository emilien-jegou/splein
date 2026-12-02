// Responsibility: The group element's accessibility setters (T4.4) — role, label, tab position.

use super::GroupElement;

impl GroupElement {
    /// Declares the semantic role assistive technology reads for this box.
    pub fn role(mut self, role: riode_core::a11y::Role) -> Self {
        self.accessibility.role = Some(role);
        self
    }

    /// Declares the accessible name a screen reader announces for this box.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.accessibility.label = Some(label.into());
        self
    }

    /// Positions this box in the tab order: `0` joins the natural order,
    /// positive values insert earlier, negative removes it from the order.
    pub fn tab_index(mut self, index: i32) -> Self {
        self.accessibility.tab_index = Some(index);
        self
    }
}
