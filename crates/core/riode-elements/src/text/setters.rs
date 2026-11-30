// Responsibility: Inherent fluent typography and layout modifier methods on TextElement.

use super::{CaretTheme, TextElement};
use riode_core::foundation::{BlendMode, Color, Chain};

impl TextElement {
    #[inline(always)]
    pub fn z(mut self, z: i32) -> Self {
        self.props.core.z = z;
        self
    }

    #[inline(always)]
    pub fn s(mut self, size: impl riode_core::dsl::prop::Px) -> Self {
        self.size = size.px();
        self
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

    pub fn lh(mut self, height: impl Into<crate::text::LineHeight>) -> Self {
        self.line_height = height.into();
        self
    }

    pub fn align(mut self, a: impl Into<crate::text::TextAlign>) -> Self {
        self.align = a.into();
        self
    }

    pub fn selectable(mut self, s: bool) -> Self {
        self.selectable = s;
        self
    }

    pub fn wrap(mut self, wrap: impl Into<crate::text::TextWrap>) -> Self {
        self.wrap = wrap.into();
        self
    }

    pub fn overflow(mut self, overflow: impl Into<crate::text::TextOverflow>) -> Self {
        self.overflow = overflow.into();
        self
    }

    pub fn decoration(mut self, decoration: impl Into<crate::text::TextDecoration>) -> Self {
        self.decoration = decoration.into();
        self
    }

    pub fn max_lines(mut self, lines: impl Into<Option<u32>>) -> Self {
        self.max_lines = lines.into();
        self
    }

    /// Fill material painted behind selected glyph ranges (needs `selectable`).
    pub fn selection_fill(mut self, fill: impl Into<Chain>) -> Self {
        self.selection_fill = Some(fill.into());
        self
    }

    /// Material painted as the caret while this run owns the content selection
    /// and its span is collapsed (needs `selectable`).
    pub fn caret_fill(mut self, fill: impl Into<Chain>) -> Self {
        self.caret_fill = Some(fill.into());
        self
    }

    /// How the caret blinks. Left alone it is the platform default: 530 ms on, 530 ms off.
    pub fn caret_theme(mut self, theme: CaretTheme) -> Self {
        self.caret_theme = Some(theme);
        self
    }

    /// Declares this run an inline continuation of the line its neighbours are on.
    ///
    /// Only a copy reads it: two inline runs in one paragraph copy as one line, while two block runs
    /// copy one per line. Layout is unaffected — Riode's leaf is always its own box.
    pub fn inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    /// Makes this run editable: it accepts typing, Backspace/Delete and Enter, and mutates its own
    /// content. Implies `selectable`.
    pub fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// Makes this run a single line: `Enter` inserts nothing and the text never soft-wraps.
    pub fn single_line(mut self, single: bool) -> Self {
        self.single_line = single;
        self
    }

    /// Caps the run at `max` `char`s. Edits that would overshoot are truncated to fit.
    pub fn max_chars(mut self, max: u32) -> Self {
        self.max_chars = Some(max as usize);
        self
    }

    /// Called with the new content after every edit.
    pub fn on_input(mut self, handler: impl Fn(&str) + 'static) -> Self {
        self.on_input = Some(crate::text::TextInput(std::rc::Rc::new(handler)));
        self
    }

    /// Composite blend mode applied when this text is painted into its parent layer.
    pub fn blend(mut self, mode: impl Into<BlendMode>) -> Self {
        self.blend = mode.into();
        self
    }
}
