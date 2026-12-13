// Responsibility: The mutable image identity — a handle naming one raster whose pixels are replaced in place.

//! A picture that changes without becoming a different picture.
//!
//! [`ImageSource`] is *bytes*: its identity is its allocation, so new pixels are a new image — a new
//! cache key, a new texture, a new CPU mip chain, and the old one resident until something evicts it.
//! That is right for an icon and wrong for anything that moves: a 30 fps clip would be thirty
//! textures and thirty mip chains a second.
//!
//! A `SceneImage` is the other identity. It names **a place in the scene** — one id, allocated here —
//! and its pixels are written into it: a renderer keeps one texture, one bind group and one sampler
//! for the life of the handle and calls `write_texture` on the frames that changed.
//!
//! A frame does invalidate the chunk that draws it, and that is deliberate: a cached chunk replays
//! finished ops, so a chunk that never missed would keep drawing frame zero. What the handle buys is
//! the *expensive* half — the texture is not reallocated, the bind group is not rebuilt, and no CPU
//! mip chain runs — where before every frame was a new allocation and a new entry in a 64-slot cache.
//! A chunk rebuild for a streamed frame is one command and one quad.
//!
//! The contract is deliberately narrow — create, write, drop — and a picture is the only thing it
//! carries: premultiplied RGBA8 at sRGB, one full frame per write, no sub-rects, no other formats, no
//! texture arrays. A decoder that wants those is a later conversation, and the handle is where it
//! would be had.
//!
//! Two consequences worth stating:
//!
//! - **A handle has no mip chain.** A per-frame CPU box filter is exactly what this exists to remove,
//!   so a scene image is drawn at (or above) its own size. A streamed frame is drawn at its own size
//!   in practice — which is why this costs nothing for a clip.
//! - **A write is thread-safe.** A decoder on its own thread can write while the renderer reads; the
//!   generation counter is what tells the renderer a frame arrived.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

use super::image::ImageSource;

/// The identity of a [`SceneImage`]: unique for the process's life.
///
/// Not reused after a drop, because a renderer may still hold the texture a dropped handle named.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SceneImageId(u64);

impl SceneImageId {
    /// The id as a number, for a cache key.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}

/// A raster whose pixels are replaced in place. Cheap to clone: a clone is the same place.
#[derive(Clone, Debug)]
pub struct SceneImage {
    slot: Arc<Slot>,
}

/// The shared state behind every clone of one handle.
#[derive(Debug)]
struct Slot {
    id: SceneImageId,
    /// Bumped by every write, so a renderer can tell "the frame I uploaded" from "a newer one".
    generation: AtomicU64,
    width: AtomicU32,
    height: AtomicU32,
    /// The current frame. Replaced whole, never patched.
    pixels: Mutex<Arc<Vec<u8>>>,
}

impl Default for SceneImage {
    fn default() -> Self {
        Self::new()
    }
}

impl SceneImage {
    /// A new place, empty until the first [`write`](Self::write).
    #[must_use]
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            slot: Arc::new(Slot {
                id: SceneImageId(NEXT.fetch_add(1, Ordering::Relaxed)),
                generation: AtomicU64::new(0),
                width: AtomicU32::new(0),
                height: AtomicU32::new(0),
                pixels: Mutex::new(Arc::new(Vec::new())),
            }),
        }
    }

    /// This handle's identity, which is what a renderer keys the texture by.
    #[must_use]
    pub fn id(&self) -> SceneImageId {
        self.slot.id
    }

    /// Which write the current pixels are, starting at 0 for "never written".
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.slot.generation.load(Ordering::Acquire)
    }

    /// The current frame's size, `(0, 0)` before the first write.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (
            self.slot.width.load(Ordering::Acquire),
            self.slot.height.load(Ordering::Acquire),
        )
    }

    /// Replaces the pixels with `frame`, whole.
    ///
    /// A frame whose buffer does not match its dimensions is refused — the same rule
    /// [`ImageSource`] applies — because a renderer handed a short buffer would upload garbage: the
    /// previous frame stays, and the incident is logged.
    pub fn write(&self, frame: ImageSource) {
        if frame.data.len() != frame.width as usize * frame.height as usize * 4 {
            tracing::error!(
                "riode: a SceneImage frame of {}x{} does not match its buffer ({} bytes); keeping the previous frame",
                frame.width,
                frame.height,
                frame.data.len()
            );
            return;
        }
        {
            let mut pixels = self.slot.pixels.lock();
            *pixels = frame.data;
        }
        self.slot.width.store(frame.width, Ordering::Release);
        self.slot.height.store(frame.height, Ordering::Release);
        self.slot
            .generation
            .fetch_add(1, Ordering::AcqRel);
    }

    /// The current frame as a plain image source, for a backend with no scene-image path.
    ///
    /// A snapshot: the buffer is shared, not copied, but its *identity* is new to a cache keyed by
    /// allocation — so an engine that takes this door re-uploads every frame. That is the behaviour
    /// every engine had before this type existed, which is why the fallback is a method rather than a
    /// reason to refuse.
    #[must_use]
    pub fn frame(&self) -> ImageSource {
        let (width, height) = self.size();
        let data = Arc::clone(&self.slot.pixels.lock());
        ImageSource {
            width,
            height,
            data,
        }
    }
}

#[cfg(test)]
#[path = "scene_image_tests.rs"]
mod scene_image_tests;
