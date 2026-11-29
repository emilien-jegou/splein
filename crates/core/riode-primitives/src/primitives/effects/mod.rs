// Responsibility: Registers subtree post-processing effect stages.

mod imports {
    pub(super) use crate::foundation::uniform::write_lane;
}

pub mod opacity;

pub use opacity::Opacity;
