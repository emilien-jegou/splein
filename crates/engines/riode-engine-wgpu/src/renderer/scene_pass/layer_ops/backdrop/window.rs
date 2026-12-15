// Responsibility: The texel window a capture's copy fills, in the grid it shares with its parent.

use super::super::super::imports::{texel, LayerTarget, ResolvedRect, Rounding};

/// A `copy_texture_to_texture` extent, and where it lands on both sides of the copy.
///
/// Two origins, because a capture is no longer the whole parent: it is a rect *inside* the
/// parent, so a device position is one texel in the parent's grid and a different one in the
/// capture's. They are on the same lattice — a capture's origin is a whole number of texels from
/// the parent's — so the extent is one number and the two ends stay in step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CaptureWindow {
    /// Where the window starts in the parent target.
    pub(crate) source: (u32, u32),
    /// Where it starts in the capture.
    pub(crate) destination: (u32, u32),
    pub(crate) extent: (u32, u32),
}

/// The window `region` (device space) occupies in a capture laid over `parent`'s grid.
///
/// Both ends are read in the parent's texel grid, which is the grid the capture shares: a copy
/// cannot resample, so the capture adopts the parent's ratio rather than the copy adopting one.
/// `capture` is the allocation the snapshot lives in — its own origin and its own extent, which
/// is what makes a region-sized snapshot possible at all.
///
/// `None` when the region falls outside the parent, or lands on nothing once both grids are
/// clamped to it.
pub(crate) fn capture_window(
    region: &ResolvedRect,
    parent: LayerTarget,
    capture: LayerTarget,
) -> Option<CaptureWindow> {
    let q = parent.resolution();
    let at = |device: f32, origin: f32| texel::offset((device - origin) * q, Rounding::Nearest);
    let source = (at(region.x, parent.origin.x), at(region.y, parent.origin.y));
    let destination = (
        at(region.x, capture.origin.x),
        at(region.y, capture.origin.y),
    );
    // The far edge is rounded on its own, so a fractional rect keeps its coverage rather than
    // losing a column to two truncations of one number.
    let right = at(region.right(), parent.origin.x).min(parent.width);
    let bottom = at(region.bottom(), parent.origin.y).min(parent.height);
    // Clamped by the capture's own extent as well: the two are equal in reach by construction, and
    // the min over both is what keeps a recycled slot sized for another parent inside its edge.
    let width = right
        .saturating_sub(source.0)
        .min(capture.width.saturating_sub(destination.0));
    let height = bottom
        .saturating_sub(source.1)
        .min(capture.height.saturating_sub(destination.1));
    (width > 0 && height > 0).then_some(CaptureWindow {
        source,
        destination,
        extent: (width, height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use riode_core::foundation::{Point, ResolvedRect};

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

    /// The whole parent, which is what a snapshot used to be.
    fn capture_of(p: LayerTarget) -> LayerTarget {
        p
    }

    /// A capture covering `device` px from `(x, y)`, the way `capture_target` lays one out.
    fn capture_at(x: f32, y: f32, device: (f32, f32), q: f32) -> LayerTarget {
        parent(x, y, device, q)
    }

    #[test]
    fn the_window_is_the_region_in_the_parents_grid() {
        let p = parent(0.0, 0.0, (320.0, 200.0), 1.0);
        let window = capture_window(
            &ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(320.0)
                .height(200.0)
                .build(),
            p,
            capture_of(p),
        )
        .expect("a full-surface region fills the capture");
        assert_eq!(window.source, (0, 0));
        assert_eq!(window.destination, (0, 0));
        assert_eq!(window.extent, (320, 200));

        // Offset by the parent's origin, and clamped to it.
        let p = parent(80.0, 50.0, (160.0, 100.0), 1.0);
        let window = capture_window(
            &ResolvedRect::builder()
                .x(80.0)
                .y(50.0)
                .width(160.0)
                .height(100.0)
                .build(),
            p,
            capture_of(p),
        )
        .expect("a region equal to the parent fills it");
        assert_eq!(window.extent, (160, 100));
        assert!(
            capture_window(
                &ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(40.0)
                    .height(40.0)
                    .build(),
                p,
                capture_of(p)
            )
            .is_none(),
            "a region entirely above and left of the parent covers nothing"
        );
    }

    /// The defect this replaced: the window was independent of the ratio.
    ///
    /// The same *device* region has to occupy `q` texels per device pixel in the capture, because
    /// that is what the capture now holds. Clamping the device extent against the texel count --
    /// which is what it did -- gave the same window at every ratio, and a `0.5x` parent filled a
    /// quarter of its capture from the wrong pixels.
    #[test]
    fn the_same_device_region_scales_with_the_parents_ratio() {
        let region = ResolvedRect::builder()
            .x(80.0)
            .y(50.0)
            .width(160.0)
            .height(100.0)
            .build();
        let window = |q: f32| {
            let p = parent(0.0, 0.0, (320.0, 200.0), q);
            capture_window(&region, p, capture_of(p)).expect("inside the parent")
        };
        let native = window(1.0);
        assert_eq!(native.extent, (160, 100));
        assert_eq!(native.source, (80, 50));
        let half = window(0.5);
        assert_eq!(
            half.extent,
            (80, 50),
            "half the texels per device pixel is half the window"
        );
        assert_eq!(half.source, (40, 25));
        let double = window(2.0);
        assert_eq!(double.extent, (320, 200));
        assert_eq!(double.source, (160, 100));
    }

    /// A capture clamped by its own texture, not only by the parent's.
    ///
    /// The two are equal by construction, and the min over both is what keeps a recycled slot
    /// sized for another parent from copying past its own edge.
    #[test]
    fn the_window_never_exceeds_the_capture_it_fills() {
        let p = parent(0.0, 0.0, (320.0, 200.0), 1.0);
        let capture = LayerTarget {
            width: 100,
            height: 60,
            ..p
        };
        let window = capture_window(
            &ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(320.0)
                .height(200.0)
                .build(),
            p,
            capture,
        )
        .expect("the capture overlaps the region");
        assert_eq!(window.extent, (100, 60));
    }

    /// A capture that is a *rect* of the parent rather than all of it.
    ///
    /// The two ends are different texels of the same lattice: the region is at `(200, 120)` in the
    /// parent and at `(0, 0)` in a capture that starts there, and one extent covers both. This is
    /// the whole point of a region-sized snapshot — before it, a card's capture was the surface and
    /// every window was the same window at both ends.
    #[test]
    fn a_rect_sized_capture_copies_from_an_offset_into_its_own_origin() {
        let p = parent(0.0, 0.0, (1024.0, 760.0), 1.0);
        let capture = capture_at(192.0, 128.0, (384.0, 256.0), 1.0);
        let window = capture_window(
            &ResolvedRect::builder()
                .x(200.0)
                .y(140.0)
                .width(300.0)
                .height(200.0)
                .build(),
            p,
            capture,
        )
        .expect("inside both");
        assert_eq!(window.source, (200, 140), "the parent's own texel");
        assert_eq!(
            window.destination,
            (8, 12),
            "and the capture's, which starts at 192,128"
        );
        assert_eq!(window.extent, (300, 200));
    }
}
