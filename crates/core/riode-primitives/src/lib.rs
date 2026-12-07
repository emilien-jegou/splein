// Responsibility: Exposes primitive APIs and macro support contracts.

#![allow(missing_docs, unused, clippy::all)]

/// Hidden support items referenced by exported primitive macros.
#[doc(hidden)]
pub mod __private {
    /// Reactive property wrapper used by primitive-owned shorthand macros.
    #[doc(hidden)]
    pub use riode::reactive::prop::Prop;
}

pub mod foundation;
pub mod primitives;
pub mod props;

pub use crate::foundation::composition::*;
pub use crate::foundation::stage::{body_of, stage_source};
pub use crate::primitives::*;
