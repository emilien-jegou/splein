// Responsibility: The questions the lowering asks of the property table, and the normalization that makes an attribute name a row name.

//! The property table's lookups: is this name a builtin, does it take a string grammar, may it be
//! written conditionally, what setter does it lower to. The rows themselves are [`table`]'s, and they
//! are re-exported here so a caller never needs to know which half it is reading.
//!
//! Every question is asked of the table rather than matched against a list, so a category is one row
//! flag and a new flag needs no new `matches!`.

mod extent;
mod table;

pub use extent::Extent;
pub use table::{
    GroupProperty, AXIS, BUILTIN, FLOW, GATED, GROUP_PROPERTIES, LITERAL, PAIR, TUPLE, VIEWPORT,
};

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
        // `<video>` is the image leaf under a clip's name, so it owns the same three.
        "video" => &["src", "fit", "tint"],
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

/// What the property's number measures, if it measures anything.
///
/// Two sources, one answer, for the same reason [`super::group_grammar`] has two: a size prop is not
/// a row (every tag speaks `w`/`h`), and a size is an allocation — a share of the space rather than a
/// length. Everything else answers from its own row.
pub fn extent(name: &str) -> Extent {
    if let Some(property) = property(name) {
        return property.extent;
    }
    if super::sizes::size(name).is_some() {
        return Extent::Allocation;
    }
    // The text element speaks its properties without the namespace (`fs`, `ls`), and the table
    // flattens them (`text_fs`). One property, two spellings — the same join `text_literal` makes,
    // asked in the other direction, so a grammar declared on `<text>` is not an unclassified name.
    property(&format!("text_{name}")).map_or(Extent::NotAMeasurement, |property| property.extent)
}

/// Whether the property's value is a token pair: `span=(2, 1)`, `at=(0, _)`.
///
/// The one question the lowering asks before it looks for a string literal, because a pair is the
/// only attribute shape whose value is *not* a literal and still has a grammar.
pub fn pair(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & PAIR != 0)
}

/// Whether the property takes a tuple spelling beside its string one: `p=(8, 16, _, 36)`.
///
/// The lowering reads this before it looks for a string literal, because the one thing a tuple cannot
/// be is a literal — `_` is a word only the grammar knows.
pub fn tuple(name: &str) -> bool {
    property(name).is_some_and(|property| property.flags & TUPLE != 0)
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

/// The categories a row carries, in table order, as the words a reader and an editor use.
///
/// [`crate::tags::kinds`]'s twin, one level down: `inventory.rs` renders it into the document and the
/// language server shows it in a completion's detail column, so `flow` is spelled in one place.
pub fn kinds(property: &GroupProperty) -> impl Iterator<Item = &'static str> {
    let flags = property.flags;
    [
        (BUILTIN, "builtin"),
        (LITERAL, "literal"),
        (PAIR, "pair"),
        (FLOW, "flow"),
        (AXIS, "axis"),
        (VIEWPORT, "viewport"),
        (GATED, "gated"),
    ]
    .into_iter()
    .filter(move |(flag, _)| flags & flag != 0)
    .map(|(_, name)| name)
}

/// The setter a row lowers to: its own name when the row is not renamed.
pub fn setter(property: &GroupProperty) -> &'static str {
    property.setter.unwrap_or(property.name)
}

/// Whether the row's setter takes a value, rather than naming a mode.
pub fn takes_value(property: &GroupProperty) -> bool {
    property.takes_value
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

/// The census gate, which guards the roadmap's table rather than this module's rows.
#[cfg(test)]
#[path = "length_census_tests.rs"]
mod length_census;
