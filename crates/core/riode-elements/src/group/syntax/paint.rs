// Responsibility: Declares group paint, color, blend, and stage-list props.

crate::__private::define_color_prop!(__riode_group_fill_prop, "fill");

pub mod fill {
    pub use __riode_group_fill_prop as __prop;
}

crate::__private::define_blend_prop!(blend, __riode_group_blend_prop, "blend");

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_surface_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "surface",
                ::riode::prelude::Material,
                ::riode::prelude::Stage,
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
                ::riode::prelude::Material,
                ::riode::prelude::Stage,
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
                ::riode::prelude::AfterChildren,
                ::riode::prelude::Stage,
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
                ::riode::foundation::Effect,
                ::riode::foundation::EffectStage,
                ::core::convert::identity,
                ; $($value)*
            }
        }
    };
}

pub mod composite {
    pub use __riode_group_composite_prop as __prop;
}
