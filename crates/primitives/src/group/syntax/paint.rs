// Responsibility: Declares group paint, color, blend, and stage-list props.

// `fill` takes the paint grammar: every colour spelling, plus
// `linear-gradient(...)` — lowered at macro expansion, no runtime parser.
// The colour words (`transparent`, `black`, `white`, `red`, `green`, `blue`) are
// the parser's, not this prop's: they mean one thing in every paint prop, so the
// list is not repeated here.
// The gradient constructor is an absolute path into `riode-primitives`;
// token emission only, resolved in the downstream crate.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_fill_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            paint {
                "fill",
                ::riode::foundation::Color::hex,
                ::riode::foundation::Color::rgba,
                ::riode_primitives::primitives::fill::Gradient::linear,
                ;
                $value
            }
        }
    };
}

pub mod fill {
    pub use __riode_group_fill_prop as __prop;
}

// `shadow` is the CSS box-shadow grammar minus inset, lowered at macro
// expansion to `ShadowProp::css(x, y, blur, spread, color)`.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_shadow_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            shadow {
                "shadow",
                ;
                $value
            }
        }
    };
}

pub mod shadow {
    pub use __riode_group_shadow_prop as __prop;
}

// `filter` is the CSS filter-function grammar — saturate/grayscale/
// brightness/contrast/invert/hue-rotate, comma-chained — lowered at macro
// expansion to a `FilterProp` into the composite — one composed matrix, however many members
// the list names.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_filter_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            filter {
                "filter",
                ;
                $value
            }
        }
    };
}

pub mod filter {
    pub use __riode_group_filter_prop as __prop;
}

// `outline` is width, colour, optional offset gap, lowered at macro
// expansion to `OutlineProp::new(width, color, gap)`.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_outline_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            outline {
                "outline",
                ;
                $value
            }
        }
    };
}

pub mod outline {
    pub use __riode_group_outline_prop as __prop;
}

// `stroke` is width, optional colour, lowered at macro expansion to
// `StrokeProp::new(width, color)`.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_stroke_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            stroke {
                "stroke",
                ;
                $value
            }
        }
    };
}

pub mod stroke {
    pub use __riode_group_stroke_prop as __prop;
}

// A rule on one edge, or on one axis: the same value grammar as `stroke`, because a rule that could
// not state its width and colour the way a border does would be a second vocabulary for one idea.
macro_rules! side_stroke_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(
            #[doc(hidden)]
            #[macro_export]
            macro_rules! $macro {
                ($value:literal) => {
                    $crate::__private::parse_prop! {
                        stroke {
                            $name,
                            ;
                            $value
                        }
                    }
                };
            }

            pub mod $property {
                pub use $macro as __prop;
            }
        )+
    };
}

side_stroke_props!(
    stroke_t => __riode_group_stroke_t_prop: "stroke_t",
    stroke_r => __riode_group_stroke_r_prop: "stroke_r",
    stroke_b => __riode_group_stroke_b_prop: "stroke_b",
    stroke_l => __riode_group_stroke_l_prop: "stroke_l",
    stroke_x => __riode_group_stroke_x_prop: "stroke_x",
    stroke_y => __riode_group_stroke_y_prop: "stroke_y",
);

// `shape` is the clip-shape grammar: `rect`, `rounded r…`, `squircle r [exp]`,
// lowered at macro expansion to a `Shape` constructor.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_shape_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            shape {
                "shape",
                ;
                $value
            }
        }
    };
}

pub mod shape {
    pub use __riode_group_shape_prop as __prop;
}

// `mask` is the mask-expression grammar — `box(24) minus band(45, 40)` —
// lowered at macro expansion to a `Mask` value.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_mask_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            mask_expr {
                "mask",
                ;
                $value
            }
        }
    };
}

pub mod mask {
    pub use __riode_group_mask_prop as __prop;
}

// `transform` is the transform-list grammar — `rotate 12 scale 1.2` — lowered
// at macro expansion to a `Transform` matrix.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_transform_prop {
    ($value:literal) => {
        $crate::__private::parse_prop! {
            transform_list {
                "transform",
                ;
                $value
            }
        }
    };
}

pub mod transform {
    pub use __riode_group_transform_prop as __prop;
}

crate::__private::define_blend_prop!(blend, __riode_group_blend_prop, "blend");

// The paint grammar under its grammar name: `#[prop(grammar = paint)]` resolves
// here, the same macros `fill` exposes (T6.1/T6.3 — the attribute names the
// grammar, and the grammar name is the module name).
#[allow(clippy::module_inception, unreachable_pub, unused_imports)]
pub mod paint {
    pub use super::fill::__prop;
}
