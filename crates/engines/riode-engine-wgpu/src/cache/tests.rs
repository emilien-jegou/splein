// Responsibility: The chunk cache's two identity invariants — what a key says, and what an entry owes it.

use riode_core::foundation::Point;
use riode_core::foundation::ResolvedRect;
use riode_core::scene::chunk::ChunkTag;
use riode_core::scene::command::SceneCommand;
use std::sync::Arc;

use super::{chunk_key, CachedChunk, ChunkCache, GlyphVertex, SceneChunk};

fn chunk(tag: ChunkTag) -> SceneChunk {
    let mut chunk = SceneChunk::new(
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(8.0)
            .height(8.0)
            .build(),
        Point::ZERO,
    );
    chunk.push(SceneCommand::PopTransform);
    chunk.tag = tag;
    chunk
}

/// An overlay chunk is not a tree chunk, even when its content is byte-identical: the cache key
/// has to say so, or one producer's overlay replays as another's (or as the tree's).
#[test]
fn the_producer_is_part_of_a_chunks_identity() {
    let tree = chunk_key(&chunk(ChunkTag::Tree), 0, 1.0, None);
    let first = chunk_key(&chunk(ChunkTag::Overlay(0)), 0, 1.0, None);
    let second = chunk_key(&chunk(ChunkTag::Overlay(1)), 0, 1.0, None);

    assert_ne!(tree, first, "a tree chunk and an overlay share a key");
    assert_ne!(first, second, "two producers share a key");
    assert_eq!(
        first,
        chunk_key(&chunk(ChunkTag::Overlay(0)), 0, 1.0, None),
        "the same producer's identical content is the same entry"
    );
}

fn empty_entry(commands: Arc<Vec<SceneCommand>>) -> CachedChunk {
    CachedChunk::new(
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        0,
        Vec::new(),
        None,
        commands,
    )
}

/// A key that names an allocation by address has to keep that address unrecyclable, or a later
/// paint allocated into the freed block aliases an older entry and replays its verts. The entry
/// holds the stream its key was computed from, and lets go of it when it is dropped.
#[test]
fn an_entry_keeps_the_stream_its_key_names_alive() {
    let commands = Arc::new(vec![SceneCommand::PopTransform]);
    let mut cache = ChunkCache::default();
    cache.insert(7, empty_entry(commands.clone()));
    assert_eq!(
        Arc::strong_count(&commands),
        2,
        "the entry does not keep the stream its key hashed"
    );

    cache.clear();
    assert_eq!(
        Arc::strong_count(&commands),
        1,
        "a dropped entry still holds its stream"
    );
}

// ── A17: the retention bound is memory, not a number of things ──────────────

/// A chunk that retains `glyphs` glyph vertices and nothing else.
fn entry(glyphs: usize) -> CachedChunk {
    let verts = vec![
        GlyphVertex {
            pos: [0.0, 0.0],
            uv: [0.0, 0.0],
            color: [1.0; 4],
        };
        glyphs
    ];
    CachedChunk::new(
        Vec::new(),
        verts,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        0,
        Vec::new(),
        None,
        Arc::new(Vec::new()),
    )
}

/// The same number of chunks costs wildly different memory, so the *budget* has to be what stops the
/// cache — a count of 512 entries is 50 MB of glyph chunks and a few hundred KB of card boxes.
///
/// The probe inserts the same 2 000 chunks in both arms. Under the old count cap both arms would
/// have stopped at 512; under the budget the small ones all fit (four times the old cap) and the
/// large ones stop at a hundredth of it.
#[test]
fn the_budget_stops_a_cache_of_large_chunks_before_a_cache_of_small_ones() {
    const CHUNKS: u64 = 2_000;
    let small = entry(6).retained_bytes();
    let large = entry(4_800).retained_bytes();
    assert!(
        large > small * 100,
        "the fixture does not describe the problem: {large} vs {small} bytes"
    );

    let mut cache = ChunkCache::default();
    for key in 0..CHUNKS {
        cache.next_frame();
        cache.insert(key, entry(6));
    }
    let small_count = cache.len();
    assert_eq!(
        small_count, CHUNKS as usize,
        "2 000 small chunks were evicted although their bytes fit: a count is still bounding the cache"
    );
    let small_bytes = cache.retained_bytes();
    assert!(small_bytes < super::MAX_CHUNK_BYTES / 4);

    let mut cache = ChunkCache::default();
    for key in 0..CHUNKS {
        cache.next_frame();
        cache.insert(key, entry(4_800));
        assert!(
            cache.retained_bytes() <= super::MAX_CHUNK_BYTES,
            "the cache went over its byte budget at {key} large chunks"
        );
    }
    let large_count = cache.len();
    assert!(
        large_count < small_count / 10,
        "a large-chunk cache of {large_count} entries is not far smaller than the small-chunk cache \
         of {small_count}"
    );
    assert!(
        cache.retained_bytes() > super::MAX_CHUNK_BYTES / 2,
        "the budget is not being spent by the large chunks: {} bytes",
        cache.retained_bytes()
    );
}

/// The floor: one chunk larger than the whole budget stays cached, because evicting the only chunk in
/// a one-chunk scene turns every frame into a re-lower.
#[test]
fn a_single_chunk_larger_than_the_budget_is_still_retained() {
    let mut cache = ChunkCache::default();
    cache.next_frame();
    cache.insert(
        7,
        entry(super::MAX_CHUNK_BYTES / std::mem::size_of::<crate::pipeline::GlyphVertex>() + 1),
    );
    assert_eq!(cache.len(), 1, "the floor did not hold the only chunk");
    assert!(cache.retained_bytes() > super::MAX_CHUNK_BYTES);
}

/// Replacing a key charges the cache the new entry, not both, and dropping everything zeroes it.
#[test]
fn replacing_and_clearing_keep_the_byte_total_honest() {
    let mut cache = ChunkCache::default();
    cache.next_frame();
    cache.insert(1, entry(1_000));
    let one = cache.retained_bytes();
    assert_eq!(one, entry(1_000).retained_bytes());

    cache.next_frame();
    cache.insert(1, entry(100));
    assert_eq!(
        cache.retained_bytes(),
        entry(100).retained_bytes(),
        "a replaced entry was counted twice"
    );

    cache.clear();
    assert_eq!(cache.retained_bytes(), 0);
}
