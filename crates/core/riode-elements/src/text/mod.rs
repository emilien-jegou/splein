// Responsibility: The typography module — shaping stack, fonts, selection,
// the text leaf, and the [`TextElement`] builder.
//
// Owns the entire text pipeline: font database → shaper (Parley) → line runs
// → [`TextLayout`] with its embedded [`GlyphRun`](riode_core::scene::GlyphRun).
// The leaf measures/paints against this module's retained shaper ([`shared_text`]);
// the engines raster from the run data (`riode-engine-wgpu::glyph`); the scene
// command carries the run as pure data. The engine core never learns any of it.

mod setters;

use std::sync::{Arc, OnceLock};

use riode_core::dsl::leaf::LeafProps;
use riode_core::foundation::{Color, Chain};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::scene::glyph_shadow::GlyphShadow;
use riode_core::tree::binding::DynamicBindings;
use std::rc::Rc;

use crate::text::config::TextSpan;
use crate::text::leaf::TextLeaf;
use riode_elements_macros::LeafElement;

// ── Public surface (long-form module map) ────────────────────────────────

pub mod align;
pub mod axes;
pub mod balance;
pub mod cache;
pub mod config;
pub mod context;
pub mod decoration;
pub mod engine;
pub mod fonts;
pub mod glyph;
pub mod layout;
pub mod leaf;
pub(crate) mod min_content;
pub mod normalize;
pub mod overflow;
pub(crate) mod paint;
pub mod into_text;
pub mod props;
pub mod props_settle;
pub mod caret;
pub mod runs;
pub mod selection;
pub mod settle;
pub mod shape;
pub mod split;
pub mod span_click;
#[doc(hidden)]
pub mod syntax;
pub mod wrap;

pub use align::TextAlign;
pub use axes::{LetterSpacing, Variations};
pub use cache::ShapedTextCache;
pub use caret::{CaretBlink, CaretTheme};
pub use config::{LineHeight, TextConfig, TextInput, TextShapeParams};
pub use span_click::SpanClick;
pub use context::TextContext;
pub use decoration::TextDecoration;
pub use engine::ParleyEngine;
pub use fonts::{FontData, FontId, FontStyle, FontVariation};
pub use glyph::{GlyphKey, ShapedGlyph, ShapedLine};
pub use layout::TextLayout;
pub use overflow::TextOverflow;
pub use into_text::IntoText;
pub use props::{text_color, TextViewProp};
pub use selection::{
    caret_at_point, caret_line_col, caret_line_col_at, caret_rect, caret_rect_at, expand_selection,
    grapheme_boundaries,
    is_word_char, line_byte_ranges, move_grapheme, offset_at_visual_line, selection_rects,
    snap_to_boundary, word_bounds, word_edge, SelectionGranularity, TextSelection, CARET_WIDTH,
};
pub use riode_core::input::CaretAffinity;
pub use props_settle::PropSettle;
pub use settle::TextPlacement;
pub use split::{split_pieces, SplitGranularity, SplitPiece};
pub use wrap::TextWrap;

/// The embedded default typeface (Inter variable), so applications render
/// type out-of-the-box when they configure no fonts of their own.
pub const DEFAULT_FONT: &[u8] = include_bytes!("../../assets/inter-var.ttf");

// ── The retained shaping service ─────────────────────────────────────────
//
// Leaves must shape at measure time, and leaves are constructed in user code
// before any `App` exists — so the shaping engine is a lazily-initialized
// module singleton inside the text subsystem itself, not an engine field.
// The first [`shared_text`] call constructs it; font bytes load into the
// same instance at bootstrap (`load_font`).

static SHARED_TEXT: OnceLock<Arc<TextContext>> = OnceLock::new();

/// The retained shaping context, self-initializing on first use.
pub fn shared_text() -> Arc<TextContext> {
    SHARED_TEXT
        .get_or_init(|| Arc::new(TextContext::new()))
        .clone()
}

