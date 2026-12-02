// Responsibility: Provides shared declaration macros for group literal props.

/// Declares a family of `px`-valued group props from one table: the table is the whole
/// spelling, `define_literal_prop` is the whole expansion.
macro_rules! px_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(crate::__riode_define_literal_prop!($property, $macro, px { $name, });)+
    };
}

mod flow;
pub mod paint;
mod spacing;
mod values;

pub use crate::property_syntax::sizes::*;
pub use flow::*;
pub use paint::*;
pub use spacing::*;
pub use values::*;
