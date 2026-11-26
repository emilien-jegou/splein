// Responsibility: Chunk damage selection, repaint clipping, and raster tracing.

use super::super::imports::*;

/// Whether a chunk intersects the frame's damage or the previous root layers.
pub(super) fn damage_hits(
    chunk: &riode::scene::SceneChunk,
    damage: &DamageRegion,
    stale: &[ResolvedRect],
    scale: f32,
    clear: bool,
) -> (bool, bool) {
    if clear {
        return (false, false);
    }
    let hits_damage = damage
        .rects()
        .iter()
        .any(|rect| chunk.bounds.overlaps(rect));
    let hits_stale = stale.iter().any(|rect| {
        let logical = ResolvedRect::new(
            rect.x / scale,
            rect.y / scale,
            rect.width / scale,
            rect.height / scale,
        );
        chunk.bounds.overlaps(&logical)
    });
    (hits_damage, hits_stale)
}

/// A backdrop-reading layer samples its parent target, which on a partial
/// frame holds only the repaint clip. Such a chunk is rebuilt whole so nested
/// effects see a complete backdrop.
fn needs_full_rebuild(chunk: &riode::scene::SceneChunk) -> bool {
    chunk.commands.iter().any(|command| {
        matches!(
            command,
            SceneCommand::BeginLayer { paint, .. } if paint.reads_backdrop()
        )
    })
}

/// The clips this chunk should be rasterized under this frame.
pub(super) fn repaint_clips(
    chunk: &riode::scene::SceneChunk,
    repaint: &DamageRegion,
    clear: bool,
) -> Vec<Option<ResolvedRect>> {
    if clear || needs_full_rebuild(chunk) {
        return vec![None];
    }
    repaint
        .rects()
        .iter()
        .filter_map(|rect| {
            let clip = chunk.bounds.intersect(rect);
            (!clip.is_empty()).then_some(Some(clip))
        })
        .collect()
}

pub(super) struct ChunkTrace {
    pub(super) selected: bool,
    pub(super) clear: bool,
    pub(super) hits_damage: bool,
    pub(super) hits_stale: bool,
}

pub(super) fn trace_chunk(index: usize, chunk: &riode::scene::SceneChunk, trace: ChunkTrace) {
    let ChunkTrace {
        selected,
        clear,
        hits_damage,
        hits_stale,
    } = trace;
    if !riode::runtime::frame_trace::enabled() {
        return;
    }
    let (materials, glyphs, images) = chunk.commands.iter().fold(
        (0usize, 0usize, 0usize),
        |(materials, glyphs, images), cmd| match cmd {
            SceneCommand::DrawSurface { .. } => (materials + 1, glyphs, images),
            SceneCommand::DrawGlyphs { .. } => (materials, glyphs + 1, images),
            SceneCommand::DrawImage { .. } => (materials, glyphs, images + 1),
            _ => (materials, glyphs, images),
        },
    );
    riode::runtime::frame_trace::event(
        "raster.chunk",
        format_args!(
            "index={index} owner={:?} selected={selected} clear={clear} damage={hits_damage} stale={hits_stale} fresh={} bounds={:?} clips={:?} draws=(mat:{materials},glyph:{glyphs},image:{images})",
            chunk.trace_owner,
            chunk.fresh,
            chunk.bounds,
            chunk.inherited_clips.iter().map(|c| c.rect).collect::<Vec<_>>(),
        ),
    );
}
