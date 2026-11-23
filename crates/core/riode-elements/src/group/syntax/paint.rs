// Responsibility: Declares group paint, color, blend, and stage-list props.

crate::__private::define_color_prop!(__riode_group_fill_prop, "fill");

pub mod fill {
    pub use __riode_group_fill_prop as __prop;
}

crate::__private::define_blend_prop!(blend, __riode_group_blend_prop, "blend");

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_material_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "material",
                ::riode::prelude::Material,
                ::riode::prelude::Stage,
                ::riode::prelude::GeoFn,
                ; $($value)*
            }
        }
    };
}

pub mod material {
    pub use __riode_group_material_prop as __prop;
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_overlay_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "overlay",
                ::riode::prelude::Overlay,
                ::riode::prelude::Stage,
                ::core::convert::identity,
                ; $($value)*
            }
        }
    };
}

pub mod overlay {
    pub use __riode_group_overlay_prop as __prop;
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_group_effect_prop {
    ($($value:tt)*) => {
        $crate::__private::parse_prop! {
            stage_list {
                "effect",
                ::riode::foundation::Effect,
                ::riode::foundation::EffectStage,
                ::core::convert::identity,
                ; $($value)*
            }
        }
    };
}

pub mod effect {
    pub use __riode_group_effect_prop as __prop;
}
