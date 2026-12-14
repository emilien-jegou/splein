//! Text-owned named properties.
//!
//! These properties target `TextConfig` and are intentionally separate from
//! the group paint contract in core.
//!
//! One marker per `text:` attribute of the schema table, named the row's name: the macro lowers
//! `text:fs=` and `text_fs=` to `prop::<text_fs>` and `if @x { text:fs=… }` to
//! `prop_when::<text_fs>`, so a row without a marker is an attribute the tree cannot reach. There is
//! one entry per attribute the run reads at all: a setter is sugar over the marker, never a second
//! write.

use super::config::TextConfig;
use super::{CaretTheme, LetterSpacing, LineHeight, SplitGranularity, TextAlign, TextDecoration};
use super::{TextOverflow, TextWrap, Variations};
use super::fonts::FontStyle;
use riode_core::foundation::{Chain, Color, Length};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::scene::glyph_shadow::GlyphShadow;

/// A property capability implemented by the text element family.
pub trait TextViewProp: 'static {
    type Args: Clone + 'static;

    /// Apply this property to text configuration.
    fn apply(args: Self::Args, config: &mut TextConfig);
}

/// The identity conversions: a text type already is the slot's type.
///
/// Here rather than beside each type, because they exist for the markers below: a prop slot that
/// takes `IntoProp<LineHeight>` has to accept a `LineHeight` before it can accept a binding of one.
macro_rules! impl_text_prop_identity {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoProp<$ty> for $ty {
                fn into_prop(self) -> Prop<$ty> {
                    Prop::Static(self)
                }
            }
        )*
    };
}

impl_text_prop_identity!(
    LineHeight,
    LetterSpacing,
    TextAlign,
    TextWrap,
    TextOverflow,
    TextDecoration,
    Variations,
    SplitGranularity,
    CaretTheme,
    FontStyle,
);

/// The variable-font axis list is authored as one string — `variations="opsz 32, wght 320"` — and
/// its grammar is the shaper's, so the literal reaches the same `From<&str>` the setter used to take.
impl IntoProp<Variations> for &'static str {
    fn into_prop(self) -> Prop<Variations> {
        Prop::Static(Variations::from(self))
    }
}

/// A number where the slot takes the policy type: `lh=16` is a fixed 16px line height, `lh=1.5` a
/// multiple, `ls=1.6` a pixel gap and `ls="0.05em"` one that scales. The richer grammars live in
/// the syntax macros; these keep the plain spellings the setters always accepted.
macro_rules! impl_text_prop_from {
    ($ty:ty, $($src:ty),* $(,)?) => {
        $(
            impl IntoProp<$ty> for $src {
                fn into_prop(self) -> Prop<$ty> {
                    Prop::Static(<$ty>::from(self))
                }
            }
        )*
    };
}

