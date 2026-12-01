// Responsibility: Bridges visual primitive props onto the element-owned group props bundle.

use riode_core::foundation::{BlendMode, Color, Mask};
use riode_core::reactive::prop::IntoPropValue;
use riode_elements::g::GroupProps;
use riode_primitives::primitives::fill::Paint;
use riode_primitives::props::{blend, fill, mask, opacity, rounded, stroke};

/// Paint setters on `g::props()`, joining primitive values with the element-owned bundle.
///
/// Import this trait (or `riode::prelude::*`) to use the same paint setters on a group props
/// bundle that are available as `view!` attributes.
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
        self.push_op(move |builder| builder.prop::<opacity>(args.clone()));
        self
    }

    fn fill(mut self, value: impl IntoPropValue<Paint>) -> Self {
        let args = value.into_prop_value();
        self.push_op(move |builder| builder.prop::<fill>(args.clone()));
        self
    }

    fn rounded(mut self, value: impl IntoPropValue<f32>) -> Self {
        let args = value.into_prop_value();
        self.push_op(move |builder| builder.prop::<rounded>(args.clone()));
        self
    }

    fn blend(mut self, value: BlendMode) -> Self {
        self.push_op(move |builder| builder.prop::<blend>(value));
        self
    }

    fn stroke(mut self, width: f32, color: Color) -> Self {
        self.push_op(move |builder| builder.prop::<stroke>((width, color)));
        self
    }

    fn mask(mut self, value: Mask) -> Self {
        let args = value;
        self.push_op(move |builder| builder.prop::<mask>(args.clone()));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_setters_extend_the_element_props_bundle() {
        let _props = GroupProps::new()
            .opacity(0.5)
            .blend(BlendMode::Multiply);
    }
}
