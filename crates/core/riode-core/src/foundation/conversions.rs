// Responsibility: The literal-conversion macros every authored value type shares.

/// Forwards `From<String>` to the type's own `From<&str>`.
///
/// An owning input must not mean a second parser: the spellings stay in the type's
/// `From<&str>`, and this only proves the conversion is total for owned strings too.
#[macro_export]
macro_rules! impl_from_string_via_str {
    ($ty:ty) => {
        impl ::std::convert::From<String> for $ty {
            fn from(s: String) -> Self {
                <$ty as ::std::convert::From<&str>>::from(s.as_str())
            }
        }
    };
}

/// Implements `FromStr`, `From<&str>` and `From<String>` around one `$parse`r.
///
/// The three traits are one operation under two policies: `FromStr` reports the failure,
/// `From<&str>` cannot and yields `$fallback` instead. `$err` is the `FromStr` prefix and the
/// rejected input is appended to it, which is the only way to tell a dozen bad spellings apart
/// when a view fails to build. Both the aliases and the fallback stay in the parser and at the
/// invocation, because those are the type's domain, not the boilerplate's.
#[macro_export]
macro_rules! parse_string_enum {
    ($ty:ty, $parse:path, $fallback:expr, $err:literal) => {
        impl ::std::str::FromStr for $ty {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, String> {
                $parse(s).ok_or_else(|| ::std::format!("{}: {s}", $err))
            }
        }
        impl ::std::convert::From<&str> for $ty {
            fn from(s: &str) -> Self {
                $parse(s).unwrap_or_else(|| $fallback)
            }
        }
        $crate::impl_from_string_via_str!($ty);
    };
}

/// Implements the numeric-literal conversions every single-value domain type accepts.
///
/// `f32` is the value itself; the integer impls exist because an unsuffixed Rust literal
/// defaults to `i32` and `u32` is the other spelling authors reach for. `$ctor` is the type's
/// own canonical constructor, so units and clamping stay with the type and this macro only
/// erases the cast: no blanket `From<T>` for numbers, because the accepted sources are a
/// deliberate, small matrix.
#[macro_export]
macro_rules! impl_value_from_number {
    ($ty:ty, $ctor:path) => {
        impl ::std::convert::From<f32> for $ty {
            fn from(value: f32) -> Self {
                $ctor(value)
            }
        }
        impl ::std::convert::From<i32> for $ty {
            fn from(value: i32) -> Self {
                $ctor(value as f32)
            }
        }
        impl ::std::convert::From<u32> for $ty {
            fn from(value: u32) -> Self {
                $ctor(value as f32)
            }
        }
    };
}
