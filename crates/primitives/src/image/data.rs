// Responsibility: What an image box draws — a still frame, or a handle whose pixels are replaced in place.

//! One payload, two identities.
//!
//! A still is an [`ImageSource`]: its identity *is* its pixels, so drawing it again is free and
//! drawing different pixels is a different picture. A `SceneImage` is the other answer — a handle whose
//! frame is replaced in place, which is what a clip, an animated image or anything decoded at run time
//! needs.
//!
//! Both cross the DSL as one value because, to an author, they are one thing: what this box shows.
//! `<image src={logo} />` and `<image src={frame} />` differ in what produced the pixels, not in what
//! the box does with them — the same fit, the same tint, the same shape cut, the same layout.

use riode_core::scene::image::ImageSource;
use riode_core::scene::scene_image::SceneImage;

/// The pixels an image box draws.
#[derive(Clone, Debug)]
pub enum ImageData {
    /// A frame whose identity is its bytes.
    Still(ImageSource),
    /// A handle whose pixels are replaced in place, one texture for its life.
    Live(SceneImage),
}

impl ImageData {
    /// The pixels' size, `(0, 0)` before a live handle has been written.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        match self {
            Self::Still(source) => (source.width, source.height),
            Self::Live(handle) => handle.size(),
        }
    }

    /// The still this is, when it is a still; `None` for a handle.
    ///
    /// The door a caller takes when it needs the bytes rather than the picture — a bake, a cache key, a
    /// test that compares pixels.
    #[must_use]
    pub fn still(&self) -> Option<&ImageSource> {
        match self {
            Self::Still(source) => Some(source),
            Self::Live(_) => None,
        }
    }

    /// The same picture as a still, snapshotting a live handle's current frame.
    ///
    /// A handle that has not been written yet answers a transparent pixel, which lays out and draws
    /// harmlessly — the rule [`ImageSource`] already applies to a bad buffer.
    #[must_use]
    pub fn to_still(&self) -> ImageSource {
        match self {
            Self::Still(source) => source.clone(),
            Self::Live(handle) => handle.frame(),
        }
    }
}

impl PartialEq for ImageData {
    /// A still compares by its pixels, a handle by *which frame it holds*.
    ///
    /// The generation is deliberate: a layouter compares a node's config to decide whether anything
    /// changed, and a handle whose id matched would compare equal while its pixels had moved on — the
    /// frame would arrive and the box would not repaint.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Still(left), Self::Still(right)) => left == right,
            (Self::Live(left), Self::Live(right)) => {
                left.id() == right.id() && left.generation() == right.generation()
            }
            _ => false,
        }
    }
}

impl From<ImageSource> for ImageData {
    fn from(source: ImageSource) -> Self {
        Self::Still(source)
    }
}

impl From<SceneImage> for ImageData {
    fn from(handle: SceneImage) -> Self {
        Self::Live(handle)
    }
}

impl Default for ImageData {
    /// Nothing to draw: a transparent pixel, so an unwritten box is laid out and paints nothing.
    fn default() -> Self {
        Self::Still(ImageSource::empty())
    }
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod data_tests;
