// Responsibility: Inherent fluent typography and layout modifier methods on TextElement.

use super::TextElement;
use riode_core::foundation::{BlendMode, Color, Margin, Material};

impl TextElement {
    #[inline(always)]
    pub fn z(mut self, z: i32) -> Self {
        self.props.core.z = z;
        self
    }

    #[inline(always)]
    pub fn z_index(mut self, z: i32) -> Self {
        self.props.core.z = z;
        self
    }

    #[inline(always)]
    pub fn margin(mut self, m: impl Into<Margin>) -> Self {
        self.props.core.margin = self.props.core.margin.merged(m.into());
        self
    }

    pub fn s(mut self, size: impl riode_core::dsl::prop::Px) -> Self {
        self.size = size.px();
        self
    }

    pub fn size(self, size: impl riode_core::dsl::prop::Px) -> Self {
        self.s(size)
    }

    pub fn weight(mut self, w: u16) -> Self {
        self.weight = w;
        self
    }

    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.family = Some(family.into());
        self
    }

    pub fn color(mut self, c: impl Into<Color>) -> Self {
        self.color = c.into();
        self
    }

    pub fn lh(mut self, height: impl riode_core::dsl::prop::Px) -> Self {
        self.line_height = riode_core::text::LineHeight::Multiple(height.px() / self.size);
        self
    }

    pub fn line_height(self, height: impl riode_core::dsl::prop::Px) -> Self {
        self.lh(height)
    }

    pub fn align(mut self, a: impl Into<riode_core::text::TextAlign>) -> Self {
        self.align = a.into();
        self
    }

    pub fn selectable(mut self, s: bool) -> Self {
        self.selectable = s;
        self
    }

    pub fn wrap(mut self, wrap: impl Into<riode_core::text::TextWrap>) -> Self {
        self.wrap = wrap.into();
        self
    }

    pub fn overflow(mut self, overflow: impl Into<riode_core::text::TextOverflow>) -> Self {
        self.overflow = overflow.into();
        self
    }

    pub fn decoration(mut self, decoration: impl Into<riode_core::text::TextDecoration>) -> Self {
        self.decoration = decoration.into();
        self
    }

    pub fn max_lines(mut self, lines: impl Into<Option<u32>>) -> Self {
        self.max_lines = lines.into();
        self
    }

    /// Fill material painted behind selected glyph ranges (needs `selectable`).
    pub fn selection_fill(mut self, fill: impl Into<Material>) -> Self {
        self.selection_fill = Some(fill.into());
        self
    }

    /// Composite blend mode applied when this text is painted into its parent layer.
    pub fn blend(mut self, mode: impl Into<BlendMode>) -> Self {
        self.blend = mode.into();
        self
    }
}
