// Single responsibility: Configuration and layout parameters for styled typography.

use crate::text::align::TextAlign;
use super::axes::LetterSpacing;
use crate::text::caret::CaretTheme;
use crate::text::decoration::TextDecoration;
use crate::text::fonts::{FontId, FontStyle, FontVariation};
use crate::text::overflow::TextOverflow;
use crate::text::wrap::TextWrap;
use riode_core::foundation::{BlendMode, Chain, Color, Constraints};
use riode_core::input::ClickInfo;
use riode_core::scene::glyph_shadow::GlyphShadow;
use riode_core::tree::kind::PrimitiveDirt;

use std::rc::Rc;

use super::span_click::SpanClick;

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
    /// Foreground colour of the run's unspanned bytes.
    pub color: Color,
    /// Styled byte ranges within `text`.
    pub spans: &'a [TextSpan],
    /// OpenType feature settings, in CSS `font-feature-settings` spelling; Parley parses them.
    pub features: Option<&'a str>,
    /// Layout constraints for line wrapping and bounding.
    pub constraints: Constraints,
}

impl<'a> TextShapeParams<'a> {
    /// Every shaping input a config states, shaped into `constraints`.
    ///
    /// The one list the shaper and the reactivity path both read: `shape_config` builds its params
    /// here, so a value that reaches the shaper reaches [`TextConfig::dirt_since`] the same way, and
    /// a field the shaper honours but this forgot cannot exist without shaping breaking first.
    pub fn of(config: &'a TextConfig, constraints: Constraints) -> Self {
        Self {
            text: &config.content,
            font: config.font_id,
            family: config.family.as_deref(),
            style: config.style,
            size: config.size,
            line_height: config.line_height.resolve(config.size),
            letter_spacing: config.letter_spacing.resolve(config.size),
            align: config.align,
            wrap: config.effective_wrap(),
            overflow: config.overflow,
            max_lines: config.max_lines,
            weight: config.weight,
            variations: &config.variations,
            color: config.color,
            spans: &config.spans,
            features: config.features.as_deref(),
            constraints,
        }
    }

    /// The same params minus the two members that move no glyph: the run's tint, and the box the
    /// lines break into (a break is already stated by `wrap`, `overflow` and `max_lines`, so the
    /// concrete box is a shape *result*, not a shape *input*).
    ///
    /// Two runs equal here re-shape to the same glyphs in the same places, whatever the box around
    /// them: that is the test a re-applied value has to pass to need no measure.
    pub fn shape_identity(&self) -> Self {
        Self {
            color: Color::WHITE,
            constraints: Constraints::UNCONSTRAINED,
            ..*self
        }
    }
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
    /// Parses `"120%"` (multiple), `"24pt"` (absolute), or `"1.5"` (multiple).
    ///
    /// The absolute form is a *laid out* length, so it is written in points; `px` is not a length
    /// here, and an unreadable value settles on the default rather than on zero — a line height of
    /// zero is a paragraph that cannot be read.
    fn from(s: &str) -> Self {
        let t = s.trim();
        if let Some(pct) = t.strip_suffix('%') {
            if let Ok(v) = pct.trim().parse::<f32>() {
                return LineHeight::Multiple(v / 100.0);
            }
        }
        if !t.ends_with("px") {
            if let Ok(points) = riode_core::foundation::length::laid_out(t) {
                // A bare number stays a *multiplier* — CSS's `line-height: 1.5` — so only a stated
                // unit is an absolute height.
                if t.ends_with("pt") {
                    return LineHeight::Absolute(points);
                }
                if let Ok(v) = t.parse::<f32>() {
                    return LineHeight::Multiple(v);
                }
            }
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

/// One styled span inside a paragraph: a byte range of the concatenated
/// content plus the overrides that apply within it.
///
/// Ranges are byte offsets into `TextConfig::content` — the same string the
/// selection and caret speak in — so a span never shifts an offset and the
/// whole offset machinery is untouched by styling (T5.3).
#[derive(Clone, Debug, Default)]
pub struct TextSpan {
    /// Byte range `[start, end)` within the concatenated content.
    pub start: usize,
    /// End of the range (exclusive), in bytes.
    pub end: usize,
    /// Font weight override for the range.
    pub weight: Option<u16>,
    /// Font size override for the range, in logical pixels.
    pub size: Option<f32>,
    /// Font style (italic/oblique) override for the range.
    pub style: Option<FontStyle>,
    /// Foreground colour override for the range; `None` keeps the config's.
    pub color: Option<Color>,
    /// The span's click handler, or `None` for a plain styled run.
    ///
    /// Never layout: the handler joins neither the shaping cache key nor any
    /// style comparison — a paragraph whose only change is a handler re-uses
    /// the already-shaped layout (T5.3, interactive spans).
    pub on_click: Option<SpanClick>,
    /// The highlight colour a selection over this span paints, or `None` for
    /// the run's `selection_fill` / the engine's default band. Joins the
    /// style comparison but not the shaping cache key: a colour change
    /// re-uses the shaped layout (same rule as the handler).
    pub selection_fill: Option<Chain>,
    /// The paint stamped *behind* this span's bytes, or `None` for bare text.
    ///
    /// A background is not layout and not ink: it is one `DrawSurface` per line the span crosses,
    /// emitted before the selection band and before the glyphs. It re-uses the shaped layout the same
    /// way a colour does — the run's own bytes are measured, not re-shaped — which is what lets a
    /// paragraph mark a word without the paragraph re-breaking.
    pub background: Option<Chain>,
}

impl PartialEq for TextSpan {
    fn eq(&self, other: &Self) -> bool {
        self.start == other.start
            && self.end == other.end
            && self.weight == other.weight
            && self.size == other.size
            && self.style == other.style
            && self.color == other.color
            && self.on_click == other.on_click
            && self.selection_fill == other.selection_fill
            && self.background == other.background
    }
}

impl TextSpan {
    /// A styled run over `start..end`.
    pub fn new(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            ..Self::default()
        }
    }

    /// Binds the span's click handler (`on:click` in the view grammar).
    pub fn on_click<R: Into<riode_core::input::Propagation> + 'static>(
        mut self,
        f: impl Fn(&ClickInfo) -> R + 'static,
    ) -> Self {
        self.on_click = Some(SpanClick(Rc::new(move |info| {
            f(info);
        })));
        self
    }

    /// Sets the span's weight.
    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = Some(weight);
        self
    }

