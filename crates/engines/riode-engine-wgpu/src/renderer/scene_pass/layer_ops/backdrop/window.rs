// Responsibility: The texel window a capture's copy fills, in the grid it shares with its parent.

use super::super::super::imports::{LayerTarget, ResolvedRect};

/// A `copy_texture_to_texture` extent, and where it starts in either texture.
///
/// One origin, not two: a capture is a copy of its parent target, so source and destination are
/// the same grid and an offset means the same texel on both sides. That is the whole reason this
/// type can be small.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CaptureWindow {
    pub(crate) origin: (u32, u32),
    pub(crate) extent: (u32, u32),
}

/// The window `region` (device space) occupies in a capture laid over `parent`'s grid.
///
/// This used to clamp a device-space region against a target's *texel* count, which is only the
/// same number at a ratio of one: at any other ratio the capture was filled from the wrong window.
/// Scaling the source window instead is not open to a copy — `copy_texture_to_texture` requires
/// matching extents, so a 1:1 copy cannot turn device pixels into parent texels — which is why the
/// capture adopts the parent's grid rather than the copy adopting a ratio.
///
/// `None` when the region falls outside the parent, or lands on nothing once both grids are
/// clamped to it.
pub(crate) fn capture_window(
    region: &ResolvedRect,
    parent: LayerTarget,
    capture: (u32, u32),
) -> Option<CaptureWindow> {
    let q = parent.resolution();
    let at = |device: f32, origin: f32| ((device - origin) * q).round().max(0.0) as u32;
    let x = at(region.x, parent.origin.x);
    let y = at(region.y, parent.origin.y);
    // The far edge is rounded on its own, so a fractional rect keeps its coverage rather than
    // losing a column to two truncations of one number.
    let limit = |texels: u32| texels.min(parent.width).min(capture.0);
    let limit_y = |texels: u32| texels.min(parent.height).min(capture.1);
    let right = limit(at(region.right(), parent.origin.x));
    let bottom = limit_y(at(region.bottom(), parent.origin.y));
    let extent = (right.saturating_sub(x), bottom.saturating_sub(y));
    (extent.0 > 0 && extent.1 > 0).then_some(CaptureWindow {
        origin: (x, y),
        extent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode::foundation::{Point, ResolvedRect};

    /// A region-sized parent: `device` px of device space, `q` texels each.
    fn parent(x: f32, y: f32, device: (f32, f32), q: f32) -> LayerTarget {
        LayerTarget {
            origin: Point::new(x, y),
            width: (device.0 * q).round() as u32,
            height: (device.1 * q).round() as u32,
            device_width: device.0,
            device_height: device.1,
        }
    }

    fn capture_of(p: LayerTarget) -> (u32, u32) {
        (p.width, p.height)
    }

    #[test]
    fn the_window_is_the_region_in_the_parents_grid() {
        let p = parent(0.0, 0.0, (320.0, 200.0), 1.0);
        let window = capture_window(&ResolvedRect::new(0.0, 0.0, 320.0, 200.0), p, capture_of(p))
            .expect("a full-surface region fills the capture");
        assert_eq!(window.origin, (0, 0));
        assert_eq!(window.extent, (320, 200));

        // Offset by the parent's origin, and clamped to it.
        let p = parent(80.0, 50.0, (160.0, 100.0), 1.0);
        let window = capture_window(&ResolvedRect::new(80.0, 50.0, 160.0, 100.0), p, capture_of(p))
            .expect("a region equal to the parent fills it");
        assert_eq!(window.extent, (160, 100));
        assert!(capture_window(
            &ResolvedRect::new(0.0, 0.0, 40.0, 40.0),
            p,
            capture_of(p)
        )
        .is_none(), "a region entirely above and left of the parent covers nothing");
    }

    /// The defect this replaced: the window was independent of the ratio.
    ///
    /// The same *device* region has to occupy `q` texels per device pixel in the capture, because
    /// that is what the capture now holds. Clamping the device extent against the texel count --
    /// which is what it did -- gave the same window at every ratio, and a `0.5x` parent filled a
    /// quarter of its capture from the wrong pixels.
    #[test]
    fn the_same_device_region_scales_with_the_parents_ratio() {
        let region = ResolvedRect::new(80.0, 50.0, 160.0, 100.0);
        let window = |q: f32| {
            let p = parent(0.0, 0.0, (320.0, 200.0), q);
            capture_window(&region, p, capture_of(p)).expect("inside the parent")
        };
        let native = window(1.0);
        assert_eq!(native.extent, (160, 100));
        assert_eq!(native.origin, (80, 50));
        let half = window(0.5);
        assert_eq!(
            half.extent,
            (80, 50),
            "half the texels per device pixel is half the window"
        );
        assert_eq!(half.origin, (40, 25));
        let double = window(2.0);
        assert_eq!(double.extent, (320, 200));
        assert_eq!(double.origin, (160, 100));
    }

    /// A capture clamped by its own texture, not only by the parent's.
    ///
    /// The two are equal by construction, and the min over both is what keeps a recycled slot
    /// sized for another parent from copying past its own edge.
    #[test]
    fn the_window_never_exceeds_the_capture_it_fills() {
        let p = parent(0.0, 0.0, (320.0, 200.0), 1.0);
        let window = capture_window(&ResolvedRect::new(0.0, 0.0, 320.0, 200.0), p, (100, 60))
            .expect("the capture overlaps the region");
        assert_eq!(window.extent, (100, 60));
    }
}
