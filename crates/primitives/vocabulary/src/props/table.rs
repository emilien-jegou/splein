// Responsibility: The container's property table itself — the category flags, the row shape, and every row.

//! Which properties a container has, and what each one is.
//!
//! This table is data: a name, three flags, a setter and whether the setter takes a value. It names
//! no type of either consumer, because it *is* the element vocabulary — `fill`, `drag`, `tab_index`,
//! `<scroll>`'s `overscroll` — and a table both a macro and an editor read cannot name a type of
//! either.
//!
//! Three consumers, one table:
//!
//! - the element proc-macro crates read it to decide whether an attribute is a builtin, whether it
//!   takes a string literal, whether it may be written conditionally, and what setter it lowers to;
//! - `riode-primitives` itself asks the same questions through [`crate`], so a call-site macro or a
//!   third-party prop can ask "does `fill` take a grammar?" and get the macro's answer;
//! - the language server completes from it, which is why the table is a crate of its own rather
//!   than a module of the macros' support library.
//!
//! The `text:` rows are flattened (`text_fs`, not `fs` under a namespace) because the container's
//! own text properties are attributes after the colon, and the namespace resolution is
//! [`super::namespace`]'s business, not this table's.


use super::extent::Extent;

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

/// The property takes a *tuple* spelling as well as its string one: `p=(8, 16)`, `m=(8, 16, _, 36)`,
/// `gap=(8, 16)`.
///
/// Two spellings, one grammar — the tuple reaches the same parser the string does, and `_` is why the
/// value cannot be an ordinary Rust expression: it is a word, not `Expr::Infer`.
pub const TUPLE: u8 = 128;

