// Responsibility: The batch append/merge contract at the op level.

use super::*;

    fn glyph() -> GlyphVertex {
        GlyphVertex {
            pos: [0.0, 0.0],
            uv: [0.0, 0.0],
            color: [1.0; 4],
        }
    }

    fn path_tri(n: usize) -> Vec<RectVertex> {
        (0..n * 3)
            .map(|i| RectVertex {
                pos: [i as f32, 1.0],
                color: [0.5; 4],
            })
            .collect()
    }

    #[test]
    fn adjacent_path_draws_under_one_clip_merge_into_one_op() {
        let mut batch = Batch::new();
        batch.push_path(&path_tri(2));
        batch.push_path(&path_tri(3));
        assert_eq!(batch.ops.len(), 1, "two draws, one clip: one op");
        match &batch.ops[0] {
            Op::Path { start, count, .. } => {
                assert_eq!((*start, *count), (0, 15), "the second draw continues the first's range");
            }
            _ => panic!("expected a path op"),
        }
        // A clip change between draws splits the op: the two draws draw under
        // different scissors and one op cannot express both.
        batch.push_clip_device(&ResolvedRect::new(10.0, 10.0, 20.0, 20.0));
        batch.push_path(&path_tri(1));
        assert_eq!(batch.ops.len(), 2);
        match &batch.ops[1] {
            Op::Path { start, count, .. } => assert_eq!((*start, *count), (15, 3)),
            _ => panic!("expected a second path op"),
        }
    }

    #[test]
    fn glyph_runs_merge_within_a_page_and_split_across_pages() {
        let mut batch = Batch::new();
        batch.glyph_verts.extend([glyph(); 6]);
        batch.push_glyph_run(6, true, 0);
        batch.glyph_verts.extend([glyph(); 6]);
        batch.push_glyph_run(6, true, 0);

        assert_eq!(batch.ops.len(), 1, "same page must merge into one run");
        match &batch.ops[0] {
            Op::Glyphs { count, page, .. } => {
                assert_eq!(*count, 12);
                assert_eq!(*page, 0);
            }
            _ => panic!("expected glyphs op"),
        }

        batch.glyph_verts.extend([glyph(); 6]);
        batch.push_glyph_run(6, true, 1);
        assert_eq!(batch.ops.len(), 2, "page change must start a new run");
        match &batch.ops[1] {
            Op::Glyphs {
                start, count, page, ..
            } => {
                assert_eq!(*start, 12);
                assert_eq!(*count, 6);
                assert_eq!(*page, 1);
            }
            _ => panic!("expected glyphs op"),
        }
    }
