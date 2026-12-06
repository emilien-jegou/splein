// Responsibility: The `<g>` property table — names, flags, and the conditional-setter lookup.

const BUILTIN: u8 = 1;
const LITERAL: u8 = 2;
const CONDITIONAL: u8 = 4;
/// The property states how a container's children flow: it belongs to `<col>`/`<row>`.
const FLOW: u8 = 8;
/// The property selects the main axis. Refused as a static attribute on `<g>`; a *conditional*
/// one stays legal, because a viewport may genuinely pick its axis from a signal at runtime.
const AXIS: u8 = 16;
/// The property belongs to a scroll viewport — it says *that* this box is one, and which way it
/// scrolls. `<scroll>` alone may state it; `scroll_offset_x`/`_y` are not in the category because
/// they are a paint translation (`-x`, `-y`) that the viewport's content wrapper uses, and any
/// box may use.
const VIEWPORT: u8 = 32;

#[derive(Clone, Copy, Debug)]
pub(super) struct GroupProperty {
    pub name: &'static str,
    flags: u8,
    setter: Option<&'static str>,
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

pub(super) const GROUP_PROPERTIES: &[GroupProperty] = &[
    property!("absolute", BUILTIN | LITERAL | CONDITIONAL),
    property!("after_children", BUILTIN | LITERAL),
    property!("justify", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("items", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("place", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("anchor", BUILTIN | LITERAL | CONDITIONAL),
    property!("cols", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("content", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("aspect_ratio", BUILTIN | LITERAL | CONDITIONAL),
    property!("attach", BUILTIN),
    property!("bind_ref", BUILTIN),
    property!("blend", LITERAL),
    property!("clip", BUILTIN | LITERAL | CONDITIONAL),
    property!("clip_x", BUILTIN | LITERAL),
    property!("clip_y", BUILTIN | LITERAL),
    property!("col", BUILTIN | CONDITIONAL | AXIS, "col", false),
    property!("composite", BUILTIN | LITERAL),
    property!("cursor", BUILTIN | LITERAL),
    property!("label", BUILTIN | LITERAL),
    property!("role", BUILTIN | LITERAL),
    property!("tab_index", BUILTIN | LITERAL),
    property!("display", BUILTIN | LITERAL),
    property!("drag", BUILTIN | LITERAL),
    property!("disabled", BUILTIN),
    property!("selected", BUILTIN),
    property!("fill", LITERAL),
    property!("flow_wrap", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("gap", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("gap_x", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("gap_y", BUILTIN | LITERAL | CONDITIONAL | FLOW),
    property!("hit_test", BUILTIN | LITERAL),
    property!("is_overlay", BUILTIN | LITERAL | CONDITIONAL),
    property!("mask", LITERAL),
    property!("position", BUILTIN | LITERAL | CONDITIONAL),
    property!("layer", BUILTIN | LITERAL),
    property!("isolate_children", BUILTIN | LITERAL | CONDITIONAL),
    property!("key", BUILTIN),
    property!("layout_presence", BUILTIN | LITERAL),
    property!("m", BUILTIN | LITERAL | CONDITIONAL),
    property!("mb", BUILTIN | LITERAL | CONDITIONAL),
    property!("ml", BUILTIN | LITERAL | CONDITIONAL),
    property!("mr", BUILTIN | LITERAL | CONDITIONAL),
    property!("mt", BUILTIN | LITERAL | CONDITIONAL),
    property!("mx", BUILTIN | LITERAL | CONDITIONAL),
    property!("my", BUILTIN | LITERAL | CONDITIONAL),
    // The `on:` namespace has no rows here: it is not a flat property with a namespaced spelling,
    // it is a namespace whose members `schema/namespace.rs` states once. A row per event would be
    // that list a second time, and the element path resolves `on:pointer-down` through the
    // namespace rather than through this table.
    property!("opacity", LITERAL),
    property!("filter", LITERAL),
    property!("outline", LITERAL),
    property!("overscroll", BUILTIN | LITERAL | CONDITIONAL | VIEWPORT),
    property!("p", BUILTIN | LITERAL | CONDITIONAL),
    property!("pb", BUILTIN | LITERAL | CONDITIONAL),
    property!("pl", BUILTIN | LITERAL | CONDITIONAL),
    property!("pr", BUILTIN | LITERAL | CONDITIONAL),
    property!("pt", BUILTIN | LITERAL | CONDITIONAL),
    property!("px", BUILTIN | LITERAL | CONDITIONAL),
    property!("py", BUILTIN | LITERAL | CONDITIONAL),
    property!("rounded", LITERAL),
    property!("row", BUILTIN | CONDITIONAL | AXIS, "row", false),
    property!("axis", BUILTIN | LITERAL | VIEWPORT),
    property!("scroll_offset_x", BUILTIN | LITERAL | CONDITIONAL),
    property!("scroll_offset_y", BUILTIN | LITERAL | CONDITIONAL),
    property!("scrollable", BUILTIN | LITERAL | CONDITIONAL | VIEWPORT),
    property!("shape", BUILTIN | LITERAL),
    property!("shadow", LITERAL),
    property!("stroke", LITERAL),
    property!("squircle", LITERAL),
    property!("surface", BUILTIN | LITERAL),
    property!("surface_opt", BUILTIN),
    property!("transition", BUILTIN),
    property!("exit", BUILTIN),
    property!("layout_id", BUILTIN),
    property!("layout_motion", BUILTIN | LITERAL),
    property!("enter", BUILTIN | LITERAL),
    property!("from", BUILTIN | LITERAL),
    property!("timeline", BUILTIN | LITERAL),
    property!("transform", BUILTIN | CONDITIONAL | LITERAL),
    property!("underlay", BUILTIN | LITERAL),
    property!("visible", BUILTIN | LITERAL | CONDITIONAL),
    property!("x", BUILTIN | LITERAL | CONDITIONAL),
    property!("y", BUILTIN | LITERAL | CONDITIONAL),
    property!("z", BUILTIN | LITERAL | CONDITIONAL),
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
    property!("text_text_shadow", BUILTIN | LITERAL),
    property!("text_variations", BUILTIN | LITERAL),
    property!("text_wrap", BUILTIN | LITERAL),
];

/// Whether a `text:` attribute carries a string grammar, so `text:color="#fff"` parses through
/// the text element's own parser instead of handing the container a bare `&str`.
///
/// The names are the text element's property paths verbatim: one grammar, two tags.
pub(crate) fn text_literal_prop(name: &str) -> bool {
    matches!(
        name,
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
            | "text_shadow"
            | "variations"
            | "wrap"
    )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ConditionalGroupProperty {
    pub setter: &'static str,
    pub takes_value: bool,
}

fn property(name: &str) -> Option<&'static GroupProperty> {
    GROUP_PROPERTIES
        .iter()
        .find(|property| property.name == name)
}

/// Whether the property table carries a row with exactly this name.
///
/// This is the membership oracle for a namespace derived from the table (`text`): its members are
/// the rows with its prefix, so asking whether a row exists is asking whether the namespace owns the
/// member — one list, read two ways.
pub(crate) fn declares(name: &str) -> bool {
    property(name).is_some()
}

/// The members of a table-derived namespace: every row's name after `{namespace}_`.
pub(crate) fn names_with_prefix(namespace: &str) -> Vec<&'static str> {
    let prefix = format!("{namespace}_");
    GROUP_PROPERTIES
        .iter()
        .filter_map(|property| property.name.strip_prefix(&prefix))
        .collect()
}

pub(crate) fn group_builtin(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & BUILTIN != 0)
        || super::size_property(name).is_some()
}

/// Whether the property states how a container's children flow.
///
/// The vocabulary belongs to the tags that name an axis: `<col>`/`<row>`. A `<g>` is a content
/// box, so `<g gap=8>` is refused rather than quietly laying its children out in a row.
pub(crate) fn flow_property(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & FLOW != 0)
}

/// Whether the property belongs to a scroll viewport, so `<scroll>` alone may state it.
///
/// A viewport is a mode with machinery behind it — a clip, a preload band, a damage rule, an
/// offset signal, a rubber band — so it is a tag. Stating its vocabulary on a box that does not
/// scroll is the bug `<scroll>` exists to refuse.
pub(crate) fn viewport_property(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & VIEWPORT != 0)
}

/// Whether the property names the main axis (`col`/`row`).
pub(crate) fn axis_property(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & AXIS != 0)
}

pub(crate) fn group_literal_property(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & LITERAL != 0)
        || super::size_property(name).is_some()
}

pub(crate) fn conditional_group_property(name: &str) -> Option<ConditionalGroupProperty> {
    if let Some(property) = property(name).filter(|property| property.flags & CONDITIONAL != 0) {
        return Some(ConditionalGroupProperty {
            setter: property.setter.unwrap_or(property.name),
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
