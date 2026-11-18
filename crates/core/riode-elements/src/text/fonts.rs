// Single responsibility: Font identifiers for the shaping pipeline, plus
// re-exports of the scene-side font data types.
//
// `FontData`/`FontVariation` are pure data and live in `scene::glyph` (the
// render-side IR); this module keeps the shaping-side identity types and
// re-exports the data types so existing paths keep resolving.


#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontId(pub u32);

/// Typographic style selecting normal, italic, or oblique faces.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum FontStyle {
    /// Upright face.
    #[default]
    Normal,
    /// Italic face.
    Italic,
    /// Slanted oblique face.
    Oblique,
}

pub use riode_core::scene::glyph::{FontData, FontVariation};