/// Loads font bytes into the retained shaping context (and thereby into
/// every glyph run it produces, for the engines to raster from).
pub fn load_font(bytes: &[u8]) {
    shared_text().load_font(bytes)
}

/// Loads a font file from disk into the retained shaping context.
pub fn load_font_file(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
    shared_text().load_font_file(path)
}

/// Whether Y placement of resting glyph runs snaps to whole pixels
/// (bitmap-rasterizer crispness) — `false` keeps quarter-glide subpixel
/// placement. The debug tooling's `B` key toggles it.
pub static BASELINE_SNAP_Y: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

/// Reads the baseline Y-snap policy.
#[inline]
pub fn baseline_snap_y() -> bool {
    BASELINE_SNAP_Y.load(std::sync::atomic::Ordering::Relaxed)
}

/// Toggles the baseline Y-snap policy, returning the new value.
pub fn toggle_baseline_snap_y() -> bool {
    let v = !BASELINE_SNAP_Y.load(std::sync::atomic::Ordering::Relaxed);
    BASELINE_SNAP_Y.store(v, std::sync::atomic::Ordering::Relaxed);
    v
}

// ── TextElement: the authoring builder ───────────────────────────────────

#[derive(Clone)]
struct TextPropEntry {
    dynamic: bool,
    active: Option<Rc<dyn Fn() -> bool>>,
    apply: Rc<dyn Fn(&mut TextConfig) -> bool>,
}

#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core, build = false)]
pub struct TextElement {
    pub props: LeafProps,
    pub content: Prop<String>,
    pub font_id: Option<FontId>,
    pub family: Option<String>,
    pub style: FontStyle,
    pub size: f32,
    pub weight: u16,
    pub variations: Vec<FontVariation>,
    /// OpenType feature settings, in CSS `font-feature-settings` spelling.
    pub features: Option<String>,
    pub line_height: LineHeight,
    pub letter_spacing: LetterSpacing,
    pub align: TextAlign,
    pub wrap: TextWrap,
    pub decoration: TextDecoration,
    pub overflow: TextOverflow,
    pub max_lines: Option<u32>,
    /// Styled byte ranges within the content — `append_span` writes them.
    pub spans: Vec<TextSpan>,
    pub selectable: bool,
    pub selection_fill: Option<Chain>,
    /// Material painted as the caret while this run owns the content selection.
    pub caret_fill: Option<Chain>,
    /// How the caret blinks, or `None` for 530 ms on / 530 ms off.
    pub caret_theme: Option<CaretTheme>,
    /// SplitText granularity (`split=`): the run divides into animatable
    /// pieces. See [`split`].
    pub split: Option<SplitGranularity>,
    /// The granularity the pieces' glyphs clip to (`mask=` semantics).
    /// `None` clips each piece to its own rect.
    pub mask: Option<SplitGranularity>,
    /// Whether this run continues the line its neighbours are on, which is how a copy joins it.
    pub inline: bool,
    /// Whether this run accepts editing keys and mutates its own content.
    pub editable: bool,
    /// Whether this run is a single line: no `Enter`, no soft wrap.
    pub single_line: bool,
    /// Largest number of `char`s this run accepts.
    pub max_chars: Option<usize>,
    /// Notified with the new content after every edit.
    pub on_input: Option<TextInput>,
    pub blend: riode_core::foundation::BlendMode,
    text_prop_entries: Vec<TextPropEntry>,
}

pub fn text<P: IntoText>(content: P) -> TextElement {
    TextElement {
        props: LeafProps::default(),
        content: content.into_text(),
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
        selectable: false,
        selection_fill: None,
        caret_fill: None,
        caret_theme: None,
        split: None,
        mask: None,
        inline: false,
        editable: false,
        single_line: false,
        max_chars: None,
        on_input: None,
        spans: Vec::new(),
        blend: riode_core::foundation::BlendMode::Normal,
        text_prop_entries: Vec::new(),
    }
}

