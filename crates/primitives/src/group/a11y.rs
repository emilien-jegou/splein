// Responsibility: The group element's accessibility setters (T4.4) — role, label, tab position, state.

use riode_core::a11y::ControlState;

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

impl GroupElement {
    /// Declares the interaction state a client asks about but the box does not otherwise hold:
    /// checked, expanded, or the value a slider or field carries.
    ///
    /// `disabled` and `selected` are deliberately absent: this box **has** those
    /// ([`GroupElement::disabled`], [`GroupElement::selected`]) and they drive hit testing and the
    /// `@disabled`/`@selected` axes, so [`GroupElement::into_def`] folds them into the record. Two
    /// setters for one fact is how a control ends up announced as available while refusing clicks.
    pub fn control_state(mut self, state: ControlState) -> Self {
        self.accessibility.state = state;
        self
    }

    /// Announces the box as checked (a checkbox, a toggle) or unchecked.
    pub fn checked(mut self, on: bool) -> Self {
        self.accessibility.state.checked = Some(on);
        self
    }

    /// Announces a disclosure or a menu button as expanded or collapsed.
    pub fn expanded(mut self, on: bool) -> Self {
        self.accessibility.state.expanded = Some(on);
        self
    }

    /// Announces the value the control holds, as text: what a slider or a field reads back.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.accessibility.state.value = Some(value.into());
        self
    }
}
