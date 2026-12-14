// Responsibility: The text payload of a container — its `text:` typography and the runs it owns.

use super::imports::*;
use super::GroupElement;
use riode_core::dsl::element::{Element, IntoElement};
use riode_core::dsl::ChildSegment;
use riode_core::dsl::prop::{IntoProp, Prop};
use riode_core::reactive::prop::IntoLength;
use riode_core::foundation::{BlendMode, Chain, Color};
use riode_core::scene::glyph_shadow::GlyphShadow;

impl GroupElement {
    /// Runs one typography setter over this element's template, minting the template on first use.
    ///
    /// The text element's setters take `self` by value, so the template is moved out and put
    /// back rather than borrowed — one branch, no clone, and the element stays the owner of a
    /// plain value.
    fn with_text(mut self, set: impl FnOnce(TextElement) -> TextElement) -> Self {
        let template = self.text.take().unwrap_or_else(text::build);
        self.text = Some(set(template));
        self
    }

    /// An arm on a run's typography: `if @hovered { text:fs=30 }`.
    ///
    /// The same entry `text:fs=30` writes, under the gate — so a container's run re-shapes when the
    /// bit flips, and going off restates the base value rather than freezing the last arm.
    pub fn text_prop_when<P: text::TextViewProp>(
        self,
        condition: impl Fn() -> bool + 'static,
        value: impl IntoProp<P::Args>,
    ) -> Self {
        self.with_text(|text| text.prop_when::<P>(condition, value))
    }

    /// Appends one anonymous text run to this element's children.
    ///
    /// This is what a raw text child lowers to: the run becomes an ordinary text leaf laid out
    /// beside the element's other children, carrying this element's `text:` typography. It is a
    /// child, never an inherited style — a nested element resolves its typography from its own
    /// defaults, so `<g text:fs=9><g>"x"</g></g>` leaves the inner run at its own size.
    /// The typed narrowing of [`child`](Self::child): this is definitely a run, so an
    /// element is refused here and accepted there — and it takes any `IntoProp<String>`,
    /// a wider set than the fixed list `IntoSplice` implements for text.
    ///
    /// The run spends the template this element holds *at call time* — write the
    /// `text:` setters first in a hand-written builder (see [`child`](Self::child)).
    pub fn text<P: IntoProp<String>>(self, content: P) -> Self {
        let run = self.text_run(content.into_prop());
        self.child(run)
    }

    /// Appends one child value — an element tree, or text this element owns.
    ///
    /// The one appending verb. A child is decided by its *type*, not by its spelling:
    /// `<col>{message}</col>` and `<col>{some_element}</col>` reach here the same way,
    /// and so does `col.child(message)` and `col.child(rows)`. Text lands exactly where
    /// a literal child lands — one run carrying this element's `text:` typography — so
    /// `{message}` and `"message"` cannot drift apart.
    ///
    /// It used to be three verbs with different bounds — `child` (elements only),
    /// `children` (elements only, plural), `splice` (elements or text) — so the same
    /// box accepted its own label or refused it depending on which name you reached
    /// for (`roadmap/seams.md`). One verb is the honest count: the container owns the
    /// typography, so it can build the run for whatever arrives.
    ///
    /// **Order matters for a hand-written builder**: the run is built *now*, from the
    /// template this element holds at this moment, so a `text:` setter written after the
    /// child styles nothing it already built. Write the typography first
    /// (`card.text_fs(12).child(label)`), or rely on the `view!` macro, which always
    /// emits props before children. `roadmap/seams.md` carries the deferred fix.
    ///
    /// A list is one child value too — `Vec<T>`, `[T; N]` and a tuple of two to seven
    /// elements all splice — so `col.child(rows)` and three `col.child(row)` calls mean
    /// the same children; the segments differ, the flattened list does not.
    pub fn child<C: IntoSplice>(mut self, c: C) -> Self {
        let mut out = Vec::new();
        {
            let mut run = |content: Prop<String>| self.text_run(content);
            c.splice_into(&mut out, &mut run);
        }
        self.child_segments.push(ChildSegment::Static(out));
        self
    }

    /// One content string → one leaf, carrying this element's `text:` typography.
    ///
    /// The single place a container's typography becomes a run: [`text`](Self::text) and
    /// [`child`](Self::child) both go through it, so a literal child and a computed child
    /// can never disagree about which template they spent.
    fn text_run(&self, content: Prop<String>) -> Element {
        self.text
            .clone()
            .unwrap_or_else(text::build)
            .text(content)
            .into_leaf()
            .into_element()
    }
}

/// One setter per `text:` attribute, delegating to the text element's own typography setter.
///
/// The delegation is the point: `<g text:fs=14>` and `<text fs=14>` must mean the same thing,
/// and the only way to keep them from drifting is to have one implementation behind both. Each
/// signature mirrors the text element's, so a container never accepts a spelling its own text
/// element refuses.
macro_rules! text_props {
    ($($name:ident : $value:ty => $setter:ident),* $(,)?) => {
        impl GroupElement {
            $(
                #[doc = concat!(
                    "Sets the `text:", stringify!($setter), "` typography of this element's own",
                    " runs, exactly as `<text ", stringify!($setter), ">` styles a text element's."
                )]
                pub fn $name(self, value: $value) -> Self {
                    self.with_text(|text| text.$setter(value))
                }
            )*
        }
    };
}

text_props! {
    text_fs: impl IntoLength => fs,
    text_fw: impl IntoProp<u16> => fw,
    text_italic: impl IntoProp<bool> => italic,
    text_font_family: impl IntoProp<String> => font_family,
    text_variations: impl IntoProp<Variations> => variations,
    text_features: impl IntoProp<String> => features,
    text_align: impl IntoProp<TextAlign> => align,
    text_wrap: impl IntoProp<TextWrap> => wrap,
    text_overflow: impl IntoProp<TextOverflow> => overflow,
    text_decoration: impl IntoProp<TextDecoration> => decoration,
    text_max_lines: impl IntoProp<Option<u32>> => max_lines,
    text_selectable: impl IntoProp<bool> => selectable,
    text_editable: impl IntoProp<bool> => editable,
    text_single_line: impl IntoProp<bool> => single_line,
    text_max_chars: impl IntoProp<u32> => max_chars,
    text_selection_fill: impl IntoProp<Chain> => selection_fill,
    text_caret_fill: impl IntoProp<Chain> => caret_fill,
    text_caret_theme: impl IntoProp<CaretTheme> => caret_theme,
    text_split: impl IntoProp<SplitGranularity> => split,
    text_mask: impl IntoProp<SplitGranularity> => mask,
    text_inline: impl IntoProp<bool> => inline,
    text_blend: impl IntoProp<BlendMode> => blend,
    text_glyph_shadow: impl IntoProp<GlyphShadow> => glyph_shadow,
    text_lh: impl IntoProp<LineHeight> => lh,
    text_ls: impl IntoProp<LetterSpacing> => ls,
    text_color: impl IntoProp<Color> => color,
}
