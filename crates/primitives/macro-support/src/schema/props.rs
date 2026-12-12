// Responsibility: The container's property table — every name a container accepts, and what each one is.

//! Which properties a container has, and what each one is.
//!
//! This table is data: a name, three flags, a setter and whether the setter takes a value. It names
//! no type of either consumer, and it lives with the element macros because it *is* the element
//! vocabulary — `fill`, `drag`, `tab_index`, `<scroll>`'s `overscroll`. It used to sit in a crate of
//! its own below both halves, for one reason: the `view!` macro is a proc-macro crate, so a table
//! the macro and the elements must agree on cannot live in either. That reason is satisfied inside
//! this crate, which is already the plain-library half the two proc-macro crates share
//! (`roadmap/crate.md`, C3).
//!
//! Two consumers, one table:
//!
//! - the element proc-macro crates read it to decide whether an attribute is a builtin, whether it
//!   takes a string literal, whether it may be written conditionally, and what setter it lowers to;
//! - `riode-primitives` itself asks the same questions through [`super`], so a call-site macro or a
//!   third-party prop can ask "does `fill` take a grammar?" and get the macro's answer.
//!
//! The `text:` rows are flattened (`text_fs`, not `fs` under a namespace) because the container's
//! own text properties are attributes after the colon, and the namespace resolution is
//! [`super::namespace`]'s business, not this table's.


/// The element implements this property itself.
pub const BUILTIN: u8 = 1;
/// The property takes a string grammar.
pub const LITERAL: u8 = 2;
/// The property states how a container's children flow: it belongs to `<col>`/`<row>`.
pub const FLOW: u8 = 8;
/// The property selects the main axis. Refused as a static attribute on `<col>`/`<row>`, which
/// already state one; legal under a condition, where it overrides theirs.
pub const AXIS: u8 = 16;
/// The property belongs to a scroll viewport — it says *that* this box is one, and which way it
/// scrolls. `<scroll>` alone may state it; `scroll_offset_x`/`_y` are not in the category because
/// they are a paint translation (`-x`, `-y`) that the viewport's content wrapper uses, and any
/// box may use.
pub const VIEWPORT: u8 = 32;
/// The property's value is a *pair written as a tuple*, not a string literal: `span=(2, 1)`,
/// `at=(0, _)`. Its grammar reads tokens — the `_` is placement's, not Rust's — so the lowering
/// routes it through its grammar whatever shape the value has, and the flag exists so the table says
/// which names those are.
///
/// A pair is never `LITERAL`: that flag means "a string literal holds the whole meaning", and here
/// the meaning is in the parentheses.
pub const PAIR: u8 = 4;

/// The property's *plain* setter composes an arm: it reads the condition the builder carries
/// (`GroupElement::gated`), so `if @hovered { p=8 }` is `p(8)` under a gate.
///
/// This is the only question the lowering asks about a conditional write. There is no second flag
/// and no `_when` twin to call instead: a name that does not carry it cannot be written
/// conditionally at all, and the error says so.
pub const GATED: u8 = 64;