impl_text_prop_from!(LineHeight, f32, i32, u32, &'static str);
impl_text_prop_from!(LetterSpacing, f32, i32, u32, &'static str);
impl_text_prop_from!(Variations, Vec<super::fonts::FontVariation>);
impl_text_prop_from!(SplitGranularity, &'static str);

/// One marker, one `TextConfig` field, one doc line per attribute.
///
/// The `apply` body is the field write, nothing else: a marker that composed two fields would be a
/// setter wearing a marker's name, and the schema table would then describe something the run does
/// not actually have.
macro_rules! text_prop_markers {
    ($($(#[doc = $doc:literal])* $name:ident : $args:ty => |$args_name:ident, $config:ident| $apply:expr),* $(,)?) => {
        $(
            $(#[doc = $doc])*
            #[allow(non_camel_case_types)]
            pub struct $name;

            impl TextViewProp for $name {
                type Args = $args;

                fn apply($args_name: Self::Args, $config: &mut TextConfig) {
                    $apply
                }
            }
        )*
    };
}

text_prop_markers! {
    /// The run's ink: what `color=` and `text:color=` both write, as one entry.
    text_color: Color => |color, config| config.color = color,

    /// How the run composites into the layer it lands in: `<text blend="multiply">`, or the
    /// container's `text:blend=` for every run it owns.
    ///
    /// Not a glyph attribute — the leaf turns it into a layer of its own with this landing blend,
    /// which is the point of the property: a run can darken what is under it, like any other box.
    text_blend: riode_core::foundation::BlendMode => |mode, config| config.blend = mode,

    /// The run's shadow, with the grammar `shadow=` takes on a box.
    text_glyph_shadow: GlyphShadow => |shadow, config| config.text_shadow = Some(shadow),

    /// The run's shadow, spelled as the leaf's own attribute (`<text glyph-shadow=…>`).
    glyph_shadow: GlyphShadow => |shadow, config| config.text_shadow = Some(shadow),

    /// The type size, in logical pixels: a length, never a multiplier.
    /// The type size, as a length: `fs=14` and `fs="12px"` are both answers, and the device one is
    /// resolved here, where the run is shaped and the surface's scale is known.
    text_fs: Length => |size, config| config.size = size.resolve().get(),

    /// The type weight, in the OpenType `wght` range.
    text_fw: u16 => |weight, config| config.weight = weight,

    /// The italic *face* — not a synthesised slant.
    text_italic: bool => |on, config| config.style = if on { FontStyle::Italic } else { FontStyle::Normal },

    /// Variable-font axes: `variations="opsz 32, wght 320"`.
    text_variations: Variations => |axes, config| config.variations = axes.0,

    /// The first family the resolver tries, before the database's fallback.
    text_font_family: String => |family, config| config.family = Some(family),

    /// OpenType features, in CSS `font-feature-settings` spelling.
    text_features: String => |features, config| config.features = Some(features),

    /// The line height policy: a multiple of the size, or a fixed length.
    text_lh: LineHeight => |height, config| config.line_height = height,

    /// Tracking between characters.
    text_ls: LetterSpacing => |spacing, config| config.letter_spacing = spacing,

    /// Horizontal alignment of lines within the paragraph box.
    text_align: TextAlign => |align, config| config.align = align,

    /// Line-breaking policy: wrap, refuse, or balance.
    text_wrap: TextWrap => |wrap, config| config.wrap = wrap,

    /// What is drawn past the line budget.
    text_overflow: TextOverflow => |overflow, config| config.overflow = overflow,

    /// Decoration lines drawn under or over the run.
    text_decoration: TextDecoration => |decoration, config| config.decoration = decoration,

    /// The line budget, or none for unbounded.
    text_max_lines: Option<u32> => |lines, config| config.max_lines = lines,

    /// Whether the run participates in mouse text selection.
    text_selectable: bool => |on, config| config.selectable = on,

    /// Highlight painted behind the selected range.
    text_selection_fill: Chain => |fill, config| config.selection_fill = Some(fill),

    /// Material painted as the caret.
    text_caret_fill: Chain => |fill, config| config.caret_fill = Some(fill),

    /// How the caret blinks.
    text_caret_theme: CaretTheme => |theme, config| config.caret_theme = Some(theme),

    /// SplitText granularity: the pieces the run divides into for animation.
    text_split: SplitGranularity => |granularity, config| config.split = Some(granularity),

    /// The granularity the pieces' glyphs clip to.
    text_mask: SplitGranularity => |granularity, config| config.mask = Some(granularity),

    /// Whether this run continues the line its neighbours are on, which is how a copy joins it.
    text_inline: bool => |on, config| config.inline = on,

    /// Whether this run accepts editing keys and mutates its own content.
    text_editable: bool => |on, config| config.editable = on,

    /// Whether this run is a single line: no `Enter`, no soft wrap.
    text_single_line: bool => |on, config| config.single_line = on,

    /// The largest number of `char`s this run accepts.
    text_max_chars: u32 => |max, config| config.max_chars = Some(max as usize),
}
