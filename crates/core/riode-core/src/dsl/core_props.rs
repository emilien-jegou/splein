// Responsibility: Canonical storage and blanket fluent modifiers for universal engine element primitives.

use crate::foundation::{Flex, Margin, ZIndex};
use crate::tree::LayoutNode;

/// Universal layout and depth attributes common to every element in the engine.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct CoreProps {
    pub z: i32,
    pub margin: Margin,
    /// Shrink, grow and the four bounds: how this box competes for its parent's free space.
    pub flex: Flex,
}

impl CoreProps {
    pub const ZERO: Self = Self {
        z: 0,
        margin: Margin::ZERO,
        flex: Flex::DEFAULT,
    };

    #[inline(always)]
    pub fn apply_to_node(&self, node: &mut LayoutNode) {
        node.style.margin = self.margin;
        node.style.z_index = ZIndex::from(self.z);
        node.style.shrink = self.flex.shrink;
        node.style.grow = self.flex.grow;
        node.style.min_width = self.flex.min_width;
        node.style.max_width = self.flex.max_width;
        node.style.min_height = self.flex.min_height;
        node.style.max_height = self.flex.max_height;
    }
}

/// Capability trait for elements carrying core layout and depth properties.
///
/// Read-only. An erased [`crate::dsl::element::Element`] is a finished element: it
/// can be inspected, but its props are already decided — a fluent modifier on one
/// is a compile error rather than the panic it used to be, because
/// [`CoreElement::core_props_mut`] is not part of this trait.
///
/// ```compile_fail
/// use riode_core::dsl::core_props::CoreElement;
/// use riode_core::dsl::element::Element;
///
/// fn card() -> Element {
///     unimplemented!()
/// }
///
/// fn main() {
///     let _ = card().m(8.0);
/// }
/// ```
pub trait HasCoreProps {
    fn core_props(&self) -> &CoreProps;
}


/// Uniform fluent builder interface for every element a builder owns.
///
/// `core_props_mut` is a required method here, not on [`HasCoreProps`], and that is
/// what makes the mistake unrepresentable: an erased
/// [`crate::dsl::element::Element`] implements the read half only, so `card().m(8)`
/// — a fluent modifier on a finished element — fails to compile, naming `Element`,
/// instead of panicking at frame time from inside the modifier.
pub trait CoreElement: HasCoreProps + Sized {
    /// Mutable access to the props this element is configuring.
    fn core_props_mut(&mut self) -> &mut CoreProps;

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

    /// How readily this box gives way when its line overflows. `0.0` holds the size it asked for.
    #[inline(always)]
    fn shrink(mut self, factor: impl crate::dsl::prop::Px) -> Self {
        self.core_props_mut().flex.shrink = factor.px().max(0.0);
        self
    }

    /// Share of the parent's main-axis free space. `fill` counts as `1`, so two `fill`s split
    /// evenly and `grow=1` beside `grow=2` splits one to two.
    #[inline(always)]
    fn grow(mut self, weight: impl crate::dsl::prop::Px) -> Self {
        self.core_props_mut().flex.grow = weight.px().max(0.0);
        self
    }

    #[inline(always)]
    fn min_w(mut self, px: impl crate::dsl::prop::Px) -> Self {
        self.core_props_mut().flex.min_width = Some(px.px());
        self
    }

    #[inline(always)]
    fn max_w(mut self, px: impl crate::dsl::prop::Px) -> Self {
        self.core_props_mut().flex.max_width = Some(px.px());
        self
    }

    #[inline(always)]
    fn min_h(mut self, px: impl crate::dsl::prop::Px) -> Self {
        self.core_props_mut().flex.min_height = Some(px.px());
        self
    }

    #[inline(always)]
    fn max_h(mut self, px: impl crate::dsl::prop::Px) -> Self {
        self.core_props_mut().flex.max_height = Some(px.px());
        self
    }
}

