// Responsibility: Element attribute classification — the lookups over the shared property table, the
// grammar each attribute's string literal lowers through, and the namespaced half of a name. The
// table and the grammar answer are `riode-elements-schema`'s, so a call-site macro can ask the same
// questions and a new grammar needs no edit here.

mod group;
pub mod namespace;

pub use namespace::{is_namespaced, resolve};
pub use group::{
    axis_property, conditional_group_property, flow_property, group_builtin, group_grammar,
    leaf_owned, painted, text_grammar, viewport_property, Grammar,
};

/// Whether a property's value is a colour, and therefore whether its literal grammar is `color`.
///
/// The list is short because colour is: what it protects is the *integer* spelling, which never
/// reaches the grammar (`fill=0x101014` lowers to `Color::from(0x101014)` and works). An integer
/// above `0xFFFFFF` cannot mean what it looks like — `Color::from` reads 24 bits and forces
/// `a = 1.0` — so the macro refuses it and names the string form instead.
pub fn color_property(name: &str) -> bool {
    let name = name.strip_prefix("text:").unwrap_or(name);
    matches!(
        name,
        "fill" | "color" | "text_color" | "caret_fill" | "selection_fill" | "tint"
    )
}

// The tag table is the schema's, like the property table beside it: whether a tag is a container, a
// leaf, the run, the portal or the viewport is a fact about the elements, and the lowering asks it
// rather than carrying its own list. A tag the table does not name is a component of the caller's.
pub use riode_elements_schema::tags;

/// The spelling an attribute should have been written in, when its name carries an underscore.
///
/// An attribute name is kebab: `tab-index` names `tab_index` and `pointer-down` names
/// `pointer_down`. Both separators resolve today, so a view may write the Rust name and get the same
/// prop — two spellings of one fact, and the lenient one is what a generator or a Rust-minded author
/// produces. The suggestion is the kebab word, and for a name whose head is a declared namespace it
/// is the namespaced spelling instead: `on_click` is not `on-click`, it is `on:click`.
pub fn kebab_spelling(key: &str) -> Option<String> {
    if let Some((namespace, member)) = key.split_once(':') {
        return member
            .contains('_')
            .then(|| format!("{namespace}:{}", member.replace('_', "-")));
    }
    key.contains('_').then(|| key.replace('_', "-"))
}

pub fn removed_longhand(target: &str, name: &str) -> Option<&'static str> {
    let group = tags::group_tag(target);
    let sized = tags::sized_tag(target);
    match name {
        "width" if sized => Some("w"),
        "height" if sized => Some("h"),
        "direction" if group => Some("col or row"),
        // The viewport is a tag now, and the tag states its axis.
        "scroll" if group => Some("`axis=` on `<scroll>`"),
        "alignment" if group => Some("items"),
        // T2.1 replaced the one-enum `align` with `place`, and the container's own text
        // alignment is `text:align`: the bare name means nothing on a container now.
        "align" if group => Some("place"),
        "align_h" if group => Some("justify"),
        "align_v" if group => Some("items"),
        "distribution" if group => Some("justify"),
        "margin" if group => Some("m"),
        "padding" if group => Some("p"),
        "z_index" if group => Some("z"),
        // A container's type lives behind the `text:` namespace, so the bare text spellings
        // are refused here rather than silently becoming a paint prop.
        "s" if group => Some("text:fs"),
        "weight" if group => Some("text:fw"),
        "color" if group => Some("text:color"),
        // The glyph shadow dropped its doubled word: the row is `glyph_shadow`, so the leaf writes
        // `glyph-shadow=` and a container writes `text:glyph-shadow=`.
        "text_shadow" | "text-shadow" if target == "text" => Some("glyph-shadow"),
        "text:text_shadow" | "text:text-shadow" if group => Some("text:glyph-shadow"),
        "size" if target == "text" => Some("fs"),
        "weight" if target == "text" => Some("fw"),
        "line_height" if target == "text" => Some("lh"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "spelling_tests.rs"]
mod spelling_tests;
