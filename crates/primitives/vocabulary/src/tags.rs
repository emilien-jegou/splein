// Responsibility: The tag table — which tags the elements ship, what each one lowers to, and which Rust item answers it.

//! Which tags exist, and what each one is.
//!
//! The property table's argument, one level up. Before it can lower a single attribute the `view!`
//! macro has to answer "what is this tag?" — a container, a leaf, the run element, a portal, the
//! viewport, or a component of the caller's — and that answer is a fact about the *elements*, not
//! about the macro. It used to be a `matches!` over eleven literals spread across three files, so a
//! new element was three edits, and a crate that ships a different vocabulary had nowhere to say so.
//!
//! Nothing in the lowering names a tag. A row that is not a component lowers as an element — the row
//! names the item, so `<img>` and `<image>` are one element and `<scroll>` is the viewport box
//! without a single literal in three crates.
//!
//! A tag the table does not name is the caller's, and there the spelling is all a proc macro has to
//! go on: a lowercase tag is an element module in scope (`hello::build()` and one setter per
//! attribute), a CamelCase one is a component record (`Slider` → `SliderProps`, `Slider_attr`). That
//! is a convention, and it is the one place a tag's case means anything — what a tag *is* is a row.
//!
//! One table, two kinds of row. An element row names the module or item inside the elements crate
//! (`group`, `img`, `group::col`), because an element's lowering is its own `build()`. A
//! component row is the same shape: `{item}` is the carrier, `{item}`'s last segment plus `Props` is
//! the record beside it, and `{Item}_attr` is the dispatch at the crate root. The naming convention
//! is the `#[component]` macro's, so a row only says where to start.

/// Lowers to a `GroupElement` builder: a box, with or without a flow.
pub const GROUP: u16 = 1;
/// Draws itself and mounts no children: the paint bundle, no layout of its own.
pub const LEAF: u16 = 2;
/// The run element: its own prop module, its own grammars, one paragraph per tag.
pub const TEXT: u16 = 4;
/// Its children are raw text rather than RSX, so the parser reads them verbatim.
pub const RAW_TEXT: u16 = 8;
/// A raw-text body is a *document* the engine draws (`<svg>`): the markup is the element's value, not
/// an image source, so `src="…"` reads the file as text and the element parses it.
pub const MARKUP: u16 = 16;
/// Resolved in the runtime crate, not in the elements crate.
pub const RUNTIME: u16 = 32;
/// A component record: a props record, a builder, and an `*_attr` dispatch.
pub const COMPONENT: u16 = 64;
/// Takes the image vocabulary (`src`, `fit`, `tint`) rather than the run's.
pub const IMAGE: u16 = 128;
/// States its main axis by being itself, so `axis`/`col`/`row` are refused on a static write.
pub const AXIS_PRESET: u16 = 256;
/// Is a scroll viewport: it states the vocabulary only a viewport has (`axis`, `overscroll`, …).
pub const VIEWPORT: u16 = 512;

/// One row: what the tag is, and the item that answers it.
#[derive(Clone, Copy, Debug)]
pub struct Tag {
    /// The tag as written, kebab where the tag is kebab.
    pub name: &'static str,
    /// The category flags: `GROUP`, `LEAF`, `TEXT`, `RAW_TEXT`, `MARKUP`, `RUNTIME`,
    /// `COMPONENT`, `IMAGE`, `AXIS_PRESET`, `VIEWPORT`.
    ///
    /// Read directly by `schema::inventory`, which renders the row rather than asking a question of
    /// it; the named questions below stay what the lowering asks.
    pub(crate) flags: u16,
    /// The item, relative to its crate's root — `group`, `img`, `dsl::portal`.
    ///
    /// The lowering appends `::build()`, so a component's carrier and an element's module are the
    /// same kind of path here; what differs is only which crate the path starts in.
    pub item: &'static str,
}

macro_rules! tag {
    ($name:literal, $flags:expr, $item:literal) => {
        Tag {
            name: $name,
            flags: $flags,
            item: $item,
        }
    };
}

/// Every tag the elements ship, in table order.
///
/// The four containers share one lowering (`group`, and the two presets that state their axis), and
/// `<image>`/`<img>` are one element under two spellings — so a row says which item, not which file.
pub static TAGS: &[Tag] = &[
    tag!("g", GROUP, "group"),
    tag!("group", GROUP, "group"),
    tag!("plane", GROUP, "plane"),
    // A box placed in world units. The same element as `<g>`, with `x`/`y` meaning placement in
    // `f64` rather than pose in `f32` — see `world_placement_tag`.
    tag!("node", GROUP, "node"),
    tag!("col", GROUP | AXIS_PRESET, "col"),
    tag!("row", GROUP | AXIS_PRESET, "row"),
    tag!("text", TEXT, "text"),
    tag!("img", LEAF | IMAGE, "img"),
    tag!("image", LEAF | IMAGE, "img"),
    // `<svg>` keeps the image vocabulary because it takes the same three words — `src`, `fit`, `tint`
    // — and answers them differently: the source is a document, the fit lands its own box in this one,
    // and the tint is what `currentColor` resolves to.
    tag!("svg", LEAF | IMAGE | RAW_TEXT | MARKUP, "svg"),
    // `<video>` is the image leaf under a clip's name: pixels, no children, and a player's frames as
    // one live handle. Playback is the handle's, so the tag carries no playback state.
    tag!("video", LEAF | IMAGE, "video"),
    tag!("vec", LEAF, "vec"),
    tag!("portal", RUNTIME, "dsl::portal"),
    // `<popup>` is a runtime element too: what it lowers to is a request for a *surface*, which only
    // the loop can make, so its children stay segments in the authoring scope.
    tag!("popup", RUNTIME, "dsl::popup"),
    // `<scroll>` is the group, and the one thing it adds is the axis: a box that states one *is* a
    // viewport, so the machinery that answers a wheel, a key and a thumb drag assembles from that
    // same box (`scroll::view`). It is a row here rather than a component because a viewport is a
    // container — `gap`, `p`, `text:color` and `if @hovered` are the box's and must stay the box's.
    tag!("scroll", GROUP | VIEWPORT, "group"),
];

