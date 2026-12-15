// Responsibility: Chunk finalization — rebasing to chunk-local and the cacheable verdict.

use super::*;

fn bounds() -> ResolvedRect {
    ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(10.0)
        .height(10.0)
        .build()
}

fn anchored_chunk() -> SceneChunk {
    SceneChunk::with_commands(
        bounds(),
        Point::new(100.0, 50.0),
        vec![
            SceneCommand::PushOffset(Point::new(100.0, 50.0)),
            SceneCommand::PopOffset,
        ],
    )
}

fn unanchored_chunk() -> SceneChunk {
    SceneChunk::with_commands(
        bounds(),
        Point::new(100.0, 50.0),
        // Framing with no offset in it: the stream never says where the
        // geometry sits relative to `abs_origin`.
        vec![SceneCommand::PopTransform],
    )
}

#[test]
fn an_anchored_stream_rebases_onto_the_origin() {
    let mut chunk = anchored_chunk();
    assert!(chunk.rebase_to_local());
    match chunk.commands.first() {
        Some(SceneCommand::PushOffset(p)) => assert_eq!((p.x, p.y), (0.0, 0.0)),
        other => panic!("expected the rebased anchor first, found {other:?}"),
    }
}

#[test]
fn an_anchored_stream_is_cacheable() {
    // The rebase is where the stream becomes complete, so it is where a hash
    // can be memoized.
    let mut chunk = anchored_chunk();
    assert!(chunk.rebase_to_local());
    assert!(chunk.content_hash.is_some());
}

#[test]
fn a_stream_without_an_anchor_is_not_cacheable() {
    // No `PushOffset` means the geometry's distance from the origin is not in
    // the stream at all. Keeping the previous hash would leave a cache entry
    // naming content it no longer describes, so the verdict is "no hash" and
    // the backend re-walks the chunk.
    let mut chunk = unanchored_chunk();
    chunk.content_hash = Some(0xdead_beef);
    assert!(!chunk.rebase_to_local());
    assert!(chunk.content_hash.is_none());
}
