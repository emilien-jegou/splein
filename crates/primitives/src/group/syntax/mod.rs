// Responsibility: Provides shared declaration macros for group literal props.

/// Declares a family of laid-out length group props from one table: the table is the whole
/// spelling, `define_literal_prop` is the whole expansion.
macro_rules! length_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(crate::__riode_define_literal_prop!($property, $macro, length { $name, });)+
    };
}

/// One side or axis of a box spacing, which is an `Inset` and not a number: `pl="10%"`.
macro_rules! box_side_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(crate::__riode_define_literal_prop!($property, $macro, box_side { $name, });)+
    };
}

/// A distance whose unit survives to layout — `Length`, not a number.
///
/// The door for a property that resolves late and takes no share: `gap_x`, and the radius, text size
/// and bound properties once their settle lands.
macro_rules! length_value_props {
    ($($property:ident => $macro:ident : $name:literal),+ $(,)?) => {
        $(crate::__riode_define_literal_prop!($property, $macro, length_value { $name, });)+
    };
}

mod imports {
    /// The shared enum-valued literal-prop macro, gathered here per the module
    /// boundary rule so the syntax files never reach past their folder.
    pub(super) use crate::enum_prop;
}

mod flow;
pub mod paint;
mod spacing;
mod values;
mod a11y;

pub use crate::property_syntax::sizes::*;
pub use a11y::*;
pub use flow::*;
pub use paint::*;
pub use spacing::*;
pub use values::*;