/// One row of the table.
#[derive(Clone, Copy, Debug)]
pub struct GroupProperty {
    /// The attribute's name, with `:` already flattened to `_`.
    pub name: &'static str,
    /// The category flags: `BUILTIN`, `LITERAL`, `GATED`, `FLOW`, `AXIS`, `VIEWPORT`.
    ///
    /// Read directly by `schema::inventory`, which renders the row rather than asking a question of
    /// it: the named questions below are what the lowering asks, and a flag read at a call site would
    /// be a rule without a name.
    pub(crate) flags: u8,
    /// The setter, when it is not the name.
    pub(crate) setter: Option<&'static str>,
    /// Whether the setter takes a value.
    pub(crate) takes_value: bool,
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
    property!("absolute", BUILTIN | LITERAL | GATED),
    property!("justify", BUILTIN | LITERAL | FLOW | GATED),
    property!("items", BUILTIN | LITERAL | FLOW | GATED),
    property!("place", BUILTIN | LITERAL | FLOW | GATED),
    // The per-item twin of `items`: one child's cross-axis alignment over the container's. It is
    // deliberately *not* `FLOW` — that flag means "belongs to `<row>`/`<col>`", and this one's whole
    // point is being written on an item, `<g>` included.
    property!("self_align", BUILTIN | LITERAL | GATED),
    // Its twin on the other axis, and the shorthand that writes both. Same reasoning: written on the
    // item, never on `<row>`/`<col>`, so none of the three carries `FLOW`.
    property!("self_justify", BUILTIN | LITERAL | GATED),
    property!("self_place", BUILTIN | LITERAL | GATED),
    // The six placement coordinates an absolutely positioned box states. Not `LITERAL`: their value
    // is a `Coord`, which is an expression (a reading of another box) and never a word. Not `GATED`:
    // a conditional arm would need the layout to re-read the prop, and a placement that arrived from
    // last frame's arm is worse than a placement that would not compile.
    property!("left", BUILTIN),
    property!("right", BUILTIN),
    property!("top", BUILTIN),
    property!("bottom", BUILTIN),
    property!("center_x", BUILTIN),
    property!("center_y", BUILTIN),
    // The region a placed box is kept inside. Like the coordinates, not `LITERAL` (its value is a
    // `Boundary`: the window or a handle) and not `GATED` (a region that changed under an arm would
    // move a box the pass already clamped).
    property!("within", BUILTIN),
    // A group name, resolved by the box's *parent*: `share-rows` on a `<col>`, `share-cols` on a
    // `<row>`. Not `FLOW`, for the same reason its siblings are not — it is written on the box whose
    // bands are shared, not on the container that shares them.
    property!("share_rows", BUILTIN),
    property!("share_cols", BUILTIN),
    // The two placement facts a box states about its parent's tracks, physically: `span=(2, 1)`
    // covers two columns and one row, `at=(0, _)` pins the column and lets placement choose the row.
    // Neither is `FLOW` — they are written on the item, `<g>` included — and neither is `GATED`: a
    // box's place in a grid is a coordinate, and a coordinate that could change under an arm would
    // make the reservation the placement does one frame stale.
    property!("span", BUILTIN | PAIR),
    property!("at", BUILTIN | PAIR),
    property!("anchor", BUILTIN | LITERAL | GATED),
    property!("cols", BUILTIN | LITERAL | FLOW | GATED),
    property!("rows", BUILTIN | LITERAL | FLOW | GATED),
    // The size of the tracks the list did *not* state. One track, not a list: the count is the one
    // the children make, so `auto-rows` takes the same tokens and refuses `|` and `repeat`.
    property!("auto_cols", BUILTIN | LITERAL | FLOW | GATED),
    property!("auto_rows", BUILTIN | LITERAL | FLOW | GATED),
    property!("content", BUILTIN | LITERAL | FLOW | GATED),
    property!("aspect_ratio", BUILTIN | LITERAL | GATED),
    property!("attach", BUILTIN),
    property!("bind_ref", BUILTIN),
    property!("blend", LITERAL),
    property!("clip", BUILTIN | LITERAL | GATED),
    property!("clip_x", BUILTIN | LITERAL | GATED),
    property!("clip_y", BUILTIN | LITERAL | GATED),
    property!("col", BUILTIN | AXIS | GATED, "col", false),
    property!("cursor", BUILTIN | LITERAL),
    property!("label", BUILTIN | LITERAL),
    property!("role", BUILTIN | LITERAL),
    property!("tab_index", BUILTIN | LITERAL),
    property!("display", BUILTIN | LITERAL),
    property!("drag", BUILTIN | LITERAL),
    property!("disabled", BUILTIN),
    property!("selected", BUILTIN),
    property!("fill", LITERAL),
    property!("wrap", BUILTIN | LITERAL | FLOW | GATED),
    // Where the next item goes: `sequential` (default) fills the cells in order, `masonry` drops each
    // item into the shortest lane. Placement, not sizing — the lanes are the same tracks either way.
    property!("pack", BUILTIN | LITERAL | FLOW | GATED),
    property!("gap", BUILTIN | LITERAL | FLOW | GATED),
    property!("gap_x", BUILTIN | LITERAL | FLOW | GATED),
    property!("gap_y", BUILTIN | LITERAL | FLOW | GATED),
    property!("hit_test", BUILTIN | LITERAL),
    property!("is_overlay", BUILTIN | LITERAL | GATED),
    property!("mask", LITERAL),
    property!("position", BUILTIN | LITERAL | GATED),
    property!("layer", BUILTIN | LITERAL),
    property!("isolate_children", BUILTIN | LITERAL | GATED),
    property!("key", BUILTIN),
    property!("layout_presence", BUILTIN | LITERAL),
    property!("m", BUILTIN | LITERAL | GATED),
    property!("mb", BUILTIN | LITERAL | GATED),
    property!("ml", BUILTIN | LITERAL | GATED),
    property!("mr", BUILTIN | LITERAL | GATED),
    property!("mt", BUILTIN | LITERAL | GATED),
    property!("mx", BUILTIN | LITERAL | GATED),
    property!("my", BUILTIN | LITERAL | GATED),
    // The `on:` namespace has no rows here: it is not a flat property with a namespaced spelling,
    // it is a namespace whose members `schema/namespace.rs` states once. A row per event would be
    // that list a second time, and the element path resolves `on:pointer-down` through the
    // namespace rather than through this table.
    property!("opacity", LITERAL),
    property!("filter", LITERAL),
    property!("outline", LITERAL),
    property!("overscroll", BUILTIN | LITERAL | VIEWPORT | GATED),
    property!("p", BUILTIN | LITERAL | GATED),
    property!("pb", BUILTIN | LITERAL | GATED),
    property!("pl", BUILTIN | LITERAL | GATED),
    property!("pr", BUILTIN | LITERAL | GATED),
    property!("pt", BUILTIN | LITERAL | GATED),
    property!("px", BUILTIN | LITERAL | GATED),
    property!("py", BUILTIN | LITERAL | GATED),
    property!("rounded", LITERAL),
    property!("row", BUILTIN | AXIS | GATED, "row", false),
    property!("axis", BUILTIN | LITERAL | VIEWPORT),
    property!("scroll_offset_x", BUILTIN | LITERAL | GATED),
    property!("scroll_offset_y", BUILTIN | LITERAL | GATED),
    property!("scrollable", BUILTIN | LITERAL | VIEWPORT | GATED),
    // The vocabularies a viewport states about itself: which bar it draws, where a snap settles, and
    // the machine behind both. `scrollbar` and `snap` are `LITERAL` so the word is parsed while
    // compiling; the rest are typed (`handle={h}`, `sticky={<g/>}`), so there is no word to parse.
    // All of them are `VIEWPORT`, so a box that does not scroll cannot state them.
    property!("scrollbar", BUILTIN | LITERAL | VIEWPORT),
    property!("snap", BUILTIN | LITERAL | VIEWPORT),
    property!("snap_offset", BUILTIN | VIEWPORT),
    property!("handle", BUILTIN | VIEWPORT),
    property!("offset", BUILTIN | VIEWPORT),
    property!("offsets", BUILTIN | VIEWPORT),
    property!("sticky", BUILTIN | VIEWPORT),
    property!("thumb_fill", BUILTIN | VIEWPORT),
    // The two opt-outs are flags: the presence is the statement, so the row takes no value.
    property!("no_keybinds", BUILTIN | VIEWPORT, "no_keybinds", false),
    property!("no_bounce", BUILTIN | VIEWPORT, "no_bounce", false),
    property!("shape", LITERAL),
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
    property!("transform", BUILTIN | LITERAL | GATED),
    property!("visible", BUILTIN | LITERAL | GATED),
    property!("x", BUILTIN | LITERAL | GATED),
    property!("y", BUILTIN | LITERAL | GATED),
    property!("z", BUILTIN | LITERAL | GATED),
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
/// Whether a leaf tag owns this name itself, in which case the shared paint vocabulary does not.
///
/// The four leaves borrow the container's paint props (`rounded`, `mask`, `shadow`, …) because a
/// layer carries the same bundle a node does — but each leaf also has words of its own, and a word it
/// owns wins. `stroke` is the one that proves it: on a `<vec>` it is the *path's* stroke, not a ring
/// around the box, so `<vec stroke="2 #ff0000">` must reach `VectorElement::stroke` and not the paint
/// prop that shares the name.
///
/// The list is the leaf builders' own setters (`image/mod.rs`, `vector.rs`, `svg.rs`), written once
/// here because the lowering is the only place that has to choose between the two.
pub fn leaf_owned(tag: &str, name: &str) -> bool {
    let own: &[&str] = match tag {
        "img" | "image" => &["src", "fit", "tint"],
        // `<svg>` rides the image leaf: same props, one build path.
        "svg" => &["src", "fit", "tint", "d"],
        "vec" => &["d", "path", "fill", "stroke", "dash"],
        _ => &[],
    };
    own.iter().any(|owned| *owned == underscorized(name))
}

pub fn builtin(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & BUILTIN != 0)
}

