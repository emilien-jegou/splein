// Responsibility: Declares group paint, color, blend, and stage-list props.

// `fill` takes the paint grammar: every colour spelling, plus
// `linear-gradient(...)` — lowered at macro expansion, no runtime parser.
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
                "transparent" => ::riode::foundation::Color::TRANSPARENT,
                "black" => ::riode::foundation::Color::BLACK,
                "white" => ::riode::foundation::Color::WHITE,
                "red" => ::riode::foundation::Color::RED,
                "green" => ::riode::foundation::Color::GREEN,
                "blue" => ::riode::foundation::Color::BLUE,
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
// expansion to a `FilterProp` (or `FilterChainProp`) into the composite.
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

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_surface_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "surface",
                ::riode::prelude::Chain,
                ::riode::prelude::Pass,
                ::riode::prelude::GeoFn,
                ; $($value)*
            }
        }
    };
}

pub mod surface {
    pub use __riode_group_surface_prop as __prop;
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_underlay_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "underlay",
                ::riode::prelude::Chain,
                ::riode::prelude::Pass,
                ::riode::prelude::GeoFn,
                ; $($value)*
            }
        }
    };
}

pub mod underlay {
    pub use __riode_group_underlay_prop as __prop;
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_after_children_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "after_children",
                ::riode::prelude::Chain,
                ::riode::prelude::Pass,
                ::core::convert::identity,
                ; $($value)*
            }
        }
    };
}

pub mod after_children {
    pub use __riode_group_after_children_prop as __prop;
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_composite_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "composite",
                ::riode::foundation::Chain,
                ::riode::foundation::Pass,
                ::core::convert::identity,
                ; $($value)*
            }
        }
    };
}

pub mod composite {
    pub use __riode_group_composite_prop as __prop;
}
// The paint grammar under its grammar name: `#[grammar(paint)]` resolves
// here, the same macros `fill` exposes (T6.1/T6.3 — the attribute names the
// grammar, and the grammar name is the module name).
#[allow(clippy::module_inception, unreachable_pub, unused_imports)]
pub mod paint {
    pub use super::fill::__prop;
}
