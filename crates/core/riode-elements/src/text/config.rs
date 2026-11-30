// Single responsibility: Configuration and layout parameters for styled typography.

use crate::text::align::TextAlign;
use super::axes::LetterSpacing;
use crate::text::caret::CaretTheme;
use crate::text::decoration::TextDecoration;
use crate::text::fonts::{FontId, FontStyle, FontVariation};
use crate::text::overflow::TextOverflow;
use crate::text::wrap::TextWrap;
use riode_core::foundation::{Color, Constraints, Chain};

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
    /// OpenType feature settings, in CSS `font-feature-settings` spelling; Parley parses them.
    pub features: Option<&'a str>,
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

riode_core::impl_from_string_via_str!(LineHeight);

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
    /// OpenType feature settings (`"ss01, tnum"`), which Parley parses at shaping time.
    ///
    /// Stored as the authored string because Parley's own grammar is the reference: a parser here
    /// would be a second opinion on `"ss01" 1` versus `"ss01" off`, and the run would still be
    /// described to the shaper as a string either way.
    pub features: Option<String>,
    /// Line height policy resolved against the font size.
    pub line_height: LineHeight,
    /// Tracking between characters: a pixel gap, or a fraction of the type size.
    pub letter_spacing: LetterSpacing,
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
    pub selection_fill: Option<Chain>,
    /// Material painted as the caret while this run owns the content selection
    /// and its span is collapsed. Stages are authored by the caller like
    /// [`Self::selection_fill`]; `None` paints no caret.
    ///
    /// Off by default, matching the web: a browser shows no caret in
    /// non-editable text, so a caret here means the caller asked for caret
    /// browsing or is building an editable surface.
    pub caret_fill: Option<Chain>,
    /// How the caret blinks, or `None` for the platform default (530 ms on, 530 ms off).
    ///
    /// A period is a platform preference rather than a per-run style, so it is a theme the caller may
    /// leave alone rather than a property every field must restate.
    pub caret_theme: Option<CaretTheme>,
    /// Whether this run continues the line its neighbours are on.
    ///
    /// Concatenation only: it decides whether a copy of a selection spanning this leaf and the next
    /// joins them with a line break. A paragraph built from several styled runs sets it; a standalone
    /// run does not, and a copy of it ends the line.
    pub inline: bool,
    /// Whether this run accepts editing keys and mutates its own content.
    ///
    /// Editing implies selection: a caret has nowhere to live without a span, so an editable run is
    /// selectable whether or not `selectable` was also set.
    pub editable: bool,
    /// Whether this run is a single line: `Enter` inserts nothing and the text never soft-wraps.
    ///
    /// The two halves are one flag on purpose — a field that refuses to break lines but reflows onto
    /// a second one is not single-line, and a caller who wants one almost always wants the other.
    pub single_line: bool,
    /// Largest number of `char`s this run accepts, or `None` for unbounded.
    ///
    /// Counted in `char`s, not bytes: the unit the user sees. An edit that would overshoot is
    /// truncated to fit, so the limit is a property of the content rather than of the keystroke.
    pub max_chars: Option<usize>,
    /// Called with the new content after every edit, so the app can own the value.
    ///
    /// The leaf is still the source of truth for what is on screen — this is a notification, not a
    /// round trip: the app writes its model, and if it re-renders with a different `content` the run
    /// simply takes the new text.
    pub on_input: Option<TextInput>,
}

/// A write-back the leaf calls when its own content changes.
///
/// A newtype because `TextConfig` is `PartialEq` (the reconciler diffs it) and a `dyn Fn` is not:
/// two handlers are "the same" only if they are the same allocation, which is exactly the identity a
/// diff wants.
#[derive(Clone)]
pub struct TextInput(pub std::rc::Rc<dyn Fn(&str)>);

impl PartialEq for TextInput {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for TextInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TextInput(..)")
    }
}

impl TextConfig {
    /// The wrapping this run actually shapes with: a single-line run never soft-wraps.
    pub fn effective_wrap(&self) -> TextWrap {
        if self.single_line {
            TextWrap::NoWrap
        } else {
            self.wrap
        }
    }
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
            features: None,
            line_height: LineHeight::Multiple(1.2),
            letter_spacing: LetterSpacing::Px(0.0),
            align: TextAlign::Start,
            wrap: TextWrap::Wrap,
            decoration: TextDecoration::NONE,
            overflow: TextOverflow::Clip,
            max_lines: None,
            color: Color::WHITE,
            selectable: false,
            selection_fill: None,
            caret_fill: None,
            caret_theme: None,
            inline: false,
            editable: false,
            single_line: false,
            max_chars: None,
            on_input: None,
        }
    }
}