pub fn build() -> TextElement {
    text("")
}

/// Builds one unstyled run — the factory a container hands to a text child when it
/// has no typography of its own to lend.
///
/// This is the shape [`IntoSplice`] wants for its `run` argument, so a `String` child
/// of a component (which owns no `text:` template) still becomes a visible run instead
/// of needing a `<text>` wrapper at every call site.
///
/// [`IntoSplice`]: riode_core::dsl::IntoSplice
pub fn run(content: Prop<String>) -> riode_core::dsl::Element {
    use riode_core::dsl::IntoElement as _;
    build().child(content).into_leaf().into_element()
}

impl TextElement {
    /// The content so far, when it is a static string.
    fn is_static_text(&self) -> bool {
        matches!(self.content, Prop::Static(_))
    }

    fn static_text(&self) -> String {
        match &self.content {
            Prop::Static(s) => s.clone(),
            _ => String::new(),
        }
    }

    /// Applies a text-owned named property. Its marker is resolved by Rust;
    /// group paint props cannot satisfy the `TextViewProp` bound.
    pub fn prop<P: TextViewProp>(mut self, args: impl IntoProp<P::Args>) -> Self {
        self.add_prop::<P>(args.into_prop(), None);
        self
    }

    /// Applies a text-owned named property while its condition holds.
    pub fn prop_when<P: TextViewProp>(
        mut self,
        condition: impl Fn() -> bool + 'static,
        args: impl IntoProp<P::Args>,
    ) -> Self {
        self.add_prop::<P>(args.into_prop(), Some(Rc::new(condition)));
        self
    }

    fn add_prop<P: TextViewProp>(
        &mut self,
        args: Prop<P::Args>,
        active: Option<Rc<dyn Fn() -> bool>>,
    ) {
        let dynamic = args.is_dynamic() || active.is_some();
        let apply = Rc::new(move |config: &mut TextConfig| {
            let before = config.clone();
            P::apply(args.evaluate(), config);
            *config != before
        });
        self.text_prop_entries.push(TextPropEntry {
            dynamic,
            active,
            apply,
        });
    }

    pub fn child<P: IntoText>(mut self, content: P) -> Self {
        self.content = content.into_text();
        self
    }

    pub fn text<P: IntoText>(mut self, content: P) -> Self {
        self.content = content.into_text();
        self
    }

    /// Appends one unstyled run to a paragraph built from several.
    ///
    /// Static content only: a span's range is a byte range of the
    /// concatenated string, and a dynamic piece inside styled runs would
    /// shift every range after it (T5.3). Mixing the two **panics in debug
    /// builds** and drops the run with a log in release — the same no-crash
    /// contract as the foundation literals, because ranges are byte offsets
    /// and no fallback can keep them consistent.
    pub fn append(mut self, content: impl Into<String>) -> Self {
        let content = content.into();
        if !self.is_static_text() {
            let msg =
                "riode: `append` needs the content to stay static; interpolate outside the paragraph";
            #[cfg(debug_assertions)]
            panic!("{msg}");
            #[cfg(not(debug_assertions))]
            {
                tracing::error!("{msg}; the run is dropped");
                return self;
            }
        }
        self.content = Prop::Static(self.static_text() + &content);
        self
    }

    /// Appends one styled run: the text joins the paragraph and the style
    /// applies to exactly the bytes this call adds.
    ///
    /// Like [`Text::append`], static content only: a dynamic piece inside
    /// styled runs would shift every span range after it.
    pub fn append_span(
        mut self,
        content: impl Into<String>,
        style: TextSpan,
    ) -> Self {
        let content = content.into();
        if !self.is_static_text() {
            let msg = "riode: `append_span` needs the content to stay static; interpolate outside the paragraph";
            #[cfg(debug_assertions)]
            panic!("{msg}");
            #[cfg(not(debug_assertions))]
            {
                tracing::error!("{msg}; the run is dropped");
                return self;
            }
        }
        let start = self.static_text().len();
        self.content = Prop::Static(self.static_text() + &content);
        self.spans.push(TextSpan {
            start,
            end: self.static_text().len(),
            ..style
        });
        self
    }