/// The categories a row carries, in table order, as the words a reader and an editor use.
///
/// The one statement of the flag-to-word map: `inventory.rs` renders it into the document, the
/// language server shows it beside a completion and a hover, and neither spells a category again.
pub fn kinds(tag: &Tag) -> impl Iterator<Item = &'static str> {
    let flags = tag.flags;
    [
        (GROUP, "group"),
        (LEAF, "leaf"),
        (TEXT, "text"),
        (RAW_TEXT, "raw-text"),
        (MARKUP, "markup"),
        (RUNTIME, "runtime"),
        (COMPONENT, "component"),
        (IMAGE, "image"),
        (AXIS_PRESET, "axis-preset"),
        (VIEWPORT, "viewport"),
    ]
    .into_iter()
    .filter(move |(flag, _)| flags & flag != 0)
    .map(|(_, name)| name)
}

/// The row a tag names, or `None` for a tag the elements do not ship.
pub fn tag(name: &str) -> Option<&'static Tag> {
    TAGS.iter().find(|row| row.name == name)
}

/// Whether the row carries this flag. One question, so a new flag needs no new lookup.
fn has(name: &str, flag: u16) -> bool {
    tag(name).is_some_and(|row| row.flags & flag != 0)
}

/// Whether the tag lowers to a `GroupElement` builder.
pub fn group_tag(name: &str) -> bool {
    has(name, GROUP)
}

/// Whether a tag's `x`/`y` are **world placement** rather than pose.
///
/// One tag answers yes, and that is the point of the question: `<g x=…>` moves a box inside the slot
/// layout gave it, `<node x=…>` says where in the document it is, and only the second can hold a
/// coordinate that does not fit an `f32`. The lowering asks this to reach a different setter, so the
/// two meanings cannot be written on one another's tag.
pub fn world_placement_tag(name: &str) -> bool {
    name == "node"
}

/// Whether the tag is a container that states no main axis: neither by being `<col>`/`<row>` nor by
/// carrying a viewport's `axis=`.
///
/// This is the `<g>`/`<col>` distinction, and the reason it is one question: the flow vocabulary
/// (`gap`, `justify`, `items`, `place`) belongs to a container that states an axis, so `gap` on `<g>`
/// is refused, `gap` on `<col>` is the tag's own fact, and `gap` on `<scroll>` is the axis it wrote.
pub fn axisless_group_tag(name: &str) -> bool {
    has(name, GROUP) && !has(name, AXIS_PRESET) && !has(name, VIEWPORT)
}

/// Whether the tag's own spelling already states the main axis (`<col>`, `<row>`).
pub fn axis_preset_tag(name: &str) -> bool {
    has(name, AXIS_PRESET)
}

/// The track property written along the tag's own main axis: `cols` on `<row>`, `rows` on `<col>`.
///
/// `cols` and `rows` are both settable on both presets — `rows` on a `<row>` states cross-axis tracks
/// — so the *axis* is the one fact only the tag knows. It is what makes `cols=3` and `wrap="auto"` two
/// claims on one axis rather than two independent props, and the name comes from here so the reader
/// and the refusal cannot disagree about which axis the list is on.
pub fn main_track_property(name: &str) -> Option<&'static str> {
    match name {
        "row" => Some("cols"),
        "col" => Some("rows"),
        _ => None,
    }
}

/// Whether the tag is one of the four leaves.
pub fn leaf_tag(name: &str) -> bool {
    has(name, LEAF)
}

/// Whether the tag is the run element.
pub fn text_tag(name: &str) -> bool {
    has(name, TEXT)
}

/// Whether the tag reads its children as raw text.
pub fn raw_text_tag(name: &str) -> bool {
    has(name, RAW_TEXT)
}

/// Whether the tag's raw-text body is markup baked at expansion time.
pub fn markup_tag(name: &str) -> bool {
    has(name, MARKUP)
}

/// Whether the tag resolves in the runtime crate rather than the elements crate.
pub fn runtime_tag(name: &str) -> bool {
    has(name, RUNTIME)
}

/// Whether the tag is a component record.
pub fn component_tag(name: &str) -> bool {
    has(name, COMPONENT)
}

/// Whether the tag is a scroll viewport, so the viewport vocabulary is its to state.
pub fn viewport_tag(name: &str) -> bool {
    has(name, VIEWPORT)
}

/// Whether the tag takes the image vocabulary.
pub fn image_tag(name: &str) -> bool {
    has(name, IMAGE)
}

/// Whether the tag is one the elements ship as an element (anything but a component).
pub fn element_tag(name: &str) -> bool {
    tag(name).is_some_and(|row| row.flags & COMPONENT == 0)
}

/// Whether the tag states its own extent, so `width`/`height` are longhand for `w`/`h`.
pub fn sized_tag(name: &str) -> bool {
    has(name, GROUP | TEXT | LEAF)
}

/// Every tag whose children are raw text, for a parser that has to be told before it parses.
pub fn raw_text_tags() -> impl Iterator<Item = &'static str> {
    TAGS.iter()
        .filter(|row| row.flags & RAW_TEXT != 0)
        .map(|row| row.name)
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tags_tests;
