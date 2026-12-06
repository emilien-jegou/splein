// Responsibility: Namespaced attribute names — the `namespace:member` split, and the words a
// namespace owns.

//! A view attribute may carry one namespace, written before a colon: `on:pointer-down`,
//! `text:fs`. That name is not a string to be spliced — it is a **key into a namespace**, and the
//! namespace owns the list of members it accepts.
//!
//! The vocabulary lives here, not in a macro crate, because both consumers need the same rule: the
//! element path (`riode-elements-macros`) resolves `on:pointer-down` to the setter the element call
//! reaches, and the component path (`riode-macros`) resolves `on:pointer-down` to the member token a
//! component's own dispatcher matches. Two spellings of "kebab and snake are one name" would be two
//! authorities, and the whole point of the namespace is that there is one resolution point.
//!
//! What this module deliberately does **not** hold is which namespaces exist. `on` belongs to the
//! element vocabulary and `text` to the property table, and a component's namespace belongs to its
//! own `#[props(default_namespace = "…")]` record. This is the rule they share, not their inventory.

/// The colon that separates a namespace from its member.
pub const SEPARATOR: char = ':';

/// One namespace an attribute name can carry: the word before the colon, and the members it accepts
/// after it.
#[derive(Clone, Copy, Debug)]
pub struct Namespace {
    /// The word written before the colon, as a view spells it (`on`).
    pub name: &'static str,
    /// The members it accepts, as written after the colon — kebab or snake, one name each.
    pub members: &'static [&'static str],
}

impl Namespace {
    /// The members as a message fragment, for the error that names them: `` `click`, `drag-start` ``.
    ///
    /// A namespace nobody can enumerate from the call site is a namespace whose typos are
    /// unexplained, so the member list is part of the error rather than a page away from it.
    #[must_use]
    pub fn member_list(&self) -> String {
        self.members
            .iter()
            .map(|member| format!("`{member}`"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Whether this namespace owns `member`, kebab or snake spelling.
    #[must_use]
    pub fn owns(&self, member: &str) -> bool {
        let member = normalize(member);
        self.members
            .iter()
            .any(|candidate| normalize(candidate) == member)
    }

    /// `pointer-down` → `on_pointer_down`, when the namespace owns the member.
    ///
    /// The result is the setter the element's call reaches: one namespace word, one member word,
    /// both as Rust names. `None` means the member is not this namespace's business — the caller
    /// decides whether that is a typo or a name it should hand on.
    #[must_use]
    pub fn resolve(&self, member: &str) -> Option<String> {
        self.owns(member).then(|| self.flattened(member))
    }

    /// The member flattened onto the namespace, whether or not the namespace owns it.
    #[must_use]
    pub fn flattened(&self, member: &str) -> String {
        flatten(self.name, member)
    }
}

/// The one normalization a member gets: kebab and snake are the same name.
///
/// A member is a *value*'s spelling, not a Rust name — the vocabulary it belongs to (ARIA, CSS, DOM
/// events) is hyphenated, and the setter it reaches is a Rust method, so the two must agree without
/// the author having to know which one the call site wants.
#[must_use]
pub fn normalize(member: &str) -> String {
    member.replace('-', "_")
}

/// The member flattened onto `namespace`, whether or not the namespace owns it: `on_pointer_down`.
///
/// The element path needs a name to hand the property lookup even when the member is unknown — the
/// lookup knows the element it was written on, which is where the typo should be reported.
#[must_use]
pub fn flatten(namespace: &str, member: &str) -> String {
    format!("{namespace}_{}", normalize(member))
}

/// Split an attribute key at its one colon: `on:pointer-down` → `("on", "pointer-down")`.
///
/// `None` is a plain attribute (`gap`, `bind-ref`). A key with more than one colon keeps the split
/// at the first, so `a:b:c` is the namespace `a` and the member `b:c` — one namespace per
/// attribute, and the rest is the member's own spelling to reject.
#[must_use]
pub fn split(key: &str) -> Option<(&str, &str)> {
    key.split_once(SEPARATOR)
        .filter(|(namespace, member)| !namespace.is_empty() && !member.is_empty())
}

#[cfg(test)]
#[path = "namespace_tests.rs"]
mod tests;