    /// The config this run builds before any named property is applied.
    ///
    /// `color` and `glyph-shadow` are not fields: they are deferred entries, so the builder's own
    /// fields are partial and the ink lives here.
    pub fn base_config(&self) -> TextConfig {
        let resolved = match &self.content {
            Prop::Static(s) => s.clone(),
            _ => String::new(),
        };
        TextConfig {
            content: resolved,
            color: Color::WHITE,
            text_shadow: None,
            font_id: self.font_id,
            family: self.family.clone(),
            style: self.style,
            size: self.size,
            weight: self.weight,
            variations: self.variations.clone(),
            features: self.features.clone(),
            line_height: self.line_height,
            letter_spacing: self.letter_spacing,
            align: self.align,
            wrap: self.wrap,
            decoration: self.decoration,
            overflow: self.overflow,
            max_lines: self.max_lines,
            spans: self.spans.clone(),
            selectable: self.selectable,
            selection_fill: self.selection_fill.clone(),
            caret_fill: self.caret_fill.clone(),
            caret_theme: self.caret_theme,
            split: self.split,
            mask: self.mask,
            inline: self.inline,
            editable: self.editable,
            single_line: self.single_line,
            max_chars: self.max_chars,
            on_input: self.on_input.clone(),
        }
    }

    /// The config this run builds, every named property applied — what a leaf paints from.
    ///
    /// A builder field is not the answer for an attribute that is an entry: `color=` is deferred, so
    /// asking the run for its ink means asking the config.
    pub fn resolved_config(&self) -> TextConfig {
        let mut config = self.base_config();
        for entry in &self.text_prop_entries {
            (entry.apply)(&mut config);
        }
        config
    }

    pub fn into_leaf(self) -> riode_core::dsl::leaf_def::LeafDef {
        let dynamic = self.content.is_dynamic();
        let mut config = self.base_config();
        let paint_dynamic = self.text_prop_entries.iter().any(|entry| entry.dynamic);
        if !paint_dynamic {
            for entry in &self.text_prop_entries {
                (entry.apply)(&mut config);
            }
        }
        let primitive_binding = if !paint_dynamic {
            None
        } else {
            let entries = self.text_prop_entries.clone();
            let base_color = config.color;
            Some(Rc::new(move |primitive: &mut dyn std::any::Any| {
                let Some(config) = primitive.downcast_mut::<TextConfig>() else {
                    return false;
                };
                let before = config.clone();
                config.color = base_color;
                for entry in &entries {
                    if entry.active.as_ref().is_none_or(|active| active()) {
                        (entry.apply)(config);
                    }
                }
                *config != before
            }) as Rc<dyn Fn(&mut dyn std::any::Any) -> bool>)
        };
        riode_core::dsl::leaf_def::LeafDef {
            props: self.props,
            primitive: Rc::new(TextLeaf::new(config)),
            bindings: DynamicBindings {
                content: self.content.dynamic_closure(),
                primitive_paint: primitive_binding,
                ..Default::default()
            },
            dynamic,
            paint_dynamic,
        }
    }
}

#[cfg(test)]
#[path = "interpolation_tests.rs"]
mod interpolation_tests;

#[cfg(all(test, feature = "text-runtime"))]
mod run_tests {
    use super::*;
    use riode_core::foundation::Constraints;

