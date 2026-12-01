// Responsibility: Scroll-domain edge-band policy and velocity for drag autoscroll.

/// The zone just inside a viewport edge that already crawls.
///
/// Browsers autoscroll before the pointer leaves the viewport, allowing a slow, precise extension.
pub const EDGE_BAND: f32 = 12.0;

/// The overshoot that reaches 63% of the autoscroll speed cap.
pub const RAMP: f32 = 40.0;

/// The minimum speed when the pointer first enters an edge band.
pub const FLOOR: f32 = 20.0;

/// Sub-pixel slack below which a scroller counts as pinned at an endpoint.
pub const PINNED: f32 = 0.5;

/// Signed distance outside the crawl band: negative toward the start, positive toward the end.
pub fn overshoot(pointer: f32, start: f32, extent: f32) -> f32 {
    let lead = start + EDGE_BAND;
    let trail = start + extent - EDGE_BAND;
    let (lead, trail) = if lead <= trail {
        (lead, trail)
    } else {
        let centre = start + extent * 0.5;
        (centre, centre)
    };
    if pointer < lead {
        pointer - lead
    } else if pointer > trail {
        pointer - trail
    } else {
        0.0
    }
}

/// Signed crawl speed for an edge-band overshoot, scaled to the viewport.
///
/// The saturating exponential reaches 63% of its cap after [`RAMP`] px. The cap comes from
/// [`super::motion::AUTO_CAP`], so short and tall viewports crawl at similar rates of reading.
pub fn velocity(over: f32, viewport: f32) -> f32 {
    if over == 0.0 {
        return 0.0;
    }
    let cap = super::motion::AUTO_CAP * viewport.max(1.0);
    let ramp = cap * (1.0 - (-over.abs() / RAMP).exp());
    over.signum() * ramp.max(FLOOR.min(cap))
}

/// Whether an offset can move in the direction of `speed` without already being pinned.
pub fn can_move(offset: f32, max: f32, speed: f32) -> bool {
    if speed > 0.0 {
        offset < max - PINNED
    } else if speed < 0.0 {
        offset > PINNED
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::motion::AUTO_CAP;

    #[test]
    fn crawl_saturates_and_scales_with_the_viewport() {
        let cap = AUTO_CAP * 700.0;
        assert!((velocity(8.0, 700.0) - 114.2).abs() < 0.1);
        assert!((velocity(40.0, 700.0) - 398.2).abs() < 0.1);
        assert!((velocity(120.0, 700.0) - 598.6).abs() < 0.1);
        assert!((velocity(-40.0, 700.0) + 398.2).abs() < 0.1);
        assert!((velocity(RAMP, 700.0) / cap - 0.6321206).abs() < 1e-5);
        assert!((velocity(40.0, 1400.0) / velocity(40.0, 700.0) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn crawl_band_handles_edges_and_small_viewports() {
        assert_eq!(overshoot(200.0, 100.0, 400.0), 0.0);
        assert_eq!(overshoot(112.0, 100.0, 400.0), 0.0);
        assert_eq!(overshoot(488.0, 100.0, 400.0), 0.0);
        assert!(overshoot(106.0, 100.0, 400.0) < 0.0);
        assert!(overshoot(494.0, 100.0, 400.0) > 0.0);
        assert!(overshoot(104.0, 100.0, 20.0) < 0.0);
        assert_eq!(overshoot(110.0, 100.0, 20.0), 0.0);
        assert!(overshoot(116.0, 100.0, 20.0) > 0.0);
    }

    #[test]
    fn crawl_has_a_floor_but_never_exceeds_a_short_viewport_cap() {
        assert_eq!(velocity(0.0, 700.0), 0.0);
        assert!((velocity(0.5, 700.0) - FLOOR).abs() < 1e-3);
        assert!(velocity(20.0, 10.0) <= AUTO_CAP * 10.0 + 1e-3);
    }

    #[test]
    fn pinned_offsets_only_move_inward() {
        assert!(can_move(20.0, 100.0, 1.0));
        assert!(!can_move(99.8, 100.0, 1.0));
        assert!(can_move(20.0, 100.0, -1.0));
        assert!(!can_move(0.2, 100.0, -1.0));
        assert!(!can_move(20.0, 100.0, 0.0));
    }
}
