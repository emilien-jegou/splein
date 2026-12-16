// Responsibility: A plane's pure projection — the world point it looks at, its scale, the conversions.

//! The camera is a **value**, not a handle.
//!
//! A `ScrollHandle` carries an axes store, a listener table and clamp state, which is why it is a
//! type. A camera is two numbers, so it saves, restores, interpolates and animates for free — and it
//! is a `Signal`, which means two planes can share one.
//!
//! # The projection
//!
//! ```text
//! viewport_px = (world − origin) · zoom
//! ```
//!
//! The origin is the world point at the viewport's **top-left** corner, not its centre. That is what
//! makes [`Camera::IDENTITY`] the identity: a static `<plane w=800 h=600>` with a child at `x=20`
//! paints that child twenty pixels in from the corner, the same picture ordinary layout would give.
//! A centre-based camera would put the world origin in the middle of the plane, so "identity" would
//! not be one, and the commonest canvas in the DSL would start with its content half off-screen.
//!
//! The trade is explicit: centring on resize is a policy of the *plane's navigation*, not a property
//! of this value.
//!
//! # Precision
//!
//! `origin` is `f64` because it is the only coordinate in the system that grows without limit —
//! layout holds `x`/`y` as parent-relative insets, so magnitude exists here and nowhere else. Two
//! conversions are `f64` in and `f32` out: the subtraction happens before the cast, which is the
//! rebase, and it is why a picture at world 10⁸ is as sharp as one at world 0.

use super::geometry::{Point, ResolvedRect};
use super::world::{WorldPoint, WorldRect};

/// The nearest multiple of [`REBASE_QUANTUM`].
///
/// *Nearest*, not `floor`. Floored, an origin of `-0.5` puts the base at `-131072` while an origin of
/// `0.5` puts it at `0` — so crossing the world origin jumps every local coordinate in the plane by a
/// whole quantum, and anything that states a local coordinate without being rebased (the grid's own
/// `left`, a view's conversion) lands 131072 units away. Rounded to nearest, the base is always within
/// half a quantum of the origin and it stays put while the camera moves across the origin itself.
fn nearest_quantum(value: f64) -> f64 {
    (value / REBASE_QUANTUM).round() * REBASE_QUANTUM
}

/// How far a plane's local coordinates may drift from world coordinates before the base moves.
///
/// A power of two, because the rebased coordinates are what `f32` holds: at `2¹⁷` world units the
/// spacing of the rebased number is `2⁻⁷` of a pixel at 8× zoom, and a pan of `2¹⁷` units is a
/// relayout a document crosses a handful of times in its lifetime. Small enough to keep precision,
/// large enough that panning does not re-place the document.
pub const REBASE_QUANTUM: f64 = 131_072.0;

/// Where a plane is looking: a world origin and a scale.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Camera {
    /// The world point at the viewport's top-left corner.
    pub origin: WorldPoint,
    /// Screen pixels per world unit.
    pub zoom: f32,
}

impl Camera {
    /// The identity projection: world coordinates *are* viewport coordinates.
    ///
    /// A static plane starts here, and it is genuinely the identity transform — which is the whole
    /// reason the origin is a corner and not a centre.
    pub const IDENTITY: Self = Self {
        origin: WorldPoint::ZERO,
        zoom: 1.0,
    };

    /// The identity placed on a zoom, for a preview that is projected but never panned.
    ///
    /// Not `const` for one reason: a scale that cannot be divided by is refused here, so that the
    /// value an app reads back off [`Camera::zoom`] — a percentage label, a ladder bucket — is the
    /// same number the projection used.
    #[must_use]
    #[inline(always)]
    pub fn from_zoom(zoom: f32) -> Self {
        Self {
            origin: WorldPoint::ZERO,
            zoom: sanitised(zoom),
        }
    }

    /// The identity placed on an origin.
    #[must_use]
    #[inline(always)]
    pub fn with_origin(self, origin: WorldPoint) -> Self {
        Self { origin, ..self }
    }

    /// This camera at another scale. A non-positive scale is refused rather than silently accepted,
    /// because every conversion divides by it.
    #[must_use]
    #[inline(always)]
    pub fn with_zoom(self, zoom: f32) -> Self {
        Self {
            zoom: sanitised(zoom),
            ..self
        }
    }

    /// The scale as the `f64` the conversions compute in.
    #[must_use]
    #[inline(always)]
    fn scale(self) -> f64 {
        f64::from(sanitised(self.zoom))
    }

    /// Whether both coordinates and the scale are finite — what a plane refuses to project from.
    #[must_use]
    #[inline(always)]
    pub fn is_finite(self) -> bool {
        self.origin.x.is_finite() && self.origin.y.is_finite() && self.zoom.is_finite()
    }

