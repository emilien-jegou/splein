// Responsibility: Defines property-owned text RSX literal macros.

pub use crate::property_syntax::sizes::*;

macro_rules! line_height_property {
    ($name:ident, $property:literal) => {
        crate::__riode_define_prop_macro!(
            $name,
            numeric_unit {
                $property,
                // No bare number: a multiplier is spelled as a percentage (`150%`), so `1.5` states
                // no unit and means nothing.
                "Use a percentage (`150%`), or a length in points (`24pt`).",
                "%" => ::riode_primitives::text::LineHeight::Multiple, 0.01,
                "pt" => ::riode_primitives::text::LineHeight::Absolute, 1.0,
            }
        );
    };
}

crate::__riode_define_prop_macro!(
    __riode_text_align_prop,
    enum {
        "align",
        "Use `start`/`left`, `center`, `end`/`right`, or `justify`.",
        "start" => ::riode_primitives::text::TextAlign::Start,
        "left" => ::riode_primitives::text::TextAlign::Start,
        "center" => ::riode_primitives::text::TextAlign::Center,
        "middle" => ::riode_primitives::text::TextAlign::Center,
        "end" => ::riode_primitives::text::TextAlign::End,
        "right" => ::riode_primitives::text::TextAlign::End,
        "justify" => ::riode_primitives::text::TextAlign::Justify,
        "justified" => ::riode_primitives::text::TextAlign::Justify,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_wrap_prop,
    enum {
        "wrap",
        "Use `wrap`, `nowrap`, or `balance`.",
        "wrap" => ::riode_primitives::text::TextWrap::Wrap,
        "normal" => ::riode_primitives::text::TextWrap::Wrap,
        "prewrap" => ::riode_primitives::text::TextWrap::Wrap,
        "nowrap" => ::riode_primitives::text::TextWrap::NoWrap,
        "no" => ::riode_primitives::text::TextWrap::NoWrap,
        "none" => ::riode_primitives::text::TextWrap::NoWrap,
        "balance" => ::riode_primitives::text::TextWrap::Balance,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_overflow_prop,
    enum {
        "overflow",
        "Use `clip` or `ellipsis`.",
        "clip" => ::riode_primitives::text::TextOverflow::Clip,
        "ellipsis" => ::riode_primitives::text::TextOverflow::Ellipsis,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_decoration_prop,
    flags {
        "decoration",
        "Use `none`, `underline`, `line-through`, or `overline`.",
        ::riode_primitives::text::TextDecoration::NONE,
        "underline" => ::riode_primitives::text::TextDecoration::UNDERLINE,
        "line-through" => ::riode_primitives::text::TextDecoration::LINE_THROUGH,
        "strike" => ::riode_primitives::text::TextDecoration::LINE_THROUGH,
        "overline" => ::riode_primitives::text::TextDecoration::OVERLINE,
    }
);

// `split=` and `mask=` are SplitText granularities, one word per variant.
//
// They used to have no grammar at all, which made them the one property in the `text:`
// namespace an author could not spell: `<col text:split="words">` was a `cannot find split in
// syntax` compile error while `split={SplitGranularity::Words}` was fine. The words are the
// variants and the singular a stylesheet-trained author writes.
crate::__riode_define_prop_macro!(
    __riode_text_split_prop,
    enum {
        "split",
        "Use `chars`, `words`, or `lines`.",
        "chars" => ::riode_primitives::text::SplitGranularity::Chars,
        "char" => ::riode_primitives::text::SplitGranularity::Chars,
        "characters" => ::riode_primitives::text::SplitGranularity::Chars,
        "words" => ::riode_primitives::text::SplitGranularity::Words,
        "word" => ::riode_primitives::text::SplitGranularity::Words,
        "lines" => ::riode_primitives::text::SplitGranularity::Lines,
        "line" => ::riode_primitives::text::SplitGranularity::Lines,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_mask_prop,
    enum {
        "mask",
        "Use `chars`, `words`, or `lines`.",
        "chars" => ::riode_primitives::text::SplitGranularity::Chars,
        "char" => ::riode_primitives::text::SplitGranularity::Chars,
        "characters" => ::riode_primitives::text::SplitGranularity::Chars,
        "words" => ::riode_primitives::text::SplitGranularity::Words,
        "word" => ::riode_primitives::text::SplitGranularity::Words,
        "lines" => ::riode_primitives::text::SplitGranularity::Lines,
        "line" => ::riode_primitives::text::SplitGranularity::Lines,
    }
);

crate::__riode_define_prop_macro!(__riode_text_fs_prop, length_value { "fs", });
crate::__riode_define_prop_macro!(
    __riode_text_margin_prop,
    box_spacing { "margin", ::riode::foundation::Margin, }
);
crate::__private::define_blend_prop!(blend, __riode_text_blend_prop, "blend");
crate::__riode_define_prop_macro!(__riode_text_selectable_prop, bool { "selectable", });
crate::__riode_define_prop_macro!(__riode_text_editable_prop, bool { "editable", });
crate::__riode_define_prop_macro!(__riode_text_single_line_prop, bool { "single_line", });
crate::__riode_define_prop_macro!(
    __riode_text_max_chars_prop,
    integer { "max_chars", "u32", 0, 1_000_000, }
);
crate::__riode_define_prop_macro!(__riode_text_fw_prop, weight { "fw", });
crate::__riode_define_prop_macro!(
    __riode_text_max_lines_prop,
    integer { "max_lines", "u32", 0, 4294967295, }
);
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_text_selection_fill_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "selection_fill",
                ::riode::foundation::Chain,
                ::riode::foundation::Pass,
                ::riode::foundation::GeoFn,
                solid = ::riode::foundation::Solid,
                ; $($value)*
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_text_caret_fill_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "caret_fill",
                ::riode::foundation::Chain,
                ::riode::foundation::Pass,
                ::riode::foundation::GeoFn,
                solid = ::riode::foundation::Solid,
                ; $($value)*
            }
        }
    };
}

