// Responsibility: The text payload of a container — its `text:` typography and the runs it owns.

use super::imports::*;
use super::GroupElement;
use riode_core::dsl::element::IntoElement;
use riode_core::dsl::prop::{IntoProp, Px};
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
    pub fn text<P: IntoProp<String>>(self, content: P) -> Self {
        let template = self.text.clone().unwrap_or_else(text::build);
        let run = template.text(content).into_leaf().into_element();
        self.child(run)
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
