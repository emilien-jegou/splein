// Responsibility: An animated picture — the frame list, its timing rules, and the player that runs one.

//! Two halves, deliberately separate:
//!
//! - [`Animation`] is *data*: a list of frames and how long each stays. It has no clock and no
//!   pixels that move, so it is testable arithmetic and nothing else.
//! - [`AnimatedImage`] is *a thing that runs*: one [`SceneImage`](riode_core::scene::SceneImage)
//!   whose pixels are replaced when a frame is due, plus the pump that decides when.
//!
//! The tag between them is `<image>`, which already draws a still or a live handle. So an animated
//! picture needs no tag of its own: `<image src={sticker} />` where `sticker` came from
//! [`use_animation`]. That is the whole DSL surface.
//!
//! ```ignore
//! let frames = decode_animation(&bytes, ImageLimits::default())?;   // GIF, APNG, animated WebP
//! let sticker = use_animation(frames);
//! view! { <image src={sticker} w=96 h=96 /> }
//! ```

mod imports {
    pub(super) use riode_core::reactive::hooks::{
        current_scope, next_slot, recall_value, remember_value,
    };
    pub(super) use riode_core::reactive::{Signal, Ticker, use_signal};
    pub(super) use riode_core::scene::scene_image::SceneImage;

    pub(super) use super::frame::Animation;
    pub(super) use crate::image::ImageData;
}

mod frame;
mod player;

pub use frame::{Animation, FLOOR_DELAY, Frame, MIN_DELAY};
pub use player::{AnimatedImage, use_animation};
