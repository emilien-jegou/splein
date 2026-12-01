// Responsibility: Regression tests for glyph-run emptiness and font identity.

use super::{FontData, FontRef, GlyphLine, GlyphRun};
use std::sync::Arc;

#[test]
fn zero_glyph_lines_do_not_make_a_run_nonempty() {
    let run = GlyphRun {
        fonts: Vec::new(),
        lines: vec![GlyphLine {
            font_size: 12.0,
            align_offset: 0.0,
            glyphs: Vec::new(),
        }],
    };

    assert_eq!(run.len(), 0);
    assert!(run.is_empty());
}

#[test]
fn converting_a_font_ref_keeps_the_shared_font_allocation() {
    let data = Arc::new(FontData::new(
        "test",
        Arc::new(vec![1, 2, 3]),
        0,
    ));
    let reference = FontRef::from(Arc::clone(&data));

    assert!(Arc::ptr_eq(&reference.data, &data));
}
