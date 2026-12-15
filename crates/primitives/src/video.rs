// Responsibility: Tag-namespace entry for the `<video>` view! tag, and the player it draws.

//! A clip is pixels, not children: `<video>` rides the image leaf the same way `<svg>` does.
//!
//! The tag exists for three reasons and no others — the name, the default fit, and one conversion:
//!
//! - `Cover` is what a video box means. A clip letterboxed inside its own frame is the exception, and
//!   an author who wants it says `fit="contain"`.
//! - `src={player}` works because a [`VideoPlayer`] converts into the image payload. Playback itself
//!   is never a prop: `play`, `seek` and `rate` belong to the handle, exactly as a scroll offset
//!   belongs to a `ScrollHandle` and not to `<scroll>`.
//! - A control bar is the app's, built from a row, a slider and the handle's own methods. Putting
//!   `controls` here would be the one place this vocabulary grows a widget.

use crate::image::{ImageData, ImageElement};
use riode_core::dsl::primitive::PrimitiveProps;
use riode_core::foundation::Color;
use riode_core::foundation::ImageFit;
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_media::VideoPlayer;

/// Literal syntax for the `fit` property under this tag's own name.
///
/// The macro resolves an attribute through the tag's module (`video::fit`), so the image vocabulary's
/// one parser is re-exported here rather than written again — one grammar, two spellings.
#[doc(hidden)]
pub mod fit {
    pub use crate::__riode_img_fit_prop as __prop;
}

/// `<video>` lowers to `video::build()`; `src=` fills it through `.source(...)`.
pub fn build() -> ImageElement {
    ImageElement {
        props: PrimitiveProps::default(),
        source: None,
        fit: ImageFit::Cover,
        tint: Color::WHITE,
        writes: Vec::new(),
    }
}

/// A player crosses into the scene as its handle, not as a snapshot of the frame it holds.
///
/// This is the whole point of the *live* identity: `src={clip}` is one texture written in place, and a
/// still would be a new texture per frame — the defect `SceneImage` exists to remove.
impl From<VideoPlayer> for ImageData {
    fn from(player: VideoPlayer) -> Self {
        Self::Live(player.image())
    }
}

/// The same conversion as a prop, so `src={clip}` keeps working now that the setter takes one.
///
/// There is no live twin for this pair on purpose: a player's *handle* is what follows the frames, and
/// a signal of a player would be a signal of an identity that never changes.
impl IntoProp<ImageData> for VideoPlayer {
    fn into_prop(self) -> Prop<ImageData> {
        Prop::Static(self.into())
    }
}
