// Responsibility: Proof that both payloads cross as one value, with one size and one snapshot rule.

use riode_core::scene::image::ImageSource;
use riode_core::scene::scene_image::SceneImage;

use super::ImageData;

fn frame(width: u32, height: u32) -> ImageSource {
    ImageSource::from_rgba8(width, height, vec![7; (width * height * 4) as usize])
}

#[test]
fn a_still_knows_its_size_and_is_its_own_snapshot() {
    let data = ImageData::from(frame(4, 2));
    assert_eq!(data.size(), (4, 2));
    assert_eq!(data.to_still().data.len(), 4 * 2 * 4);
    assert!(data.still().is_some(), "a still can be read as bytes");
}

#[test]
fn a_handle_reports_the_frame_it_holds() {
    let handle = SceneImage::new();
    let data = ImageData::from(handle.clone());
    assert_eq!(data.size(), (0, 0), "an unwritten handle has no size");
    assert!(data.still().is_none(), "a handle is not bytes");

    handle.write(frame(3, 5));
    assert_eq!(data.size(), (3, 5));
    assert_eq!(data.to_still().data.len(), 3 * 5 * 4);
}

#[test]
fn nothing_to_draw_is_a_still_that_paints_nothing() {
    let data = ImageData::default();
    assert_eq!(data.size(), (1, 1), "a transparent pixel, not an empty box");
    assert!(data.to_still().data.iter().all(|byte| *byte == 0));
}
