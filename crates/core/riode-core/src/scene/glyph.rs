// Single responsibility: Glyph-run scene data — the render-side IR for shaped content.
//
// Pure data, exactly like [`super::image::ImageSource`]: no shaping, no font
// logic, no rasterization. The leaf implementation (in `riode-primitives`) shapes content
// into a `GlyphRun` once and hands the scene an `Arc` to it; backends raster
// from the data directly. Every field is what a rasterizer needs: which font
// bytes, which glyph, where, at what size.

use std::sync::Arc;

/// Loaded font binary: identity plus bytes. The font-side analogue of
/// [`ImageSource`](super::image::ImageSource) — `Arc` carried by value,
/// hashed by allocation identity, never inspected by the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct FontData {
    /// Family name as registered (informational; matching happened at shape time).
    pub family: String,
    /// Raw font file bytes (may hold multiple faces; see [`index`](Self::index)).
    pub bytes: Arc<Vec<u8>>,
    /// Face index within the font file (0 for single-face files).
    pub index: u32,
}

impl FontData {
    pub fn new(name: impl Into<String>, bytes: Arc<Vec<u8>>, index: u32) -> Self {
        Self {
            family: name.into(),
            bytes,
            index,
        }
    }
}

/// A single variable-font axis setting: 4-byte OpenType tag plus value.
///
/// Tags are raw 4-byte arrays (`*b"wght"`, `*b"opsz"`, `*b"wdth"`); use
/// [`FontVariation::named`] for the common `&str` form.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct FontVariation {
    /// Raw 4-byte OpenType axis tag.
    pub tag: [u8; 4],
    /// Axis value in font design units.
    pub value: f32,
}

impl FontVariation {
    /// Builds a setting from a 4-character axis name (`"wght"`, `"opsz"`, ...).
    ///
    /// Returns `None` when the name is not exactly 4 ASCII characters.
    pub fn named(tag: &str, value: f32) -> Option<Self> {
        let bytes = tag.as_bytes();
        if bytes.len() == 4 && bytes.is_ascii() {
            Some(Self {
                tag: [bytes[0], bytes[1], bytes[2], bytes[3]],
                value,
            })
        } else {
            None
        }
    }
}

/// A font as the raster path consumes it: the bytes plus the normalized
/// variation coordinates shaping resolved for this run. One entry per
/// distinct (font file, axis set) pair a run actually uses — fallback fonts
/// and differing axis values each get their own entry.
#[derive(Clone, Debug, PartialEq)]
pub struct FontRef {
    pub data: Arc<FontData>,
    /// Normalized axis coordinates (per-axis `i16`), as the shaper resolved
    /// them for this run. Empty for non-variable usage.
    pub coords: Arc<[i16]>,
}

impl From<Arc<FontData>> for FontRef {
    fn from(data: Arc<FontData>) -> Self {
        Self {
            data,
            coords: Arc::from([]),
        }
    }
}

/// One placed glyph: which glyph of which font, at what pen position.
///
/// Positions are layout-space (the run's local origin), full precision —
/// subpixel policy is the rasterizer's decision, not encoded here.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphPoint {
    /// Glyph id within the font referenced by [`font`](Self::font).
    pub id: u32,
    pub x: f32,
    pub y: f32,
    /// Index into [`GlyphRun::fonts`].
    pub font: u16,
    /// The size this glyph was shaped at, in logical pixels.
    ///
    /// Per glyph, not per line: a visual line can mix sizes, and a rasterizer that read
    /// [`GlyphLine::font_size`] for every glyph would draw a 24 px span's glyphs from 12 px coverage
    /// while their advances stayed correct.
    pub size: f32,
}

/// One laid-out line of glyphs with the metrics a rasterizer needs to place it.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphLine {
    /// Font size this line was shaped at (logical pixels).
    pub font_size: f32,
    /// Horizontal paragraph-alignment offset already applied to nothing —
    /// added to each glyph's x by the renderer, exactly as the layout
    /// engine's `align_offset` contract.
    pub align_offset: f32,
    pub glyphs: Vec<GlyphPoint>,
}

/// A complete shaped run: the unit [`SceneCommand::DrawGlyphs`](super::command::SceneCommand)
/// carries. Immutable and shared behind `Arc`; a changed run is always a new
/// allocation, which is what the content hash and the engines' motion
/// inference key on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GlyphRun {
    /// Distinct fonts used by this run; [`GlyphPoint::font`] indexes here.
    pub fonts: Vec<FontRef>,
    pub lines: Vec<GlyphLine>,
}

impl GlyphRun {
    /// Total glyph count across all lines (diagnostics).
    pub fn len(&self) -> usize {
        self.lines.iter().map(|l| l.glyphs.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
#[path = "glyph_tests.rs"]
mod tests;
