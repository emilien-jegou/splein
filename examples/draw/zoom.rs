// Responsibility: The board's zoom — the target the controls compound on, the spring the camera
// follows, and the viewport point a zoom keeps still.

//! A wheel notch, a pinch and a button are the same operation: *scale the view about a point that
//! must not move*. What differs is only the point — the pointer for a wheel or a pinch, the board's
//! centre for a button — and the pace, which is why the point is state here and the pace is a spring.
//!
//! Two values, deliberately apart. `target` is what a control writes, and it compounds: three fast
//! presses are `STEP³`, not three times whatever fraction the previous one had reached. `live` is
//! the spring, and it is what the camera follows; retargeting mid-flight hands the spring a new goal
//! from its own position and velocity, which is what makes the fourth press land on the same curve as
//! the first instead of restarting it.

use riode::prelude::*;
use riode::reactive::Animated;

/// One `+`, one `-`, and one wheel notch, as a factor.
pub const STEP: f32 = 1.25;

/// What a zoom settles between: past the top the dot grid is a solid field, below the bottom the
/// board is a rectangle of pixels.
const RANGE: (f32, f32) = (0.05, 32.0);

/// The handle the page's controls share.
///
/// Cheap to clone — four signals — and carries the camera itself so every entry point can write the
/// projection without the caller assembling one.
#[derive(Clone)]
pub struct Zoom {
    target: Signal<f32>,
    live: Animated,
    anchor: Signal<Point>,
}

impl Zoom {
    /// Retargets by a factor, keeping `at` (a point in the plane's own pixels) where it is on screen.
    pub fn by(&self, factor: f32, at: Point) {
        self.to(self.target.get() * factor, at);
    }

    /// Retargets to an absolute zoom, keeping `at` still while it gets there.
    pub fn to(&self, zoom: f32, at: Point) {
        let zoom = zoom.clamp(RANGE.0, RANGE.1);
        self.anchor.set(at);
        self.target.set(zoom);
        self.live.set(zoom);
    }

    /// Returns to `zoom` about `at` at once, with no glide — the reset, which is the one zoom that is
    /// not a movement but a statement of where the view *is*.
    pub fn land(&self, zoom: f32, at: Point) {
        let zoom = zoom.clamp(RANGE.0, RANGE.1);
        self.anchor.set(at);
        self.target.set(zoom);
        self.live.jump_to(zoom);
    }

    /// The zoom the controls are heading for, as the percentage the bar shows.
    ///
    /// The target and not the animated value: a label that counted up while the spring ran would be
    /// reporting the motion rather than the answer.
    pub fn percent(&self) -> String {
        format!("{:.0}%", self.target.get() * 100.0)
    }
}

/// The page's zoom, and the one effect that projects it onto the camera.
///
/// The effect redraws the projection rather than animating the camera directly: every frame the
/// spring moves, the camera is re-placed so `anchor` stays put *in the camera as it is now*, which is
/// also why a pan mid-zoom is not undone — the pan moved the camera, the next step scales the moved
/// one about the same screen point, and the two compose the way a hand expects.
pub fn use_zoom(camera: Signal<Camera>) -> Zoom {
    let target = use_signal(1.0f32);
    let anchor = use_signal(Point::ZERO);
    let live = use_hook(|| {
        Spring::from_feel(0.0, 0.3)
            .expect("a critically damped 300 ms spring is a valid feel")
            .animate(1.0)
    });
    let follower = live.clone();
    use_effect(move || {
        let want = follower.get();
        let cam = camera.get();
        let ratio = want / cam.zoom;
        if (ratio - 1.0).abs() > 1e-4 {
            camera.set(cam.zoom_at(anchor.get(), ratio));
        }
        || {}
    });
    Zoom {
        target,
        live,
        anchor,
    }
}
