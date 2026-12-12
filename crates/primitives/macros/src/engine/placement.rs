// Responsibility: The two placement refusals a tag owes — placement on a box that never left the flow, and two answers for one axis.

//! `left`/`right`/`top`/`bottom`/`center-x`/`center-y` are *placement*: each says where one of the
//! box's own edges sits, and `layout/allocate_absolute.rs` is their only reader. So an inset written on
//! a box that is still in the flow is a value nothing looks at — the box lands where the flow put it and
//! the attribute is decoration. That silence outlives every check a compiler makes: it survives a
//! screenshot, a review and a deploy.
//!
//! The second refusal is arithmetic rather than reachability. Two coordinates on one axis set the
//! extent between them (`foundation::positioning`), so a third coordinate — or a stated `w`/`h` beside
//! the pair — has nothing left to answer. The ladder picks one and the author's other word is dropped
//! without a word, which is the same failure one level down.
//!
//! Both checks read *stated* attributes, a condition's arms included: an arm changes when a key is
//! written, never whether it is. Both also give way when they cannot prove the mistake — `absolute={sig}`
//! and `position={mode}` state a fact only the runtime knows, so they count as placed, and a spread
//! (`{..props}`) holds names this pass cannot read at all.

use super::ast::{node_name_string, Element};
use riode_macro_support::schema::tags;
use riode_rsx::node::{KeyedAttribute, NodeAttribute};

/// Which axis a placement coordinate answers.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Axis {
    /// `left`, `right`, `center-x` — a horizontal answer, and the axis `w` sizes.
    Across,
    /// `top`, `bottom`, `center-y` — a vertical answer, and the axis `h` sizes.
    Down,
}

impl Axis {
    /// The size prop that answers this axis, which two coordinates already answered.
    fn size(self) -> &'static str {
        match self {
            Axis::Across => "w",
            Axis::Down => "h",
        }
    }

    /// The extent two coordinates on this axis set between them.
    fn extent(self) -> &'static str {
        match self {
            Axis::Across => "width",
            Axis::Down => "height",
        }
    }

    /// The axis in a sentence, for the refusal that names three coordinates.
    fn word(self) -> &'static str {
        match self {
            Axis::Across => "horizontally",
            Axis::Down => "vertically",
        }
    }
}

/// The six placement coordinates, and the axis each one answers.
///
/// Written in the order the table is taught — left through right, top through bottom — which is also
/// the order an error names them in. The names are the kebab spellings an author writes; the property
/// table holds the underscored Rust name and normalizes at its one lookup.
const COORDINATES: &[(&str, Axis)] = &[
    ("left", Axis::Across),
    ("right", Axis::Across),
    ("center-x", Axis::Across),
    ("top", Axis::Down),
    ("bottom", Axis::Down),
    ("center-y", Axis::Down),
];

/// The axis `name` answers, or `None` when it is not a placement coordinate.
fn axis_of(name: &str) -> Option<Axis> {
    COORDINATES
        .iter()
        .find(|(coordinate, _)| *coordinate == name)
        .map(|(_, axis)| *axis)
}

/// Whether this module decides the tag's placement at all.
///
/// The coordinates live on the boxes the elements ship, so a `<g>`/`<col>`/`<row>`/`<scroll>` is
/// checked and a component tag is not: a component owns its props record, and what it does with a
/// placement is its own signature's business rather than a rule about tags.
fn is_element_box(tag: &str) -> bool {
    tags::element_tag(tag) && tags::group_tag(tag)
}

