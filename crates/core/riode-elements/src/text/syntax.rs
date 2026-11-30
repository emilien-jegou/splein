// Responsibility: Defines property-owned text RSX literal macros.

pub use crate::property_syntax::sizes::*;

macro_rules! line_height_property {
    ($name:ident, $property:literal) => {
        crate::__riode_define_prop_macro!(
            $name,
            numeric_unit {
                $property,
                "Use a multiplier or a pixel value.",
                ::riode::text::LineHeight::Multiple,
                1.0,
                "%" => ::riode::text::LineHeight::Multiple, 0.01,
                "px" => ::riode::text::LineHeight::Absolute, 1.0,
            }
        );
    };
}

crate::__riode_define_prop_macro!(
    __riode_text_align_prop,
    enum {
        "align",
        "Use `start`/`left`, `center`, `end`/`right`, or `justify`.",
        "start" => ::riode::text::TextAlign::Start,
        "left" => ::riode::text::TextAlign::Start,
        "center" => ::riode::text::TextAlign::Center,
        "middle" => ::riode::text::TextAlign::Center,
        "end" => ::riode::text::TextAlign::End,
        "right" => ::riode::text::TextAlign::End,
        "justify" => ::riode::text::TextAlign::Justify,
        "justified" => ::riode::text::TextAlign::Justify,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_wrap_prop,
    enum {
        "wrap",
        "Use `wrap`, `nowrap`, or `balance`.",
        "wrap" => ::riode::text::TextWrap::Wrap,
        "normal" => ::riode::text::TextWrap::Wrap,
        "prewrap" => ::riode::text::TextWrap::Wrap,
        "nowrap" => ::riode::text::TextWrap::NoWrap,
        "no" => ::riode::text::TextWrap::NoWrap,
        "none" => ::riode::text::TextWrap::NoWrap,
        "balance" => ::riode::text::TextWrap::Balance,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_overflow_prop,
    enum {
        "overflow",
        "Use `clip` or `ellipsis`.",
        "clip" => ::riode::text::TextOverflow::Clip,
        "ellipsis" => ::riode::text::TextOverflow::Ellipsis,
    }
);

crate::__riode_define_prop_macro!(
    __riode_text_decoration_prop,
    flags {
        "decoration",
        "Use `none`, `underline`, `line-through`, or `overline`.",
        ::riode::text::TextDecoration::NONE,
        "underline" => ::riode::text::TextDecoration::UNDERLINE,
        "line-through" => ::riode::text::TextDecoration::LINE_THROUGH,
        "strike" => ::riode::text::TextDecoration::LINE_THROUGH,
        "overline" => ::riode::text::TextDecoration::OVERLINE,
    }
);

crate::__riode_define_prop_macro!(__riode_text_s_prop, px { "s", });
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
crate::__riode_define_prop_macro!(
    __riode_text_weight_prop,
    integer { "weight", "u16", 0, 65535, }
);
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
                ::riode::prelude::Chain,
                ::riode::prelude::Pass,
                ::riode::prelude::GeoFn,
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
                ::riode::prelude::Chain,
                ::riode::prelude::Pass,
                ::riode::prelude::GeoFn,
                ; $($value)*
            }
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_text_font_family_prop {
    ($($value:tt)*) => { $($value)* };
}

crate::__private::define_color_prop!(__riode_text_color_prop, "color");
crate::__private::define_color_prop!(__riode_text_color_named_prop, "text_color");
line_height_property!(__riode_text_lh_prop, "lh");

mod aliases;
pub use aliases::*;
