// Responsibility: The two property questions that need the size props as well as the shared table —
// "does this attribute take a string grammar?" and "what does a conditional write lower to?".

// The table itself lives in `riode-elements-schema`: a proc-macro crate cannot be a dependency of
// the runtime crate that has to read the same rows, so the rows sit in a crate both can link. This
// module is the join between it and the `w`/`h` size props, which are the macro crate's own.
pub(crate) use riode_elements_schema::{
    axis as axis_property, builtin as table_builtin, declares, flow as flow_property,
    names_with_prefix, text_literal as text_literal_prop, viewport as viewport_property,
};

/// A property that may be written conditionally, with the setter that write lowers to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConditionalGroupProperty {
    pub setter: &'static str,
    pub takes_value: bool,
}

pub(crate) fn group_builtin(name: &str) -> bool {
    table_builtin(name) || super::size_property(name).is_some()
}

/// Whether the property takes a string grammar.
///
/// Two sources, one answer: the shared table's `LITERAL` flag, and `w`/`h`, which are size props
/// rather than table rows because they have their own vocabulary.
pub(crate) fn group_literal_property(name: &str) -> bool {
    riode_elements_schema::literal(name) || super::size_property(name).is_some()
}

pub(crate) fn conditional_group_property(name: &str) -> Option<ConditionalGroupProperty> {
    if let Some(property) = riode_elements_schema::conditional(name) {
        return Some(ConditionalGroupProperty {
            setter: property.setter,
            takes_value: property.takes_value,
        });
    }
    super::size_property(name)
        .filter(|property| property.supports_conditional_layout())
        .map(|property| ConditionalGroupProperty {
            setter: property.conditional_setter().unwrap_or(property.name()),
            takes_value: true,
        })
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
