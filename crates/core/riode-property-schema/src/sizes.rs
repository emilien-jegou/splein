// Responsibility: Defines canonical size-property names and their parser list.

macro_rules! define_size_schema {
    ($($name:ident => $variant:ident => $conditional:literal,)+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum SizeProperty {
            $($variant,)+
        }

        impl SizeProperty {
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($name),)+
                }
            }

            pub const fn supports_conditional_layout(self) -> bool {
                match self {
                    $(Self::$variant => $conditional,)+
                }
            }

            pub const fn conditional_setter(self) -> Option<&'static str> {
                match self {
                    $(Self::$variant => {
                        if $conditional { Some(stringify!($name)) } else { None }
                    },)+
                }
            }
        }
    };
}

crate::for_each_size_property!(define_size_schema);