    /// The full run-construction path: a loaded font must reach the scene
    /// IR with resolvable per-glyph font indices — this is what the engines'
    /// rasterizers consume.
    #[test]
    fn glyph_run_carries_resolvable_fonts() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let cfg = TextConfig {
            content: "Hello, shapes!".to_string(),
            size: 16.0,
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);
        assert!(!layout.lines.is_empty(), "shaping produced no lines");
        assert!(!layout.run.fonts.is_empty(), "glyph run carries no fonts");
        for line in &layout.run.lines {
            for g in &line.glyphs {
                assert!(
                    (g.font as usize) < layout.run.fonts.len(),
                    "glyph font index {} out of range ({} fonts)",
                    g.font,
                    layout.run.fonts.len()
                );
            }
        }
    }

    /// A span's style reaches the shaper: the bytes inside the span shape to
    /// different glyphs than the same text at the base weight (T5.3).
    #[test]
    fn a_span_weights_its_own_bytes_only() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let base = TextConfig {
            content: "plain BOLD plain".to_string(),
            size: 16.0,
            ..TextConfig::default()
        };
        let styled = TextConfig {
            spans: vec![TextSpan::new(6, 10).weight(800)],
            ..base.clone()
        };
        let a = ctx.shape_config(&styled, Constraints::loose(400.0, f32::INFINITY), false);
        let b = ctx.shape_config(&base, Constraints::loose(400.0, f32::INFINITY), false);
        // Single line expected; compare the span's glyphs against the base's.
        let span_glyphs = &a.lines[0].glyphs;
        let base_glyphs = &b.lines[0].glyphs;
        assert_eq!(span_glyphs.len(), base_glyphs.len());
        let span_keys: Vec<_> = span_glyphs[6..10].iter().map(|g| g.cache_key).collect();
        let base_keys: Vec<_> = base_glyphs[6..10].iter().map(|g| g.cache_key).collect();
        assert_ne!(
            span_keys, base_keys,
            "the span's bytes must shape at the heavier weight"
        );
        // Bytes outside the span shape identically.
        let before_a: Vec<_> = span_glyphs[..6].iter().map(|g| g.cache_key).collect();
        let before_b: Vec<_> = base_glyphs[..6].iter().map(|g| g.cache_key).collect();
        assert_eq!(before_a, before_b, "unspanned bytes keep the base style");
    }

    /// A span's colour reaches the paint: one glyph run per colour, the
    /// span's run carrying only its glyphs (T5.3).
    #[test]
    fn a_span_colours_its_own_bytes_only() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let base_color = riode_core::foundation::Color::BLACK;
        let link_color = riode_core::foundation::Color::from(0x6366F1);
        let cfg = TextConfig {
            content: "plain LINK plain".to_string(),
            size: 16.0,
            color: base_color,
            spans: vec![TextSpan::new(6, 10).color(link_color)],
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);
        assert_eq!(
            layout.runs_by_color.len(),
            2,
            "one run per colour, base and link"
        );
        assert_eq!(layout.runs_by_color[0].0, base_color);
        assert_eq!(layout.runs_by_color[1].0, link_color);
        let total: usize = layout.run.lines.iter().map(|l| l.glyphs.len()).sum();
        let split: usize = layout
            .runs_by_color
            .iter()
            .map(|(_, run)| run.lines.iter().map(|l| l.glyphs.len()).sum::<usize>())
            .sum();
        assert_eq!(split, total, "the per-colour runs partition the glyphs");
        let link_glyphs: usize = layout.runs_by_color[1]
            .1
            .lines
            .iter()
            .map(|l| l.glyphs.len())
            .sum();
        assert!(link_glyphs > 0 && link_glyphs < total, "only the link's glyphs");
    }

    /// The paragraph builder: spans land as byte ranges of the concatenation.
    #[test]
    fn the_paragraph_builder_concatenates_and_ranges() {
        let el = build()
            .append("By continuing you agree to the ")
            .append_span("Terms", TextSpan::default().weight(600))
            .append(".");
        assert_eq!(el.static_text(), "By continuing you agree to the Terms.");
        assert_eq!(el.spans.len(), 1);
        assert_eq!(el.spans[0].start, 31);
        assert_eq!(el.spans[0].end, 36);
    }
}
