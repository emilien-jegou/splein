// Responsibility: Pins the allocation a snapshot gets: its own rect, a pooled class, the parent's grid.

use super::*;

/// The surface the captures are taken from: `1024 x 760` at one texel per device pixel.
fn surface() -> LayerTarget {
    ScenePassExecutor::layer_target(
        &ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(1024.0)
            .height(760.0)
            .build(),
        true,
        1024,
        760,
        1.0,
    )
}

fn mib(target: LayerTarget) -> f32 {
    (target.width as f32 * target.height as f32 * 8.0) / (1024.0 * 1024.0)
}

/// A card's snapshot is the card, not the screen.
///
/// This is the whole of the region-sized snapshot: the rect a layer's passes actually sample,
/// rounded outward to a pooled class so neighbouring sizes share one texture, instead of the
/// parent target's whole extent. At 1024x760 a surface-sized capture is 6.2 MiB before its level
/// chain; a 300x200 card's is 0.78 MiB, and the difference is what every backdrop-reading card in
/// a frame used to pay per card.
#[test]
fn a_capture_is_the_layers_rect_and_not_the_surface() {
    let parent = surface();
    let rect = ResolvedRect::builder()
        .x(40.0)
        .y(30.0)
        .width(300.0)
        .height(200.0)
        .build();
    let capture = ScenePassExecutor::capture_target(&rect, parent);
    assert_eq!(
        (capture.width, capture.height),
        (384, 256),
        "the class grid is anchored at the parent's origin, so a rect at 40..340 spans classes 0..384"
    );
    assert_eq!(capture.origin, Point::new(0.0, 0.0));
    assert!(
        mib(capture) < mib(parent) / 7.0,
        "a card-sized capture is {} MiB against the surface's {} MiB",
        mib(capture),
        mib(parent)
    );
}

/// The class is a *shared* size: two cards a few pixels apart get the same allocation.
///
/// The pool is keyed on the extent, so without the rounding a scrolling list asks for a new size
/// per card and keeps a texture per card. Rounding is what turns that into a handful of shapes.
#[test]
fn two_rects_inside_one_class_share_an_allocation() {
    let parent = surface();
    let first = ScenePassExecutor::capture_target(
        &ResolvedRect::builder()
            .x(64.0)
            .y(64.0)
            .width(300.0)
            .height(200.0)
            .build(),
        parent,
    );
    let second = ScenePassExecutor::capture_target(
        &ResolvedRect::builder()
            .x(70.0)
            .y(70.0)
            .width(290.0)
            .height(200.0)
            .build(),
        parent,
    );
    assert_eq!(
        (first.width, first.height),
        (second.width, second.height),
        "two cards within a class must ask the pool for one size"
    );
    assert_eq!(first.origin, second.origin, "and for one place to put it");
}

/// A card at the surface's edge cannot claim texels the parent does not have.
///
/// The allocation is clipped to the parent rather than grown past it: a read outside the parent
/// has to meet the boundary policy, and handing the copy a rect that runs off the target would
/// either be a validation error or silently fill the margin from nothing.
#[test]
fn a_capture_at_the_edge_is_clipped_to_the_parent() {
    let parent = surface();
    let capture = ScenePassExecutor::capture_target(
        &ResolvedRect::builder()
            .x(900.0)
            .y(600.0)
            .width(300.0)
            .height(200.0)
            .build(),
        parent,
    );
    assert_eq!(
        (capture.width, capture.height),
        (128, 184),
        "classes 896..1216 and 576..832, clipped to 1024 and 760"
    );
    assert_eq!(capture.origin, Point::new(896.0, 576.0));
    assert_eq!(
        (capture.device_width, capture.device_height),
        (128.0, 184.0),
        "at one texel per device pixel the two are the same number"
    );
}

/// The allocation lives on the parent's texel lattice, whatever the ratio.
///
/// A capture is copied, not resampled, so its origin must be a whole number of *parent* texels
/// away from the parent's origin — otherwise the copy would land between texels and the window
/// the copy uses and the origin the sampler subtracts would disagree by a fraction.
#[test]
fn a_capture_origin_is_a_whole_number_of_parent_texels() {
    for q in [1.0f32, 0.5, 2.0] {
        let parent = ScenePassExecutor::layer_target(
            &ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(1024.0)
                .height(760.0)
                .build(),
            true,
            1024,
            760,
            q,
        );
        // An origin the region-sized parent does not sit on, so the lattice is not the default one.
        let parent = LayerTarget {
            origin: Point::new(8.0, 4.0),
            ..parent
        };
        let capture = ScenePassExecutor::capture_target(
            &ResolvedRect::builder()
                .x(50.0)
                .y(40.0)
                .width(300.0)
                .height(200.0)
                .build(),
            parent,
        );
        for (edge, origin, limit) in [
            (capture.origin.x, parent.origin.x, parent.width),
            (capture.origin.y, parent.origin.y, parent.height),
        ] {
            let texels = (edge - origin) * parent.resolution();
            assert_eq!(
                texels,
                texels.round(),
                "at {q}x the capture's origin is {texels} texels from the parent's: not a texel edge"
            );
            assert!((texels as u32) <= limit, "and it is inside the parent");
        }
        assert!(
            (capture.resolution() - parent.resolution()).abs() < f32::EPSILON,
            "at {q}x the capture shares the parent's ratio, or the copy would resample"
        );
    }
}
