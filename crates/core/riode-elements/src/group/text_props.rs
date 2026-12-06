// Responsibility: The text payload of a container — its `text:` typography and the runs it owns.

use super::imports::*;
use super::GroupElement;
use riode_core::dsl::element::{Element, IntoElement};
use riode_core::dsl::ChildSegment;
use riode_core::dsl::prop::{IntoProp, Prop, Px};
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

    /// Appends one anonymous text run to this element's children.
    ///
    /// This is what a raw text child lowers to: the run becomes an ordinary text leaf laid out
    /// beside the element's other children, carrying this element's `text:` typography. It is a
    /// child, never an inherited style — a nested element resolves its typography from its own
    /// defaults, so `<g text:fs=9><g>"x"</g></g>` leaves the inner run at its own size.
    /// The run spends the template this element holds *at call time* — write the
    /// `text:` setters first in a hand-written builder (see [`children`](Self::children)).
    pub fn text<P: IntoProp<String>>(self, content: P) -> Self {
        let run = self.text_run(content.into_prop());
        self.child(run)
    }

    /// Appends one raw child value — an element tree, or text this element owns.
    ///
    /// The `view!` macro sends every `{…}` child through here, because only the type knows
    /// which of the two it is: `<col>{message}</col>` and `<col>{some_element}</col>` are the
    /// same spelling. Text lands exactly where a literal child lands — one run carrying this
    /// element's `text:` typography — so `{message}` and `"message"` cannot drift apart, and
    /// neither inherits into a nested element.
    ///
    /// Named for the trait it drives: a splice is a value flattened into the child list, the
    /// same word [`flatten_segments`](riode_core::dsl::flatten_segments) already uses.
    /// The run spends the template this element holds *at call time* — write the
    /// `text:` setters first in a hand-written builder (see [`children`](Self::children)).
    pub fn splice<C: IntoSplice>(self, c: C) -> Self {
        self.children(c)
    }

    /// Appends the children of one value — elements, or text this element owns.
    ///
    /// The one place a child list is built: [`child`](Self::child) and
    /// [`splice`](Self::splice) both come through here, so "which template does a
    /// computed child spend" has a single answer, and it is this element's.
    ///
    /// **Order matters for a hand-written builder**: the run is built *now*, from the
    /// template this element holds at this moment, so a `text:` setter written after the
    /// child styles nothing it already built. Write the typography first
    /// (`card.text_fs(12).child(label)`), or rely on the `view!` macro, which always
    /// emits props before children. `roadmap/seams.md` carries the deferred fix: the
    /// segment would have to carry the `Prop<String>` so the run is built when the tree
    /// is, which means a `ChildSegment` variant the container resolves in `into_def`.
    pub fn children<C: IntoSplice>(mut self, c: C) -> Self {
        let mut out = Vec::new();
        {
            let mut run = |content: Prop<String>| self.text_run(content);
            c.splice_into(&mut out, &mut run);
        }
        self.child_segments.push(ChildSegment::Static(out));
        self
    }

    /// Appends one child value — an element tree, or text this element owns.
    ///
    /// One name for both halves. `child` and [`splice`](Self::splice) used to take
    /// different traits — `IntoChildList` (elements only) on `child`, `IntoSplice`
    /// (elements or text) on `splice` — so two adjacent methods on one type disagreed
    /// about whether text was a child: `card.child(label)` with a `Prop<String>` was an
    /// error while `card.splice(label)` worked (`roadmap/seams.md`). The wider trait is
    /// the right one, because the container owns the typography and can build the run
    /// either way.
    pub fn child<C: IntoSplice>(self, c: C) -> Self {
        self.children(c)
    }

    /// One content string → one leaf, carrying this element's `text:` typography.
    ///
    /// The single place a container's typography becomes a run: [`text`](Self::text) and
    /// [`splice`](Self::splice) both go through it, so a literal child and a computed child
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
    text_fs: impl Px => fs,
    text_fw: u16 => fw,
    text_italic: bool => italic,
    text_font_family: impl Into<String> => font_family,
    text_variations: impl Into<Variations> => variations,
    text_features: impl Into<String> => features,
    text_align: impl Into<TextAlign> => align,
    text_wrap: impl Into<TextWrap> => wrap,
    text_overflow: impl Into<TextOverflow> => overflow,
    text_decoration: impl Into<TextDecoration> => decoration,
    text_max_lines: impl Into<Option<u32>> => max_lines,
    text_selectable: bool => selectable,
    text_editable: bool => editable,
    text_single_line: bool => single_line,
    text_max_chars: u32 => max_chars,
    text_selection_fill: impl Into<Chain> => selection_fill,
    text_caret_fill: impl Into<Chain> => caret_fill,
    text_caret_theme: CaretTheme => caret_theme,
    text_split: impl Into<SplitGranularity> => split,
    text_mask: impl Into<SplitGranularity> => mask,
    text_inline: bool => inline,
    text_blend: impl Into<BlendMode> => blend,
    text_text_shadow: impl Into<GlyphShadow> => text_shadow,
    text_lh: impl Into<LineHeight> => lh,
    text_ls: impl Into<LetterSpacing> => ls,
    text_color: impl Into<Color> => color,
    text_on_input: impl Fn(&str) + 'static => on_input,
}
