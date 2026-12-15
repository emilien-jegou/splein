// Responsibility: Tests for a span's own background — where it lands in the paint stream, and that it covers its bytes only.

//! A span background is two claims that a scene can settle and a screenshot cannot: it is painted
//! **before** the glyphs (a highlight over its own text is unreadable), and it covers **exactly** the
//! bytes the span owns (a highlight one word too wide reads as a rendering bug).
//!
//! The layout here is synthetic — one line of `n` glyphs, 10px advance — so the byte arithmetic is the
//! only thing under test. The shaping side is covered where it belongs: `SpanKey` carries no paint, so
//! a paragraph that gains a background re-uses the layout it already shaped.

use super::super::config::{TextConfig, TextSpan};
use super::super::glyph::{ShapedGlyph, ShapedLine};
use super::super::layout::TextLayout;
use super::{emit, ContentPaint};
use riode_core::foundation::{Chain, Color, IntrinsicSize, Point, Solid};
use riode_core::scene::chunk::SceneChunk;
use riode_core::scene::SceneCommand;
use std::sync::Arc;

/// The highlight one background states: a plain solid, because what is under test is where it lands.
fn highlight() -> Chain {
    Chain::collect([Solid::new(Color::from(0xFDE68A))])
}

/// A one-line layout of `n` glyphs at cluster `i`, advance 10, no gaps.
fn one_line(n: usize) -> Arc<TextLayout> {
    let glyphs = (0..n)
        .map(|i| ShapedGlyph {
            glyph_id: 65 + i as u32,
            point: Point::new(i as f32 * 10.0, 12.0),
            advance: 10.0,
            size: 16.0,
            cluster: i,
            cache_key: super::super::GlyphKey(i as u64),
            font_blob: 0,
            color: Default::default(),
        })
        .collect();
    Arc::new(TextLayout::new(
        vec![ShapedLine::builder()
            .glyphs(glyphs)
            .width(n as f32 * 10.0)
            .height(20.0)
            .baseline(12.0)
            .font_size(16.0)
            .build()],
        IntrinsicSize::default(),
    ))
}

/// The paint commands one run emits.
fn commands(config: &TextConfig, n: usize) -> Vec<SceneCommand> {
    let layout = one_line(n);
    let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
    let mut ctx = riode_core::scene::context::PaintContext::new(&mut chunk);
    emit(config, &layout, &mut ctx, ContentPaint::default());
    let commands = chunk.commands.clone();
    commands.as_ref().clone()
}

#[test]
fn a_span_background_is_painted_before_its_glyphs() {
    let config = TextConfig {
        content: "plain HIT plain".into(),
        spans: vec![TextSpan::new(6, 9).background(highlight())],
        ..TextConfig::default()
    };
    let cmds = commands(&config, 15);
    let surface = cmds
        .iter()
        .position(|c| matches!(c, SceneCommand::DrawSurface { .. }))
        .expect("the span's background painted nothing");
    let first_glyphs = cmds
        .iter()
        .position(|c| matches!(c, SceneCommand::DrawGlyphs { .. }))
        .expect("no glyphs were painted at all");
    assert!(
        surface < first_glyphs,
        "the background landed at {surface} and the glyphs at {first_glyphs}: a highlight over its \
         own text is unreadable"
    );
}

#[test]
fn a_span_background_covers_only_its_own_bytes() {
    let config = TextConfig {
        content: "plain HIT plain".into(),
        spans: vec![TextSpan::new(6, 9).background(highlight())],
        ..TextConfig::default()
    };
    let cmds = commands(&config, 15);
    let bands: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            SceneCommand::DrawSurface { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(bands.len(), 1, "one line crossed, so one band: {bands:?}");
    // Clusters 6..9 at a 10px advance from x = 0: three characters wide, never the whole line.
    assert!(
        (bands[0].x - 60.0).abs() < 0.5 && (bands[0].width - 30.0).abs() < 0.5,
        "the band covered {}..{} instead of 60..90",
        bands[0].x,
        bands[0].x + bands[0].width
    );
}

#[test]
fn a_paragraph_with_no_span_background_paints_none() {
    // The counterfactual, so the two tests above are not passing on an engine that always stamps a
    // surface: a span that states a colour and a weight paints no background at all.
    let config = TextConfig {
        content: "plain HIT plain".into(),
        spans: vec![TextSpan::new(6, 9).weight(700)],
        ..TextConfig::default()
    };
    let cmds = commands(&config, 15);
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, SceneCommand::DrawSurface { .. })),
        "a span with no background stamped a surface"
    );
}
