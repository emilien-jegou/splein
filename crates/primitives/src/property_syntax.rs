// Responsibility: Shares syntax contracts reused by element properties.

/// Declares one enum-valued literal prop: the names, their variants and the
/// help text are the caller's, the `__riode_define_literal_prop` lowering
/// is this macro's. Defined here because several syntax files spell props
/// through it, and macro_rules resolve in declaration order.
#[doc(hidden)]
#[macro_export]
macro_rules! enum_prop {
    ($property:ident, $macro:ident, $name:literal, $help:literal, {
        $($variant:literal => $value:expr),+ $(,)?
    }) => {
        $crate::__riode_define_literal_prop!($property, $macro, enum {
            $name,
            $help,
            $($variant => $value,)+
        });
    };
}

pub mod sizes {
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __riode_size_prop {
        ($property:ident, $value:literal) => {
            // One type path, not one per variant: the grammar owns the
            // vocabulary and therefore which variant each word means.
            $crate::__private::parse_prop! {
                size {
                    $property,
                    ::riode::foundation::Size,
                    ; $value
                }
            }
        };
    }

    macro_rules! declare_size_properties {
        ($($property:ident => $variant:ident => $conditional:literal,)+) => {
            $(
                pub mod $property {
                    pub use crate::__riode_size_prop as __prop;
                }
            )+
        };
    }

    /// The size grammar on its own — `sizing!("100vw")` — for a size built in
    /// Rust rather than written on a `w`/`h` attribute. The property name only
    /// shapes the error text, so it reads `size`.
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __riode_size_grammar {
        ($value:literal) => {
            $crate::__riode_size_prop!(size, $value)
        };
    }

    /// The grammar path the facade re-exports as `sizing!`.
    pub mod sizing {
        pub use crate::__riode_size_grammar as __prop;
    }

    // The element size vocabulary, spelled here: `w`/`h`, both supporting
    // conditional layout. Two lines — no schema table, no shared macro.
    declare_size_properties!(w => W => true, h => H => true,);
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_define_blend_prop {
    ($property:ident, $parser:ident, $name:literal) => {
        #[doc(hidden)]
        #[macro_export]
        macro_rules! $parser {
            ($value:literal) => {
                $crate::__private::parse_prop! {
                    enum {
                        $name,
                        "Use a supported blend mode such as `normal`, `multiply`, or `screen`.",
                        "normal" => ::riode::foundation::BlendMode::Normal,
                        "multiply" => ::riode::foundation::BlendMode::Multiply,
                        "screen" => ::riode::foundation::BlendMode::Screen,
                        "overlay" => ::riode::foundation::BlendMode::Overlay,
                        "darken" => ::riode::foundation::BlendMode::Darken,
                        "lighten" => ::riode::foundation::BlendMode::Lighten,
                        "color-dodge" => ::riode::foundation::BlendMode::ColorDodge,
                        "color-burn" => ::riode::foundation::BlendMode::ColorBurn,
                        "hard-light" => ::riode::foundation::BlendMode::HardLight,
                        "soft-light" => ::riode::foundation::BlendMode::SoftLight,
                        "difference" => ::riode::foundation::BlendMode::Difference,
                        "exclusion" => ::riode::foundation::BlendMode::Exclusion,
                        "hue" => ::riode::foundation::BlendMode::Hue,
                        "saturation" => ::riode::foundation::BlendMode::Saturation,
                        "color" => ::riode::foundation::BlendMode::Color,
                        "luminosity" => ::riode::foundation::BlendMode::Luminosity,
                        "add" => ::riode::foundation::BlendMode::Additive,
                        "additive" => ::riode::foundation::BlendMode::Additive;
                        $value
                    }
                }
            };
        }

        pub mod $property {
            pub use $parser as __prop;
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __riode_define_color_prop {
    ($parser:ident, $name:literal) => {
        #[doc(hidden)]
        #[macro_export]
        macro_rules! $parser {
            ($value:literal) => {
                $crate::__private::parse_prop! {
                    color {
                        $name,
                        ::riode::foundation::Color::hex,
                        ::riode::foundation::Color::rgba,
                        ;
                        $value
                    }
                }
            };
        }
    };
}

/// Declares one RSX literal macro: the grammar, its help text and its value are the caller's,
/// the `parse_prop!` lowering is this macro's.
///
/// Separate from the module declaration below because one attribute may be reachable under
/// several property paths (`color` and `text_color`), which is a syntax decision, not a
/// lowering one.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_define_prop_macro {
    ($macro:ident, $kind:ident { $($grammar:tt)* }) => {
        #[doc(hidden)]
        #[macro_export]
        macro_rules! $macro {
            ($value:literal) => {
                $crate::__private::parse_prop! {
                    $kind { $($grammar)* ; $value }
                }
            };
            // A tuple spelling — `p=(8, 16, _, 36)` — is one parenthesised token tree, and it is
            // *not* a literal precisely because `_` is a word rather than Rust's. The grammar reads
            // it; a value that is not a tuple passes through as the expression it was.
            ($value:tt) => {
                $crate::__private::parse_prop! {
                    $kind { $($grammar)* ; $value }
                }
            };
        }
    };
}

/// Exposes a declared macro under `property::__prop`, the path `view!` resolves an attribute by.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_define_prop_module {
    ($property:ident, $macro:ident) => {
        pub mod $property {
            pub use $macro as __prop;
        }
    };
}

/// Declares one attribute that has exactly one property path: the macro and its module together.
#[doc(hidden)]
#[macro_export]
macro_rules! __riode_define_literal_prop {
    ($property:ident, $macro:ident, $kind:ident { $($grammar:tt)* }) => {
        $crate::__riode_define_prop_macro!($macro, $kind { $($grammar)* });
        $crate::__riode_define_prop_module!($property, $macro);
    };
}

