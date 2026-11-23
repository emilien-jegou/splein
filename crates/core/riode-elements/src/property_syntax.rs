// Responsibility: Shares syntax contracts reused by element properties.

pub mod sizes {
    #[doc(hidden)]
    #[macro_export]
    macro_rules! __riode_size_prop {
        ($property:ident, $value:literal) => {
            $crate::__private::parse_prop! {
                size {
                    $property,
                    ::riode::foundation::Size::Fill,
                    ::riode::foundation::Size::Fit,
                    ::riode::foundation::Size::Fold,
                    ::riode::foundation::Size::Fixed,
                    ::riode::foundation::Size::Percent,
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

    riode_property_schema::for_each_size_property!(declare_size_properties);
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
    };
}
