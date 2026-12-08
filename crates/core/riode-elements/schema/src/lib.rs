// Responsibility: The `<g>` property table — every name a container accepts, its category flags and
// its setter — as the one copy the proc macro and the element crate both read.

//! Which properties a container has, and what each one is.
//!
//! This table is data: a name, three flags, a setter and whether the setter takes a value. It names
//! no type of either consumer, which is why it can live in its own crate — and it has to, because
//! the `view!` macro is a proc-macro crate and a proc-macro crate cannot be a dependency of the
//! runtime crate that would otherwise own its own property table.
//!
//! Two consumers, one table:
//!
//! - `riode-elements-macros` reads it to decide whether an attribute is a builtin, whether it takes
//!   a string literal, whether it may be written conditionally, and what setter it lowers to.
//! - `riode-elements` and anything else that has to answer the same questions can read it too —
//!   which is the point. Before this crate existed the table was private to the macro crate, so a
//!   call-site macro or a third-party prop had no way to ask "does `fill` take a grammar?", and the
//!   answer had to be copied.
//!
//! The `text:` rows are flattened (`text_fs`, not `fs` under a namespace) because the container's
//! own text properties are attributes after the colon, and the namespace resolution is
//! `riode-grammar::namespace`'s business, not this table's.

mod route;
mod sizes;

pub use route::{group_grammar, text_grammar, Grammar};
pub use sizes::{size, Size};

/// The element implements this property itself.
pub const BUILTIN: u8 = 1;
/// The property takes a string grammar.
pub const LITERAL: u8 = 2;
/// The property may be written conditionally (`x_when`).
pub const CONDITIONAL: u8 = 4;
/// The property states how a container's children flow: it belongs to `<col>`/`<row>`.
/// The property states how a container's children flow.
pub const FLOW: u8 = 8;
/// The property selects the main axis. Refused as a static attribute on `<g>`; a *conditional*
/// one stays legal, because a viewport may genuinely pick its axis from a signal at runtime.
/// The property selects the main axis.
pub const AXIS: u8 = 16;
/// The property belongs to a scroll viewport — it says *that* this box is one, and which way it
/// scrolls. `<scroll>` alone may state it; `scroll_offset_x`/`_y` are not in the category because
/// they are a paint translation (`-x`, `-y`) that the viewport's content wrapper uses, and any
/// box may use.
/// The property belongs to a scroll viewport.
pub const VIEWPORT: u8 = 32;
/// The property's *plain* setter already composes an arm: it reads the condition the builder carries
/// (`GroupElement::gated`), so `if @hovered { p=8 }` is `p(8)` under a gate rather than a `p_when`
/// twin. The flag is the migration marker — a name carrying it has no `_when` setter at all.
pub const GATED: u8 = 64;

/// One row of the table.
#[derive(Clone, Copy, Debug)]
pub struct GroupProperty {
    /// The attribute's name, with `:` already flattened to `_`.
    pub name: &'static str,
    /// The category flags: `BUILTIN`, `LITERAL`, `CONDITIONAL`, `FLOW`, `AXIS`, `VIEWPORT`.
    flags: u8,
    /// The setter, when it is not the name.
    setter: Option<&'static str>,
    /// Whether the setter takes a value.
    takes_value: bool,
}

macro_rules! property {
    ($name:literal, $flags:expr) => {
        GroupProperty {
            name: $name,
            flags: $flags,
            setter: None,
            takes_value: true,
        }
    };
    ($name:literal, $flags:expr, $setter:literal, $takes_value:expr) => {
        GroupProperty {
            name: $name,
            flags: $flags,
            setter: Some($setter),
            takes_value: $takes_value,
        }
    };
}

