// Responsibility: Which names `#[component]` generates a setter for, and which it refuses as the
// body's.

// The runtime reader is `arms_the_body_owns` (`BODY_OWNED`); the rest of the table is read by the
// tests that hold the generator to it, so it is dead outside `cfg(test)` by design.
#![cfg_attr(not(test), allow(dead_code))]

//! `#[component]` generates one setter per *surface* name and refuses the rest as the body's. This
//! table used to sit in the attribute-schema crate, below both halves, "beside the rows it
//! classifies" — but those rows are the *element* vocabulary, and this one is core's own: the fields
//! its `SurfaceProps` carries. Two owners do not share a table; the one that classifies the surface
//! lives in the crate that expands `#[component]`, and `props.rs::surface_tests` still holds it to the
//! setters it generates.
//!
//! Every name is keyed the way the property table keys its rows (the Rust setter, `mx`, `gap_x`),
//! not the way a view writes it (`mx`, `gap-x`): the reader normalizes once, at the door.

/// How one surface name behaves when a call site states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceSlot {
    /// A size: the plain form is the box's extent, and the armed form is a gated rule on the surface.
    Size,
    /// A value slot: the armed form composes the prop itself.
    Arm,
    /// Stated and never armed — a mode (`absolute`) or an identity (`bind_ref`).
    Stated,
}

/// The names a component tag may state, with how each behaves.
///
/// Order is the order the generated builder writes them, so a reader diffing two expansions sees
/// one list.
pub(crate) const SURFACE: &[(&str, SurfaceSlot)] = &[
    ("w", SurfaceSlot::Size),
    ("h", SurfaceSlot::Size),
    ("m", SurfaceSlot::Arm),
    ("mx", SurfaceSlot::Arm),
    ("my", SurfaceSlot::Arm),
    ("mt", SurfaceSlot::Arm),
    ("mr", SurfaceSlot::Arm),
    ("mb", SurfaceSlot::Arm),
    ("ml", SurfaceSlot::Arm),
    ("absolute", SurfaceSlot::Stated),
    ("x", SurfaceSlot::Arm),
    ("y", SurfaceSlot::Arm),
    ("z", SurfaceSlot::Arm),
    ("bind_ref", SurfaceSlot::Stated),
];

/// The names a call site may **not** state, each with the reason: they describe the box the body
/// writes, and a tag has no box of its own.
///
/// The refusal is what makes the asymmetry legible — `<Panel m=4>` is a margin the caller owns,
/// `<Panel p=4>` is a spacing inside a box the caller cannot see. The reason travels with the name
/// so the macro's message cannot describe a name it no longer classifies.
pub(crate) const BODY_OWNED: &[(&str, &str)] = &[
    ("p", "inner spacing"),
    ("px", "inner spacing"),
    ("py", "inner spacing"),
    ("pt", "inner spacing"),
    ("pr", "inner spacing"),
    ("pb", "inner spacing"),
    ("pl", "inner spacing"),
    ("gap", "the flow between the box's children"),
    ("gap_x", "the flow between the box's children"),
    ("gap_y", "the flow between the box's children"),
    ("anchor", "where the box's children sit against it"),
    ("aspect_ratio", "the box's own shape"),
    (
        "position",
        "the box's placement mode, which the tag states as `absolute`",
    ),
];

/// How a name behaves when a component tag states it, or `None` when it is not a surface name.
pub(crate) fn surface_slot(name: &str) -> Option<SurfaceSlot> {
    SURFACE
        .iter()
        .find(|(slot, _)| *slot == name)
        .map(|(_, slot)| *slot)
}

/// The reason a name is the body's, or `None` when it is not.
pub(crate) fn body_owned(name: &str) -> Option<&'static str> {
    BODY_OWNED
        .iter()
        .find(|(owned, _)| *owned == name)
        .map(|(_, why)| *why)
}

/// Every surface name, in declaration order.
pub(crate) fn surface_names() -> impl Iterator<Item = &'static str> {
    SURFACE.iter().map(|(name, _)| *name)
}

/// Every name the body owns, in declaration order.
pub(crate) fn body_owned_names() -> impl Iterator<Item = &'static str> {
    BODY_OWNED.iter().map(|(name, _)| *name)
}
