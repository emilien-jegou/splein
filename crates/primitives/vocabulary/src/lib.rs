// Responsibility: The DSL's declaration — the property, tag and namespace tables, the lookups over
// them, and the grammar each literal lowers through.

//! What the `view!` macros lower through, as data.
//!
//! A tag the `view!` macro does not find here is a tag that does not exist, so this crate is the
//! language's single declaration rather than a description of one. Three readers share it:
//!
//! - the element proc-macro crates ask whether an attribute is a builtin, whether it takes a string
//!   literal, whether it may be written conditionally, and what setter it lowers to;
//! - `riode-primitives` asks the same questions at its own call sites, so a third-party prop gets
//!   the macro's answer rather than a copy of it;
//! - `riode-lsp` completes and hovers from the tables, which is why this is a crate and not a module
//!   of one: a language server that read a *rendered* copy of the tables could suggest a spelling
//!   the macro refused, and the copy would rot between regenerations.
//!
//! That last reader is also the constraint. The tables name no type of either consumer and depend on
//! nothing but [`riode_grammar`]'s text layer, so an editor links this crate and a grammar and no
//! proc-macro machinery at all.

mod accepts;
mod group;
pub mod inventory;
pub mod props;
mod route;
pub mod sizes;
pub mod namespace;
pub mod tags;

pub use props::{
    axis, builtin, conditional, declares, extent, flow, gated_names, leaf_owned, literal,
    mode_property, names_with_prefix, pair, painted, text_literal, tuple, viewport, Conditional,
    Extent, GroupProperty, GROUP_PROPERTIES, AXIS, BUILTIN, FLOW, GATED, LITERAL, PAIR, TUPLE,
    VIEWPORT,
};
pub use props::{axis as axis_property, flow as flow_property, viewport as viewport_property};
pub use route::{group_grammar, text_grammar, words, Grammar};
pub use sizes::{size, Size};

pub use accepts::{accepts, Mismatch, Verdict};
pub use namespace::{is_namespaced, resolve};
pub use group::{conditional_group_property, group_builtin};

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

/// The attribute a retired longhand moved to, when `name` is one.
///
/// The one place a rename is spelled: the lookup a call site's error message reads, so the refusal
/// names the replacement instead of "unknown attribute".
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
        // `grow` stated a share beside the size that states it now: `w="fill" grow=2` and
        // `w="fill(2)"` were always the same layout (`engine::promote_flex_fit` existed to make them
        // so), and the weight belongs in the attribute the reader is already looking at.
        "grow" if group => Some("`w=\"fill(2)\"`"),
        // `shrink` had a factor where the model has a floor: how much overflow a box takes is
        // decided by how big it is, and the box that must not give way says so with a minimum.
        "shrink" if group => Some(
            "`min-w=`/`min-h=` (the box's own floor), or `w=\"clamp(240, fill, 480)\"`",
        ),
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
