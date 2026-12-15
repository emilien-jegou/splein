// Single responsibility: Parley ranged-builder shaping into Aurora text layouts.

#![cfg_attr(not(feature = "text"), allow(dead_code))]
use std::cell::RefCell;

use crate::text::align::apply_alignment;
#[cfg(feature = "text")]
use crate::text::balance::balance_best_width;
use crate::text::config::TextShapeParams;
use crate::text::engine::ParleyEngine;
use crate::text::fonts::FontStyle;
use crate::text::layout::TextLayout;
#[cfg(feature = "text")]
use crate::text::normalize::normalize_line_endings;
#[cfg(feature = "text")]
use crate::text::runs::{extract_lines, Extraction, SpanPalette};
#[cfg(feature = "text")]
use parley::{
    FontFamily, FontFeatures, FontStyle as ParleyStyle, FontWeight, Layout, LayoutContext,
    LineHeight, OverflowWrap, StyleProperty, TextWrapMode,
};
use riode_core::foundation::{Constraints, IntrinsicSize, Px};

// Scratch layout space, one per thread: Parley's documented sharing
// granularity. A single global context behind a mutex would serialize every
// shaping thread; thread-local contexts remove that serial section while the
// shared font collection stays behind its (shorter-lived) lock.
#[cfg(feature = "text")]
thread_local! {
    static LAYOUT_CTX: RefCell<LayoutContext<()>> = RefCell::new(LayoutContext::new());
}

/// Shapes a single string into a multi-line layout against the engine font database.
///
/// Parley ingests letter spacing natively, so one shaping pass suffices: the
/// old iterative width-compensation loop for cosmic-text is gone.
///
/// Line endings are normalized before shaping: Parley breaks `\r` and `\n`
/// independently, so Windows `\r\n` input would render a phantom blank line
/// per break. Cluster offsets are remapped back to the original bytes, since
/// selection and ellipsis slicing index the caller's text, not the copy.
#[cfg(feature = "text")]
pub(crate) fn shape_text(
    engine: &ParleyEngine,
    fcx: &mut parley::FontContext,
    text: &str,
    params: &TextShapeParams,
) -> TextLayout {
    let mut target = wrap_width(params.constraints);
    // Balanced breaking is a width search, not a Parley mode (0.11 has none):
    // pick the wrap width with the most even lines, then shape once there.
    // The offered width stays the cache key (see `TextContext::shape`), so the
    // candidates below never pollute or thrash the shared cache — they shape
    // directly and only on a cache miss of the offered width.
    if params.wrap.is_balance() {
        if let Some(avail) = target {
            target = Some(balance_best_width(engine, fcx, text, params, avail));
        }
    }
    if text.bytes().any(|b| b == b'\r') {
        let (normalized, new_to_old) = normalize_line_endings(text);
        let mut layout = shape_at_width(engine, fcx, &normalized, params, target);
        let sentinel = text.len();
        for line in &mut layout.lines {
            for g in &mut line.glyphs {
                g.cluster = new_to_old
                    .get(g.cluster)
                    .copied()
                    .unwrap_or(sentinel)
                    .min(sentinel);
            }
        }
        return layout;
    }
    shape_at_width(engine, fcx, text, params, target)
}

/// The call's variations as Parley settings, plus automatic optical sizing:
/// when the resolved family carries an `opsz` axis the layout size drives it,
/// clamped to the font's declared axis limits. Explicit caller-set `opsz`
/// always wins; this never varies for identical cache keys.
#[cfg(feature = "text")]
fn variations_for(
    engine: &ParleyEngine,
    fcx: &mut parley::FontContext,
    params: &TextShapeParams,
    safe_size: f32,
    family: Option<&str>,
) -> Vec<parley::FontVariation> {
    let mut variations: Vec<parley::FontVariation> = params
        .variations
        .iter()
        .map(|v| parley::FontVariation::new(parley::setting::Tag::from_bytes(v.tag), v.value))
        .collect();
    let caller_opsz = params.variations.iter().any(|v| v.tag == *b"opsz");
    if !caller_opsz {
        if let Some((min, max)) = engine.family_opsz_range(fcx, family) {
            let opsz = safe_size.clamp(min, max);
            if let Some(v) = crate::text::fonts::FontVariation::named("opsz", opsz) {
                variations.push(parley::FontVariation::new(
                    parley::setting::Tag::from_bytes(v.tag),
                    v.value,
                ));
            }
        }
    }
    variations
}

