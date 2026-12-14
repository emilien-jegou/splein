// Responsibility: Defines shader-owned named props and maps them into paint chains.
//! Named props for group paint and subtree composition.
//!
//! Marker types are imported into scope and named by `view!`, e.g.
//! `use riode_primitives::props::*;`.

use crate::primitives::stroke::{OutsetStroke, SideStroke, Sides, Stroke};
use crate::primitives::{Blend, Blur};
use crate::primitives::effects::ColorMatrix;
use crate::primitives::Fill;
use crate::primitives::Opacity;
use crate::primitives::Shadow;
use crate::primitives::Squircle;
use crate::foundation::{LightEnvironment, LIGHT};
use riode_core::dsl::ApplyGroupProp;
use riode_core::foundation::{BlendMode, Color, LayerPaint, Measure, ShapeContainer};
use riode_core::impl_chain_group_prop;
use riode_primitives_macros::ViewProps;

pub use crate::primitives::fill::fill;
pub use crate::primitives::glass::glass;
pub use crate::primitives::shapes::rounded_rect::rounded;
pub use crate::primitives::shapes::squircle::squircle;

/// The field shorthand behind `name={{ … }}` in a view: one macro per attribute that has one.
///
/// `view!` lowers the braces to the primitive-owned `props::shorthand::<name>!(…)` and stops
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
#[prop(name = mask, order = 750, ctor = new, args = riode_core::foundation::Mask)]
pub struct MaskProp(riode_core::foundation::Mask);

impl MaskProp {
    pub fn new(value: riode_core::foundation::Mask) -> Self {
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
///
/// The tuple door takes a `Measure`, not an `f32`: `stroke="1px"` is a device pixel and a computed
/// `1.0` is a point, and only the payload can hold that difference until a surface exists.
#[derive(Clone, ViewProps)]
#[prop(name = stroke, order = 900, ctor = stated, args = (Measure, Color))]
pub struct StrokeProp(Stroke);

impl StrokeProp {
    /// A band `width` points wide — the door a computed number reaches.
    pub fn new(width: f32, color: Color) -> Self {
        Self(Stroke::new(width, color))
    }

    /// The door the `stroke=` value itself opens, which keeps the unit the author wrote.
    pub fn stated(width: Measure, color: Color) -> Self {
        Self(Stroke { width, color })
    }
}

impl_chain_group_prop!(StrokeProp, after_children);

/// A rule on one edge, or on one axis: `stroke-t`, `stroke-x`, and their four siblings.
///
/// One pass for all six — the edges are a mask, so `stroke-x` is the same band asked for twice rather
/// than a second kind of rule, and a corner shared by two spellings is painted once. Every one of
/// them paints *inside* the box, which is what distinguishes them from `outline` and `stroke`: those
/// straddle the edge and grow the box, these are separators.
macro_rules! side_stroke_prop {
    ($marker:ident, $ty:ident, $sides:expr, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, ViewProps)]
        #[prop(name = $marker, order = 901, ctor = stated, args = (Measure, Color))]
        pub struct $ty(SideStroke);

        impl $ty {
            /// A band `width` points wide — the computed door.
            pub fn new(width: f32, color: Color) -> Self {
                Self(SideStroke::new($sides, width, color))
            }

            /// The door the attribute opens, which keeps the unit the author wrote.
            pub fn stated(width: Measure, color: Color) -> Self {
                Self(SideStroke {
                    sides: $sides,
                    width,
                    color,
                })
            }
        }

        impl_chain_group_prop!($ty, after_children);
    };
}

side_stroke_prop!(stroke_t, StrokeTopProp, Sides::TOP, "A rule along the top edge.");
side_stroke_prop!(
    stroke_r,
    StrokeRightProp,
    Sides::RIGHT,
    "A rule along the right edge."
);
side_stroke_prop!(
    stroke_b,
    StrokeBottomProp,
    Sides::BOTTOM,
    "A rule along the bottom edge."
);
side_stroke_prop!(
    stroke_l,
    StrokeLeftProp,
    Sides::LEFT,
    "A rule along the left edge."
);
side_stroke_prop!(
    stroke_x,
    StrokeHorizontalProp,
    Sides::VERTICAL,
    "A rule on both vertical edges — a table's column separator."
);
side_stroke_prop!(
    stroke_y,
    StrokeVerticalProp,
    Sides::HORIZONTAL,
    "A rule on both horizontal edges — a row separator above and below."
);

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

