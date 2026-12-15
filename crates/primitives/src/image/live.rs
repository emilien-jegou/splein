// Responsibility: The prop doors for an image's source, so a literal, a value and a signal reach one
// slot.

//! A source is identity, not paint: a new `ImageData` is a new texture, so the prop is evaluated where
//! the leaf is built rather than restated on a drain.
//!
//! That is why the live form is a signal of a *still*. A picture that changes without a rebuild is a
//! handle — `SceneImage`'s whole purpose — and an author writes it as a value, not as a signal of one:
//! the handle's identity never changes, only its pixels. So the pairs below cover the two still
//! spellings and the handle's value door, and deliberately say nothing about a signal of a handle,
//! which would be a prop that can only ever hold one value.

use super::ImageData;
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::scene::image::ImageSource;
use riode_core::scene::scene_image::SceneImage;

impl IntoProp<ImageData> for ImageData {
    fn into_prop(self) -> Prop<ImageData> {
        Prop::Static(self)
    }
}

/// A still by value: the picture is in hand, and the leaf decides when it lands.
impl IntoProp<ImageData> for ImageSource {
    fn into_prop(self) -> Prop<ImageData> {
        Prop::Static(ImageData::Still(self))
    }
}

/// A handle by value: the same conversion `ImageData::Live` states, as a prop.
impl IntoProp<ImageData> for SceneImage {
    fn into_prop(self) -> Prop<ImageData> {
        Prop::Static(ImageData::Live(self))
    }
}

riode_core::impl_live_prop! {
    ImageSource => ImageData,
}
