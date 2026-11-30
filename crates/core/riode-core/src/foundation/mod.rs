//! Shared vocabulary: value types with no behavior and no dependencies.
//!
//! Everything in the engine speaks this dialect. These are deliberately *dumb* types —
//! constructors, predicates, and tiny math, nothing that knows about trees, frames, or
//! backends. That ignorance is the point: because nothing here imports anything else,
//! every other module can (and does) depend on all of it without cycles.

pub mod alignment;
pub mod blend;
pub mod chain;
pub mod clip_axes;
pub mod color;
pub mod constraints;
pub mod content;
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
pub use outsets::*;
pub use pass::*;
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
