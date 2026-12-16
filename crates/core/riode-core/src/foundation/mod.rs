//! Foundational values and engine-facing contracts.
//!
//! Simple authoring values (such as [`Color`], [`Sizing`], and [`Key`]) are the
//! stable vocabulary shared across modules. Other exports describe engine
//! contracts such as invalidation, passes, layers, masks, and snapshots; these
//! remain available here for compatibility, but are not dependency-free value
//! types. The DSL and runtime modules own tree and frame behavior.

pub mod alignment;
pub mod arranger;
pub mod available;
pub mod platform;
pub mod blend;
pub mod chain;
pub mod clip_axes;
pub mod color;
#[cfg(test)]
#[path = "color_display_tests.rs"]
mod color_display_tests;
#[cfg(test)]
#[path = "layer_paint_tests.rs"]
mod layer_paint_tests;
pub mod constraints;
pub mod content;
pub mod display;
pub mod edges;
pub mod geo;
pub mod invalidation;
pub mod camera;
#[cfg(test)]
#[path = "camera_tests.rs"]
mod camera_tests;
pub mod geometry;
#[cfg(test)]
#[path = "geometry_tests.rs"]
mod geometry_tests;
pub mod world;
#[cfg(test)]
#[path = "world_tests.rs"]
mod world_tests;
pub mod key;
pub mod boundary;
pub mod layer_paint;
pub mod mask;
pub(crate) mod narrow;
pub mod outsets;
pub mod conversions;
pub mod pass;
pub mod positioning;
pub mod presence;
pub mod flex;
pub mod resample;
pub mod shape;
pub mod sharing;
pub mod solid;
pub mod sizing;
pub mod slot;
pub mod snapshot;
pub mod spacing;
pub mod track_list;
pub mod transform;
pub mod units;
pub mod viewport;
pub mod z_index;

pub use alignment::*;
pub use arranger::{Arranger, ArrangerRef, ChildBox, Room};
pub use available::*;
pub use blend::*;
pub use boundary::*;
pub use camera::*;
pub use chain::*;
pub use clip_axes::*;
pub use color::*;
pub use constraints::*;
pub use content::*;
pub use edges::*;
pub use geo::*;
pub use invalidation::*;
pub use geometry::*;
pub use key::*;
pub use layer_paint::*;
pub use mask::*;
pub use path::*;
pub use outsets::*;
pub mod path;
pub use pass::*;
pub use display::*;
pub use platform::{last_scroll_delta, reduced_motion, scale_factor, set_reduced_motion, set_scale_factor, ScrollDelta};
pub use platform::set_last_scroll_delta;
pub use positioning::*;
pub use presence::*;
pub use resample::*;
pub use shape::*;
pub use sharing::*;
pub use solid::*;
// The length module itself, not only its three names: a type-level door (`LetterSpacing::from`,
// `LineHeight::from`) needs `laid_out`, and core is the crate they may link.
pub use riode_grammar::length;
pub use riode_grammar::length::{Bare, Measure, MeasureError};
// The number inside a `Measure`, so a payload can spell a stated value without naming the grammar
// crate: `Measure::Pixels(Finite::constant(1.0))` is how `stroke="1px"` is held.
pub use riode_grammar::Finite;
pub use sizing::*;
pub use slot::*;
pub use flex::*;
pub use snapshot::*;
pub use spacing::*;
pub use track_list::*;
pub use transform::*;
pub use units::*;
pub use viewport::*;
pub use world::*;
pub use z_index::*;

/// The authoring vocabulary: the values an app names in a view.
///
/// [`crate::prelude`] globs **exactly this module** and nothing else out of
/// `foundation` (`roadmap/audit.md` H4). The distinction is the point: `Color`,
/// `Sizing`, `Key` and `Transform` are what a `view!` body spells, while
/// `foundation` also holds engine contracts — passes, invalidation masks,
/// snapshots, the layer paint chain — that no app author should find in a glob
/// import, and no new item should enter by accident. They stay reachable by
/// path (`foundation::pass::Pass`) precisely because the crates that build the
/// engine need them.
///
/// This list is exhaustive on purpose. A new type belongs here only after a
/// decision that an app may name it, and the compiler enforces the rest: an
/// item missing from here is one an app has to write a path for.
pub mod authoring {
    pub use super::alignment::{Alignment, Direction, Distribution, Pack, Wrap, LayoutConfig, Place};
    pub use super::track_list::TrackList;
    pub use super::blend::BlendMode;
    // A paint chain reaches a box's layer slots from code — `element.after_children(chain)` — because
    // the four slots have taught names in a view (`fill=`, `shadow=`, `stroke=`, `opacity=`) and a raw
    // chain written as an attribute was a second door to each. The builder is authoring vocabulary
    // even though the passes it holds are not.
    pub use super::chain::{Chain, GeoFn};
    pub use super::clip_axes::ClipAxes;
    pub use super::color::Color;
    pub use super::content::ImageFit;
    pub use super::display::Display;
    pub use super::edges::Edges;
    pub use super::flex::Flex;
    pub use super::geo::Geo;
    pub use super::geometry::{Point, ResolvedRect};
    // A plane's camera and the world space it projects from are authored vocabulary: a view spells
    // `bounds={WorldRect::…}`, and an app holds a `Camera` in a signal. The `f32` pair above is what
    // layout and paint use; these are the `f64` pair, and keeping both in the glob is what stops an
    // app reaching for a path import to say where in the world something is.
    pub use super::camera::Camera;
    pub use super::world::{WorldPoint, WorldRect};
    pub use super::key::Key;
    pub use super::mask::{Mask, MaskOp, MaskStage, mask_of};
    pub use super::outsets::Outsets;
    // A `<vec>`'s stroke is authored vocabulary: `stroke={signal}` names the type it carries, and a
    // prelude that stopped at the paint values would make the live spelling need a second import.
    pub use super::path::{PathData, PathStroke};
    pub use super::positioning::{Anchor, Anchors, Position};
    pub use super::shape::ShapeContainer;
    pub use super::sizing::{AspectRatio, Size, Sizing};
    pub use super::slot::{At, Slot, Span};
    // `Solid` is a `Pass` — the engine's own fallback material — so it stays reachable at
    // `foundation::Solid` and out of the glob an app imports: a paint an app builds is
    // `riode::paint::Paint`. `default_selection_fill` is authoring vocabulary and stays.
    pub use super::solid::{default_selection_color, default_selection_fill};
    pub use super::spacing::{Gap, Margin, Padding};
    pub use super::transform::Transform;
    pub use super::viewport::Viewport;
    pub use super::z_index::ZIndex;
}
