// Responsibility: The one rounding rule a capture box obeys, and the two consumers that read it.

use super::super::super::ScenePassExecutor;
use super::super::test_support::SamplingReader;
use super::*;

/// II.3 `translated_scene_translates`, which is also II.7.1's gate.
///
/// Two consumers read the capture box: the copy, which lands on whole texels, and
/// `ElementGeo.capture_x/y`, which turns an absolute position back into a texel. If they disagree
/// by a fraction, a panel sliding subpixel resamples — its geometry moves by the fraction while the
/// snapshot under it does not — and the frost crawls. So the sweep asserts three things at every
/// quarter-pixel stop: the box's edges are whole texels, the copy's window starts at the device
/// pixel the sampler will subtract, and the origin either holds or advances by exactly one texel
/// (never by a fraction, never retracting, since the rule is outward).
#[test]
fn subpixel_translation_moves_the_capture_by_whole_texels_only() {
    use super::super::backdrop::capture_window;
    use riode_core::foundation::Chain;
    let paint = LayerPaint {
        composite: Some(Chain::from(SamplingReader(18.0))),
        ..LayerPaint::default()
    };
    let content = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(120.0)
        .height(80.0)
        .build();
    let surface = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(1024.0)
        .height(760.0)
        .build();
    let parent = ScenePassExecutor::layer_target(&surface, true, 1024, 760, 1.0);
    let mut previous: Option<ResolvedRect> = None;
    for step in 0..=16u8 {
        let x = 100.0 + f32::from(step) * 0.25;
        let region = ResolvedRect::builder()
            .x(x)
            .y(30.0)
            .width(120.0)
            .height(80.0)
            .build();
        let capture = ScenePassExecutor::backdrop_rect(&paint, &region, &content, 1.0);
        assert_eq!(
            (capture.x, capture.y),
            (capture.x.floor(), capture.y.floor()),
            "the capture origin is not a texel edge at x={x}: {capture:?}"
        );
        assert_eq!(
            (capture.width, capture.height),
            (capture.width.ceil(), capture.height.ceil()),
            "the capture extent is not whole texels at x={x}: {capture:?}"
        );
        let allocation = ScenePassExecutor::capture_target(&capture, parent);
        let window = capture_window(&capture, parent, allocation)
            .unwrap_or_else(|| panic!("no capture window at x={x}: {capture:?}"));
        assert_eq!(
            (
                parent.origin.x + window.source.0 as f32,
                parent.origin.y + window.source.1 as f32
            ),
            (capture.x, capture.y),
            "the copy writes at a different texel than the sampler subtracts, at x={x}"
        );
        if let Some(prev) = previous {
            let moved = capture.x - prev.x;
            assert!(
                moved == 0.0 || moved == 1.0,
                "a quarter-pixel sweep moved the capture origin by {moved} at x={x}: \
                 {prev:?} → {capture:?}"
            );
        }
        previous = Some(capture);
    }
}
