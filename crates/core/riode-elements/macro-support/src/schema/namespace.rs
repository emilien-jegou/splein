// Responsibility: The element vocabulary's namespaces — which words own attribute members, where
// each member list comes from, and what an unknown namespace or member is told.

//! A namespaced attribute (`on:pointer-down`, `text:fs`) is not a string to splice: it is a key
//! into a namespace that owns its members. This module is the element vocabulary's half of that
//! rule — the `riode-grammar` vocabulary in [`riode_grammar::namespace`] is the rule itself (the
//! split, the one kebab/snake normalization) and this is which namespaces exist and who states
//! their members.
//!
//! It is also the only place that answers "does this namespace accept this member", which is why
//! the property table carries no `on_*` rows: the list would then exist twice, held together by a
//! test. A namespace states its members once and this module is what reads it.

use riode_grammar::namespace::{flatten, Namespace};

/// The `on` namespace: every event a box can listen to, one member each.
///
/// One member per event is the whole point of the namespace: a member's handler decides whether the
/// event continues by what it returns, so `pointer_down` and `pointer_down_handled` are one member
/// and one word. The setters these members reach are the ones `handlers!` generates on
/// `GroupElement` — that macro is the declaration of behaviour, this list is the declaration of
/// spelling, and the compiler holds the two together because a member's setter is derived from its
/// name.
pub const ON_MEMBERS: &[&str] = &[
    "blur",
    "click",
    "context-menu",
    "drag-end",
    "drag-start",
    "drag-step",
    "focus",
    "key",
    "key-up",
    "long-press",
    "pinch",
    "pointer-cancel",
    "pointer-down",
    "pointer-enter",
    "pointer-leave",
    "pointer-move",
    "pointer-up",
    "swipe",
    "wheel",
];

/// Where a namespace's member list comes from.
pub enum Members {
    /// Stated beside the namespace, because nothing else states it.
    Declared(&'static [&'static str]),
    /// The property table's own rows with this namespace's prefix.
    ///
    /// `text` is derived rather than declared because its rows carry more than a name — the
    /// literal-grammar flag a setter needs — so a member list beside them would be a second list to
    /// keep in step. The rows are the list; this variant says so.
    PropertyTable,
}

/// One namespace the element vocabulary declares.
pub struct NamespaceDecl {
    /// The word written before the colon.
    pub name: &'static str,
    /// Where its members come from.
    members: Members,
    /// Whether the flat `name_member=` spelling still parses.
    ///
    /// Only namespaces whose flat form has not had its pass yet. `on` is done — a retired spelling is
    /// deleted, not deprecated — and `text` follows when its row becomes `glyph-shadow`.
    legacy_flat: bool,
}

/// Every namespace the element vocabulary declares.
pub const NAMESPACES: &[NamespaceDecl] = &[
    NamespaceDecl {
        name: "on",
        members: Members::Declared(ON_MEMBERS),
        // `on_click=` was the pre-namespace spelling and it is gone: a retired spelling is deleted,
        // not deprecated, and the flat form was the only reason `is_flat_member` existed for this
        // namespace at all.
        legacy_flat: false,
    },
    NamespaceDecl {
        name: "text",
        members: Members::PropertyTable,
        // The one survivor, and only until its own pass: `text_text_shadow=` is the flat form of
        // `text:text_shadow`, and the row itself is due to become `glyph-shadow` (`clunky.md`).
        legacy_flat: true,
    },
];

impl NamespaceDecl {
    /// Whether this namespace owns `member`, kebab or snake spelling.
    fn owns(&self, member: &str) -> bool {
        match self.members {
            Members::Declared(members) => Namespace {
                name: self.name,
                members,
            }
            .owns(member),
            Members::PropertyTable => super::group::declares(&self.flattened(member)),
        }
    }

    /// The member flattened onto the namespace, whether or not this namespace owns it.
    fn flattened(&self, member: &str) -> String {
        flatten(self.name, member)
    }

    /// The members as the message fragment an error names them by.
    fn member_list(&self) -> String {
        match self.members {
            Members::Declared(members) => Namespace {
                name: self.name,
                members,
            }
            .member_list(),
            Members::PropertyTable => super::group::names_with_prefix(self.name)
                .iter()
                .map(|member| format!("`{member}`"))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

/// Whether a key carries a namespace: `on:click` is namespaced, `gap` is not.
pub fn is_namespaced(key: &str) -> bool {
    riode_grammar::namespace::split(key).is_some()
}

/// Whether a flat name is a declared namespace's member spelled flat: `on_click` is `on:click`.
///
/// The namespaced spelling is the one the convention teaches, but `on_click` is what every handler
/// written before the namespace says, and both reach the same setter. So the flat spelling stays
/// legal, and this is what keeps it recognised as the engine's own vocabulary rather than a named
/// prop nobody declared.
pub fn is_flat_member(key: &str) -> bool {
    NAMESPACES
        .iter()
        .filter(|declared| declared.legacy_flat)
        .any(|declared| {
            key.strip_prefix(&format!("{}_", declared.name))
                .is_some_and(|member| declared.owns(member))
        })
}

/// The namespaces that exist, as the message fragment an error names them by.
pub fn known_list() -> String {
    NAMESPACES
        .iter()
        .map(|namespace| format!("`{}`", namespace.name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The setter a namespaced key reaches: `on:pointer-down` → `on_pointer_down`.
///
/// The `Err` is a finished sentence about why the key reaches nothing — an unknown namespace, or a
/// member the namespace does not own — because a namespace nobody can enumerate from the call site
/// is a namespace whose typos are unexplained.
pub fn resolve(namespace: &str, member: &str) -> Result<String, String> {
    let Some(declared) = NAMESPACES
        .iter()
        .find(|candidate| candidate.name == namespace)
    else {
        return Err(format!(
            "`{namespace}:` is not a namespace this engine declares — it declares {}",
            known_list()
        ));
    };
    if !declared.owns(member) {
        return Err(format!(
            "`{namespace}:{member}` is not a member of the `{namespace}` namespace — it has {}",
            declared.member_list()
        ));
    }
    Ok(declared.flattened(member))
}

#[cfg(test)]
#[path = "namespace_tests.rs"]
mod tests;