    /// Sets the span's size, in logical pixels.
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// Sets the span's font style.
    pub fn style(mut self, style: FontStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Sets the span's foreground colour.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets the paint stamped behind this span's bytes — a highlight, a diff band, a search hit.
    ///
    /// One surface per line the span crosses, painted under the selection and the glyphs. The chain
    /// is the same material vocabulary a box states with `fill=`, so a span highlight can be a glass
    /// or a gradient rather than always a flat colour.
    pub fn background(mut self, fill: impl Into<Chain>) -> Self {
        self.background = Some(fill.into());
        self
    }

    /// The shaper-level overrides that differ from the base style.
    pub fn is_plain(&self) -> bool {
        self.weight.is_none() && self.size.is_none() && self.style.is_none()
    }
}

/// Configuration specification for rendering shaped text runs.
#[derive(Clone, Debug, PartialEq)]
pub struct TextConfig {
    /// String content to render.
    pub content: String,
    /// Styled ranges within `content`, in declaration order. Overlapping
    /// ranges are a caller bug: the later span wins per override, matching
    /// the CSS cascade, but the shape reads them back-to-back.
    pub spans: Vec<TextSpan>,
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
    /// How this run composites into the layer it lands in (`blend=`).
    ///
    /// A run has no box to hang a material on, so the mode is not a glyph attribute: it makes the run
    /// paint into a layer of its own and that layer land with this blend — the same rule `<g blend>`
    /// states, one node down. `Normal` is the identity and asks for no layer at all.
    pub blend: BlendMode,
    /// The run's shadow (T1.18), authored with the same grammar `shadow=` takes on a box.
    /// `None` paints no shadow stage. Resolved into the command payload at paint time.
    pub text_shadow: Option<GlyphShadow>,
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
    /// The granularity the run splits into for animation (`split=chars`,
    /// `split=words`, `split=lines`) — SplitText. `None` paints the run
    /// whole, as one glyph group per colour. See `crate::text::split`.
    pub split: Option<super::split::SplitGranularity>,
    /// The granularity the run's pieces clip their glyphs to (`mask=`
    /// semantics): each piece's glyphs paint inside the containing band at
    /// this granularity, so an entrance can slide a piece out from under
    /// its neighbours' ink. `None` clips each piece to its own rect.
    pub mask: Option<super::split::SplitGranularity>,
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
pub struct TextInput(pub Rc<dyn Fn(&riode_core::input::InputInfo)>);

impl PartialEq for TextInput {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for TextInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TextInput(..)")
    }
}

impl TextConfig {
    /// How far a change from `before` reaches: paint alone, or the shaping too.
    ///
    /// Derived rather than declared: the params the shaper reads are what decides whether a value
    /// moves a glyph, so no attribute list here can fall out of step with the shaper. A colour that
    /// re-measured a paragraph, or a size that only re-painted the old glyphs, is the bug this
    /// cannot express.
    pub fn dirt_since(&self, before: &TextConfig) -> PrimitiveDirt {
        if self == before {
            PrimitiveDirt::None
        } else if TextShapeParams::of(before, Constraints::UNCONSTRAINED).shape_identity()
            != TextShapeParams::of(self, Constraints::UNCONSTRAINED).shape_identity()
        {
            PrimitiveDirt::Shape
        } else {
            PrimitiveDirt::Paint
        }
    }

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
            spans: Vec::new(),
            font_id: None,
            family: None,
            style: FontStyle::Normal,
            size: 14.0,
            weight: 400,
            variations: Vec::new(),
            features: None,
            line_height: LineHeight::Multiple(1.2),
            letter_spacing: LetterSpacing::Absolute(0.0),
            align: TextAlign::Start,
            wrap: TextWrap::Wrap,
            decoration: TextDecoration::NONE,
            overflow: TextOverflow::Clip,
            max_lines: None,
            color: Color::WHITE,
            text_shadow: None,
            selectable: false,
            selection_fill: None,
            caret_fill: None,
            caret_theme: None,
            split: None,
            mask: None,
            blend: BlendMode::Normal,
            inline: false,
            editable: false,
            single_line: false,
            max_chars: None,
            on_input: None,
        }
    }
}
