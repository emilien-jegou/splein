// Responsibility: Defines shader-owned named props and maps them into paint chains.
//! Named props for group paint and subtree composition.
//!
//! Marker types are imported into scope and named by `view!`, e.g.
//! `use riode_primitives::props::*;`.

use crate::primitives::stroke::Stroke;
use crate::primitives::Blend;
use crate::primitives::Fill;
use crate::primitives::Opacity;
use crate::primitives::Squircle;
use riode::dsl::ApplyGroupProp;
use riode::foundation::{BlendMode, Chain, Color, LayerPaint};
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

impl ApplyGroupProp for BlendProp {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self.0),
            None => Chain::from(self.0),
        });
    }
}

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

impl ApplyGroupProp for OpacityProp {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.composite = Some(match paint.composite.take() {
            Some(effect) => effect.with_pass(self.0),
            None => Chain::from(self.0),
        });
    }
}

/// A border stage applied above a group's children.
#[derive(Clone, ViewProps)]
#[prop(name = stroke, order = 900, ctor = new, args = (f32, Color))]
pub struct StrokeProp(Stroke);

impl StrokeProp {
    pub fn new(width: f32, color: Color) -> Self {
        Self(Stroke::new(width, color))
    }
}

impl ApplyGroupProp for StrokeProp {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.after_children = Some(match paint.after_children.take() {
            Some(after_children) => after_children.with_pass(self.0),
            None => Chain::from(self.0),
        });
    }
}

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
