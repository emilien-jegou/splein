// Single responsibility: Configuration and layout parameters for styled typography.

use crate::text::align::TextAlign;
use crate::text::decoration::TextDecoration;
use crate::text::fonts::{FontId, FontStyle, FontVariation};
use crate::text::overflow::TextOverflow;
use crate::text::wrap::TextWrap;
use riode_core::foundation::{Color, Constraints, Material};

/// Unified parameter specification for text layout and shaping passes.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TextShapeParams<'a> {
    /// Source text slice to shape.
    pub text: &'a str,
    /// Target font identifier or None for default.
    pub font: Option<FontId>,
    /// Preferred font family name or None for the generic default.
    pub family: Option<&'a str>,
    /// Font style selecting normal, italic, or oblique faces.
    pub style: FontStyle,
    /// Font size in logical pixels.
    pub size: f32,
    /// Resolved absolute line height in logical pixels.
    pub line_height: f32,
    /// Additional tracking interval between characters.
    pub letter_spacing: f32,
    /// Horizontal alignment of lines within the paragraph box.
    pub align: TextAlign,
    /// Line-breaking policy: wrap, refuse, or balance.
    pub wrap: TextWrap,
    /// Overflow behavior past the line budget.
    pub overflow: TextOverflow,
    /// Maximum visible line count, or None for unbounded.
    pub max_lines: Option<u32>,
    /// Numeric font weight.
    pub weight: u16,
    /// Variable-font axis settings applied as Parley `FontVariations`.
    pub variations: &'a [FontVariation],
    /// Layout constraints for line wrapping and bounding.
    pub constraints: Constraints,
}

/// Line height policy: fixed pixels or a multiple of the font size.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum LineHeight {
    /// Fixed line height in logical pixels.
    Absolute(f32),
    /// Line height as a multiplier of the font size.
    Multiple(f32),
}

impl From<f32> for LineHeight {
    fn from(v: f32) -> Self {
        LineHeight::Absolute(v)
    }
}
impl From<i32> for LineHeight {
    fn from(v: i32) -> Self {
        LineHeight::Absolute(v as f32)
    }
}
impl From<u32> for LineHeight {
    fn from(v: u32) -> Self {
        LineHeight::Absolute(v as f32)
    }
}

impl From<&str> for LineHeight {
    /// Parses `"120%"` (multiple), `"24px"` (absolute), or `"1.5"` (multiple).
    fn from(s: &str) -> Self {
        let t = s.trim();
        if let Some(pct) = t.strip_suffix('%') {
            if let Ok(v) = pct.trim().parse::<f32>() {
                return LineHeight::Multiple(v / 100.0);
            }
        }
        if let Some(px) = t.strip_suffix("px") {
            if let Ok(v) = px.trim().parse::<f32>() {
                return LineHeight::Absolute(v);
            }
        }
        if let Ok(v) = t.parse::<f32>() {
            return LineHeight::Multiple(v);
        }
        LineHeight::Multiple(1.2)
    }
}

impl From<String> for LineHeight {
    fn from(s: String) -> Self {
        LineHeight::from(s.as_str())
    }
}

impl LineHeight {
    /// Resolves the policy to an absolute pixel line height for a font size.
    pub fn resolve(self, size: f32) -> f32 {
        let effective = if size.is_finite() && size > 0.0 {
            size
        } else {
            14.0
        };
        match self {
            LineHeight::Absolute(value) if value.is_finite() && value > 0.0 => value,
            LineHeight::Multiple(mult) if mult.is_finite() && mult > 0.0 => effective * mult,
            _ => effective * 1.2,
        }
    }
}

impl Default for LineHeight {
    fn default() -> Self {
        Self::Multiple(1.2)
    }
}

/// Configuration specification for rendering shaped text runs.
#[derive(Clone, Debug, PartialEq)]
pub struct TextConfig {
    /// String content to render.
    pub content: String,
    /// Explicit font identifier override, resolved by database index.
    pub font_id: Option<FontId>,
    /// Preferred font family name resolved through the font database.
    pub family: Option<String>,
    /// Font style selecting normal, italic, or oblique faces.
    pub style: FontStyle,
    /// Font size in logical pixels.
    pub size: f32,
    /// Numerical font weight.
    pub weight: u16,
    /// Variable-font axis settings applied during shaping.
    pub variations: Vec<FontVariation>,
    /// Line height policy resolved against the font size.
    pub line_height: LineHeight,
    /// Tracking offset added between characters.
    pub letter_spacing: f32,
    /// Horizontal alignment of lines within the paragraph box.
    pub align: TextAlign,
    /// Line-breaking policy: wrap, refuse, or balance.
    pub wrap: TextWrap,
    /// Decoration lines drawn under or over the run.
    pub decoration: TextDecoration,
    /// Overflow behavior past the line budget.
    pub overflow: TextOverflow,
    /// Maximum visible line count, or None for unbounded.
    pub max_lines: Option<u32>,
    /// Text foreground color.
    pub color: Color,
    /// Whether the run participates in mouse text selection (opt-in).
    ///
    /// Selectable text absorbs presses and streams drags natively, so it must
    /// be enabled deliberately: every label becoming a drag source would break
    /// click-only parents.
    pub selectable: bool,
    /// Highlight painted behind the selected range, one material layer per
    /// overlapped line. Stages are authored by the caller (concrete fill
    /// stages live in `riode-primitives`, see `foundation::material`); `None`
    /// highlights nothing.
    pub selection_fill: Option<Material>,
}

impl Default for TextConfig {
    fn default() -> Self {
        Self {
            content: String::new(),
            font_id: None,
            family: None,
            style: FontStyle::Normal,
            size: 14.0,
            weight: 400,
            variations: Vec::new(),
            line_height: LineHeight::Multiple(1.2),
            letter_spacing: 0.0,
            align: TextAlign::Start,
            wrap: TextWrap::Wrap,
            decoration: TextDecoration::NONE,
            overflow: TextOverflow::Clip,
            max_lines: None,
            color: Color::WHITE,
            selectable: false,
            selection_fill: None,
        }
    }
}