pub const GROUP_PROPERTIES: &[GroupProperty] = &[
    property!("absolute", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("justify", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("items", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("place", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("anchor", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("cols", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("content", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("aspect_ratio", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("attach", BUILTIN),
    property!("bind_ref", BUILTIN),
    property!("blend", LITERAL),
    property!("clip", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("clip_x", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("clip_y", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("col", BUILTIN | CONDITIONAL | AXIS | GATED, "col", false),
    property!("cursor", BUILTIN | LITERAL),
    property!("label", BUILTIN | LITERAL),
    property!("role", BUILTIN | LITERAL),
    property!("tab_index", BUILTIN | LITERAL),
    property!("display", BUILTIN | LITERAL),
    property!("drag", BUILTIN | LITERAL),
    property!("disabled", BUILTIN),
    property!("selected", BUILTIN),
    property!("fill", LITERAL),
    property!("flow_wrap", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("gap", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("gap_x", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("gap_y", BUILTIN | LITERAL | CONDITIONAL | FLOW | GATED),
    property!("hit_test", BUILTIN | LITERAL),
    property!("is_overlay", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("mask", LITERAL),
    property!("position", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("layer", BUILTIN | LITERAL),
    property!("isolate_children", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("key", BUILTIN),
    property!("layout_presence", BUILTIN | LITERAL),
    property!("m", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("mb", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("ml", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("mr", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("mt", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("mx", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("my", BUILTIN | LITERAL | CONDITIONAL | GATED),
    // The `on:` namespace has no rows here: it is not a flat property with a namespaced spelling,
    // it is a namespace whose members `schema/namespace.rs` states once. A row per event would be
    // that list a second time, and the element path resolves `on:pointer-down` through the
    // namespace rather than through this table.
    property!("opacity", LITERAL),
    property!("filter", LITERAL),
    property!("outline", LITERAL),
    property!("overscroll", BUILTIN | LITERAL | CONDITIONAL | VIEWPORT | GATED),
    property!("p", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("pb", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("pl", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("pr", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("pt", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("px", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("py", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("rounded", LITERAL),
    property!("row", BUILTIN | CONDITIONAL | AXIS | GATED, "row", false),
    property!("axis", BUILTIN | LITERAL | VIEWPORT),
    property!("scroll_offset_x", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("scroll_offset_y", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("scrollable", BUILTIN | LITERAL | CONDITIONAL | VIEWPORT | GATED),
    property!("shape", BUILTIN | LITERAL),
    property!("shadow", LITERAL),
    property!("stroke", LITERAL),
    property!("squircle", LITERAL),
    property!("transition", BUILTIN),
    property!("exit", BUILTIN),
    property!("layout_id", BUILTIN),
    property!("layout_motion", BUILTIN | LITERAL),
    property!("enter", BUILTIN | LITERAL),
    property!("from", BUILTIN | LITERAL),
    property!("timeline", BUILTIN | LITERAL),
    property!("transform", BUILTIN | CONDITIONAL | LITERAL | GATED),
    property!("visible", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("x", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("y", BUILTIN | LITERAL | CONDITIONAL | GATED),
    property!("z", BUILTIN | LITERAL | CONDITIONAL | GATED),
    // The `text:` namespace: the typography a container's own runs are built from. One entry
    // per attribute after the colon, so `<g text:fs=14>` lowers to `.text_fs(14)`.
    property!("text_align", BUILTIN | LITERAL),
    property!("text_blend", BUILTIN),
    property!("text_caret_fill", BUILTIN | LITERAL),
    property!("text_caret_theme", BUILTIN),
    property!("text_color", BUILTIN | LITERAL),
    property!("text_decoration", BUILTIN | LITERAL),
    property!("text_editable", BUILTIN | LITERAL),
    property!("text_features", BUILTIN | LITERAL),
    property!("text_font_family", BUILTIN | LITERAL),
    property!("text_fs", BUILTIN | LITERAL),
    property!("text_fw", BUILTIN | LITERAL),
    property!("text_glyph_shadow", BUILTIN | LITERAL),
    property!("text_inline", BUILTIN),
    property!("text_italic", BUILTIN | LITERAL),
    property!("text_lh", BUILTIN | LITERAL),
    property!("text_ls", BUILTIN | LITERAL),
    property!("text_mask", BUILTIN | LITERAL),
    property!("text_max_chars", BUILTIN | LITERAL),
    property!("text_max_lines", BUILTIN | LITERAL),
    property!("text_on_input", BUILTIN),
    property!("text_overflow", BUILTIN | LITERAL),
    property!("text_selectable", BUILTIN | LITERAL),
    property!("text_selection_fill", BUILTIN | LITERAL),
    property!("text_single_line", BUILTIN | LITERAL),
    property!("text_split", BUILTIN | LITERAL),
    property!("text_variations", BUILTIN | LITERAL),
    property!("text_wrap", BUILTIN | LITERAL),
    // The leaf's own attribute (the container reaches the same grammar as `text:glyph-shadow`).
    property!("glyph_shadow", BUILTIN | LITERAL),
];

/// Whether the property table carries a row with exactly this name.
///
/// This is the membership oracle for a namespace derived from the table (`text`): its members are
/// the rows with its prefix, so asking whether a row exists is asking whether the namespace owns the
/// member — one list, read two ways.
pub fn declares(name: &str) -> bool {
    property(name).is_some()
}

/// The members of a table-derived namespace: every row's name after `{namespace}_`.
pub fn names_with_prefix(namespace: &str) -> Vec<&'static str> {
    let prefix = format!("{namespace}_");
    GROUP_PROPERTIES
        .iter()
        .filter_map(|property| property.name.strip_prefix(&prefix))
        .collect()
}

/// Whether the property is one the element implements itself, so an attribute is lowered rather
/// than passed to a generic setter.
pub fn builtin(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & BUILTIN != 0)
}

/// Whether the property takes a string grammar.
pub fn literal(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & LITERAL != 0)
}

/// Whether the property states how a container's children flow.
///
/// The vocabulary belongs to the tags that name an axis: `<col>`/`<row>`. A `<g>` is a content
/// box, so `<g gap=8>` is refused rather than quietly laying its children out in a row.
pub fn flow(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & FLOW != 0)
}

/// Whether the property belongs to a scroll viewport, so `<scroll>` alone may state it.
///
/// A viewport is a mode with machinery behind it — a clip, a preload band, a damage rule, an
/// offset signal, a rubber band — so it is a tag. Stating its vocabulary on a box that does not
/// scroll is the bug `<scroll>` exists to refuse.
pub fn viewport(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & VIEWPORT != 0)
}

/// Whether the property names the main axis (`col`/`row`).
pub fn axis(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & AXIS != 0)
}

/// The setter a conditional write lowers to, when the property may be written conditionally.
///
/// `takes_value` is separate because two of these rows (`col`, `row`) name a mode rather than take
/// an argument, and a `x_when` on one would hand the setter a value it does not want.
pub fn conditional(name: &str) -> Option<Conditional> {
    property(name)
        .filter(|property| property.flags & CONDITIONAL != 0)
        .map(|property| Conditional {
            setter: property.setter.unwrap_or(property.name),
            takes_value: property.takes_value,
            gate: property.flags & GATED != 0,
        })
}

/// Whether a `text:` attribute carries a string grammar, so `text:color="#fff"` parses through
/// the text element's own parser instead of handing the container a bare `&str`.
///
/// The names are the text element's property paths verbatim: one grammar, two tags.
pub fn text_literal(name: &str) -> bool {
    matches!(
        underscorized(name).as_ref(),
        "align"
            | "blend"
            | "caret_fill"
            | "color"
            | "decoration"
            | "editable"
            | "features"
            | "font_family"
            | "fs"
            | "fw"
            | "italic"
            | "lh"
            | "ls"
            | "max_chars"
            | "max_lines"
            | "mask"
            | "overflow"
            | "selectable"
            | "selection_fill"
            | "single_line"
            | "split"
            | "glyph_shadow"
            | "variations"
            | "wrap"
    )
}

/// The setter a conditional write lowers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conditional {
    /// The setter's method name.
    pub setter: &'static str,
    /// Whether the setter takes the value, rather than naming a mode.
    pub takes_value: bool,
    /// Whether the setter composes the arm itself (`GroupElement::gated`), so the lowering calls it
    /// plainly, or whether the name still holds a `_when` twin the lowering must call instead.
    pub gate: bool,
}

fn property(name: &str) -> Option<&'static GroupProperty> {
    GROUP_PROPERTIES
        .iter()
        .find(|property| property.name == underscorized(name))
}

/// The row name a spelling asks for: an attribute is kebab (`max-lines`), a row is a Rust name
/// (`max_lines`).
///
/// The normalization lives here, at the one lookup, rather than at each of the fifteen questions
/// built on it. It used to live at the call site — `prop_value` asked `text_grammar` twice, once
/// with the spelling and once with the method — and every question that forgot was a spelling that
/// silently stopped resolving the moment an attribute turned kebab.
fn underscorized(name: &str) -> std::borrow::Cow<'_, str> {
    if name.contains('-') {
        std::borrow::Cow::Owned(name.replace('-', "_"))
    } else {
        std::borrow::Cow::Borrowed(name)
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
