// Responsibility: Paint-prop setters on the typed group props bundle — the marker-backed extension.

use crate::primitives::fill::Paint;
use crate::props::{blend, fill, mask, opacity, rounded, stroke};
use riode::dsl::GroupViewProp;
use riode::foundation::{BlendMode, Color, Mask};
use riode::reactive::prop::IntoPropValue;
use riode_elements::g::GroupProps;

/// The paint half of `g::props()` — the named props whose marker types live
/// above the elements crate.
///
/// Same fluent names as the `view!` attributes, same value contracts, so
/// `g::props().fill("#336699").opacity(0.5)` reads exactly like
/// `<g fill="#336699" opacity=0.5 />`. Reactivity follows the prop rules: a
/// signal or computed stays live, a literal lands static.
pub trait GroupPaintProps: Sized {
    /// Multiplies the alpha of the completed subtree.
    fn opacity(self, value: impl IntoPropValue<f32>) -> Self;
    /// A solid (or gradient) fill stage.
    fn fill(self, value: impl IntoPropValue<Paint>) -> Self;
    /// Corner radius.
    fn rounded(self, value: impl IntoPropValue<f32>) -> Self;
    /// A subtree composite blend mode.
    fn blend(self, value: BlendMode) -> Self;
    /// A border stage above the group's children.
    fn stroke(self, width: f32, color: Color) -> Self;
    /// Cuts the subtree by a mask.
    fn mask(self, value: Mask) -> Self;
}

impl GroupPaintProps for GroupProps {
    fn opacity(mut self, value: impl IntoPropValue<f32>) -> Self {
        let args = value.into_prop_value();
        self.push_op(move |b| b.prop::<opacity>(args.clone()));
        self
    }

    fn fill(mut self, value: impl IntoPropValue<Paint>) -> Self {
        let args = value.into_prop_value();
        self.push_op(move |b| b.prop::<fill>(args.clone()));
        self
    }

    fn rounded(mut self, value: impl IntoPropValue<f32>) -> Self {
        let args = value.into_prop_value();
        self.push_op(move |b| b.prop::<rounded>(args.clone()));
        self
    }

    fn blend(mut self, value: BlendMode) -> Self {
        // BlendMode is Copy; the op runs once per spread site.
        self.push_op(move |b| b.prop::<blend>(value));
        self
    }

    fn stroke(mut self, width: f32, color: Color) -> Self {
        let args = (width, color);
        self.push_op(move |b| b.prop::<stroke>(args.clone()));
        self
    }

    fn mask(mut self, value: Mask) -> Self {
        let args = value;
        self.push_op(move |b| b.prop::<mask>(args.clone()));
        self
    }
}
