// Responsibility: Proof that a handle names one place, that a write replaces the frame whole, and that a bad frame is refused.

use super::SceneImage;
use super::super::image::ImageSource;

/// A `width` × `height` frame of one colour, as premultiplied RGBA8.
fn frame(width: u32, height: u32, byte: u8) -> ImageSource {
    ImageSource::from_rgba8(width, height, vec![byte; (width * height * 4) as usize])
}

#[test]
fn two_handles_are_two_places_and_a_clone_is_the_same_one() {
    let first = SceneImage::new();
    let second = SceneImage::new();
    let same = first.clone();
    assert_ne!(first.id(), second.id());
    assert_eq!(first.id(), same.id());
}

#[test]
fn a_write_replaces_the_frame_and_bumps_the_generation() {
    let handle = SceneImage::new();
    assert_eq!(handle.generation(), 0, "an unwritten handle has no frame");
    assert_eq!(handle.size(), (0, 0));

    handle.write(frame(4, 2, 9));
    assert_eq!(handle.size(), (4, 2));
    assert_eq!(handle.generation(), 1);
    assert_eq!(handle.frame().data.len(), 4 * 2 * 4);

    // A clone sees the write: the place is shared, not copied.
    let other = handle.clone();
    assert_eq!(other.generation(), 1);
    assert_eq!(other.size(), (4, 2));
}

/// A buffer that does not match its dimensions is refused and the previous frame survives: a renderer
/// handed a short buffer would upload whatever followed it in memory.
#[test]
fn a_mismatched_frame_is_refused() {
    let handle = SceneImage::new();
    handle.write(frame(2, 2, 7));
    // Three bytes short of 2×2×4, built by hand because `ImageSource::from_rgba8` would already have
    // refused it (it logs and yields a transparent pixel), so the guard here would never be reached.
    handle.write(ImageSource {
        width: 2,
        height: 2,
        data: std::sync::Arc::new(vec![0; 13]),
    });
    assert_eq!(handle.generation(), 1, "the refused write did not land");
    assert_eq!(handle.frame().data[0], 7, "the previous frame survived");
}

/// The snapshot a backend without a scene-image path draws is the current frame, at its own size.
#[test]
fn the_frame_snapshot_is_the_current_pixels() {
    let handle = SceneImage::new();
    handle.write(frame(3, 1, 4));
    let snapshot = handle.frame();
    assert_eq!((snapshot.width, snapshot.height), (3, 1));
    assert_eq!(snapshot.data.as_slice(), &[4; 12]);
}
