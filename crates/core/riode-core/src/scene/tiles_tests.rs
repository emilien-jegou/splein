// Responsibility: Tile mask and span arithmetic — clamping, boundaries, overflow.

use super::*;

use super::super::chunk_index::TileChunkIndex;

fn rect(x: f32, y: f32, w: f32, h: f32) -> ResolvedRect {
    ResolvedRect::new(x, y, w, h)
}

/// The window the index is built against: large enough for every rect these tests place, so a
/// chunk is bucketed rather than held as "outside the grid".
fn viewport() -> ResolvedRect {
    rect(0.0, 0.0, 1024.0, 1024.0)
}

#[test]
fn aligned_edges_do_not_spill_into_the_next_tile() {
    let mut mask = TileMask::new();
    mask.insert(rect(0.0, 0.0, TILE_SIZE, TILE_SIZE));
    assert!(mask.contains(Tile::new(0, 0)));
    assert!(!mask.contains(Tile::new(1, 0)));
    assert!(!mask.contains(Tile::new(0, 1)));
    assert!(mask.intersects(rect(63.0, 63.0, 2.0, 2.0)));
    assert!(!mask.intersects(rect(64.0, 0.0, 10.0, 10.0)));
}

#[test]
fn rects_crossing_tiles_mark_every_tile() {
    let mut mask = TileMask::new();
    mask.insert(rect(60.0, 60.0, 8.0, 8.0));
    assert_eq!(mask.len(), 4);
    for tile in [
        Tile::new(0, 0),
        Tile::new(1, 0),
        Tile::new(0, 1),
        Tile::new(1, 1),
    ] {
        assert!(mask.contains(tile), "missing {tile:?}");
    }
}

#[test]
fn subpixel_damage_slivers_still_mark_their_tile() {
    let span = Tile::span(rect(10.0, 10.0, 0.05, 0.05)).unwrap();
    assert_eq!(span, TileSpan { x0: 0, y0: 0, x1: 0, y1: 0 });
}

#[test]
fn extreme_tile_span_count_saturates_without_i32_overflow() {
    let span = TileSpan {
        x0: i32::MIN,
        y0: i32::MIN,
        x1: i32::MAX,
        y1: i32::MAX,
    };
    assert_eq!(span.tiles(), u32::MAX);
}

#[test]
fn far_edges_saturate_at_the_minimum_tile_coordinate() {
    assert_eq!(
        Tile::span(rect(f32::MIN, 0.0, 1.0, 1.0)),
        Some(TileSpan {
            x0: i32::MIN,
            y0: 0,
            x1: i32::MIN,
            y1: 0,
        })
    );
}

#[test]
fn index_queries_only_overlapping_chunks() {
    let chunks = [
        (0u32, rect(0.0, 0.0, 32.0, 32.0)),
        (1, rect(200.0, 0.0, 32.0, 32.0)),
        (2, rect(0.0, 400.0, 32.0, 32.0)),
    ];
    let index = TileChunkIndex::build(chunks.iter().copied(), viewport());
    let mask = TileMask::from_rects([rect(0.0, 0.0, 16.0, 16.0)]);
    let mut candidates = index.query(&mask);
    candidates.sort_unstable();
    candidates.dedup();
    assert_eq!(candidates, vec![0]);
}

#[test]
fn large_chunk_stays_a_candidate() {
    let chunks = [
        (0u32, rect(0.0, 0.0, TILE_SIZE * 8.0, TILE_SIZE * 8.0)),
        (1, rect(0.0, 0.0, 16.0, 16.0)),
    ];
    let index = TileChunkIndex::build(chunks.iter().copied(), viewport());
    assert_eq!(index.large_for_tests(), &[0]);
    let mask = TileMask::from_rects([rect(0.0, 0.0, 1.0, 1.0)]);
    let candidates = index.query(&mask);
    assert!(candidates.contains(&0));
    assert!(candidates.contains(&1));
}