/// One ranged `StyleProperty` push per span override (T5.3).
#[cfg(feature = "text")]
fn push_span_styles(
    builder: &mut parley::RangedBuilder<'_, ()>,
    spans: &[crate::text::config::TextSpan],
) {
    for span in spans {
        let range = span.start..span.end;
        if let Some(weight) = span.weight {
            builder.push(
                StyleProperty::FontWeight(FontWeight::new(weight as f32)),
                range.clone(),
            );
        }
        if let Some(size) = span.size {
            // A device pixel is resolved here, where the run is shaped — the same boundary the run's
            // own size resolves at.
            builder.push(StyleProperty::FontSize(size.resolve().get()), range.clone());
        }
        if let Some(style) = span.style {
            let parley_style = match style {
                FontStyle::Normal => ParleyStyle::Normal,
                FontStyle::Italic => ParleyStyle::Italic,
                FontStyle::Oblique => ParleyStyle::Oblique(None),
            };
            builder.push(StyleProperty::FontStyle(parley_style), range.clone());
        }
    }
}

/// Finite positive wrap width from constraints, or None when unconstrained.
#[cfg(feature = "text")]
fn wrap_width(constraints: Constraints) -> Option<f32> {
    if constraints.max_width.is_finite() && constraints.max_width > 0.0 {
        Some(constraints.max_width)
    } else {
        None
    }
}

/// Sanitizes tracking into a finite interval.
#[cfg(feature = "text")]
fn safe_spacing(spacing: f32) -> f32 {
    if spacing.is_finite() && spacing > 0.0 {
        spacing
    } else {
        0.0
    }
}

