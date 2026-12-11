// Responsibility: The property questions the lowering pass asks of the shared table, and the one it
// answers by itself — what a conditional write lowers to.

// The table itself lives beside this module in `schema::props`: a proc-macro crate cannot be a
// dependency of the runtime crate that has to read the same rows, so the rows sit in the one crate
// both can link. This module is the join between them and the names the macro crate resolves for
// itself (`attr_method_at`), which is why the grammar answer is a *shape* — a family and its arity —
// rather than a token stream.
pub(crate) use super::{builtin as table_builtin, declares, names_with_prefix};

/// A property that may be written conditionally, with the setter that write lowers to.
#[derive(Clone, Copy, Debug)]
pub struct ConditionalGroupProperty {
    pub setter: &'static str,
    pub takes_value: bool,
}

pub fn group_builtin(name: &str) -> bool {
    table_builtin(name) || super::size(name).is_some()
}

/// The one question the lowering asks about an arm: does this name have a setter that composes it?
///
/// `None` means the name cannot be written conditionally at all, and the caller refuses it there —
/// which is why there is no second flag: `GATED` is the whole answer, and the sizes answer it by
/// being sizes (`w`/`h` compose their arm through `GroupElement::gated` like every other name).
pub fn conditional_group_property(name: &str) -> Option<ConditionalGroupProperty> {
    if let Some(property) = super::conditional(name) {
        return Some(ConditionalGroupProperty {
            setter: property.setter,
            takes_value: property.takes_value,
        });
    }
    super::size(name).map(|property| ConditionalGroupProperty {
        setter: property.name(),
        takes_value: true,
    })
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
