// Responsibility: The appearance theme for focus indication — the colours and geometry a client can restyle.

use riode_core::foundation::Color;

/// Accent used when an app sets no theme.
pub const DEFAULT_ACCENT: u32 = 0x0078D6;

/// How the focus ring paints.
///
/// Deliberately not a full design token set: it carries the three numbers the ring actually reads.
/// Everything else a design system wants (surfaces, text colours, radii of the target) belongs to
/// the app, and adding fields here that the ring ignores would be a promise it cannot keep.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusTheme {
    /// The ring's own colour.
    pub accent: Color,
    /// A hairline painted just inside the accent ring, so the ring separates from a surface of
    /// similar colour. Browsers do this with a contrasting inner edge; so does this.
    pub contrast: Color,
    /// Ring stroke width in logical px.
    pub width: f32,
    /// Distance between the control's edge and the ring, in logical px — `outline-offset`.
    ///
    /// Browsers default to none, which makes the ring read as a thicker border. A gap is what makes
    /// it read as a ring: it separates the indicator from the control's own fill and survives a
    /// control that already draws a border.
    pub gap: f32,
}

impl Default for FocusTheme {
    fn default() -> Self {
        Self {
            accent: Color::hex_alpha(DEFAULT_ACCENT, 1.0),
            contrast: Color::hex_alpha(0xFFFFFF, 0.85),
            width: 2.0,
            gap: 2.0,
        }
    }
}

impl FocusTheme {
    /// The same ring in one colour, with no contrast hairline — for a surface where the accent can
    /// carry itself.
    pub fn plain(accent: Color) -> Self {
        Self {
            accent,
            contrast: Color::hex_alpha(accent_ink(accent), 0.0),
            width: 2.0,
            gap: 2.0,
        }
    }
}

/// Black or white, whichever reads against `accent`.
///
/// A luminance split rather than a per-theme opinion: a pale accent needs dark ink and a dark one
/// needs light ink, and that stays true for an accent the theme author picked.
fn accent_ink(accent: Color) -> u32 {
    let linear = accent.to_linear();
    let luma = 0.2126 * linear.r + 0.7152 * linear.g + 0.0722 * linear.b;
    if luma > 0.35 {
        0x000000
    } else {
        0xFFFFFF
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_ring_is_visible_and_two_pixels() {
        let theme = FocusTheme::default();
        assert!(theme.accent.a > 0.9, "the default accent is opaque");
        assert!(theme.contrast.a > 0.0, "the default has a contrast hairline");
        assert_eq!(theme.width, 2.0);
        assert!(theme.gap > 0.0, "the ring floats clear of the control's edge");
    }

    #[test]
    fn contrast_ink_follows_the_accent_luminance() {
        assert_eq!(accent_ink(Color::hex_alpha(0xFFFFFF, 1.0)), 0x000000);
        assert_eq!(accent_ink(Color::hex_alpha(0x000000, 1.0)), 0xFFFFFF);
        // The default accent is a mid-dark blue, so its hairline has to be light.
        assert_eq!(accent_ink(Color::hex_alpha(DEFAULT_ACCENT, 1.0)), 0xFFFFFF);
    }
}