/// Every attribute a tag states, at the top level and inside a condition's arms.
///
/// One walk, shared by every cross-attribute check: a check asks what a tag *states*, and a spread
/// states nothing it can read.
pub(crate) fn stated(el: &Element) -> Vec<&KeyedAttribute> {
    fn walk<'a>(attrs: &'a [NodeAttribute], out: &mut Vec<&'a KeyedAttribute>) {
        for attribute in attrs {
            match attribute {
                NodeAttribute::Attribute(attr) => out.push(attr),
                NodeAttribute::Conditional(cond) => walk(&cond.attributes, out),
                NodeAttribute::Block(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(el.attributes(), &mut out);
    out
}

/// The literal word an attribute states, when its value is a plain literal.
fn word_of(attr: &KeyedAttribute) -> Option<String> {
    attr.possible_value
        .to_value()
        .and_then(|value| value.value_literal_string())
}

/// Whether the tag leaves the flow, as far as this pass can tell.
///
/// `absolute` is the flag and `position="absolute"`/`"fixed"` the spelling that names the mode, so
/// either answers. A value the macro cannot read — `absolute={sig}`, `position={mode}` — counts as
/// placed: the refusal exists to catch a fact, and a fact this pass cannot establish is not one.
fn leaves_flow(stated: &[&KeyedAttribute]) -> bool {
    stated.iter().any(|attr| match node_name_string(&attr.key).as_str() {
        "absolute" => word_of(attr).is_none_or(|word| word != "false"),
        "position" => word_of(attr)
            .is_none_or(|word| matches!(word.split_whitespace().next(), Some("absolute" | "fixed"))),
        _ => false,
    })
}

/// Refuses a placement coordinate on a box that is still in the flow.
///
/// The coordinates are read by `resolve_absolute_child` alone, so the flow is where they mean
/// nothing — and the author wrote one because they expected a box at a coordinate.
pub(crate) fn reject_unplaced_placement(tag: &str, el: &Element) -> syn::Result<()> {
    if !is_element_box(tag) {
        return Ok(());
    }
    let attributes = stated(el);
    let Some(placed) = attributes.iter().find(|attr| {
        let name = node_name_string(&attr.key);
        axis_of(&name).is_some() || name == "within"
    }) else {
        return Ok(());
    };
    if leaves_flow(&attributes) {
        return Ok(());
    }
    let name = node_name_string(&placed.key);
    // Both are placement, so both are read by the pass that places an out-of-flow box and by nothing
    // else. The sentence names which one, because "an inset is dead here" and "a region is dead here"
    // are different mistakes to have made.
    let what = if name == "within" {
        "keeps a box inside a region, and a region only constrains a box that has left the flow"
    } else {
        "places a box that has left the flow"
    };
    Err(syn::Error::new_spanned(
        &placed.key,
        format!(
            "view!: `{name}` {what}, and `<{tag}>` is still in it — write `absolute` on the same tag \
             (or `position=\"absolute\"`)"
        ),
    ))
}

/// Refuses a second answer for an axis that already has one.
///
/// Two coordinates are the interesting case, not the mistake: `left` + `right` is how a width is set
/// from two edges. A third coordinate answers an axis that is already placed, and a stated `w`/`h`
/// next to the pair states the extent the pair just derived.
pub(crate) fn reject_over_determined_axis(tag: &str, el: &Element) -> syn::Result<()> {
    if !is_element_box(tag) {
        return Ok(());
    }
    let attributes = stated(el);
    for axis in [Axis::Across, Axis::Down] {
        let coordinates: Vec<(&KeyedAttribute, String)> = attributes
            .iter()
            .copied()
            .filter(|attr| axis_of(&node_name_string(&attr.key)) == Some(axis))
            .map(|attr| (attr, node_name_string(&attr.key)))
            .collect();
        if coordinates.len() >= 3 {
            let (third, third_name) = &coordinates[2];
            return Err(syn::Error::new_spanned(
                &third.key,
                format!(
                    "view!: `{}` and `{}` already place the box {}; `{third_name}` is a third answer \
                     for one axis — drop one",
                    coordinates[0].1,
                    coordinates[1].1,
                    axis.word()
                ),
            ));
        }
        if let [(_, first_name), (_, second_name)] = coordinates.as_slice() {
            let size = axis.size();
            let Some(stated_size) = attributes
                .iter()
                .find(|attr| node_name_string(&attr.key) == size)
            else {
                continue;
            };
            return Err(syn::Error::new_spanned(
                &stated_size.key,
                format!(
                    "view!: `{first_name}` and `{second_name}` set the {} between them, so `{size}` \
                     states it again — drop one",
                    axis.extent()
                ),
            ));
        }
    }
    Ok(())
}