/// Shapes the string at one wrap width, returning tracked lines and total size.
///
/// Takes the font context by mutable reference: single-shape callers pass the
/// shared collection under its lock; batch workers pass a thread-local clone.
/// Either way the layout scratch comes from the calling thread's `LAYOUT_CTX`.
#[cfg(feature = "text")]
pub(crate) fn shape_at_width(
    engine: &ParleyEngine,
    fcx: &mut parley::FontContext,
    text: &str,
    params: &TextShapeParams,
    wrap: Option<f32>,
) -> TextLayout {
    let safe_size = if params.size.is_finite() && params.size > 0.0 {
        params.size
    } else {
        14.0
    };
    let safe_lh = if params.line_height.is_finite() && params.line_height > 0.0 {
        params.line_height
    } else {
        safe_size * 1.2
    };
    let spacing = safe_spacing(params.letter_spacing);

    let style = match params.style {
        FontStyle::Normal => ParleyStyle::Normal,
        FontStyle::Italic => ParleyStyle::Italic,
        FontStyle::Oblique => ParleyStyle::Oblique(None),
    };
    let family = engine.resolve_family(fcx, params.font, params.family);
    // Owned variation settings: the builder only borrows them during `build`.
    // Automatic optical sizing: when the resolved family carries an `opsz`
    // axis the layout size drives it, clamped to the font's declared axis
    // limits (the point size is typographic — never multiplied by device
    // pixel ratio or raster scale here). Explicit caller-set `opsz` always
    // wins. Fonts without the axis ignore the setting, and this never varies
    // for identical cache keys (size + family are both keyed), so cached
    // layouts stay consistent.
    let parley_variations =
        variations_for(engine, fcx, params, safe_size, family.canonical.as_deref());

    // The built layout owns its data: the font context is released before
    // line extraction so remaining locks are never stacked inside it. The
    // `&mut` reborrows below keep the caller's context usable afterwards.
    let layout: Layout<()> = LAYOUT_CTX.with(|lcx| {
        let mut lcx = lcx.borrow_mut();
        let mut builder = lcx.ranged_builder(fcx, text, 1.0, true);
        builder.push_default(StyleProperty::FontSize(safe_size));
        builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(safe_lh)));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(
            params.weight as f32,
        )));
        builder.push_default(StyleProperty::FontStyle(style));
        // Emergency mid-word breaks when a word alone exceeds the wrap width,
        // matching the old cosmic-text wrapping contract (only used if needed).
        builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        // Refusing to wrap is a real Parley mode; balance is resolved by the
        // caller into a concrete width before reaching this builder.
        if params.wrap.is_nowrap() {
            builder.push_default(StyleProperty::TextWrapMode(TextWrapMode::NoWrap));
        }
        if spacing > 0.0 {
            builder.push_default(StyleProperty::LetterSpacing(spacing));
        }
        if !family.stack.is_empty() {
            // The lowered list, not one name: a request that resolved to a face still carries the
            // generic that face belongs to, so a glyph the face lacks has a documented landing.
            builder.push_default(StyleProperty::FontFamily(FontFamily::Source(
                family.stack.as_str().into(),
            )));
        }
        if !parley_variations.is_empty() {
            builder.push_default(StyleProperty::FontVariations(
                parley_variations.as_slice().into(),
            ));
        }
        // Features stay a source string: the grammar is Parley's (`"ss01" 1`, `"tnum" on`), and a
        // parser here would be a second, differently-wrong copy of it.
        if let Some(features) = params.features {
            builder.push_default(StyleProperty::FontFeatures(FontFeatures::from(features)));
        }
        // Styled spans: one ranged push per override (T5.3). Parley splits
        // its glyph runs at style boundaries, so the extraction below sees
        // one run per span edge without any work of its own.
        push_span_styles(&mut builder, params.spans);
        let mut layout: Layout<()> = builder.build(text);
        layout.break_all_lines(wrap);
        layout
    });

    let palette = SpanPalette {
        base: params.color,
        spans: params.spans,
    };
    let extraction = Extraction {
        layout: &layout,
        text,
        line_height: safe_lh,
        font_size: safe_size,
        palette: &palette,
    };
    let (mut lines, max_line_w) = extract_lines(engine, &extraction);
    // Alignment is baked in against the final wrap width, so the cached layout stays
    // immutable and can be shared as an `Arc` without per-frame glyph mutation.
    if let Some(box_width) = wrap {
        apply_alignment()
            .lines(&mut lines)
            .box_width(box_width)
            .align(params.align)
            .text(text)
            .call();
    }
    let total_h = (lines.len() as f32 * safe_lh).max(safe_lh);
    let run = crate::text::runs::build_glyph_run(engine, &lines);
    // One glyph run per distinct foreground colour (T5.3): the paint walk
    // emits one command per entry; a plain run has none and reads `run`.
    let mut colours: Vec<riode_core::foundation::Color> = Vec::new();
    for g in lines.iter().flat_map(|l| &l.glyphs) {
        if !colours.contains(&g.color) {
            colours.push(g.color);
        }
    }
    let runs_by_color = colours
        .into_iter()
        .filter(|colour| *colour != params.color || spans_have_color(params.spans))
        .map(|colour| {
            let sub = crate::text::runs::build_glyph_run_if(engine, &lines, |g| g.color == colour);
            (colour, sub)
        })
        .collect();
    TextLayout::with_run(
        lines,
        IntrinsicSize::of(Px::from(max_line_w), Px::from(total_h)),
        run,
    )
    .with_runs_by_color(runs_by_color)
}

/// Whether any span carries its own colour (T5.3).
#[cfg(feature = "text")]
fn spans_have_color(spans: &[crate::text::config::TextSpan]) -> bool {
    spans.iter().any(|span| span.color.is_some())
}

// ── Stub shaping when `text` is off: empty layout, no fonts. ──
#[cfg(not(feature = "text"))]
pub(crate) fn shape_text(
    _engine: &crate::text::engine::ParleyEngine,
    _fcx: &mut (),
    _text: &str,
    _params: &crate::text::config::TextShapeParams,
) -> crate::text::layout::TextLayout {
    crate::text::layout::TextLayout::new(
        Vec::new(),
        riode_core::foundation::IntrinsicSize::default(),
    )
}
