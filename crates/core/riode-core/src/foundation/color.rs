// Single responsibility: the RGBA value type every surface speaks.

use std::str::FromStr;

/// Straight (non-premultiplied) linear-ish RGBA in 0..1. Plain data, `Copy`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[bon::bon]
impl Color {
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    pub const RED: Self = Self {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    pub const GREEN: Self = Self {
        r: 0.0,
        g: 1.0,
        b: 0.0,
        a: 1.0,
    };
    pub const BLUE: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };

    #[builder]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Converts the sRGB-encoded channels to linear RGB, alpha untouched.
    ///
    /// Authors specify colors in sRGB-encoded space (hex, `rgb()`, design
    /// tokens); the linear-light pipeline blends in linear space, so every
    /// color handed to a shader must cross this boundary once, at the
    /// engine boundary — never inside a shader (double-decode) and never on
    /// the GPU (the vertex path has no reason to pay per-fragment for what
    /// the CPU can fold into the vertex).
    pub fn to_linear(self) -> Self {
        Self {
            r: srgb_to_linear(self.r),
            g: srgb_to_linear(self.g),
            b: srgb_to_linear(self.b),
            a: self.a,
        }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn hex(v: u32) -> Self {
        let r = ((v >> 16) & 0xff) as f32 / 255.0;
        let g = ((v >> 8) & 0xff) as f32 / 255.0;
        let b = (v & 0xff) as f32 / 255.0;
        Self { r, g, b, a: 1.0 }
    }

    pub const fn lerp(self, other: Self, t: f32) -> Self {
        let t = if t < 0.0 {
            0.0
        } else if t > 1.0 {
            1.0
        } else {
            t
        };
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }

    pub const fn scale(self, f: f32) -> Self {
        Self {
            r: self.r * f,
            g: self.g * f,
            b: self.b * f,
            a: self.a * f,
        }
    }

    pub const fn premul(self) -> Self {
        Self {
            r: self.r * self.a,
            g: self.g * self.a,
            b: self.b * self.a,
            a: self.a,
        }
    }

    pub const fn unpremul(self) -> Self {
        if self.a <= 0.0 {
            self
        } else {
            let inv = 1.0 / self.a;
            Self {
                r: self.r * inv,
                g: self.g * inv,
                b: self.b * inv,
                a: self.a,
            }
        }
    }

    #[builder]
    pub fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub fn white_alpha(a: f32) -> Self {
        Self {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a,
        }
    }

    pub fn hex_alpha(v: u32, a: f32) -> Self {
        let mut c = Self::hex(v);
        c.a = a;
        c
    }
}

impl From<u32> for Color {
    #[inline(always)]
    fn from(hex: u32) -> Self {
        Self::hex(hex)
    }
}

impl From<i32> for Color {
    fn from(hex: i32) -> Self {
        // The bit pattern is the colour: a hex literal past `0x7FFF_FFFF` is a
        // negative `i32`, and `0xFF0000` with its alpha is what it means.
        Color::hex(hex.cast_unsigned())
    }
}

impl FromStr for Color {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        // One parser, in `riode-grammar`: the same one the `fill=`/`text:color=` literal goes
        // through while compiling. It was written twice — this reader and the macro's — and two
        // readers of one vocabulary is how `#abc` came to compile in one and fail in the other.
        let spec = riode_grammar::colour::parse(s)
            .map_err(|error| format!("{} (at byte {})", error.message(), error.at()))?;
        Ok(Self::from_spec(spec))
    }
}

impl Color {
    /// The colour a parsed [`Spec`](riode_grammar::colour::Spec) means.
    pub fn from_spec(spec: riode_grammar::colour::Spec) -> Self {
        use riode_grammar::colour::{Named, Spec};
        let (red, green, blue, alpha) = match spec {
            Spec::Named(named) => match named {
                Named::Transparent => (0, 0, 0, 0),
                Named::Black => (0, 0, 0, 0xff),
                Named::White => (0xff, 0xff, 0xff, 0xff),
                Named::Red => (0xff, 0, 0, 0xff),
                Named::Green => (0, 0xff, 0, 0xff),
                Named::Blue => (0, 0, 0xff, 0xff),
            },
            Spec::Hex(hex) => hex.channels(),
        };
        if alpha == 0xff {
            Self::hex((u32::from(red) << 16) | (u32::from(green) << 8) | u32::from(blue))
        } else {
            Self {
                r: f32::from(red) / 255.0,
                g: f32::from(green) / 255.0,
                b: f32::from(blue) / 255.0,
                a: f32::from(alpha) / 255.0,
            }
        }
    }
}

impl From<&str> for Color {
    fn from(s: &str) -> Self {
        Self::from_str(s).unwrap_or_else(|error| {
            // Logged in both profiles. A release build used to turn the same typo into
            // a *transparent* element — the defect that only appears when you ship —
            // so the fallback is now one visible answer (magenta, the authoring
            // convention) and a line saying which string was wrong.
            tracing::error!("riode: {error}; drawing magenta");
            Color::rgb(1.0, 0.0, 1.0)
        })
    }
}

crate::impl_from_string_via_str!(Color);

/// The colour as the grammar that reads it spells it: `#RRGGBB`, and `#RRGGBBAA` when it is not
/// opaque.
///
/// This exists because a value has to be printable *as the string it parses from* — a theme file, a
/// devtools panel, and a grammar hole (`fill="linear-gradient(90deg, #101014, {tint})"`) all need one
/// spelling, and a `Debug`-shaped `Color { r: 0.06, … }` is not one. The 8-bit round trip is the
/// grammar's own precision, so `Color::from_str(&color.to_string())` answers the colour it started
/// from to the byte.
impl std::fmt::Display for Color {
    // The two casts are the clamp's consequence, not a shortcut: `clamp(0.0, 1.0)` bounds the value,
    // so the round is in `0..=255` and `as u8` truncates nothing.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn channel(value: f32) -> u8 {
            (value.clamp(0.0, 1.0) * 255.0).round() as u8
        }
        write!(
            f,
            "#{:02X}{:02X}{:02X}",
            channel(self.r),
            channel(self.g),
            channel(self.b)
        )?;
        match channel(self.a) {
            255 => Ok(()),
            alpha => write!(f, "{alpha:02X}"),
        }
    }
}

/// One sRGB-encoded channel → linear (piecewise IEC 61966-2-1, the exact
/// transfer the sRGB formats encode/decode in hardware).
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
