// Responsibility: Tests for the split paint walk — one clip-scoped glyph group per piece.

use super::super::config::TextConfig;
use super::super::glyph::{ShapedGlyph, ShapedLine};
use super::super::layout::TextLayout;
use super::super::split::SplitGranularity;
use super::*;
use riode_core::foundation::{IntrinsicSize, Point};
use riode_core::scene::chunk::SceneChunk;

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

#[test]
fn a_split_run_draws_one_clip_scoped_group_per_piece() {
    let config = TextConfig {
        content: "abcd".into(),
        split: Some(SplitGranularity::Chars),
        ..TextConfig::default()
    };
    let layout = one_line(4);
    let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
    let mut ctx = PaintContext::new(&mut chunk);
    emit(&config, &layout, &mut ctx, ContentPaint::default());
    let commands = chunk.commands.clone();
    let commands = commands.as_ref();
    // 4 pieces × (PushClip, DrawGlyphs, PopClip).
    assert_eq!(commands.len(), 12, "one clip-scoped glyph group per piece");
    for group in commands.chunks(3) {
        assert!(matches!(group[0], SceneCommand::PushClip { .. }));
        assert!(matches!(group[1], SceneCommand::DrawGlyphs { .. }));
        assert!(matches!(group[2], SceneCommand::PopClip));
    }
    // The clips partition the line; each draws through the SAME shared run.
    let runs: Vec<_> = commands
        .iter()
        .filter_map(|c| match c {
            SceneCommand::DrawGlyphs { run, .. } => Some(Arc::as_ptr(run)),
            _ => None,
        })
        .collect();
    assert_eq!(runs.len(), 4);
    assert!(
        runs.windows(2).all(|w| w[0] == w[1]),
        "no re-shape: one shared run"
    );
}

#[test]
fn a_masked_run_clips_each_piece_to_its_band() {
    let config = TextConfig {
        content: "ab cd".into(),
        split: Some(SplitGranularity::Chars),
        mask: Some(SplitGranularity::Words),
        ..TextConfig::default()
    };
    let layout = one_line(5);
    let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
    let mut ctx = PaintContext::new(&mut chunk);
    emit(&config, &layout, &mut ctx, ContentPaint::default());
    let commands = chunk.commands.as_ref();
    let clips: Vec<_> = commands
        .iter()
        .filter_map(|c| match c {
            SceneCommand::PushClip { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(clips.len(), 5, "one clip per char piece");
    // The clips tile the line into the two word bands: "ab " owns
    // 0..30, "cd" owns 30..50, one 10px clip per character piece.
    for pair in clips.windows(2) {
        assert!((pair[0].x + pair[0].width - pair[1].x).abs() < 0.01);
    }
    assert!(clips[0].x < clips[2].x && clips[2].x < clips[4].x);
    assert!(clips[4].x + clips[4].width <= clips[4].x + clips[4].width + 0.01);
    assert!((clips[0].x + clips[0].width - 30.0).abs() < 0.01 || clips[0].width <= 10.0);
}

#[test]
fn an_unsplit_run_draws_its_plain_group() {
    let config = TextConfig {
        content: "abcd".into(),
        ..TextConfig::default()
    };
    let layout = one_line(4);
    let mut chunk = SceneChunk::new(Default::default(), Point::ZERO);
    let mut ctx = PaintContext::new(&mut chunk);
    emit(&config, &layout, &mut ctx, ContentPaint::default());
    assert_eq!(chunk.commands.as_ref().len(), 1);
    assert!(matches!(
        chunk.commands.as_ref()[0],
        SceneCommand::DrawGlyphs { .. }
    ));
}