/// One row of the table.
#[derive(Clone, Copy, Debug)]
pub struct GroupProperty {
    /// The attribute's name, with `:` already flattened to `_`.
    pub name: &'static str,
    /// What the property's number measures: a distance, a painted length, an allocation, or nothing.
    ///
    /// A separate field rather than a flag, because it is a different *axis* from the flags above:
    /// those say who implements the property and how it is written, this says what its value is. A
    /// `u8` of flags is also full — `TUPLE` is the last bit.
    pub extent: Extent,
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

// Three spellings, and the extent is the only one a row may leave out: a row that measures nothing
// is the common case, and writing `NotAMeasurement` two hundred times would bury the rows that do.
macro_rules! property {
    ($name:literal, $flags:expr) => {
        property!($name, $flags, NotAMeasurement)
    };
    ($name:literal, $flags:expr, $extent:ident) => {
        GroupProperty {
            name: $name,
            flags: $flags,
            extent: Extent::$extent,
            setter: None,
            takes_value: true,
        }
    };
    ($name:literal, $flags:expr, $setter:literal, $takes_value:expr) => {
        property!($name, $flags, NotAMeasurement, $setter, $takes_value)
    };
    ($name:literal, $flags:expr, $extent:ident, $setter:literal, $takes_value:expr) => {
        GroupProperty {
            name: $name,
            flags: $flags,
            extent: Extent::$extent,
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
    property!("left", BUILTIN, Distance),
    property!("right", BUILTIN, Distance),
    property!("top", BUILTIN, Distance),
    property!("bottom", BUILTIN, Distance),
    property!("center_x", BUILTIN, Distance),
    property!("center_y", BUILTIN, Distance),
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
    property!("cols", BUILTIN | LITERAL | FLOW | GATED, Allocation),
    property!("rows", BUILTIN | LITERAL | FLOW | GATED, Allocation),
    // The size of the tracks the list did *not* state. One track, not a list: the count is the one
    // the children make, so `auto-rows` takes the same tokens and refuses `|` and `repeat`.
    property!("auto_cols", BUILTIN | LITERAL | FLOW | GATED, Allocation),
    property!("auto_rows", BUILTIN | LITERAL | FLOW | GATED, Allocation),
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
    // An arrangement the app owns, which replaces the flow on this box: the children's measured sizes
    // in, one rect each out. Not `FLOW`: it is legal on a plain `<g>`, which is exactly where a canvas
    // or a radial menu lives, and it is the *alternative* to every flow row.
    property!("arrange", BUILTIN),
    property!("gap", BUILTIN | LITERAL | FLOW | GATED | TUPLE, Distance),
    property!("gap_x", BUILTIN | LITERAL | FLOW | GATED, Distance),
    property!("gap_y", BUILTIN | LITERAL | FLOW | GATED, Distance),
    // When this box's click fires: `auto` (the default, derived from whether the press chain can
    // take the press back), `up` (the release) or `down` (the press). A pointer policy rather than a
    // handler, so it sits beside `hit_test` — both are how the box answers the pointer, both outlive
    // the closures reconciliation swaps.
    property!("activate", BUILTIN | LITERAL),
    property!("hit_test", BUILTIN | LITERAL),
    property!("is_overlay", BUILTIN | LITERAL | GATED),
    property!("mask", LITERAL),
    property!("position", BUILTIN | LITERAL | GATED),
    property!("layer", BUILTIN | LITERAL),
    property!("isolate_children", BUILTIN | LITERAL | GATED),
    property!("key", BUILTIN),
    property!("layout_presence", BUILTIN | LITERAL),
    property!("m", BUILTIN | LITERAL | GATED | TUPLE, Distance),
    property!("mb", BUILTIN | LITERAL | GATED, Distance),
    property!("ml", BUILTIN | LITERAL | GATED, Distance),
    property!("mr", BUILTIN | LITERAL | GATED, Distance),
    property!("mt", BUILTIN | LITERAL | GATED, Distance),
    property!("mx", BUILTIN | LITERAL | GATED, Distance),
    property!("my", BUILTIN | LITERAL | GATED, Distance),
    // A floor and a ceiling on a size: allocation, so a written length there needs no unit and
    // `min-w="120pt"` is the same bound as `min-w=120`. They are rows now rather than only setters,
    // because a bound with no row is a name the grammar cannot reach — which is why the eight `f32`
    // props disagreed with `gap` about `pt` for as long as they did.
    property!("max_h", BUILTIN | LITERAL, Allocation),
    property!("max_w", BUILTIN | LITERAL, Allocation),
    property!("min_h", BUILTIN | LITERAL, Allocation),
    property!("min_w", BUILTIN | LITERAL, Allocation),
    // The `on:` namespace has no rows here: it is not a flat property with a namespaced spelling,
    // it is a namespace whose members `schema/namespace.rs` states once. A row per event would be
    // that list a second time, and the element path resolves `on:pointer-down` through the
    // namespace rather than through this table.
    property!("opacity", LITERAL),
    property!("filter", LITERAL),
    property!("outline", LITERAL, Paint),
    property!("overscroll", BUILTIN | LITERAL | VIEWPORT | GATED, Distance),
    property!("p", BUILTIN | LITERAL | GATED | TUPLE, Distance),
    property!("pb", BUILTIN | LITERAL | GATED, Distance),
    property!("pl", BUILTIN | LITERAL | GATED, Distance),
    property!("pr", BUILTIN | LITERAL | GATED, Distance),
    property!("pt", BUILTIN | LITERAL | GATED, Distance),
    property!("px", BUILTIN | LITERAL | GATED, Distance),
    property!("py", BUILTIN | LITERAL | GATED, Distance),
    property!("rounded", LITERAL, Distance),
    property!("row", BUILTIN | AXIS | GATED, "row", false),
    property!("axis", BUILTIN | LITERAL | VIEWPORT),
    property!("scroll_offset_x", BUILTIN | LITERAL | GATED, Distance),
    property!("scroll_offset_y", BUILTIN | LITERAL | GATED, Distance),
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
    property!("shape", LITERAL, Distance),
    property!("shadow", LITERAL, Distance),
    property!("stroke", LITERAL, Paint),
    // A rule on one edge, or on one axis. One pass covers all six — the edges are a mask — and every
    // one of them paints inside the box where `stroke` straddles its edge.
    property!("stroke_b", LITERAL, Paint),
    property!("stroke_l", LITERAL, Paint),
    property!("stroke_r", LITERAL, Paint),
    property!("stroke_t", LITERAL, Paint),
    property!("stroke_x", LITERAL, Paint),
    property!("stroke_y", LITERAL, Paint),
    property!("squircle", LITERAL, Distance),
    property!("transition", BUILTIN),
    property!("exit", BUILTIN),
    property!("layout_id", BUILTIN),
    property!("layout_motion", BUILTIN | LITERAL),
    property!("enter", BUILTIN | LITERAL),
    property!("from", BUILTIN | LITERAL),
    property!("timeline", BUILTIN | LITERAL),
    property!("transform", BUILTIN | LITERAL | GATED, Distance),
    // The plane's own prop: a `Camera` value or a signal of one. No grammar — a camera is built in
    // code (`use_camera`, `Camera::IDENTITY`), never spelled as a literal.
    property!("camera", BUILTIN | LITERAL),
    property!("visible", BUILTIN | LITERAL | GATED),
    property!("x", BUILTIN | LITERAL | GATED, Distance),
    property!("y", BUILTIN | LITERAL | GATED, Distance),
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
    property!("text_fs", BUILTIN | LITERAL, Distance),
    property!("text_fw", BUILTIN | LITERAL),
    property!("text_glyph_shadow", BUILTIN | LITERAL, Distance),
    property!("text_inline", BUILTIN),
    property!("text_italic", BUILTIN | LITERAL),
    property!("text_lh", BUILTIN | LITERAL, Distance),
    property!("text_ls", BUILTIN | LITERAL, Distance),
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
    property!("glyph_shadow", BUILTIN | LITERAL, Distance),
];
