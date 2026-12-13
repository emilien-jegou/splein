// Responsibility: Proof that markup rasterizes to the pixels it declares, and that the caps refuse before allocating.

use super::{rasterize, rasterize_with, SvgError, SvgLimits};

/// A 10×10 SVG that is one solid red square.
const RED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
    <rect x="0" y="0" width="10" height="10" fill="#ff0000"/>
</svg>"##;

#[test]
fn markup_becomes_the_pixels_it_declares() {
    let image = rasterize(RED, (10, 10)).expect("a well-formed square");
    assert_eq!((image.width, image.height), (10, 10));
    assert_eq!(image.data.len(), 10 * 10 * 4);
    // The middle pixel is the fill, premultiplied and opaque: 255, 0, 0, 255.
    let middle = (5 * 10 + 5) * 4;
    assert_eq!(
        &image.data[middle..middle + 4],
        &[255, 0, 0, 255],
        "the square did not rasterize red"
    );
}

/// The target size scales the drawing rather than cropping it: a 10×10 square asked for at 40×40 is
/// still red in its corners.
#[test]
fn the_target_scales_the_drawing() {
    let image = rasterize(RED, (40, 40)).expect("a square at four times the size");
    let corner = (39 * 40 + 39) * 4;
    assert_eq!(&image.data[corner..corner + 4], &[255, 0, 0, 255]);
}

/// Markup that is not SVG, and a target with no area, are both errors — an icon the API got wrong
/// must be visible as a missing icon, not as a panic in the frame.
#[test]
fn bad_markup_is_an_error() {
    assert!(matches!(
        rasterize("not an svg", (10, 10)),
        Err(SvgError::Parse(_))
    ));
    assert!(matches!(rasterize(RED, (0, 10)), Err(SvgError::Empty)));
}

/// An SVG that declares no extent is not an error: the format gives it a default viewport, and the
/// target size decides what is drawn anyway.
#[test]
fn an_undeclared_extent_takes_the_default() {
    let image = rasterize("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", (8, 8))
        .expect("a well-formed empty document");
    assert_eq!((image.width, image.height), (8, 8));
}

/// The caps refuse *before* the pixmap exists: a peer that asks for 40000² costs this process a
/// bounds check, not 6.4 GB.
#[test]
fn the_limits_refuse_before_allocating() {
    let limits = SvgLimits {
        max_pixels: 100,
        max_dimension: 20,
    };
    assert!(matches!(
        rasterize_with(RED, (40, 40), limits),
        Err(SvgError::TooLarge { .. })
    ));
    // Within both caps it still renders, so the check is a ceiling and not a switch.
    assert!(rasterize_with(RED, (10, 10), limits).is_ok());
}
