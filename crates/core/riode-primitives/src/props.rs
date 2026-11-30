// Responsibility: Defines shader-owned named props and maps them into paint chains.
//! Named props for group paint and subtree composition.
//!
//! Marker types are imported into scope and named by `view!`, e.g.
//! `use riode_primitives::props::*;`.

use crate::primitives::stroke::{OutsetStroke, Stroke};
use crate::primitives::{Blend, Blur};
use crate::primitives::Fill;
use crate::primitives::Opacity;
use crate::primitives::Shadow;
use crate::primitives::Squircle;
use riode::dsl::ApplyGroupProp;
use riode::foundation::{BlendMode, Color, LayerPaint};
use riode::impl_chain_group_prop;
use riode_elements_macros::ViewProps;

pub use crate::primitives::fill::fill;
pub use crate::primitives::glass::glass;
pub use crate::primitives::shapes::rounded_rect::rounded;
pub use crate::primitives::shapes::squircle::squircle;

/// The field shorthand behind `name={{ … }}` in a view: one macro per attribute that has one.
///
/// `view!` lowers the braces to `::riode_primitives::props::shorthand::<name>!(…)` and stops
/// there. The attribute's own module owns the fields, their aliases and their types, so a
/// primitive that grows a shorthand adds it here and no macro code changes.
pub mod shorthand {
    pub use crate::glass_shorthand as glass;
}

/// A subtree composite blend mode.
#[derive(Clone, ViewProps)]
#[prop(name = blend, order = 700, ctor = new, args = BlendMode)]
pub struct BlendProp(Blend);

impl BlendProp {
    pub fn new(mode: BlendMode) -> Self {
        Self(Blend::new(mode))
    }
}

impl_chain_group_prop!(BlendProp, composite);

/// Cuts the subtree by a mask (II.10.2): coverage that multiplies what the node paints.
///
/// The value is the mask itself rather than a single stage, because the boolean operators only
/// mean anything as a combination: `mask={Mask::new(MaskBox::new(24.0)).subtract(MaskBand::new(0.6, 40.0))}`.
#[derive(Clone, ViewProps)]
#[prop(name = mask, order = 750, ctor = new, args = riode::foundation::Mask)]
pub struct MaskProp(riode::foundation::Mask);

impl MaskProp {
    pub fn new(value: riode::foundation::Mask) -> Self {
        Self(value)
    }
}

impl ApplyGroupProp for MaskProp {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.mask = Some(self.0);
    }
}

/// Multiplies the alpha of the completed subtree.
#[derive(Clone, ViewProps)]
#[prop(name = opacity, order = 800, ctor = new, args = f32)]
pub struct OpacityProp(Opacity);

impl OpacityProp {
    pub fn new(value: f32) -> Self {
        Self(Opacity::new(value))
    }
}

impl_chain_group_prop!(OpacityProp, composite);

/// A border stage applied above a group's children.
#[derive(Clone, ViewProps)]
#[prop(name = stroke, order = 900, ctor = new, args = (f32, Color))]
pub struct StrokeProp(Stroke);

impl StrokeProp {
    pub fn new(width: f32, color: Color) -> Self {
        Self(Stroke::new(width, color))
    }
}

impl_chain_group_prop!(StrokeProp, after_children);

/// A fill contribution with explicit alpha, exposed as `glass_tint`.
#[derive(Clone, ViewProps)]
#[prop(name = glass_tint, order = 200, ctor = new, args = (u32, f32))]
pub struct GlassTint(Fill);

impl GlassTint {
    pub fn new(color: u32, alpha: f32) -> Self {
        Self(Fill::new(Color::from(color).with_alpha(alpha)))
    }
}

impl ApplyGroupProp for GlassTint {
    fn apply_group(self, paint: &mut LayerPaint) {
        self.0.apply_group(paint);
    }
}

/// Squircle geometry with an explicit superellipse exponent.
#[derive(Clone, ViewProps)]
#[prop(
    name = superellipse,
    order = 0,
    ctor = new,
    args = (f32, f32),
    exclusive = "shape"
)]
pub struct Superellipse(Squircle);

impl Superellipse {
    pub fn new(radius: f32, exponent: f32) -> Self {
        Self(Squircle::with_exponent(radius, exponent))
    }
}

impl ApplyGroupProp for Superellipse {
    fn apply_group(self, paint: &mut LayerPaint) {
        self.0.apply_group(paint);
    }
}

/// A backdrop blur, reachable as `blur=8`.
///
/// `Blur` is a backdrop pass — `Needs::backdrop`, its own WGSL, a capture pyramid — that no RSX
/// could reach: `composite={Blur::new(8.0)}` was the only spelling, and a reader looking for the
/// obvious name found nothing. It appends to `composite`, the slot a pass that reads the parent's
/// pixels belongs in.
#[derive(Clone, ViewProps)]
#[prop(name = blur, order = 850, ctor = new, args = f32)]
pub struct BlurProp(Blur);

impl BlurProp {
    pub fn new(sigma: f32) -> Self {
        Self(Blur::new(sigma))
    }
}

impl_chain_group_prop!(BlurProp, composite);

/// An outline that floats outside the box, reachable as `outline=2`.
///
/// `OutsetStroke` shipped with its own WGSL, its own `reach()` and an export nobody imported, so
/// every focus ring in the tree drew itself with a spread shadow instead. It appends to
/// `after_children`: a ring is drawn over the box and its contents, which is what makes it
/// legible on a filled control.
#[derive(Clone, ViewProps)]
#[prop(name = outline, order = 900, ctor = new, args = (f32, Color, f32))]
pub struct OutlineProp(OutsetStroke);

impl OutlineProp {
    pub fn new(width: f32, color: Color, gap: f32) -> Self {
        Self(OutsetStroke::new(width, color, gap))
    }
}

impl_chain_group_prop!(OutlineProp, after_children);

/// A box shadow, reachable as `shadow="0 8 32 0 #00000060"`.
///
/// The value is the CSS `box-shadow` grammar minus `inset` and multiple
/// shadows: offsets, optional spread, optional colour. `Shadow::web_like` is
/// the constructor the build-time grammar lowers to; `inset` is spelled by
/// putting the prop in the `inset` slot (`inset={ShadowProp::new(…)}`
/// composes with the box's own fill rather than replacing it).
#[derive(Clone, ViewProps)]
#[prop(name = shadow, order = 880, ctor = new, args = (f32, f32, f32, f32, Color))]
pub struct ShadowProp(Shadow);

impl ShadowProp {
    /// The build-time grammar's constructor: the CSS box-shadow offsets in
    /// one call (`shadow="0 8 32 0 #00000060"` lowers to this tuple).
    pub fn new(offset_x: f32, offset_y: f32, softness: f32, spread: f32, color: Color) -> Self {
        Self(crate::primitives::Shadow::web_like(
            offset_x, offset_y, softness, spread, color,
        ))
    }
}

impl_chain_group_prop!(ShadowProp, underlay);
