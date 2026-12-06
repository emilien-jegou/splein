// Responsibility: Namespaced attribute names — the `namespace:member` split, and the members each
// namespace owns.
//
// A view attribute may carry one namespace, written before a colon: `on:pointer-down`. That name is
// not a string to be spliced into `on_pointer_down` — it is a **key into a namespace**, and the
// namespace owns the list of members it accepts. Everything that resolves an attribute goes through
// [`resolve`], so the day a component declares a namespace of its own
// (`#[props(ns = "on")] struct Listener { … }` + `#[component] fn Card(#[expand] on: Listener)`) it
// plugs in at the same point the engine's `on` does, and no call site changes.
//
// Today exactly one namespace exists: `on`, whose members are the events a box can listen to. Its
// members are declared here, once, and the two places that need them read this list:
//
// - [`resolve`], which maps `on:pointer-down` to the setter the element call reaches (`on_pointer_down`);
// - `schema::group`'s property table, whose `on_*` entries a test proves are exactly these members.
//
// The `//! future` note is deliberate: `#[expand]` does not exist yet, and the shape above is why
// this module is a table rather than a `strip_prefix("on:")`.

/// A namespace an attribute name can carry.
pub(crate) struct Namespace {
    /// The word before the colon, as written in a view.
    pub name: &'static str,
    /// The members this namespace accepts, as written after the colon — kebab or snake, one member.
    pub members: &'static [&'static str],
}

/// The `on` namespace: every event a box can listen to, one member each.
///
/// One member per event is the whole point of the namespace: a member's handler decides whether the
/// event continues by what it returns, so `pointer_down` and `pointer_down_handled` are one prop and
/// one word.
pub(crate) const ON_MEMBERS: &[&str] = &[
    "click",
    "drag-end",
    "drag-start",
    "drag-step",
    "key",
    "pointer-down",
    "pointer-enter",
    "pointer-leave",
    "pointer-move",
    "pointer-up",
    "wheel",
];

/// Every namespace the engine itself declares.
pub(crate) const NAMESPACES: &[Namespace] = &[Namespace {
    name: "on",
    members: ON_MEMBERS,
}];

/// The members of `namespace`, if this build knows one by that name.
pub(crate) fn members(namespace: &str) -> Option<&'static [&'static str]> {
    NAMESPACES
        .iter()
        .find(|candidate| candidate.name == namespace)
        .map(|candidate| candidate.members)
}

/// The one normalization a member gets: kebab and snake are the same name.
///
/// A member is a *value*'s spelling, not a Rust name — the vocabulary it belongs to (ARIA, CSS, DOM
/// events) is hyphenated, and the setter it reaches is a Rust method, so the two must agree without
/// the author having to know which one the call site wants.
pub(crate) fn normalize(member: &str) -> String {
    member.replace('-', "_")
}

/// `on:pointer-down` → `on_pointer_down`, when the namespace knows the member.
///
/// `None` means either the namespace is not one of ours (a component's, once `#[expand]` exists) or
/// the member is not in it — the caller keeps the flattened name so the element's own dispatch
/// reports an unknown property at the site, rather than this table inventing a second error for the
/// same mistake.
pub(crate) fn resolve(namespace: &str, member: &str) -> Option<String> {
    let member = normalize(member);
    let known = members(namespace)?.iter().any(|candidate| normalize(candidate) == member);
    known.then(|| format!("{namespace}_{member}"))
}

/// The property name a namespaced attribute flattens to, resolved or not.
///
/// Kept separate from [`resolve`] because codegen needs a name to hand the element even when the
/// namespace does not know it: an unknown `on:clik` should be reported by the property lookup, which
/// knows the element it was written on, not here.
pub(crate) fn flattened(namespace: &str, member: &str) -> String {
    format!("{namespace}_{}", normalize(member))
}

#[cfg(test)]
mod tests {
    use super::super::group::GROUP_PROPERTIES;
    use super::{normalize, resolve, ON_MEMBERS};

    /// The property table and the namespace are two spellings of one list.
    ///
    /// The table is what the element's dispatch reads and the namespace is what an attribute name
    /// resolves through, so a member added to one and not the other is either a prop nobody can
    /// write or an attribute that flattens to an unknown property. This is the test that fails
    /// first, and it names the mismatch.
    #[test]
    fn the_on_namespace_and_the_property_table_agree() {
        let mut table: Vec<String> = GROUP_PROPERTIES
            .iter()
            .map(|property| property.name.to_string())
            .filter(|name| name.starts_with("on_"))
            .collect();
        let mut members: Vec<String> = ON_MEMBERS
            .iter()
            .map(|member| format!("on_{}", normalize(member)))
            .collect();
        table.sort();
        members.sort();
        assert_eq!(table, members);
    }

    /// Both spellings of a member reach the one setter, and the namespace is what did it.
    #[test]
    fn a_member_resolves_by_kebab_or_snake_name() {
        assert_eq!(resolve("on", "pointer-down").as_deref(), Some("on_pointer_down"));
        assert_eq!(resolve("on", "pointer_down").as_deref(), Some("on_pointer_down"));
    }

    /// A member the namespace does not own does not resolve — the element's property lookup reports
    /// the typo at the site it was written.
    #[test]
    fn an_unknown_member_does_not_resolve() {
        assert_eq!(resolve("on", "pointer-pointer"), None);
        assert_eq!(resolve("elsewhere", "click"), None);
    }
}
