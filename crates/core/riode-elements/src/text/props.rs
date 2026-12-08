//! Text-owned named properties.
//!
//! These properties target `TextConfig` and are intentionally separate from
//! the group paint contract in core.

use super::config::TextConfig;
use riode_core::foundation::Color;
use riode_core::scene::glyph_shadow::GlyphShadow;

/// A property capability implemented by the text element family.
pub trait TextViewProp: 'static {
    type Args: Clone + 'static;

    /// Apply this property to text configuration.
    fn apply(args: Self::Args, config: &mut TextConfig);
}

/// Foreground ink color for a text leaf.
#[allow(non_camel_case_types)]
pub struct text_color;

impl TextViewProp for text_color {
    type Args = Color;

    fn apply(color: Self::Args, config: &mut TextConfig) {
        config.color = color;
    }
}

/// The run's shadow: the same string grammar `shadow=` takes on a box, painted
/// under the sharp run. Applied by `prop::<glyph_shadow>` and by the fluent
/// `glyph_shadow` setter, which both fold into [`TextConfig::text_shadow`].
#[allow(non_camel_case_types)]
pub struct glyph_shadow;

impl TextViewProp for glyph_shadow {
    type Args = GlyphShadow;

    fn apply(shadow: Self::Args, config: &mut TextConfig) {
        config.text_shadow = Some(shadow);
    }
}