    /// A world point as a viewport coordinate.
    ///
    /// The subtraction runs in `f64` and the cast comes after it: that ordering *is* the rebase, and
    /// it keeps `f32` spacing at pixel scale however far from the origin the point sits.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a viewport coordinate is a pixel; the world magnitude was subtracted first"
    )]
    #[inline]
    pub fn to_viewport(self, world: WorldPoint) -> Point {
        let scale = self.scale();
        Point::new(
            ((world.x - self.origin.x) * scale) as f32,
            ((world.y - self.origin.y) * scale) as f32,
        )
    }

    /// A viewport coordinate as a world point — the inverse of [`Camera::to_viewport`].
    #[must_use]
    #[inline]
    pub fn to_world(self, at: Point) -> WorldPoint {
        let scale = self.scale();
        WorldPoint::new(
            self.origin.x + f64::from(at.x) / scale,
            self.origin.y + f64::from(at.y) / scale,
        )
    }

    /// This camera zoomed by `factor` about `at`, which stays under the same pixel.
    ///
    /// `at` is in **viewport** coordinates, so this stays pure: a caller holding a window point
    /// converts it with the plane's box first, and a caller holding a viewport point needs nothing
    /// else. That split is deliberate — the camera operation takes the camera it replaces, so
    /// consecutive input events compose instead of each reading a stale snapshot.
    ///
    /// A non-positive factor, or one that would leave the scale non-positive, is refused.
    #[must_use]
    pub fn zoom_at(self, at: Point, factor: f32) -> Self {
        let zoom = sanitised(self.zoom * factor);
        if zoom == self.zoom {
            return self;
        }
        let anchor = self.to_world(at);
        let scale = f64::from(zoom);
        Self {
            origin: WorldPoint::new(
                anchor.x - f64::from(at.x) / scale,
                anchor.y - f64::from(at.y) / scale,
            ),
            zoom,
        }
    }

    /// The matrix a plane carries, in the form a node stores: local point → parent pixel, *before*
    /// [`LayoutNode::effective_transform`] applies its linear part about the box centre.
    ///
    /// Wanted on screen is [`Camera::to_viewport`]: `(p − origin) · zoom`. The engine applies a node's
    /// linear part about its box centre (`tx_eff = tx + c − a·c`, `c = size / 2`), so the translate
    /// here restates the origin term *and* cancels that fold —
    /// `tx = (zoom − 1)·c − origin·zoom`. A matrix that skipped the correction would land everything
    /// `c·(1 − zoom)` off: invisible at 100 %, drifting further the more the plane zooms.
    ///
    /// The origin term is `(rebase − origin) · zoom`, not `−origin · zoom`: a plane's local
    /// coordinates are measured from [`Camera::rebase`], which keeps both halves of the sum small.
    /// Without it the two `f32`s being added are `10⁸` and `−10⁸`, and their sum is off by the
    /// spacing of whichever is larger.
    ///
    /// This is the one place that arithmetic lives. A view that writes the transform itself gets it
    /// wrong in exactly this way, which is why `examples/draw` carried a hand-written copy until the
    /// plane existed.
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a viewport coordinate is a pixel; the world magnitude was multiplied in f64 first"
    )]
    #[inline]
    pub fn plane_transform(self, size: (f32, f32)) -> crate::foundation::transform::Transform {
        let scale = self.scale();
        let half_w = f64::from(size.0) * 0.5;
        let half_h = f64::from(size.1) * 0.5;
        let rebase = self.rebase();
        crate::foundation::transform::Transform {
            a: self.zoom,
            b: 0.0,
            c: 0.0,
            d: self.zoom,
            tx: ((scale - 1.0) * half_w + (rebase.x - self.origin.x) * scale) as f32,
            ty: ((scale - 1.0) * half_h + (rebase.y - self.origin.y) * scale) as f32,
        }
    }

    /// The world point a plane's local coordinates are measured from — the origin, rounded down to a
    /// multiple of [`REBASE_QUANTUM`].
    ///
    /// This is what bounds the magnitude of every `f32` a plane's subtree holds. A `<node>` at world
    /// `10⁸` is placed at `10⁸ − rebase`, which is a number the size of the viewport rather than the
    /// size of the document, so `f32` spacing there is a ten-thousandth of a pixel instead of eight.
    ///
    /// The quantisation is not cosmetic: a rebase that tracked the origin exactly would change on
    /// every pan frame, so every `<node>` in the plane would be re-placed on every pan frame. Rounded
    /// down, the base holds still while the camera moves within a quantum and moves once when it
    /// leaves it — one relayout of the plane's nodes per [`REBASE_QUANTUM`] units of travel.
    #[must_use]
    #[inline]
    pub fn rebase(self) -> WorldPoint {
        WorldPoint::new(
            nearest_quantum(self.origin.x),
            nearest_quantum(self.origin.y),
        )
    }

    /// The world rect a viewport of this size is showing — what a mount window and a minimap read.
    #[must_use]
    #[inline]
    pub fn visible_world(self, viewport: ResolvedRect) -> WorldRect {
        let scale = self.scale();
        WorldRect::new(
            self.origin.x + f64::from(viewport.x) / scale,
            self.origin.y + f64::from(viewport.y) / scale,
            f64::from(viewport.width) / scale,
            f64::from(viewport.height) / scale,
        )
    }
}

/// A scale that can be divided by.
///
/// A zero or negative zoom would make every conversion infinite, and a camera that answered `inf`
/// would corrupt a pane rather than refuse a value. The floor is the smallest positive `f32`, so a
/// camera built from nonsense still projects something finite.
///
/// Both constructors go through this, so the number stored and the number projected are the same
/// one; [`Camera::scale`] applies it again only so a struct literal cannot divide by zero.
#[must_use]
#[inline(always)]
fn sanitised(zoom: f32) -> f32 {
    if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        f32::MIN_POSITIVE
    }
}
