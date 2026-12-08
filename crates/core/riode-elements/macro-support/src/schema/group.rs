// Responsibility: The property questions the lowering pass asks of the shared table, and the one it
// answers by itself — what a conditional write lowers to.

// The table itself lives in `riode-elements-schema`: a proc-macro crate cannot be a dependency of
// the runtime crate that has to read the same rows, so the rows sit in a crate both can link. This
// module is the join between it and the names the macro crate resolves for itself (`attr_method_at`),
// which is why the grammar answer is a *shape* — a family and its arity — rather than a token stream.
pub use riode_elements_schema::{
    axis as axis_property, builtin as table_builtin, declares, flow as flow_property,
    group_grammar, names_with_prefix, size, text_grammar, viewport as viewport_property, Grammar,
};

/// A property that may be written conditionally, with the setter that write lowers to.
#[derive(Clone, Copy, Debug)]
pub struct ConditionalGroupProperty {
    pub setter: &'static str,
    pub takes_value: bool,
    /// The setter composes the arm itself: the lowering calls it plainly inside `GroupElement::gated`
    /// instead of reaching for a `_when` twin.
    pub gate: bool,
}

pub fn group_builtin(name: &str) -> bool {
    table_builtin(name) || size(name).is_some()
}

pub fn conditional_group_property(name: &str) -> Option<ConditionalGroupProperty> {
    if let Some(property) = riode_elements_schema::conditional(name) {
        return Some(ConditionalGroupProperty {
            setter: property.setter,
            takes_value: property.takes_value,
            gate: property.gate,
        });
    }
    size(name)
        .filter(|property| property.supports_conditional_layout())
        .map(|property| ConditionalGroupProperty {
            setter: property.conditional_setter().unwrap_or(property.name()),
            takes_value: true,
            gate: property.gated(),
        })
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
