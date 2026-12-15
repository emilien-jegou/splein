// Responsibility: Inherent fluent typography and layout modifier methods on TextElement.

use super::{CaretTheme, SplitGranularity, TextElement};
use riode_core::foundation::{Chain, Color};
use riode_core::reactive::prop::IntoLength;
use riode_core::reactive::prop::IntoProp;
use riode_core::scene::glyph_shadow::GlyphShadow;

impl TextElement {
    /// The node's stacking level, literal or live: `z=2` and `z={@depth}` are one setter.
    ///
    /// Kept as a prop rather than written straight onto `props.core.z`, because a run's depth is
    /// restated on a drain like any other node fact — writing it eagerly would paint the level the
    /// run was built with and never hear about the next write.
    #[inline(always)]
    pub fn z(mut self, z: impl IntoProp<i32>) -> Self {
        self.live_z = Some(z.into_prop());
        self
    }

    /// The type size: `fs=14` (points), `fs="13px"` (device pixels). A length, never a multiplier.
    pub fn fs(self, size: impl IntoLength) -> Self {
        self.prop::<super::props::text_fs>(size.into_length())
    }

    /// The type weight, in the OpenType `wght` range (`100`-`900` where the family ships axes).
    pub fn fw(self, w: impl IntoProp<u16>) -> Self {
        self.prop::<super::props::text_fw>(w)
    }

    /// Tracking between characters: `ls=1.6`, or `ls="0.05em"` for a gap that scales with `s`.
    pub fn ls(self, spacing: impl IntoProp<crate::text::LetterSpacing>) -> Self {
        self.prop::<super::props::text_ls>(spacing)
    }

    /// Selects the italic face.
    ///
    /// A face, not a slant: this picks the italic the font provides, and a family that ships only
    /// an upright face renders upright. Synthesising an oblique is a different operation with a
    /// different name, and every browser that has both keeps them apart for this reason.
    pub fn italic(self, on: impl IntoProp<bool>) -> Self {
        self.prop::<super::props::text_italic>(on)
    }

    /// Variable-font axes: `variations="opsz 32, wght 320"`.
    pub fn variations(self, axes: impl IntoProp<crate::text::Variations>) -> Self {
        self.prop::<super::props::text_variations>(axes)
    }

    /// OpenType features: `features="ss01, tnum"`, in CSS `font-feature-settings` spelling.
    pub fn features(self, features: impl IntoProp<String>) -> Self {
        self.prop::<super::props::text_features>(features)
    }

    pub fn font_family(self, family: impl IntoProp<String>) -> Self {
        self.prop::<super::props::text_font_family>(family)
    }

    /// The run's ink, as the *same* entry `text:color=` writes: a value is painted once, a binding
    /// re-paints, and a condition can gate it. One lane, so the two spellings cannot differ in
    /// reactivity — the trap that used to make `color={sig}` look live and be still.
    pub fn color(self, c: impl IntoProp<Color>) -> Self {
        self.prop::<super::props::text_color>(c)
    }

    pub fn lh(self, height: impl IntoProp<crate::text::LineHeight>) -> Self {
        self.prop::<super::props::text_lh>(height)
    }

    pub fn align(self, a: impl IntoProp<crate::text::TextAlign>) -> Self {
        self.prop::<super::props::text_align>(a)
    }

    pub fn selectable(self, on: impl IntoProp<bool>) -> Self {
        self.prop::<super::props::text_selectable>(on)
    }

    pub fn wrap(self, wrap: impl IntoProp<crate::text::TextWrap>) -> Self {
        self.prop::<super::props::text_wrap>(wrap)
    }

    pub fn overflow(self, overflow: impl IntoProp<crate::text::TextOverflow>) -> Self {
        self.prop::<super::props::text_overflow>(overflow)
    }

    pub fn decoration(self, decoration: impl IntoProp<crate::text::TextDecoration>) -> Self {
        self.prop::<super::props::text_decoration>(decoration)
    }

    pub fn max_lines(self, lines: impl IntoProp<Option<u32>>) -> Self {
        self.prop::<super::props::text_max_lines>(lines)
    }