crate::__riode_define_literal_prop!(
    glyph_shadow,
    __riode_text_glyph_shadow_prop,
    glyph_shadow { "glyph_shadow", }
);

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_text_font_family_prop {
    ($($value:tt)*) => { $($value)* };
}

crate::__private::define_color_prop!(__riode_text_color_prop, "color");
crate::__private::define_color_prop!(__riode_text_color_named_prop, "text_color");
line_height_property!(__riode_text_lh_prop, "lh");

crate::__riode_define_prop_macro!(
    __riode_text_ls_prop,
    numeric_unit {
        "ls",
        // No bare number: tracking is `0.05em` (a fraction of the type size) or `1.5pt`.
        "Use a length (`1.5pt`, `1px`), or `em` for a gap that scales with the type size.",
        "em" => ::riode_primitives::text::LetterSpacing::Em, 1.0,
        "pt" => ::riode_primitives::text::LetterSpacing::points, 1.0,
        "px" => ::riode_primitives::text::LetterSpacing::device, 1.0,
    }
);

crate::__riode_define_prop_macro!(__riode_text_italic_prop, bool { "italic", });

/// The axis list and the feature list are authored strings, and their grammars belong to the
/// shaper: a parser here would be a second, differently-wrong copy of `"opsz 32, wght 320"` and
/// `"ss01" 1`. These two pass the value through to a setter that takes it as one.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_text_variations_prop {
    ($($value:tt)*) => { $($value)* };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_text_features_prop {
    ($($value:tt)*) => { $($value)* };
}

mod aliases;
pub use aliases::*;

#[cfg(test)]
mod tests {
    use super::super::axes::LetterSpacing;

    /// The four grammars, lowered the way `view!` lowers them.
    ///
    /// The macros are in textual scope here because they are private parser
    /// implementations. Their procedural expansion resolves core paths from
    /// this crate's direct `riode-core` dependency; downstream views exercise
    /// the public `text::syntax::ls::__prop!` entry point.
    #[test]
    fn the_glyph_shadow_literal_lowers_to_the_payload() {
        use riode_core::foundation::Color;
        use riode_core::scene::glyph_shadow::GlyphShadow;
        let lowered = __riode_text_glyph_shadow_prop!("0pt 2pt 12pt 0pt #00000080");
        let expected = GlyphShadow::web_like()
            .offset_x(0.0)
            .offset_y(2.0)
            .blur(12.0)
            .spread(0.0)
            .color(Color::rgba8().r(0).g(0).b(0).a(0x80).call())
            .call();
        assert_eq!(lowered, expected);
        assert_eq!(
            __riode_text_glyph_shadow_prop!("none"),
            GlyphShadow::elevation(0.0)
        );
    }

    #[test]
    fn the_literal_grammars_lower_to_the_axes() {
        assert_eq!(
            __riode_text_ls_prop!("0.05em"),
            LetterSpacing::Em(0.05),
            "`em` is a fraction of the type size"
        );
        assert_eq!(__riode_text_ls_prop!("1.5pt"), LetterSpacing::points(1.5));
        // A written length names its unit here as everywhere else. The unquoted `ls=1.6` is the
        // short form, and the `&str` twin reads a bare number as a number that states no unit.
        assert_eq!(
            LetterSpacing::from("1.5"),
            LetterSpacing::points(0.0),
            "an unstated unit is refused, and the twin falls back to no tracking"
        );
        assert!(__riode_text_italic_prop!("true"));
        // The list grammars are the shaper's, so they hand the string over untouched.
        assert_eq!(__riode_text_variations_prop!("wght 900"), "wght 900");
        assert_eq!(__riode_text_features_prop!("ss01, tnum"), "ss01, tnum");
    }
}
