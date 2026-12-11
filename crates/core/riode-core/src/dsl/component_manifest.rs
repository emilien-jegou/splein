// Responsibility: The argument manifest a component publishes for tools — name, type, default.

/// One argument a component's props surface takes, in the shape a tool reads it.
///
/// Every field is the author's own source text (via `stringify!`), not an interpretation: the macro
/// can say what was written, and deciding that `Option<T>` is optional or that an enum is a variant
/// dimension is the reader's job. That split is the point — the manifest cannot disagree with the
/// signature, because it is a rendering of it.
///
/// It exists for the inspector: a component's own arguments were the one part of a node's surface a
/// panel could not enumerate, while `@` state already could.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentArg {
    /// The argument's name as a *call site* writes it: kebab, so `max_lines` is `max-lines`.
    ///
    /// A panel lists properties, and a property is an attribute — the Rust spelling of the same word
    /// is where the value lands, not what an author types.
    pub name: &'static str,
    /// The declared type, as written — `"f32"`, `"Option<String>"`, `"*PositionProps"`.
    pub ty: &'static str,
    /// The default, as written (`"0.8"`, `"Default::default()"`), or `None` when required.
    pub default: Option<&'static str>,
    /// Whether this argument is the `children` slot.
    pub children: bool,
    /// Whether the call site's attributes gather into this argument (`#[prop(expand)]`).
    pub expand: bool,
    /// The grammar this argument's string form parses (`#[prop(grammar = …)]`), by module path.
    pub grammar: Option<&'static str>,
}

impl ComponentArg {
    /// Whether the argument has to be supplied — the one question a panel asks before it draws a
    /// default.
    pub fn is_required(&self) -> bool {
        self.default.is_none() && !self.children && !self.expand
    }
}

#[cfg(test)]
#[path = "component_manifest_tests.rs"]
mod component_manifest_tests;
