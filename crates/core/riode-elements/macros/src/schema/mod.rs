// Responsibility: Element attribute classification — the `<g>` property
// table, the size literal props, and the lookup fns the `view!` engine's
// name resolution reads. The vocabulary is this layer's own: no other macro
// crate consults it, and the namespaced half of a name is
// `schema::namespace`'s to answer.

mod group;
pub(super) mod namespace;
mod sizes;

pub(super) use namespace::{is_flat_member, is_namespaced, resolve};
pub(super) use group::{
    axis_property, conditional_group_property, flow_property, group_builtin,
    group_literal_property, text_literal_prop, viewport_property,
};
pub(super) use sizes::SizeProperty;

pub(super) fn size_property(name: &str) -> Option<SizeProperty> {
    SizeProperty::ALL
        .iter()
        .copied()
        .find(|property| property.name() == name)
}

/// Whether a property's value is a colour, and therefore whether its literal grammar is `color`.
///
/// The list is short because colour is: what it protects is the *integer* spelling, which never
/// reaches the grammar (`fill=0x101014` lowers to `Color::from(0x101014)` and works). An integer
/// above `0xFFFFFF` cannot mean what it looks like — `Color::from` reads 24 bits and forces
/// `a = 1.0` — so the macro refuses it and names the string form instead.
pub(super) fn color_property(name: &str) -> bool {
    let name = name.strip_prefix("text:").unwrap_or(name);
    matches!(
        name,
        "fill" | "color" | "text_color" | "caret_fill" | "selection_fill" | "tint"
    )
}

/// Whether a tag is one of the container tags: `<g>`, its long spelling, and the two flow
/// presets. Mirrors the engine's predicate; the property table owns its own vocabulary.
pub(super) fn is_group_tag(target: &str) -> bool {
    matches!(target, "g" | "group" | "col" | "row" | "scroll")
}

pub(super) fn removed_longhand(target: &str, name: &str) -> Option<&'static str> {
    let group = is_group_tag(target);
    let sized = group || matches!(target, "text" | "img" | "image" | "svg");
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
        "size" if target == "text" => Some("fs"),
        "weight" if target == "text" => Some("fw"),
        "line_height" if target == "text" => Some("lh"),
        _ => None,
    }
}
