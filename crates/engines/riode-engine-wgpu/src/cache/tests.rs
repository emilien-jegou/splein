// Responsibility: The chunk cache's two identity invariants — what a key says, and what an entry owes it.

use riode::foundation::Point;
use riode::foundation::ResolvedRect;
use riode::scene::chunk::ChunkTag;
use riode::scene::command::SceneCommand;
use std::sync::Arc;

use super::{chunk_key, CachedChunk, ChunkCache, SceneChunk};

fn chunk(tag: ChunkTag) -> SceneChunk {
    let mut chunk = SceneChunk::new(ResolvedRect::new(0.0, 0.0, 8.0, 8.0), Point::ZERO);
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