/// The shape slot itself, as a value: `shape={Shape::squircle(12.0)}` or `shape="rounded 8pt"`.
///
/// The one-value spellings — `rounded`, `squircle`, `superellipse` — each state a shape they can
/// build from numbers. This is the door for a shape the caller already has, whether it came from
/// Rust or from the string grammar, and it is the same slot the other three write: the paint's
/// `shape`, which every later stage resolves its geometry from.
#[derive(Clone, ViewProps)]
#[prop(name = shape, order = 0, ctor = new, args = ShapeContainer, exclusive = "shape")]
pub struct ShapeProp(ShapeContainer);

impl ShapeProp {
    pub fn new(slot: ShapeContainer) -> Self {
        Self(slot)
    }
}

impl ApplyGroupProp for ShapeProp {
    fn apply_group(self, paint: &mut LayerPaint) {
        paint.shape = Some(self.0);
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

/// A colour-matrix filter, reachable as `filter={ColorMatrix::saturate(0.5)}` or as the CSS list
/// `filter="grayscale, saturate 0.5"`.
///
/// The composite-stage colour maths (saturate, brightness, contrast, invert, hue-rotate, grayscale) —
/// the second member of the element-filter chain, next to `blur=`'s backdrop stage. Appends to
/// `composite`, where the CSS element-filter semantics live: recolour the node's own content.
///
/// **One door.** A comma list is written as the grammar, not as a `Vec` of matrices: the parser
/// composes the members into one matrix (`b.compose(&a)`, the product that applies its argument
/// first), so `filter="a, b"` and `filter={a.compose(&b)}` are the same value and there is no second
/// prop to keep in step.
#[derive(Clone, ViewProps)]
#[prop(name = filter, order = 860, ctor = new, args = ColorMatrix)]
pub struct FilterProp(ColorMatrix);

impl FilterProp {
    pub fn new(value: ColorMatrix) -> Self {
        Self(value)
    }
}

impl riode_core::reactive::prop::IntoProp<ColorMatrix> for ColorMatrix {
    fn into_prop(self) -> riode_core::reactive::prop::Prop<ColorMatrix> {
        riode_core::reactive::prop::Prop::Static(self)
    }
}

impl_chain_group_prop!(FilterProp, composite);

/// An outline that floats outside the box, reachable as `outline=2`.
///
/// `OutsetStroke` shipped with its own WGSL, its own `reach()` and an export nobody imported, so
/// every focus ring in the tree drew itself with a spread shadow instead. It appends to
/// `after_children`: a ring is drawn over the box and its contents, which is what makes it
/// legible on a filled control.
#[derive(Clone, ViewProps)]
#[prop(name = outline, order = 900, ctor = stated, args = (Measure, Color, Measure))]
pub struct OutlineProp(OutsetStroke);

impl OutlineProp {
    /// A ring `width` points wide, `gap` points out — the computed door.
    pub fn new(width: f32, color: Color, gap: f32) -> Self {
        Self(OutsetStroke::new(width, color, gap))
    }

    /// The door the `outline=` value itself opens, which keeps the units the author wrote.
    pub fn stated(width: Measure, color: Color, gap: Measure) -> Self {
        Self(OutsetStroke {
            width,
            color,
            gap,
            radius: 0.0,
        })
    }
}

impl_chain_group_prop!(OutlineProp, after_children);

/// A box shadow, reachable as `shadow="0pt 8pt 32pt 0pt #00000060"`.
///
/// The value is a `Shadow`: the build-time grammar lowers the CSS-shaped
/// literal to one — `web_like` for the plain form, `.add_layer(..)` for a
/// layered one, `elevation(n)` for Material's one-number form, `.inset()` for
/// `inset`. The Rust constructor form takes the same value.
#[derive(Clone, ViewProps)]
#[prop(name = shadow, order = 880, ctor = new, args = Shadow)]
pub struct ShadowProp(Shadow);

impl ShadowProp {
    pub fn new(value: Shadow) -> Self {
        Self(value)
    }
}

impl riode_core::reactive::prop::IntoProp<Shadow> for Shadow {
    fn into_prop(self) -> riode_core::reactive::prop::Prop<Shadow> {
        // An elevation offset is a direction, and a direction is declared, not constant: the value
        // therefore resolves where the node's providers are live, and a nearer `LIGHT` wins. A
        // shadow whose layers all name their own offset reads no light, so it stays static and pays
        // nothing for a channel it cannot use.
        if self.resolves_through_light() {
            return riode_core::reactive::prop::Prop::Context(
                LIGHT
                    .clone()
                    .get_or(LightEnvironment::DEFAULT)
                    .map(move |declared| self.clone().with_light(declared)),
            );
        }
        riode_core::reactive::prop::Prop::Static(self)
    }
}

impl_chain_group_prop!(ShadowProp, underlay);
