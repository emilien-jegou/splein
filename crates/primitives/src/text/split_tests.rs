// Responsibility: Tests for SplitText boundary math and the split paint walk.

use super::*;

fn layout_from_lines(lines: Vec<ShapedLine>) -> TextLayout {
    TextLayout::new(lines, riode_core::foundation::IntrinsicSize::default())
}

/// One synthetic line: `content`'s words placed left to right, one glyph
/// per char, cluster = char byte offset, advance 10, no gaps.
fn word_line(content: &str, x0: f32, top: f32, height: f32) -> ShapedLine {
    word_line_clustered(content, 0, x0, top, height)
}

/// Same, with the glyph clusters offset by `base` bytes — a second line of
/// a wrapped run keeps the whole content's byte offsets.
fn word_line_clustered(content: &str, base: usize, x0: f32, top: f32, height: f32) -> ShapedLine {
    let mut glyphs = Vec::new();
    let mut x = x0;
    for (i, c) in content.char_indices() {
        let byte = base + i;
        glyphs.push(ShapedGlyph {
            glyph_id: c as u32,
            point: riode_core::foundation::Point::new(x, top + height * 0.8),
            advance: 10.0,
            size: 16.0,
            cluster: byte,
            cache_key: super::super::GlyphKey(byte as u64),
            font_blob: 0,
            color: Default::default(),
        });
        x += 10.0;
    }
    ShapedLine::builder()
        .glyphs(glyphs)
        .width(x - x0)
        .height(height)
        .baseline(top + height * 0.8)
        .font_size(16.0)
        .build()
}

#[test]
fn a_three_word_run_splits_into_three_pieces() {
    let content = "hello world foo";
    let layout = layout_from_lines(vec![word_line(content, 0.0, 0.0, 20.0)]);
    let pieces = split_pieces(&layout, content, SplitGranularity::Words);
    assert_eq!(pieces.len(), 3, "two spaces separate three words");
    let ranges: Vec<(usize, usize)> = pieces.iter().map(|p| (p.start, p.end)).collect();
    assert_eq!(ranges, vec![(0, 6), (6, 12), (12, 15)]);
    for (i, piece) in pieces.iter().enumerate() {
        assert_eq!(piece.index, i);
        assert_eq!(piece.count, 3);
        assert!(piece.rect.width > 0.0);
    }
    // Pieces tile the line: each starts where the previous ended.
    for pair in pieces.windows(2) {
        assert!((pair[0].rect.x + pair[0].rect.width - pair[1].rect.x).abs() < 0.01);
    }
}

#[test]
fn a_two_line_run_splits_into_two_line_pieces() {
    let content = "one two";
    let layout = layout_from_lines(vec![
        word_line("one", 0.0, 0.0, 20.0),
        word_line_clustered("two", 4, 0.0, 20.0, 20.0),
    ]);
    let pieces = split_pieces(&layout, content, SplitGranularity::Lines);
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].start, 0);
    assert_eq!(pieces[0].end, 3);
    assert_eq!(pieces[1].start, 4);
    assert_eq!(pieces[1].end, 7);
    assert_eq!(pieces[0].rect.y, 0.0);
    assert_eq!(pieces[1].rect.y, 20.0);
}

#[test]
fn chars_split_per_cluster_and_mask_covers_a_word() {
    let content = "ab cd";
    let layout = layout_from_lines(vec![word_line(content, 0.0, 0.0, 20.0)]);
    let pieces = split_pieces(&layout, content, SplitGranularity::Chars);
    assert_eq!(
        pieces.len(),
        5,
        "one piece per character, the space included"
    );
    assert_eq!(
        pieces.iter().map(|p| p.count).collect::<Vec<_>>(),
        vec![5; 5]
    );
    // mask=words over a chars split: every char piece lands in a word band.
    let bands = split_pieces(&layout, content, SplitGranularity::Words);
    assert_eq!(bands.len(), 2);
    let clipped: Vec<_> = pieces.iter().filter_map(|p| mask_clip(p, &bands)).collect();
    assert_eq!(clipped.len(), 5, "every char paints inside some word band");
    for (piece, clip) in pieces.iter().zip(&clipped) {
        assert!(
            clip.width <= piece.rect.width + 0.01,
            "mask narrows the clip"
        );
        assert!(clip.width > 0.0);
    }
}

#[test]
fn empty_and_degenerate_inputs_split_to_nothing() {
    let layout = layout_from_lines(vec![word_line("", 0.0, 0.0, 20.0)]);
    assert!(split_pieces(&layout, "", SplitGranularity::Chars).is_empty());
    assert!(split_pieces(&layout, "", SplitGranularity::Lines).is_empty());
    assert_eq!(SplitGranularity::from("words"), SplitGranularity::Words);
}

/// Real shaping: the boundaries fall on the same byte ranges the synthetic
/// math predicts, with the shipped Inter face (feature-gated like the
/// other shaping tests).
#[cfg(feature = "text")]
#[test]
fn shaped_words_match_the_synthetic_boundaries() {
    let ctx = super::super::TextContext::new();
    ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
    let content = "hello world";
    let cfg = super::super::TextConfig {
        content: content.to_string(),
        size: 16.0,
        ..super::super::TextConfig::default()
    };
    let layout = ctx.shape_config(
        &cfg,
        riode_core::foundation::Constraints::loose(400.0, f32::INFINITY),
        false,
    );
    let pieces = split_pieces(&layout, content, SplitGranularity::Words);
    assert_eq!(pieces.len(), 2, "one piece per word");
    assert_eq!((pieces[0].start, pieces[0].end), (0, 6));
    assert_eq!((pieces[1].start, pieces[1].end), (6, 11));
    assert_eq!(&content[pieces[0].start..pieces[0].end], "hello ");
    assert_eq!(&content[pieces[1].start..pieces[1].end], "world");
    let chars = split_pieces(&layout, content, SplitGranularity::Chars);
    assert_eq!(chars.len(), 11);
    for (i, piece) in chars.iter().enumerate() {
        assert_eq!(piece.index, i);
        assert_eq!(piece.count, 11);
    }
}