#[test]
fn tile_selection_matches_brute_force_with_precise_probe() {
    let chunks: Vec<(u32, ResolvedRect)> = (0..64)
        .map(|i| {
            let x = (i % 8) as f32 * 47.0 - 30.0;
            let y = (i / 8) as f32 * 61.0 - 20.0;
            let w = 12.0 + (i % 5) as f32 * 17.0;
            let h = 9.0 + (i % 7) as f32 * 13.0;
            (i as u32, rect(x, y, w, h))
        })
        .collect();
    let damage: Vec<ResolvedRect> = [
        rect(3.0, 5.0, 90.0, 70.0),
        rect(-40.0, 100.0, 50.0, 50.0),
        rect(300.0, 300.0, 20.0, 20.0),
    ]
    .to_vec();
    let index = TileChunkIndex::build(chunks.iter().copied(), viewport());
    let mask = TileMask::from_rects(damage.iter().copied());
    let mut candidates = index.query(&mask);
    candidates.sort_unstable();
    candidates.dedup();

    let mut expected: Vec<u32> = chunks
        .iter()
        .filter(|(_, bounds)| damage.iter().any(|d| bounds.overlaps(d)))
        .map(|(i, _)| *i)
        .collect();
    expected.sort_unstable();

    let actual: Vec<u32> = candidates
        .into_iter()
        .filter(|i| {
            let bounds = chunks[*i as usize].1;
            damage.iter().any(|d| bounds.overlaps(d))
        })
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn a_rect_too_large_to_enumerate_means_every_tile() {
    // 1e6 logical px is ten screens of scroll content; enumerating it was
    // ~2.4·10^8 tile inserts in one frame. Past the budget the mask means "all
    // tiles" instead of spending the frame enumerating them.
    let mut mask = TileMask::new();
    mask.insert(ResolvedRect::new(0.0, 0.0, 1_000_000.0, 1_000_000.0));
    assert!(mask.overflow(), "the oversized rect is not enumerated");
    assert!(mask.contains(Tile::new(9_999, 9_999)), "every tile is hit");
    assert!(!mask.is_empty(), "an overflowing mask is not empty");
}

#[test]
fn a_window_sized_rect_is_still_enumerated_exactly() {
    // A 4K window repaint is ~2000 tiles, well inside the budget: precise masks
    // stay precise, and the overflow flag is not a shortcut taken for real damage.
    let mut mask = TileMask::new();
    mask.insert(ResolvedRect::new(0.0, 0.0, 3840.0, 2160.0));
    assert!(!mask.overflow(), "a real window repaint is enumerated");
    assert!(mask.contains(Tile::new(59, 33)), "the far corner is marked");
    assert!(!mask.contains(Tile::new(61, 34)), "past the rect is not");
}

/// The reason `update` exists: a frame where one chunk moved must re-bucket that chunk and nothing
/// else, and must still answer the same as a fresh build would.
#[test]
fn a_moved_chunk_moves_tiles_without_rebuilding_the_index() {
    let mut chunks = vec![
        (0u32, rect(0.0, 0.0, 32.0, 32.0)),
        (1, rect(200.0, 0.0, 32.0, 32.0)),
    ];
    let mut index = TileChunkIndex::build(chunks.iter().copied(), viewport());

    // Nothing moved: the same frame leaves the index alone.
    index.update(&chunks, viewport());
    let mut candidates = index.query(&TileMask::from_rects([rect(0.0, 0.0, 1.0, 1.0)]));
    candidates.sort_unstable();
    assert_eq!(candidates, vec![0]);

    // One chunk moved far enough to leave its tiles.
    chunks[1].1 = rect(400.0, 400.0, 32.0, 32.0);
    index.update(&chunks, viewport());
    let at_old = index.query(&TileMask::from_rects([rect(200.0, 0.0, 1.0, 1.0)]));
    assert!(
        !at_old.contains(&1),
        "a chunk that left its tiles is no longer a candidate there"
    );
    let at_new = index.query(&TileMask::from_rects([rect(400.0, 400.0, 1.0, 1.0)]));
    assert!(at_new.contains(&1), "and it is a candidate where it went");
}

/// Patching must agree with building: the same scene reached by one update and by one build answers
/// every query the same way.
#[test]
fn an_updated_index_answers_like_a_rebuilt_one() {
    let mut chunks: Vec<(u32, ResolvedRect)> = (0..16)
        .map(|i| {
            let x = (i % 4) as f32 * 71.0;
            let y = (i / 4) as f32 * 53.0;
            (i as u32, rect(x, y, 40.0, 30.0))
        })
        .collect();
    let mut patched = TileChunkIndex::build(chunks.iter().copied(), viewport());
    // Move three of them, drop one list entry's position by shifting, and patch.
    chunks[2].1 = rect(500.0, 20.0, 44.0, 44.0);
    chunks[7].1 = rect(20.0, 500.0, 12.0, 12.0);
    chunks[13].1 = rect(900.0, 900.0, 60.0, 60.0);
    patched.update(&chunks, viewport());
    let rebuilt = TileChunkIndex::build(chunks.iter().copied(), viewport());

    for damage in [
        rect(0.0, 0.0, 200.0, 200.0),
        rect(480.0, 0.0, 90.0, 90.0),
        rect(0.0, 480.0, 90.0, 90.0),
        rect(880.0, 880.0, 140.0, 140.0),
    ] {
        let mask = TileMask::from_rects([damage]);
        let mut from_patch = patched.query(&mask);
        let mut from_rebuild = rebuilt.query(&mask);
        from_patch.sort_unstable();
        from_patch.dedup();
        from_rebuild.sort_unstable();
        from_rebuild.dedup();
        assert_eq!(from_patch, from_rebuild, "at {damage:?}");
    }
}

/// A chunk that leaves the scene shifts the positions after it, and the index stores positions: a
/// different position list is a fresh build, never a patch.
#[test]
fn a_changed_position_list_is_rebuilt() {
    let mut chunks = vec![
        (0u32, rect(0.0, 0.0, 32.0, 32.0)),
        (1, rect(200.0, 0.0, 32.0, 32.0)),
    ];
    let mut index = TileChunkIndex::build(chunks.iter().copied(), viewport());
    chunks.remove(0);
    chunks[0].0 = 0;
    index.update(&chunks, viewport());
    let candidates = index.query(&TileMask::from_rects([rect(200.0, 0.0, 1.0, 1.0)]));
    assert!(
        candidates.contains(&0),
        "the surviving chunk answers under its new position"
    );
    assert_eq!(index.chunk_count(), 1);
}

/// A chunk the index cannot tile is a candidate for every query.
///
/// `Tile::span` answers `None` for a box that is not a positive finite rectangle, and `bucket`
/// returned early on it — so the chunk landed in no bucket, in no list, and no query ever answered
/// with it. A renderer reads an absent candidate as "nothing to draw", so such a chunk was drawn
/// only on a frame that repainted everything: content present in the display list, alive in the
/// tree, and never on screen until something forced a clear.
///
/// A box is untillable two ways, and both reach the index: `Clip::to_unbounded_rect` writes an
/// infinity for an axis a clip does not cut, and a clip that collapsed leaves a zero-extent rect.
/// The rule the index already states for a span that does not fit the grid applies to both — a
/// chunk that cannot be placed is a candidate for every query, and the caller's precise probe
/// decides.
#[test]
fn an_untillable_chunk_stays_a_candidate() {
    let chunks = [
        (
            0u32,
            ResolvedRect::new(0.0, 0.0, f32::INFINITY, 40.0),
        ),
        (1, ResolvedRect::new(10.0, 10.0, 0.0, 0.0)),
        (2, rect(0.0, 0.0, 16.0, 16.0)),
    ];
    let index = TileChunkIndex::build(chunks.iter().copied(), viewport());
    let mask = TileMask::from_rects([rect(0.0, 0.0, 1.0, 1.0)]);
    let mut candidates = index.query(&mask);
    candidates.sort_unstable();
    candidates.dedup();
    assert!(
        candidates.contains(&0),
        "a chunk whose box carries an infinity is never a candidate, so the renderer never draws \
         it: {candidates:?}"
    );
    assert!(candidates.contains(&2), "the tiled chunk went missing: {candidates:?}");
}

/// And a chunk that becomes untillable after the index was built — the patched path.
#[test]
fn a_chunk_that_stops_being_tillable_stays_a_candidate() {
    let first = [(0u32, rect(0.0, 0.0, 16.0, 16.0))];
    let mut index = TileChunkIndex::build(first.iter().copied(), viewport());
    let mask = TileMask::from_rects([rect(0.0, 0.0, 1.0, 1.0)]);
    assert!(index.query(&mask).contains(&0));

    // The same chunk, now clipped to nothing: the span it was bucketed under is gone.
    let second = [(0u32, ResolvedRect::new(0.0, 0.0, 0.0, 0.0))];
    index.update(&second, viewport());
    let mask = TileMask::from_rects([rect(0.0, 0.0, 1.0, 1.0)]);
    assert!(
        index.query(&mask).contains(&0),
        "a chunk that stopped being tillable vanished from every query"
    );
}
