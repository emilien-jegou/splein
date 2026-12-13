// Responsibility: The mutable-handle texture path — one texture per handle, written in place per frame.

//! `ImageCache::scene`, split from the still-image cache it shares a lock step with: a still is keyed
//! by its allocation and uploaded once, a handle is keyed by its identity and written into.
//!
//! The claim this path exists to keep: many frames, one texture. A still image's identity *is* its
//! pixels, so a new frame is a new key — a new texture, a new bind group, a new CPU mip chain, and the
//! previous one resident until the LRU reaches it. A handle breaks that: the texture is created on
//! first sight, every later frame is one `write_texture`, and a frame that has not changed uploads
//! nothing at all.
//!
//! A scene texture has **no mip chain**, deliberately: the CPU box filter is a large part of the cost
//! this removes, and a streamed frame is drawn at its own size in practice. A handle drawn far below
//! its own size samples one level; that is the trade, recorded in `roadmap/video.md`.

use super::imports::*;
use riode_core::scene::scene_image::SceneImage;

use super::{ImageCache, ImageGpu, UploadTarget};

impl ImageCache {
    /// Returns the texture for a mutable handle, writing the current frame into it.
    ///
    /// Three cases, and the middle one is the whole feature:
    ///
    /// - **first sight** — one texture is created at the frame's size, with no mip chain (a per-frame
    ///   CPU box filter is exactly what this path exists to avoid), and the frame is uploaded;
    /// - **a newer frame** — `queue.write_texture` into the texture that already exists: no
    ///   allocation, no bind group, no sampler, and the previous texture is not left resident;
    /// - **the same frame** — nothing at all. A cached chunk replays its draws every frame, so the
    ///   generation check is what keeps a still frame free.
    ///
    /// A handle whose frame changed *size* is the one case that reallocates: a texture cannot be
    /// resized, and a decoder changing dimensions mid-stream is a new surface rather than a frame.
    pub(crate) fn scene(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        image: &SceneImage,
    ) -> Option<Arc<ImageGpu>> {
        let (width, height) = image.size();
        if width == 0 || height == 0 {
            return None;
        }
        let key = image.id().get();
        let generation = image.generation();
        if let Some(hit) = self.scene.get(&key) {
            if hit.w == width && hit.h == height {
                if hit.generation.load(std::sync::atomic::Ordering::Acquire) == generation {
                    return Some(Arc::clone(hit));
                }
                write_frame(queue, &hit.texture, &image.frame());
                self.uploads += 1;
                hit.generation
                    .store(generation, std::sync::atomic::Ordering::Release);
                return Some(Arc::clone(hit));
            }
            // A different frame size: the texture is the wrong shape, so this entry is replaced.
            self.scene.remove(&key);
            self.bytes = self.bytes.saturating_sub(width as usize * height as usize * 4);
        }
        let gpu = Arc::new(upload_scene(
            UploadTarget {
                device,
                queue,
                layout: &self.layout,
                sampler: &self.sampler,
                meter: &self.meter,
            },
            image,
        ));
        self.bytes += width as usize * height as usize * 4;
        self.uploads += 1;
        self.scene.insert(key, Arc::clone(&gpu));
        Some(gpu)
    }

}

/// Creates a scene image's texture — one level, no mip chain — and uploads its first frame.
///
/// No mips is a decision, not an omission: a streamed frame is drawn at its own size, and a CPU box
/// filter per frame is the cost this whole path exists to remove. A handle drawn far below its own
/// size therefore samples one level; that is the trade, written down in `roadmap/video.md`.
fn upload_scene(target: UploadTarget<'_>, image: &SceneImage) -> ImageGpu {
    let UploadTarget {
        device,
        queue,
        layout,
        sampler,
        meter,
    } = target;
    let (w, h) = image.size();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("riode-wgpu-scene-image"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    write_frame(queue, &texture, &image.frame());
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-wgpu-scene-image-bind"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    ImageGpu {
        texture,
        _source: None,
        bind,
        w,
        h,
        key: usize::try_from(image.id().get()).unwrap_or(usize::MAX),
        generation: std::sync::atomic::AtomicU64::new(image.generation()),
        _gpu: crate::report::GpuAllocation::texture(
            meter,
            crate::report::mip_chain_bytes(w, h, wgpu::TextureFormat::Rgba8Unorm),
        ),
    }
}

/// Writes one frame into level 0 of an existing texture.
fn write_frame(queue: &wgpu::Queue, texture: &wgpu::Texture, frame: &ImageSource) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &frame.data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(frame.width * 4),
            rows_per_image: Some(frame.height),
        },
        wgpu::Extent3d {
            width: frame.width,
            height: frame.height,
            depth_or_array_layers: 1,
        },
    );
}


#[cfg(test)]
#[path = "scene_tests.rs"]
mod scene_tests;
