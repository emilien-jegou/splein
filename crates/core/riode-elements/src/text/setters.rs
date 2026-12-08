// Responsibility: Inherent fluent typography and layout modifier methods on TextElement.

use super::{CaretTheme, SplitGranularity, TextElement};
use super::fonts::FontStyle;
use riode_core::foundation::{BlendMode, Color, Chain};
use riode_core::reactive::prop::IntoProp;
use riode_core::scene::glyph_shadow::GlyphShadow;

impl TextElement {
    #[inline(always)]
    pub fn z(mut self, z: i32) -> Self {
        self.props.core.z = z;
        self
    }

    /// The type size, in logical pixels: `fs=14`. A length, never a multiplier.
    #[inline(always)]
    pub fn fs(mut self, size: impl riode_core::dsl::prop::Px) -> Self {
        self.size = size.px();
        self
    }

    /// The type weight, in the OpenType `wght` range (`100`-`900` where the family ships axes).
    pub fn fw(mut self, w: u16) -> Self {
        self.weight = w;
        self
    }

    /// Tracking between characters: `ls=1.6`, or `ls="0.05em"` for a gap that scales with `s`.
    pub fn ls(mut self, spacing: impl Into<crate::text::LetterSpacing>) -> Self {
        self.letter_spacing = spacing.into();
        self
    }

    /// Selects the italic face.
    ///
    /// A face, not a slant: this picks the italic the font provides, and a family that ships only
    /// an upright face renders upright. Synthesising an oblique is a different operation with a
    /// different name, and every browser that has both keeps them apart for this reason.
    pub fn italic(mut self, on: bool) -> Self {
        self.style = if on {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        self
    }

    /// Variable-font axes: `variations="opsz 32, wght 320"`.
    pub fn variations(mut self, axes: impl Into<crate::text::Variations>) -> Self {
        self.variations = axes.into().0;
        self
    }

    /// OpenType features: `features="ss01, tnum"`, in CSS `font-feature-settings` spelling.
    pub fn features(mut self, features: impl Into<String>) -> Self {
        self.features = Some(features.into());
        self
    }

    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// The run's ink, as the *same* entry `text:color=` writes: a value is painted once, a binding
    /// re-paints, and a condition can gate it. One lane, so the two spellings cannot differ in
    /// reactivity — the trap that used to make `color={sig}` look live and be still.
    pub fn color(self, c: impl IntoProp<Color>) -> Self {
        self.prop::<super::props::text_color>(c)
    }

    pub fn lh(mut self, height: impl Into<crate::text::LineHeight>) -> Self {
        self.line_height = height.into();
        self
    }

    pub fn align(mut self, a: impl Into<crate::text::TextAlign>) -> Self {
        self.align = a.into();
        self
    }

    pub fn selectable(mut self, on: bool) -> Self {
        self.selectable = on;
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

    /// SplitText: the granularity the run divides into for animation —
    /// `split="chars"`, `split="words"`, or `split="lines"`. Each piece
    /// exposes its index, count, and layout box (`crate::text::split`), the
    /// stagger hook an entrance animation drives.
    pub fn split(mut self, granularity: impl Into<SplitGranularity>) -> Self {
        self.split = Some(granularity.into());
        self
    }

    /// The granularity the pieces' glyphs clip to (`mask=` semantics) —
    /// `mask="lines"` under `split="chars"` lets a character slide out
    /// from under its line band without exposing the neighbours' ink.
    /// `None` clips each piece to its own rect.
    pub fn mask(mut self, granularity: impl Into<SplitGranularity>) -> Self {
        self.mask = Some(granularity.into());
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

    /// Called with the run's content after every edit — `on:input`, a member of the same event
    /// namespace as `on:click`.
    ///
    /// A notification rather than a filter: the edit has landed and the key was consumed before this
    /// runs, so there is nothing here to cancel. Refusing a keystroke is declarative (`max-chars`,
    /// `single-line`) or an `on:key` handler, which runs before the run writes.
    pub fn on_input(mut self, handler: impl Fn(&riode_core::input::InputInfo) + 'static) -> Self {
        self.on_input = Some(crate::text::TextInput(std::rc::Rc::new(handler)));
        self
    }

    /// Composite blend mode applied when this text is painted into its parent layer.
    pub fn blend(mut self, mode: impl Into<BlendMode>) -> Self {
        self.blend = mode.into();
        self
    }

    /// The run's shadow, authored with the same grammar `shadow=` takes on a box
    /// (`"x y blur [spread] [#color]"`, plus the `inset`/`elevation` forms).
    ///
    /// Painted under the sharp run: the silhouette of every glyph layer is
    /// blurred at `sigma = blur/2` logical px (the CSS `text-shadow` convention),
    /// scaled by the frame's `dpr`, offset, tinted by one colour, and composited
    /// under the run by the engine. Cached by run identity, so a stationary
    /// label pays for the blur once.
    pub fn glyph_shadow(self, shadow: impl IntoProp<GlyphShadow>) -> Self {
        self.prop::<super::props::glyph_shadow>(shadow)
    }
}

impl TextElement {
    /// Binds a click handler on the text node itself (`<text on:click>`).
    ///
    /// Merged with the spans' handlers (T5.3): a click on a handled span fires
    /// that span first, then bubbles to this; a click on plain bytes fires
    /// only this.
    pub fn on_click(mut self, f: impl Fn(&riode_core::input::ClickInfo) + 'static) -> Self {
        self.props.handlers.click = riode_core::input::Handler::new(f);
        self
    }
}

impl TextElement {
    /// Binds a `ref={...}` handle to this text node: its rect, and its typed event channel.
    pub fn bind_ref(mut self, handle: impl Into<riode_core::dsl::RefTarget>) -> Self {
        self.props.set_ref(handle);
        self
    }
}
