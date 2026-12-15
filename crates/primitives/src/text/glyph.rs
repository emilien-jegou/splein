// Single responsibility: Shaped glyph metrics, font cache key, and line runs.

use riode_core::foundation::Point;

/// Backend-agnostic cache identifier for an individual shaped glyph run.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlyphKey(pub u64);

/// Metrics and placement coordinates for an individual shaped glyph.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub glyph_id: u32,
    pub point: Point,
    pub advance: f32,
    /// The size this glyph was shaped at — its *run's* size, which a line does not share.
    ///
    /// A visual line is not a font/size run: a 24 px span inside a 12 px paragraph advances and
    /// places from the styled run but rasterizes at its own size. Carrying it per glyph is what keeps
    /// that true after the line is projected into the scene.
    pub size: f32,
    pub cluster: usize,
    pub cache_key: GlyphKey,
    /// Index of the resolved font blob used to render this glyph.
    pub font_blob: usize,
    /// Foreground colour: the owning span's, or the config's base colour.
    /// Per-span colours split the painted run into per-colour glyph runs.
    pub color: riode_core::foundation::Color,
}

/// A shaped horizontal run of glyphs with line geometry metrics.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapedLine {
    pub glyphs: Vec<ShapedGlyph>,
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
    pub font_size: f32,
    /// Horizontal paragraph-alignment offset applied when rendering the line.
    pub align_offset: f32,
}

#[bon::bon]
impl ShapedLine {
    /// Constructs a shaped line run with explicit typographic metrics.
    #[builder]
    pub fn new(
        glyphs: Vec<ShapedGlyph>,
        width: f32,
        height: f32,
        baseline: f32,
        font_size: f32,
    ) -> Self {
        Self {
            glyphs,
            width,
            height,
            baseline,
            font_size,
            align_offset: 0.0,
        }
    }
}