/// Whether the property takes a string grammar.
pub fn literal(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & LITERAL != 0)
}

/// Whether the property's value is a token pair: `span=(2, 1)`, `at=(0, _)`.
///
/// The one question the lowering asks before it looks for a string literal, because a pair is the
/// only attribute shape whose value is *not* a literal and still has a grammar.
pub fn pair(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & PAIR != 0)
}

/// Whether the property is a *painted slot*: a stage in a `LayerPaint`, named by a marker type
/// rather than implemented by the element.
///
/// The row is `LITERAL` without `BUILTIN`, and those are exactly the properties the element crate
/// does not implement itself — `fill`, `stroke`, `outline`, `shadow`, `mask`, `rounded`, `opacity`,
/// `filter`, `shape`, `squircle`. Each one's identity is a marker in `riode_primitives::props`, so a
/// lowerer can address it absolutely and the neutral core never learns the word.
///
/// What asks: a *component* tag has no element table of its own, so a painted slot written on it is
/// delivered to the component's root node as a `PaintArm` instead of being refused as an attribute
/// its props record does not hold.
pub fn painted(name: &str) -> bool {
    property(name).is_some_and(|property| {
        property.flags & LITERAL != 0 && property.flags & BUILTIN == 0
    })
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

/// Whether the property is a mode: a row that names a state rather than taking a value.
///
/// `<scroll no-keybinds>` and `<col>` are the same shape — the attribute is the whole statement, so
/// the lowering writes the setter with no argument. One question, asked of the table, so a new flag
/// needs no new arm anywhere.
pub fn mode_property(name: &str) -> bool { property(name).is_some_and(|row| !row.takes_value) }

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
        .filter(|property| property.flags & GATED != 0)
        .map(|property| Conditional {
            setter: property.setter.unwrap_or(property.name),
            takes_value: property.takes_value,
        })
}

/// Every name a conditional write may reach, in table order.
///
/// The list a probe counts against: a row marked `GATED` and a line in
/// `conditional_setters_probe.rs` are the two halves of the same fact, and this is how the *first*
/// half notices when the second fell behind.
pub fn gated_names() -> impl Iterator<Item = &'static str> {
    GROUP_PROPERTIES
        .iter()
        .filter(|property| property.flags & GATED != 0)
        .map(|property| property.name)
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
