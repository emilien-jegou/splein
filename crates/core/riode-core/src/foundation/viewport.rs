// Responsibility: The window a frame is laid out in — its size, its density, and the band a
// platform reserves — as one value a view can read.
// Single responsibility: The four facts a responsive decision needs, captured at one moment.

use super::edges::Edges;

/// The window's own geometry, as a view reads it.
///
/// Not `Size`, which is the *sizing intent* enum (`Fixed`, `Fill`, …): this is a measurement of the
/// window, and the two would collide the moment a view wanted to say `w={win.w}`. The four fields
/// travel together because they are read at the same moment from the same fact — a layout that asks
/// how wide it is almost always also wants to know whether a pixel is a pixel, and whether a notch
/// eats the top.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Viewport {
    /// Logical width in px: the unit layout runs in.
    pub w: f32,
    /// Logical height in px.
    pub h: f32,
    /// Device pixels per logical px. `1.0` on a plain display, `2.0` on a retina one — so a hairline
    /// can be `1.0 / viewport.scale` logical px instead of a guessed constant.
    pub scale: f32,
    /// The band the platform reserves: a notch, a status bar, a home indicator, in logical px.
    ///
    /// Zero everywhere the platform reserves nothing, which is most desktops, so a layout that pads
    /// by it costs nothing where there is nothing to avoid.
    pub safe: Edges<f32>,
}

impl Viewport {
    /// No window yet: zero size, one pixel per pixel, no insets.
    ///
    /// The shape a view sees before the first frame, so a hook never has to answer `Option`.
    pub const ZERO: Self = Self {
        w: 0.0,
        h: 0.0,
        scale: 1.0,
        safe: Edges {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        },
    };

    /// A window of `w`×`h` logical px at `scale`, with nothing reserved.
    pub fn new(w: f32, h: f32, scale: f32) -> Self {
        Self {
            w,
            h,
            scale: if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            },
            safe: Edges::builder()
                .top(0.0)
                .right(0.0)
                .bottom(0.0)
                .left(0.0)
                .build(),
        }
    }

    /// The same window with a reserved band.
    pub fn with_safe(mut self, safe: Edges<f32>) -> Self {
        self.safe = safe;
        self
    }
}

impl Default for Viewport {
    fn default() -> Self {
        Self::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_window_still_states_its_density() {
        // `1.0` rather than `0.0`: a view dividing by the scale before the first frame must not
        // produce an infinity, and a zero-density window is not a thing.
        assert_eq!(Viewport::ZERO.scale, 1.0);
        assert_eq!(Viewport::new(0.0, 0.0, 0.0).scale, 1.0);
        assert_eq!(Viewport::new(10.0, 10.0, f32::NAN).scale, 1.0);
    }

    #[test]
    fn the_reserved_band_rides_along() {
        let viewport = Viewport::new(390.0, 844.0, 3.0).with_safe(
            Edges::builder()
                .top(47.0)
                .right(0.0)
                .bottom(34.0)
                .left(0.0)
                .build(),
        );
        assert_eq!(viewport.safe.top, 47.0);
        assert_eq!(viewport.safe.bottom, 34.0);
        assert_eq!(viewport.scale, 3.0);
    }
}
