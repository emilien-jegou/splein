// Responsibility: Provides shared declaration macros for group literal props.

macro_rules! define_literal_prop {
    ($property:ident, $macro:ident, $grammar:ident { $($config:tt)* }) => {
        #[doc(hidden)]
        #[macro_export]
        macro_rules! $macro {
            ($value:literal) => {
                $crate::__private::parse_prop! {
                    $grammar { $($config)* ; $value }
                }
            };
        }

        pub mod $property {
            pub use $macro as __prop;
        }
    };
}

mod flow;
mod paint;
mod spacing;
mod values;

pub use crate::property_syntax::sizes::*;
pub use flow::*;
pub use paint::*;
pub use spacing::*;
pub use values::*;
