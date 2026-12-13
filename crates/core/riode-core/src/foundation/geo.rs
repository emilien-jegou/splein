// Single responsibility: the Chain-spec `Geo` — the CPU-resolved
//
// One struct, one home. Stamped at layout/tick from the node's actual
// bounds; every per-frame restamp flows through the same invalidation
// path as every other prop. Material closures read it —
// `surface=[|geo: &Geo| …]` — and compile GPU-uniform *data*; the
// shader never changes per composition. Branching on geometry is a
// plain Rust `if` inside the closure, not a value language:
//
// ```ignore
// surface=[|geo: &Geo| {
// }]
// ```
//
// Prohibited bug class (plan Part 3): caching any Geo-derived number
// keyed off anything other than the current layout tick — there is no
// "resolved at first render" geometry. `Geo` owns no cache, Weak, or
// signal: it is a plain value the emitter re-derives every frame, and
// closures re-compile their stage data through it.

use super::geometry::Point;

/// The geometry snapshot a material stage compiles against: size, the
/// resolved per-corner radii, and the superellipse exponent — all in
/// logical px, plain data, `Copy`.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct Geo {
    /// The node's actual layout width / height (logical px).
    pub size: [f32; 2],
    /// Resolved corner radii (tl, tr, br, bl) — the W3C resolution of
    /// the node's declared corners, each capped at half the shorter
    /// side, in logical px. Pill ⇄ asymmetric transitions re-resolve
    /// this per frame; the 4-corner SDF consumes it directly.
    pub corners: [f32; 4],
    /// Superellipse exponent of the shape (0 = use the engine global).
    pub exponent: f32,
    /// The surface's device scale factor — `1px` is `1 / density` points.
    ///
    /// It is here because a *device* unit cannot be resolved anywhere earlier: a stroke written
    /// `1px` is one pixel of whatever display the app is on, and the display is not known until the
    /// frame is being compiled. `1.0` is the honest default for a `Geo` that came from layout alone
    /// — a caller that paints must stamp the real number, or a hairline is a point.
    pub density: f32,
}

impl Geo {
    /// A snapshot from the node's actual bounds. `corners` should come
    /// from the same resolution the renderer performs (W3C resolve +
    /// half-side cap) so closures author against the drawn silhouette.
    pub fn new(width: f32, height: f32, corners: [f32; 4], exponent: f32) -> Self {
        Self {
            size: [width, height],
            corners,
            exponent,
            density: 1.0,
        }
    }

    /// The same geometry, told what the surface's scale is.
    ///
    /// A builder rather than a fifth argument because nearly every `Geo` in the tree is a *size*:
    /// layout, measurement and hit-testing never need the density, and only the frame that is about
    /// to paint does.
    pub fn with_density(mut self, density: f32) -> Self {
        self.density = if density.is_finite() && density > 0.0 {
            density
        } else {
            1.0
        };
        self
    }

    /// Width / height in logical px.
    pub fn width(&self) -> f32 {
        self.size[0]
    }

    pub fn height(&self) -> f32 {
        self.size[1]
    }

    /// Half the shorter side — the band/frost size unit the Chain spec
    /// fits against (`band = geo.half_min() * 0.35`).
    pub fn half_min(&self) -> f32 {
        self.size[0].min(self.size[1]) / 2.0
    }

    /// Aspect ratio (width / height), clamped away from 0.
    pub fn aspect(&self) -> f32 {
        self.size[1].max(1e-6) / self.size[0].max(1e-6)
    }

    /// Whether `point`, in the box's own frame (origin at its top-left corner), falls inside the
    /// silhouette this geometry describes.
    ///
    /// This is the CPU twin of the corner SDF the shape passes run: `q = |p| - half + r`, then the
    /// signed distance is the p-norm of the outside part plus the inside part minus `r`, and the
    /// point is in when that distance is not positive. One function covers a rectangle (`r = 0`), a
    /// circle, four different corners and a superellipse, because those are the same formula with
    /// different inputs — the same reason the renderers do not ask what shape class is in the slot.
    ///
    /// The radius is capped at half the shorter side here as well. A declared radius larger than
    /// that is drawn as a capsule, so a hit test that used the declared number would claim pixels
    /// the paint never covers.
    pub fn contains_point(&self, point: Point) -> bool {
        let half = [self.size[0] / 2.0, self.size[1] / 2.0];
        if half[0] <= 0.0 || half[1] <= 0.0 {
            return false;
        }
        // The box's own frame: the shader measures from the centre, so do the same.
        let p = [point.x - half[0], point.y - half[1]];
        // The quadrant picks the corner radius, exactly as the shaders do. `y` grows downward, so
        // the top-left corner is the negative-negative quadrant.
        let declared = match (p[0] > 0.0, p[1] > 0.0) {
            (false, false) => self.corners[0],
            (true, false) => self.corners[1],
            (true, true) => self.corners[2],
            (false, true) => self.corners[3],
        };
        let r = declared.clamp(0.0, half[0].min(half[1]));
        let q = [
            p[0].abs() - half[0] + r,
            p[1].abs() - half[1] + r,
        ];
        let outside = [q[0].max(0.0), q[1].max(0.0)];
        // A corner exponent below a circle is not a shape the shaders can express either: they
        // clamp the same way, so a hit test that did not would disagree with the paint.
        let exponent = if self.exponent <= 0.0 {
            2.0
        } else {
            self.exponent.max(1.0)
        };
        let reach = if (exponent - 2.0).abs() < f32::EPSILON {
            (outside[0] * outside[0] + outside[1] * outside[1]).sqrt()
        } else {
            (outside[0].powf(exponent) + outside[1].powf(exponent)).powf(1.0 / exponent)
        };
        let inside = q[0].max(q[1]).min(0.0);
        reach + inside - r <= 0.0
    }

    /// Whether the shape renders as a capsule/pill: every corner at the
    /// cap (half the shorter side). Radius is static at the DSL (H2);
    /// it is *geometry* per frame here because width signals drive it.
    pub fn is_capsule(&self) -> bool {
        let cap = self.size[0].min(self.size[1]) / 2.0;
        self.corners.iter().all(|c| *c >= cap.max(0.0) - 1e-3)
    }
}

#[cfg(test)]
#[path = "geo_tests.rs"]
mod tests;
