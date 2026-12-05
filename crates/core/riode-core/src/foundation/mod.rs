//! Foundational values and engine-facing contracts.
//!
//! Simple authoring values (such as [`Color`], [`Sizing`], and [`Key`]) are the
//! stable vocabulary shared across modules. Other exports describe engine
//! contracts such as invalidation, passes, layers, masks, and snapshots; these
//! remain available here for compatibility, but are not dependency-free value
//! types. The DSL and runtime modules own tree and frame behavior.

pub mod alignment;
pub mod platform;
pub mod blend;
pub mod chain;
pub mod clip_axes;
pub mod color;
pub mod constraints;
pub mod content;
pub mod display;
pub mod edges;
pub mod geo;
pub mod invalidation;
pub mod geometry;
pub mod key;
pub mod boundary;
pub mod layer_paint;
pub mod mask;
pub mod outsets;
pub mod conversions;
pub mod pass;
pub mod positioning;
pub mod presence;
pub mod flex;
pub mod resample;
pub mod shape;
pub mod solid;
pub mod sizing;
pub mod snapshot;
pub mod spacing;
pub mod transform;
pub mod viewport;
pub mod z_index;

pub use alignment::*;
pub use blend::*;
pub use boundary::*;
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
pub use platform::{reduced_motion, scale_factor, set_reduced_motion, set_scale_factor};
pub use positioning::*;
pub use presence::*;
pub use resample::*;
pub use shape::*;
pub use solid::*;
pub use sizing::*;
pub use flex::*;
pub use snapshot::*;
pub use spacing::*;
pub use transform::*;
pub use viewport::*;
pub use z_index::*;