    /// Fill material painted behind selected glyph ranges (needs `selectable`).
    pub fn selection_fill(self, fill: impl IntoProp<Chain>) -> Self {
        self.prop::<super::props::text_selection_fill>(fill)
    }

    /// Material painted as the caret while this run owns the content selection
    /// and its span is collapsed (needs `selectable`).
    pub fn caret_fill(self, fill: impl IntoProp<Chain>) -> Self {
        self.prop::<super::props::text_caret_fill>(fill)
    }

    /// How the caret blinks. Left alone it is the platform default: 530 ms on, 530 ms off.
    pub fn caret_theme(self, theme: impl IntoProp<CaretTheme>) -> Self {
        self.prop::<super::props::text_caret_theme>(theme)
    }

    /// SplitText: the granularity the run divides into for animation —
    /// `split="chars"`, `split="words"`, or `split="lines"`. Each piece
    /// exposes its index, count, and layout box (`crate::text::split`), the
    /// stagger hook an entrance animation drives.
    pub fn split(self, granularity: impl IntoProp<SplitGranularity>) -> Self {
        self.prop::<super::props::text_split>(granularity)
    }

    /// The granularity the pieces' glyphs clip to (`mask=` semantics) —
    /// `mask="lines"` under `split="chars"` lets a character slide out
    /// from under its line band without exposing the neighbours' ink.
    /// `None` clips each piece to its own rect.
    pub fn mask(self, granularity: impl IntoProp<SplitGranularity>) -> Self {
        self.prop::<super::props::text_mask>(granularity)
    }

    /// Declares this run an inline continuation of the line its neighbours are on.
    ///
    /// Only a copy reads it: two inline runs in one paragraph copy as one line, while two block runs
    /// copy one per line. Layout is unaffected — Riode's leaf is always its own box.
    pub fn inline(self, inline: impl IntoProp<bool>) -> Self {
        self.prop::<super::props::text_inline>(inline)
    }

    /// Makes this run editable: it accepts typing, Backspace/Delete and Enter, and mutates its own
    /// content. Implies `selectable`.
    pub fn editable(self, editable: impl IntoProp<bool>) -> Self {
        self.prop::<super::props::text_editable>(editable)
    }

    /// Makes this run a single line: `Enter` inserts nothing and the text never soft-wraps.
    pub fn single_line(self, single: impl IntoProp<bool>) -> Self {
        self.prop::<super::props::text_single_line>(single)
    }

    /// Caps the run at `max` `char`s. Edits that would overshoot are truncated to fit.
    pub fn max_chars(self, max: impl IntoProp<u32>) -> Self {
        self.prop::<super::props::text_max_chars>(max)
    }

    /// Called with the run's content after every edit — `on:input`, a member of the same event
    /// namespace as `on:click`.
    ///
    /// A notification rather than a filter: the edit has landed and the key was consumed before this
    /// runs, so there is nothing here to cancel. Refusing a keystroke is declarative (`max-chars`,
    /// `single-line`) or an `on:key` handler, which runs before the run writes. Which is also why the
    /// handler's answer is ignored here: it accepts one (a stored `Handler` is a closure like any
    /// other), and there is nothing left for `Stop` to stop.
    pub fn on_input<R: Into<riode_core::input::Propagation> + 'static>(
        mut self,
        handler: impl Fn(&riode_core::input::InputInfo) -> R + 'static,
    ) -> Self {
        self.on_input = Some(crate::text::TextInput(std::rc::Rc::new(move |info| {
            handler(info);
        })));
        self
    }

    /// How this run composites into the layer it lands in — `blend="multiply"`, or a producer.
    ///
    /// The run paints into a layer of its own and that layer lands with this mode, exactly as
    /// `<g blend>` does one node up; `normal` is the identity and asks for no layer.
    pub fn blend(self, mode: impl IntoProp<riode_core::foundation::BlendMode>) -> Self {
        self.prop::<super::props::text_blend>(mode)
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
    pub fn on_click<R: Into<riode_core::input::Propagation> + 'static>(
        mut self,
        f: impl Fn(&riode_core::input::ClickInfo) -> R + 'static,
    ) -> Self {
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
