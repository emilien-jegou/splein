// Responsibility: Proof that the handle cache allocates once, writes in place, and never keeps a stale frame.

use std::sync::Arc;

use riode_core::scene::image::ImageSource;
use riode_core::scene::scene_image::SceneImage;

use super::ImageCache;

/// A `size` × `size` frame of one opaque colour.
fn frame(size: u32, rgb: [u8; 3]) -> ImageSource {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for _ in 0..size * size {
        pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    ImageSource::from_rgba8(size, size, pixels)
}

/// A cache with the context it draws through, or `None` where no adapter exists.
///
/// The context is kept whole rather than destructured: `device()` and `queue()` borrow from it, so a
/// probe that tore it apart would have nothing to borrow from.
fn cache() -> Option<(ImageCache, crate::WgpuContext)> {
    let gpu = pollster::block_on(crate::WgpuContext::init_headless(64, 64)).ok()?;
    let meter = Arc::clone(gpu.meter());
    let cache = ImageCache::new(gpu.device(), meter);
    Some((cache, gpu))
}

#[test]
fn one_handle_is_one_texture_however_many_frames() {
    let Some((mut cache, gpu)) = cache() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let handle = SceneImage::new();
    handle.write(frame(8, [255, 0, 0]));
    let first = cache.scene(gpu.device(), gpu.queue(), &handle).expect("a texture");
    assert_eq!(cache.uploads(), 1);

    for step in 1..8u8 {
        handle.write(frame(8, [0, step * 20, 0]));
        let gpu = cache.scene(gpu.device(), gpu.queue(), &handle).expect("the same texture");
        assert!(
            Arc::ptr_eq(&first, &gpu),
            "frame {step} allocated a second texture"
        );
    }
    assert_eq!(cache.uploads(), 8, "one upload per frame, seven after the first");
    assert_eq!(cache.gpu_memory_report().texture_objects, 1);
}

#[test]
fn the_same_frame_is_not_uploaded_again() {
    let Some((mut cache, gpu)) = cache() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let handle = SceneImage::new();
    handle.write(frame(4, [9, 9, 9]));
    cache.scene(gpu.device(), gpu.queue(), &handle).expect("a texture");
    cache.next_frame();
    cache.scene(gpu.device(), gpu.queue(), &handle).expect("the same texture");
    assert_eq!(
        cache.uploads(),
        0,
        "a frame the texture already holds is free"
    );
}

#[test]
fn a_frame_that_changed_size_replaces_the_texture() {
    let Some((mut cache, gpu)) = cache() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let handle = SceneImage::new();
    handle.write(frame(4, [1, 2, 3]));
    let small = cache.scene(gpu.device(), gpu.queue(), &handle).expect("a texture");
    handle.write(frame(16, [1, 2, 3]));
    let large = cache.scene(gpu.device(), gpu.queue(), &handle).expect("a texture");
    assert!(
        !Arc::ptr_eq(&small, &large),
        "a texture cannot be resized, so a new frame size is a new texture"
    );
    assert_eq!(cache.gpu_memory_report().texture_objects, 1, "and only one");
}

/// An unwritten handle draws nothing rather than an empty texture.
#[test]
fn an_unwritten_handle_has_no_texture() {
    let Some((mut cache, gpu)) = cache() else {
        eprintln!("no usable GPU adapter; skipping");
        return;
    };
    let handle = SceneImage::new();
    assert!(cache.scene(gpu.device(), gpu.queue(), &handle).is_none());
}
