// Responsibility: Canonical storage and blanket fluent modifiers for universal engine element primitives.

use crate::foundation::{Margin, ZIndex};
use crate::tree::LayoutNode;

/// Universal layout and depth attributes common to every element in the engine.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct CoreProps {
    pub z: i32,
    pub margin: Margin,
}

impl CoreProps {
    pub const ZERO: Self = Self {
        z: 0,
        margin: Margin::ZERO,
    };

    #[inline(always)]
    pub fn apply_to_node(&self, node: &mut LayoutNode) {
        node.style.margin = self.margin;
        node.style.z_index = ZIndex::from(self.z);
    }
}

/// Capability trait for elements carrying core layout and depth properties.
pub trait HasCoreProps {
    fn core_props(&self) -> &CoreProps;
    fn core_props_mut(&mut self) -> &mut CoreProps;
}

/// Uniform fluent builder interface auto-implemented for every engine element.
pub trait CoreElement: HasCoreProps + Sized {
    #[inline(always)]
    fn z(mut self, z: i32) -> Self {
        self.core_props_mut().z = z;
        self
    }

    #[inline(always)]
    fn m(mut self, v: impl crate::dsl::prop::Px) -> Self {
        let p = self.core_props_mut();
        p.margin = p.margin.merged(Margin::all(v.px()));
        self
    }

    #[inline(always)]
    fn mx(mut self, v: impl crate::dsl::prop::Px) -> Self {
        let p = self.core_props_mut();
        p.margin = p.margin.merged(Margin::x(v.px()));
        self
    }

    #[inline(always)]
    fn my(mut self, v: impl crate::dsl::prop::Px) -> Self {
        let p = self.core_props_mut();
        p.margin = p.margin.merged(Margin::y(v.px()));
        self
    }
}

impl<T: HasCoreProps> CoreElement for T {}
